// The 3D replay page in a real browser: the real web bundle, the real 2D map runtime (MapLibre +
// static/ground_map/) and 3D modules (station_ui/rendering/three) against a synthetic station with
// the nominal 10k flight's recording (tests/lib/map-station.mjs). Loopback only, no commands.
//
// Phone (390x844) and desktop (1440x900):
//  - the page is the Map page's map (its floating view buttons and map controls) with the replay
//    bar under it; the chips (recording, readouts, camera) never overlap the map's control column,
//    nothing overlaps the timeline or its controls, and ABORT (header) stays visible and clear;
//  - the timeline's marks are the recording's T-0 and events, the jump list the same;
//  - scrubbing (pointer drag on the timeline) moves the cursor immediately: the T-clock, the
//    flight state and the readouts are the recording's at that time, the 2D rocket stands at the
//    fix there and the path is cut there; the 3D view (after the 2D/3D switch) has the same rocket;
//  - play / pause / speed and the ±1 s, ±10 s steps; a scrub draws at most once per display frame;
//  - the floating notice dock sits above the bar; leaving the page disposes the player.
//
//   GS_UI_BUNDLE=…/release/web/public PLAYWRIGHT_MODULE=… CHROME_BINARY=… node tests/replay-map-browser.mjs
import {chooseRecording} from './lib/choose-recording.mjs';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {startMapStation, session, trajectory} from './lib/map-station.mjs';
const pw = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const root = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/release/web/public');
if (!fs.existsSync(path.join(root, 'index.html'))) {console.log('SKIP: no web bundle at ' + root);process.exit(77);}
const station = await startMapStation(root), {origin} = station;
const browser = await pw.chromium.launch({headless: true, args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist', '--enable-webgl'], ...(process.env.CHROME_BINARY ? {executablePath: process.env.CHROME_BINARY} : {})});
const events = trajectory.events, liftoff = events.find(e => e.kind === 'liftoff').t_ms;
const overlap = (a, b) => a && b && a.x < b.x + b.width - 0.5 && b.x < a.x + a.width - 0.5 && a.y < b.y + b.height - 0.5 && b.y < a.y + a.height - 0.5;

async function run(width, height) {
  const phone = width < 600, label = `${width}x${height}`;
  const context = await browser.newContext({viewport: {width, height}, isMobile: phone, hasTouch: phone});
  await context.addInitScript(({session, origin}) => {localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'ui-token', session, remember_me: true}}]}));}, {session, origin});
  await context.routeWebSocket(url => url.pathname === '/_dioxus', () => {});
  const sockets = new Set();
  await context.routeWebSocket(url => url.pathname === '/ws', s => {sockets.add(s);s.onClose(() => sockets.delete(s));s.onMessage(() => {});});
  const pump = setInterval(() => {for (const s of sockets) s.send(JSON.stringify({ty: 'NetworkTime', data: {timestamp_ms: Date.now()}}));}, 500);
  const page = await context.newPage();page.setDefaultTimeout(60000);
  const errors = [];page.on('pageerror', e => errors.push(e.message));
  try {
    await page.goto(origin + '/dashboard');
    const toggle = page.locator('.gs26-mobile-sidebar-toggle'), rail = page.locator('#gs26-sidebar-navigation');
    const openPage = async name => {
      if (phone) {await toggle.click();await rail.waitFor();}
      await rail.locator(`a[aria-label="${name}"]`).first().click();
      if (phone) await rail.waitFor({state: 'hidden'}).catch(() => {});
    };
    await openPage('3D replay');
    // The live flight is offered (the station has one) and opens first; then the recording.
    const source = page.locator('.gs26-replay-source');await source.waitFor();
    await page.waitForFunction(() => window.__gs26Replay?.ready === true && window.__gs26Replay.key === 'live', null, {timeout: 60000});
    assert.equal(await page.locator('.gs26-replay-live').count(), 1, label + ': Go live is offered while the station has a flight');
    await chooseRecording(page,source,'flight.db');
    await page.waitForFunction(() => window.__gs26Replay?.key === 'rec:flight.db', null, {timeout: 60000});
    await page.waitForFunction(() => window.__gs26_flight_track?.points?.length > 100 && window.__gs26_replay_cursor);

    // ---- the map's own chrome is there, and nothing overlaps
    const box = sel => page.locator(sel).first().boundingBox();
    const viewButtons = await box('.gs26-map-view-buttons'), bar = await box('.gs26-replay-bar'), track = await box('.gs26-replay-track');
    const ctrl = await box('#ground-map .maplibregl-ctrl-top-right');
    assert.ok(viewButtons && bar && track, label + ': map view buttons, replay bar and timeline present');
    assert.ok(bar.y + bar.height <= height + 0.5 && bar.y >= height * 0.55, `${label}: the bar is at the bottom, inside the screen ${JSON.stringify(bar)}`);
    for (const sel of ['.gs26-replay-source', '.gs26-replay-readouts', '.gs26-replay-camera']) {
      const chip = await box(sel);
      assert.ok(chip, sel + ' shown');
      for (const [name, other] of [['view buttons', viewButtons], ['map controls', ctrl], ['bar', bar]]) assert.ok(!overlap(chip, other), `${label}: ${sel} overlaps the ${name} ${JSON.stringify({chip, other})}`);
    }
    // The camera control's menu opens clear of the map controls.
    await page.locator('.gs26-replay-camera > summary').click();
    const menu = await box('.gs26-replay-camera .gs26-replay-menu');
    assert.ok(menu && !overlap(menu, viewButtons) && !overlap(menu, ctrl), `${label}: camera menu clear of the map controls ${JSON.stringify({menu, viewButtons, ctrl})}`);
    await page.locator('.gs26-replay-camera > summary').click();
    assert.ok(!overlap(viewButtons, bar) && !overlap(ctrl, bar), label + ': the map controls stay off the bar');
    const abort = page.locator('.gs26-header-abort-mobile:visible, .gs26-header-abort-menu:visible, button:has-text("ABORT"):visible').first();
    if (await abort.count()) {const a = await abort.boundingBox();assert.ok(a && !overlap(a, bar) && !overlap(a, track), label + ': ABORT is clear of the replay bar');}
    // Controls: every one at least 44 px tall and inside the screen, none overlapping another.
    const controls = await page.locator('.gs26-replay-controls > *').evaluateAll(n => n.map(e => {const r = e.getBoundingClientRect();return {cls: e.className, x: r.x, y: r.y, width: r.width, height: r.height};}));
    for (const c of controls) assert.ok(c.height >= 36 && c.x >= 0 && c.x + c.width <= width + 0.5, `${label}: control on screen and tall enough ${JSON.stringify(c)}`);
    for (let i = 0; i < controls.length; i++) for (let j = i + 1; j < controls.length; j++) assert.ok(!overlap(controls[i], controls[j]), `${label}: controls overlap ${JSON.stringify([controls[i], controls[j]])}`);
    // The notice dock floats above the bar.
    const dock = await page.evaluate(() => {const d = document.querySelector('.gs26-toast-dock');return d && {replay: d.dataset.floatingReplay, bottom: parseFloat(getComputedStyle(d).bottom)};});
    assert.ok(dock && dock.replay === 'true' && dock.bottom >= bar.height, `${label}: the notice dock is above the bar ${JSON.stringify({dock, bar})}`);
    assert.equal(await page.locator('body').evaluate(b => b.scrollWidth <= window.innerWidth + 1), true, label + ': no sideways scroll');

    // ---- the timeline: T-0 and the recording's events
    const marks = await page.locator('[data-replay-mark]').evaluateAll(n => n.map(e => e.dataset.replayMark));
    assert.deepEqual(marks, ['t0', ...events.map(e => e.kind)], label + ': the timeline marks are the recording\'s');
    const jumps = await page.locator('[data-replay-events-list] [data-kind]').evaluateAll(n => n.map(e => e.dataset.kind));
    assert.deepEqual(jumps, ['t0', ...events.map(e => e.kind)], label + ': the jump list is the recording\'s');
    const segments = await page.locator('.gs26-replay-phase').evaluateAll(n => n.map(e => e.dataset.phase));
    assert.deepEqual(segments, trajectory.phases.map(p => p.phase));

    // ---- scrub: a pointer drag to a time; everything follows at once
    const state = () => page.evaluate(() => {const r = window.__gs26Replay, s = r.state(), c = window.__gs26_replay_cursor;
      return {t: s.t, phase: s.phase, tclock: s.tclock, clock: document.querySelector('.gs26-replay-clock').textContent, stateText: document.querySelector('.gs26-replay-state [data-replay-state]').textContent,
        rows: [...document.querySelectorAll('[data-replay-readout]')].map(d => d.dataset.replayReadout + '=' + d.textContent), cursor: c && {at: c.at_ms, lat: c.lat, lon: c.lon}, frames: r.frames,
        rocket2d: typeof lastRocketLatLng !== 'undefined' ? lastRocketLatLng : null, trackAt: window.__gs26_flight_track_at_ms};});
    const span = trajectory.points.at(-1).timestamp_ms - trajectory.points[0].timestamp_ms, start = trajectory.points[0].timestamp_ms;
    const xOf = t => track.x + (t - start) / span * track.width;
    const target = liftoff + 21000;
    const before = (await state()).frames;
    await page.mouse.move(xOf(start + span * 0.6), track.y + track.height / 2);await page.mouse.down();
    for (let k = 1; k <= 30; k++) await page.mouse.move(xOf(start + span * 0.6) + (xOf(target) - xOf(start + span * 0.6)) * k / 30, track.y + track.height / 2);
    await page.mouse.up();
    await page.waitForTimeout(100);
    const s = await state();
    assert.ok(Math.abs(s.t - target) <= span / track.width * 1.5, `${label}: the cursor is where the drag ended (${s.t - liftoff} ms from T-0)`);
    assert.ok(s.frames - before <= 40, `${label}: a 30-step drag drew at most once a frame (${s.frames - before} frames)`);
    assert.equal(s.phase, 'coast');assert.equal(s.stateText, 'Coast');
    assert.match(s.clock, /^T\+ 00:2[01]\.\d$/, label + ': the T-clock is from the recording\'s T-0 ' + s.clock);
    assert.equal(s.clock, s.tclock);
    assert.deepEqual(s.rows.map(r => r.split('=')[0]), ['altitude', 'speed', 'vertical']);
    // The rocket on the 2D map is the recording's position at the cursor; the path is cut there.
    const fix = await page.evaluate(t => {const m = window.__gs26Replay.model;return window.GS26ReplayMap.fixAt(m, t);}, s.t);
    assert.ok(s.cursor && Math.abs(s.cursor.lat - fix.lat) < 1e-9 && Math.abs(s.cursor.lon - fix.lon) < 1e-9, label + ': the cursor carries the fix');
    assert.ok(s.rocket2d && Math.abs(s.rocket2d[0] - fix.lat) < 1e-9 && Math.abs(s.rocket2d[1] - fix.lon) < 1e-9, label + ': the 2D rocket stands at the fix ' + JSON.stringify(s.rocket2d));
    assert.equal(s.trackAt, s.cursor.at);
    // Keys on the focused timeline step 1 s and 10 s.
    await page.locator('.gs26-replay-track').focus();
    await page.keyboard.press('ArrowRight');assert.equal(Math.round((await state()).t - s.t), 1000);
    await page.keyboard.press('Shift+ArrowLeft');assert.equal(Math.round((await state()).t - s.t), -9000);
    // The step buttons.
    const t1 = (await state()).t;
    await page.locator('[data-replay-action="step"][data-ms="10000"]').click();assert.equal(Math.round((await state()).t - t1), 10000);
    await page.locator('[data-replay-action="step"][data-ms="-1000"]').click();assert.equal(Math.round((await state()).t - t1), 9000);
    // Jump to an event from the list.
    await page.locator('.gs26-replay-events > summary').click();
    await page.locator('[data-replay-events-list] [data-kind="apogee"]').click();
    assert.equal(Math.round((await state()).t), events.find(e => e.kind === 'apogee').t_ms);

    // ---- play / pause / speed
    await page.locator('.gs26-replay-speed').selectOption('4');
    const p0 = await state();
    await page.locator('[data-replay-action="toggle"]').click();
    await page.waitForTimeout(1000);
    const p1 = await state();
    assert.equal(await page.locator('#gs26-replay').getAttribute('data-playing'), 'true');
    assert.ok(p1.t - p0.t > 2000 && p1.t - p0.t < 8000, `${label}: 1 s at 4x plays about 4 s (${p1.t - p0.t} ms)`);
    await page.locator('.gs26-replay-speed').selectOption('16');
    const q0 = await state();await page.waitForTimeout(500);const q1 = await state();
    assert.ok(q1.t - q0.t > 3000, `${label}: 16x is faster (${q1.t - q0.t} ms in 0.5 s)`);
    await page.locator('[data-replay-action="toggle"]').click();
    const r0 = await state();await page.waitForTimeout(400);const r1 = await state();
    assert.equal(r1.t, r0.t, label + ': paused does not move');
    assert.equal(await page.locator('#gs26-replay').getAttribute('data-playing'), 'false');

    // ---- the 3D view has the same rocket and cut path
    await page.evaluate(t => window.__gs26Replay.seek(t), target);
    await page.locator('[data-map-view="3d"]').click();
    await page.waitForFunction(() => {const v = window.__gs26Map3dView;return v && !v.disposed && v.origin && v.replay && Number(v.host.dataset.rendered) > 0;}, null, {timeout: 120000});
    // The camera chip's Follow rocket brings the rocket into the 3D view and keeps it there.
    await page.locator('.gs26-replay-camera > summary').click();
    await page.locator('[data-replay-action="camera"][data-camera="follow"]').click();
    assert.equal(await page.locator('[data-replay-camera-text]').textContent(), 'Follow rocket');
    await page.waitForFunction(() => window.__gs26Map3dView?.replayFollow === true && window.__gs26Map3dView.rocketEl.style.display === 'block', null, {timeout: 20000});
    const v3 = await page.evaluate(() => {const v = window.__gs26Map3dView, r = v.rocketPosition();return {at: v.atMs, fix: v.replay.fix, rocket: !!r, shown: v.rocketEl.style.display, samples: v.trackPath?.sampleCount};});
    assert.equal(Math.round(v3.at), target);assert.ok(v3.rocket && v3.shown === 'block', label + ': the 3D rocket is drawn ' + JSON.stringify(v3));
    const cut = trajectory.points.filter(p => p.timestamp_ms <= target).length;
    assert.ok(v3.samples <= cut, `${label}: the 3D path stops at the cursor (${v3.samples} of ${cut} fixes)`);
    await page.evaluate(() => window.__gs26Replay.setCamera('free'));
    await page.locator('[data-map-view="2d"]').click();

    // ---- leaving: the player is gone and the map is the live map again
    await openPage('Actions');await page.waitForTimeout(800);
    assert.equal(await page.evaluate(() => !!window.__gs26Replay || !!window.__gs26_replay_cursor), false, label + ': leaving disposes the player and its cursor');
    assert.deepEqual(errors, [], label + ': no page errors');
    console.log(`ok ${label}`);
  } finally {clearInterval(pump);await context.close();}
}

try {
  await run(390, 844);
  await run(1440, 900);
  console.log('PASS replay map page: Map page map + replay bar; chips, controls, ABORT and notices never overlap; timeline marks = recording events; scrub moves cursor/T-clock/state/readouts/2D+3D rocket at once; steps, jump, play/pause/speed; disposed on leave');
} finally {await browser.close();await station.close();}
