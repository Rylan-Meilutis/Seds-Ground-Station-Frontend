// Run against a web build of the app and of examples/flightforge_preview.rs.
// Only the preview has a worker peer. Both browser contexts use loopback.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {auditText} from './lib/text-audit.mjs';
import {measure} from './lib/phone-width.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const dx = path.resolve(process.env.CARGO_TARGET_DIR || 'target', 'dx');
const root = path.resolve(process.env.GS_UI_BUNDLE || path.join(dx, 'groundstation_frontend/debug/web/public'));
const preview = path.resolve(process.env.GS_FLIGHTFORGE_PREVIEW || path.join(dx, 'flightforge_preview/debug/web/public'));
const shots = process.env.GS_UI_ARTIFACTS;
const origin = 'http://127.0.0.1:8179';
const panel = 'section.gs-card[aria-label="FlightForge"]';
const viewports = [{width: 320, height: 800}, {width: 430, height: 932}, {width: 1280, height: 800}];
const contentTypes = {'.html': 'text/html', '.json': 'application/json', '.js': 'text/javascript', '.wasm': 'application/wasm',
    '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.ico': 'image/x-icon'};
const layout = {version: 1, main_tabs: ['state'], connection_tab: {sections: []},
    actions_tab: {actions: []}, data_tab: {tabs: []}, state_tab: {states: []}};
const permissions = {view_data: true, run_simulations: true, simulator_settings: true};
const session = {authenticated: true, anonymous: false, username: 'reader', permissions, roles: []};
const description = {
    format: 1, groups: [{id: 'options', label: 'Options'}],
    inputs: [{name: 'count', label: 'Sample count', type: 'number', group: 'options', kinds: ['run', 'short']}],
    kinds: [{id: 'run', label: 'Example run', outputs: ['amount'], graphs: ['history']},
        {id: 'short', label: 'Short run', outputs: ['amount'], graphs: ['history']}],
    outputs: [{name: 'amount', label: 'Amount', unit: '', digits: 0, key: true}],
    graphs: [{id: 'history', label: 'History', type: 'lines', columns: [{name: 'amount', label: 'Amount'}]}],
};
const sample = {id: 'sample', use: 'example', table_ready: true};
const detail = {motor: sample.id, hash: 'example-1', fields: [{name: 'count', default: 4, min: 1, max: 9}]};
const result = {run: 'r-rose', name: 'Sample run', kind: 'run', state: 'finished', motor: sample.id, inputs: {},
    results: {amount: {unit: '', value: 7}}, model_current: true, tables_here: true, messages: []};
const refused = 'The station paused this request.';
function stationReply(request, state) {
    const {method, id, params} = request;
    assert.equal(request.jsonrpc, '2.0');
    assert(Number.isInteger(id));
    if ((state.mode === 'refused' && method === 'system.hello')) {
        return {jsonrpc: '2.0', id, error: {code: -32000, message: refused,
            data: {code: 'paused', text: refused, retry: false}}};
    }
    let answer;
    switch (method) {
        case 'system.hello':
            answer = {program: 'Preview', api: '1.0', capabilities: ['describe', 'runs', 'sweeps', 'ranges', 'conditions', 'export']};
            break;
        case 'system.describe':
            answer = state.absolute ? {...description,
                inputs: description.inputs.map(input => ({...input, unit: 'psia'})),
                outputs: description.outputs.map(output => ({...output, unit: 'psia'}))} : description;
            break;
        case 'motors.list': answer = {motors: state.mode === 'empty' ? [] : [sample]}; break;
        case 'motors.get': assert.equal(params.motor, sample.id); answer = detail; break;
        case 'job.validate': answer = {ok: true, problems: [], saved_run: null}; break;
        case 'job.submit':
            state.job = params.job;
            assert.equal(typeof state.job, 'string');
            assert.equal(params.inputs.count, 6, 'the committed field value reached the peer');
            answer = {job: state.job, state: 'queued', from_saved: false};
            break;
        case 'job.watch':
            assert.equal(params.job, state.job);
            answer = {watch: 'watch-one', snapshot: {job: state.job, n: 1, state: state.jobState || 'finished',
                done: 1, total: 2, failed: 0, run: state.jobState ? null : result.run,
                reason: state.reason ? {text: state.reason, code: 'note', retry: false} : null}};
            break;
        case 'runs.get':
            assert.equal(params.run, result.run);
            answer = {...result, model_current: state.mode !== 'stale'};
            if (state.absolute) answer.results = {amount: {unit: 'psia', value: 7}};
            break;
        case 'runs.series':
            answer = {time_s: [0, 1, 2], columns: {amount: {unit: state.absolute ? 'psia' : '', values: [2, 4, 7]}}};
            break;
        default: throw Error('Unexpected worker method ' + method);
    }
    return {jsonrpc: '2.0', id, result: answer};
}

async function openContext(browser, viewport, directory, state) {
    const context = await browser.newContext({viewport, serviceWorkers: 'block'});
    const errors = [];
    const requests = [];
    await context.routeWebSocket('**/*', socket => {
        if (new URL(socket.url()).pathname === '/ws') {
            socket.send(JSON.stringify({ty: 'NetworkTime', data: {timestamp_ms: Date.now()}}));
        }
    });
    await context.route('**/*', async route => {
        const req = route.request();
        const url = new URL(req.url());
        if (url.origin !== origin) return route.abort();
        try {
            if (url.pathname === '/preview/reply') {
                assert.equal(directory, preview, 'the installed app must never use a preview peer');
                assert.equal(req.method(), 'POST');
                const request = req.postDataJSON();
                requests.push(request);
                if (state.waitForHello && request.method === 'system.hello') await state.waitForHello;
                return route.fulfill({json: stationReply(request, state)});
            }
            if (url.pathname.startsWith('/api/')) {
                assert.equal(req.method(), 'GET', 'only the local station layout and session are needed');
                assert.doesNotMatch(url.pathname, /flightforge/i, 'the station has no FlightForge transport');
                const answer = {'/api/layout': layout, '/api/auth/session': state.session ?? session, '/api/vehicle': {}};
                return route.fulfill({json: answer[url.pathname] ?? []});
            }
            const name = ['/', '/dashboard'].includes(url.pathname) ? 'index.html' : decodeURIComponent(url.pathname.slice(1));
            const file = path.resolve(directory, name);
            assert(file.startsWith(directory + path.sep));
            try {
                return await route.fulfill({body: await fs.readFile(file), contentType: contentTypes[path.extname(file)] || 'application/octet-stream'});
            } catch (error) {
                if (error.code !== 'ENOENT') throw error;
                return route.fulfill({status: 404, body: ''});
            }
        } catch (error) {
            errors.push(error.message);
            return route.fulfill({status: 500, body: 'Fixture request failed.'});
        }
    });
    const page = await context.newPage();
    page.on('pageerror', error => errors.push(error.message));
    return {context, page, requests, errors};
}

async function checkSelection(buttons, state) {
    const failures = await buttons.evaluateAll(options => options.filter(button => {
        const checked = button.getAttribute('aria-pressed') === 'true';
        const visibleMark = [...button.querySelectorAll('[aria-hidden="true"]')].some(mark =>
            mark.textContent.trim() === '✓' && mark.checkVisibility() && mark.getBoundingClientRect().width > 0);
        return checked !== visibleMark;
    }).map(button => button.textContent.trim()));
    assert.deepEqual(failures, [], 'Visible check marks must match aria-pressed in ' + state);
}

function fieldStyle(field) {
    return field.evaluate(element => {
        const style = getComputedStyle(element);
        return [style.backgroundColor, style.color, style.borderTopColor, style.borderTopLeftRadius, style.fontSize];
    });
}

let stationChipStyle;
let checks = 0;
async function capture(page, viewport, state) {
    const audit = await page.evaluate(auditText, {root: panel});
    assert.deepEqual(audit, {walls: [], overlaps: []}, state + ': text audit');
    const width = await measure(page, panel);
    assert.deepEqual([width.scroll - width.client, width.doc, width.moved, ...width.out], [0, 0, 0],
        state + ': page must fit at ' + viewport.width);
    const controls = page.locator(panel).locator('button:visible, select:visible, textarea:visible, input:visible');
    const shortControls = await controls.evaluateAll(elements =>
        elements.filter(element => element.getBoundingClientRect().height < 44)
            .map(element => element.getAttribute('aria-label') || element.id || element.textContent));
    assert.deepEqual(shortControls, [], '44 px controls in ' + state);
    await checkSelection(page.locator(panel + ' [role="group"] button[aria-pressed]:visible'), state);
    if (shots && viewport.width !== 320) {
        await fs.mkdir(shots, {recursive: true});
        await page.screenshot({path: path.join(shots, state + '-' + viewport.width + 'x' + viewport.height + '.png')});
    }
    checks++;
}

async function captureAll(page, state) {
    await page.locator(panel).waitFor();
    for (const viewport of viewports) {
        await page.setViewportSize(viewport);
        await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
        await capture(page, viewport, state);
    }
}

async function section(page, name) {
    const area = page.locator(panel);
    const select = area.getByRole('combobox', {name: 'FlightForge page'});
    if (await select.count()) await select.selectOption({label: name});
    else await area.getByRole('button', {name, exact: true}).click();
}

async function appSmoke(browser, reported = session) {
    const {context, page, requests, errors} = await openContext(browser, viewports[2], root, {session: reported});
    try {
        await context.addInitScript(({origin, session}) => {
            localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin,
                updated_at_ms: Date.now(), session: {token: 'local-fixture', session, remember_me: true}}]}));
        }, {origin, session: {...reported, permissions}});
        await page.goto(origin + '/dashboard');
        const nav = page.getByRole('navigation', {name: 'Mission navigation'});
        const link = nav.getByRole('link', {name: 'FlightForge', exact: true});
        await link.waitFor();
        const labels = await nav.getByRole('link').evaluateAll(links =>
            links.map(item => item.getAttribute('aria-label') || item.textContent.trim()));
        assert(labels.indexOf('Simulator') >= 0);
        assert.equal(labels.indexOf('FlightForge'), labels.indexOf('Simulator') + 1);
        await link.click();
        if (reported.permissions.view_data) {
            await page.getByText('This station does not provide FlightForge yet.', {exact: true}).waitFor();
            stationChipStyle = await fieldStyle(page.locator(panel).getByRole('button', {name: 'New run', exact: true}));
            await captureAll(page, 'station-without-flightforge');
        } else {
            await page.getByText('Permission to view station data is required.', {exact: true}).waitFor();
            assert.equal(await page.locator(panel).getByRole('combobox').count(), 0);
            await captureAll(page, 'station-denied-admin');
        }
        await nav.getByRole('link', {name: 'Simulator', exact: true}).click();
        await page.locator(panel).waitFor({state: 'detached'});
        assert.deepEqual(requests, []);
        assert.deepEqual(errors, []);
    } finally {
        await context.close();
    }
}

async function previewStates(browser, state, query, check) {
    const {context, page, requests, errors} = await openContext(browser, viewports[1], preview, state);
    try {
        await page.goto(origin + '/' + query);
        await page.locator(panel).waitFor();
        await check(page, requests);
        assert.deepEqual(errors, []);
    } finally {
        await context.close();
    }
}

async function submitRun(page) {
    const area = page.locator(panel);
    const field = area.getByLabel(/^Sample count(?: \(psia\))?$/);
    await field.waitFor();
    await field.fill('6');
    await field.press('Tab');
    const start = area.getByRole('button', {name: 'Run simulation', exact: true});
    await start.click();
    await section(page, 'Run and results');
}

async function finishedRun(page, requests, mode) {
    await submitRun(page);
    const area = page.locator(panel);
    await area.getByRole('img', {name: /^History,/}).waitFor();
    assert.match(await area.innerText(), /Amount/);
    assert.match(await area.innerText(), /\b7\b/);
    if (mode === 'stale') await area.getByText('This result uses an earlier model.', {exact: true}).waitFor();
    assert.equal(requests.filter(message => message.method === 'job.submit').length, 1);
    const read = requests.find(message => message.method === 'runs.series');
    assert.deepEqual(read.params.columns, ['amount']);
    await captureAll(page, mode === 'stale' ? 'results-earlier-model' : 'results-finished');
}

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined});
try {
    await appSmoke(browser);
    await appSmoke(browser, {...session, roles: ['admin'], permissions: {
        view_data: false, run_simulations: false, simulator_settings: false
    }});
    await previewStates(browser, {absolute: true}, '', async page => {
        const area = page.locator(panel);
        await area.getByText('Gauge pressure unavailable.', {exact: true}).first().waitFor();
        await area.locator('small').filter({hasText: /^4 psia$/}).waitFor();
        await submitRun(page);
        await area.getByRole('img', {name: /^History,/}).waitFor();
        await area.locator('dd small').filter({hasText: /^7 psia$/}).waitFor();
        await area.locator('small').filter({hasText: /^2 to 7 psia · 0 s to 2 s$/}).waitFor();
        assert.equal(await area.getByText(/\d psig/).count(), 0);
        await captureAll(page, 'absolute-without-reference');
    });
    let release;
    const waitForHello = new Promise(resolve => { release = resolve; });
    await previewStates(browser, {mode: 'data', waitForHello}, '', async (page, requests) => {
        try {
            await page.getByText('Loading run options…', {exact: true}).waitFor();
            await captureAll(page, 'new-run-loading');
        } finally {
            release();
        }
        await page.getByLabel('Sample count', {exact: true}).waitFor();
        const kinds = page.locator(panel).getByRole('group', {name: 'Run type'});
        const normal = kinds.getByRole('button', {name: 'Example run', exact: true});
        const short = kinds.getByRole('button', {name: 'Short run', exact: true});
        assert.equal(await normal.getAttribute('aria-pressed'), 'true');
        await short.click();
        assert.equal(await normal.getAttribute('aria-pressed'), 'false');
        assert.equal(await short.getAttribute('aria-pressed'), 'true');
        await checkSelection(kinds.getByRole('button'), 'changed run type');
        await normal.click();
        assert.deepEqual(await fieldStyle(page.locator(panel).getByRole('button', {name: 'New run', exact: true})), stationChipStyle);
        assert.deepEqual(await fieldStyle(normal), stationChipStyle);
        await captureAll(page, 'new-run-data');
        await section(page, 'Run and results');
        await page.getByText('No run selected.', {exact: true}).waitFor();
        await captureAll(page, 'results-empty');
        await section(page, 'New run');
        await finishedRun(page, requests, 'data');
    });
    await previewStates(browser, {mode: 'stale'}, '', (page, requests) => finishedRun(page, requests, 'stale'));
    for (const [state, label] of [['queued', 'Queued'], ['waiting', 'Waiting'], ['running', 'Running'],
        ['cancelling', 'Cancelling'], ['cancelled', 'Cancelled'], ['partly_failed', 'Partly finished'], ['failed', 'Failed']]) {
        const reason = 'The sample is ' + label.toLowerCase() + '.';
        await previewStates(browser, {jobState: state, reason}, '', async (page, requests) => {
            await submitRun(page);
            const area = page.locator(panel);
            await area.getByText(label, {exact: true}).waitFor();
            await area.getByText(reason, {exact: true}).waitFor();
            assert.equal(requests.filter(request => request.method === 'job.submit').length, 1);
            await captureAll(page, 'results-' + state);
        });
    }
    await previewStates(browser, {mode: 'empty'}, '', async page => {
        await page.getByText('No motors available.', {exact: true}).waitFor();
        await captureAll(page, 'new-run-empty');
    });
    await previewStates(browser, {mode: 'refused'}, '', async page => {
        await page.getByText(refused, {exact: true}).waitFor();
        await captureAll(page, 'new-run-refused');
    });
    for (const [permission, reason] of [['view_data', 'Permission to view station data is required.'],
        ['run_simulations', 'Run simulations permission is required.']]) {
        await previewStates(browser, {}, '?deny=' + permission, async (page, requests) => {
            await page.getByText(reason, {exact: true}).waitFor();
            assert.equal(await page.getByLabel('Sample count', {exact: true}).count(), 0);
            assert(!requests.some(request => ['motors.list', 'motors.get', 'job.submit'].includes(request.method)));
            if (permission === 'view_data') assert.deepEqual(requests, []);
            await captureAll(page, 'without-' + permission);
        });
    }
    console.log('PASS FlightForge station navigation, form, results and permissions (' + checks + ' layout and text checks).');
} finally {
    await browser.close();
}
