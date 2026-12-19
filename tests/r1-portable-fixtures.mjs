// In-memory notebook observations with genuine file encodings for the open-file entry.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {crc32} from 'node:zlib';

export const firstTime = 1767225600000;
export const lastTime = firstTime + 5000;

export function notebook(title, mode = 'testing') {
    return {
        format: 'seds-replay', version: 1, recording: 'notebook', label: title,
        replay_context: {recorded_mode: mode, mode_source: 'recorded', provenance: 'simulated', simulated: true},
        layout: {data_tab: {tabs: [{id: 'COUNT', label: 'Notebook', channels: ['Pages']}]}},
        samples: [
            {id: 1, timestamp_ms: firstTime, data_type: 'COUNT', sender_id: 'Desk', values: [3]},
            {id: 2, timestamp_ms: lastTime, data_type: 'COUNT', sender_id: 'Desk', values: [8]},
        ],
        alerts: [{timestamp_ms: firstTime + 2000, message: 'Page marked', severity: 'warning'}],
    };
}

export function portableFile(title, mode) {
    return {name: 'notebook.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(notebook(title, mode)))};
}

function storedZip(entries) {
    const contents = [];
    const directory = [];
    let offset = 0;
    for (const [path, body] of entries) {
        const name = Buffer.from(path);
        const local = Buffer.alloc(30);
        local.writeUInt32LE(0x04034b50);
        local.writeUInt16LE(20, 4);
        local.writeUInt32LE(crc32(body), 14);
        local.writeUInt32LE(body.length, 18);
        local.writeUInt32LE(body.length, 22);
        local.writeUInt16LE(name.length, 26);
        const central = Buffer.alloc(46);
        central.writeUInt32LE(0x02014b50);
        central.writeUInt16LE(20, 4);
        central.writeUInt16LE(20, 6);
        central.writeUInt32LE(crc32(body), 16);
        central.writeUInt32LE(body.length, 20);
        central.writeUInt32LE(body.length, 24);
        central.writeUInt16LE(name.length, 28);
        central.writeUInt32LE(offset, 42);
        contents.push(local, name, body);
        directory.push(central, name);
        offset += local.length + name.length + body.length;
    }
    const central = Buffer.concat(directory);
    const end = Buffer.alloc(22);
    end.writeUInt32LE(0x06054b50);
    end.writeUInt16LE(entries.length, 8);
    end.writeUInt16LE(entries.length, 10);
    end.writeUInt32LE(central.length, 12);
    end.writeUInt32LE(offset, 16);
    return Buffer.concat([...contents, central, end]);
}

const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');

export function reachabilityFixture() {
    const replay = {...notebook('Archived notebook'), recording: 'event.manual.notebook.db'};
    const csv = Buffer.from('timestamp_ms,sender_id,data_type,value\n' +
        replay.samples.map(row => [row.timestamp_ms, row.sender_id, row.data_type, row.values[0]].join(',')).join('\n') + '\n');
    const parts = {'replay.json': Buffer.from(JSON.stringify(replay)), 'data/telemetry.csv': csv};
    const manifest = {
        format: 'gsreplay', version: 1, source: {recording: replay.recording},
        time_range: {start_ms: firstTime, end_ms: lastTime},
        entries: Object.entries(parts).map(([name, bytes]) => ({
            path: name, bytes: bytes.length, sha256: sha256(bytes),
            ...(name === 'data/telemetry.csv' ? {route: '/api/recordings/' + encodeURIComponent(replay.recording) + '/csv'} : {}),
        })),
    };
    parts['manifest.json'] = Buffer.from(JSON.stringify(manifest));
    const file = {name: 'notebook.gsreplay', mimeType: 'application/octet-stream',
        buffer: storedZip(Object.entries(parts))};
    return {file, csv, manifest};
}

export function notebookBundle(title, diagrams) {
    const replay = portableFile(title).buffer;
    const manifest = {
        format: 'gsreplay', version: 1, source: {recording: 'notebook'},
        time_range: {start_ms: firstTime, end_ms: lastTime},
        entries: [{path: 'replay.json', bytes: replay.length, sha256: createHash('sha256').update(replay).digest('hex')}],
    };
    const entries = [['replay.json', replay]];
    if (diagrams) {
        const body = Buffer.from(JSON.stringify({diagrams}));
        entries.push(['config/diagrams.json', body]);
        manifest.entries.push({path: 'config/diagrams.json', route: '/api/diagrams', bytes: body.length,
            sha256: createHash('sha256').update(body).digest('hex')});
    }
    entries.push(['manifest.json', Buffer.from(JSON.stringify(manifest))]);
    return {name: 'notebook.gsreplay', mimeType: 'application/octet-stream', buffer: storedZip(entries)};
}

export async function expectFile(page, title) {
    const workspace = page.locator('[data-replay-workspace]');
    await workspace.locator('[data-replay-banner]').getByText(title, {exact: false}).first().waitFor({timeout: 60000});
    assert.equal(await workspace.count(), 1);
    assert.equal(await page.locator('[data-replay-banner]').count(), 1);
    assert.equal(await page.locator('[data-replay-source="file"]').count(), 1);
    assert.equal(await page.locator('.gs26-local-dashboard, nav[aria-label="Mission navigation"]').count(), 0);
    const cursor = workspace.getByRole('slider', {name: 'Recording time'});
    assert.equal(await cursor.inputValue(), String(firstTime));
    assert.equal(await workspace.locator('[data-r1-play]').innerText(), 'Play');
    return cursor;
}

export async function replaceFile(page, file) {
    const control = page.locator('[data-replay-file]');
    const picker = control.locator('input[type=file]').or(page.locator('input[type=file][data-replay-file]'));
    if (await picker.count()) {
        await picker.first().setInputFiles(file);
    } else {
        const [chooser] = await Promise.all([page.waitForEvent('filechooser'), control.click()]);
        await chooser.setFiles(file);
    }
}
