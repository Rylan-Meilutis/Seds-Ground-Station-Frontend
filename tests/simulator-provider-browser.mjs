// Drive the real navigation and public provider lookup using only local invented replies.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';

import {large} from './lib/phone-width.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const shots = process.env.GS_UI_ARTIFACTS;
const baseline = process.env.GS_UI_SIMULATOR_BEFORE === '1';
const red = process.env.GS_SIM_CHOICE_RED === '1';
const metadataOnly = process.argv.includes('--sidebar-metadata');
const origin = 'http://127.0.0.1:43780';
const example = async file => JSON.parse(await fs.readFile(`docs/api-examples/${file}.json`, 'utf8'));
const session = {
    ...await example('auth-session.anonymous'),
    authenticated: true,
    anonymous: false,
    username: 'reader',
    permissions: {view_data: true, send_commands: false, simulator_settings: true}
};
const layout = await example('layout.full');
layout.main_tabs = [...new Set([...(layout.main_tabs || []), 'simulator', 'flightforge'])];
const types = {
    '.html': 'text/html',
    '.js': 'text/javascript',
    '.mjs': 'text/javascript',
    '.css': 'text/css',
    '.wasm': 'application/wasm',
    '.svg': 'image/svg+xml',
    '.png': 'image/png'
};
const cases = [
    ['unknown', {json: {provider: 'future'}}, 'This app does not support the station’s simulator.'],
    ['empty', {json: {}}, 'The station did not identify its simulator.'],
    ['malformed', {body: '?', contentType: 'application/json'}, 'The station did not identify its simulator.'],
    [
        'refused', {json: {reason: 'This sample catalog is restricted.'}, status: 403},
        'This sample catalog is restricted.'
    ],
    ['unavailable', {status: 503, body: ''}, 'Could not load the simulator (HTTP 503).'],
    ['offline', null, 'Could not reach the station.'],
    ['flightforge', {json: {provider: 'flightforge', inactive_reason: 'The built-in simulator is disabled here.'}}, null],
    ['station', {json: {provider: 'station', inactive_reason: 'FlightForge is not installed here.', extra: true}}, null],
    ['legacy-html', {body: '<!doctype html><html></html>', contentType: 'text/html'}, null],
    ['legacy-missing', {status: 404, body: ''}, null],
];

async function examine(browser, width, height, theme, scale) {
    const context =
        await browser.newContext({viewport: {width, height}, colorScheme: theme, serviceWorkers: 'block'});
    const writes = [], errors = [], foreign = [], model = [], socketWrites = [];
    let activeSession = structuredClone(session);
    let catalogReply;
    let reply = {json: {provider:'flightforge', inactive_reason:'The built-in simulator is disabled here.'}}, reads = 0, weatherReads = 0;
    const rail = process.env.GS_SIM_NAV !== 'picker';
    try {
        await context.addInitScript(({session, origin, theme, rail, metadataOnly}) => {
            localStorage.setItem('navigation-style', rail ? 'sidebar' : 'tabs');
            localStorage.setItem('navigation-rail-collapsed', 'false');
            localStorage.setItem('gs26_dashboard_customization_v1_' + origin.replace(/[^a-z0-9]/gi,'_') + '_active_tab',metadataOnly ? 'errors' : 'flightforge');
            localStorage.setItem('gs_theme_preset', theme === 'dark' ? 'default' : 'light');
            localStorage.setItem('auth_session_v1', JSON.stringify({
                entries: [{
                    host_scope: origin,
                    updated_at_ms: Date.now(),
                    session: {token: 'fixture', session, remember_me: true}
                }]
            }));
        }, {session, origin, theme, rail, metadataOnly});
        await context.routeWebSocket('**/*', ws => ws.onMessage(value => {
            if (new URL(ws.url()).pathname === '/ws') socketWrites.push(String(value));
        }));
        await context.route('**/*', async route => {
            const r = route.request(), url = new URL(r.url());
            if (url.origin !== origin) {
                foreign.push(url.origin);
                return route.abort();
            }
            if (r.method() === 'POST' && url.pathname === '/api/i18n/translate') {
                const {texts, target_lang} = r.postDataJSON();
                return route.fulfill({
                    json: {lang: target_lang, translations: Object.fromEntries(texts.map(text => [text, text]))}
                });
            }
            if (!['GET', 'HEAD'].includes(r.method())) {
                writes.push(r.method() + ' ' + url.pathname);
                return route.fulfill({status: 405});
            }
            if (url.pathname === '/api/station/simulator') {
                reads++;
                return reply === null ? route.abort() : route.fulfill(reply);
            }
            if (url.pathname.startsWith('/api/flightforge') ||
                (metadataOnly && /^\/api\/(?:station\/motor-prediction|simulator\/|simulations?\/)/.test(url.pathname))) {
                model.push(url.pathname);
                return route.fulfill({status: 404});
            }
            if (url.pathname === '/api/sim/catalog' && catalogReply !== undefined) {
                return catalogReply === null ? route.abort() : route.fulfill(catalogReply);
            }
            if (url.pathname === '/api/live_prediction' && catalogReply !== undefined)
                return route.fulfill({status:403,json:{reason:'Archive summaries require reader access.'}});
            if (url.pathname.startsWith('/api/')) {
                if (url.pathname === '/api/simulator/settings') {
                    weatherReads++;
                    return route.fulfill({
                        json: {
                            revision: 1,
                            settings: [],
                            provider: {enabled: false},
                            precedence: [],
                            can_edit: false
                        }
                    });
                }
                const fixtures = {
                    '/api/auth/session': activeSession,
                    '/api/layout': layout,
                    '/api/station/settings/access': {
                        version: 1,
                        settings: [{id: 'simulator_weather_sources', section: 'weather', editable: true}]
                    }
                };
                return route.fulfill({json: fixtures[url.pathname] ?? []});
            }
            const file =
                path.join(bundle, ['/', '/dashboard','/flightforge','/dashboard/flightforge'].includes(url.pathname) ? 'index.html' : url.pathname);
            try {
                return await route.fulfill({
                    body: await fs.readFile(file),
                    contentType: types[path.extname(file)] || 'application/octet-stream'
                });
            } catch (e) {
                if (e.code !== 'ENOENT') throw e;
                return route.fulfill({status: 404});
            }
        });
        const page = await context.newPage();
        page.setDefaultTimeout(8000);
        page.on('pageerror', e => errors.push(e.message));
        const tab = name => page.getByRole(rail ? 'link' : 'button', {name, exact:true});
        async function menu() {
            if (!rail) await page.getByRole('button',{name:/Choose tab/}).click();
            else if (width <= 900) await page.getByRole('button', {name:'Show navigation sidebar'}).click();
        }
        if (metadataOnly) {
            // Observe the ordinary sidebar without opening either provider or contacting a worker.
            assert(rail && width > 900);
            const declared = {
                provider: 'flightforge', inactive_reason: 'Other provider inactive.',
                label: 'Example package', program_version: '0.1.0', api_version: 1,
                capabilities: ['predict_burn']
            };
            const motorProvider = {provider: 'flightforge', label: 'Example predictor',
                reason: 'Saved station setting.', program_version: '0.1.0', api_version: 1};
            const replies = [
                ['station pages with FlightForge predictions', {json: {...declared, provider: 'station',
                    label: 'Simulator', capabilities: ['predict_burn'], motor_provider: motorProvider}}, 'Simulator'],
                ['FlightForge pages with a different predictor', {json: {...declared, label: 'FlightForge',
                    capabilities: ['worker_rpc'], motor_provider: {provider: 'built-in', label: 'Built-in model'}}}, 'FlightForge'],
                ['one advertised capability', {json: declared}, 'FlightForge'],
                ['empty capabilities', {json: {...declared, capabilities: []}}, 'FlightForge'],
                ['unrecognized capability', {json: {...declared, capabilities: ['example_read']}}, 'FlightForge'],
                ['old two-field offer', {json: {provider: 'flightforge', inactive_reason: 'Other provider inactive.'}}, 'FlightForge'],
                ['built-in with extra metadata', {json: {...declared, provider: 'station'}}, 'Simulator'],
                ['unrecognized provider with capabilities', {json: {...declared, provider: 'example'}}, 'Simulator'],
                ['capabilities without provider', {json: {label: 'FlightForge', capabilities: ['predict_burn']}}, 'Simulator'],
                ['invalid provider type', {json: {...declared, provider: true}}, 'Simulator'],
                ['legacy web shell', {body: '<html></html>', contentType: 'text/html'}, 'Simulator'],
                ['legacy missing route', {status: 404, body: ''}, 'Simulator'],
                ['unavailable metadata', {status: 503, json: declared}, 'Simulator']
            ];
            for (const [name, fixture, expected] of replies) {
                reply = fixture;
                const [answer] = await Promise.all([
                    page.waitForResponse(response => response.url() === origin + '/api/station/simulator'),
                    page.goto(origin + '/dashboard?tab=errors&metadata=' + encodeURIComponent(name))
                ]);
                assert.equal(answer.request().method(), 'GET');
                assert.equal(answer.status(), fixture.status ?? 200);
                await answer.finished();
                await tab(expected).waitFor();
                await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
                const nav = page.locator('#gs26-sidebar-navigation');
                assert.equal(await nav.getByRole('link', {name: expected, exact: true}).count(), 1, name);
                assert.equal(await nav.getByRole('link', {
                    name: expected === 'FlightForge' ? 'Simulator' : 'FlightForge', exact: true
                }).count(), 0, name);
                console.log('PASS', name, expected);
            }
            assert.equal(reads, replies.length);
            assert.deepEqual({writes, foreign, model, errors}, {writes: [], foreign: [], model: [], errors: []});
            assert(socketWrites.every(message => !/command|start.run|validate|submit/i.test(message)));
            console.log(`PASS ${replies.length} metadata cases, ${reads} metadata GETs, zero worker requests or selection writes`);
            return;
        }
        async function picture(state, selector, visible) {
            const root = page.locator(selector).last();
            await root.waitFor();
            if (scale !== 1) await large(page, selector, true, scale);
            if (visible) {
                await visible.scrollIntoViewIfNeeded();
                assert(await visible.evaluate(el => {
                    const r = el.getBoundingClientRect();
                    return el.contains(document.elementFromPoint(r.left+r.width/2,r.top+r.height/2));
                }), state+' is visible');
            }
            assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth+1));
            if (!baseline && !rail && state === 'flightforge-nav') {
                const whole = await visible.evaluate(el => {
                    const text = document.createRange();
                    text.selectNodeContents(el);
                    const rows = [...text.getClientRects()].filter(rect => rect.width && rect.height);
                    return rows.length === 1 && rows[0].right <= el.getBoundingClientRect().right;
                });
                assert(whole, 'FlightForge must remain one legible word in the tab picker.');
            }
            if (shots) {
                await fs.mkdir(shots,{recursive:true});
                await page.screenshot({path:path.join(shots,
                    [rail?'rail':'picker',state,width,theme,scale].join('-')+'.png')});
            }
            if (scale !== 1) await large(page, selector, false);
        }
        const panel = page.getByRole('region',{name:'Simulator availability'});
        if (process.env.GS_SIM_CATALOG_ERRORS === '1') {
            reply = {json:{provider:'station'}};
            for (const [name, response, expected] of [
                ['refused',{status:403,json:{reason:'Archive listing is restricted.'}},'Archive listing is restricted.'],
                ['missing',{status:404,body:''},'This station does not provide the catalog.'],
                ['outage',{status:503,body:'<html>Invented proxy page</html>'},'Station unavailable (HTTP 503).'],
                ['invalid',{status:200,json:[]},'The station returned an unreadable catalog.'],
                ['disconnected',null,'Could not reach the station.']
            ]) {
                catalogReply=response;
                await page.goto(origin+'/dashboard?catalog='+name);
                await menu();await tab('Simulator').click();
                const card=page.locator('[data-sim-runs="unavailable"]').first();
                await card.waitFor();
                if (process.env.GS_CATALOG_EXPECT_RED === '1') {
                    assert.match(await card.innerText(),/Archive listing is restricted/,'A station refusal must keep its actual reason.');
                }
                if (!baseline) {
                    await card.getByRole('status').getByText(expected,{exact:true}).waitFor();
                    await page.getByRole('status').getByText('Archive summaries require reader access.',{exact:true}).waitFor();
                    assert.equal(await page.getByText("Reading the station's predictor…").count(),0);
                    assert.equal(await page.getByText('Invented proxy page').count(),0);
                    assert.equal(await card.getByRole('button').count(),0);
                }
                await picture('catalog-'+name,'[data-sim-runs="unavailable"]',card.getByRole('heading'));
            }
            assert.deepEqual([writes, foreign, model, errors],[[],[],[],[]]);
            console.log('PASS catalog/read status '+width+' '+theme+' '+scale+' — 5 response types, zero writes');
            return;
        }
        for (const [state,fixture,message] of [cases[6], ...cases.filter(c=>c[0]!=='flightforge')]) {
            reply = fixture;
            const restore = '/dashboard?tab=flightforge&case='+state+'#flightforge';
            await page.goto(origin+restore);
            await menu();
            const expected = state === 'flightforge' && !baseline ? 'FlightForge' : 'Simulator';
            if (red) {
                await tab('Simulator').waitFor();
                assert.equal(await tab('FlightForge').count(),1,'An explicitly offered provider must be named FlightForge in navigation.');
            }
            await tab(expected).waitFor();
            assert.equal(await tab(expected==='Simulator'?'FlightForge':'Simulator').count(),0);
            const nav = rail ? '#gs26-sidebar-navigation' : '#dashboard-tab-picker-panel';
            if (['flightforge','station'].includes(state)) await picture(state+'-nav', nav, tab(expected));
            await tab(expected).click();
            if (state==='flightforge') {
                const title=panel.getByRole('heading',{name:'FlightForge',exact:true});
                await title.waitFor();
                assert.equal(await page.locator('[data-simulator-page]').count(),0);
                await picture('flightforge-page','section[aria-label="Simulator availability"]',title);
            } else if (message) {
                await panel.getByText(message,{exact:true}).waitFor();
                assert.equal(await panel.getByRole('heading',{name:'FlightForge'}).count(),0);
                if (state==='offline') await picture(state,'section[aria-label="Simulator availability"]');
            } else {
                const title=page.getByRole('heading',{name:'Simulator',exact:true}).first();
                await title.waitFor();
                if (!baseline) {
                    assert.equal(await page.getByText(/FlightForge availability was not reported|FlightForge is not installed here/).count(),0);
                    assert.equal(await page.getByRole('region',{name:'FlightForge',exact:true}).count(),0);
                    assert.equal(await page.getByText('This station does not provide FlightForge yet.').count(),0);
                }
                if (state==='station') await picture('station-page','[data-simulator-page]',title);
            }
        }
        // Serve the actual app shell even at unsupported paths, as an older station's SPA host does.
        for (const route of ['/flightforge','/dashboard/flightforge']) {
            const prior=reads;
            await page.goto(origin+route);
            await page.locator('#main > *').first().waitFor({state:'attached'});
            assert.equal(await page.getByRole('region',{name:'FlightForge',exact:true}).count(),0);
            assert.equal(await page.getByText('This station does not provide FlightForge yet.').count(),0);
            assert.equal(reads,prior,'A nonexistent route never loads a provider or model.');
        }
        await page.goto(origin+'/dashboard');
        await page.locator('.gs26-launch-clock').first().waitFor({state:'attached'});
        if (!rail) {
            const settingsButton=page.getByRole('button',{name:'Settings',exact:true});
            if (!await settingsButton.isVisible()) await page.getByRole('button',{name:'Tools',exact:true}).click();
            await settingsButton.click();
        } else {
            await menu();
            await page.getByRole('link',{name:'Settings',exact:true}).click();
        }
        await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
        const list=page.getByRole('navigation',{name:'Ground Station settings sections'});
        const beforeWeather=weatherReads;
        reply={json:{reason:'Sample weather catalog is unavailable.'},status:403};
        await list.getByRole('button',{name:'Weather',exact:true}).click();
        await panel.getByText('Sample weather catalog is unavailable.',{exact:true}).waitFor();
        assert.equal(weatherReads,beforeWeather);
        await picture('weather-refused','section[aria-label="Simulator availability"]');
        reply={json:{provider:'station'}};
        await panel.getByRole('button',{name:'Try again'}).click();
        await page.getByRole('heading',{name:'Weather sources'}).waitFor();
        assert.equal(weatherReads,beforeWeather+1);
        const beforePermissionChange=reads;
        activeSession={...session,permissions:{view_data:false,send_commands:false}};
        await page.goto(origin+'/dashboard');
        await page.getByRole('heading',{name:'Sign In Required',exact:true}).waitFor();
        assert.equal(await tab('FlightForge').count(),0);
        assert.equal(reads,beforePermissionChange);
        assert.deepEqual({writes, foreign, model, errors}, {writes: [], foreign: [], model: [], errors: []});
        assert(socketWrites.every(
            message =>
                /^\s*(ping|pong)\s*$/i.test(message) || !/command|start.run|validate|submit/i.test(message)));
        console.log(`PASS ${width}x${height} ${theme} ${scale * 100}%: ${cases.length + 5} states, ${reads} metadata reads`);
    } finally {
        await context.close();
    }
}

const browser = await chromium.launch(
    {headless: true, executablePath: process.env.CHROME_BINARY || undefined, args: ['--no-sandbox']});
try {
    if (metadataOnly) {
        await examine(browser, 1280, 800, 'light', 1);
    } else {
        for (const [width, height] of [[430, 932], [375, 812], [320, 800], [1280, 800]])
            for (const theme of ['light', 'dark'])
                for (const scale of [1, 2]) {
                    if (process.env.GS_UI_VARIANT && process.env.GS_UI_VARIANT !== `${width}-${theme}-${scale}`)
                        continue;
                    await examine(browser, width, height, theme, scale);
                }
    }
} finally {
    await browser.close();
}
