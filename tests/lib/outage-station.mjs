// The real web app, isolated browser storage, and a synthetic stationery archive.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';

const origin = 'http://127.0.0.1:43210';
const bundle = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
export const themes = ['light', 'dark'];
const types = {'.html':'text/html', '.js':'text/javascript', '.wasm':'application/wasm', '.css':'text/css',
    '.png':'image/png', '.svg':'image/svg+xml', '.woff2':'font/woff2'};
const source = async name => JSON.parse(await fs.readFile('tests/fixtures/backend-contract/' + name + '.json', 'utf8'));
const modes = await source('station-modes/snapshot');
const session = await source('auth/session-operator');
const profile = {label:'Desk', primary_interlocks:false, action_sections:[], section_labels:[], ground_test:'never',
    ground_test_settings:[], switch_note:null};
modes.modes = [{id:'normal', label:'Desk', profile}];
modes.options = modes.options.filter(option => option.id === 'normal');
modes.permissions = {can_change:false, can_cancel_transition:false};
const viewer = {username:'Archive reviewer', authenticated:true, anonymous:false, roles:[],
    permissions:{view_data:true, send_commands:false}, can_view_calibration:false, can_edit_calibration:false,
    station_name:'Office archive', operating_mode:{...session.operating_mode, mode_profile:profile}};
const layout = {version:1, branding:{app_name:'Office archive',dashboard_title:'Office archive'},
    main_tabs:['state','warnings','errors'], connection_tab:{sections:[]}, actions_tab:{actions:[]},
    state_tab:{states:[]}, data_tab:{tabs:[]}};

export async function browser() {
    const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
    return chromium.launch({headless:true, executablePath:process.env.CHROME_BINARY});
}
export async function waitFor(check, why) {
    const until = Date.now() + 12000;
    while (Date.now() < until) {
        if (await check()) return;
        await new Promise(resolve => setTimeout(resolve, 40));
    }
    assert.fail('Timed out waiting for ' + why);
}
export async function openArchive(chromium, peer, theme, user = viewer.username) {
    // A peer may give accounts their own permissions (`permissionsOf`); the
    // session route answers with the current value on every read, so a test
    // can change it while the app runs.
    const grant = () => peer.permissionsOf?.(user) ?? viewer.permissions;
    const currentViewer = {...viewer, username:user, permissions:grant()};
    const context = await chromium.newContext({viewport:{width:1280,height:800}, colorScheme:theme,
        serviceWorkers:'block', timezoneId:'UTC', locale:'en-US'});
    const errors = [], writes = [], sockets = new Set(), timers = new Set();
    let modeReads = 0;
    let lastClock;
    let anchor = 0;
    const clockSample = () => {
        const clock = peer.clock;
        if (!clock) return null;
        if (clock !== lastClock) {
            lastClock = clock;
            anchor = performance.now();
        }
        // A healthy synchronized clock advances. An explicitly unsynchronized or stalled clock
        // may keep reporting the same timestamp while its transport remains connected.
        if (clock.utc_synced !== true || peer.holdTime) return clock;
        return {...clock, timestamp_ms:clock.timestamp_ms + Math.floor(performance.now()-anchor)};
    };
    const broadcast = (ty, data) => {
        for (const socket of sockets) socket.send(JSON.stringify({ty,data}));
    };
    await context.addInitScript(({viewer,origin,theme}) => {
        if(location.origin!==origin)return;
        Object.defineProperty(navigator,'onLine',{get:()=>true, configurable:true});
        if(!localStorage.getItem('navigation-style'))localStorage.setItem('navigation-style','sidebar');
        localStorage.setItem('gs_theme_preset', theme === 'light' ? 'light' : 'default');
        localStorage.setItem('auth_session_v1', JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),
            session:{token:'synthetic-desk-review',session:viewer,remember_me:true}}]}));
    }, {viewer:currentViewer,origin,theme});
    await context.routeWebSocket('**/*', socket => {
        const url = new URL(socket.url());
        if (url.origin !== origin.replace('http:', 'ws:') || url.pathname !== '/ws') {
            socket.close({code:1000, reason:'Local fixture'});
            return;
        }
        sockets.add(socket);
        socket.onMessage(data => {
            try { if (JSON.parse(String(data))?.cmd) writes.push({path:'unexpected socket command'}); }
            catch { writes.push({path:'unrecognized socket message'}); }
        });
        const sendClock = () => {
            const sample=clockSample();
            if (sample) socket.send(JSON.stringify({ty:'NetworkTime',data:sample}));
        };
        const timer = setInterval(sendClock, 500);
        timers.add(timer);
        socket.onClose(() => {clearInterval(timer); timers.delete(timer); sockets.delete(socket);});
        queueMicrotask(() => {
            if (!sockets.has(socket)) return;
            sendClock();
            socket.send(JSON.stringify({ty:'AlertConditions',data:peer.conditions()}));
        });
    });
    await context.route('**/*', async route => {
        const request = route.request(), url = new URL(request.url());
        if (url.origin !== origin) return route.abort();
        const name = url.pathname, method = request.method();
        if (name.startsWith('/api/')) {
            if (name === '/api/i18n/translate' && method === 'POST') {
                const {texts,target_lang} = request.postDataJSON();
                return route.fulfill({json:{lang:target_lang,translations:Object.fromEntries(texts.map(s=>[s,s]))}});
            }
            if (method !== 'GET' && method !== 'HEAD') {
                const entry = {method,path:name,body:request.postDataJSON()};
                writes.push(entry);
                const reply = peer.review ? await peer.review(entry, broadcast, user) : null;
                return route.fulfill(reply || {status:405,json:{reason:'This archive is read-only.'}});
            }
            if (name === '/api/station-modes') modeReads++;
            const extra = await peer.read?.(name, user);
            if (extra) return route.fulfill(extra);
            const common = {'/api/layout':layout,'/api/auth/session':{...currentViewer, permissions:grant()},'/api/station-modes':modes,
                '/api/alerts/conditions':peer.conditions(),'/api/alerts':[],
                '/api/action_policy':{key_enabled:false,software_buttons_enabled:false,controls:[]}};
            if (name === '/api/network_time') {
                const sample=clockSample();
                return route.fulfill(sample ? {json:sample} : {status:404,body:'No station clock'});
            }
            return route.fulfill({json:common[name] ?? []});
        }
        const file = path.resolve(bundle, name === '/dashboard' ? 'index.html' : name.slice(1));
        assert.ok(file.startsWith(bundle+path.sep));
        try {return await route.fulfill({body:await fs.readFile(file),contentType:types[path.extname(file)] || 'application/octet-stream'});}
        catch (error) {if (error.code !== 'ENOENT') throw error; return route.fulfill({status:404,body:'Missing fixture file'});}
    });
    const page = await context.newPage();
    page.setDefaultTimeout(8000);
    page.on('pageerror', err => errors.push(err.message));
    await page.goto(origin+'/dashboard');
    await page.getByRole('navigation',{name:'Mission navigation'}).waitFor({timeout:20000});
    await waitFor(() => modeReads >= 2 && sockets.size > 0, 'confirmed station session');
    return {page,writes,errors,broadcast,
        async tab(label) {
            const link=page.locator('#gs26-sidebar-navigation').getByRole('link',{name:label,exact:true});
            const show=page.getByRole('button',{name:'Show navigation sidebar',exact:true});
            // Reload returns at the document load event, before the Wasm installs its navigation.
            await waitFor(async()=>await link.isVisible()||await show.isVisible(),'sidebar is ready after navigation');
            if(!await link.isVisible())await show.click();
            await link.click();
            if(label==='Warnings')await page.getByRole('heading',{name:'Warnings',exact:true}).waitFor();
        },
        async close() {for(const timer of timers)clearInterval(timer); await context.close();}
    };
}
export async function textSize(region, factor) {
    await region.evaluate((root,factor) => {
        const nodes=[root,...root.querySelectorAll('*')];
        for (const el of nodes.filter(n=>n.hasAttribute('data-clock-qa-font'))) {
            const value=el.dataset.clockQaFont;
            if (value) el.style.setProperty('font-size',value,el.dataset.clockQaPriority);
            else el.style.removeProperty('font-size');
            delete el.dataset.clockQaFont; delete el.dataset.clockQaPriority;
        }
        if (factor===1) return;
        const sizes=nodes.map(el=>parseFloat(getComputedStyle(el).fontSize));
        nodes.forEach((el,i)=>{
            el.dataset.clockQaFont=el.style.getPropertyValue('font-size');
            el.dataset.clockQaPriority=el.style.getPropertyPriority('font-size');
            el.style.setProperty('font-size',sizes[i]*factor+'px','important');
        });
    },factor);
}
