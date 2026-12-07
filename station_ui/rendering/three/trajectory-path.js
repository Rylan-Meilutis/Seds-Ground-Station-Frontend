// Flight paths for every view that draws one (Mission Live's trajectory view, the 2D/3D map path
// layers): the flown path from position samples, the predicted path joined to it, the eased change
// from one prediction to the next, stage tracks and event placement. No DOM and no three.js: plain
// numbers in, typed arrays out, so any renderer (WebGL, MapLibre, a canvas) and node's test runner
// can use it. docs/trajectory-paths.md describes the rules; tests/trajectory-path.test.mjs checks them.
//
// Coordinates are local metres east/north/up ([e, n, u]) from an origin (the pad), times are
// milliseconds on the station's clock.
//
// FlownTrack     samples -> a smooth path. Shape-preserving cubic Hermite (PCHIP, Fritsch-Carlson)
//                per axis over time, so sparse or irregular packets give a smooth arc that never
//                overshoots its samples (no loops, no dips under the ground). A sample's reported
//                velocity, when present, is the tangent there (clamped the same way). Only the last
//                `settle` samples may still move; older history is frozen: a late packet inside the
//                unconfirmed tail is inserted in time order and the tail re-drawn, an older one is
//                kept aside (lateFrozen) and the drawn path does not change. Geometry goes to a
//                PathBuffer that only grows at its end (dirtyFrom tells a renderer which vertices to
//                upload); an append re-writes the unconfirmed tail only, never the whole path.
// joinPrediction the predicted points after the head of the flown path, starting exactly at the head
//                (C0) with the head's tangent (C1), the correction fading out over a blend window.
// PredictionEaser one prediction to the next over ~350 ms instead of a jump.
// GrowthClock    the displayed head time: it runs on to each newly received sample over the gap
//                between deliveries, so the path grows smoothly instead of in steps.
// TrajectoryModel the station's programme trajectory (GET /api/media-assets/program/state
//                `trajectory`, docs/backend-contract.md): stages, tracks, events, the prediction.
// PhasedTrack    the maps' flight track (GET /api/flight_phases, the replay trajectory): FlownTracks
//                split into the station's phase runs, appended to as the track grows (2D and 3D map).

const R_EARTH = 6378137;
const D2R = Math.PI / 180;
const finite = v => typeof v === 'number' && Number.isFinite(v);

/** A local tangent-plane frame around `origin` {lat, lon, alt_m}: [e, n, u] metres. */
export function localFrame(origin) {
  const lat0 = origin.lat, lon0 = origin.lon, alt0 = finite(origin.alt_m) ? origin.alt_m : 0;
  const k = Math.cos(lat0 * D2R) * R_EARTH * D2R;
  return {
    origin: {lat: lat0, lon: lon0, alt_m: alt0},
    toLocal(lat, lon, alt) {
      const dLon = ((lon - lon0 + 540) % 360) - 180;
      return [dLon * k, (lat - lat0) * R_EARTH * D2R, (finite(alt) ? alt : alt0) - alt0];
    },
    toGeo(e, n, u) {
      return {lat: lat0 + n / (R_EARTH * D2R), lon: lon0 + e / k, alt_m: alt0 + u};
    },
  };
}

/** Vertices of a path: xyz in a Float32Array (for the GPU), time per vertex in a Float64Array. It
 * grows by doubling; `dirtyFrom` is the first vertex written since the last take(). */
export class PathBuffer {
  constructor(capacity = 256) {
    this.positions = new Float32Array(capacity * 3);
    this.times = new Float64Array(capacity);
    this.count = 0;
    this.dirtyFrom = Infinity;
    this.grew = false;
    this.writes = 0;
  }
  get capacity() { return this.times.length; }
  truncate(n) {
    if (n < this.count) { this.count = n; this.dirtyFrom = Math.min(this.dirtyFrom, n); }
  }
  push(e, n, u, t) {
    if (this.count >= this.capacity) {
      const cap = this.capacity * 2, p = new Float32Array(cap * 3), t2 = new Float64Array(cap);
      p.set(this.positions); t2.set(this.times);
      this.positions = p; this.times = t2; this.grew = true;
    }
    const i = this.count++;
    this.positions[i * 3] = e; this.positions[i * 3 + 1] = n; this.positions[i * 3 + 2] = u;
    this.times[i] = t;
    this.dirtyFrom = Math.min(this.dirtyFrom, i);
    this.writes++;
  }
  /** What changed since the last call: {from, count, grew}. */
  take() {
    const out = {from: this.dirtyFrom === Infinity ? this.count : this.dirtyFrom, count: this.count, grew: this.grew};
    this.dirtyFrom = Infinity; this.grew = false;
    return out;
  }
  /** Index of the last vertex at or before `t` (-1 before the first). */
  indexAt(t) {
    let lo = 0, hi = this.count - 1, found = -1;
    while (lo <= hi) { const mid = (lo + hi) >> 1; if (this.times[mid] <= t) { found = mid; lo = mid + 1; } else hi = mid - 1; }
    return found;
  }
}

/** Fritsch-Carlson / Fritsch-Butland tangent at an interior sample from the two secants. */
function pchipSlope(h0, h1, d0, d1) {
  if (d0 * d1 <= 0) return 0;
  const w1 = 2 * h1 + h0, w2 = h1 + 2 * h0;
  return (w1 + w2) / (w1 / d0 + w2 / d1);
}
/** A reported velocity used as a tangent, kept inside the monotone region of its secants. */
function clampSlope(v, d0, d1) {
  const ds = [d0, d1].filter(finite);
  if (!ds.length) return v;
  // Against a neighbouring secant or beside a flat one: a turning point, flat there.
  if (ds.some(d => d * v <= 0)) return 0;
  const limit = 3 * Math.min(...ds.map(Math.abs));
  return Math.sign(v) * Math.min(Math.abs(v), limit);
}
function hermite(y0, y1, m0, m1, h, s) {
  const s2 = s * s, s3 = s2 * s;
  return (2 * s3 - 3 * s2 + 1) * y0 + (s3 - 2 * s2 + s) * h * m0 + (-2 * s3 + 3 * s2) * y1 + (s3 - s2) * h * m1;
}

/** A flown path from time-stamped samples. */
export class FlownTrack {
  constructor({settle = 2, stepMs = 50, maxSteps = 40} = {}) {
    this.settle = Math.max(1, settle);
    this.stepMs = stepMs;
    this.maxSteps = maxSteps;
    this.t = []; this.p = []; this.v = []; this.m = [];
    this.frozen = -1;         // samples 0..frozen are fixed (position and tangent); -1: none yet
    this.segStart = [];       // first vertex of segment i (sample i to i+1)
    this.buffer = new PathBuffer();
    this.lateFrozen = [];
    this.version = 0;
  }
  get length() { return this.t.length; }
  get startT() { return this.t[0]; }
  get endT() { return this.t[this.t.length - 1]; }

  /** Adds a sample {t_ms, pos:[e,n,u], vel?:[ve,vn,vu] per second}. Returns 'appended', 'inserted',
   * 'duplicate' or 'late' (older than the frozen history: kept aside, the path unchanged). */
  add(sample) {
    const t = sample?.t_ms, pos = sample?.pos;
    if (!finite(t) || !Array.isArray(pos) || pos.length < 3 || !pos.slice(0, 3).every(finite)) return 'invalid';
    const n = this.t.length;
    let at = n;
    while (at > 0 && this.t[at - 1] > t) at--;
    if (at > 0 && this.t[at - 1] === t) return 'duplicate';
    if (at <= this.frozen) { this.lateFrozen.push(sample); return 'late'; }
    const vel = Array.isArray(sample.vel) && sample.vel.length >= 3 && sample.vel.slice(0, 3).every(finite) ? sample.vel.slice(0, 3).map(x => x / 1000) : null;
    this.t.splice(at, 0, t); this.p.splice(at, 0, pos.slice(0, 3)); this.v.splice(at, 0, vel); this.m.splice(at, 0, null);
    this.#rebuildTail();
    this.version++;
    return at === n ? 'appended' : 'inserted';
  }
  /** First vertex that may still change (everything before it is frozen). */
  get frozenVertexCount() { return this.frozen > 0 ? this.segStart[this.frozen] : 0; }

  #slope(i, axis) {
    const t = this.t, p = this.p, n = t.length;
    if (n < 2) return 0;
    const d = k => (p[k + 1][axis] - p[k][axis]) / (t[k + 1] - t[k]);
    const d0 = i > 0 ? d(i - 1) : null, d1 = i < n - 1 ? d(i) : null;
    const v = this.v[i]?.[axis];
    if (finite(v)) return clampSlope(v, d0, d1);
    if (d0 === null) return d1;
    if (d1 === null) return d0;
    return pchipSlope(t[i] - t[i - 1], t[i + 1] - t[i], d0, d1);
  }
  // Tangents of the unconfirmed samples, then the segments from the last frozen sample on (its
  // segment ends at a sample that may still move), then the head vertex. Older vertices stay.
  #rebuildTail() {
    const n = this.t.length, F = this.frozen, from = Math.max(F, 0);
    for (let i = F + 1; i < n; i++) this.m[i] = [0, 1, 2].map(a => this.#slope(i, a));
    const buf = this.buffer;
    buf.truncate(from < this.segStart.length ? this.segStart[from] : 0);
    this.segStart.length = from;
    for (let i = from; i < n - 1; i++) {
      this.segStart[i] = buf.count;
      const h = this.t[i + 1] - this.t[i], steps = Math.max(1, Math.min(this.maxSteps, Math.ceil(h / this.stepMs)));
      for (let k = 0; k < steps; k++) {
        const s = k / steps, q = this.#eval(i, s);
        buf.push(q[0], q[1], q[2], this.t[i] + s * h);
      }
    }
    if (n) { this.segStart[n - 1] = buf.count; const q = this.p[n - 1]; buf.push(q[0], q[1], q[2], this.t[n - 1]); }
    this.frozen = Math.max(F, n - 1 - this.settle);
  }
  #eval(i, s) {
    const h = this.t[i + 1] - this.t[i], a = this.p[i], b = this.p[i + 1], ma = this.m[i], mb = this.m[i + 1];
    return [0, 1, 2].map(k => hermite(a[k], b[k], ma[k], mb[k], h, s));
  }
  /** The path's position at time t (clamped to the flown span). */
  positionAt(t) {
    const n = this.t.length;
    if (!n) return null;
    if (t <= this.t[0]) return this.p[0].slice();
    if (t >= this.t[n - 1]) return this.p[n - 1].slice();
    let lo = 0, hi = n - 1;
    while (hi - lo > 1) { const mid = (lo + hi) >> 1; if (this.t[mid] <= t) lo = mid; else hi = mid; }
    return this.#eval(lo, (t - this.t[lo]) / (this.t[lo + 1] - this.t[lo]));
  }
  /** Tangent (metres per millisecond) at time t. */
  velocityAt(t) {
    const n = this.t.length;
    if (n < 2) return [0, 0, 0];
    const tt = Math.max(this.t[0], Math.min(this.t[n - 1], t));
    if (tt >= this.t[n - 1]) return this.m[n - 1].slice();
    const dt = Math.min(1, (this.t[n - 1] - this.t[0]) / 1000);
    const a = this.positionAt(tt - dt), b = this.positionAt(tt + dt);
    return [0, 1, 2].map(k => (b[k] - a[k]) / (2 * dt));
  }
  /** The head: last sample's time, position and tangent. */
  head() {
    const n = this.t.length;
    return n ? {t_ms: this.t[n - 1], pos: this.p[n - 1].slice(), vel: (this.m[n - 1] || [0, 0, 0]).slice()} : null;
  }
}

/** Time-ordered predicted points [{t_ms, pos}] from a PredictedPath's geo points. */
export function predictedLocal(frame, points) {
  const out = [];
  for (const p of points || []) {
    if (!finite(p?.t_ms) || !finite(p.lat) || !finite(p.lon)) continue;
    if (out.length && p.t_ms <= out[out.length - 1].t_ms) continue;
    out.push({t_ms: p.t_ms, pos: frame.toLocal(p.lat, p.lon, p.alt_m)});
  }
  return out;
}

function lerp3(a, b, f) { return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]; }

/** Linear position along time-ordered points at t (clamped at the ends). */
export function pointAt(points, t) {
  const n = points.length;
  if (!n) return null;
  if (t <= points[0].t_ms) return points[0].pos.slice();
  if (t >= points[n - 1].t_ms) return points[n - 1].pos.slice();
  let lo = 0, hi = n - 1;
  while (hi - lo > 1) { const mid = (lo + hi) >> 1; if (points[mid].t_ms <= t) lo = mid; else hi = mid; }
  const a = points[lo], b = points[hi];
  return lerp3(a.pos, b.pos, (t - a.t_ms) / (b.t_ms - a.t_ms));
}

/** The part of a prediction after time t0: real data always wins, so nothing at or before the
 * last real sample is kept. A path that spans t0 starts with its own point at t0. */
export function clipAfter(points, t0) {
  const out = [];
  for (let i = 0; i < points.length; i++) {
    const p = points[i];
    if (p.t_ms <= t0) continue;
    if (!out.length && i > 0 && points[i - 1].t_ms < t0) out.push({t_ms: t0, pos: pointAt(points, t0)});
    out.push(p);
  }
  return out;
}

/** The prediction after the head, joined to it: it starts exactly at head.pos (C0) with the head's
 * tangent (C1); the correction fades out over `blendMs` (cubic Hermite blend: no kink at either
 * end). Points are densified inside the blend window so the join is smooth however sparse the
 * prediction is. The joined path never goes under the ground (u >= min(0, raw u)). */
export function joinPrediction(points, head, {blendMs = 4000, stepMs = 200} = {}) {
  if (!head) return points.slice();
  const clipped = clipAfter(points, head.t_ms);
  if (!clipped.length) return [];
  const t0 = head.t_ms;
  if (clipped[0].t_ms > t0) clipped.unshift({t_ms: t0, pos: clipped[0].pos.slice()});
  const dense = [];
  for (let i = 0; i < clipped.length; i++) {
    const p = clipped[i];
    if (i > 0) {
      const a = clipped[i - 1], gap = p.t_ms - a.t_ms;
      if (a.t_ms - t0 < blendMs && gap > stepMs) {
        const k = Math.min(64, Math.ceil(gap / stepMs));
        for (let j = 1; j < k; j++) dense.push({t_ms: a.t_ms + gap * j / k, pos: lerp3(a.pos, p.pos, j / k)});
      }
    }
    dense.push(p);
  }
  const p0 = dense[0].pos, delta = [0, 1, 2].map(k => head.pos[k] - p0[k]);
  const p1 = dense[1] || dense[0], dtp = Math.max(1, p1.t_ms - dense[0].t_ms);
  const vPred = [0, 1, 2].map(k => (p1.pos[k] - p0[k]) / dtp);
  const vHead = head.vel || vPred;
  const dv = [0, 1, 2].map(k => vHead[k] - vPred[k]);
  const T = Math.max(1, Math.min(blendMs, dense[dense.length - 1].t_ms - t0));
  return dense.map(({t_ms, pos}) => {
    const tau = t_ms - t0, s = Math.min(1, tau / T), h00 = 2 * s * s * s - 3 * s * s + 1, g = s >= 1 ? 0 : tau * (1 - s) * (1 - s);
    const q = [0, 1, 2].map(k => pos[k] + delta[k] * h00 + dv[k] * g);
    q[2] = Math.max(q[2], Math.min(0, pos[2]));
    return {t_ms, pos: q};
  });
}

const easeInOut = x => x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;

/** Eases from one prediction to the next instead of snapping. set() starts a transition from what
 * is shown now; sample() gives the path at a time and whether it is still moving. Both paths are
 * time-keyed: the blended point at time t mixes the old and the new prediction for t. */
export class PredictionEaser {
  constructor({durationMs = 350} = {}) { this.durationMs = durationMs; this.from = null; this.to = null; this.start = 0; }
  set(points, now) {
    this.from = this.to ? this.sample(now).points : null;
    this.to = points;
    this.start = now;
  }
  animating(now) { return !!(this.from && this.to && now - this.start < this.durationMs); }
  sample(now) {
    if (!this.to) return {points: [], animating: false};
    const x = Math.max(0, Math.min(1, (now - this.start) / this.durationMs));
    if (!this.from || !this.from.length || x >= 1) return {points: this.to, animating: false};
    const e = easeInOut(x);
    return {points: this.to.map(p => ({t_ms: p.t_ms, pos: lerp3(pointAt(this.from, p.t_ms), p.pos, e)})), animating: true};
  }
}

/** The displayed head time: each newly received sample is reached by running the clock on over the
 * time between deliveries (capped), so the path grows evenly and never jumps. */
export class GrowthClock {
  constructor({maxMs = 600} = {}) { this.maxMs = maxMs; this.fromT = null; this.toT = null; this.start = 0; this.dur = 0; this.lastDelivery = 0; }
  update(headT, now) {
    if (!finite(headT)) return;
    if (this.toT === null) { this.fromT = this.toT = headT; this.start = now; this.dur = 0; this.lastDelivery = now; return; }
    if (headT <= this.toT) return;
    const shown = this.time(now);
    const gap = this.lastDelivery ? now - this.lastDelivery : this.maxMs;
    this.fromT = shown; this.toT = headT; this.start = now; this.lastDelivery = now;
    this.dur = Math.max(0, Math.min(this.maxMs, gap, headT - shown));
  }
  time(now) {
    if (this.toT === null) return null;
    if (this.dur <= 0 || now - this.start >= this.dur) return this.toT;
    return this.fromT + (this.toT - this.fromT) * ((now - this.start) / this.dur);
  }
  animating(now) { return this.toT !== null && this.dur > 0 && now - this.start < this.dur; }
  reset() { this.fromT = this.toT = null; this.dur = 0; this.lastDelivery = 0; }
}

/** A point's measured velocity as [east, north, up] m/s, or null (the curve then estimates its
 * tangents): `vel` already east/north/up, or `velocity_ned` [north, east, down] as the station's
 * track points carry it from GPS fixes that report a velocity. */
export function sampleVelocity(p) {
  const ok = v => Array.isArray(v) && v.length >= 3 && v.slice(0, 3).every(finite);
  if (ok(p?.vel)) return p.vel.slice(0, 3);
  if (ok(p?.velocity_ned)) return [p.velocity_ned[1], p.velocity_ned[0], -p.velocity_ned[2]];
  return null;
}

/** Network flight phases that are the vehicle off the pad or back down after a flight. */
const AIRBORNE = new Set(['InFlight', 'Landed', 'Recovery']);
/** Mission Live's layout rule: the trajectory view shows once the rocket has left the ground area
 * (the station says it is flying, or it says Launch and the rocket is `liftoffAltitudeM` above the
 * pad) and stays through the landing; never in a test fire. */
export function trajectoryActive({phase, testFire = false, altitudeAbovePadM = null, liftoffAltitudeM = 30}) {
  if (testFire) return false;
  if (AIRBORNE.has(phase)) return true;
  return phase === 'Launch' && finite(altitudeAbovePadM) && altitudeAbovePadM > liftoffAltitudeM;
}

/** Event kinds a view may draw whatever the configuration: the station observes these itself. */
export const GENERIC_EVENTS = new Set(['liftoff', 'apogee', 'separation', 'landing']);

/** The station's programme trajectory as tracks per stage, events and the prediction. Feed it each
 * reply (ingest); `version` changes whenever something to draw changed. */
export class TrajectoryModel {
  constructor(options = {}) { this.options = options; this.reset(); }
  reset() {
    this.cycle = null; this.cursor = ''; this.config = {stages: [], events: [], liftoff_altitude_m: 30};
    this.frame = null; this.tracks = new Map(); this.events = []; this.eventSeen = new Map();
    this.predicted = null; this.predictedAt = null; this.joined = false;
    // Versions only ever increase (a view compares them), also across a new cycle.
    this.predictedVersion = (this.predictedVersion || 0) + 1; this.version = (this.version || 0) + 1;
  }
  get primary() { const s = this.config.stages; return s.length ? s[s.length - 1].id : 'stage-1'; }
  stageIds() {
    const ids = this.config.stages.map(s => s.id);
    for (const id of this.tracks.keys()) if (!ids.includes(id)) ids.push(id);
    return ids.length ? ids : ['stage-1'];
  }
  #track(id) {
    let track = this.tracks.get(id);
    if (!track) {
      track = new FlownTrack(this.options.track);
      // A separated stage's own track starts where it left the stack.
      const sep = this.events.find(e => e.kind === 'separation' && e.stage_id === id && finite(e.lat) && finite(e.lon));
      if (sep && this.frame) track.add({t_ms: sep.t_ms, pos: this.frame.toLocal(sep.lat, sep.lon, sep.alt_m)});
      else if (id !== this.primary) {
        const parent = this.tracks.get(this.primary);
        if (sep && parent?.length) track.add({t_ms: sep.t_ms, pos: parent.positionAt(sep.t_ms)});
      }
      this.tracks.set(id, track);
    }
    return track;
  }
  /** One programme reply's `trajectory` (null: no flight yet). Returns whether anything changed. */
  ingest(reply, now = Date.now()) {
    if (!reply || typeof reply !== 'object') return false;
    let changed = false;
    if (reply.reset || reply.cycle !== this.cycle) { this.reset(); this.cycle = reply.cycle; changed = true; }
    this.cursor = typeof reply.cursor === 'string' ? reply.cursor : this.cursor;
    if (reply.config && JSON.stringify(reply.config) !== JSON.stringify(this.config)) { this.config = reply.config; changed = true; }
    const points = Array.isArray(reply.points) ? reply.points : [];
    if (!this.frame) {
      const pad = reply.pad && finite(reply.pad.lat) && finite(reply.pad.lon) ? reply.pad : null;
      const first = points.find(p => finite(p.lat) && finite(p.lon));
      const origin = pad ? {...pad, alt_m: finite(pad.alt_m) ? pad.alt_m : first?.alt_m} : first;
      if (origin) this.frame = localFrame(origin);
    }
    const events = (Array.isArray(reply.events) ? reply.events : []).filter(e => e && typeof e.id === 'string' && finite(e.t_ms));
    // seenAt: when an event arrived; 0 for those already there when the page joined the flight.
    const joining = !this.joined;
    this.joined = true;
    for (const e of events) if (!this.eventSeen.has(e.id)) { this.eventSeen.set(e.id, joining ? 0 : now); changed = true; }
    if (events.length !== this.events.length) changed = true;
    this.events = events;
    if (this.frame) for (const p of points) {
      if (!finite(p.lat) || !finite(p.lon) || !finite(p.t_ms)) continue;
      const result = this.#track(typeof p.track === 'string' ? p.track : this.primary).add({t_ms: p.t_ms, pos: this.frame.toLocal(p.lat, p.lon, p.alt_m), vel: sampleVelocity(p)});
      if (result === 'appended' || result === 'inserted') changed = true;
    }
    const predicted = reply.predicted && Array.isArray(reply.predicted.points) ? reply.predicted : null;
    const at = predicted ? (predicted.computed_ms ?? JSON.stringify(predicted.points[0])) : null;
    if (at !== this.predictedAt) { this.predicted = predicted; this.predictedAt = at; this.predictedVersion++; changed = true; }
    if (changed) this.version++;
    return changed;
  }
  /** The newest real sample over all tracks. */
  lastRealT() { let t = -Infinity; for (const tr of this.tracks.values()) if (tr.length) t = Math.max(t, tr.endT); return t; }
  /** Height of the primary stage's head above the pad (the frame's origin). */
  altitudeAbovePad() { const h = this.tracks.get(this.primary)?.head(); return h ? h.pos[2] : null; }
  /** Predicted points (local) of one stage: points carry an optional `stage_id`, else the primary. */
  predictedPoints(stageId = this.primary) {
    if (!this.predicted || !this.frame) return [];
    return predictedLocal(this.frame, this.predicted.points.filter(p => (p.stage_id || this.primary) === stageId));
  }
  /** Events to draw at display time `t`: observed ones (on their stage's track) once the path has
   * reached them, and the prediction's events for those not observed yet, beyond the last real
   * point, ghosted. Recovery kinds come from the station's configuration only. */
  placeEvents(t = Infinity, joined = new Map()) {
    const frame = this.frame;
    if (!frame) return [];
    const kinds = new Set([...GENERIC_EVENTS, ...this.config.events.map(e => e.kind)]);
    const label = kind => this.config.events.find(e => e.kind === kind)?.label || kind[0].toUpperCase() + kind.slice(1);
    const out = [];
    for (const e of this.events) {
      if (!kinds.has(e.kind) || e.t_ms > t) continue;
      const track = this.tracks.get(e.stage_id) || this.tracks.get(this.primary);
      const inSpan = track?.length && e.t_ms >= track.startT && e.t_ms <= track.endT;
      const pos = inSpan ? track.positionAt(e.t_ms) : finite(e.lat) && finite(e.lon) ? frame.toLocal(e.lat, e.lon, e.alt_m) : track?.head()?.pos;
      if (pos) out.push({id: e.id, kind: e.kind, label: e.label || label(e.kind), stage_id: e.stage_id, state: 'observed', t_ms: e.t_ms, pos, seenAt: this.eventSeen.get(e.id)});
    }
    const lastReal = Math.min(this.lastRealT(), t);
    for (const e of this.predicted?.events || []) {
      const stage = e.stage_id || this.primary;
      if (!finite(e.t_ms) || !kinds.has(e.kind) || e.t_ms <= lastReal) continue;
      if (this.events.some(o => o.kind === e.kind && (o.stage_id || this.primary) === stage)) continue;
      const path = joined.get(stage);
      const pos = path?.length && e.t_ms <= path[path.length - 1].t_ms ? pointAt(path, e.t_ms) : finite(e.lat) && finite(e.lon) ? frame.toLocal(e.lat, e.lon, e.alt_m) : null;
      if (pos) out.push({id: 'predicted:' + stage + ':' + e.kind, kind: e.kind, label: 'Predicted ' + label(e.kind).toLowerCase(), stage_id: stage, state: 'predicted', t_ms: e.t_ms, pos});
    }
    return out;
  }
}

// ---- the maps' flight track (GET /api/flight_phases, GET /api/recordings/{id}/replay/trajectory):
// the station's phase segmentation, drawn as the same smooth path as Mission Live's (FlownTrack).

/** The station's phase palette (docs/backend-contract.md), the same on the 2D and the 3D map. */
export const PHASE_COLORS = Object.freeze({pad: '#94a3b8', boost: '#f97316', coast: '#facc15', apogee: '#ffffff', drogue: '#38bdf8', main: '#22c55e', landed: '#a78bfa', unknown: '#64748b'});
export const PHASE_LABELS = Object.freeze({pad: 'Pad', boost: 'Powered ascent', coast: 'Coast', apogee: 'Apogee', drogue: 'Drogue descent', main: 'Main descent', landed: 'Landed', unknown: 'Unknown'});
export const PHASE_ORDER = Object.freeze(['pad', 'boost', 'coast', 'apogee', 'drogue', 'main', 'landed']);
/** The most points of a track a map draws (the first ones). */
export const MAX_TRACK_POINTS = 8192;
export function phaseColor(phase) { return PHASE_COLORS[phase] || PHASE_COLORS.unknown; }

/** The phase at t: [start_ms, end_ms) segments; the last also holds its end; null before the first. */
export function phaseAt(phases, t) {
  if (!Array.isArray(phases) || !finite(t)) return null;
  let found = -1;
  for (let i = 0; i < phases.length; i++) if (phases[i] && phases[i].start_ms <= t) found = i; else break;
  if (found < 0) return null;
  const s = phases[found], last = found === phases.length - 1;
  if (finite(s.end_ms) && (t > s.end_ms || (t === s.end_ms && !last))) return null;
  return s.phase;
}

/** A point's phase: the station's per-point phase, else the segment it falls in, else unknown. */
export function pointPhase(point, phases) { return (typeof point?.phase === 'string' && point.phase) || phaseAt(phases, point?.timestamp_ms) || 'unknown'; }

/** Whether a track point has a position to draw: latitude, longitude and altitude in range. */
export function usableTrackPoint(p) {
  const lat = p?.latitude, lon = p?.longitude, alt = p?.altitude_m;
  return finite(lat) && finite(lon) && finite(alt) && Math.abs(lat) <= 90 && Math.abs(lon) <= 180 && alt >= -20000 && alt <= 1e7;
}

/** Contiguous runs of one phase over the points; consecutive runs share their boundary point so the
 * line is unbroken, and a point with `break_before` (a gap in the recording) starts a new run. */
export function phaseRuns(points, phases) {
  const runs = [];
  for (const p of (Array.isArray(points) ? points : []).slice(0, MAX_TRACK_POINTS)) {
    if (!usableTrackPoint(p)) continue;
    const phase = pointPhase(p, phases), last = runs[runs.length - 1];
    if (p.break_before === true && last) { runs.push({phase, points: [p]}); continue; }
    if (last && last.phase === phase) last.points.push(p);
    else runs.push({phase, points: last ? [last.points[last.points.length - 1], p] : [p]});
  }
  return runs;
}

/** The track up to the replay cursor (all of it when at_ms is not a number). */
export function trackUntil(doc, atMs) {
  const points = Array.isArray(doc?.points) ? doc.points : [];
  return finite(atMs) ? points.filter(p => p?.timestamp_ms <= atMs) : points;
}

/** The apogee position: the station's apogee event (positioned), else none. */
export function apogeeOf(doc, atMs) {
  const e = (Array.isArray(doc?.events) ? doc.events : []).find(x => x?.kind === 'apogee' && finite(x.latitude) && finite(x.longitude) && finite(x.altitude_m));
  return e && (!finite(atMs) || e.t_ms <= atMs) ? e : null;
}

const pointKey = p => p ? `${p.timestamp_ms}|${p.latitude}|${p.longitude}|${p.altitude_m}|${p.phase ?? ''}|${p.break_before === true}` : '';

/** The station's flight track as the maps draw it: a FlownTrack per recorded span (a point with
 * `break_before` starts a new one), split into runs of one phase exactly as phaseRuns splits the
 * points. Feed it every reply (sync): a reply that is the track drawn plus new points only adds
 * those (each span's PathBuffer rewrites its unconfirmed tail and grows at its end); anything else
 * (another flight, a replay cursor moved back, a thinned track, a drawn point's phase changed)
 * starts again. `frame` maps (lat, lon, alt) to [e, n, u] metres; without one it is localFrame
 * around the first point. Points out of time order are left out. */
export class PhasedTrack {
  constructor({frame = null, track = {}} = {}) { this.fixedFrame = frame; this.options = track; this.version = 0; this.reset(); }
  reset() {
    this.frame = this.fixedFrame; this.spans = []; this.consumed = 0; this.phaseOf = [];
    this.firstKey = ''; this.lastKey = ''; this.phasesKey = ''; this.version++;
  }
  /** Takes a reply ({points, phases}) and the replay cursor: 'unchanged', 'appended' or 'reset'
   * (everything drawn before is gone; a renderer draws the spans again). */
  sync(doc, atMs) {
    const points = trackUntil(doc, atMs), phases = doc?.phases;
    const n = Math.min(points.length, MAX_TRACK_POINTS);
    const phasesKey = JSON.stringify(Array.isArray(phases) ? phases : null);
    let reset = false;
    if (this.consumed) {
      reset = n < this.consumed || pointKey(points[0]) !== this.firstKey || pointKey(points[this.consumed - 1]) !== this.lastKey;
      // New phase segments (the live segment closing) recolour the drawn path only when they move a drawn point.
      for (let i = 0; !reset && phasesKey !== this.phasesKey && i < this.consumed; i++) reset = pointPhase(points[i], phases) !== this.phaseOf[i];
    }
    if (reset) this.reset();
    this.phasesKey = phasesKey;
    if (n === this.consumed) return reset ? 'reset' : 'unchanged';
    for (let i = this.consumed; i < n; i++) this.#add(points[i], pointPhase(points[i], phases));
    this.consumed = n; this.firstKey = pointKey(points[0]); this.lastKey = pointKey(points[n - 1]);
    this.version++;
    return reset ? 'reset' : 'appended';
  }
  #add(p, phase) {
    this.phaseOf.push(phase);
    if (!usableTrackPoint(p) || !finite(p.timestamp_ms)) return;
    this.frame ||= localFrame({lat: p.latitude, lon: p.longitude, alt_m: p.altitude_m});
    const pos = this.frame.toLocal(p.latitude, p.longitude, p.altitude_m);
    if (!Array.isArray(pos)) return;
    let span = this.spans[this.spans.length - 1];
    if (!span || p.break_before === true) this.spans.push(span = {track: new FlownTrack(this.options), phases: [], geo: []});
    if (span.track.length && p.timestamp_ms <= span.track.endT) return;
    if (span.track.add({t_ms: p.timestamp_ms, pos, vel: sampleVelocity(p)}) === 'appended') span.phases.push(phase);
  }
  /** Samples drawn, over all spans. */
  get sampleCount() { return this.spans.reduce((n, s) => n + s.track.length, 0); }
  /** Runs of one phase: {phase, span, from, to}, vertex indices into spans[span].track.buffer (`to`
   * included). Consecutive runs of a span share their boundary vertex; the segment between two
   * samples has the later sample's phase. A run of one vertex draws nothing but names its phase. */
  runs() {
    const out = [];
    this.spans.forEach((span, si) => {
      const seg = span.track.segStart;
      let run = null;
      span.phases.forEach((phase, i) => {
        if (run && run.phase === phase) { run.to = seg[i]; return; }
        run = run ? {phase, span: si, from: seg[i - 1], to: seg[i]} : {phase, span: si, from: seg[0], to: seg[0]};
        out.push(run);
      });
    });
    return out;
  }
  /** The runs as [lon, lat] lists (GeoJSON's order) through the frame: {phase, coordinates}. Only the
   * vertices written since the last call are converted (this takes the spans' buffers' changes). */
  geoRuns() {
    for (const span of this.spans) {
      const buf = span.track.buffer, {from, count} = buf.take(), p = buf.positions;
      span.geo.length = Math.min(span.geo.length, from, count);
      for (let i = span.geo.length; i < count; i++) { const g = this.frame.toGeo(p[i * 3], p[i * 3 + 1], p[i * 3 + 2]); span.geo.push([g.lon, g.lat]); }
    }
    return this.runs().map(r => ({phase: r.phase, coordinates: this.spans[r.span].geo.slice(r.from, r.to + 1)}));
  }
}
