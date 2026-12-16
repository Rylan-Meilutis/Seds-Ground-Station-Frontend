// Two independent browser documents use one synthetic station clock.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';

const output = process.env.GS_UI_ARTIFACTS;
const isolatedStyles = process.argv.includes('--styles-only');
const styles = 'src/telemetry_dashboard/page_layout/navigation_rail.css';
const clockScript = 'src/telemetry_dashboard/dashboard_settings/alert_pulse_clock.js';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const engine = await chromium.launch({headless:true, executablePath:process.env.CHROME_BINARY});
const clients = [];
const checks = [];
const errors = [];
const stationStart = performance.now();
let stationEpoch = 1728000000373;
const stationNow = () => Math.round(stationEpoch + performance.now() - stationStart);
const cycle = 1600;
const phase = value => ((value % cycle) + cycle) % cycle;
const distance = (a,b) => Math.min(phase(a-b),phase(b-a));

async function openStyleSurface(skew) {
    const page = await engine.newPage({serviceWorkers:'block', viewport:{width:900,height:320}});
    page.on('pageerror',e => errors.push(e.message));
    await page.route('**/*',route => route.abort());
    await page.setContent('<main class="gs26-dashboard-shell"><nav><a id="warning">Warnings</a> <a id="error">Errors</a></nav><section><button id="pill">Warning</button></section></main>');
    await page.addStyleTag({content:'body{font:18px system-ui}nav,section{padding:1rem}a,button{display:inline-block;padding:1rem}' + await fs.readFile(styles,'utf8')});
    await page.evaluate(skew => {const wall=Date.now.bind(Date);Date.now=()=>wall()+skew;},skew);
    const script = await fs.readFile(clockScript,'utf8').catch(e => {
        if (e.code === 'ENOENT') return null; // The old revision starts a CSS animation on every element.
        throw e;
    });
    if (script) {
        await page.evaluate(script => {
            const messages = [], waiting = [];
            window.sampleClock = value => waiting.length ? waiting.shift()(value) : messages.push(value);
            const channel = {recv: () => messages.length ? Promise.resolve(messages.shift()) : new Promise(resolve=>waiting.push(resolve))};
            const AsyncFunction = Object.getPrototypeOf(async function(){}).constructor;
            window.clockFinished = new AsyncFunction('dioxus',script)(channel);
        },script);
    }
    return {page, selector:'.gs26-dashboard-shell [data-alert]',
        async announce(kind) {
            await page.evaluate(kind => {
                document.getElementById(kind).dataset.alert=kind;
                if (kind==='warning') document.getElementById('pill').dataset.alert=kind;
            },kind);
        },
        async sample(ms) {await page.evaluate(ms=>window.sampleClock?.(ms),ms);},
        async close() {
            await page.evaluate(async()=>{window.sampleClock?.('stop');await window.clockFinished;});
            await page.context().close();
        }};
}

async function openDashboard(theme) {
    const {openArchive} = await import('./lib/outage-station.mjs');
    const peer={clock:null,conditions:()=>({version:1,authority:'library',revision:1,complete:true,
        evaluated:[],awaiting_evidence:[],records:[],active_display_occurrence_ids:[]})};
    const ui=await openArchive(engine,peer,theme);
    return {page:ui.page,theme,selector:'.gs26-dashboard-shell [data-alert]',
        async announce(kind) {
            ui.broadcast(kind==='warning'?'Warning':'Error',{timestamp_ms:stationNow(),message:'Reading room sample '+kind});
            await ui.page.locator('.gs26-status-count[data-alert='+kind+']').waitFor();
        },
        async sample(ms) {
            if (ms===null) return;
            ui.broadcast('NetworkTime',{timestamp_ms:ms,utc_synced:true});
            await ui.page.locator('.gs26-network-time-label').filter({hasText:'Network Time'}).first().waitFor({state:'attached'});
        },
        async close() {try {assert.deepEqual(ui.errors,[]);assert.deepEqual(ui.writes,[]);} finally {await ui.close();}}};
}

async function read(client) {
    return client.page.evaluate(selector => {
        const now=document.timeline.currentTime;
        const items=[...document.querySelectorAll(selector)].filter(e=>e.offsetWidth && ['warning','error'].includes(e.dataset.alert));
        return items.map(e=>{
            const anim=e.getAnimations({subtree:true}).find(a=>a.animationName==='gs26-alert-glow');
            return {kind:e.dataset.alert,opacity:Number(getComputedStyle(e,'::after').opacity),
                time:anim && anim.startTime!=null ? now-anim.startTime : null};
        });
    },client.selector);
}
async function painted(client) {
    await client.page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
}
async function sampleAll() {
    await Promise.all(clients.map(c=>c.sample(stationNow())));
    await Promise.all(clients.map(painted));
}
async function measured(label, client, sharedClock) {
    const before=stationNow();
    const values=await read(client);
    const after=stationNow();
    const times=values.map(v=>v.time).filter(t=>t!==null);
    const spread=times.length ? Math.max(...times.map(t=>distance(t,times[0]))) : null;
    const expected=(before+after)/2;
    const deviation=times.length ? Math.max(...times.map(t=>distance(t,expected))) : null;
    const maxOpacityDifference=Math.max(...values.map(v=>v.opacity))-Math.min(...values.map(v=>v.opacity));
    const row={label,values,spreadMs:spread,expectedErrorMs:sharedClock?deviation:null,measuredRoundTripMs:after-before,maxOpacityDifference};
    checks.push(row);
    if (times.length<3 || spread>2 || maxOpacityDifference>.015 || (sharedClock && deviation>55+(after-before)/2)) errors.push(label);
}
async function waitQuarter(client) {
    await client.page.evaluate(async period=>{
        const start=document.timeline.currentTime;
        while (document.timeline.currentTime-start<period) await new Promise(requestAnimationFrame);
    },cycle/4);
}
async function reduced(client) {
    await client.page.emulateMedia({reducedMotion:'reduce'});
    await painted(client);
    const values=await read(client);
    checks.push({label:'reduced motion',values});
    if(values.length<3 || values.some(v=>v.time!==null || v.opacity!==.6)) errors.push('reduced motion');
    await client.page.emulateMedia({reducedMotion:'no-preference'});
    await painted(client);
}
async function shot(client,name) {
    if (!output) return;
    await client.page.screenshot({path:path.join(output,name+'.png')});
}

async function dashboardFrames(client) {
    const {textSize} = await import('./lib/outage-station.mjs');
    const {auditText} = await import('./lib/text-audit.mjs');
    const shell = client.page.locator('.gs26-dashboard-shell');
    for (const [width,height] of [[1280,800],[430,932],[375,812],[320,568]]) {
        await client.page.setViewportSize({width,height});
        for (const scale of [1,2]) {
            await textSize(shell,scale);
            for (const motion of ['no-preference','reduce']) {
                await client.page.emulateMedia({reducedMotion:motion});
                await painted(client);
                const name=[client.theme,width,scale+'x',motion].join('-');
                const audit=await client.page.evaluate(auditText,{root:'.gs26-status-count[data-alert=warning]'});
                if (audit.error || audit.walls.length || audit.overlaps.length) errors.push({name,audit});
                await shot(client,name);
            }
        }
        await textSize(shell,1);
    }
}

try {
    if (output) await fs.mkdir(output,{recursive:true});
    const first=isolatedStyles?await openStyleSurface(3_600_000):await openDashboard('light');
    clients.push(first);
    await first.announce('warning');
    await painted(first);
    await waitQuarter(first);
    await first.announce('error');
    await painted(first);
    await measured('new alert in the first document before a clock sample',first,false);
    await shot(first,'before-network');
    const second=isolatedStyles?await openStyleSurface(-7_200_000):await openDashboard('dark');
    clients.push(second);
    await second.announce('error');
    await sampleAll();
    await waitQuarter(second);
    await second.announce('warning');
    await painted(second);
    await measured('first document at network time',first,true);
    await measured('late warning in the second document at network time',second,true);
    await shot(second,'network');
    stationEpoch+=613;
    await sampleAll();
    await measured('corrected time in the first document',first,true);
    await measured('corrected time in the second document',second,true);
    await reduced(first);
    await measured('motion resumed on the station phase',first,true);
    if(isolatedStyles) {
        await second.page.locator('main').evaluate(el=>el.dataset.covered='true');
        await painted(second);
        const paused=await read(second);
        if(paused.some(v=>v.time!==null))errors.push('covered dashboard continues to animate');
        await second.page.locator('main').evaluate(el=>el.dataset.covered='false');
        await painted(second);
        await measured('uncovered dashboard',second,true);
        await second.sample(null);
        await waitQuarter(second);
        await second.page.locator('#error').evaluate(el=>{el.removeAttribute('data-alert');});
        await painted(second);
        await second.announce('error');
        await painted(second);
        await measured('return to one document phase after losing clock',second,false);
    }
    await first.page.emulateMedia({reducedMotion:'reduce'});
    await painted(first);
    await shot(first,'reduced');
    if (!isolatedStyles && output) {
        for (const client of clients) await dashboardFrames(client);
    }
} finally {
    for (const client of clients) await client.close();
    await engine.close();
    if (output) await fs.writeFile(path.join(output,'phase.json'),JSON.stringify({isolatedStyles,checks,errors},null,2)+'\n');
}
assert.deepEqual(errors,[], 'station phase and reduced motion');
console.log(checks.length+' alert presentation checks passed');
