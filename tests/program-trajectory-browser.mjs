// Mission Live's trajectory view (docs/media-and-dashboard.md, "Trajectory"): the real programme
// page against a scripted flight at 430x932 and 1440x900, loopback only, synthetic data.
//
// Before liftoff the layout stays; once the rocket is off the ground the trajectory shows beside
// the camera (side by side wide, stacked on a phone, the whole area without a camera); the flown
// path grows with the samples, the station's prediction is drawn only beyond them and eases from
// one to the next; apogee, drogue and main appear when observed (predicted ones ghosted first);
// a two-stage configuration draws two tracks; the view does not draw while nothing changes.
//
//   PLAYWRIGHT_MODULE=… CHROME_BINARY=… node tests/program-trajectory-browser.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');

const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=', 'base64');
const files = {
  '/program': 'station_ui/pages/program.html', '/assets/program-art.js': 'station_ui/scripts/program-art.js',
  '/assets/stream-sequence-visuals.js': 'station_ui/scripts/stream-sequence-visuals.js', '/assets/stay-awake.js': 'station_ui/scripts/stay-awake.js',
  '/assets/hls.min.js': 'station_ui/vendor/hls.min.js',
};
for (const name of ['three.module.js', 'three.core.js', 'terrain.js', 'replay-scene.js', 'trajectory-view.js', 'trajectory-path.js']) files['/assets/three/' + name] = 'station_ui/rendering/three/' + name;
// The live camera of stream-surface-teardown-browser.mjs: a sliding playlist over a looped H.264 clip.
const hlsDir = 'tests/fixtures/stream-teardown-hls', segmentFile = fs.readFileSync(hlsDir + '/segments.m4s'), segments = [];
for (let at = 0, start = 0; at < segmentFile.length;) {
  const size = segmentFile.readUInt32BE(at), type = segmentFile.toString('latin1', at + 4, at + 8);
  if (type === 'styp' && at > start) { segments.push(segmentFile.subarray(start, at)); start = at; }
  at += size; if (at >= segmentFile.length) segments.push(segmentFile.subarray(start));
}
function playlist() {
  const n = Math.floor(Date.now() / 2000), first = n - 5, lines = ['#EXTM3U', '#EXT-X-VERSION:7', '#EXT-X-TARGETDURATION:2', '#EXT-X-MEDIA-SEQUENCE:' + first,
    '#EXT-X-DISCONTINUITY-SEQUENCE:' + Math.floor(first / segments.length), '#EXT-X-MAP:URI="/hls/init.mp4"'];
  for (let k = first; k < n; k++) { if (k > first && k % segments.length === 0) lines.push('#EXT-X-DISCONTINUITY'); lines.push('#EXT-X-PROGRAM-DATE-TIME:' + new Date(k * 2000).toISOString(), '#EXTINF:2.000,', '/hls/seg.m4s?k=' + k); }
  return lines.join('\n') + '\n';
}

// The scripted flight, in the station's reply shape (docs/backend-contract.md, programme trajectory).
const pad = {lat: 43, lon: -78.8, alt_m: 180};
const M_PER_DEG = 111320, cosLat = Math.cos(pad.lat * Math.PI / 180);
const geo = (e, n, u) => ({lat: pad.lat + n / M_PER_DEG, lon: pad.lon + e / (M_PER_DEG * cosLat), alt_m: pad.alt_m + u});
const oneStage = {liftoff_altitude_m: 30, stages: [{id: 'stage-1', label: 'Single stage', separates: false, tracked: false}],
  events: [{id: 'recovery-0', kind: 'drogue', label: 'Reefed Parachute', stage_id: 'stage-1', deploy_altitude_m: null}, {id: 'recovery-1', kind: 'main', label: 'Main Parachute', stage_id: 'stage-1', deploy_altitude_m: 457.2}]};
const twoStage = {liftoff_altitude_m: 30, events: [], stages: [{id: 'booster', label: 'Booster', separates: true, tracked: true}, {id: 'sustainer', label: 'Sustainer', separates: false, tracked: false}]};
let flight, requests;
function reset(withCamera) {
  flight = {phase: 'Armed', cycle: 0, points: [], events: [], predicted: null, config: oneStage, withCamera};
  requests = new Set();
}
function trajectoryReply(after) {
  if (!flight.cycle) return null;
  const [cycle, seq] = String(after || '').split('.').map(Number), fresh = cycle !== flight.cycle;
  return {schema: 'gs26.program_trajectory', version: 1, cycle: flight.cycle, reset: fresh, cursor: `${flight.cycle}.${flight.points.length}`,
    config: flight.config, pad, points: flight.points.slice(fresh ? 0 : seq), events: flight.events, predicted: flight.predicted};
}
const broadcast = {label: 'Trajectory fixture', layout: 'hero', featured_stream_id: 'pad', hidden_stream_ids: [], delay_seconds: 1, replay: null, comms_audio_enabled: false, commentary_audio_enabled: false, tiles: []};
const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://localhost'), p = url.pathname;
  requests.add(p);
  const json = data => { res.setHeader('Content-Type', 'application/json'); res.end(JSON.stringify(data)); };
  if (files[p]) { res.setHeader('Content-Type', p === '/program' ? 'text/html' : 'text/javascript'); res.end(fs.readFileSync(files[p])); return; }
  if (p.startsWith('/tiles/')) { res.setHeader('Content-Type', 'image/png'); res.end(png); return; }
  if (p === '/hls/pad.m3u8') { res.setHeader('Content-Type', 'application/vnd.apple.mpegurl'); res.end(playlist()); return; }
  if (p === '/hls/init.mp4' || p === '/hls/seg.m4s') { res.setHeader('Content-Type', 'video/mp4'); res.end(p === '/hls/init.mp4' ? fs.readFileSync(hlsDir + '/init.mp4') : segments[((Number(url.searchParams.get('k')) % segments.length) + segments.length) % segments.length]); return; }
  if (p === '/api/media-assets/program/state') {
    return json({server_now_ms: Date.now(), broadcast, streams: flight.withCamera ? [{id: 'pad', label: 'Pad camera', url: '/hls/pad.m3u8'}] : [],
      telemetry: {phase: flight.phase, test_fire_mode: false, profile: 'flight', stats: [], cycle_seconds: 5, stats_per_page: 3, t_clock: 'T+ 00:10'},
      diagram_topology: null, studio: null, vehicle_geometry_hash: null,
      trajectory: url.searchParams.has('trajectory_after') ? trajectoryReply(url.searchParams.get('trajectory_after')) : null});
  }
  if (p === '/api/media-assets/program/audio') return json({enabled: false, generation: 1, cursor: 0, frames: []});
  if (p.startsWith('/assets/')) { res.setHeader('Content-Type', 'text/javascript'); res.end(''); return; }
  res.statusCode = 404; res.end();
});
await new Promise(r => server.listen(0, '127.0.0.1', r));
const origin = `http://127.0.0.1:${server.address().port}`;
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--autoplay-policy=no-user-gesture-required']});

// A 200 m/s climb drifting east, in flight time `s` seconds; real time stamps (the page eases between them).
const G = 9.81, arc = s => [30 * s, 5 * s, Math.max(0, 200 * s - G * s * s / 2)];
let clock = 0;
function sample(s, track) { const g = geo(...arc(s)); flight.points.push({t_ms: Date.now(), lat: g.lat, lon: g.lon, alt_m: g.alt_m, ...(track ? {track} : {track: 'stage-1'})}); }
function event(id, kind, label, stage = 'stage-1') { const last = flight.points.at(-1); flight.events.push({id, kind, label, stage_id: stage, t_ms: last.t_ms, lat: last.lat, lon: last.lon, alt_m: last.alt_m}); }
function predict(version, bias = 0) {
  const now = Date.now(), s0 = clock, points = [], events = [];
  for (let i = 0; i <= 60; i++) { const s = s0 + i; const [e, n, u] = arc(s); const g = geo(e + bias * i, n, Math.max(0, u)); points.push({t_ms: now + i * 1000, lat: g.lat, lon: g.lon, alt_m: g.alt_m}); }
  const at = (kind, s) => { const [e, n, u] = arc(s); events.push({kind, t_ms: now + (s - s0) * 1000, ...geo(e, n, Math.max(0, u))}); };
  at('apogee', 200 / G); at('drogue', 200 / G + 1.2); at('main', 36);
  flight.predicted = {computed_ms: version, points, events};
}
async function climb(page, seconds, step = 0.8) {
  const end = clock + seconds;
  while (clock < end) { clock += step; sample(clock); await page.waitForTimeout(200); }
}

async function run(viewport, expected) {
  reset(true); clock = 0;
  const context = await browser.newContext({viewport, isMobile: viewport.width < 600, hasTouch: viewport.width < 600});
  const page = await context.newPage(); page.setDefaultTimeout(30000);
  const errors = []; page.on('pageerror', e => errors.push(e.message));
  await page.goto(origin + '/program?ticket=fixture');
  const mode = () => page.evaluate(() => window.gsProgramTrajectory?.mode() || '');
  const stats = () => page.evaluate(() => window.gsProgramTrajectory?.stats());
  await page.waitForFunction(() => { const v = document.querySelector('video[data-stream-id=pad]'); return v && v.readyState >= 2 && v.style.opacity === '1'; }, null, {timeout: 30000}).catch(async e => {
    console.log(await page.evaluate(() => { const v = document.querySelector('video'); return {status: document.querySelector('#status').textContent, v: v && {r: v.readyState, o: v.style.opacity, p: v.paused, e: v.error?.message}}; }), errors);
    throw e;
  });

  // Before liftoff: the current layout, no trajectory, the view not even loaded.
  await page.waitForTimeout(1200);
  assert.equal(await mode(), '', 'armed: layout unchanged');
  assert(!requests.has('/assets/three/trajectory-view.js'), 'nothing loaded before a flight');
  // Launch, still on the pad (under the station's 30 m): the layout stays.
  flight.phase = 'Launch'; flight.cycle = 1; sample(0); sample(0.05);
  await page.waitForTimeout(1500);
  assert.equal(await mode(), '', 'launch at the pad: layout unchanged');
  // Off the ground: the trajectory beside the camera.
  await climb(page, 2.4);
  await page.waitForFunction(m => window.gsProgramTrajectory?.mode() === m, expected, {timeout: 10000}).catch(async e => { console.log([...requests], errors, await page.evaluate(() => { try { return [!!trj.mod, !!trj.model, trj.model?.altitudeAbovePad(), trj.model?.cycle, trj.model?.cursor, [...(trj.model?.tracks.keys()||[])], programPhase(state.telemetry).phase, scene(), trajectoryMode()]; } catch (e) { return String(e.stack); } })); throw e; });
  await page.locator('#trajectory-scene canvas').waitFor();
  const scene = await page.locator('#trajectory-scene').boundingBox(), video = await page.locator('#stage').boundingBox();
  if (expected === 'side') assert(scene.x + scene.width <= video.x + 1 && Math.abs(scene.y - video.y) < 2, 'side by side ' + JSON.stringify({scene, video}));
  else assert(scene.y + scene.height <= video.y + 1 && Math.abs(scene.x - video.x) < 2, 'stacked ' + JSON.stringify({scene, video}));
  assert(scene.width > 150 && scene.height > 150 && video.width > 150, 'both usable');
  assert.equal(await page.locator('video[data-stream-id=pad]').evaluate(v => v.style.opacity), '1', 'the camera keeps playing');
  flight.phase = 'InFlight';

  // The flown path grows with the samples.
  await page.waitForFunction(() => window.gsProgramTrajectory.stats()?.stages['stage-1']?.flown > 1);
  const before = (await stats()).stages['stage-1'].flown;
  await climb(page, 3.2);
  await page.waitForTimeout(800);
  const grown = await stats();
  assert(grown.stages['stage-1'].flown > before, `the path grows (${before} -> ${grown.stages['stage-1'].flown})`);
  assert(grown.stages['stage-1'].flownShown > 1, 'drawn');

  // The prediction: beyond the last real point, eased from one to the next, events ghosted.
  predict(1);
  await page.waitForFunction(() => window.gsProgramTrajectory.stats()?.stages['stage-1']?.predicted > 2);
  let s = await stats();
  const lastReal = flight.points.at(-1).t_ms;
  assert(s.stages['stage-1'].predictedStartT <= lastReal + 1 && s.stages['stage-1'].predictedStartT >= flight.points.at(-3).t_ms, 'starts at the drawn head of the real path');
  await page.waitForFunction(() => window.gsProgramTrajectory.stats().events.some(e => e.kind === 'drogue' && e.state === 'predicted'));
  s = await stats();
  assert(s.events.some(e => e.kind === 'apogee' && e.state === 'predicted' && /^Predicted/.test(e.label)), 'predicted apogee ghosted ' + JSON.stringify(s.events));
  assert(s.events.some(e => e.kind === 'main' && e.state === 'predicted'), 'predicted main ghosted');
  const r0 = s.renders;
  predict(2, 25);
  await page.waitForFunction(r => window.gsProgramTrajectory.stats().renders > r + 3, r0);

  // Apogee, drogue and main as the station observes them.
  await climb(page, 200 / G - clock + 0.4, 1.2);
  event('apogee', 'apogee', 'Apogee');
  await climb(page, 1.6, 0.8);
  event('recovery-0', 'drogue', 'Reefed Parachute');
  await page.waitForFunction(() => { const e = window.gsProgramTrajectory.stats().events; return e.some(x => x.kind === 'apogee' && x.state === 'observed') && e.some(x => x.kind === 'drogue' && x.state === 'observed'); });
  s = await stats();
  assert(s.events.find(e => e.kind === 'drogue' && e.state === 'observed').fresh, 'the drogue pops in');
  assert(!s.events.some(e => e.kind === 'drogue' && e.state === 'predicted'), 'the real drogue replaces its ghost');
  assert(s.events.some(e => e.kind === 'main' && e.state === 'predicted'), 'main still predicted');
  await climb(page, 1.6, 0.8);
  event('recovery-1', 'main', 'Main Parachute');
  await page.waitForFunction(() => window.gsProgramTrajectory.stats().events.some(x => x.kind === 'main' && x.state === 'observed'));
  assert.equal(await page.locator('.gs26-trj-label[data-kind=main][data-state=observed]').textContent(), 'Main Parachute', 'labels come from the station');
  // TRAJECTORY_SCREENSHOTS=DIR keeps a picture of each size for a look.
  if (process.env.TRAJECTORY_SCREENSHOTS) await page.screenshot({path: `${process.env.TRAJECTORY_SCREENSHOTS}/trajectory-${viewport.width}x${viewport.height}.png`});

  // Nothing changes: no frames drawn.
  await page.waitForTimeout(1500);
  const idle0 = (await stats()).renders;
  await page.waitForTimeout(2000);
  assert.equal((await stats()).renders, idle0, 'no drawing while nothing changes');

  // No camera: the trajectory takes the whole area.
  flight.withCamera = false;
  await page.waitForFunction(() => window.gsProgramTrajectory.mode() === 'full', null, {timeout: 15000});
  flight.withCamera = true;

  // A two-stage vehicle: a new flight with a booster separating and tracked on its own.
  flight.cycle = 2; flight.points = []; flight.events = []; flight.predicted = null; flight.config = twoStage; clock = 0;
  for (let i = 0; i < 6; i++) { clock += 0.8; sample(clock, 'sustainer'); await page.waitForTimeout(150); }
  event('separation:booster', 'separation', 'Booster separation', 'booster');
  for (let i = 1; i <= 6; i++) {
    clock += 0.8; sample(clock, 'sustainer');
    const [e, n, u] = arc(4.8); const g = geo(e - i * 20, n, u - i * i * 15);
    flight.points.push({t_ms: Date.now(), lat: g.lat, lon: g.lon, alt_m: g.alt_m, track: 'booster'});
    await page.waitForTimeout(200);
  }
  await page.waitForFunction(() => { const s = window.gsProgramTrajectory.stats()?.stages; return s?.booster?.flown > 2 && s?.sustainer?.flown > 2; });
  await page.waitForFunction(() => /Booster/.test(document.querySelector('[aria-label="Trajectory legend"]')?.textContent), null, {timeout: 5000}).catch(async e => { console.log(errors, await stats(), await page.evaluate(() => document.querySelector('[aria-label="Trajectory legend"]')?.textContent)); throw e; });
  const legend = await page.getByLabel('Trajectory legend').textContent();
  if (process.env.TRAJECTORY_SCREENSHOTS) await page.screenshot({path: `${process.env.TRAJECTORY_SCREENSHOTS}/trajectory-2stage-${viewport.width}x${viewport.height}.png`});
  assert(/Booster/.test(legend) && /Sustainer/.test(legend), 'two tracks named by the station: ' + legend);
  s = await stats();
  assert(s.events.some(e => e.kind === 'separation' && e.state === 'observed'), 'separation shown');
  assert(!('stage-1' in s.stages && s.stages['stage-1'].flown > 0), 'the old flight is gone');

  // Landed and back to the pad: the layout returns and the view is released.
  flight.phase = 'Idle';
  await page.waitForFunction(() => window.gsProgramTrajectory.mode() === '');
  assert.equal(await page.locator('#trajectory-scene canvas').count(), 0, 'GL released');
  assert.deepEqual(errors, []);
  await context.close();
}

try {
  await run({width: 1440, height: 900}, 'side');
  await run({width: 430, height: 932}, 'stack');
  console.log('PASS trajectory view at 1440x900 (side by side) and 430x932 (stacked): appears only after liftoff, the path grows, prediction beyond the real path and eased, observed and predicted events, no-camera full view, two-stage tracks, idle draws nothing, released on the ground');
} finally {
  await browser.close();
  await new Promise(r => server.close(r));
}
