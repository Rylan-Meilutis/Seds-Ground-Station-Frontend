import assert from 'node:assert/strict';
import {capture, deferred, launch, navigate, openStation, readJson} from './lib/generic-settings-station.mjs';
import {inspectPickerRows} from './lib/choose-recording.mjs';

const time = Date.UTC(2025, 0, 15, 3, 45, 6);
const file = 'groundstation_recording_2025-01-15_04-15-06_123.db';
const rows = [
    {id: 'desk-event', kind: 'capture', event_type: 'hitl', label: 'HITL run', start_ms: time},
    {id: 'desk-ordinary', kind: 'capture', event_type: 'hitl', label: 'HITL run', start_ms: time},
    {id: 'desk-sim', kind: 'capture', event_type: 'hitl', label: 'Simulation notes', start_ms: time},
    {id: 'summer', kind: 'legacy', label: 'Summer notes', start_ms: Date.UTC(2025, 6, 15, 3, 45, 6)},
    {id: file, kind: 'legacy', label: 'Desk notebook'},
    {id: 'undated', kind: 'legacy', label: 'Desk notebook'},
].map(row => ({bytes: 512, active: false, ...row}));
const store = {groups: [{event_type: 'hitl', title: 'Saved captures', captures: rows.slice(0, 3).map(row => ({
    id: row.id, label: row.label, title: row.id === 'desk-event' ? 'Test fire (HITL)' : 'HITL run',
    ...(row.id === 'desk-event' ? {capture_purpose: 'test_fire'} : {}),
    event_type: 'hitl', bytes: row.bytes, attachments: [],
    manifest: {station_mode: 'hitl', event_start_ms: time, event_end_ms: time + 5000, window_start_ms: time,
        window_end_ms: time + 5000, provenance: row.id === 'desk-sim' ? 'firmware_sim' : 'hardware',
        simulated: row.id === 'desk-sim', label: row.label}
}))}]};
const findings = [];
const browser = await launch();

async function check(theme, clock24h, state) {
    const release = deferred();
    let delayStore = false;
    let disconnect;
    let notifyReconnected;
    const storeWithLabel = label => {
        const copy = structuredClone(store);
        copy.groups[0].captures[0].label = label;
        return copy;
    };
    const display = {newContext: async options => {
        const context = await browser.newContext({...options, timezoneId: 'America/New_York'});
        await context.addInitScript(value => localStorage.setItem('gs_clock_24h', value), clock24h ? 'on' : 'off');
        return context;
    }};
    const app = await openStation(display, {theme, allowed: false, onSocket: close => {
        disconnect = close;
        notifyReconnected?.();
    }, reply: async (_, url) => {
        if (url === '/api/recordings') {
            if (state === 'loading') await release.promise;
            if (state === 'refused') return {status: 403, json: {reason: 'Reading is refused.'}};
            if (state === 'unavailable') return {status: 503, json: {reason: 'Unavailable'}};
            if (state === 'stale') return {json: rows.map(row => row.id === 'desk-event' ?
                {...row, label:'Printed index'} : row)};
            return {json: state === 'empty' ? [] : rows};
        }
        if (url === '/api/recordings/store') {
            if (delayStore) {
                delayStore = false;
                await release.promise;
                return {json: storeWithLabel('Previous reading desk')};
            }
            if (state === 'stale') return {json: storeWithLabel('Current reading desk')};
            return {json: state === 'empty' ? {groups: []} : store};
        }
        if (url === '/api/recordings/flights') return {json: {flights: []}};
        return null;
    }});
    const page = app.page;
    const prefix = `${state}-${clock24h ? '24h' : '12h'}`;
    try {
        await navigate(page, await page.getByRole('link', {name: 'Recordings', exact: true}).count() ? 'Recordings' : 'Data Export');
        const trigger = page.getByRole('button', {name: 'Recording to download', exact: true});
        await trigger.waitFor();
        if (state === 'loading' && await trigger.isDisabled()) {
            await capture(page, '#recording-picker-export', prefix, theme);
            return;
        }
        const dialog = page.getByRole('dialog', {name: 'Choose a recording'});
        const selector = 'dialog.gs26-recording-picker';
        if (state === 'stale') {
            assert.equal(typeof disconnect, 'function');
            const pending = page.waitForRequest(req => new URL(req.url()).pathname === '/api/recordings/store');
            delayStore = true;
            await trigger.click();
            const oldRequest = await pending;
            const oldFinished = oldRequest.response().then(response => response?.finished());
            const reconnect = new Promise((resolve, reject) => {
                const timeout = setTimeout(() => reject(new Error('Synthetic station did not reconnect')), 20000);
                notifyReconnected = () => {clearTimeout(timeout); resolve();};
            });
            await disconnect();
            await reconnect;
            if (await dialog.isVisible()) await dialog.getByRole('button', {name:'Close', exact:true}).click();
            await page.getByText('Station or login changed. Refresh recordings before exporting.', {exact:true}).waitFor();
            await page.getByRole('button', {name:'Refresh recordings', exact:true}).click();
            await trigger.click();
            const current = dialog.locator('[data-recording-id="desk-event"] strong');
            await dialog.getByText('Current reading desk', {exact:true}).waitFor();
            release.resolve();
            await oldFinished;
            await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
            assert.equal(await current.innerText(), 'Current reading desk');
            assert.equal(await dialog.getByText('Previous reading desk', {exact:true}).count(), 0);
            await capture(page, selector, prefix, theme);
            await dialog.locator('[data-recording-id="desk-event"]').click();
            if (await trigger.innerText() !== 'Current reading desk') {
                findings.push(theme + ': closed picker must keep the current store title');
            }
            return;
        }
        await trigger.click();
        if (state !== 'saved') {
            const message = {empty: 'No saved recordings.', unavailable: 'The station’s recording list is unavailable.', refused: 'The station’s recording list is unavailable.', loading: 'Loading recordings…'}[state];
            await dialog.getByText(message, {exact: true}).waitFor();
            if (state === 'refused') assert.equal(await dialog.locator('[data-recording-id]').count(), 0);
            await capture(page, selector, prefix, theme);
            return;
        }
        const record = id => dialog.locator(`[data-recording-id="${id}"]`);
        await record('desk-event').getByText(/Mode/).waitFor();
        const expected = (yes, text) => {if (!yes) {findings.push(`${theme} ${prefix}: ${text}`); console.error(findings.at(-1));}};
        const hardware = record('desk-event');
        expected(await hardware.locator('strong').innerText() === 'Test fire (HITL)', 'use the station test fire title');
        const ordinary = record('desk-ordinary');
        expected(await ordinary.locator('strong').innerText() === 'HITL run', 'ordinary hardware keeps its saved HITL title');
        const folder = el => el.closest('details')?.querySelector(':scope > summary')?.textContent.trim();
        expected(await hardware.evaluate(folder) === 'Test fire', 'station-marked capture is in the test fire folder');
        expected(await ordinary.evaluate(folder) === 'HITL', 'ordinary hardware stays in the HITL folder');
        expected((await hardware.innerText()).includes('(station time)') && !(await hardware.innerText()).includes('(network time)'), 'capture timestamp reports its saved clock');
        expected(await hardware.innerText().then(text => text.includes(clock24h ? '22:45:06' : '10:45:06 PM')), 'metadata time across local midnight');
        expected(await record('desk-sim').locator('strong').innerText() === 'Simulation notes', 'preserve the named simulated capture');
        expected(await dialog.getByText('2025-01-14', {exact: true}).count() >= 1, 'group by local day');
        expected(await dialog.getByText('2025-07-14', {exact: true}).count() === 1 &&
            (await record('summer').innerText()).includes(clock24h ? '23:45:06' : '11:45:06 PM'), 'use the offset on the recording date');
        const clock = clock24h ? '23:15:06' : '11:15:06 PM';
        const label = await record(file).innerText();
        expected(label.includes(clock) && label.includes('from file name'), 'valid filename has local time and source');
        expected((await record('undated').innerText()).includes('Time unknown'), 'undated names stay unknown');
        expected(!(await dialog.innerText()).includes(' UTC'), 'raw UTC label in picker');
        await capture(page, selector, prefix, theme, undefined, undefined, async () => {
            assert.deepEqual(await dialog.evaluate(inspectPickerRows), []);
        });
        const search = dialog.getByRole('searchbox');
        await search.fill(file);
        await capture(page, selector, 'filename-' + prefix, theme);
        await search.fill(clock);
        expected(await record(file).count() === 1, 'search by displayed local time');
        await search.fill('desk-event');
        await hardware.click();
        expected(await trigger.getAttribute('data-recording-picked') === 'desk-event', 'selection keeps the station ID');
        expected(await trigger.innerText() === 'Test fire (HITL)', 'the closed trigger keeps the same title as the selected row');
    } finally {
        release.resolve();
        app.assertIsolated();
        assert.deepEqual(app.puts, []);
        await app.close();
    }
}

// Check the touch target and the actual painted line boxes at normal and doubled text,
// including fast runs without screenshots. Record every bad frame before reporting.
async function captureChartControl(page, selector, state, theme, button) {
    await capture(page, selector, state, theme, button, undefined, async frame => {
        const geometry = await button.evaluate(node => {
            const bounds = node.getBoundingClientRect();
            const caption = document.createRange();
            caption.selectNodeContents(node);
            const lines = [...caption.getClientRects()].filter(rect => rect.width && rect.height);
            return {
                height: bounds.height,
                lines: lines.length,
                contained: lines.every(rect => rect.top >= bounds.top - 1 && rect.bottom <= bounds.bottom + 1
                    && rect.left >= bounds.left - 1 && rect.right <= bounds.right + 1),
                separate: lines.every((rect, i) => i === 0 || rect.top >= lines[i - 1].bottom - 1),
            };
        });
        if (geometry.height < 44 || !geometry.lines || !geometry.contained || !geometry.separate) {
            const failure = JSON.stringify({...frame, ...geometry});
            console.error('FAIL chart control caption', failure);
            findings.push(failure);
        }
    }, [1, 2]);
}

try {
    for (const theme of ['light', 'dark']) {
        for (const clock24h of [true, false]) await check(theme, clock24h, 'saved');
        for (const state of ['loading', 'empty', 'unavailable', 'refused', 'stale']) await check(theme, true, state);
        const layout = await readJson('docs/api-examples/layout.full.json');
        layout.data_tab.tabs = [{id: 'TEMPERATURE', label: 'Temperature', channels: ['Room'], chart: {enabled: true}}];
        const app = await openStation(browser, {theme, reply: async (_, url) => url === '/api/layout' ? {json: layout} : null});
        try {
            const page = app.page;
            await navigate(page, layout.branding.tab_labels.data || 'Data');
            const panel = page.getByRole('button', {name: /^Full ?screen$/i}).and(page.locator('button:not([data-time-fullscreen])')).first();
            await panel.waitFor();
            if (await panel.innerText() !== 'Full screen') findings.push(`${theme}: open chart panel caption`);
            await panel.evaluate(el => el.parentElement.setAttribute('data-picker-chart-tools', ''));
            await captureChartControl(page, '[data-picker-chart-tools]', 'chart-tools', theme, panel);
            await panel.click();
            const exit = page.getByRole('button', {name: /^Exit full ?screen$/i}).first();
            if (await exit.innerText() !== 'Exit full screen') findings.push(`${theme}: close chart panel caption`);
            await exit.evaluate(el => el.parentElement.setAttribute('data-picker-chart-exit', ''));
            await captureChartControl(page, '[data-picker-chart-exit]', 'chart-exit', theme, exit);
            await exit.click();
        } finally {
            app.assertIsolated();
            assert.deepEqual(app.puts, []);
            await app.close();
        }
    }
    assert.deepEqual(findings, []);
    console.log('14 read-only recording picker scenarios and 2 chart caption scenarios passed');
} finally {
    await browser.close();
}
