// ---- the viewer's own position and heading between samples (docs/user-motion.md)
//
// Pure math, no map or DOM: the 2D map (07_follow_camera.js, 08_heading_and_gestures.js) asks
// "where is the viewer at time t" and "where does the heading arrow point after dt" on each frame
// it draws, and draws frames only while these say the dot or the arrow still moves. The frame hook
// is requestAnimationFrame today; a shared display-rate scheduler can call the same functions.
//
// Position: each fix is a point with, when the OS gives them, speed, course and accuracy. Between
// fixes the dot dead-reckons along the last fix's course at its speed, for at most
// USER_MOTION_HORIZON_MS and never further than the fix's accuracy radius; without a usable
// speed and course it stays on the fix. A new fix does not jump: the difference between where the
// dot was drawn and where the new fix puts it fades out over about one fix interval (smoothstep),
// so the path is continuous and ends on the new fix's own track.
//
// Heading: a shortest-arc first-order low-pass (no overshoot on a step, 359 -> 1 goes through 0),
// settled (no more frames) once within USER_HEADING_SETTLE_DEG of the sample.

const USER_MOTION_HORIZON_MS = 2000;
const USER_MOTION_BLEND_MIN_MS = 250;
const USER_MOTION_BLEND_MAX_MS = 1200;
// Below this the fix's speed is noise: no dead reckoning (a standing viewer's dot stays put).
const USER_MOTION_MIN_SPEED_MPS = 0.4;
// A jump this far from the drawn dot is a new place (a first good fix, a teleport), not motion.
const USER_MOTION_SNAP_M = 120;
// The dot counts as still once it moves less than this per frame.
const USER_MOTION_STILL_M = 0.02;
const USER_HEADING_TAU_MS = 90;
const USER_HEADING_SETTLE_DEG = 0.15;
const USER_MOTION_M_PER_DEG_LAT = 111320;

function userMotionFiniteOr(v, fallback) {
    const n = Number(v);
    return Number.isFinite(n) ? n : fallback;
}

/** A fix as the module keeps it: {lat, lon, atMs, accuracyM|null, vNorth, vEast (m/s)}, or null when it is no position. */
function userMotionNormalizeFix(fix, nowMs) {
    if (!fix) return null;
    const lat = Number(fix.lat), lon = Number(fix.lon);
    if (!Number.isFinite(lat) || !Number.isFinite(lon) || Math.abs(lat) > 90 || Math.abs(lon) > 180) return null;
    if (Math.abs(lat) < 1e-6 && Math.abs(lon) < 1e-6) return null;
    const accuracy = Number(fix.accuracyM);
    const speed = Number(fix.speedMps), course = Number(fix.courseDeg);
    let vNorth = 0, vEast = 0;
    if (Number.isFinite(speed) && speed >= USER_MOTION_MIN_SPEED_MPS && Number.isFinite(course) && course >= 0) {
        const r = course * Math.PI / 180;
        vNorth = speed * Math.cos(r);
        vEast = speed * Math.sin(r);
    }
    // A fix stamped in the future (a clock ahead of ours) counts from now.
    const atMs = Math.min(userMotionFiniteOr(fix.atMs, nowMs), nowMs);
    return {lat, lon, atMs, accuracyM: Number.isFinite(accuracy) && accuracy > 0 ? accuracy : null, vNorth, vEast};
}

/** Metres (north, east) from a to b, on the local plane (fine over a few km). */
function userMotionOffsetM(a, b) {
    let dLon = b.lon - a.lon;
    if (dLon > 180) dLon -= 360;
    if (dLon < -180) dLon += 360;
    return {north: (b.lat - a.lat) * USER_MOTION_M_PER_DEG_LAT,
        east: dLon * USER_MOTION_M_PER_DEG_LAT * Math.cos(a.lat * Math.PI / 180)};
}

function userMotionMoveM(p, north, east) {
    const lat = Math.max(-90, Math.min(90, p.lat + north / USER_MOTION_M_PER_DEG_LAT));
    const cosLat = Math.max(1e-6, Math.cos(p.lat * Math.PI / 180));
    let lon = p.lon + east / (USER_MOTION_M_PER_DEG_LAT * cosLat);
    if (lon > 180) lon -= 360;
    if (lon < -180) lon += 360;
    return {lat, lon};
}

/** Where the fix's own track puts the viewer at tMs: dead reckoning within the horizon and the accuracy. */
function userMotionTrackAt(fix, tMs) {
    const speed = Math.hypot(fix.vNorth, fix.vEast);
    if (speed <= 0) return {lat: fix.lat, lon: fix.lon, extrapolating: false};
    const dtMs = Math.max(0, Math.min(USER_MOTION_HORIZON_MS, tMs - fix.atMs));
    let reachM = speed * dtMs / 1000;
    const capM = fix.accuracyM == null ? Infinity : fix.accuracyM;
    const capped = reachM >= capM;
    if (capped) reachM = capM;
    const p = userMotionMoveM(fix, fix.vNorth / speed * reachM, fix.vEast / speed * reachM);
    return {lat: p.lat, lon: p.lon, extrapolating: !capped && tMs - fix.atMs < USER_MOTION_HORIZON_MS};
}

/** A new, empty track. */
function userMotionCreate() {
    return {fix: null, blend: null, intervalMs: 1000, lastFixAtMs: NaN};
}

/**
 * The viewer at tMs: {lat, lon, moving}, null before the first fix. `moving` is true while the dot
 * still changes (a fade from the last drawn point, or dead reckoning): the frame hook draws only then.
 */
function userMotionPositionAt(track, tMs) {
    if (!track || !track.fix) return null;
    const base = userMotionTrackAt(track.fix, tMs);
    let moving = base.extrapolating;
    let p = base;
    const b = track.blend;
    if (b) {
        const u = Math.max(0, Math.min(1, (tMs - b.startMs) / b.durMs));
        const k = 1 - u * u * (3 - 2 * u);
        // The last couple of centimetres are dropped: the fade ends exactly on the track.
        if (Math.hypot(b.north, b.east) * k >= USER_MOTION_STILL_M) {
            p = userMotionMoveM(base, b.north * k, b.east * k);
            moving = true;
        }
    }
    return {lat: p.lat, lon: p.lon, moving};
}

/**
 * Takes a fix ({lat, lon, atMs, accuracyM, speedMps, courseDeg}; the last four optional) arriving at
 * nowMs. Returns "snap" (the first fix, or one far from the drawn dot: drawn there at once),
 * "blend" (the dot glides onto it) or "same" (the same fix again: nothing changes), null for no position.
 */
function userMotionAddFix(track, fix, nowMs) {
    const next = userMotionNormalizeFix(fix, nowMs);
    if (!next) return null;
    const prev = track.fix;
    if (prev && prev.lat === next.lat && prev.lon === next.lon && prev.vNorth === next.vNorth && prev.vEast === next.vEast) {
        // A repeat of the same position: the track is unchanged (a standing viewer's refresh).
        return "same";
    }
    const drawn = userMotionPositionAt(track, nowMs);
    if (Number.isFinite(track.lastFixAtMs)) {
        const gap = nowMs - track.lastFixAtMs;
        if (gap > 0 && gap < 10000) track.intervalMs = track.intervalMs * 0.6 + gap * 0.4;
    }
    track.lastFixAtMs = nowMs;
    track.fix = next;
    if (!drawn) {
        track.blend = null;
        return "snap";
    }
    const start = userMotionTrackAt(next, nowMs);
    const d = userMotionOffsetM(start, drawn);
    if (Math.hypot(d.north, d.east) >= USER_MOTION_SNAP_M) {
        track.blend = null;
        return "snap";
    }
    const durMs = Math.max(USER_MOTION_BLEND_MIN_MS, Math.min(USER_MOTION_BLEND_MAX_MS, track.intervalMs));
    track.blend = {north: d.north, east: d.east, startMs: nowMs, durMs};
    return "blend";
}

/** The shortest signed turn from a to b, degrees in (-180, 180]. */
function userHeadingTurnDeg(a, b) {
    let d = ((b - a) % 360 + 540) % 360 - 180;
    if (d === -180) d = 180;
    return d;
}

/**
 * One frame of the heading low-pass: the arrow at `current` turns toward `target` over dtMs, the
 * short way round, never past it. Returns {deg, settled}; settled means no more frames are needed.
 */
function userHeadingStep(current, target, dtMs, tauMs = USER_HEADING_TAU_MS) {
    const t = ((Number(target) % 360) + 360) % 360;
    if (!Number.isFinite(t)) return {deg: current, settled: true};
    if (current == null || !Number.isFinite(Number(current))) return {deg: t, settled: true};
    const diff = userHeadingTurnDeg(Number(current), t);
    if (Math.abs(diff) < USER_HEADING_SETTLE_DEG) return {deg: t, settled: true};
    const alpha = 1 - Math.exp(-Math.max(0, dtMs) / Math.max(1, tauMs));
    const next = ((Number(current) + diff * alpha) % 360 + 360) % 360;
    const left = userHeadingTurnDeg(next, t);
    if (Math.abs(left) < USER_HEADING_SETTLE_DEG) return {deg: t, settled: true};
    return {deg: next, settled: false};
}

// A reader can keep the map still while holding a device. Ignore sub-degree compass jitter,
// then ease along the short arc. A long pause cannot cause a one-frame camera jump.
const USER_CAMERA_DEADBAND_DEG = 0.8;
const USER_CAMERA_TURN_DEG_PER_S = 170;
function userCameraHeadingStep(current, target, dtMs) {
    if (!Number.isFinite(target)) return {deg: current, settled: true};
    if (!Number.isFinite(current)) return {deg: target, settled: true};
    const diff = userHeadingTurnDeg(current, target);
    if (Math.abs(diff) <= USER_CAMERA_DEADBAND_DEG) return {deg: current, settled: true};
    const elapsed = Math.max(0, Math.min(80, Number(dtMs) || 0));
    const eased = Math.abs(diff) * -Math.expm1(-elapsed / 110);
    const step = Math.min(eased, USER_CAMERA_TURN_DEG_PER_S * elapsed / 1000);
    return {deg: (current + Math.sign(diff) * step + 360) % 360, settled: Math.abs(diff) - step <= USER_CAMERA_DEADBAND_DEG};
}
