// Serve the station dashboard from disk with a fictional, read-only catalog.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';

const origin = 'http://reading-room.invalid';
const mime = {
    '.html': 'text/html',
    '.js': 'text/javascript',
    '.mjs': 'text/javascript',
    '.wasm': 'application/wasm',
    '.css': 'text/css',
    '.svg': 'image/svg+xml',
    '.png': 'image/png',
    '.woff2': 'font/woff2',
    '.webp': 'image/webp'
};
const anonymous = JSON.parse(await fs.readFile(
    new URL('../../../docs/api-examples/auth-session.anonymous.json', import.meta.url), 'utf8'));
const layout = {
    version: 1,
    branding: {app_name: 'Archive desk', dashboard_title: 'Archive desk'},
    main_tabs: ['state', 'simulator', 'flightforge'],
    connection_tab: {sections: []},
    actions_tab: {actions: []},
    state_tab: {states: []},
    data_tab: {tabs: []}
};
// Invented display geometry. A one-point track cannot paint a path.
const landing = {kind: 'landing', lat_deg: 1.001, lon_deg: 1.002};
const polygon = Array.from({length: 32}, (_, i) => {
    const angle = i * Math.PI / 16;
    return [landing.lat_deg + 0.0012 * Math.sin(angle), landing.lon_deg + 0.0016 * Math.cos(angle)];
});
const points = [[0.9977, 0.9966], [0.9986, 0.9969], [0.9996, 0.9975], [1.0004, 0.9984],
                [1.0009, 0.9995], [1.0011, 1.0007], [landing.lat_deg, landing.lon_deg]];
// The station distinguishes an empty overlay from a missing map capability.
const emptyMap = {tracks: [], areas: [], markers: []};
const archiveStatus = empty => empty ?
    {overlays: {predicted_path: emptyMap, landing_area: emptyMap}, history: []} : {
    overlays: {
        predicted_path: {tracks: [{points}]},
        landing_area: {areas: [{polygon}], markers: [landing]}
    },
    landing_area: {estimate: {min_distance_m: 450, distance_m: 700, max_distance_m: 950}},
    history: []
};
const settings = {
    revision: 1,
    settings: [],
    provider: {enabled: false},
    precedence: [],
    can_edit: false
};

export async function archive(browser, bundle, theme, provider) {
    const context = await browser.newContext({
        colorScheme: theme,
        locale: 'en-US',
        serviceWorkers: 'block',
        viewport: {width: 1280, height: 800}
    });
    const findings = {errors: [], writes: [], socketWrites: [], foreign: [], apiReads: {}, translations: 0};
    const people = ['Archive Reader A', 'Archive Reader B'];
    const sessions = people.map(
        username => ({
            ...anonymous,
            authenticated: true,
            anonymous: false,
            username,
            roles: [],
            permissions:
                {view_data: true, send_commands: false, run_simulations: false, simulator_settings: false}
        }));
    let reader = 0, empty = false, response = 'ok', pending;
    await context.addInitScript(({origin, theme, sessions}) => {
        if (location.origin !== origin)
            return;
        Object.defineProperty(navigator, 'onLine', {get: () => true});
        const id = Number(new URLSearchParams(location.search).get('fixtureReader') || '0');
        localStorage.setItem('navigation-style', 'sidebar');
        localStorage.setItem('gs_theme_preset', theme === 'dark' ? 'default' : 'light');
        localStorage.setItem('auth_session_v1', JSON.stringify({
            entries: [{
                host_scope: origin,
                updated_at_ms: Date.now(),
                session: {token: 'invented-reader-' + id, session: sessions[id], remember_me: true}
            }]
        }));
    }, {origin, theme, sessions});
    await context.routeWebSocket('**/*', ws => {
        const url = new URL(ws.url());
        if (url.host !== new URL(origin).host) {
            findings.foreign.push(url.origin);
            return ws.close();
        }
        if (url.pathname === '/_dioxus')
            return;
        if (url.pathname !== '/ws') {
            findings.socketWrites.push('Unexpected socket ' + url.pathname);
            return ws.close();
        }
        ws.onMessage(data => {
            if (!/^(ping|pong)$/i.test(String(data)))
                findings.socketWrites.push(String(data).slice(0, 80));
        });
        // Keep the mock receiver connected during local-only interactions.
        const tick = setInterval(
            () => ws.send(JSON.stringify({ty: 'NetworkTime', data: {timestamp_ms: Date.now()}})), 500);
        ws.onClose(() => clearInterval(tick));
    });
    await context.route('**/*', async route => {
        const req = route.request(), url = new URL(req.url()), p = url.pathname;
        if (url.origin !== origin) {
            findings.foreign.push(url.origin);
            return route.abort();
        }
        if (req.method() === 'POST' && p === '/api/i18n/translate') {
            const body = req.postDataJSON();
            assert.deepEqual(Object.keys(body).sort(), ['target_lang', 'texts']);
            findings.translations++;
            return route.fulfill({
                json:
                    {lang: body.target_lang, translations: Object.fromEntries(body.texts.map(t => [t, t]))}
            });
        }
        if (!['GET', 'HEAD'].includes(req.method())) {
            findings.writes.push(req.method() + ' ' + p);
            return route.fulfill({status: 405});
        }
        if (p.startsWith('/api/')) {
            findings.apiReads[p] = (findings.apiReads[p] || 0) + 1;
            if (p === '/api/live_prediction') {
                if (pending)
                    await pending;
                if (response === 'denied')
                    return route.fulfill(
                        {status: 403, json: {reason: 'The archive is unavailable to this reader.'}});
                if (response === 'failed')
                    return route.fulfill({
                        status: 503,
                        contentType: 'text/html',
                        body: '<h1>Catalog temporarily unavailable</h1>'
                    });
            }
            const fixtures = {
                '/api/auth/session': sessions[reader],
                '/api/layout': layout,
                '/api/station/simulator':
                    {provider, inactive_reason: 'This catalog is available for reading.'},
                '/api/station/settings/access': {
                    version: 1,
                    settings: [{id: 'simulator_weather_sources', section: 'weather', editable: true}]
                },
                '/api/live_prediction': archiveStatus(empty),
                '/api/simulator/settings': settings,
                '/api/sim/catalog': {run: {allowed: false, reason: 'Read-only archive.'}},
                '/api/sim/runs': {runs: [], storage: {runs: 0}},
                '/api/antenna/status': {},
            };
            return route.fulfill({json: fixtures[p] ?? []});
        }
        const file = path.resolve(
            bundle,
            ['/', '/dashboard', '/flightforge', '/dashboard/flightforge'].includes(p) ? 'index.html' :
                                                                                        p.slice(1));
        assert.ok(file.startsWith(bundle + path.sep));
        try {
            return await route.fulfill({
                body: await fs.readFile(file),
                contentType: mime[path.extname(file)] ?? 'application/octet-stream'
            });
        } catch (error) {
            if (error.code !== 'ENOENT')
                throw error;
            return route.fulfill({status: 404, body: ''});
        }
    });
    const page = await context.newPage();
    page.setDefaultTimeout(7000);
    page.on('pageerror', e => findings.errors.push(e.message));
    async function open(which = 0) {
        reader = which;
        await page.setViewportSize({width: 1280, height: 800});
        await page.goto(origin + '/dashboard?fixtureReader=' + which);
        const tab = page.getByRole(
            'link', {name: provider === 'flightforge' ? 'FlightForge' : 'Simulator', exact: true});
        await tab.click();
        const section = provider === 'flightforge' ?
            page.getByRole('heading', {name: 'FlightForge', exact: true}).first() :
            page.locator('[data-simulator-page]');
        await section.waitFor();
        return section;
    }
    return {
        page,
        context,
        findings,
        open,
        emptyArchive(value) {
            empty = value;
        },
        archiveResponse(value) {
            response = value;
        },
        holdArchive() {
            let release;
            pending = new Promise(resolve => {
                release = resolve;
            });
            return () => {
                pending = undefined;
                release();
            };
        }
    };
}
