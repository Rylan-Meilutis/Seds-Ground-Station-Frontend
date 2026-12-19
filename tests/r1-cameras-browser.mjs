// Ordinary saved-video playback on the closed synthetic notebook peer.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import fs from 'node:fs/promises';
import path from 'node:path';
import {desk} from './fixtures/replay-workspace/peer.mjs';
import {first, localDocument} from './fixtures/replay-workspace/archive.mjs';
import {capture, heights, waitFor} from './fixtures/replay-workspace/screens.mjs';
import {large} from './lib/phone-width.mjs';
import {cameraReads, clip, indexPath, mediaPath, segment} from './fixtures/saved-video/peer.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const evidence = {cases: [], frames: []};

async function layout(page, label) {
    await page.getByRole('button', {name: 'Choose layout', exact: true}).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByLabel('Layouts on this device', {exact: true}).selectOption({label});
    await dialog.getByRole('button', {name: 'Use layout', exact: true}).click();
}

async function choose(page, label) {
    await page.getByRole('button', {name: 'Choose view for pane 1', exact: true}).click();
    const dialog = page.getByRole('dialog', {name: 'Choose view'});
    const views = dialog.getByLabel('View', {exact: true});
    assert.equal(await views.getByRole('option', {name: 'Estimated', exact: true}).count(), 0);
    await views.selectOption({label});
    await dialog.getByRole('button', {name: 'Use view', exact: true}).click();
}

async function seek(page, offset) {
    const time = first.start_ms + offset;
    await page.locator('[data-r1-scrubber]').evaluate((input, t) => {
        input.value = String(t);
        input.dispatchEvent(new Event('input', {bubbles: true}));
    }, time);
    await page.locator('[data-r1-at-ms="' + time + '"]').waitFor();
}

async function frame(page, key, offset, colour) {
    await page.waitForFunction(({key, offset, colour}) => {
        const video = document.querySelector('[data-replay-camera="' + key + '"] video');
        if (!video || video.readyState < 2 || video.seeking || !video.paused || Math.abs(video.currentTime - offset) > .15)
            return false;
        const canvas = document.createElement('canvas');
        canvas.width = canvas.height = 1;
        const ctx = canvas.getContext('2d');
        ctx.drawImage(video, 0, 0, 1, 1);
        const [red, , blue] = ctx.getImageData(0, 0, 1, 1).data;
        return colour === 'red' ? red > 150 && blue < 70 : blue > 150 && red < 70;
    }, {key, offset, colour});
}

const cameraStates = {
    'paused-camera': {key: 'camera:Desk', at: 1500, offset: 2.5, colour: 'red'},
    'saved-main-stream': {key: 'program:Mix', at: 1500, offset: 1.2, colour: 'blue'},
    gap: {key: 'camera:Desk', at: 7000},
};

// Resolve the live DOM after a responsive layout change, including at double text.
// A screenshot must actually show this source or its gap at the requested time.
async function visibleCamera(page, expected) {
    const camera = '[data-replay-pane="1"] [data-replay-camera="' + expected.key + '"]';
    const cursor = first.start_ms + expected.at;
    await page.locator('[data-r1-at-ms="' + cursor + '"]').waitFor({state: 'attached'});
    if (expected.colour) {
        await frame(page, expected.key, expected.offset, expected.colour);
    } else {
        await page.locator(camera + ' [data-camera-gap]').filter({hasText: 'Next video at'}).waitFor();
        assert.equal(await page.locator(camera + ' video').count(), 0);
    }
    const selector = camera + (expected.colour ? ' video' : ' [data-camera-gap]');
    await page.waitForFunction(({selector, cursor}) => {
        const target = document.querySelector(selector);
        if (!target || document.querySelector('[data-r1-at-ms]')?.dataset.r1AtMs !== String(cursor)) return false;
        const exposed = () => {
            const rect = target.getBoundingClientRect();
            const x = (rect.left + rect.right) / 2, y = (rect.top + rect.bottom) / 2;
            return rect.width > 0 && rect.height > 0 && x >= 0 && y >= 0 && x < innerWidth && y < innerHeight &&
                target.contains(document.elementFromPoint(x, y));
        };
        if (!exposed()) target.scrollIntoView({behavior: 'instant', block: 'center', inline: 'nearest'});
        return exposed();
    }, {selector, cursor}, {timeout: 7000});
}

async function picture(page, theme, state) {
    if (!process.env.GS_UI_ARTIFACTS || process.env.GS_VIDEO_STEADY === '1') return;
    const folder = path.join(process.env.GS_UI_ARTIFACTS, 'r1-cameras');
    await fs.mkdir(folder, {recursive: true});
    const original = page.viewportSize();
    try {
        for (const [w, h] of Object.entries(heights)) {
            const width = Number(w);
            await page.setViewportSize({width, height: h});
            const checked = [];
            await capture(page, '[data-replay-pane="1"]', state, {theme, width, frames: evidence.frames}, folder,
                async factor => {
                    await visibleCamera(page, cameraStates[state]);
                    checked.push(factor);
                });
            assert.deepEqual(checked, [1, 2], 'Both screenshots showed the requested source and instant at ' + width);
        }
    } finally {
        await page.setViewportSize(original);
    }
}

async function exercise(browser, theme, width, height) {
    const peer = await desk(browser, {width, height, theme, savedCameraAccess: true});
    const page = peer.page;
    let reads;
    let stage = 'open';
    try {
        reads = await cameraReads(page);
        await peer.open(first.id);
        await layout(page, 'Single view');
        await choose(page, 'Desk');
        await seek(page, 1500);
        await frame(page, 'camera:Desk', 2.5, 'red');
        stage = 'paused-camera';
        await picture(page, theme, stage);
        assert.equal(reads.indices, 1);
        assert.ok(reads.assets.includes('Desk/1.mp4'));
        assert.ok(!reads.assets.includes('Mix/4.mp4'));

        await page.locator('[data-r1-speed]').selectOption('2');
        await page.locator('[data-r1-play]').click();
        await page.waitForFunction(() => {
            const video = document.querySelector('[data-replay-camera] video');
            return video && !video.paused && video.playbackRate === 2 && video.currentTime > 2.6;
        });
        await page.locator('[data-r1-play]').click();
        await seek(page, 1500);
        await frame(page, 'camera:Desk', 2.5, 'red');
        const oldVideo = await page.locator('[data-replay-camera] video').elementHandle();
        await choose(page, 'Main stream · Mix');
        await frame(page, 'program:Mix', 1.2, 'blue');
        await page.waitForFunction(el => el.paused && !el.isConnected && !el.hasAttribute('src'), oldVideo);
        await oldVideo.dispose();
        stage = 'saved-main-stream';
        await picture(page, theme, stage);
        assert.ok(reads.assets.includes('Mix/4.mp4'));

        await choose(page, 'Desk');
        await seek(page, 4500);
        await page.locator('[data-camera-gap]').filter({hasText: 'Video times overlap here.'}).waitFor();
        assert.equal(await page.locator('[data-replay-camera] video').count(), 0);
        assert.ok(!reads.assets.includes('Desk/2.mp4'));
        await seek(page, 5250);
        await frame(page, 'camera:Desk', 1.25, 'blue');
        await seek(page, 7000);
        const gap = page.locator('[data-camera-gap]');
        await gap.filter({hasText: 'Next video at'}).waitFor();
        assert.equal(await page.locator('[data-replay-camera] video').count(), 0);
        assert.ok(!reads.assets.includes('Desk/3.mp4'));
        stage = 'gap';
        await picture(page, theme, stage);
        await seek(page, 9500);
        await frame(page, 'camera:Desk', .5, 'blue');
        assert.equal(reads.indices, 1, 'Pane changes, play, pause, gaps and seeks share one index');
        if (width === 1280) {
            const previous = await page.locator('[data-replay-camera="camera:Desk"] video').elementHandle();
            reads.deny = 'Mix/4.mp4';
            const refusal = page.waitForResponse(r => new URL(r.url()).pathname === mediaPath + reads.deny && r.status() === 403);
            await layout(page, 'Cameras + graphs');
            await refusal;
            const note = 'Saved video stopped. The station denied access to a clip.';
            for (const number of [1, 2]) {
                const pane = page.locator('[data-replay-pane="' + number + '"]');
                await pane.getByText(note, {exact: true}).waitFor();
                assert.deepEqual(await pane.getByRole('status').allTextContents(), [note]);
            }
            await page.waitForFunction(() => !document.querySelector('[data-replay-camera] video'));
            await page.waitForFunction(el => el.paused && !el.isConnected && !el.hasAttribute('src'), previous);
            await previous.dispose();
            assert.equal(await page.locator('[data-r1-at-ms]').getAttribute('data-r1-at-ms'), String(first.start_ms + 9500));
            assert.equal(reads.indices, 1);
        }
        await peer.page.getByRole('button', {name: 'Close replay', exact: true}).click();
        await page.locator('[data-replay-camera] video').waitFor({state: 'detached'});
    } catch (error) {
        // Synthetic archive identities only. Distinguish an index re-read on the
        // same open from a whole archive refresh or a new connection.
        console.error('Camera lifecycle', JSON.stringify({
            theme, stage, viewport: page.viewportSize(), indexReads: reads?.indices,
            contexts: peer.contextReads, sockets: peer.socketEvents,
        }));
        throw error;
    } finally {
        await peer.close();
    }
}

async function access(browser, grant) {
    const peer = await desk(browser, {theme: 'light', width: 1280, height: 800, savedCameraAccess: grant});
    try {
        const reads = await cameraReads(peer.page, 'denied');
        const refusal = grant ? peer.page.waitForResponse(r => new URL(r.url()).pathname === indexPath && r.status() === 403)
            : Promise.resolve();
        await Promise.all([refusal, peer.open(first.id)]);
        await layout(peer.page, 'Cameras + graphs');
        const pane = peer.page.locator('[data-replay-pane="1"]');
        const note = grant ? 'The station denied access to this recording’s video.'
            : 'Saved video needs data and stream access.';
        await pane.getByText(note, {exact: true}).waitFor();
        assert.deepEqual(await pane.getByRole('status').allTextContents(), [note]);
        await peer.page.getByRole('button', {name: 'Choose view for pane 1'}).click();
        const views = peer.page.getByRole('dialog', {name: 'Choose view'}).getByLabel('View', {exact: true});
        assert.equal(await views.getByRole('option', {name: 'Desk', exact: true}).count(), 0);
        assert.equal(reads.indices, grant ? 1 : 0);
        assert.deepEqual(reads.assets, []);
    } finally {
        await peer.close();
    }
}

// A response can have valid headers even when its diagnostic body breaks
// or stalls. The camera reader has everything it needs in the status.
async function failedResponse(browser, target, status, expected, pending = false) {
    const peer = await desk(browser, {theme: 'light', width: 1280, height: 800, savedCameraAccess: true});
    const {page} = peer;
    try {
        const reads = await cameraReads(page);
        const isIndex = target === 'index';
        const pathname = isIndex ? indexPath : mediaPath + 'Desk/2.mp4';
        let requests = 0;
        await page.route(u => u.origin === 'http://127.0.0.1:43219' && u.pathname === pathname, route => {
            assert.equal(route.request().method(), 'GET');
            assert.equal(new URL(route.request().url()).search, '');
            requests++;
            return route.fulfill({status, body: 'Notebook diagnostic. HTTP 403: fixture marker.'});
        });
        await page.addInitScript(({pathname, pending}) => {
            const text = Response.prototype.text;
            window.unneededBodyReads = 0;
            Response.prototype.text = function () {
                if (this.url && new URL(this.url).pathname === pathname && !this.ok) {
                    window.unneededBodyReads++;
                    if (pending) return new Promise(() => {});
                    return Promise.reject(new TypeError('Synthetic body interrupted after headers'));
                }
                return text.call(this);
            };
        }, {pathname, pending});
        await peer.open(first.id);
        if (isIndex) {
            await layout(page, 'Cameras + graphs');
        } else {
            // The preset may open the first clip while the menu is still
            // mounting. Deny the second after a known, playable first clip.
            await layout(page, 'Single view');
            await choose(page, 'Desk');
            await seek(page, 1500);
            await frame(page, 'camera:Desk', 2.5, 'red');
            assert.deepEqual([...new Set(reads.assets)], ['Desk/1.mp4']);
            await seek(page, 5250);
        }
        const pane = page.locator('[data-replay-pane="1"]');
        await pane.getByText(expected, {exact: true}).waitFor({timeout: 5000});
        assert.deepEqual(await pane.getByRole('status').allTextContents(), [expected]);
        assert.equal(await page.evaluate(() => window.unneededBodyReads), 0);
        assert.equal(await pane.locator('video').count(), 0);
        assert.equal(requests, 1);
        if (isIndex || status === 401) {
            if (isIndex) assert.deepEqual(reads.assets, []);
            const previous = [...reads.assets];
            assert.equal(await page.getByRole('button', {name: /^Cameras \(/}).count(), 0);
            await seek(page, 9500);
            await pane.getByText(expected, {exact: true}).waitFor();
            assert.deepEqual(reads.assets, previous, 'Access loss prevents further clip reads');
            assert.equal(await pane.locator('video').count(), 0);
        } else {
            await seek(page, 9500);
            await frame(page, 'camera:Desk', .5, 'blue');
            assert.ok(reads.assets.includes('Desk/3.mp4'));
            assert.equal(reads.indices, 1, 'A missing clip does not revoke the shared index');
        }
        assert.equal(requests, 1, 'No retry after the status was received');
    } finally {
        await peer.close();
    }
}

// Check before scrolling the heading. A control can be reachable by keyboard
// even when most of its label is initially below the edge of the card.
async function readableBanner(page, opening) {
    const selector = '[data-replay-workspace]';
    const failures = [];
    const original = page.viewportSize();
    const workspace = page.locator(selector);
    const marker = workspace.getByText(/^replay\s*·\s*read only$/i);
    const name = workspace.locator('[data-replay-banner] strong').first();
    const targets = [
        name, workspace.getByRole('button', {name: 'Choose recording', exact: true}),
        workspace.getByRole('button', {name: 'Close replay', exact: true}),
        opening ? workspace.getByRole('status') : workspace.locator('[data-replay-banner] small'),
    ];
    function painted(el) {
        const range = document.createRange();
        range.selectNodeContents(el);
        const lines = [...range.getClientRects()].filter(r => r.width && r.height);
        const card = el.closest('[data-replay-banner]')?.getBoundingClientRect();
        return lines.length > 0 && lines.every(r =>
            (!card || (r.top >= card.top - 1 && r.bottom <= card.bottom + 1 &&
                r.left >= card.left - 1 && r.right <= card.right + 1)) &&
            [.05, .5, .95].every(f => el.contains(document.elementFromPoint(
                r.left + f * r.width, r.top + r.height / 2))));
    }
    for (const [width, height] of Object.entries(heights)) {
        await page.setViewportSize({width: Number(width), height});
        for (const scale of [1, 2]) {
            if (scale === 2) await large(page, selector, true, scale);
            try {
                await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
                const lines = await name.evaluate(el => {
                    const range = document.createRange();
                    range.selectNodeContents(el);
                    return range.getClientRects().length;
                });
                const label = (opening ? 'Opening ' : 'Paused ') + width + ' at ' + scale + 'x';
                if (lines > 2) failures.push(label + ' split the short title into ' + lines + ' lines');
                for (const target of [marker, ...targets]) {
                    if (!await target.evaluate(painted))
                        failures.push(label + ' initially clipped ' + await target.innerText());
                }
                for (const target of targets) {
                    await target.evaluate(el => el.scrollIntoView({behavior: 'instant', block: 'center'}));
                    if (!await marker.evaluate(painted) || !await target.evaluate(painted))
                        failures.push(label + ' clipped the marker or ' + await target.innerText());
                }
            } finally {
                if (scale === 2) await large(page, selector, false);
            }
        }
    }
    await page.setViewportSize(original);
    return failures;
}

async function emptyIndex(browser) {
    const peer = await desk(browser, {theme: 'light', width: 430, height: 932, savedCameraAccess: true});
    const {page} = peer;
    const reads = await cameraReads(page, 'empty');
    const release = reads.hold(indexPath);
    try {
        await peer.open(first.id);
        await waitFor(() => reads.indices === 1, 'Opening the recording requests its shared index');
        await page.locator('[data-replay-workspace]').getByRole('status').filter({hasText: 'Opening recording…'}).waitFor();
        const clipped = await readableBanner(page, true);
        assert.equal(await page.locator('[data-replay-camera] video').count(), 0);
        assert.deepEqual(reads.assets, []);
        release();
        await seek(page, 1500);
        clipped.push(...await readableBanner(page, false));
        assert.deepEqual(clipped, [], 'The replay banner and controls must be readable');
        assert.equal(await page.getByRole('button', {name: /^Cameras \(/}).count(), 0);
        await page.getByRole('button', {name: 'Choose view for pane 1', exact: true}).click();
        const views = page.getByRole('dialog', {name: 'Choose view'}).getByLabel('View', {exact: true});
        assert.equal(await views.getByRole('option', {name: 'Desk', exact: true}).count(), 0);
        assert.equal(reads.indices, 1);
        assert.deepEqual(reads.assets, []);
    } finally {
        release();
        await peer.close();
    }
}

// Use only a descriptor for the oversized clip. The app must reject it
// before requesting any of its bytes, then still play the next segment.
async function oversizedSegment(browser) {
    const peer = await desk(browser, {theme: 'light', width: 320, height: 568, savedCameraAccess: true});
    const {page} = peer;
    try {
        const reads = await cameraReads(page);
        let requests = 0;
        await page.route(u => u.origin === 'http://127.0.0.1:43219' && u.pathname === indexPath, route => {
            assert.equal(route.request().method(), 'GET');
            assert.equal(new URL(route.request().url()).search, '');
            requests++;
            return route.fulfill({json: {
                recording: first.id, start_ms: first.start_ms, end_ms: first.end_ms,
                clips: [
                    {...segment('Desk', 1, -1000, 5000), bytes: 64 * 1024 * 1024 + 1},
                    segment('Desk', 2, 5000, 7000),
                ],
            }});
        });
        await peer.open(first.id);
        await layout(page, 'Single view');
        await choose(page, 'Desk');
        const camera = page.locator('[data-replay-camera="camera:Desk"]');
        const message = 'Clip exceeds the 64 MiB limit.';
        await camera.getByText(message, {exact: true}).waitFor();
        assert.deepEqual(await camera.getByRole('status').allTextContents(), [message]);
        assert.deepEqual(reads.assets, []);
        assert.equal(await camera.locator('video').count(), 0);
        await seek(page, 5250);
        await frame(page, 'camera:Desk', .25, 'blue');
        assert.equal(requests, 1);
        assert.deepEqual(reads.assets, ['Desk/2.mp4']);
    } finally {
        await peer.close();
    }
}

async function failedSegment(browser) {
    const peer = await desk(browser, {theme: 'dark', width: 430, height: 932, savedCameraAccess: true});
    const {page} = peer;
    const reads = await cameraReads(page);
    reads.truncated = 'Desk/1.mp4';
    const release = reads.hold(mediaPath + reads.truncated);
    try {
        await peer.open(first.id);
        await layout(page, 'Single view');
        await choose(page, 'Desk');
        await seek(page, 1500);
        const camera = page.locator('[data-replay-camera="camera:Desk"]');
        await camera.getByRole('status').filter({hasText: 'Loading segment…'}).waitFor();
        await waitFor(() => reads.assets.includes(reads.truncated), 'The selected segment reached the held route');
        assert.equal(await camera.locator('video').count(), 0);
        release();
        await camera.getByRole('status').filter({hasText: 'The saved video changed.'}).waitFor();
        assert.equal(await camera.locator('video').count(), 0);
        await seek(page, 5250);
        await frame(page, 'camera:Desk', 1.25, 'blue');
        assert.equal(reads.indices, 1, 'A failed clip leaves the other saved segments usable');
    } finally {
        release();
        await peer.close();
    }
}

async function concurrentCameras(browser) {
    const peer = await desk(browser, {theme: 'light', width: 1280, height: 800, savedCameraAccess: true});
    const {page} = peer;
    try {
        const reads = await cameraReads(page);
        await page.addInitScript(() => {
            const revoke = URL.revokeObjectURL.bind(URL);
            window.retiredCameraUrls = new Set();
            URL.revokeObjectURL = url => { window.retiredCameraUrls.add(url); revoke(url); };
        });
        await peer.open(first.id);
        await layout(page, 'Cameras + graphs');
        await seek(page, 1500);
        const both = async () => {
            await frame(page, 'camera:Desk', 2.5, 'red');
            await frame(page, 'program:Mix', 1.2, 'blue');
            assert.equal(await page.locator('[data-replay-camera] video').count(), 2);
        };
        await both();
        const pausedVideo = await page.locator('[data-replay-camera="camera:Desk"] video').elementHandle();
        await page.waitForResponse(response => new URL(response.url()).pathname === '/api/auth/session' &&
            response.status() === 200, {timeout: 15000});
        await both();
        assert.ok(await pausedVideo.evaluate(el => el.isConnected && el.paused),
            'A refresh of the same session retains its existing paused decoder');
        await pausedVideo.dispose();
        assert.equal(reads.indices, 1, 'A routine session refresh retains this archive index');
        if (process.env.GS_VIDEO_STEADY === '1') {
            await page.waitForTimeout(6000); // Straddle multiple ordinary shell clock refreshes.
            await both();
        }
        await page.setViewportSize({width: 430, height: 932});
        await frame(page, 'camera:Desk', 2.5, 'red');
        await page.setViewportSize({width: 1280, height: 800});
        await both();
        assert.equal(reads.indices, 1);
        assert.deepEqual([...new Set(reads.assets)].sort(), ['Desk/1.mp4', 'Mix/4.mp4']);

        const videos = await page.locator('[data-replay-camera] video').elementHandles();
        const urls = await Promise.all(videos.map(el => el.getAttribute('src')));
        assert.equal(new Set(urls).size, 2);
        assert.ok(urls.every(url => url?.startsWith('blob:')));
        peer.state.denied = first.id;
        peer.closeSockets();
        await page.locator('[data-replay-workspace] [role="status"]').filter({hasText: /permission|withdrawn|access denied/i})
            .waitFor({timeout: 20000});
        for (const el of videos) {
            await page.waitForFunction(video => video.paused && !video.isConnected && !video.hasAttribute('src'), el);
            await el.dispose();
        }
        await page.waitForFunction(urls => urls.every(url => window.retiredCameraUrls.has(url)), urls);
        assert.equal(await page.locator('[data-replay-camera] video').count(), 0);
    } finally {
        await peer.close();
    }
}

function notebookFile() {
    const entry = {...segment('FileDesk', 1, -1000, 5000), file: 'shelf.mp4',
        path: 'media/video/FileDesk/shelf.mp4', kind: 'video', media_type: 'video/mp4'};
    const definitions = {
        'replay.json': localDocument().buffer.toString('base64'),
        'media/index.json': Buffer.from(JSON.stringify({version: 1, clips: [entry], video: {requested: true, recorded: true}})).toString('base64'),
        [entry.path]: clip.toString('base64'),
    };
    const makeZip = [
        'import base64, hashlib, io, json, sys, zipfile',
        'record, parts = json.load(sys.stdin)',
        'parts = {key: base64.b64decode(value) for key, value in parts.items()}',
        'manifest = {"format":"gsreplay", "version":1, "source":{"recording":record},',
        '            "entries":[{"path":key,"sha256":hashlib.sha256(value).hexdigest()} for key,value in parts.items()]}',
        'stream = io.BytesIO()',
        'with zipfile.ZipFile(stream, "w", zipfile.ZIP_STORED) as archive:',
        '    for key, value in parts.items(): archive.writestr(key, value)',
        '    archive.writestr("manifest.json", json.dumps(manifest))',
        'sys.stdout.buffer.write(stream.getvalue())',
    ].join('\n');
    return {name: 'notebook.gsreplay', mimeType: 'application/octet-stream',
        buffer: execFileSync('python3', ['-B', '-c', makeZip], {input: JSON.stringify([first.id, definitions])})};
}

async function ownFile(browser) {
    const peer = await desk(browser, {theme: 'light', width: 430, height: 932});
    const page = peer.page;
    try {
        const reads = await cameraReads(page, 'denied');
        await peer.open();
        await peer.tab('Replay');
        const file = page.locator('[data-replay-file]');
        await file.waitFor({state: 'attached'});
        if (await file.evaluate(el => el.matches('input[type=file]'))) await file.setInputFiles(notebookFile());
        else {
            const pending = page.waitForEvent('filechooser');
            await file.click();
            await (await pending).setFiles(notebookFile());
        }
        await layout(page, 'Single view');
        await choose(page, 'FileDesk');
        await seek(page, 1500);
        await frame(page, 'camera:FileDesk', 2.5, 'red');
        await seek(page, 5000);
        await page.locator('[data-camera-gap]').waitFor();
        assert.equal(await page.locator('[data-replay-camera] video').count(), 0);
        assert.equal(reads.indices, 0);
        assert.deepEqual(reads.assets, []);
    } finally {
        await peer.close();
    }
}

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY});
try {
    for (const [name, run] of [
        ['phone transport, gap and source change', () => exercise(browser, 'light', 430, 932)],
        ['desktop transport, gap and revoked second source', () => exercise(browser, 'dark', 1280, 800)],
        ['absent grant skips archive reads', () => access(browser, false)],
        ['station refuses archive index', () => access(browser, true)],
        ['expired index with an interrupted error body', () => failedResponse(browser, 'index', 401, 'Sign in to view saved video.')],
        ['expired clip with a stalled error body', () => failedResponse(browser, 'clip', 401, 'Sign in to view saved video.', true)],
        ['missing clip allows later playback', () => failedResponse(browser, 'clip', 404, 'This saved video clip is no longer available.')],
        ['temporary clip failure allows later playback', () => failedResponse(browser, 'clip', 503, 'The saved video clip could not be loaded.')],
        ['pending and empty camera index leaves the replay usable', () => emptyIndex(browser)],
        ['oversized clip skips the media read and a later clip plays', () => oversizedSegment(browser)],
        ['pending and truncated segment can be followed by a playable segment', () => failedSegment(browser)],
        ['two visible camera clocks survive resize and both decoders retire on disconnect', () => concurrentCameras(browser)],
        ['included file media uses no station reads', () => ownFile(browser)],
    ]) {
        try {
            await run();
            evidence.cases.push({name, passed: true});
        } catch (error) {
            evidence.cases.push({name, passed: false, error: error.message.slice(0, 500)});
        }
    }
    if (process.env.GS_UI_ARTIFACTS) {
        const folder = path.join(process.env.GS_UI_ARTIFACTS, 'r1-cameras');
        await fs.mkdir(folder, {recursive: true});
        await fs.writeFile(path.join(folder, 'summary.json'), JSON.stringify(evidence, null, 2) + '\n');
    }
    console.log(JSON.stringify(evidence.cases));
    assert.ok(evidence.cases.every(c => c.passed), 'Every synthetic camera workflow must pass');
    assert.ok(evidence.frames.every(f => f.ok), 'Every camera frame must fit at its measured text size');
    if (process.env.GS_UI_ARTIFACTS && process.env.GS_VIDEO_STEADY !== '1')
        assert.equal(evidence.frames.length, 3 * 2 * 2 * Object.keys(heights).length);
} finally {
    await browser.close();
}
