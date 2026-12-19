// Detached file playback with an in-memory notebook, generated camera frames and PCM samples.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import fs from 'node:fs/promises';
import path from 'node:path';
import {clip as cameraBytes} from './fixtures/saved-video/peer.mjs';
import {capture} from './fixtures/replay-workspace/screens.mjs';
import {expectFile, firstTime, notebook, portableFile, replaceFile} from './r1-portable-fixtures.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const base = new URL(process.env.GS_PREVIEW_URL || 'http://127.0.0.1:19096');
assert.ok(['localhost', '127.0.0.1', '[::1]'].includes(base.hostname), 'Use a local synthetic preview');
const shots = process.env.GS_UI_ARTIFACTS;
const frames = [];
// The generated MP4 changes colour at 2 s. Sample inside each solid span,
// clear of the transition and the fragmented H.264 stream's presentation delay.
const cameraStartMs = -400;
const cameraSelector = '[data-replay-camera="camera:Desk"] video';

function wav(durationMs) {
    const samples = durationMs * 16;
    const data = Buffer.alloc(44 + samples * 2);
    data.write('RIFF'); data.writeUInt32LE(data.length - 8, 4); data.write('WAVEfmt ', 8);
    data.writeUInt32LE(16, 16); data.writeUInt16LE(1, 20); data.writeUInt16LE(1, 22);
    data.writeUInt32LE(16000, 24); data.writeUInt32LE(32000, 28);
    data.writeUInt16LE(2, 32); data.writeUInt16LE(16, 34);
    data.write('data', 36); data.writeUInt32LE(samples * 2, 40);
    for (let i = 0; i < samples; i++) data.writeInt16LE(Math.round(512 * Math.sin(i / 12)), 44 + 2 * i);
    return data;
}

function mediaFile(title) {
    const entries = {'replay.json': Buffer.from(JSON.stringify(notebook(title)))};
    const clips = [];
    function add(kind, stream, file, from, to, bytes) {
        const path = 'media/' + kind + '/' + stream + '/' + file;
        entries[path] = bytes;
        clips.push({kind, stream, file, path, start_ms: firstTime + from, end_ms: firstTime + to,
            bytes: bytes.length, media_type: kind === 'voice' ? 'audio/wav' : 'video/mp4',
            timing: kind === 'voice' ? 'name_unix_ms_and_length' : 'name_local_time_and_last_write'});
    }
    add('video', 'Desk', '1.mp4', cameraStartMs, 4500, cameraBytes);
    add('voice', 'crew', (firstTime + 1000) + '-7.wav', 1000, 4100, wav(3100));
    add('voice', 'crew', (firstTime + 2000) + '-8.wav', 2000, 2200, wav(200));
    add('voice', 'crew', (firstTime + 4500) + '-9.wav', 4500, 4750, Buffer.from('invented invalid audio'));
    entries['media/index.json'] = Buffer.from(JSON.stringify({version: 1, clips,
        video: {recorded: true, requested: true}, voice: {recorded: true, requested: true}}));
    const archive = [
        'import base64, hashlib, io, json, sys, zipfile',
        'files = {p: base64.b64decode(b) for p, b in json.load(sys.stdin).items()}',
        'manifest = {"format":"gsreplay", "version":1, "source":{"recording":"notebook"},',
        ' "entries":[{"path":p,"bytes":len(b),"sha256":hashlib.sha256(b).hexdigest()} for p,b in files.items()]}',
        'stream = io.BytesIO()',
        'with zipfile.ZipFile(stream, "w", zipfile.ZIP_STORED) as z:',
        '    for p,b in files.items(): z.writestr(p,b)',
        '    z.writestr("manifest.json", json.dumps(manifest))',
        'sys.stdout.buffer.write(stream.getvalue())',
    ].join('\n');
    const input = JSON.stringify(Object.fromEntries(Object.entries(entries).map(([p, b]) => [p, b.toString('base64')])));
    return {name: 'notebook.gsreplay', mimeType: 'application/octet-stream',
        buffer: execFileSync('python3', ['-B', '-c', archive], {input})};
}

async function seek(page, offset) {
    const at = firstTime + offset;
    await page.locator('[data-r1-scrubber]').evaluate((el, at) => {
        el.value = String(at);
        el.dispatchEvent(new Event('input', {bubbles: true}));
    }, at);
    await page.locator('[data-r1-at-ms="' + at + '"]').waitFor();
}

async function recordedCamera(page) {
    await page.getByRole('button', {name: 'Choose layout', exact: true}).click();
    let dialog = page.getByRole('dialog');
    await dialog.getByLabel('Layouts on this device', {exact: true}).selectOption({label: 'Single view'});
    await dialog.getByRole('button', {name: 'Use layout', exact: true}).click();
    await page.getByRole('button', {name: 'Choose view for pane 1', exact: true}).click();
    dialog = page.getByRole('dialog', {name: 'Choose view'});
    await dialog.getByLabel('View', {exact: true}).selectOption({label: 'Desk'});
    await dialog.getByRole('button', {name: 'Use view', exact: true}).click();
}

async function cameraAt(page, recordingOffsetMs, colour) {
    const video = page.locator(cameraSelector);
    await video.scrollIntoViewIfNeeded();
    assert.equal(await video.getAttribute('aria-label'), 'Recorded video Desk');
    const expected = (recordingOffsetMs - cameraStartMs) / 1000;
    await page.waitForFunction(({selector, expected}) => {
        const v = document.querySelector(selector);
        return v?.src.startsWith('blob:') && v.readyState >= 2 && !v.seeking &&
            v.paused && v.muted && Math.abs(v.currentTime - expected) < .1;
    }, {selector: cameraSelector, expected});
    await page.waitForFunction(({selector, colour}) => {
        const v = document.querySelector(selector);
        if (!v || v.seeking || v.readyState < 2) return false;
        const canvas = document.createElement('canvas');
        canvas.width = canvas.height = 1;
        const ctx = canvas.getContext('2d');
        ctx.drawImage(v, 0, 0, 1, 1);
        const [red, , blue] = ctx.getImageData(0, 0, 1, 1).data;
        return colour === 'red' ? red > 150 && blue < 70 : blue > 150 && red < 70;
    }, {selector: cameraSelector, colour});
}

async function mediaEvidence(page) {
    return page.evaluate(selector => {
        const video = document.querySelector(selector);
        const voice = document.querySelector('[data-replay-voice]');
        const rect = el => el?.getBoundingClientRect().toJSON();
        let pixel;
        if (video?.readyState >= 2 && video.videoWidth) {
            const canvas = document.createElement('canvas');
            canvas.width = canvas.height = 1;
            const ctx = canvas.getContext('2d');
            ctx.drawImage(video, 0, 0, 1, 1);
            pixel = [...ctx.getImageData(0, 0, 1, 1).data];
        }
        const labels = [...(voice?.querySelectorAll('h3,p,span') ?? [])].flatMap(el => {
            const text = document.createRange();
            text.selectNodeContents(el);
            return [...text.getClientRects()].filter(r => r.width && r.height).map(r => {
                const x = r.left + r.width / 2, y = r.top + r.height / 2;
                const hit = document.elementFromPoint(x, y);
                return {box:r.toJSON(), hit:hit?.tagName, voiceOwnsCenter:hit ? voice.contains(hit) : null};
            });
        });
        return {clock:document.querySelector('[data-r1-at-ms]')?.dataset.r1AtMs,
            camera:video && {box:rect(video), pixel, blob:video.src.startsWith('blob:'), at:video.currentTime,
                ready:video.readyState, seeking:video.seeking, paused:video.paused, muted:video.muted},
            voice:rect(voice), labels};
    }, cameraSelector);
}

async function audioAt(page, speaker, offset, duration) {
    const label = 'Voice chat · speaker ' + speaker;
    const player = page.getByLabel(label, {exact: true});
    await page.waitForFunction(({label, offset, duration}) => {
        const el = [...document.querySelectorAll('[data-replay-voice] audio')].find(e => e.getAttribute('aria-label') === label);
        return el && el.src.startsWith('blob:') && el.readyState >= 2 && !el.seeking && el.paused && el.muted &&
            Math.abs(el.currentTime - offset) < .035 && Math.abs(el.duration - duration) < .025;
    }, {label, offset, duration});
    return {handle: await player.elementHandle(), url: await player.getAttribute('src')};
}

async function retired(page, {handle, url}) {
    await page.waitForFunction(el => !el.isConnected && el.paused && el.muted && !el.hasAttribute('src'), handle);
    await page.waitForFunction(url => window.retiredRecordedMedia.has(url), url);
    await handle.dispose();
}

async function exercise(browser, theme, width, height) {
    const context = await browser.newContext({viewport: {width: 1280, height: 800}, colorScheme: theme,
        timezoneId: 'America/New_York', serviceWorkers: 'block'});
    const page = await context.newPage();
    const requests = [], errors = [];
    try {
        await context.addInitScript(({theme, origin}) => {
            if (location.origin !== origin) return;
            localStorage.setItem('gs_theme_preset', theme === 'light' ? 'light' : 'default');
            localStorage.setItem('navigation-style', 'sidebar');
            const revoke = URL.revokeObjectURL.bind(URL);
            window.retiredRecordedMedia = new Set();
            URL.revokeObjectURL = url => { window.retiredRecordedMedia.add(url); revoke(url); };
        }, {theme, origin: base.origin});
        await context.route('**/*', route => {
            const r = route.request(), u = new URL(r.url());
            if (['blob:', 'data:'].includes(u.protocol)) return route.continue();
            if (r.method() === 'GET' && u.origin === base.origin && !u.pathname.startsWith('/api') &&
                (['document', 'stylesheet', 'script', 'font', 'image'].includes(r.resourceType()) ||
                 u.pathname.startsWith('/assets/') || u.pathname === '/wasm/groundstation_frontend_bg.wasm'))
                return route.continue();
            requests.push(r.method() + ' ' + u.pathname);
            return route.abort();
        });
        await context.routeWebSocket('**/*', socket => {
            if (new URL(socket.url()).pathname !== '/_dioxus') requests.push('WebSocket ' + socket.url());
            socket.close();
        });
        page.on('pageerror', e => errors.push(e.message));
        await page.goto(new URL('/preview', base).href);
        await page.getByText('Demo mode — no station connected', {exact: true}).waitFor();
        const mission = page.getByTestId('live-camera-needs-station');
        if (!await mission.count())
            await page.locator('nav[aria-label="Mission navigation"] a[aria-label="Mission Live"]').first().click();
        await mission.waitFor();
        await page.getByTestId('live-voice-needs-station').waitFor();
        await page.getByText(/This bundle has no recorded camera video/).waitFor();
        assert.equal(await page.locator('[data-testid=recorded-media] audio, [data-testid=recorded-media] video').count(), 0);
        await page.getByLabel('Open replay file').setInputFiles(mediaFile('Media notebook'));
        await expectFile(page, 'Media notebook');
        await page.setViewportSize({width, height});
        await recordedCamera(page);
        const voice = page.locator('[data-replay-voice]');
        const snap = async state => {
            if (!shots) return;
            await voice.scrollIntoViewIfNeeded();
            if (width === 320 && (state === 'voice-before' || state === 'voice-overlap')) {
                const file = path.join(shots, [state, theme, width, '1x'].join('-') + '.json');
                await fs.writeFile(file, JSON.stringify(await mediaEvidence(page), null, 2) + '\n');
            }
            await capture(page, '[data-replay-voice]', state, {theme, width, frames}, shots);
        };
        const nextVoice = '07:00:01.000 PM';
        await voice.getByText('Next voice at ' + nextVoice, {exact: true}).waitFor();
        await snap('voice-before');
        await seek(page, 999);
        assert.equal(await voice.locator('audio').count(), 0);
        await cameraAt(page, 999, 'blue');
        await seek(page, 1000);
        assert.equal(await page.locator('[data-r1-at-ms]').innerText(), nextVoice,
            'the announced burst starts at the time shown by the replay clock');
        const first = await audioAt(page, 7, 0, 3.1);
        await seek(page, 2100);
        const other = await audioAt(page, 8, .1, .2);
        await voice.getByText('Voice chat · speaker 7', {exact: true}).waitFor();
        await voice.getByText('Voice chat · speaker 8', {exact: true}).waitFor();
        assert.equal(await voice.locator('audio').count(), 2);
        await page.waitForFunction(el => el.paused && el.muted && Math.abs(el.currentTime - 1.1) < .035, first.handle);
        await cameraAt(page, 2100, 'red');
        await snap('voice-overlap');
        if (shots && theme === 'dark' && width === 1280)
            await page.screenshot({path: path.join(shots, 'recorded-media.png')});
        await seek(page, 2200);
        await retired(page, other);
        await seek(page, 2500);
        await page.locator('[data-r1-speed]').selectOption('2');
        await page.locator('[data-r1-play]').click();
        await page.waitForFunction(el => !el.paused && !el.muted && el.playbackRate === 2 && el.currentTime > 1.52, first.handle);
        await page.locator('[data-r1-play]').click();
        await page.waitForFunction(el => el.paused && el.muted, first.handle);
        await seek(page, 1100);
        await page.locator('[data-r1-speed]').selectOption('8');
        await first.handle.evaluate(el => el.addEventListener('playing', () => {
            window.fastVoiceMuted = !el.paused && el.muted && el.playbackRate === 8;
            Object.defineProperty(document, 'hidden', {configurable: true, value: true});
            Object.defineProperty(document, 'visibilityState', {configurable: true, value: 'hidden'});
            document.dispatchEvent(new Event('visibilitychange'));
        }, {once: true}));
        await page.locator('[data-r1-play]').click();
        await page.waitForFunction(el => document.hidden && window.fastVoiceMuted && el.paused && el.muted, first.handle);
        await page.getByRole('button', {name: 'Play', exact: true}).waitFor();
        await page.evaluate(() => {
            delete document.hidden;
            delete document.visibilityState;
            document.dispatchEvent(new Event('visibilitychange'));
        });
        await seek(page, 4100);
        await retired(page, first);
        await voice.getByText('Next voice at 07:00:04.500 PM', {exact: true}).waitFor();
        await seek(page, 4500);
        await voice.getByText('This voice clip could not be played.', {exact: true}).waitFor();
        await snap('voice-invalid');
        await seek(page, 4750);
        await voice.getByText('No recorded voice at this time.', {exact: true}).waitFor();
        await snap('voice-after');
        await seek(page, 1400);
        const previous = await audioAt(page, 7, .4, 3.1);
        await replaceFile(page, portableFile('Quiet notebook'));
        await expectFile(page, 'Quiet notebook');
        await retired(page, previous);
        assert.equal(await voice.count(), 0);
        await replaceFile(page, mediaFile('New media notebook'));
        await expectFile(page, 'New media notebook');
        await seek(page, 1500);
        const last = await audioAt(page, 7, .5, 3.1);
        assert.notEqual(last.url, previous.url);
        await page.locator('[data-r1-play]').click();
        await page.waitForFunction(el => !el.paused && !el.muted, last.handle);
        await page.locator('[data-replay-close]').click();
        await page.getByText('Demo mode — no station connected', {exact: true}).waitFor();
        await retired(page, last);
        assert.deepEqual(errors, []);
        assert.deepEqual(requests, [], 'No station, external or live-media requests');
    } catch (error) {
        if (shots) {
            await mediaEvidence(page).then(evidence => fs.writeFile(
                path.join(shots, 'recorded-media-failure-' + width + '.json'), JSON.stringify(evidence, null, 2) + '\n',
            )).catch(() => {});
            await page.screenshot({path: path.join(shots, 'recorded-media-failure-' + width + '.png')}).catch(() => {});
        }
        throw error;
    } finally {
        await context.close();
    }
}

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY});
try {
    if (shots) await fs.mkdir(shots, {recursive: true});
    for (const theme of ['light', 'dark'])
        for (const [width, height] of [[320, 568], [375, 667], [430, 932], [1280, 800]])
            await exercise(browser, theme, width, height);
    if (shots) {
        await fs.writeFile(path.join(shots, 'recorded-voice.json'), JSON.stringify(frames, null, 2) + '\n');
        assert.equal(frames.length, 64);
        assert.ok(frames.every(frame => frame.ok), 'Recorded voice fits both text scales');
    }
    console.log('PASS: synthetic file camera and overlapping voice follow one cursor, gaps and replacements release media, demo stays offline');
} finally {
    await browser.close();
}
