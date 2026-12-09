// The 3D replay page's player (replay_view.rs): the Map page's map with a replay clock, the
// timeline and the readouts. Classic script (installed once, window.GS26ReplayMap).
//
// Everything shown comes from the station's track document (GET /api/recordings/{id}/replay/
// trajectory, or GET /api/flight_phases for the live flight): `points` (the rocket's fixes),
// `phases` (the flight-state segments), `events` (kind, t_ms, optional label) and optionally
// `t0_ms`. Nothing here names a vehicle or derives a phase; event and phase names are shown as
// the station sends them (a `label` when it gives one, else the kind in words).
//
// Drawing: one frame per display refresh at most, through `framePacer` (station_ui/rendering/
// three/replay-scene.js, the 3D map's pacer): playing asks for the next frame, a scrub or a
// button asks for one; many requests in a frame draw once and a hidden page draws nothing.
// Each frame moves the clock, then hands the cursor to both map views
// (window.setGroundMapReplayCursor, static/ground_map/17_replay_cursor.js) and writes the
// timeline, the clock and the readouts (only the text that changed).
(() => {
'use strict';
const finite = Number.isFinite;
const SPEEDS = [0.25, 0.5, 1, 2, 4, 8, 16];
/** A fix older than this (or across a recorded break) is no position at the cursor. */
const MAX_GAP_MS = 5000;
const M_PER_DEG = 111195;
const FT_PER_M = 3.28084;
// The flight-phase palette (flight-predict CONTRACT.md; the maps draw the track with it).
const PHASE_COLORS = {pad: '#94a3b8', boost: '#f97316', coast: '#facc15', apogee: '#ffffff', drogue: '#38bdf8', main: '#22c55e', landed: '#a78bfa', unknown: '#64748b'};
// Where an event of the shared vocabulary sits on that palette; any other kind is drawn neutral.
const EVENT_PHASE = {liftoff: 'boost', ignition: 'boost', launch: 'boost', rail_exit: 'boost', burnout: 'coast', apogee: 'apogee', drogue: 'drogue', main: 'main', landing: 'landed'};
const ABORT_COLOR = '#ef4444', NEUTRAL_COLOR = '#e2e8f0';
/** Event kinds that are T-0 when the document has no `t0_ms`, in order of preference. */
const T0_KINDS = ['liftoff', 'ignition', 'launch'];

/** "rail_exit" -> "Rail exit": a name the station sent, in words. */
function words(name) {
  const text = String(name ?? '').replace(/[_-]+/g, ' ').trim();
  return text ? text[0].toUpperCase() + text.slice(1).toLowerCase() : '';
}
function eventColor(kind) {
  const k = String(kind || '').toLowerCase();
  if (/abort/.test(k)) return ABORT_COLOR;
  return PHASE_COLORS[EVENT_PHASE[k]] || NEUTRAL_COLOR;
}
function usable(p) {
  return p && finite(p.timestamp_ms) && finite(p.latitude) && finite(p.longitude) && finite(p.altitude_m)
    && Math.abs(p.latitude) <= 90 && Math.abs(p.longitude) <= 180 && !(Math.abs(p.latitude) < 1e-6 && Math.abs(p.longitude) < 1e-6);
}

/**
 * The replay of one track document: its time span (the recording's when given, else the
 * track's), T-0, the events and phases in time order and the fixes.
 */
function model(doc, range = {}) {
  const points = (Array.isArray(doc?.points) ? doc.points : []).filter(usable).slice().sort((a, b) => a.timestamp_ms - b.timestamp_ms);
  const phases = (Array.isArray(doc?.phases) ? doc.phases : []).filter(s => s && finite(s.start_ms) && typeof s.phase === 'string').slice().sort((a, b) => a.start_ms - b.start_ms);
  const events = (Array.isArray(doc?.events) ? doc.events : []).filter(e => e && finite(e.t_ms) && typeof e.kind === 'string')
    .map(e => ({kind: e.kind, t: e.t_ms, label: typeof e.label === 'string' && e.label.trim() ? e.label.trim() : words(e.kind), color: eventColor(e.kind)}))
    .sort((a, b) => a.t - b.t);
  const times = [...points.map(p => p.timestamp_ms), ...phases.map(s => s.start_ms), ...phases.map(s => s.end_ms).filter(finite), ...events.map(e => e.t)];
  let start = finite(range.start_ms) ? range.start_ms : times.length ? Math.min(...times) : 0;
  let end = finite(range.end_ms) ? range.end_ms : times.length ? Math.max(...times) : start;
  if (end < start) [start, end] = [end, start];
  let t0 = finite(doc?.t0_ms) ? doc.t0_ms : null;
  if (t0 === null) for (const kind of T0_KINDS) {const e = events.find(x => x.kind.toLowerCase() === kind);if (e) {t0 = e.t;break;}}
  // Heights above the pad: the first fix's altitude (the station's track starts on the pad).
  const pad = points.length ? points[0].altitude_m : null;
  return {start, end, t0, points, phases, events, pad};
}

/** Index of the last point at or before t (-1 when none). */
function before(points, t) {
  let lo = 0, hi = points.length;
  while (lo < hi) {const m = (lo + hi) >>> 1;if (points[m].timestamp_ms <= t) lo = m + 1;else hi = m;}
  return lo - 1;
}

/** The rocket at t: linear between the fixes around it; none outside the track or across a gap. */
function fixAt(m, t) {
  const pts = m.points, i = before(pts, t);
  if (i < 0) return null;
  const a = pts[i], b = pts[i + 1];
  if (!b) return t - a.timestamp_ms <= MAX_GAP_MS ? {lat: a.latitude, lon: a.longitude, alt: a.altitude_m, at: a.timestamp_ms, index: i} : null;
  const gap = b.timestamp_ms - a.timestamp_ms;
  if (b.break_before === true || gap > MAX_GAP_MS) return t - a.timestamp_ms <= MAX_GAP_MS ? {lat: a.latitude, lon: a.longitude, alt: a.altitude_m, at: a.timestamp_ms, index: i} : null;
  const f = gap > 0 ? Math.max(0, Math.min(1, (t - a.timestamp_ms) / gap)) : 0;
  return {lat: a.latitude + (b.latitude - a.latitude) * f, lon: a.longitude + (b.longitude - a.longitude) * f, alt: a.altitude_m + (b.altitude_m - a.altitude_m) * f, at: t, index: i};
}

/** Velocity at t (m/s: speed, vertical): the fixes' recorded velocity, else from the fixes around t. */
function velocityAt(m, t) {
  const pts = m.points, i = before(pts, t);
  if (i < 0) return null;
  const a = pts[i], b = pts[i + 1];
  const ned = p => Array.isArray(p?.velocity_ned) && p.velocity_ned.length >= 3 && p.velocity_ned.slice(0, 3).every(finite) ? p.velocity_ned : null;
  const va = ned(a), vb = b && !b.break_before ? ned(b) : null;
  if (va && t - a.timestamp_ms <= MAX_GAP_MS) {
    const f = vb && b.timestamp_ms > a.timestamp_ms ? Math.max(0, Math.min(1, (t - a.timestamp_ms) / (b.timestamp_ms - a.timestamp_ms))) : 0;
    const v = [0, 1, 2].map(k => va[k] + ((vb ? vb[k] : va[k]) - va[k]) * f);
    return {speed: Math.hypot(v[0], v[1], v[2]), vertical: -v[2]};
  }
  // From the fixes: the segment holding t (its neighbour's when t is on the last fix).
  let p = a, q = b;
  if (!q || q.break_before === true || q.timestamp_ms - p.timestamp_ms > MAX_GAP_MS) {
    if (t - a.timestamp_ms > MAX_GAP_MS || i === 0 || a.break_before === true) return null;
    p = pts[i - 1];q = a;
    if (q.timestamp_ms - p.timestamp_ms > MAX_GAP_MS) return null;
  }
  const dt = (q.timestamp_ms - p.timestamp_ms) / 1000;
  if (!(dt > 0)) return null;
  const north = (q.latitude - p.latitude) * M_PER_DEG, east = (q.longitude - p.longitude) * M_PER_DEG * Math.cos(p.latitude * Math.PI / 180), up = q.altitude_m - p.altitude_m;
  return {speed: Math.hypot(north, east, up) / dt, vertical: up / dt};
}

/** The phase segment at t (a boundary belongs to the phase starting there); null outside them. */
function phaseAt(m, t) {
  const s = m.phases, i = before(s.map(x => ({timestamp_ms: x.start_ms})), t);
  if (i < 0) return null;
  const seg = s[i];
  if (finite(seg.end_ms) && t > seg.end_ms) return null;
  return seg.phase;
}

/** What the readouts show at t: only what the track has there. */
function readout(m, t, {metric = true} = {}) {
  const fix = fixAt(m, t), vel = fix ? velocityAt(m, t) : null, phase = phaseAt(m, t);
  const unit = metric ? 'm' : 'ft', k = metric ? 1 : FT_PER_M, group = n => Math.round(n).toLocaleString('en-US');
  const rows = [];
  if (fix && finite(m.pad)) rows.push({id: 'altitude', label: 'Altitude', value: `${group((fix.alt - m.pad) * k)} ${unit}`, title: 'Above the first fix (the pad)'});
  if (vel) {
    rows.push({id: 'speed', label: 'Speed', value: `${group(vel.speed * k)} ${unit}/s`});
    rows.push({id: 'vertical', label: 'Vertical', value: `${vel.vertical >= 0 ? '↑' : '↓'} ${group(Math.abs(vel.vertical) * k)} ${unit}/s`});
  }
  return {fix, phase, state: phase ? words(phase) : '', stateColor: phase ? PHASE_COLORS[phase] || PHASE_COLORS.unknown : null, rows};
}

/** Replay time: play/pause, seek, step and speed (0.25x-16x). Pure; the player ticks it. */
function createClock(start, end) {
  const c = {start, end, t: start, playing: false, speed: 1};
  const clamp = t => Math.max(c.start, Math.min(c.end, t));
  c.seek = t => {if (finite(t)) c.t = clamp(t);return c.t;};
  c.step = ms => c.seek(c.t + ms);
  c.play = () => {if (c.t >= c.end) c.t = c.start;c.playing = c.end > c.start;return c;};
  c.pause = () => {c.playing = false;return c;};
  c.toggle = () => (c.playing ? c.pause() : c.play());
  c.setSpeed = s => {if (finite(s)) c.speed = SPEEDS.reduce((best, x) => (Math.abs(x - s) < Math.abs(best - s) ? x : best), SPEEDS[0]);return c.speed;};
  c.setRange = (s, e) => {c.start = s;c.end = Math.max(s, e);c.t = clamp(c.t);};
  /** Advances by dt of wall time (capped at a second, so a stalled frame does not leap). */
  c.tick = dtMs => {
    if (!c.playing || !finite(dtMs) || dtMs <= 0) return c.t;
    const next = c.t + Math.min(1000, dtMs) * c.speed;
    if (next >= c.end) {c.t = c.end;c.playing = false;} else c.t = next;
    return c.t;
  };
  return c;
}

/** Elapsed text for the time readout: m:ss (h:mm:ss from an hour). */
function elapsedText(ms) {
  const s = Math.max(0, Math.floor(ms / 1000)), h = Math.floor(s / 3600), mm = Math.floor(s / 60) % 60, ss = s % 60;
  const p = n => String(n).padStart(2, '0');
  return h ? `${h}:${p(mm)}:${p(ss)}` : `${p(mm)}:${p(ss)}`;
}

/** Positions on the timeline, 0..100 (%). */
function pct(m, t) {return m.end > m.start ? Math.max(0, Math.min(100, (t - m.start) / (m.end - m.start) * 100)) : 0;}

/**
 * Mounts the player on the page's replay bar and readouts (the elements replay_view.rs renders,
 * found by their data-replay-* attributes under `root`). Returns the controller.
 */
/**
 * One draw per display frame at most, none while the page is hidden: the stand-in for
 * replay-scene.js framePacer when that module cannot load (a local station on the web with no
 * station assets). Same interface: request(), dispose(), draws.
 */
function localPacer(draw) {
  let frame = 0, disposed = false;
  const hidden = () => globalThis.document?.visibilityState === 'hidden';
  const run = () => {frame = 0;if (disposed || hidden()) return;p.draws++;draw();};
  const changed = () => {if (!hidden() && p.wanted) p.request();};
  const p = {draws: 0, wanted: false, request: () => {p.wanted = true;if (!disposed && !frame && !hidden()) frame = requestAnimationFrame(() => {p.wanted = false;run();});},
    dispose: () => {disposed = true;if (frame) cancelAnimationFrame(frame);frame = 0;globalThis.document?.removeEventListener?.('visibilitychange', changed);}};
  globalThis.document?.addEventListener?.('visibilitychange', changed);
  return p;
}

async function mount(root, doc, opts = {}) {
  // The 3D map's display-rate pacer (replay-scene.js); the local stand-in when it cannot load.
  let framePacer = localPacer;
  try {({framePacer} = await import(opts.sceneUrl));} catch (e) {console.warn('replay: frame pacer module unavailable; drawing with requestAnimationFrame', e);}
  const prior = window.__gs26Replay;if (prior && prior.root === root) prior.dispose();
  let m = model(doc, opts.range), metric = opts.metric !== false, live = opts.live === true, following = live;
  const clock = createClock(m.start, m.end);
  clock.seek(live ? m.end : finite(opts.at) ? opts.at : m.t0 !== null ? Math.max(m.start, m.t0 - 10000) : m.start);
  const q = sel => root.querySelector(sel), all = sel => [...root.querySelectorAll(sel)];
  // The clock, the state and its dot show in the bar and in the readouts card.
  const el = {track: q('[data-replay-track]'), slider: q('[data-replay-slider]'), clock: all('[data-replay-clock]'), elapsed: q('[data-replay-elapsed]'),
    state: all('[data-replay-state]'), stateDot: all('[data-replay-state-dot]'), rows: q('[data-replay-rows]'), chip: q('[data-replay-chip-text]'),
    speed: q('[data-replay-speed]'), events: q('[data-replay-events-list]'), live: q('[data-replay-live]'), camera: q('[data-replay-camera-text]')};
  const life = new AbortController(), on = (target, type, fn, o = {}) => target?.addEventListener(type, fn, {...o, signal: life.signal});
  let last = null, written = {}, camera = 'free', disposed = false;
  const write = (key, node, fn) => {if (!node) return;const v = fn();if (written[key] !== v) {written[key] = v;for (const n of [].concat(node)) n.textContent = v;}};
  const attr = (node, name, value) => {if (node && node.getAttribute(name) !== value) node.setAttribute(name, value);};

  // ---- the timeline: phase bands, T-0 and event marks (built per document), the cursor (per frame)
  let fill = null, thumb = null;
  function buildTimeline() {
    if (!el.track) return;
    el.track.replaceChildren();
    const band = document.createElement('div');band.className = 'gs26-replay-band';el.track.append(band);
    for (const s of m.phases) {
      const from = pct(m, s.start_ms), to = pct(m, finite(s.end_ms) ? s.end_ms : m.end);
      const seg = document.createElement('div');seg.className = 'gs26-replay-phase';seg.dataset.phase = s.phase;seg.title = words(s.phase);
      seg.style.cssText = `left:${from.toFixed(3)}%;width:${Math.max(0, to - from).toFixed(3)}%;background:${PHASE_COLORS[s.phase] || PHASE_COLORS.unknown}`;band.append(seg);
    }
    fill = document.createElement('div');fill.className = 'gs26-replay-played';band.append(fill);
    const marks = document.createElement('div');marks.className = 'gs26-replay-marks';el.track.append(marks);
    if (m.t0 !== null && m.t0 >= m.start && m.t0 <= m.end) {
      const t0 = document.createElement('div');t0.className = 'gs26-replay-mark gs26-replay-t0';t0.dataset.replayMark = 't0';t0.style.left = pct(m, m.t0).toFixed(3) + '%';
      t0.title = 'T-0';const label = document.createElement('span');label.textContent = 'T-0';t0.append(label);marks.append(t0);
    }
    for (const e of m.events) {
      if (e.t < m.start || e.t > m.end) continue;
      const mark = document.createElement('div');mark.className = 'gs26-replay-mark';mark.dataset.replayMark = e.kind;mark.dataset.t = String(e.t);
      mark.style.left = pct(m, e.t).toFixed(3) + '%';mark.style.setProperty('--mark', e.color);mark.title = `${e.label} · ${tclock(e.t)}`;marks.append(mark);
    }
    thumb = document.createElement('div');thumb.className = 'gs26-replay-thumb';el.track.append(thumb);
    // The jump list: every event, with its T-clock.
    if (el.events) {
      el.events.replaceChildren();
      const add = (label, t, kind, color) => {
        const b = document.createElement('button');b.type = 'button';b.className = 'gs26-replay-event';b.dataset.replayAction = 'seek';b.dataset.t = String(t);b.dataset.kind = kind;
        b.style.setProperty('--mark', color);
        const name = document.createElement('span');name.textContent = label;const at = document.createElement('span');at.className = 'gs26-replay-event-at';at.textContent = tclock(t);
        b.append(name, at);el.events.append(b);
      };
      if (m.t0 !== null) add('T-0', m.t0, 't0', NEUTRAL_COLOR);
      for (const e of m.events) add(e.label, e.t, e.kind, e.color);
      if (!el.events.children.length) {const none = document.createElement('p');none.className = 'gs26-replay-none';none.textContent = 'This recording has no flight events.';el.events.append(none);}
    }
    if (el.slider) {attr(el.slider, 'aria-valuemin', '0');attr(el.slider, 'aria-valuemax', String(Math.round((m.end - m.start) / 1000)));}
    written = {};
  }
  /** The T-clock at t, else (no T-0 in the recording) the time from its start. */
  function tclock(t) {return m.t0 !== null ? formatTClock(t - m.t0, {fractionDigits: 1}) : 'Rec ' + elapsedText(t - m.start);}

  // ---- one frame: the clock, the maps, then the text and the cursor
  const pacer = framePacer(draw);
  function draw() {
    if (disposed) return;
    const now = performance.now();
    if (clock.playing) clock.tick(last === null ? 16 : now - last);
    last = clock.playing ? now : null;
    if (following && live) clock.seek(clock.end);
    const t = clock.t, r = readout(m, t, {metric});
    window.setGroundMapReplayCursor?.({at_ms: t, lat: r.fix?.lat, lon: r.fix?.lon, alt: r.fix?.alt, follow: camera === 'follow'});
    const at = pct(m, t).toFixed(3) + '%';
    if (fill) fill.style.width = at;if (thumb) thumb.style.left = at;
    write('clock', el.clock, () => tclock(t));
    write('elapsed', el.elapsed, () => `${elapsedText(t - m.start)} / ${elapsedText(m.end - m.start)}`);
    write('state', el.state, () => r.state);
    {const c = r.stateColor || 'transparent';if (written.dot !== c) {written.dot = c;for (const d of el.stateDot) {d.style.background = c;d.hidden = !r.stateColor;}}}
    write('chip', el.chip, () => [tclock(t), r.state, r.rows[0]?.value].filter(Boolean).join(' · '));
    if (el.rows) {
      const key = r.rows.map(x => x.id + x.value).join('|');
      if (written.rows !== key) {
        written.rows = key;el.rows.replaceChildren();
        for (const row of r.rows) {const dt = document.createElement('dt');dt.textContent = row.label;if (row.title) dt.title = row.title;const dd = document.createElement('dd');dd.textContent = row.value;dd.dataset.replayReadout = row.id;el.rows.append(dt, dd);}
        if (!r.rows.length) {const dt = document.createElement('dt');dt.textContent = 'Position';const dd = document.createElement('dd');dd.textContent = 'No fix here';dd.dataset.replayReadout = 'none';el.rows.append(dt, dd);}
      }
    }
    if (el.slider) {attr(el.slider, 'aria-valuenow', String(Math.round((t - m.start) / 1000)));attr(el.slider, 'aria-valuetext', [tclock(t), r.state].filter(Boolean).join(', '));}
    attr(root, 'data-playing', String(clock.playing));
    attr(root, 'data-following', String(following && live));
    root.dataset.t = String(Math.round(t));root.dataset.phase = r.phase || '';
    api.frames++;
    if (clock.playing || (following && live)) pacer.request();
  }

  // ---- input: scrubbing (pointer and keys), the buttons, the speed and camera choices
  const timeOf = x => {const b = el.track.getBoundingClientRect();return m.start + Math.max(0, Math.min(1, (x - b.left) / Math.max(1, b.width))) * (m.end - m.start);};
  let scrubbing = null, wasPlaying = false;
  on(el.track, 'pointerdown', e => {
    if (e.button !== undefined && e.button !== 0) return;
    scrubbing = e.pointerId;wasPlaying = clock.playing;clock.pause();following = false;
    try {el.track.setPointerCapture(e.pointerId);} catch {}
    clock.seek(timeOf(e.clientX));root.dataset.scrubbing = 'true';pacer.request();e.preventDefault();
  });
  on(el.track, 'pointermove', e => {if (scrubbing !== e.pointerId) return;clock.seek(timeOf(e.clientX));pacer.request();});
  const endScrub = e => {if (scrubbing !== e.pointerId) return;scrubbing = null;delete root.dataset.scrubbing;if (wasPlaying) clock.play();pacer.request();};
  on(el.track, 'pointerup', endScrub);on(el.track, 'pointercancel', endScrub);
  on(el.slider, 'keydown', e => {
    const step = e.shiftKey ? 10000 : 1000;
    const keys = {ArrowLeft: () => clock.step(-step), ArrowDown: () => clock.step(-step), ArrowRight: () => clock.step(step), ArrowUp: () => clock.step(step),
      PageDown: () => clock.step(-10000), PageUp: () => clock.step(10000), Home: () => clock.seek(clock.start), End: () => clock.seek(clock.end), ' ': () => clock.toggle()};
    if (!keys[e.key]) return;keys[e.key]();following = false;pacer.request();e.preventDefault();
  });
  on(root, 'click', e => {
    // The open readouts card folds back into its chip on a tap.
    const card = e.target.closest?.('.gs26-replay-card');if (card) {card.closest('details')?.removeAttribute('open');return;}
    const b = e.target.closest?.('[data-replay-action]');if (!b || !root.contains(b)) return;
    const a = b.dataset.replayAction;
    if (a === 'toggle') {clock.toggle();following = false;}
    else if (a === 'step') {clock.step(Number(b.dataset.ms) || 0);following = false;}
    else if (a === 'seek') {clock.seek(Number(b.dataset.t));following = false;b.closest('details')?.removeAttribute('open');}
    else if (a === 'live') {following = true;clock.seek(clock.end);}
    else if (a === 'camera') {setCamera(b.dataset.camera);b.closest('details')?.removeAttribute('open');}
    else return;
    pacer.request();
  });
  on(el.speed, 'change', () => clock.setSpeed(Number(el.speed.value)));
  // A drag on either map ends following the rocket (17_replay_cursor.js and map-3d.js say so).
  on(window, 'gs26-replay-follow', e => {if (e.detail?.follow === false && camera === 'follow') setCamera('free', false);});
  function setCamera(mode, tell = true) {
    if (mode === 'fit') {window.setGroundMapReplayCamera?.('fit');mode = 'free';}
    camera = mode === 'follow' ? 'follow' : 'free';
    if (tell && mode !== 'fit') window.setGroundMapReplayCamera?.(camera);
    write('camera', el.camera, () => (camera === 'follow' ? 'Follow rocket' : 'Free camera'));
    for (const b of root.querySelectorAll('[data-replay-action="camera"]')) attr(b, 'aria-checked', String(b.dataset.camera === camera));
  }

  const api = {
    root, clock, frames: 0, ready: true,
    get model() {return m;}, get t() {return clock.t;}, get camera() {return camera;}, get following() {return following && live;},
    state: () => ({t: clock.t, playing: clock.playing, speed: clock.speed, ...readout(m, clock.t, {metric}), tclock: tclock(clock.t), following: following && live}),
    seek: t => {clock.seek(t);following = false;pacer.request();return clock.t;},
    play: () => {clock.play();following = false;pacer.request();}, pause: () => {clock.pause();pacer.request();},
    setSpeed: s => {const v = clock.setSpeed(s);if (el.speed) el.speed.value = String(v);return v;},
    jump: kind => {const e = kind === 't0' ? (m.t0 !== null ? {t: m.t0} : null) : m.events.find(x => x.kind === kind);if (e) api.seek(e.t);return e || null;},
    setCamera,
    /** A new document (the live flight grew, or another recording): the cursor stays where it was unless following. */
    setDoc: (next, o = {}) => {
      m = model(next, o.range);clock.setRange(m.start, m.end);if (o.live !== undefined) live = o.live === true;
      if (o.follow) following = true;if (!live) following = false;
      buildTimeline();pacer.request();
    },
    setMetric: on => {metric = on !== false;written.rows = null;pacer.request();},
    dispose: () => {
      if (disposed) return;disposed = true;life.abort();pacer.dispose();barSize?.disconnect();rootStyle.removeProperty('--gs26-replay-bar-h');
      window.setGroundMapReplayCursor?.(null);
      if (window.__gs26Replay === api) delete window.__gs26Replay;
    },
  };
  // The bar's height, for the floating notices to stay above it (floating_notice.css).
  const bar = q('[data-replay-bar]'), rootStyle = document.documentElement.style;
  const barSize = typeof ResizeObserver === 'function' && bar ? new ResizeObserver(() => {const h = Math.ceil(bar.getBoundingClientRect().height);if (h > 0) rootStyle.setProperty('--gs26-replay-bar-h', h + 'px');}) : null;
  barSize?.observe(bar);
  // The readouts open as a card on a wide screen, as a chip on a phone.
  if (!prior && window.innerWidth < 600) q('[data-replay-readouts]')?.removeAttribute('open');
  buildTimeline();setCamera(opts.camera === 'follow' ? 'follow' : 'free');
  window.__gs26Replay = api;
  // The maps frame the whole flight once, when a recording opens.
  if (!live && opts.fit !== false) window.setGroundMapReplayCamera?.('fit');
  pacer.request();
  return api;
}

window.GS26ReplayMap = {SPEEDS, PHASE_COLORS, MAX_GAP_MS, words, eventColor, model, fixAt, velocityAt, phaseAt, readout, createClock, elapsedText, pct, mount};
})();
