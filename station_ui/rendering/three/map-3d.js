// The map tab's 3D view: the station's terrain and imagery (terrain.js, the same offline-cached
// sources as the 2D map), the rocket track coloured by flight phase, map overlays (flight plans,
// loss-of-signal predictions, search coverage), the stations and the pad. Phases, overlays and
// stations all come from the station; nothing here derives physics or phases.
//
// Inputs (all optional, any order):
//   view.setTrack(doc, {at_ms})  doc = GET /api/flight_phases or GET /api/recordings/{id}/replay/trajectory
//   view.setTerrain(heightmapDoc, status, centre, nearDoc)   GET /api/terrain/heightmap (+ /api/terrain/status, + the
//     finer heightmap of the inner quarter: the same request with extent_m / 4)
//   view.setBuildings(doc), view.setBuildingsEnabled(on)   GET /api/buildings (buildings.js)
//   window.__gs26_map_overlays + 'gs26-map-overlays' event   MapOverlay[] (CONTRACT.md)
//   window.__gs26_pending_stations + 'gs26-map-stations' event   [{role, lat, lon, live}] (gs, rrls, pad)
//   window.__gs26_flight_track + 'gs26-flight-track' event   the same doc as setTrack
//   window.__gs26_user_lat/lon, __gs26_rocket_lat/lon + 'gs26-map-markers' event   the viewer's and the rocket's position
//   window.__gs26_user_heading_deg + 'gs26-user-heading' event   the device heading (compass), degrees from north
//   window.__gs26_user_alt/_alt_ref, __gs26_rocket_alt/_alt_ref, stations' alt_m/alt_ref   heights and their datum
// Markers stand at their real height (converted to the terrain's datum by terrain.js) with a thin
// line down to the ground and their height above it; without an altitude they sit on the ground.
// On-map controls match the 2D map's (static/ground_map/): zoom, locate (off -> follow me -> follow me
// heading up -> off; dragging the map ends following) and the compass (reset north, shown when rotated).
// The locate button's icons, labels and colours are the 2D map's (LOCATE_ICONS; tests/map-3d.test.mjs).
// Switching 2D <-> 3D keeps the view: centre, zoom (as the camera distance at the same ground scale),
// bearing and the follow mode pass between the views (viewState / setViewState, the 2D map's
// getGroundMapViewState / applyGroundMapViewState); only the locate button or R re-centres.
// The ground follows the view: wantedTerrainCentre() tells the app (map_3d.rs) where to fetch the
// station's heightmap next when the view moves away from the ground built so far.
// Load and camera problems (no DEM, imagery tiles failing, a camera that is not a number or under the
// ground, lost WebGL context) are queued, rate-limited, on window.__gs26_map3d_log for the app's log.
// Gestures are a navigation app's (Google Maps, Apple Maps) and the 2D map's (MapLibre's own
// handlers, static/ground_map/): one finger (or a left mouse drag) grabs the ground and pans, the
// point under the finger staying under it, and a quick release flings the map on, slowing down. A
// pinch zooms about the fingers' midpoint and a twist turns the map about it; both slide with the
// midpoint. Two fingers sliding up or down together tilt the view. A two-finger gesture is decided
// from the fingers' first ~10 px (pinch, twist, tilt or slide); a pinch then turns only past a
// 25 px twist and a twist zooms only past a 7% spread, so a pinch never turns by accident, and a
// tilt does nothing else. Double tap zooms in at the finger, a two-finger tap zooms out, and a
// double tap held down zooms while dragging (down zooms in). Scroll zooms at the cursor (a trackpad
// pinch too); a right-drag or Ctrl/Shift-drag turns (sideways) and tilts (up and down). Panning,
// turning and tilting end following; zooming keeps it, about the viewer.
// Rendering is on demand (no continuous loop) with the pixel ratio capped, for phones and the Pi.
// No attribution or status text is drawn on the map: the station's credits (GET /api/credits) and
// its offline coverage (GET /api/terrain/status) are on the About page.
import * as T from './three.module.js';
import {gpsToLocal, validGps} from './replay-scene.js';
import {loadTerrain, groundOffset, placeholderTerrain, localToGps, TERRAIN_DEFAULTS, TERRAIN_LIGHT, orthometricHeight, markerHeight, aboveGroundText} from './terrain.js';
import {BuildingsLayer} from './buildings.js';

export const PHASE_COLORS = Object.freeze({pad: '#94a3b8', boost: '#f97316', coast: '#facc15', apogee: '#ffffff', drogue: '#38bdf8', main: '#22c55e', landed: '#a78bfa', unknown: '#64748b'});
export const PHASE_LABELS = Object.freeze({pad: 'Pad', boost: 'Powered ascent', coast: 'Coast', apogee: 'Apogee', drogue: 'Drogue descent', main: 'Main descent', landed: 'Landed', unknown: 'Unknown'});
export const PHASE_ORDER = Object.freeze(['pad', 'boost', 'coast', 'apogee', 'drogue', 'main', 'landed']);
export const LOS_COLOR = '#f472b6', PLAN_ELLIPSE_COLOR = '#a78bfa', SWATH_COLOR = '#22c55e', UNCOVERED_COLOR = '#ef4444';
export const SEARCHER_COLORS = Object.freeze(['#0ea5e9', '#eab308', '#ec4899', '#14b8a6', '#f97316', '#8b5cf6']);
const VIEWS = new Set();
/** The 3D tilt last used, so switching back to 3D keeps it (the 2D map has none). */
let lastTilt = null;
// The rocket and viewer markers, shared with the 2D map (static/ground_map/03_geometry_and_markers.js
// draws the same path and colours; tests/map-3d.test.mjs checks they stay identical).
export const ROCKET_PATH = 'M12 1.5C14.7 3.7 16 7.2 16 11.2V16.4L18.8 19V22.5L15.2 20.6H8.8L5.2 22.5V19L8 16.4V11.2C8 7.2 9.3 3.7 12 1.5Z';
export const ROCKET_FILL = '#f97316', ROCKET_STROKE = '#0f172a', ROCKET_WINDOW = '#f8fafc';
export const USER_DOT_FILL = '#2563eb', USER_DOT_RING = '#f8fafc', USER_HEADING_FILL = '#3b82f6';
export const GUIDE_COLOR = '#ef4444';
// The ground's and the buildings' light (terrain.js TERRAIN_LIGHT, shared with the 3D flight replay).
export {TERRAIN_LIGHT};
/** Mouse turn (right- or Ctrl/Shift-drag): radians of bearing per pixel sideways (MapLibre's 0.8 degrees). */
export const ORBIT_RAD_PER_PX = 0.8 * Math.PI / 180;
/** Tilt: radians per pixel up or down, for a mouse drag and two fingers alike (MapLibre's 0.5 degrees). */
export const TILT_RAD_PER_PX = 0.5 * Math.PI / 180;
/** The tilt range: from nearly straight down to nearly level (radians from straight down). */
export const PHI_MIN = 0.12, PHI_MAX = 1.52;
const STATION_NAMES = Object.freeze({gs: 'GS', rrls: 'RRLS', pad: 'Pad'});

const rad = d => d * Math.PI / 180, deg = r => r * 180 / Math.PI;
export const normalizeDeg = d => ((d % 360) + 360) % 360;
/** The camera's compass bearing (the direction it looks, degrees from north) for an orbit angle. */
export function bearingOfTheta(theta) {return normalizeDeg(deg(theta - Math.PI / 2));}
export function thetaOfBearing(bearing) {return Math.PI / 2 + rad(bearing);}
export const clampPhi = phi => Math.max(PHI_MIN, Math.min(PHI_MAX, phi));
/**
 * Mouse turn and tilt: dragging right raises the bearing, as MapLibre's rotate does, so the ground
 * under the cursor follows it; dragging down tilts the view towards straight down.
 */
export function orbitAngles(theta, phi, dx, dy) {
  return {theta: theta + dx * ORBIT_RAD_PER_PX, phi: clampPhi(phi - dy * TILT_RAD_PER_PX)};
}
/** Two fingers sliding together by dy pixels (up is negative): up tilts towards the horizon. */
export function tiltAngle(phi, dy) {return clampPhi(phi - dy * TILT_RAD_PER_PX);}

// ---- gestures and grab-the-ground panning (pure; tests/map-3d-gestures.test.cjs)
/** Per-finger pixels a two-finger gesture moves before it is decided (pinch, twist, tilt or slide). */
export const GESTURE_DECIDE_PX = 10;
/** A twist counts this much against a slide or a pinch, so a sloppy slide never turns the map. */
export const ROTATE_WEIGHT = 0.75;
/** Once decided, a pinch also turns past this twist (arc pixels) and a twist also zooms past this spread (log2), as MapLibre. */
export const ROTATE_JOIN_PX = 25, ZOOM_JOIN_LOG2 = 0.1;
/** Taps (MapLibre's): a tap moves under 10 px and lasts under 500 ms; a second within 500 ms and 30 px is a double tap. */
export const TAP_SLOP_PX = 10, TAP_MAX_MS = 500, DOUBLE_TAP_MS = 500, DOUBLE_TAP_PX = 30;
/** A double tap held and dragged: 128 px down zooms in one level (MapLibre's), up zooms out. */
export const TAP_DRAG_PX_PER_LEVEL = 128;
/** Double tap, two-finger tap and the zoom buttons ease over this many milliseconds. */
export const ZOOM_EASE_MS = 300;
/** Scroll: pixels per zoom level for a wheel and for a trackpad pinch (ctrlKey), as MapLibre. */
export const WHEEL_PX_PER_LEVEL = 450, PINCH_WHEEL_PX_PER_LEVEL = 100;
/** Sideways (or Shift) scroll turns the map, as on the 2D map (WHEEL_ROTATE_DEG_PER_PIXEL). */
export const WHEEL_ROTATE_DEG_PER_PX = 0.18;
/**
 * Fling after a pan: the release speed (px/ms, measured over the last FLING_SAMPLE_MS and capped
 * like MapLibre's 1400 px/s) decays exponentially with FLING_TAU_MS; a release slower than
 * FLING_MIN_SPEED, or after the finger rested FLING_REST_MS, does not fling.
 */
export const FLING = Object.freeze({sampleMs: 100, restMs: 50, minSpeed: 0.08, maxSpeed: 1.4, tauMs: 250, stopSpeed: 0.01});
/** Midpoint, spacing and angle (screen radians, y down) of two fingers [[x, y], [x, y]]. */
export function fingerPair(fingers) {
  const [a, b] = fingers;
  return {mid: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], d: Math.hypot(b[0] - a[0], b[1] - a[1]), angle: Math.atan2(b[1] - a[1], b[0] - a[0])};
}
/**
 * How far two fingers moved, from `from` to `to`, as each finger's own travel in pixels: pan (the
 * midpoint), pinch (half the change in spacing) and rotate (the arc of the twist); with the zoom
 * factor (the camera distance multiplies by it) and the twist (screen radians, clockwise positive).
 */
export function twoFingerMotion(from, to) {
  const p = fingerPair(from), q = fingerPair(to);
  const turn = Math.atan2(Math.sin(q.angle - p.angle), Math.cos(q.angle - p.angle));
  return {pan: Math.hypot(q.mid[0] - p.mid[0], q.mid[1] - p.mid[1]), pinch: Math.abs(q.d - p.d) / 2, rotate: Math.abs(turn) * Math.max(p.d, q.d) / 2,
    zoom: Math.max(1, p.d) / Math.max(1, q.d), turn, from: p, to: q};
}
/**
 * Two fingers sliding to tilt, as MapLibre's touchPitch: side by side (further apart across than
 * up and down), each moving more up or down than sideways, both the same way.
 */
export function isTiltSlide(from, to) {
  const a = [to[0][0] - from[0][0], to[0][1] - from[0][1]], b = [to[1][0] - from[1][0], to[1][1] - from[1][1]];
  const sideBySide = Math.abs(from[1][0] - from[0][0]) >= Math.abs(from[1][1] - from[0][1]);
  const vertical = v => Math.abs(v[1]) > Math.abs(v[0]);
  return sideBySide && vertical(a) && vertical(b) && (a[1] > 0) === (b[1] > 0);
}
/**
 * What a two-finger gesture is, decided once from the fingers' motion since they went down:
 * 'zoom' (a pinch), 'rotate' (a twist), 'tilt' (sliding up or down together) or 'pan' (sliding
 * any other way), whichever moved the fingers most (a tie is a pinch: one finger held while the
 * other moves away is a zoom); null until one passes threshold.
 * Touch screens report each finger's move on its own: the view decides once both fingers have
 * moved, or one alone has gone well past the threshold (gestureSettled).
 */
export function classifyTwoFinger(from, to, threshold = GESTURE_DECIDE_PX) {
  const m = twoFingerMotion(from, to), rotate = m.rotate * ROTATE_WEIGHT, best = Math.max(m.pan, m.pinch, rotate);
  if (!(best >= threshold)) return null;
  if (best === m.pinch) return 'zoom';
  if (best === m.pan) return isTiltSlide(from, to) ? 'tilt' : 'pan';
  return 'rotate';
}
/**
 * What joins a decided gesture (pinch, twist or slide) since the fingers went down: zoom past a
 * ZOOM_JOIN_LOG2 spread, a turn past a ROTATE_JOIN_PX twist (measured, as MapLibre, on the
 * smaller spacing). A tilt is never joined.
 */
export function twoFingerJoins(from, to) {
  const m = twoFingerMotion(from, to);
  return {zoom: Math.abs(Math.log2(m.zoom)) >= ZOOM_JOIN_LOG2, rotate: Math.abs(m.turn) * Math.min(m.from.d, m.to.d) / 2 >= ROTATE_JOIN_PX};
}
/** Whether a two-finger gesture can be decided: both fingers reported a move, or one went 3x the threshold. */
export function gestureSettled(from, to, threshold = GESTURE_DECIDE_PX) {
  const moved = from.map((p, i) => Math.hypot(to[i][0] - p[0], to[i][1] - p[1]));
  return (moved[0] > 0 && moved[1] > 0) || Math.max(...moved) >= 3 * threshold;
}
/** Whether a second tap (down at `at`, `ms` timestamp) makes a double tap with the last tap. */
export function isDoubleTap(lastTap, at, ms, pointerType) {
  return !!lastTap && lastTap.type === pointerType && ms - lastTap.t <= DOUBLE_TAP_MS && Math.hypot(at[0] - lastTap.x, at[1] - lastTap.y) <= DOUBLE_TAP_PX;
}
/** The camera distance factor for a scroll of dy pixels (a trackpad pinch when pinch): scrolling down zooms out. */
export function wheelZoomFactor(dy, pinch = false) {return 2 ** (dy / (pinch ? PINCH_WHEEL_PX_PER_LEVEL : WHEEL_PX_PER_LEVEL));}
/** The camera distance factor for a double tap held and dragged dy pixels: down zooms in. */
export function tapDragZoomFactor(dy) {return 2 ** (-dy / TAP_DRAG_PX_PER_LEVEL);}
/**
 * The release velocity of a pan, [vx, vy] px/ms, from samples [[ms, x, y], ...]: over the last
 * FLING.sampleMs, capped at FLING.maxSpeed; null when too slow or the finger rested before lifting.
 */
export function releaseVelocity(samples, nowMs) {
  if (!samples?.length) return null;
  const last = samples[samples.length - 1];
  if (nowMs - last[0] > FLING.restMs) return null;
  const first = samples.find(s => last[0] - s[0] <= FLING.sampleMs) || last, dt = last[0] - first[0];
  if (!(dt > 0)) return null;
  let vx = (last[1] - first[1]) / dt, vy = (last[2] - first[2]) / dt;
  const speed = Math.hypot(vx, vy);
  if (!(speed >= FLING.minSpeed)) return null;
  if (speed > FLING.maxSpeed) {vx *= FLING.maxSpeed / speed;vy *= FLING.maxSpeed / speed;}
  return [vx, vy];
}
/** How far a fling at velocity v has carried the ground after t ms: v * tau * (1 - e^(-t/tau)); it never passes v * tau. */
export function flingOffset(v, tMs) {
  const k = FLING.tauMs * (1 - Math.exp(-Math.max(0, tMs) / FLING.tauMs));
  return [v[0] * k, v[1] * k];
}
/** Whether a fling at velocity v is still moving t ms after the release. */
export function flingMoving(v, tMs) {return Math.hypot(v[0], v[1]) * Math.exp(-tMs / FLING.tauMs) > FLING.stopSpeed;}
/**
 * Where a ray from `origin` along `dir` ([x, y, z], scene metres) meets the ground plane y = groundY,
 * as [x, z]. A ray that never meets it (at or above the horizon) or meets it farther than maxRange
 * (horizontal metres) stops at maxRange, so a drag near the horizon moves the map a bounded amount.
 */
export function rayGround(origin, dir, groundY, maxRange) {
  const across = Math.hypot(dir[0], dir[2]);
  let t = dir[1] < -1e-9 ? (groundY - origin[1]) / dir[1] : Infinity;
  if (!(t >= 0) || t * across > maxRange) t = across > 1e-9 ? maxRange / across : 0;
  return [origin[0] + dir[0] * t, origin[2] + dir[2] * t];
}
/** The camera distance kept within what the view can show (80 m to 250 km). */
export const clampDistance = d => Math.max(80, Math.min(250000, d));
const validRect = r => !!r && r.width > 0 && r.height > 0;
/** The locate button's next mode: off -> follow -> heading up (when a compass can answer) -> off. */
export function nextFollowMode(mode, compass) {
  if (mode === 'follow') return compass ? 'user-up' : 'idle';
  return mode === 'user-up' ? 'idle' : 'follow';
}
// ---- the locate button (identical in static/ground_map/06_controls_and_sources.js)
/** Not following: an outline arrow. Following: the same arrow filled. Heading up: an upright arrow. */
export const LOCATE_ICON_IDLE = '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false"><path d="M20.5 3.5L3.5 10.6L10.7 13.3L13.4 20.5Z" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/></svg>';
export const LOCATE_ICON_FOLLOW = '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false"><path d="M20.5 3.5L3.5 10.6L10.7 13.3L13.4 20.5Z" fill="currentColor" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/></svg>';
export const LOCATE_ICON_USER_UP = '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false"><path d="M12 2.5L19.5 20.5L12 16.6L4.5 20.5Z" fill="currentColor" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/></svg>';
export const LOCATE_ICONS = Object.freeze({idle: LOCATE_ICON_IDLE, follow: LOCATE_ICON_FOLLOW, 'user-up': LOCATE_ICON_USER_UP});
/** Following: white on a solid blue button with a light ring, in light and dark themes alike. */
export const LOCATE_ACTIVE_BACKGROUND = '#1d4ed8', LOCATE_ACTIVE_TEXT = '#ffffff', LOCATE_ACTIVE_RING = '#93c5fd';
/** What the locate button says in each mode (its label and tooltip). */
export function locateLabel(mode, compass) {
  if (mode === 'user-up') return 'Following your location, heading up. Tap to stop following';
  if (mode === 'follow') return compass ? 'Following your location. Tap for heading up' : 'Following your location. Tap to stop following';
  return 'Not following your location. Tap to follow';
}

// ---- keeping the view across the 2D/3D switch
/** MapLibre's ground resolution (512 px tiles): metres per pixel at a latitude and zoom. */
export function metresPerPixel(lat, zoom) {return 40075016.686 * Math.cos(rad(lat)) / (512 * 2 ** zoom);}
/** The camera distance that shows the ground at the target at the 2D map's scale for that zoom. */
export function distanceForZoom(zoom, lat, heightPx, fovDeg = 50) {
  return metresPerPixel(lat, zoom) * heightPx / (2 * Math.tan(rad(fovDeg) / 2));
}
/** The 2D zoom with the ground scale the 3D camera shows at its target. */
export function zoomForDistance(distance, lat, heightPx, fovDeg = 50) {
  return Math.log2(40075016.686 * Math.cos(rad(lat)) * heightPx / (512 * 2 * Math.tan(rad(fovDeg) / 2) * distance));
}
const FOLLOW_MODES = new Set(['idle', 'follow', 'user-up']);
/** A view state is {lat, lon, zoom, bearing, follow} (the 2D map's, or this view's); null when unusable. */
export function normalizeViewState(state) {
  if (!state || typeof state !== 'object') return null;
  const lat = Number(state.lat), lon = Number(state.lon), zoom = Number(state.zoom), bearing = Number(state.bearing);
  if (!Number.isFinite(lat) || !Number.isFinite(lon) || Math.abs(lat) > 90 || Math.abs(lon) > 180 || !Number.isFinite(zoom)) return null;
  return {lat, lon, zoom, bearing: Number.isFinite(bearing) ? normalizeDeg(bearing) : 0, follow: FOLLOW_MODES.has(state.follow) ? state.follow : 'idle'};
}

// ---- the 3D map's log (window.__gs26_map3d_log; map_3d.rs writes it to frontend.log)
const REPORTED = new Map();
const REPORT_EVERY_MS = 60000, REPORT_QUEUE_MAX = 40;
/** Queues one log line; a kind is logged at most once a minute. Returns whether it was queued. */
export function report3d(kind, detail, now = Date.now()) {
  const last = REPORTED.get(kind);
  if (last != null && now - last < REPORT_EVERY_MS) return false;
  REPORTED.set(kind, now);
  queueLine(`warn ${kind}: ${detail}`);
  return true;
}
/** Queues a success once per key per session (a view, an area): "info kind: detail". */
const INFORMED = new Set();
export function info3d(kind, key, detail) {
  const id = `${kind}|${key}`;
  if (INFORMED.has(id)) return false;
  INFORMED.add(id);
  queueLine(`info ${kind}: ${detail}`);
  return true;
}
function queueLine(line) {
  try {console.info('[3D map]', line);} catch {}
  if (typeof window === 'undefined') return;
  const queue = Array.isArray(window.__gs26_map3d_log) ? window.__gs26_map3d_log : (window.__gs26_map3d_log = []);
  queue.push(line);if (queue.length > REPORT_QUEUE_MAX) queue.splice(0, queue.length - REPORT_QUEUE_MAX);
}
export function resetReports() {REPORTED.clear();INFORMED.clear();}
/**
 * Where a point is, for the log, relative to the scene origin (the pad): the log holds no
 * coordinates (README, "Logs ... exclude location coordinates").
 */
export function placeText(origin, lat, lon) {
  const l = Array.isArray(origin) ? gpsToLocal([lat, lon, origin[2] || 0], [origin[0], origin[1], origin[2] || 0]) : null;
  if (!l) return 'an unplaced area';
  const d = Math.hypot(l[0], l[2]);
  if (d < 500) return 'the pad area';
  const dirs = ['N', 'NE', 'E', 'SE', 'S', 'SW', 'W', 'NW'], b = normalizeDeg(deg(Math.atan2(l[0], -l[2])));
  return `${d >= 10000 ? Math.round(d / 1000) : (d / 1000).toFixed(1)} km ${dirs[Math.round(b / 45) % 8]} of the pad`;
}

// ---- sky and haze: a gradient dome around the camera; the fog's colour is its horizon
export const SKY_ZENITH = '#4f86c6', SKY_HORIZON = '#c9dcec';
/** Sky colour at an elevation (sin of the angle above the horizon, -1..1). */
export function skyColorAt(t) {
  const k = Math.max(0, Math.min(1, t / 0.45)) ** 0.7;
  const a = new T.Color(SKY_HORIZON), b = new T.Color(SKY_ZENITH);
  return a.lerp(b, k);
}
/** Haze over the ground: from a little past the view's centre to a few ground widths beyond it. */
export function hazeRange(distance, extent) {
  const near = Math.max(1500, distance * 0.9 + extent * 0.3), far = Math.max(near + 4000, distance * 1.4 + extent * 1.6);
  return {near, far};
}

/** Whether this device can give a compass heading (now or after the permission prompt). */
export function compassPossible(heading) {
  if (Number.isFinite(heading)) return true;
  const D = typeof DeviceOrientationEvent === 'undefined' ? null : DeviceOrientationEvent;
  return !!D && (typeof D.requestPermission === 'function' || (typeof navigator !== 'undefined' && (navigator.maxTouchPoints || 0) > 0));
}
/** Asks for the compass from a user gesture (iOS needs one); the 2D map runtime owns the listener. */
export function requestCompass() {
  try {window.__gs26_compass_permission_request_allowed = true;window.__gs26_disable_compass = false;window.initCompassOnce?.();} catch {}
}
/** The rocket glyph (points up; rotate for its course). */
export function rocketSvg(size = 34) {
  return `<svg viewBox="0 0 24 24" width="${size}" height="${size}" aria-hidden="true" style="display:block;overflow:visible"><path d="${ROCKET_PATH}" fill="none" stroke="${ROCKET_WINDOW}" stroke-width="3.2" stroke-linejoin="round"/><path d="${ROCKET_PATH}" fill="${ROCKET_FILL}" stroke="${ROCKET_STROKE}" stroke-width="1.4" stroke-linejoin="round"/><circle cx="12" cy="9.6" r="1.9" fill="${ROCKET_WINDOW}" stroke="${ROCKET_STROKE}" stroke-width="0.9"/></svg>`;
}
/** The viewer: a blue dot with a heading fan (the fan is rotated separately). */
export function userSvg(size = 64) {
  return `<svg viewBox="0 0 64 64" width="${size}" height="${size}" aria-hidden="true" style="display:block;overflow:visible"><g class="gs26-map3d-user-heading" style="transform-origin:32px 32px"><path d="M32 32L21.6 2.8A31 31 0 0 1 42.4 2.8Z" fill="${USER_HEADING_FILL}" fill-opacity="0.38"/></g><circle cx="32" cy="32" r="9.5" fill="${USER_DOT_RING}"/><circle cx="32" cy="32" r="6.8" fill="${USER_DOT_FILL}"/></svg>`;
}
/** The course of the last movement of at least minM metres (local [x, y, z] points), or null. */
export function lastMovement(points, minM = 3) {
  const last = points.at?.(-1);if (!last) return null;
  for (let i = points.length - 2; i >= Math.max(0, points.length - 64); i--) {
    const p = points[i], d = Math.hypot(last[0] - p[0], last[1] - p[1], last[2] - p[2]);
    if (d >= minM) return [p, last];
  }
  return null;
}
const CONTROL_CSS = `
.gs26-map3d-controls{position:absolute;right:10px;top:calc(var(--gs26-map-ctrl-top,0px) + 10px);display:flex;flex-direction:column;align-items:flex-end;gap:10px;z-index:3;pointer-events:none}
.gs26-map3d-ctrl-group{pointer-events:auto;background:var(--gs26-panel-background,#142033);border:1px solid var(--gs26-border,#46566e);border-radius:10px;overflow:hidden;box-shadow:0 3px 12px #0003}
.gs26-map3d-ctrl-group[hidden]{display:none}
.gs26-map3d-ctrl-group button{position:relative;display:grid;place-items:center;box-sizing:border-box;width:44px;min-width:44px;height:44px;min-height:44px;padding:0;margin:0;border:0;border-radius:0;background:var(--gs26-button-background,#1e293b);color:var(--gs26-button-text,#e2e8f0);font:500 25px/1 system-ui,sans-serif;cursor:pointer;touch-action:manipulation}
.gs26-map3d-ctrl-group button+button{border-top:1px solid var(--gs26-border,#46566e)}
.gs26-map3d-ctrl-group button:hover:not(:disabled){filter:brightness(1.15)}
.gs26-map3d-ctrl-group button:focus-visible{outline:2px solid #60a5fa;outline-offset:-3px}
.gs26-map3d-locate i{display:grid;place-items:center;width:22px;height:22px;font-style:normal;line-height:0}
.gs26-map3d-ctrl-group button.gs26-map3d-locate[data-mode="follow"],.gs26-map3d-ctrl-group button.gs26-map3d-locate[data-mode="user-up"]{background:${LOCATE_ACTIVE_BACKGROUND};color:${LOCATE_ACTIVE_TEXT};box-shadow:inset 0 0 0 2px ${LOCATE_ACTIVE_RING}}
.gs26-map3d-north i{position:relative;display:block;width:18px;height:18px;transform-origin:50% 50%}
.gs26-map3d-north i::before{content:"";position:absolute;left:50%;top:1px;transform:translateX(-50%);border-left:6px solid transparent;border-right:6px solid transparent;border-bottom:10px solid #dc2626}
.gs26-map3d-north i::after{content:"N";position:absolute;left:50%;bottom:-1px;transform:translateX(-50%);font:800 8px/1 system-ui,sans-serif;color:currentColor}
.gs26-map3d-marker{position:absolute;left:0;top:0;pointer-events:none;will-change:transform}
.gs26-map3d-station{position:absolute;transform:translate(-50%,-50%);padding:3px 7px;border-radius:2px;font:700 12px/1.1 system-ui,sans-serif;color:#f8fafc;white-space:nowrap;pointer-events:none}
`;
function ensureControlStyles() {
  if (typeof document === 'undefined' || document.getElementById('gs26-map3d-styles')) return;
  const style = document.createElement('style');style.id = 'gs26-map3d-styles';style.textContent = CONTROL_CSS;document.head.append(style);
}
const PREDICTED_OPACITY = 0.55, MAX_POINTS = 8192, MAX_OVERLAYS = 24, MAX_LABELS = 32, MAX_DROP_LINES = 24;

/** Whether two heightmap replies describe the same ground (GET /api/terrain/heightmap). */
export function sameHeightmap(a, b) {
  if (!a || !b || typeof a !== 'object' || typeof b !== 'object') return false;
  return ['available', 'lat_deg', 'lon_deg', 'extent_m', 'size', 'zoom', 'base_m', 'scale_m', 'values'].every(k => a[k] === b[k]);
}

export function phaseColor(phase) {return PHASE_COLORS[phase] || PHASE_COLORS.unknown;}

/** The phase at t: [start_ms, end_ms) segments; the last also holds its end; null before the first. */
export function phaseAt(phases, t) {
  if (!Array.isArray(phases) || !Number.isFinite(t)) return null;
  let found = -1;
  for (let i = 0; i < phases.length; i++) if (phases[i].start_ms <= t) found = i; else break;
  if (found < 0) return null;
  const s = phases[found], last = found === phases.length - 1;
  if (Number.isFinite(s.end_ms) && (t > s.end_ms || (t === s.end_ms && !last))) return null;
  return s.phase;
}

/** A point's phase: the station's per-point phase, else the segment it falls in, else unknown. */
export function pointPhase(point, phases) {return (typeof point?.phase === 'string' && point.phase) || phaseAt(phases, point?.timestamp_ms) || 'unknown';}

/** Contiguous runs of one phase; consecutive runs share their boundary point so the line is unbroken. */
export function phaseRuns(points, phases) {
  const runs = [];
  for (const p of (Array.isArray(points) ? points : []).slice(0, MAX_POINTS)) {
    if (!validGps([p?.latitude, p?.longitude, p?.altitude_m])) continue;
    const phase = pointPhase(p, phases), last = runs[runs.length - 1];
    if (p.break_before === true && last) {runs.push({phase, points: [p]}); continue;}
    if (last && last.phase === phase) last.points.push(p);
    else {if (last) runs.push({phase, points: [last.points[last.points.length - 1], p]}); else runs.push({phase, points: [p]});}
  }
  return runs;
}

/** The track up to the replay cursor (all of it when at_ms is not a number). */
export function trackUntil(doc, atMs) {
  const points = Array.isArray(doc?.points) ? doc.points : [];
  return Number.isFinite(atMs) ? points.filter(p => p.timestamp_ms <= atMs) : points;
}

/** Legend rows for what is drawn: phases present (in order), the apogee marker and overlay kinds. */
export function legendEntries(doc, overlays = [], atMs) {
  const present = new Set(phaseRuns(trackUntil(doc, atMs), doc?.phases).map(r => r.phase));
  const rows = PHASE_ORDER.filter(p => p !== 'apogee' && present.has(p)).map(p => ({key: p, label: PHASE_LABELS[p], color: PHASE_COLORS[p], style: 'solid'}));
  if (present.has('unknown')) rows.push({key: 'unknown', label: PHASE_LABELS.unknown, color: PHASE_COLORS.unknown, style: 'solid'});
  if (apogeeOf(doc, atMs)) {
    const after = rows.findIndex(r => r.key === 'drogue' || r.key === 'main' || r.key === 'landed');
    rows.splice(after < 0 ? rows.length : after, 0, {key: 'apogee', label: PHASE_LABELS.apogee, color: PHASE_COLORS.apogee, style: 'marker'});
  }
  const kinds = new Set((Array.isArray(overlays) ? overlays : []).map(o => o?.kind));
  if (kinds.has('flight_plan')) rows.push({key: 'flight_plan', label: 'Predicted flight plan', color: PHASE_COLORS.boost, style: 'dashed'});
  if (kinds.has('los_prediction')) rows.push({key: 'los_prediction', label: 'Predicted: no signal', color: LOS_COLOR, style: 'dashed'});
  if (kinds.has('search_coverage')) rows.push({key: 'search_coverage', label: 'Search coverage', color: SWATH_COLOR, style: 'area'});
  return rows.filter((r, i) => rows.findIndex(x => x.key === r.key) === i);
}

/** The apogee position: the station's apogee event (positioned), else none. */
export function apogeeOf(doc, atMs) {
  const e = (Array.isArray(doc?.events) ? doc.events : []).find(x => x?.kind === 'apogee' && Number.isFinite(x.latitude) && Number.isFinite(x.longitude) && Number.isFinite(x.altitude_m));
  return e && (!Number.isFinite(atMs) || e.t_ms <= atMs) ? e : null;
}

/** Style of one overlay element (CONTRACT.md palette). */
export function overlayStyle(overlay, element = {}, index = 0) {
  const kind = overlay?.kind;
  if (kind === 'los_prediction') return {color: LOS_COLOR, opacity: element.kind === 'last_fix' ? 1 : 0.9, dashed: element.kind !== 'last_fix', fill: 0.15, ring: element.kind === 'predicted_position'};
  if (kind === 'search_coverage') {
    if (element.kind === 'search_swath') return {color: SWATH_COLOR, fill: 0.30, dashed: false, opacity: 0.9};
    if (element.kind === 'uncovered') return {color: UNCOVERED_COLOR, fill: 0.25, dashed: false, opacity: 0.9};
    return {color: SEARCHER_COLORS[index % SEARCHER_COLORS.length], opacity: 1, dashed: false};
  }
  if (element.kind === 'landing_ellipse') return {color: PLAN_ELLIPSE_COLOR, fill: 0.12, dashed: true, opacity: 0.9};
  const predicted = overlay?.predicted !== false || element.style === 'predicted';
  return {color: phaseColor(element.phase), opacity: predicted ? PREDICTED_OPACITY : 1, dashed: predicted};
}

// ------------------------------------------------------------------ view

const color = c => new T.Color(c);
function lineMaterial(style) {
  const common = {color: color(style.color), transparent: style.opacity < 1, opacity: style.opacity ?? 1, depthWrite: style.opacity >= 1};
  return style.dashed ? new T.LineDashedMaterial({...common, dashSize: 40, gapSize: 25}) : new T.LineBasicMaterial(common);
}
function makeLine(positions, style) {
  const g = new T.BufferGeometry();g.setAttribute('position', new T.Float32BufferAttribute(positions, 3));
  const line = new T.Line(g, lineMaterial(style));if (style.dashed) line.computeLineDistances();
  return line;
}
// DOM writes only when the value changes: a frame that moves nothing on screen writes nothing,
// so it adds no mutation and no style recalculation (the markers are placed at every frame).
const lastWritten = new WeakMap();
function written(el) {let w = lastWritten.get(el);if (!w) lastWritten.set(el, w = {});return w;}
export function setStyle(el, prop, value) {const w = written(el), k = 's:' + prop;if (w[k] === value) return false;w[k] = value;el.style[prop] = value;return true;}
export function setText(el, text) {const w = written(el);if (w.text === text) return false;w.text = text;el.textContent = text;return true;}
export function setData(el, key, value) {if (el.dataset[key] === value) return false;el.dataset[key] = value;return true;}
function disposeTree(o) {o?.traverse?.(n => {n.geometry?.dispose?.(); for (const m of [].concat(n.material || [])) {m.map?.dispose?.(); m.dispose?.();}});}

export class Map3dView {
  constructor(container, opts = {}) {
    this.container = container; this.opts = opts; this.doc = null; this.atMs = undefined;
    this.overlays = []; this.stations = []; this.dropLines = opts.dropLines !== false; this.shadow = opts.shadow !== false;
    this.heightmap = null; this.status = null; this.origin = null; this.terrain = null; this.terrainKey = '';
    this.buildingsDoc = null; this.buildingsEnabled = opts.buildings !== false;
    // North up to start with, like the 2D map.
    this.theta = thetaOfBearing(0); this.phi = 1.05; this.distance = 6000; this.target = new T.Vector3();
    this.labels = []; this.stationLabels = []; this.follow = 'idle'; this.heading = null; this.user = null; this.liveRocket = null;
    const host = document.createElement('div');host.className = 'gs26-map3d';
    host.style.cssText = 'position:absolute;inset:0;overflow:hidden;background:#0f172a;touch-action:none;user-select:none';
    host.tabIndex = 0;host.setAttribute('role', 'application');host.setAttribute('aria-label', '3D map: terrain, flight track coloured by phase, predictions, stations, the rocket and you. Drag to move the map, pinch or scroll to zoom, twist two fingers to turn, slide two fingers up or down to tilt, double-tap to zoom in, tap with two fingers to zoom out. Right-drag or Ctrl-drag turns and tilts. Arrow keys move, Shift+arrows turn and tilt.');
    container.append(host);this.host = host;
    try {
      this.renderer = new T.WebGLRenderer({antialias: !opts.lowPower, alpha: false, powerPreference: 'low-power'});
    } catch {this.renderer = null;}
    if (!this.renderer) {host.textContent = '3D needs WebGL, which this device does not provide. The 2D map stays available.';host.dataset.webgl = 'false';report3d('webgl-unavailable', 'no WebGL context: the 3D map cannot draw; the 2D map stays');return;}
    {
      const caps = this.renderer.capabilities;
      info3d('view-ready', 'session', `3D view ready: ${caps.isWebGL2 ? 'WebGL2' : 'WebGL1'}, max texture ${caps.maxTextureSize}, ${opts.lowPower ? 'phone' : 'full'} quality, ${host.clientWidth}x${host.clientHeight} px`);
    }
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, opts.maxPixelRatio || 1.5));
    this.renderer.outputColorSpace = T.SRGBColorSpace;
    host.append(this.renderer.domElement);this.renderer.domElement.style.cssText = 'display:block;width:100%;height:100%';
    this.scene = new T.Scene();this.scene.background = new T.Color(SKY_HORIZON);this.scene.fog = new T.Fog(SKY_HORIZON, 60000, 160000);
    this.sky = this.makeSky();this.scene.add(this.sky);
    // A lost GPU context (iOS frees them under memory pressure) is logged and redrawn when it returns.
    const canvas = this.renderer.domElement;
    canvas.addEventListener('webglcontextlost', e => {e.preventDefault();this.contextLost = true;host.dataset.webglContext = 'lost';report3d('webgl-context-lost', 'the 3D map lost its WebGL context; redrawing when it returns');});
    canvas.addEventListener('webglcontextrestored', () => {this.contextLost = false;host.dataset.webglContext = 'restored';report3d('webgl-context-restored', 'the 3D map got its WebGL context back');this.terrainKey = '';this.rebuild();});
    // The ground's relief reads from a low sun (TERRAIN_LIGHT): flat ground is as bright as before,
    // slopes facing the sun or away from it three times as far apart.
    this.scene.add(new T.HemisphereLight(0xffffff, TERRAIN_LIGHT.ground, TERRAIN_LIGHT.sky));const sun = new T.DirectionalLight(0xffffff, TERRAIN_LIGHT.sun);sun.position.set(...TERRAIN_LIGHT.direction);this.scene.add(sun);
    this.camera = new T.PerspectiveCamera(50, 1, 5, 400000);
    this.world = new T.Group();this.scene.add(this.world);
    this.trackGroup = new T.Group();this.overlayGroup = new T.Group();this.stationGroup = new T.Group();this.world.add(this.trackGroup, this.overlayGroup, this.stationGroup);
    this.buildings = new BuildingsLayer(T, {lowPower: opts.lowPower, enabled: this.buildingsEnabled});this.world.add(this.buildings.group);
    this.labelLayer = document.createElement('div');this.labelLayer.style.cssText = 'position:absolute;inset:0;pointer-events:none;font:12px/1.2 system-ui;color:#f8fafc;overflow:hidden';host.append(this.labelLayer);
    // The viewer and the rocket: DOM markers drawn like the 2D map's, placed at each render.
    this.userEl = document.createElement('div');this.userEl.className = 'gs26-map3d-marker gs26-map3d-user';this.userEl.innerHTML = userSvg();this.userEl.style.display = 'none';
    this.userHeadingEl = this.userEl.querySelector('.gs26-map3d-user-heading');
    // The viewer's height above the ground, under the dot (only when above it).
    this.userHeightEl = document.createElement('div');this.userHeightEl.className = 'gs26-map3d-user-height';
    this.userHeightEl.style.cssText = 'display:none;position:absolute;left:32px;top:50px;transform:translateX(-50%);padding:1px 5px;border-radius:5px;background:#0f172acc;color:#f8fafc;font:600 11px/1.3 system-ui;white-space:nowrap';
    this.userEl.append(this.userHeightEl);
    this.rocketEl = document.createElement('div');this.rocketEl.className = 'gs26-map3d-marker gs26-map3d-rocket';this.rocketEl.innerHTML = rocketSvg();this.rocketEl.style.display = 'none';
    this.labelLayer.append(this.userEl, this.rocketEl);
    this.legend = document.createElement('div');this.legend.className = 'gs26-map3d-legend';this.legend.setAttribute('role', 'list');this.legend.setAttribute('aria-label', 'Flight phase legend');
    this.legend.style.cssText = 'position:absolute;left:8px;bottom:8px;max-width:calc(100% - 70px);display:flex;flex-wrap:wrap;gap:4px 10px;padding:6px 8px;border-radius:8px;background:#0f172ad9;color:#e2e8f0;font:12px/1.3 system-ui;pointer-events:none';
    host.append(this.legend);
    this.controls();this.buildControlButtons();
    this.onOverlays = () => this.setOverlays(window.__gs26_map_overlays);
    this.onStations = () => this.setStations(window.__gs26_pending_stations);
    this.onTrack = () => this.setTrack(window.__gs26_flight_track);
    this.onMarkers = () => this.setPositions();
    this.onHeading = () => this.setHeading(Number(window.__gs26_user_heading_deg));
    window.addEventListener('gs26-map-overlays', this.onOverlays);window.addEventListener('gs26-map-stations', this.onStations);window.addEventListener('gs26-flight-track', this.onTrack);
    window.addEventListener('gs26-map-markers', this.onMarkers);window.addEventListener('gs26-user-heading', this.onHeading);
    this.readPositions();const h = Number(window.__gs26_user_heading_deg);if (window.__gs26_user_heading_deg != null && Number.isFinite(h)) this.heading = normalizeDeg(h);
    // The host's size as last observed: a frame reads no layout (that would force a style pass).
    this.resizeObserver = typeof ResizeObserver === 'function' ? new ResizeObserver(entries => {const r = entries.at(-1)?.contentRect;if (r) this.hostSize = [r.width, r.height];this.invalidate();}) : null;this.resizeObserver?.observe(host);
    if (Array.isArray(window.__gs26_map_overlays)) this.overlays = window.__gs26_map_overlays.slice(0, MAX_OVERLAYS);
    if (Array.isArray(window.__gs26_pending_stations)) this.stations = window.__gs26_pending_stations;
    if (window.__gs26_flight_track) this.doc = window.__gs26_flight_track;
    if (window.__gs26_map3d_buildings) this.buildingsDoc = window.__gs26_map3d_buildings;
    host.dataset.webgl = 'true';VIEWS.add(this);
    // The whole state, so its tilt (the 2D map's, or 3D's last) is kept too.
    if (normalizeViewState(opts.viewState)) this.setViewState(opts.viewState);
    this.rebuild();
  }

  /** A gradient dome (horizon to zenith) drawn behind everything and kept around the camera. */
  makeSky() {
    const g = new T.SphereGeometry(300000, 32, 16), pos = g.getAttribute('position'), colors = [];
    for (let i = 0; i < pos.count; i++) {const c = skyColorAt(pos.getY(i) / 300000);colors.push(c.r, c.g, c.b);}
    g.setAttribute('color', new T.Float32BufferAttribute(colors, 3));
    const sky = new T.Mesh(g, new T.MeshBasicMaterial({vertexColors: true, side: T.BackSide, fog: false, depthWrite: false, depthTest: false}));
    sky.name = 'sky';sky.renderOrder = -1;sky.frustumCulled = false;
    return sky;
  }

  // ---- the view across the 2D/3D switch
  /** The view as the 2D map understands it: {lat, lon, zoom, bearing, follow}; null before there is a scene. */
  viewState() {
    if (!this.origin) return null;
    const focus = this.follow !== 'idle' && this.userPosition() ? this.userPosition() : [this.target.x, this.target.y, this.target.z];
    const [lat, lon] = this.gpsOf(focus[0], focus[2]);
    const heightPx = this.host?.clientHeight || 600;
    return {lat, lon, zoom: zoomForDistance(this.distance, lat, heightPx, this.camera?.fov || 50), bearing: this.bearing, follow: this.follow, tilt: this.phi};
  }
  /** Takes a view state (the 2D map's): the same centre, ground scale, bearing and follow mode. */
  setViewState(state) {
    const v = normalizeViewState(state);if (!v) return false;
    this.pendingView = v;
    if (Number.isFinite(state.tilt)) this.phi = clampPhi(state.tilt);
    this.follow = v.follow;this.bearing = v.bearing;this.northAnim = null;
    const heightPx = this.host?.clientHeight || 600;
    this.distance = Math.max(80, Math.min(250000, distanceForZoom(v.zoom, v.lat, heightPx, this.camera?.fov || 50)));
    if (this.origin) this.placePendingView();
    this.updateControls();this.invalidate();
    return true;
  }
  placePendingView() {
    const v = this.pendingView;if (!v || !this.origin) return false;
    const l = this.local(v.lat, v.lon, this.origin[2]);if (!l) return false;
    this.target.set(l[0], this.heightAt(l[0], l[2]), l[2]);this.pendingView = null;this.cameraPlaced = true;
    return true;
  }
  /** [lat, lon] of a local point on the ground. */
  gpsOf(x, z) {return localToGps(this.origin[0], this.origin[1], x, -z);}
  /** Where the ground should be centred: the view's centre once it is well away from the ground built so far. */
  wantedTerrainCentre() {
    if (!this.origin) return null;
    const u = this.follow !== 'idle' ? this.userPosition() : null, focus = u ? [u[0], u[2]] : [this.target.x, this.target.z];
    if (!focus.every(Number.isFinite)) return null;
    const current = this.terrainCentre || [this.origin[0], this.origin[1]];
    const at = this.local(current[0], current[1], this.origin[2]) || [0, 0, 0];
    const extent = Number(this.heightmap?.extent_m) || this.opts.extent_m || TERRAIN_DEFAULTS.extent_m;
    if (Math.hypot(focus[0] - at[0], focus[1] - at[2]) < extent * 0.3) return current;
    const [lat, lon] = this.gpsOf(focus[0], focus[1]);
    return [Math.round(lat * 1000) / 1000, Math.round(lon * 1000) / 1000];
  }

  // ---- inputs
  setTrack(doc, {at_ms} = {}) {this.doc = doc && typeof doc === 'object' ? doc : null;this.atMs = at_ms;this.rebuild();}
  setOverlays(list) {this.overlays = Array.isArray(list) ? list.slice(0, MAX_OVERLAYS) : [];this.rebuildOverlays();this.renderLegend();this.invalidate();}
  setStations(list) {this.stations = Array.isArray(list) ? list : [];if (!this.origin) {this.rebuild();return;}this.rebuildStations();this.invalidate();}
  /**
   * centre: [lat, lon] the heightmap was fetched around (the ground's centre), else the origin.
   * near: the finer heightmap of the inner quarter around the same centre (optional).
   */
  setTerrain(heightmap, status, centre, near) {
    const nextCentre = Array.isArray(centre) && Number.isFinite(centre[0]) && Number.isFinite(centre[1]) ? [centre[0], centre[1]] : this.terrainCentre;
    if (status !== undefined) this.status = status;
    const nextNear = near && typeof near === 'object' && near.available === true ? near : null;
    // The same ground again (a repeated reply) keeps the ground built: no second load of it.
    const same = this.terrain && !this.terrain.placeholder && sameHeightmap(heightmap, this.heightmap) && (nextNear ? sameHeightmap(nextNear, this.nearHeightmap) : !this.nearHeightmap) && String(nextCentre) === String(this.terrainCentre);
    this.heightmap = heightmap || null;this.nearHeightmap = nextNear;this.terrainCentre = nextCentre;
    if (same) return;
    this.terrainKey = '';this.rebuild();
  }
  setOrigin(origin) {this.fallbackOrigin = origin;this.rebuild();}
  setDropLines(on) {this.dropLines = !!on;this.rebuildTrack();this.invalidate();}
  setShadow(on) {this.shadow = !!on;this.rebuildTrack();this.invalidate();}
  /** GET /api/buildings around the pad (null clears them). */
  setBuildings(doc) {this.buildingsDoc = doc && typeof doc === 'object' ? doc : null;this.rebuildBuildings();this.invalidate();}
  setBuildingsEnabled(on) {this.buildingsEnabled = !!on;this.buildings?.setEnabled(this.buildingsEnabled);if (this.host) this.host.dataset.buildingsEnabled = String(this.buildingsEnabled);this.invalidate();}
  /** The viewer's and the live rocket's positions from the window (Rust's js_update_markers). */
  readPositions() {
    const pair = (a, b) => {const lat = Number(window[a]), lon = Number(window[b]);return window[a] != null && window[b] != null && Number.isFinite(lat) && Number.isFinite(lon) && Math.abs(lat) <= 90 && Math.abs(lon) <= 180 ? [lat, lon] : null;};
    const user = pair('__gs26_user_lat', '__gs26_user_lon'), rocket = pair('__gs26_rocket_lat', '__gs26_rocket_lon');
    const userAlt = user ? orthometricHeight(window.__gs26_user_alt, window.__gs26_user_alt_ref, user[0], user[1]) : null;
    const rocketAlt = rocket ? orthometricHeight(window.__gs26_rocket_alt, window.__gs26_rocket_alt_ref, rocket[0], rocket[1]) : null;
    const altChanged = (a, b) => (a == null) !== (b == null) || (a != null && Math.abs(a - b) >= 1);
    const heightsChanged = altChanged(userAlt, this.userAlt) || (!this.trackRocket && altChanged(rocketAlt, this.rocketAlt));
    this.userAlt = userAlt;this.rocketAlt = rocketAlt;
    // About a metre; the live rocket matters only while there is no track to draw it from.
    const same = (a, b) => (!a && !b) || (a && b && Math.abs(a[0] - b[0]) < 1e-5 && Math.abs(a[1] - b[1]) < 1e-5);
    const changed = !same(user, this.user) || (!this.trackRocket && !same(rocket, this.liveRocket)) || heightsChanged;
    if (changed || !same(user, this.user)) this.user = user;
    if (!same(rocket, this.liveRocket)) this.liveRocket = rocket;
    const flag = user ? 'true' : 'false';
    if (this.host && this.host.dataset.user !== flag) this.host.dataset.user = flag;
    return changed;
  }
  /** Telemetry moves the markers many times a second: redraw at most every 250 ms, and only for a visible change. */
  setPositions() {
    if (!this.readPositions() || this.positionsTimer) return;
    if (!this.origin && this.user) {this.rebuild();return;}
    const due = Math.max(0, (this.positionsAt || 0) + 250 - performance.now());
    this.positionsTimer = setTimeout(() => {this.positionsTimer = null;this.positionsAt = performance.now();if (this.disposed) return;this.rebuildGuide();this.invalidate();}, due);
  }
  /** Device heading in degrees from north (null clears it). */
  setHeading(deg) {
    const next = Number.isFinite(deg) ? normalizeDeg(deg) : null;
    if (next === this.heading || (next != null && this.heading != null && Math.abs(((next - this.heading + 540) % 360) - 180) < 0.5)) return;
    this.heading = next;if (this.user) this.invalidate();
  }
  get bearing() {return bearingOfTheta(this.theta);}
  set bearing(b) {this.theta = thetaOfBearing(b);}
  /** off | follow | user-up; following centres the viewer, user-up also turns the map to the heading. */
  setFollowMode(mode) {
    this.follow = mode === 'follow' || mode === 'user-up' ? mode : 'idle';
    if (this.follow === 'user-up' && this.distance > 6000) this.distance = 2500;
    if (this.follow !== 'idle' && this.distance > 20000) this.distance = 4000;
    this.northAnim = null;this.updateControls();this.invalidate();
  }
  onLocate() {
    requestCompass();
    this.setFollowMode(nextFollowMode(this.follow, compassPossible(this.heading)));
  }
  onNorth() {
    if (this.follow === 'user-up') this.follow = 'follow';
    this.northAnim = {from: this.bearing, t0: performance.now(), ms: 300};this.updateControls();this.invalidate();
  }
  zoomBy(f) {this.distance = clampDistance(this.distance * f);this.invalidate();}

  rebuildBuildings() {
    if (!this.renderer || !this.buildings) return;
    const stats = this.buildings.setData(this.origin ? this.buildingsDoc : null, (lat, lon) => this.local(lat, lon, this.origin[2]), (x, z) => this.heightAt(x, z));
    // Roofs show the ground's own imagery (terrain.js `imagery`), drawn as it arrives.
    this.buildings.setImagery(this.terrain?.imagery);
    this.host.dataset.buildingTiles = String(stats.tiles);this.host.dataset.buildings = String(stats.buildings);
    const doc = this.buildingsDoc;
    if (doc && this.origin && this.buildingsEnabled && stats.tiles) info3d('buildings-decoded', `${doc.lat_deg},${doc.lon_deg},${stats.buildings}`, `3D buildings: ${stats.buildings} buildings in ${stats.tiles} tiles ready around ${placeText(this.origin, doc.lat_deg, doc.lon_deg)}`);
    if (doc && this.origin && this.buildingsEnabled) {
      if (doc.available !== true) report3d('buildings-unavailable', `the station sent no 3D buildings${doc.reason ? ': ' + doc.reason : ''}`);
      else if (!stats.tiles) report3d('buildings-undecoded', `the station's buildings reply (${doc.buildings ?? '?'} buildings, ${Array.isArray(doc.tiles) ? doc.tiles.length : 0} tiles) had no usable tile`);
    }
  }

  /**
   * The scene origin: the track's first fix (the pad), else the app's fallback (the station's launch
   * site), else the station's saved pad, else the viewer. Never 0,0: a missing point is no origin.
   */
  pickOrigin() {
    const first = (this.doc?.points || []).find(p => validGps([p.latitude, p.longitude, p.altitude_m]));
    if (first) return [first.latitude, first.longitude, first.altitude_m];
    const alt = () => Number.isFinite(this.heightmap?.min_m) ? this.heightmap.min_m : 0;
    const usable = (lat, lon) => Number.isFinite(lat) && Number.isFinite(lon) && Math.abs(lat) <= 90 && Math.abs(lon) <= 180 && !(lat === 0 && lon === 0);
    const f = this.fallbackOrigin;
    if (Array.isArray(f) && usable(f[0], f[1])) return [f[0], f[1], Number.isFinite(f[2]) ? f[2] : alt()];
    const pad = this.stations.find(s => s?.role === 'pad' && usable(Number(s.lat), Number(s.lon)));
    if (pad) return [Number(pad.lat), Number(pad.lon), alt()];
    if (this.user && usable(this.user[0], this.user[1])) return [this.user[0], this.user[1], alt()];
    return null;
  }

  async rebuild() {
    if (!this.renderer) return;
    const origin = this.pickOrigin();
    const moved = !this.origin || !origin || Math.hypot(...(gpsToLocal([origin[0], origin[1], this.origin[2]], this.origin) || [1e9, 0, 0]).filter((_, i) => i !== 1)) > 1500;
    const groundReady = this.terrain && !this.terrain.placeholder;
    if (origin && (moved || !groundReady)) {
      const changed = !this.origin || origin.some((v, i) => v !== this.origin[i]);
      // The camera keeps its place on the ground when the origin moves under it.
      if (changed && this.cameraPlaced && !this.pendingView) this.pendingView = this.viewState();
      this.origin = origin;
      if (changed) {this.terrainKey = '';this.resetCamera = true;}
    }
    if (!this.origin && !this.reportedNoOrigin && (this.heightmap || this.fallbackOrigin)) {
      this.reportedNoOrigin = true;report3d('no-origin', 'no track, launch site, saved pad or location to place the 3D map around');
    }
    const centre = this.terrainCentre || (this.origin ? [this.origin[0], this.origin[1]] : null);
    const key = this.origin ? `${this.origin.join(',')}:${centre.join(',')}:${this.heightmap ? (this.heightmap.available ? this.heightmap.lat_deg + ',' + this.heightmap.lon_deg : 'none') : 'pending'}` : '';
    if (this.origin && key !== this.terrainKey) {
      this.terrainKey = key;
      const generation = (this.generation = (this.generation || 0) + 1);
      const hm = this.heightmap?.available ? this.heightmap : null;
      // Plain ground at once: the scene never shows only sky while the real ground loads.
      if (!this.terrain || this.terrain.placeholder) {
        if (this.terrain) {this.world.remove(this.terrain.group);this.terrain.dispose();}
        this.terrain = placeholderTerrain(T, this.origin, centre);if (this.terrain.group) this.world.add(this.terrain.group);
        this.host.dataset.terrainSource = 'pending';
      }
      if (this.heightmap && !hm) report3d('no-dem', `the station has no terrain (DEM) around ${placeText(this.origin, centre[0], centre[1])}${this.heightmap.reason ? ': ' + this.heightmap.reason : ''}; the ground is drawn flat`);
      const started = performance.now(), slow = setTimeout(() => {if (generation === this.generation) report3d('terrain-slow', `the 3D ground around ${placeText(this.origin, centre[0], centre[1])} is still loading after 5 s`);}, 5000);
      const terrain = await loadTerrain(T, this.origin, {
        centre,
        extent_m: this.opts.extent_m || TERRAIN_DEFAULTS.extent_m,
        // The heightmap comes from the app (it holds the station credentials); imagery uses the
        // 2D map's own tile source and caches (static/ground_map/06_controls_and_sources.js gs26FetchMapTileBitmap).
        bundle: {heightmap: hm, nearHeightmap: hm ? this.nearHeightmap : null, tiles: this.opts.tiles || null},
        fetchTile: this.opts.fetchTile || (typeof window.gs26FetchMapTileBitmap === 'function' ? (z, x, y) => window.gs26FetchMapTileBitmap(z, x, y) : null),
        fetchImage: this.opts.fetchImage,
        // 2048 on phones too: at 1024 the ground under the camera was blurry (about 5 m a pixel).
        maxTextureSize: Math.min(this.opts.maxTextureSize || 2048, this.renderer.capabilities.maxTextureSize || 2048),
        maxTriangles: this.opts.lowPower ? 30000 : 60000,
        maxImageryZoom: this.opts.maxImageryZoom || 17,
        onUpdate: () => this.invalidate(),
      });
      clearTimeout(slow);
      if (generation !== this.generation) {terrain.dispose();return;}
      if (this.terrain) {this.world.remove(this.terrain.group);this.terrain.dispose();}
      this.terrain = terrain;if (terrain.group) this.world.add(terrain.group);
      this.host.dataset.terrainSource = terrain.source;this.host.dataset.terrainCentre = centre.map(v => v.toFixed(4)).join(',');
      if (!terrain.group) report3d('terrain-failed', `no 3D ground could be built around ${placeText(this.origin, centre[0], centre[1])}`);
      const where = placeText(this.origin, centre[0], centre[1]), info = terrain.group?.userData || {};
      if (terrain.source === 'dem') info3d('terrain-built', where, `3D ground around ${where}: DEM zoom ${info.zoom ?? '?'}, ${info.gridSize ?? '?'} samples${info.near ? `, near ${Math.round(info.near.extent_m / 100) / 10} km at ${Math.round(info.near.spacing_m)} m (zoom ${info.near.zoom ?? '?'})` : ''}, imagery zoom ${(info.imageryZooms || []).join('/') || 'none'}, ${Math.round(performance.now() - started)} ms`);
      else report3d('imagery-fallback', terrain.source === 'flat-imagery' ? `no DEM around ${where}: flat ground with imagery` : `no DEM and no imagery around ${where}: plain ground`);
      this.host.dataset.terrainNear = info.near ? String(info.near.gridSize) : '0';
      if (terrain.probeTimedOut) report3d('imagery-slow', `the first imagery tile around ${placeText(this.origin, centre[0], centre[1])} took over ${TERRAIN_DEFAULTS.probeTimeoutMs} ms; flat ground shown, imagery drawn as it arrives`);
      if (performance.now() - started > 5000) report3d('terrain-loaded-late', `the 3D ground took ${Math.round(performance.now() - started)} ms`);
      // The camera target stands on the new ground.
      if (this.cameraPlaced && this.follow === 'idle' && Number.isFinite(this.target.x) && Number.isFinite(this.target.z)) this.target.y = this.heightAt(this.target.x, this.target.z);
      // Buildings stand on this terrain: rebuild them on it.
      this.rebuildBuildings();
      terrain.ready.then(drawn => {
        if (generation !== this.generation) return;
        this.host.dataset.imageryReady = 'true';
        const tiles = [].concat(drawn).reduce((a, b) => a + (Number(b) || 0), 0);this.host.dataset.imageryTiles = String(tiles);
        const wanted = terrain.group?.userData?.imageryZooms;
        if (tiles > 0) info3d('imagery-loaded', where, `imagery around ${where}: ${tiles} tiles drawn`);
        if (Array.isArray(wanted) && wanted.length && tiles === 0) report3d('imagery-missing', `no imagery tile loaded for the 3D ground around ${placeText(this.origin, centre[0], centre[1])} (zoom ${wanted.join('/')})`);
        this.invalidate();
      });
    }
    this.rebuildTrack();this.rebuildOverlays();this.rebuildStations();this.rebuildGuide();this.renderLegend();this.renderStatus();
    if (this.resetCamera && this.origin) {
      if (!this.placePendingView()) this.fitCamera();
      this.resetCamera = false;this.cameraPlaced = true;
    }
    this.invalidate();
  }

  heightAt(x, z) {return this.terrain ? this.terrain.heightAt(x, z) : 0;}
  local(lat, lon, alt) {return this.origin ? gpsToLocal([lat, lon, alt], this.origin) : null;}

  rebuildTrack() {
    if (!this.renderer) return;
    this.trackGroup.children.slice().forEach(c => {this.trackGroup.remove(c);disposeTree(c);});
    this.markers = [];
    if (!this.origin || !this.doc) {this.offset = 0;return;}
    const points = trackUntil(this.doc, this.atMs), runs = phaseRuns(points, this.doc.phases);
    const all = runs.flatMap(r => r.points.map(p => this.local(p.latitude, p.longitude, p.altitude_m))).filter(Boolean);
    this.offset = groundOffset(all, (x, z) => this.heightAt(x, z));
    this.host.dataset.trackRuns = String(runs.length);this.host.dataset.trackPhases = [...new Set(runs.map(r => r.phase))].join(',');
    for (const run of runs) {
      const pos = run.points.flatMap(p => {const l = this.local(p.latitude, p.longitude, p.altitude_m);return l ? [l[0], l[1] + this.offset, l[2]] : [];});
      if (pos.length < 6) continue;
      const line = makeLine(pos, {color: phaseColor(run.phase), opacity: 1});line.name = 'track-' + run.phase;line.userData.phase = run.phase;this.trackGroup.add(line);
      if (this.shadow) {
        const ground = [];for (let i = 0; i < pos.length; i += 3) ground.push(pos[i], this.heightAt(pos[i], pos[i + 2]) + 1.5, pos[i + 2]);
        const s = makeLine(ground, {color: '#0f172a', opacity: 0.45});s.name = 'ground-track';this.trackGroup.add(s);
      }
    }
    if (this.dropLines && all.length) {
      const step = Math.max(1, Math.ceil(points.length / MAX_DROP_LINES)), seg = [];
      for (let i = 0; i < points.length; i += step) {
        const l = this.local(points[i].latitude, points[i].longitude, points[i].altitude_m);if (!l) continue;
        const y = l[1] + this.offset, g = this.heightAt(l[0], l[2]);if (y - g < 20) continue;
        seg.push(l[0], y, l[2], l[0], g, l[2]);
      }
      if (seg.length) {const g = new T.BufferGeometry();g.setAttribute('position', new T.Float32BufferAttribute(seg, 3));const d = new T.LineSegments(g, new T.LineBasicMaterial({color: 0xe2e8f0, transparent: true, opacity: 0.25}));d.name = 'drop-lines';this.trackGroup.add(d);}
    }
    const apogee = apogeeOf(this.doc, this.atMs);
    if (apogee) this.addMarker(this.trackGroup, apogee.latitude, apogee.longitude, apogee.altitude_m, PHASE_COLORS.apogee, `Apogee ${Math.round(apogee.altitude_m - (this.origin?.[2] ?? 0))} m AGL`, {outline: '#0f172a', size: 1.4, name: 'apogee-marker'});
    // The rocket's last fix and its last movement (for the glyph's direction).
    const fixes = points.filter(p => validGps([p.latitude, p.longitude, p.altitude_m])).slice(-64)
      .map(p => this.local(p.latitude, p.longitude, p.altitude_m)).filter(Boolean).map(l => [l[0], l[1] + this.offset, l[2]]);
    this.trackRocket = fixes.length ? {position: fixes.at(-1), movement: lastMovement(fixes)} : null;
  }

  /** Where the rocket glyph goes: the track's last fix, else the live GPS fix on the ground. */
  rocketPosition() {
    if (this.trackRocket) return this.trackRocket;
    if (!this.liveRocket || !this.origin) return null;
    const at = this.placeMarker(this.liveRocket[0], this.liveRocket[1], this.rocketAlt, 2);
    return at ? {position: at.position, movement: null, aboveGround: at.aboveGround, clamped: at.clamped} : null;
  }
  userPosition() {
    if (!this.user || !this.origin) return null;
    return this.placeMarker(this.user[0], this.user[1], this.userAlt, 1.5)?.position || null;
  }
  /** The viewer's height above the ground (0 on it) and whether it had no altitude. */
  userHeight() {return this.user && this.origin ? this.placeMarker(this.user[0], this.user[1], this.userAlt, 1.5) : null;}
  /**
   * A marker at its height (orthometric metres, the terrain's datum) when it has one above the
   * ground, else on the ground (lift metres up). {position, ground, aboveGround, clamped}.
   */
  placeMarker(lat, lon, height, lift = 0) {
    const flat = this.local(lat, lon, this.origin[2]);if (!flat) return null;
    const ground = this.heightAt(flat[0], flat[2]);
    // Heights are compared with real terrain only: over flat stand-in ground (no DEM) the ground's
    // own height is a guess, so markers stay on it.
    const y = height == null || this.terrain?.source !== 'dem' ? null : this.local(lat, lon, height)?.[1];
    const m = markerHeight(y, ground);
    return {position: [flat[0], m.aboveGround > 0 ? m.height : ground + lift, flat[2]], ground, aboveGround: m.aboveGround, clamped: m.clamped};
  }
  /** The red line from the viewer to the rocket, as on the 2D map. */
  rebuildGuide() {
    if (!this.renderer) return;
    if (this.guide) {this.world.remove(this.guide);disposeTree(this.guide);this.guide = null;}
    if (this.dropGroup) {this.world.remove(this.dropGroup);disposeTree(this.dropGroup);this.dropGroup = null;}
    // A thin line down to the ground under the viewer and the live rocket when above it.
    const drops = [];
    const uh = this.userHeight(), lr = this.trackRocket ? null : this.rocketPosition();
    if (uh && uh.aboveGround > 0) drops.push(['drop-user', uh.position, uh.ground]);
    if (lr && lr.aboveGround > 0) drops.push(['drop-rocket', lr.position, lr.position[1] - lr.aboveGround]);
    if (this.host) {this.host.dataset.userAboveGround = uh ? String(Math.round(uh.aboveGround)) : '';this.host.dataset.userAltitude = uh ? (uh.clamped ? 'none' : 'known') : '';}
    if (drops.length) {
      this.dropGroup = new T.Group();this.dropGroup.name = 'marker-drop-lines';
      for (const [name, p, g] of drops) {const line = makeLine([p[0], p[1], p[2], p[0], g, p[2]], {color: '#f8fafc', opacity: 0.8});line.name = name;this.dropGroup.add(line);}
      this.world.add(this.dropGroup);
    }
    const u = this.userPosition(), r = this.rocketPosition();
    if (!u || !r) return;
    this.guide = makeLine([...u, ...r.position], {color: GUIDE_COLOR, opacity: 0.95});this.guide.name = 'guide-line';this.world.add(this.guide);
  }

  /** A sphere (or ring) marker with an HTML label; msl altitude uses the track offset, null drapes it on the ground. */
  addMarker(group, lat, lon, alt, fill, label, o = {}) {
    const l = this.local(lat, lon, Number.isFinite(alt) ? alt : this.origin[2]);if (!l) return;
    const y = Number.isFinite(alt) ? l[1] + (this.offset || 0) : this.heightAt(l[0], l[2]) + 2;
    const r = 18 * (o.size || 1);
    const mesh = o.ring ? new T.Mesh(new T.TorusGeometry(r, r * 0.22, 8, 32), new T.MeshBasicMaterial({color: color(fill), transparent: true, opacity: 0.95})) : new T.Mesh(new T.SphereGeometry(r, 16, 12), new T.MeshBasicMaterial({color: color(fill)}));
    if (o.ring) mesh.rotation.x = Math.PI / 2;
    mesh.position.set(l[0], y, l[2]);mesh.name = o.name || 'marker';group.add(mesh);
    if (o.outline) {const ring = new T.Mesh(new T.SphereGeometry(r * 1.25, 16, 12), new T.MeshBasicMaterial({color: color(o.outline), side: T.BackSide}));ring.position.copy(mesh.position);group.add(ring);}
    if (label) this.markers.push({position: mesh.position.clone(), label, color: fill});
  }

  rebuildOverlays() {
    if (!this.renderer) return;
    this.overlayGroup.children.slice().forEach(c => {this.overlayGroup.remove(c);disposeTree(c);});
    this.overlayMarkers = [];
    if (!this.origin) return;
    const saved = this.markers;this.markers = this.overlayMarkers;
    this.overlays.forEach(overlay => {
      if (!overlay || typeof overlay !== 'object') return;
      (overlay.tracks || []).slice(0, 32).forEach((track, i) => {
        const style = overlayStyle(overlay, track, i), pos = [];
        for (const p of (track.points || []).slice(0, 4096)) {
          if (!Array.isArray(p) || !Number.isFinite(p[0]) || !Number.isFinite(p[1])) continue;
          const msl = Number.isFinite(p[2]), l = this.local(p[0], p[1], msl ? p[2] : this.origin[2]);if (!l) continue;
          pos.push(l[0], msl ? l[1] + (this.offset || 0) : this.heightAt(l[0], l[2]) + 3, l[2]);
        }
        if (pos.length >= 6) {const line = makeLine(pos, style);line.name = `overlay-track-${overlay.kind}`;line.userData = {overlay: overlay.id, phase: track.phase, dashed: !!style.dashed};this.overlayGroup.add(line);}
      });
      (overlay.areas || []).slice(0, 16).forEach(area => this.addArea(area, overlayStyle(overlay, area), overlay));
      (overlay.markers || []).slice(0, 16).forEach(m => {
        if (!Number.isFinite(m?.lat_deg) || !Number.isFinite(m?.lon_deg)) return;
        const style = overlayStyle(overlay, m), fill = m.kind === 'apogee' ? PHASE_COLORS.apogee : overlay.kind === 'flight_plan' && m.kind === 'landing' ? PLAN_ELLIPSE_COLOR : style.color;
        const label = overlay.kind === 'los_prediction' ? `Predicted: no signal · ${m.label || m.kind}` : (m.label || m.kind);
        this.addMarker(this.overlayGroup, m.lat_deg, m.lon_deg, m.kind === 'landing' ? null : m.alt_msl_m, fill, label, {ring: style.ring || overlay.predicted !== false && m.kind !== 'last_fix', outline: m.kind === 'apogee' ? '#0f172a' : null, name: `overlay-marker-${m.kind}`});
      });
      if (overlay.label) this.markers.push({position: this.firstOverlayPosition(overlay), label: overlay.label, color: overlay.kind === 'los_prediction' ? LOS_COLOR : '#e2e8f0'});
    });
    this.markers = saved;
    this.host.dataset.overlayCount = String(this.overlays.length);
  }

  firstOverlayPosition(overlay) {
    const p = overlay.tracks?.[0]?.points?.at?.(-1) || overlay.areas?.[0]?.polygon?.[0];
    const m = overlay.markers?.[0];
    const [lat, lon] = p || (m ? [m.lat_deg, m.lon_deg] : [this.origin[0], this.origin[1]]);
    const l = this.local(lat, lon, this.origin[2]) || [0, 0, 0];
    return new T.Vector3(l[0], this.heightAt(l[0], l[2]) + 60, l[2]);
  }

  /** A polygon draped on the terrain: a translucent fill and an outline. */
  addArea(area, style, overlay) {
    const ring = (area?.polygon || []).slice(0, 72).map(p => this.local(p[0], p[1], this.origin[2])).filter(Boolean);
    if (ring.length < 3) return;
    const contour = ring.map(l => new T.Vector2(l[0], l[2]));
    let faces = [];try {faces = T.ShapeUtils.triangulateShape(contour, []);} catch {faces = [];}
    const pos = ring.flatMap(l => [l[0], this.heightAt(l[0], l[2]) + 4, l[2]]);
    if (faces.length) {
      const g = new T.BufferGeometry();g.setAttribute('position', new T.Float32BufferAttribute(pos, 3));g.setIndex(faces.flat());
      const fill = new T.Mesh(g, new T.MeshBasicMaterial({color: color(style.color), transparent: true, opacity: style.fill ?? 0.15, depthWrite: false, side: T.DoubleSide}));
      fill.name = `overlay-area-${area.kind}`;fill.userData = {overlay: overlay.id, kind: area.kind};fill.renderOrder = 2;this.overlayGroup.add(fill);
    }
    const outline = makeLine([...pos, ...pos.slice(0, 3)], {color: style.color, opacity: style.opacity ?? 0.9, dashed: style.dashed});outline.name = `overlay-outline-${area.kind}`;this.overlayGroup.add(outline);
  }

  rebuildStations() {
    if (!this.renderer) return;
    this.stationGroup.children.slice().forEach(c => {this.stationGroup.remove(c);disposeTree(c);});
    this.stationMarkers = [];
    if (!this.origin) return;
    const saved = this.markers;this.markers = this.stationMarkers;
    // The pad: a flat ring on the terrain at the station's saved pad (its badge comes with the
    // stations below), else at the scene origin with a plain label (the rocket glyph marks the rocket).
    const served = this.stations.find(s => s?.role === 'pad' && Number.isFinite(Number(s.lat)) && Number.isFinite(Number(s.lon)));
    const padAt = (served && this.local(Number(served.lat), Number(served.lon), this.origin[2])) || null;
    const [padX, padZ] = padAt ? [padAt[0], padAt[2]] : [0, 0];
    const padY = this.heightAt(padX, padZ);
    const pad = new T.Mesh(new T.RingGeometry(16, 26, 40), new T.MeshBasicMaterial({color: color(PHASE_COLORS.pad), side: T.DoubleSide, transparent: true, opacity: 0.9, depthWrite: false}));
    pad.rotation.x = -Math.PI / 2;pad.position.set(padX, padY + 1.5, padZ);pad.name = 'pad-marker';pad.userData = {served: !!padAt};pad.renderOrder = 3;this.stationGroup.add(pad);
    if (!padAt) this.markers.push({position: new T.Vector3(0, padY + 30, 0), label: 'Pad', color: PHASE_COLORS.pad});
    // Stations as the 2D map draws them: a badge (solid when live, dashed amber when saved) on a mast;
    // the pad's badge sits over its ring.
    this.stationLabelData = [];
    for (const s of this.stations.slice(0, 8)) {
      const lat = Number(s?.lat), lon = Number(s?.lon);if (!Number.isFinite(lat) || !Number.isFinite(lon)) continue;
      const l = this.local(lat, lon, this.origin[2]);if (!l) continue;
      const y = this.heightAt(l[0], l[2]);
      if (s.role === 'pad') {this.stationLabelData.push({position: new T.Vector3(l[0], y + 30, l[2]), label: STATION_NAMES.pad, live: s.live === true, role: 'pad'});continue;}
      // At the station's own height (its GPS altitude in the terrain's datum) when above the ground.
      const at = this.placeMarker(lat, lon, orthometricHeight(s.alt_m, s.alt_ref, lat, lon));
      const top = at ? at.position[1] : y, name = STATION_NAMES[s.role] || String(s.role || 'Station').toUpperCase();
      const mast = new T.Mesh(new T.CylinderGeometry(3, 5, 30, 8), new T.MeshLambertMaterial({color: s.live ? 0x0f766e : 0x64748b}));mast.position.set(l[0], top + 15, l[2]);mast.name = 'station-' + (s.role || 'station');mast.userData = {aboveGround: at?.aboveGround || 0, clamped: at ? at.clamped : true};this.stationGroup.add(mast);
      if (at && at.aboveGround > 0) {const drop = makeLine([l[0], top, l[2], l[0], y, l[2]], {color: '#f8fafc', opacity: 0.8});drop.name = 'drop-station-' + (s.role || 'station');this.stationGroup.add(drop);}
      const height = aboveGroundText(at?.aboveGround);
      this.stationLabelData.push({position: new T.Vector3(l[0], top + 42, l[2]), label: height ? `${name} · ${height}` : name, live: s.live === true, role: s.role});
    }
    this.markers = saved;
  }

  renderLegend() {
    if (!this.legend) return;
    const rows = legendEntries(this.doc, this.overlays, this.atMs);
    // Rebuilt only when its rows change (the track grows every poll; its phases rarely do).
    const key = JSON.stringify(rows);if (key === this.legendKey) return;this.legendKey = key;
    this.legend.replaceChildren(...rows.map(r => {
      const item = document.createElement('span');item.setAttribute('role', 'listitem');item.dataset.key = r.key;item.style.cssText = 'display:inline-flex;align-items:center;gap:5px;white-space:nowrap';
      const sw = document.createElement('span');
      sw.style.cssText = r.style === 'marker' ? `width:9px;height:9px;border-radius:50%;background:${r.color};border:2px solid #0f172a;box-shadow:0 0 0 1px #fff` : r.style === 'area' ? `width:12px;height:9px;background:${r.color}4d;border:1px solid ${r.color}` : `width:16px;height:0;border-top:3px ${r.style === 'dashed' ? 'dashed' : 'solid'} ${r.color}`;
      item.append(sw, document.createTextNode(r.label));return item;
    }));
    this.legend.style.display = rows.length ? 'flex' : 'none';
  }

  /** Terrain state for tests and diagnostics only (data attributes; nothing is written on the map). */
  renderStatus() {
    if (!this.host) return;
    const t = this.terrain?.group?.userData;
    this.host.dataset.terrainZoom = String(t?.zoom ?? '');
    this.host.dataset.track = this.doc?.points?.length ? 'true' : 'false';
  }

  fitCamera() {
    const pts = (this.doc?.points || []).map(p => this.local(p.latitude, p.longitude, p.altitude_m)).filter(Boolean);
    const box = new T.Box3(new T.Vector3(-800, this.heightAt(0, 0), -800), new T.Vector3(800, this.heightAt(0, 0) + 300, 800));
    for (const p of pts) box.expandByPoint(new T.Vector3(p[0], p[1] + (this.offset || 0), p[2]));
    box.getCenter(this.target);const size = box.getSize(new T.Vector3());
    this.distance = Math.max(1500, Math.min(120000, Math.max(size.x, size.y, size.z) * 1.6));
    this.cameraPlaced = true;
  }

  // ---- interaction (orbit / pan / zoom, mouse, touch, keyboard)
  /** The camera at its place around the target (never under the ground), its matrices current. */
  placeCamera() {
    const c = Math.cos(this.phi), s = Math.sin(this.phi);
    this.camera.position.set(this.target.x + this.distance * s * Math.cos(this.theta), this.target.y + this.distance * c, this.target.z + this.distance * s * Math.sin(this.theta));
    // Never under the terrain.
    const ground = this.heightAt(this.camera.position.x, this.camera.position.z) + 20;if (this.camera.position.y < ground) this.camera.position.y = ground;
    this.camera.lookAt(this.target);this.camera.updateMatrixWorld();
  }
  /** The camera ray through a screen point (client pixels; `rect` the host's box): [origin, direction]. */
  screenRay(p, rect) {
    const o = this.camera.position, v = new T.Vector3((p[0] - rect.left) / rect.width * 2 - 1, 1 - (p[1] - rect.top) / rect.height * 2, 0.5).unproject(this.camera).sub(o);
    return [[o.x, o.y, o.z], [v.x, v.y, v.z]];
  }
  /**
   * The ground under a screen point, with the camera placed: {at: [x, y, z], groundY, maxRange}.
   * The ray is cast onto the terrain where it lands (twice, so a slope is met near where it is).
   */
  groundUnder(p, rect) {
    const maxRange = Math.max(1500, this.distance * 4), [origin, dir] = this.screenRay(p, rect);
    let groundY = Number.isFinite(this.target.y) ? this.target.y : 0;
    for (let i = 0; i < 2; i++) {const at = rayGround(origin, dir, groundY, maxRange), h = this.heightAt(at[0], at[1]);if (Number.isFinite(h)) groundY = h;}
    const at = rayGround(origin, dir, groundY, maxRange);
    return {at: [at[0], groundY, at[1]], groundY, maxRange};
  }
  /** Where a scene point is on screen (client pixels), with the camera placed; null behind the camera. */
  screenOf(point, rect) {
    this.placeCamera();
    const v = new T.Vector3(point[0], point[1], point[2]).project(this.camera);
    if (!(v.z < 1) || !Number.isFinite(v.x) || !Number.isFinite(v.y)) return null;
    return [rect.left + (v.x + 1) / 2 * rect.width, rect.top + (1 - v.y) / 2 * rect.height];
  }
  /**
   * Grab-the-ground pan: the ground under the screen point `from` (client pixels; `rect` the host's
   * box) moves to `to`. The ray is cast onto the terrain where it lands; the target then stands on
   * the ground there, and the shift is refined so the grabbed point stays under the finger on slopes.
   */
  panScreen(from, to, rect) {
    if (!validRect(rect)) return;
    this.placeCamera();
    const {at, groundY, maxRange} = this.groundUnder(from, rect), grabbed = [at[0], at[2]];
    for (let i = 0; i < 3; i++) {
      if (i) this.placeCamera();
      const seen = rayGround(...this.screenRay(to, rect), groundY, maxRange), dx = grabbed[0] - seen[0], dz = grabbed[1] - seen[1];
      if (!Number.isFinite(dx) || !Number.isFinite(dz)) return;
      this.target.x += dx;this.target.z += dz;
      const g = this.heightAt(this.target.x, this.target.z);if (Number.isFinite(g)) this.target.y = g;
      if (Math.hypot(dx, dz) < 0.01) break;
    }
  }
  /** Puts the ground point `point` back under the screen point `p` (after a zoom or a turn moved it). */
  reanchor(point, p, rect) {
    const q = this.screenOf(point, rect);
    if (q && Math.hypot(q[0] - p[0], q[1] - p[1]) > 1e-6) this.panScreen(q, p, rect);
  }
  /**
   * Zoom by f (the camera distance multiplies by it) keeping the ground under the screen point `p`
   * where it is; while following, about the viewer (the centre) instead, so following goes on.
   */
  zoomAround(p, f, rect) {
    const next = clampDistance(this.distance * f);
    if (this.follow !== 'idle' || !p || !validRect(rect)) {this.distance = next;return;}
    this.placeCamera();const {at} = this.groundUnder(p, rect);
    this.distance = next;this.reanchor(at, p, rect);
  }
  /**
   * One step of a two-finger gesture from `prev` to `now`: zoom by the change in spacing and turn by
   * the twist (each when on), about the fingers' midpoint, the ground under it sliding with it.
   * While following, the view stays on the viewer (only a zoom is applied then).
   */
  twoFingerStep(prev, now, rect, {zoom = false, rotate = false} = {}) {
    const m = twoFingerMotion(prev, now), anchor = this.follow === 'idle' && validRect(rect);
    let at = null;if (anchor) {this.placeCamera();at = this.groundUnder(m.from.mid, rect).at;}
    if (zoom) this.distance = clampDistance(this.distance * m.zoom);
    // The map turns with the fingers (a clockwise twist turns it clockwise).
    if (rotate) {this.theta -= m.turn;this.northAnim = null;}
    if (at) this.reanchor(at, m.to.mid, rect);
  }
  /** Runs a gesture animation (a fling, an eased zoom): step(ms) each frame until it returns false. */
  runGestureAnim(step) {
    this.stopGestureAnim();
    const raf = globalThis.requestAnimationFrame;if (typeof raf !== 'function') return;
    const tick = () => {
      this.gestureFrame = null;if (this.disposed) return;
      const more = step(this.clock());this.invalidate();
      if (more) this.gestureFrame = raf(tick);
    };
    this.gestureFrame = raf(tick);
  }
  stopGestureAnim() {if (this.gestureFrame != null) {globalThis.cancelAnimationFrame?.(this.gestureFrame);this.gestureFrame = null;}}
  clock() {return typeof this.now === 'function' ? this.now() : performance.now();}
  /** An eased zoom by f about the screen point `p` (double tap, two-finger tap, double click). */
  zoomAroundEased(p, f, rect) {
    const t0 = this.clock();let done = 0;
    this.runGestureAnim(ms => {
      const t = Math.min(1, (ms - t0) / ZOOM_EASE_MS), e = 1 - (1 - t) ** 3;
      this.zoomAround(p, f ** (e - done), rect);done = e;
      return t < 1;
    });
  }
  /**
   * The map carries on after a pan released at `at` with velocity v (px/ms), slowing down: as if
   * the finger went on moving, so the ground it held stays under where the finger would be.
   */
  fling(at, v, rect) {
    const t0 = this.clock();let off = [0, 0];
    this.runGestureAnim(ms => {
      const t = ms - t0, next = flingOffset(v, t);
      this.panScreen([at[0] + off[0], at[1] + off[1]], [at[0] + next[0], at[1] + next[1]], rect);off = next;
      return flingMoving(v, t);
    });
  }
  controls() {
    const el = this.host, pointers = new Map();
    // One pointer: {id, kind: pan | orbit | tapzoom, start, t0, rect, samples, moved, multi, second, twoTap}.
    // Two: {start, prev, mode, zoom, rotate, rect, t0, moved, tap}.
    let drag = null, pair = null, lastTap = null, wheelMode = null, wheelAt = -1e9;
    const orbit = (dx, dy) => {const a = orbitAngles(this.theta, this.phi, dx, dy);this.theta = a.theta;this.phi = a.phi;this.northAnim = null;};
    // Panning, turning or tilting the map ends following (zoom keeps it), as on the 2D map.
    const release = () => {if (this.follow !== 'idle') this.setFollowMode('idle');};
    // The host's box, read when a gesture starts (never during one).
    const box = () => el.getBoundingClientRect();
    const stamp = e => (Number.isFinite(e.timeStamp) && e.timeStamp > 0 ? e.timeStamp : this.clock());
    const startDrag = (id, at, ms, kind, extra = {}) => ({id, kind, start: at.slice(), t0: ms, rect: box(), samples: [[ms, at[0], at[1]]], moved: false, ...extra});
    el.addEventListener('pointerdown', e => {
      if (e.pointerType === 'mouse' && e.button !== 0 && e.button !== 2) return;
      this.stopGestureAnim();
      el.setPointerCapture?.(e.pointerId);
      const at = [e.clientX, e.clientY], ms = stamp(e);pointers.set(e.pointerId, at);
      if (pointers.size === 1) {
        const type = e.pointerType || 'mouse', second = isDoubleTap(lastTap, at, ms, type);
        // Right- or Ctrl/Shift-drag turns and tilts; a second tap held on a touch screen zooms.
        const kind = e.button === 2 || e.ctrlKey || e.shiftKey ? 'orbit' : second && type !== 'mouse' ? 'tapzoom' : 'pan';
        drag = startDrag(e.pointerId, at, ms, kind, {second, type});
        if (!second) lastTap = null;
      } else if (pointers.size === 2) {
        // Two fingers: a new gesture, decided from how they move (classifyTwoFinger).
        const f = [...pointers.values()].map(p => p.slice());
        pair = {start: f, prev: f, mode: null, zoom: false, rotate: false, rect: box(), t0: ms, moved: false, tap: !!drag && !drag.moved && ms - drag.t0 < TAP_MAX_MS};
        if (drag) drag.multi = true;lastTap = null;
      }
    });
    el.addEventListener('pointermove', e => {
      if (!pointers.has(e.pointerId)) return;
      const prev = pointers.get(e.pointerId), at = [e.clientX, e.clientY];pointers.set(e.pointerId, at);
      if (pointers.size >= 2) {
        if (!pair) return;
        const now = [...pointers.values()].slice(0, 2).map(p => p.slice());
        if (now.some((p, i) => Math.hypot(p[0] - pair.start[i][0], p[1] - pair.start[i][1]) > TAP_SLOP_PX)) pair.moved = true;
        // Undecided, nothing moves; once decided, the motion so far is applied, so none is lost.
        if (!pair.mode && gestureSettled(pair.start, now)) pair.mode = classifyTwoFinger(pair.start, now);
        if (!pair.mode) return;
        if (pair.mode === 'tilt') {
          // A tilt does only that: the average slide up (negative) tilts towards the horizon.
          release();this.phi = tiltAngle(this.phi, (now[0][1] - pair.prev[0][1] + now[1][1] - pair.prev[1][1]) / 2);this.northAnim = null;
        } else {
          const joins = twoFingerJoins(pair.start, now);
          pair.zoom ||= pair.mode === 'zoom' || joins.zoom;pair.rotate ||= pair.mode === 'rotate' || joins.rotate;
          if (pair.mode === 'pan' || pair.rotate) release();
          this.twoFingerStep(pair.prev, now, pair.rect, {zoom: pair.zoom, rotate: pair.rotate});
        }
        pair.prev = now;
      } else if (drag && drag.id === e.pointerId) {
        const dx = at[0] - prev[0], dy = at[1] - prev[1], ms = stamp(e);
        if (!dx && !dy) return;
        drag.samples.push([ms, at[0], at[1]]);if (drag.samples.length > 32) drag.samples.splice(0, 16);
        if (Math.hypot(at[0] - drag.start[0], at[1] - drag.start[1]) > TAP_SLOP_PX) drag.moved = true;
        if (drag.kind === 'orbit') {release();orbit(dx, dy);}
        // A double tap held: dragging down zooms in about where it was tapped (until it moves, it may still be a double tap).
        else if (drag.kind === 'tapzoom') {if (drag.moved) this.zoomAround(drag.start, tapDragZoomFactor(dy), drag.rect);}
        else {release();this.panScreen(prev, at, drag.rect);}
      } else return;
      this.invalidate();
    });
    const up = (e, cancelled) => {
      if (!pointers.has(e.pointerId)) return;
      const at = pointers.get(e.pointerId), ms = stamp(e);pointers.delete(e.pointerId);
      if (pair) {
        // A two-finger tap zooms out once both fingers are up (nothing decided, nothing moved, quick).
        const twoTap = !cancelled && pair.tap && !pair.mode && !pair.moved && ms - pair.t0 < TAP_MAX_MS ? {mid: fingerPair(pair.start).mid, rect: pair.rect, t0: pair.t0} : null;
        if (pointers.size === 1) {
          // The finger left goes on panning; no tap or fling comes of it.
          const [id, rest] = [...pointers.entries()][0];
          drag = {...startDrag(id, rest, ms, 'pan'), rect: pair.rect, multi: true, twoTap};
        } else if (!pointers.size) drag = null;
        if (pointers.size < 2) pair = null;
        return;
      }
      if (pointers.size || !drag || drag.id !== e.pointerId) {if (!pointers.size) drag = null;return;}
      const d = drag;drag = null;
      if (cancelled) return;
      const quick = !d.moved && ms - d.t0 < TAP_MAX_MS;
      if (d.twoTap) {if (quick && ms - d.twoTap.t0 < TAP_MAX_MS) this.zoomAroundEased(d.twoTap.mid, 2, d.twoTap.rect);return;}
      if (d.multi) return;
      if (d.second && quick && d.kind !== 'orbit') {
        // Double tap (or double click): zoom in one level at the point.
        lastTap = null;this.zoomAroundEased(d.start, 0.5, d.rect);return;
      }
      if (quick && d.kind === 'pan') {lastTap = {x: at[0], y: at[1], t: ms, type: d.type};return;}
      lastTap = null;
      if (d.kind === 'pan' && d.moved) {const v = releaseVelocity(d.samples, ms);if (v) this.fling(at, v, d.rect);}
    };
    el.addEventListener('pointerup', e => up(e, false));el.addEventListener('pointercancel', e => up(e, true));
    el.addEventListener('contextmenu', e => e.preventDefault());
    el.addEventListener('wheel', e => {
      e.preventDefault();this.stopGestureAnim();
      const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 120 : 1, dx = (e.deltaX || 0) * unit, dy = (e.deltaY || 0) * unit, ms = stamp(e);
      // A scroll gesture keeps what it started as (zoom or turn) until it pauses, as on the 2D map.
      if (!wheelMode || ms - wheelAt > 300) wheelMode = !e.ctrlKey && (e.shiftKey ? Math.abs(dy) >= 1 : Math.abs(dx) >= 1 && Math.abs(dx) >= Math.abs(dy)) ? 'rotate' : 'zoom';
      wheelAt = ms;
      if (wheelMode === 'rotate') {release();this.bearing = this.bearing + (e.shiftKey ? dy : dx) * WHEEL_ROTATE_DEG_PER_PX;this.northAnim = null;}
      else this.zoomAround([e.clientX, e.clientY], wheelZoomFactor(dy, e.ctrlKey), box());
      this.invalidate();
    }, {passive: false});
    el.addEventListener('keydown', e => {
      // As MapLibre's keyboard: arrows pan 100 px, Shift+arrows turn 15 degrees and tilt 10.
      const k = e.key, arrows = {ArrowLeft: [100, 0], ArrowRight: [-100, 0], ArrowUp: [0, 100], ArrowDown: [0, -100]};
      if (arrows[k] && e.shiftKey) {
        release();if (k === 'ArrowLeft' || k === 'ArrowRight') this.bearing = this.bearing + (k === 'ArrowRight' ? 15 : -15);
        else this.phi = clampPhi(this.phi + rad(k === 'ArrowUp' ? 10 : -10));
        this.northAnim = null;
      } else if (arrows[k]) {
        const r = box(), c = [r.left + r.width / 2, r.top + r.height / 2];release();this.panScreen(c, [c[0] + arrows[k][0], c[1] + arrows[k][1]], r);
      } else if (k === '+' || k === '=') this.zoomBy(0.5); else if (k === '-') this.zoomBy(2); else if (k === 'r' || k === 'R') this.fitCamera(); else return;
      this.stopGestureAnim();e.preventDefault();this.invalidate();
    });
  }

  /** The on-map buttons, laid out and styled like the 2D map's MapLibre controls. */
  buildControlButtons() {
    ensureControlStyles();
    const bar = document.createElement('div');bar.className = 'gs26-map3d-controls';
    const group = (...buttons) => {const g = document.createElement('div');g.className = 'gs26-map3d-ctrl-group';g.append(...buttons);bar.append(g);return g;};
    const button = (cls, label, html, onClick) => {
      const b = document.createElement('button');b.type = 'button';b.className = cls;b.title = label;b.setAttribute('aria-label', label);b.innerHTML = html;
      b.addEventListener('pointerdown', e => e.stopPropagation());
      b.addEventListener('click', e => {e.preventDefault();e.stopPropagation();onClick();});return b;
    };
    group(button('gs26-map3d-zoom-in', 'Zoom in', '+', () => this.zoomBy(0.6)), button('gs26-map3d-zoom-out', 'Zoom out', '−', () => this.zoomBy(1 / 0.6)));
    this.locateButton = button('gs26-map3d-locate', locateLabel('idle'), `<i aria-hidden="true">${LOCATE_ICON_IDLE}</i>`, () => this.onLocate());group(this.locateButton);
    this.northButton = button('gs26-map3d-north', 'Reset North Up', '<i aria-hidden="true"></i>', () => this.onNorth());this.northGroup = group(this.northButton);
    this.host.append(bar);this.controlBar = bar;this.updateControls();
  }
  updateControls() {
    if (!this.locateButton) return;
    // Written only on change: an idle map makes no DOM changes, and an orbit turns only the
    // compass (the locate button changes with the follow mode alone).
    const b = this.bearing, rotated = Math.abs(((b + 540) % 360) - 180) >= 1;
    const compass = compassPossible(this.heading), locateKey = `${this.follow}|${compass}`;
    if (locateKey !== this.locateKey) {
      this.locateKey = locateKey;
      const label = locateLabel(this.follow, compass);
      if (this.locateButton.dataset.mode !== this.follow) this.locateButton.firstChild.innerHTML = LOCATE_ICONS[this.follow] || LOCATE_ICON_IDLE;
      this.locateButton.dataset.mode = this.follow;this.locateButton.title = label;this.locateButton.setAttribute('aria-label', label);
      this.locateButton.setAttribute('aria-pressed', this.follow === 'idle' ? 'false' : 'true');
      this.host.dataset.follow = this.follow;
    }
    const northKey = rotated ? Math.round(b) : 0;
    if (northKey !== this.northKey) {
      this.northKey = northKey;
      if (this.northGroup.hidden !== !rotated) this.northGroup.hidden = !rotated;
      this.northButton.firstChild.style.transform = `rotate(${-northKey}deg)`;
    }
  }

  invalidate() {if (!this.renderer || this.frame) return;this.frame = requestAnimationFrame(() => {this.frame = null;this.render();});}

  render() {
    if (!this.renderer || this.disposed) return;
    const [cw, ch] = this.hostSize || [this.host.clientWidth, this.host.clientHeight], w = Math.round(cw) || 1, h = Math.round(ch) || 1;
    if (this.size !== `${w}x${h}`) {this.size = `${w}x${h}`;this.renderer.setSize(w, h, false);this.camera.aspect = w / h;this.camera.updateProjectionMatrix();}
    let again = false;
    if (this.northAnim) {
      const a = this.northAnim, t = Math.min(1, (performance.now() - a.t0) / a.ms), e = 1 - (1 - t) ** 3;
      const delta = ((0 - a.from + 540) % 360) - 180;this.bearing = a.from + delta * e;
      if (t >= 1) {this.bearing = 0;this.northAnim = null;} else again = true;
    }
    if (this.follow !== 'idle') {
      const u = this.userPosition();
      if (u) this.target.set(u[0], u[1], u[2]);
      if (this.follow === 'user-up' && Number.isFinite(this.heading)) this.bearing = this.heading;
    }
    this.updateControls();
    this.checkCamera();
    this.placeCamera();
    // The sky dome stays around the camera; the haze fades the far ground into its horizon.
    this.sky.position.copy(this.camera.position);
    const extent = Number(this.heightmap?.extent_m) || this.opts.extent_m || TERRAIN_DEFAULTS.extent_m, haze = hazeRange(this.distance, extent);
    this.scene.fog.near = haze.near;this.scene.fog.far = haze.far;
    // Buildings near the view centre (a few tiles built per frame until done).
    const pending = this.buildings?.update(this.target, this.distance);
    setData(this.host, 'buildingsShown', String(this.buildings?.group.visible ? this.buildings.stats.shown : 0));
    this.renderer.render(this.scene, this.camera);
    this.renderLabels(w, h);
    // Frames drawn (renderCount); the attribute says only that one was, so a frame writes no DOM.
    this.renderCount = (this.renderCount || 0) + 1;setData(this.host, 'rendered', '1');
    if (pending || again) this.invalidate();
  }

  /** A camera that is not a number, or a target buried under the ground, is logged and put right. */
  checkCamera() {
    const values = [this.target.x, this.target.y, this.target.z, this.distance, this.theta, this.phi];
    if (!values.every(Number.isFinite)) {
      report3d('camera-invalid', `the 3D camera was not a number (target ${values.slice(0, 3).map(v => Number(v).toFixed(1)).join(',')}, distance ${this.distance}); reset to the pad`);
      this.theta = Number.isFinite(this.theta) ? this.theta : thetaOfBearing(0);this.phi = Number.isFinite(this.phi) ? this.phi : 1.05;
      this.distance = Number.isFinite(this.distance) ? this.distance : 6000;
      this.target.set(0, this.heightAt(0, 0), 0);if (!Number.isFinite(this.target.y)) this.target.y = 0;
      this.host.dataset.cameraReset = String((Number(this.host.dataset.cameraReset) || 0) + 1);
      return;
    }
    const ground = this.heightAt(this.target.x, this.target.z);
    if (this.origin && Number.isFinite(ground) && this.target.y < ground - 200) {
      report3d('camera-below-ground', `the 3D view centre was ${Math.round(ground - this.target.y)} m under the ground at ${placeText(this.origin, ...this.gpsOf(this.target.x, this.target.z))}; lifted onto it`);
      this.target.y = ground;
    }
  }

  renderLabels(w, h) {
    const all = [...(this.markers || []), ...(this.overlayMarkers || []), ...(this.stationMarkers || [])].slice(0, MAX_LABELS);
    while (this.labels.length < all.length) {const d = document.createElement('div');d.style.cssText = 'position:absolute;transform:translate(-50%,-120%);padding:1px 5px;border-radius:5px;background:#0f172acc;white-space:nowrap;font-size:11px';this.labelLayer.append(d);this.labels.push(d);}
    this.labels.forEach((d, i) => {
      const m = all[i];if (!m) {setStyle(d, 'display', 'none');return;}
      const p = m.position.clone().project(this.camera);
      if (p.z > 1 || Math.abs(p.x) > 1.1 || Math.abs(p.y) > 1.1) {setStyle(d, 'display', 'none');return;}
      setStyle(d, 'display', 'block');setText(d, m.label);setStyle(d, 'borderLeft', `3px solid ${m.color}`);
      setStyle(d, 'left', `${((p.x + 1) / 2 * w).toFixed(1)}px`);setStyle(d, 'top', `${((1 - p.y) / 2 * h).toFixed(1)}px`);
    });
    const screen = v => {const p = (v.isVector3 ? v.clone() : new T.Vector3(v[0], v[1], v[2])).project(this.camera);return p.z > 1 || Math.abs(p.x) > 1.2 || Math.abs(p.y) > 1.2 ? null : [(p.x + 1) / 2 * w, (1 - p.y) / 2 * h];};
    const stations = this.stationLabelData || [];
    while (this.stationLabels.length < stations.length) {const d = document.createElement('div');d.className = 'gs26-map3d-station';this.labelLayer.insertBefore(d, this.userEl);this.stationLabels.push(d);}
    this.stationLabels.forEach((d, i) => {
      const s = stations[i], at = s && screen(s.position);if (!at) {setStyle(d, 'display', 'none');return;}
      setStyle(d, 'display', 'block');setText(d, s.label);setData(d, 'station', s.role || '');setData(d, 'live', String(s.live));
      setStyle(d, 'background', s.live ? '#0f766e' : 'rgba(15,23,42,0.88)');setStyle(d, 'border', s.live ? '2px solid #f8fafc' : '2px dashed #fbbf24');
      setStyle(d, 'left', `${at[0].toFixed(1)}px`);setStyle(d, 'top', `${at[1].toFixed(1)}px`);
    });
    // The rocket glyph points along its last movement on screen (upright when it has not moved).
    const rocket = this.rocketPosition(), rAt = rocket && screen(rocket.position);
    if (rAt) {
      let angle = 0;
      if (rocket.movement) {const a = screen(rocket.movement[0]), b = screen(rocket.movement[1]);if (a && b && Math.hypot(b[0] - a[0], b[1] - a[1]) > 0.5) angle = deg(Math.atan2(b[0] - a[0], a[1] - b[1]));}
      setStyle(this.rocketEl, 'display', 'block');setStyle(this.rocketEl, 'transform', `translate(${(rAt[0] - 17).toFixed(1)}px,${(rAt[1] - 17).toFixed(1)}px) rotate(${angle.toFixed(1)}deg)`);setData(this.rocketEl, 'angle', angle.toFixed(1));
    } else setStyle(this.rocketEl, 'display', 'none');
    // The viewer: the dot, and the heading fan turned to the heading as seen from the camera.
    const user = this.userPosition(), uAt = user && screen(user);
    if (uAt) {
      setStyle(this.userEl, 'display', 'block');setStyle(this.userEl, 'transform', `translate(${(uAt[0] - 32).toFixed(1)}px,${(uAt[1] - 32).toFixed(1)}px)`);
      let fan = null;
      if (Number.isFinite(this.heading)) {
        const d = 60, ahead = screen([user[0] + d * Math.sin(rad(this.heading)), user[1], user[2] - d * Math.cos(rad(this.heading))]);
        fan = ahead ? deg(Math.atan2(ahead[0] - uAt[0], uAt[1] - ahead[1])) : null;
      }
      setStyle(this.userHeadingEl, 'display', fan == null ? 'none' : '');if (fan != null) setStyle(this.userHeadingEl, 'transform', `rotate(${fan.toFixed(1)}deg)`);
      setData(this.userEl, 'heading', fan == null ? '' : fan.toFixed(1));
      const uh = this.userHeight(), text = uh ? aboveGroundText(uh.aboveGround) : '';
      if (this.userHeightEl.textContent !== text) {this.userHeightEl.textContent = text;this.userHeightEl.style.display = text ? 'block' : 'none';}
    } else setStyle(this.userEl, 'display', 'none');
  }

  dispose() {
    if (this.disposed) return;
    this.disposed = true;VIEWS.delete(this);if (this.frame) cancelAnimationFrame(this.frame);clearTimeout(this.positionsTimer);
    window.removeEventListener('gs26-map-overlays', this.onOverlays);window.removeEventListener('gs26-map-stations', this.onStations);window.removeEventListener('gs26-flight-track', this.onTrack);
    window.removeEventListener('gs26-map-markers', this.onMarkers);window.removeEventListener('gs26-user-heading', this.onHeading);
    this.resizeObserver?.disconnect();
    for (const g of [this.trackGroup, this.overlayGroup, this.stationGroup, this.guide, this.dropGroup]) disposeTree(g);
    this.buildings?.dispose();this.terrain?.dispose();this.renderer?.dispose();this.renderer?.forceContextLoss?.();this.host.remove();if (this.container.__gs26Map3d === this) this.container.__gs26Map3d = null;
  }
}

/** Disposes views whose element left the document (the map tab unmounted or remounted). */
export function disposeDetached() {
  let disposed = false;
  for (const view of [...VIEWS]) if (!view.host.isConnected) {view.dispose();disposed = true;}
  // A 2D map shown later (another page, a remount) is no longer covered.
  if (disposed && !VIEWS.size) window.setGroundMapCovered?.(false);
}

/** Mounts the 3D map into a container; returns the view (idempotent per container). */
export function mountMap3d(container, opts = {}) {
  if (!container) return null;
  if (container.__gs26Map3d) return container.__gs26Map3d;
  const view = new Map3dView(container, opts);container.__gs26Map3d = view;return view;
}
export function unmountMap3d(container) {container?.__gs26Map3d?.dispose();if (container) container.__gs26Map3d = null;}

/**
 * The map tab's 2D/3D switch. mode '3d' mounts the view over the 2D map (which stays mounted
 * underneath, so switching back is instant); anything else unmounts it. When WebGL is missing
 * the view reports it and the caller keeps 2D. Returns the view or null.
 */
export function setMapViewMode(container, mode, opts = {}) {
  if (!container) return null;
  const map2d = opts.map2d || null;
  if (mode !== '3d') {
    // Back to 2D where the 3D view was: same centre, scale, bearing and follow mode.
    const state = container.__gs26Map3d?.renderer ? container.__gs26Map3d.viewState() : null;
    if (state) lastTilt = state.tilt;
    unmountMap3d(container);container.dataset.mapView = '2d';container.style.display = 'none';
    if (map2d) map2d.style.visibility = '';
    window.setGroundMapCovered?.(false);
    if (state) {try {window.applyGroundMapViewState?.(state);} catch (e) {report3d('view-handoff', `the 2D map did not take the 3D view: ${e}`);}}
    return null;
  }
  container.style.display = 'block';container.dataset.mapView = '3d';
  // Into 3D where the 2D map is (a new view only: a mounted one keeps its own).
  if (!container.__gs26Map3d && opts.viewState === undefined) {
    let state = null;try {state = window.getGroundMapViewState?.() || null;} catch {}
    // A 2D map tilted by hand gives 3D its tilt; a flat one, the tilt 3D last had.
    if (state && Number.isFinite(state.pitch) && state.pitch >= 1) state = {...state, tilt: clampPhi(rad(state.pitch))};
    else if (state && Number.isFinite(lastTilt)) state = {...state, tilt: lastTilt};
    opts = {...opts, viewState: state};
  }
  const view = mountMap3d(container, opts);
  if (!view?.renderer) {container.dataset.mapView = '3d-unavailable';return view;}
  if (map2d) map2d.style.visibility = 'hidden';
  // The 2D map under the 3D view stops redrawing until it shows again.
  window.setGroundMapCovered?.(!!map2d);
  return view;
}
