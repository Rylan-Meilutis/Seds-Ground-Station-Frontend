// The map tab's 3D view: the station's terrain and imagery (terrain.js, the same offline-cached
// sources as the 2D map), the rocket track coloured by flight phase (the shared smooth path of
// trajectory-path.js, as on the 2D map and Mission Live, appended to as it grows), map overlays (flight plans,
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
//   window.__gs26_flight_track + 'gs26-flight-track' event   the same doc as setTrack; with the 3D replay's window.__gs26_replay_cursor
//     ('gs26-replay-cursor', {at_ms, lat, lon, alt}, static/ground_map/17_replay_cursor.js): the track to at_ms, the rocket at its fix
//   window.__gs26_user_lat/lon, __gs26_rocket_lat/lon + 'gs26-map-markers' event   the viewer's and the rocket's position
//   window.__gs26_user_heading_deg + 'gs26-user-heading' event   the device heading (compass), degrees from north
//   window.__gs26_rocket_attitude + 'gs26-rocket-attitude' event   the station's vehicle attitude {q (body to ENU, w x y z), heading_deg}
//   window.__gs26_user_alt/_alt_ref, __gs26_rocket_alt/_alt_ref, stations' alt_m/alt_ref   heights and their datum
//   window.__gs26_map_layers + 'gs26-map-layers' event   {id: false} for the layers this device hid (the Layers
//     sheet; ids and the overlay classification are the 2D runtime's, static/ground_map/13_layers.js): hidden
//     layers are not built or drawn; their data is kept and the scene's origin and terrain do not change
// The viewer and the live rocket stand at their real height (converted to the terrain's datum by
// terrain.js) with a thin line down to the ground and their height above it; without an altitude
// they sit on the ground. The stations and the pad never float: each stands on the ground or on the
// roof of the building drawn under it (markerStandHeight, BuildingsLayer.roofAt); their GPS
// altitude places nothing.
// On-map controls match the 2D map's (static/ground_map/): zoom, locate (off -> follow me -> follow me
// heading up -> off; dragging the map ends following) and the compass (reset north, shown when rotated).
// The locate button's icons, labels and colours are the 2D map's (LOCATE_ICONS; tests/map-3d.test.mjs).
// Switching 2D <-> 3D keeps the view: centre, zoom (as the camera distance at the same ground scale),
// bearing and the follow mode pass between the views (viewState / setViewState, the 2D map's
// getGroundMapViewState / applyGroundMapViewState); only the locate button or R re-centres. The switch
// only changes the perspective: however far the view is, it is kept (beyond VIEW_REACH_M the scene's origin
// moves under it until locate); the camera fits the scene (track, plans, predictions) only without a usable view.
// The ground follows the view: wantedTerrainCentre() tells the app (map_3d.rs) where to fetch the
// station's heightmap next when the view moves away from the ground built so far: a ground built
// before near there, else a centre on a 3 km grid, so revisits repeat the same (cached) requests.
// Imagery tiles are kept in terrain.js's TileCache (bytes, keyed with stationDataVersion).
// Detail follows the camera (terrain.js ImageryClipmap): nested imagery textures centred under and
// ahead of the camera, finest nearest it, placed at each frame (only a whole tile at a time), and the
// station's finer DEM for the block of the ground the camera is over (wantedNearCentre: the app
// fetches that heightmap and hands it to setNearTerrain).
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
// Rendering is on demand (no continuous loop) with the pixel ratio capped, for phones and the Pi; lifecycle: docs/hidden-page.md.
// No attribution or status text is drawn on the map: the station's credits (GET /api/credits) and
// its offline coverage (GET /api/terrain/status) are on the About page.
import * as T from './three.module.js';
import {gpsToLocal, validGps, validLatLon, attachMapGestures, EARTH_RADIUS_M, framePacer, whenVisible, pageHidden, PHONE_FRAME_MS} from './replay-scene.js';
// The gestures' constants and pure helpers and the locate button's icons live in replay-scene.js,
// shared with the replay views; they are this module's API too.
import {ORBIT_RAD_PER_PX, TILT_RAD_PER_PX, GESTURE_DECIDE_PX, ROTATE_WEIGHT, ROTATE_JOIN_PX, ZOOM_JOIN_LOG2, TAP_SLOP_PX, TAP_MAX_MS, DOUBLE_TAP_MS, DOUBLE_TAP_PX, TAP_DRAG_PX_PER_LEVEL, ZOOM_EASE_MS, WHEEL_PX_PER_LEVEL, PINCH_WHEEL_PX_PER_LEVEL, WHEEL_ROTATE_DEG_PER_PX, FLING, fingerPair, twoFingerMotion, isTiltSlide, classifyTwoFinger, twoFingerJoins, gestureSettled, isDoubleTap, wheelZoomFactor, tapDragZoomFactor, releaseVelocity, flingOffset, flingMoving, rayGround, LOCATE_ICON_IDLE, LOCATE_ICON_FOLLOW, LOCATE_ICON_USER_UP, LOCATE_ICONS, LOCATE_ACTIVE_BACKGROUND, LOCATE_ACTIVE_TEXT, LOCATE_ACTIVE_RING} from './replay-scene.js';
export {ORBIT_RAD_PER_PX, TILT_RAD_PER_PX, GESTURE_DECIDE_PX, ROTATE_WEIGHT, ROTATE_JOIN_PX, ZOOM_JOIN_LOG2, TAP_SLOP_PX, TAP_MAX_MS, DOUBLE_TAP_MS, DOUBLE_TAP_PX, TAP_DRAG_PX_PER_LEVEL, ZOOM_EASE_MS, WHEEL_PX_PER_LEVEL, PINCH_WHEEL_PX_PER_LEVEL, WHEEL_ROTATE_DEG_PER_PX, FLING, fingerPair, twoFingerMotion, isTiltSlide, classifyTwoFinger, twoFingerJoins, gestureSettled, isDoubleTap, wheelZoomFactor, tapDragZoomFactor, releaseVelocity, flingOffset, flingMoving, rayGround, LOCATE_ICON_IDLE, LOCATE_ICON_FOLLOW, LOCATE_ICON_USER_UP, LOCATE_ICONS, LOCATE_ACTIVE_BACKGROUND, LOCATE_ACTIVE_TEXT, LOCATE_ACTIVE_RING};
import {loadTerrain, groundOffset, placeholderTerrain, localToGps, TERRAIN_DEFAULTS, TERRAIN_LIGHT, FAR_FIELD, tileCache, TILE_CACHE_BYTES, ImageryClipmap, orthometricHeight, markerHeight, aboveGroundText} from './terrain.js';
import {PHASE_COLORS, PHASE_LABELS, PHASE_ORDER, phaseColor, phaseAt, pointPhase, phaseRuns, trackUntil, apogeeOf, PhasedTrack} from './trajectory-path.js';
export {PHASE_COLORS, PHASE_LABELS, PHASE_ORDER, phaseColor, phaseAt, pointPhase, phaseRuns, trackUntil, apogeeOf};
import {BuildingsLayer, markerStandHeight, stationModel as stationModelWith, STATION_PRIORITY, STATION_GROUP_PX, labelBox, groupStationLabels, declutterLabels, STATION_GLYPHS, stationGlyphSvg, LABEL_CSS, stationBadgeHtml} from './buildings.js';
export {markerStandHeight, STATION_PRIORITY, STATION_GROUP_PX, labelBox, groupStationLabels, declutterLabels, STATION_GLYPHS, stationGlyphSvg, LABEL_CSS, stationBadgeHtml};
/** A station's model (buildings.js stationModel) built with this view's three.js. */
export const stationModel = (role, live = false) => stationModelWith(T, role, live);

export const LOS_COLOR = '#f472b6', SWATH_COLOR = '#22c55e', UNCOVERED_COLOR = '#ef4444';
// The landing area (2D map: MAP_OVERLAY_LANDING_*): a light lavender outline, point and legend over a
// dark casing or outline, the area tinted a deeper purple; one of the pair stands out on any imagery.
export const LANDING_COLOR = '#d8b4fe', LANDING_FILL = '#a855f7', LANDING_CASING = '#0f172a';
const isLanding = (overlay, e) => overlay?.kind !== 'los_prediction' && ['landing_ellipse', 'landing_area', 'landing_zone', 'landing'].includes(e?.kind);
export const SEARCHER_COLORS = Object.freeze(['#0ea5e9', '#eab308', '#ec4899', '#14b8a6', '#f97316', '#8b5cf6']);
const VIEWS = new Set();
/** The 3D tilt last used, so switching back to 3D keeps it (the 2D map has none). */
let lastTilt = null;
// The rocket and viewer markers, shared with the 2D map (static/ground_map/03_geometry_and_markers.js
// draws the same path and colours; tests/map-3d.test.mjs checks they stay identical).
export const ROCKET_PATH = 'M12 1.5C14.7 3.7 16 7.2 16 11.2V16.4L18.8 19V22.5L15.2 20.6H8.8L5.2 22.5V19L8 16.4V11.2C8 7.2 9.3 3.7 12 1.5Z';
export const ROCKET_FILL = '#f97316', ROCKET_STROKE = '#0f172a', ROCKET_WINDOW = '#f8fafc';
/** A rocket this close to the ground (m, within GPS altitude error) stands on its point: the glyph lifted by ROCKET_STAND_PX (its fins at the point). */
export const ROCKET_GROUNDED_M = 15, ROCKET_STAND_PX = 14;
/** The rocket and stations this close to the viewer (m) are brought on screen when the view starts following them (frameNearby). */
export const NEARBY_FRAME_M = 5000;
export const USER_DOT_FILL = '#2563eb', USER_DOT_RING = '#f8fafc', USER_HEADING_FILL = '#3b82f6';
// The guide line (viewer to rocket), as on the 2D map (static/ground_map/09_style_and_raster_fallback.js
// guideLineLayerSpecs): the theme's accent (--gs26-info-accent), not a status red; dashed, fading toward the viewer.
export const GUIDE_FALLBACK_ACCENT = '#7cc6ff';
export function guideLineStyle(doc = globalThis.document) {
  let accent = '';try {accent = getComputedStyle(doc.documentElement).getPropertyValue('--gs26-info-accent').trim();} catch {/* no page styles */}
  return {color: accent || GUIDE_FALLBACK_ACCENT, dashed: true, fade: [0.35, 0.9]};
}
// The ground's and the buildings' light (terrain.js TERRAIN_LIGHT, shared with the 3D flight replay).
export {TERRAIN_LIGHT};
import {PHI_MIN, PHI_MAX, normalizeDeg, bearingOfTheta, thetaOfBearing, clampPhi, orbitAngles, tiltAngle, clampDistance, nextFollowMode, locateLabel, metresPerPixel, distanceForZoom, zoomForDistance, normalizeViewState} from './replay-scene.js';
export {PHI_MIN, PHI_MAX, normalizeDeg, bearingOfTheta, thetaOfBearing, clampPhi, orbitAngles, tiltAngle, clampDistance, nextFollowMode, locateLabel, metresPerPixel, distanceForZoom, zoomForDistance, normalizeViewState};
const STATION_NAMES = Object.freeze({gs: 'GS', rrls: 'RRLS', pad: 'Pad'});
/** The top of each station's model (m, buildings.js stationModel): its badge sits just above it on screen (STATION_BADGE_GAP_PX). */
const STATION_TOPS = Object.freeze({pad: 18, gs: 8, rrls: 9.5, other: 18}), STATION_BADGE_GAP_PX = 8;

const rad = d => d * Math.PI / 180, deg = r => r * 180 / Math.PI;
const validRect = r => !!r && r.width > 0 && r.height > 0;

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
/** How far the horizon is from a camera `height` metres above the ground (line of sight, metres). */
export function horizonDistance(height) {
  const h = Math.max(2, Number(height) || 0);
  return Math.sqrt(h * (2 * EARTH_RADIUS_M + h));
}
/**
 * Haze over the ground, matched to the end of what can be seen: it starts a little past the view's
 * centre and is complete at 80% of the way to the visible horizon (HAZE_AT_HORIZON) or at the end of
 * the ground (terrain.js far field, `coverage` metres from its centre), whichever is nearer: the
 * ground runs on to the horizon under the haze and fades into the sky's horizon colour over many
 * rows of pixels (no hard edge), never ending in empty sky. `height`: the camera's
 * height above the ground.
 */
export const HAZE_AT_HORIZON = 0.8;
export function hazeRange(distance, extent, height = distance * 0.5, coverage = FAR_FIELD.radius_m) {
  const h = Math.max(2, Number(height) || 0);
  const far = Math.max(4000, Math.min(Math.hypot(coverage, h), horizonDistance(h) * HAZE_AT_HORIZON));
  const near = Math.max(1500, Math.min(far * 0.6, distance * 0.9 + extent * 0.3));
  return {near, far: Math.max(far, near + 2000)};
}
/** Whether a view centred at local [x, y, z] is near enough the scene to show it (VIEW_REACH_M). */
export const VIEW_REACH_M = 100000;
export function viewInReach(l) {return Array.isArray(l) && Number.isFinite(l[0]) && Number.isFinite(l[2]) && Math.hypot(l[0], l[2]) <= VIEW_REACH_M;}
/** The camera's clip planes for a height above the ground and the haze's end. */
export function clipPlanes(height, hazeFar) {
  return {near: Math.max(5, Math.min(2000, (Number(height) || 0) * 0.02)), far: Math.min(2e6, Math.max(2e5, hazeFar * 1.5))};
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
/** The station's vehicle attitude (VEHICLE_ATTITUDE: {q: [w, x, y, z] body to ENU, heading_deg}), normalised, or null. */
export function readRocketAttitude(a) {
  const q = Array.isArray(a?.q) && a.q.length === 4 ? a.q.map(Number) : null, h = a?.heading_deg == null ? NaN : Number(a.heading_deg), n = q ? Math.hypot(...q) : NaN;
  return q && n > 1e-6 && Number.isFinite(n) && Number.isFinite(h) ? {q: q.map(v => v / n), heading: ((h % 360) + 360) % 360} : null;
}
/** The nose (body +Z) in the scene's frame (x east, y up, z south), unit length. */
export function attitudeNose({q: [w, x, y, z]}) {return [2 * (x * z + w * y), 1 - 2 * (x * x + y * y), -2 * (y * z - w * x)];}
/**
 * The glyph's screen angle (degrees clockwise from up) for a rocket at p: along its nose as the camera sees it, else (the
 * nose pointing at the camera, an upright rocket seen from above) along its heading on the ground, else upright.
 */
export function rocketScreenAngle(screen, p, nose, headingDeg, len) {
  const a = screen(...p), along = d => {const b = a && screen(p[0] + d[0] * len, p[1] + d[1] * len, p[2] + d[2] * len);return b && Math.hypot(b[0] - a[0], b[1] - a[1]) > 4 ? deg(Math.atan2(b[0] - a[0], a[1] - b[1])) : null;};
  return along(nose) ?? along([Math.sin(rad(headingDeg)), 0, -Math.cos(rad(headingDeg))]) ?? 0;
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
.gs26-map3d-rocket svg{filter:drop-shadow(0 1px 1.5px #0009)}
${LABEL_CSS}`;
function ensureControlStyles() {
  if (typeof document === 'undefined' || document.getElementById('gs26-map3d-styles')) return;
  const style = document.createElement('style');style.id = 'gs26-map3d-styles';style.textContent = CONTROL_CSS;document.head.append(style);
}
const PREDICTED_OPACITY = 0.55, MAX_OVERLAYS = 24, MAX_LABELS = 32, MAX_DROP_LINES = 24;

/**
 * The station's data version for cache keys, from GET /api/terrain/status: its DEM tile counts per
 * zoom, its imagery and buildings counts. A station that downloads new data (another region, a
 * refresh) changes them, so tiles kept under the old version are not used. '' without a status.
 * (The station sends no ETag or Last-Modified on tiles, heightmaps or buildings.)
 */
export function stationDataVersion(status) {
  if (!status || typeof status !== 'object') return '';
  const dem = status.dem || {}, img = status.imagery || {}, bld = status.buildings || {};
  const parts = [status.data_version ?? '', dem.tiles ?? '', dem.max_zoom ?? '', (Array.isArray(dem.zooms) ? dem.zooms : []).map(z => `${z?.z}:${z?.tiles}`).join(','),
    img.max_zoom ?? '', img.tiles ?? '', img.available ?? '', bld.tiles ?? '', bld.buildings ?? ''];
  if (parts.every(p => p === '')) return '';
  let h = 2166136261;
  for (const ch of parts.join('|')) {h ^= ch.charCodeAt(0);h = Math.imul(h, 16777619) >>> 0;}
  return h.toString(36);
}
/**
 * Where the ground goes next for a view centred at `focus` (local [x, z]): the current ground while
 * the view is within 30% of its side of it, else a ground built before near there (`recent`, local
 * [x, z] with its [lat, lon]), so revisiting an area asks for the same heightmap, imagery and
 * buildings as the first time (all cached), else a new centre snapped to a grid of a quarter of the
 * side (`snap(focus)`), so nearby views share it.
 */
export function chooseTerrainCentre(focus, current, recent, extent, snap) {
  // Several points (the view's centre and the nearest ground on screen): each must be well inside
  // the square (40% of its side from its centre), and a new centre goes between them.
  const points = Array.isArray(focus[0]) ? focus : [focus], reach = extent * (points.length > 1 ? 0.4 : 0.3);
  const mid = [points.reduce((a, p) => a + p[0], 0) / points.length, points.reduce((a, p) => a + p[1], 0) / points.length];
  const far = c => Math.max(...points.map(p => Math.hypot(p[0] - c.at[0], p[1] - c.at[1])));
  const within = c => c && far(c) < reach;
  if (within(current)) return current.gps;
  let best = null;
  for (const c of recent || []) if (within(c) && (!best || far(c) < far(best))) best = c;
  return best ? best.gps : snap(mid);
}
const RECENT_GROUNDS = 12;

/** Whether two heightmap replies describe the same ground (GET /api/terrain/heightmap). */
export function sameHeightmap(a, b) {
  if (!a || !b || typeof a !== 'object' || typeof b !== 'object') return false;
  return ['available', 'lat_deg', 'lon_deg', 'extent_m', 'size', 'zoom', 'base_m', 'scale_m', 'values'].every(k => a[k] === b[k]);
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
  if ((Array.isArray(overlays) ? overlays : []).some(o => [...(o?.areas || []), ...(o?.markers || [])].some(e => isLanding(o, e)))) rows.push({key: 'landing_area', label: 'Landing area', color: LANDING_COLOR, fill: LANDING_FILL, style: 'area'});
  return rows.filter((r, i) => rows.findIndex(x => x.key === r.key) === i);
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
  if (isLanding(overlay, element)) return element.kind === 'landing' ? {color: LANDING_COLOR, opacity: 1, dashed: false, outline: LANDING_CASING} : {color: LANDING_COLOR, fillColor: LANDING_FILL, fill: 0.25, dashed: true, opacity: 1};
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
/** A line whose vertices grow at its end: vertices from `from` on are written (write(i, array, offset)) and only they are uploaded. */
function growLine(line, count, from, write) {
  let attr = line.geometry.getAttribute('position');
  if (!attr || attr.count < count) {
    const keep = attr ? Math.min(from, attr.count) : 0, array = new Float32Array(Math.max(64, 2 ** Math.ceil(Math.log2(count))) * 3);
    if (attr) array.set(attr.array.subarray(0, keep * 3));
    line.geometry.dispose();line.geometry = new T.BufferGeometry();
    attr = new T.BufferAttribute(array, 3).setUsage(T.DynamicDrawUsage);line.geometry.setAttribute('position', attr);from = keep;
  }
  for (let i = from; i < count; i++) write(i, attr.array, i * 3);
  attr.clearUpdateRanges();attr.addUpdateRange(from * 3, (count - from) * 3);attr.needsUpdate = true;line.geometry.setDrawRange(0, count);
}
// DOM writes only when the value changes: a frame that moves nothing on screen writes nothing,
// so it adds no mutation and no style recalculation (the markers are placed at every frame).
const lastWritten = new WeakMap();
function written(el) {let w = lastWritten.get(el);if (!w) lastWritten.set(el, w = {});return w;}
export function setStyle(el, prop, value) {const w = written(el), k = 's:' + prop;if (w[k] === value) return false;w[k] = value;el.style[prop] = value;return true;}
export function setText(el, text) {const w = written(el);if (w.text === text) return false;w.text = text;el.textContent = text;return true;}
export function setData(el, key, value) {if (el.dataset[key] === value) return false;el.dataset[key] = value;return true;}
function disposeTree(o) {o?.traverse?.(n => {n.geometry?.dispose?.(); for (const m of [].concat(n.material || [])) {m.map?.dispose?.(); m.dispose?.();}});}
// Removed objects: geometry and textures go now, materials after the next frame (flushRetired; past RETIRED_MAX when hidden).
// three.js deletes a shader program with its last material: replacements compiled the same programs again (seconds in software GL).
export function retireTree(o, retired) {
  o?.traverse?.(n => {n.geometry?.dispose?.();for (const m of [].concat(n.material || [])) {m.map?.dispose?.();if (!retired.includes(m)) retired.push(m);}});
  for (const m of retired.splice(0, Math.max(0, retired.length - RETIRED_MAX))) m.dispose?.();
}
export const RETIRED_MAX = 256;export function flushRetired(retired) {for (const m of retired.splice(0)) m.dispose?.();}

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
    // Not text: a drag or long press never selects or highlights the map (WKWebView included).
    host.style.cssText = 'position:absolute;inset:0;overflow:hidden;background:#0f172a;touch-action:none;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;-webkit-tap-highlight-color:transparent';
    for (const type of ['selectstart', 'dragstart']) host.addEventListener(type, e => e.preventDefault());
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
    // The tile cache's budget: smaller on phones (a desktop or the Pi keeps the larger one).
    tileCache.resize(opts.tileCacheBytes || (opts.lowPower ? TILE_CACHE_BYTES.lowPower : TILE_CACHE_BYTES.full));
    // Imagery detail under the camera (the same texel budget on phones and elsewhere; less anisotropic filtering on phones).
    // Frames on demand (30 fps at most on phones), none while hidden; tile loads wait while hidden and end on dispose (docs/hidden-page.md).
    this.clipmap = opts.clipmap === false ? null : new ImageryClipmap(T, {levels: opts.clipLevels, anisotropy: opts.lowPower ? 2 : 4, paused: pageHidden, onUpdate: () => {this.clipDirty = true;this.invalidate();}});
    this.life = new AbortController();this.pacer = framePacer(() => this.render(), {minMs: opts.lowPower ? PHONE_FRAME_MS : 0, onVisible: () => this.clipmap?.pump()});
    this.renderer.outputColorSpace = T.SRGBColorSpace;
    host.append(this.renderer.domElement);this.renderer.domElement.style.cssText = 'display:block;width:100%;height:100%';
    this.scene = new T.Scene();this.scene.background = new T.Color(SKY_HORIZON);this.scene.fog = new T.Fog(SKY_HORIZON, 60000, 160000);
    this.sky = this.makeSky();this.scene.add(this.sky);
    // A lost GPU context (iOS frees them under memory pressure) is logged and redrawn when it returns.
    const canvas = this.renderer.domElement;
    canvas.addEventListener('webglcontextlost', e => {e.preventDefault();this.contextLost = true;host.dataset.webglContext = 'lost';report3d('webgl-context-lost', 'the 3D map lost its WebGL context; redrawing when it returns');});
    canvas.addEventListener('webglcontextrestored', () => {this.contextLost = false;host.dataset.webglContext = 'restored';report3d('webgl-context-restored', 'the 3D map got its WebGL context back');this.terrainKey = '';this.clipmap?.clear();this.rebuild();});
    // The ground's relief reads from a low sun (TERRAIN_LIGHT): flat ground is as bright as before,
    // slopes facing the sun or away from it three times as far apart.
    this.scene.add(new T.HemisphereLight(0xffffff, TERRAIN_LIGHT.ground, TERRAIN_LIGHT.sky));const sun = new T.DirectionalLight(0xffffff, TERRAIN_LIGHT.sun);sun.position.set(...TERRAIN_LIGHT.direction);this.scene.add(sun);
    this.camera = new T.PerspectiveCamera(50, 1, 5, 400000);
    this.world = new T.Group();this.scene.add(this.world);
    this.retired = [];this.trackGroup = new T.Group();this.overlayGroup = new T.Group();this.stationGroup = new T.Group();this.world.add(this.trackGroup, this.overlayGroup, this.stationGroup);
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
    this.onTrack = () => this.setTrack(window.__gs26_flight_track, {at_ms: window.__gs26_flight_track_at_ms});this.onReplay = () => this.setReplayCursor(window.__gs26_replay_cursor);window.addEventListener('gs26-replay-cursor', this.onReplay);this.replayFollow = false;this.readReplayCursor(window.__gs26_replay_cursor);
    this.onMarkers = () => this.setPositions();
    this.onHeading = () => this.setHeading(Number(window.__gs26_user_heading_deg));this.onAttitude = () => {this.rocketAttitude = readRocketAttitude(window.__gs26_rocket_attitude);this.invalidate();};this.rocketAttitude = readRocketAttitude(window.__gs26_rocket_attitude);window.addEventListener('gs26-rocket-attitude', this.onAttitude);this.onLayers = () => this.applyLayers();window.addEventListener('gs26-map-layers', this.onLayers);
    window.addEventListener('gs26-map-overlays', this.onOverlays);window.addEventListener('gs26-map-stations', this.onStations);window.addEventListener('gs26-flight-track', this.onTrack);
    window.addEventListener('gs26-map-markers', this.onMarkers);window.addEventListener('gs26-user-heading', this.onHeading);
    this.readPositions();const h = Number(window.__gs26_user_heading_deg);if (window.__gs26_user_heading_deg != null && Number.isFinite(h)) this.heading = normalizeDeg(h);
    // The host's size as last observed: a frame reads no layout (that would force a style pass).
    this.resizeObserver = typeof ResizeObserver === 'function' ? new ResizeObserver(entries => {const r = entries.at(-1)?.contentRect;if (r) this.hostSize = [r.width, r.height];this.invalidate();}) : null;this.resizeObserver?.observe(host);
    if (Array.isArray(window.__gs26_map_overlays)) this.overlays = window.__gs26_map_overlays.slice(0, MAX_OVERLAYS);
    if (Array.isArray(window.__gs26_pending_stations)) this.stations = window.__gs26_pending_stations;
    if (window.__gs26_flight_track) this.doc = window.__gs26_flight_track;
    if (window.__gs26_map3d_buildings) this.buildingsDoc = window.__gs26_map3d_buildings;
    host.dataset.webgl = 'true';host.dataset.layersHidden = Object.keys(window.__gs26_map_layers || {}).filter(k => !this.shown(k)).sort().join(',');VIEWS.add(this);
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
    // The 2D map's scale is kept as handed over (no framing: frameNearby runs when following starts in 3D).
    this.frameNearbyPending = false;
    const heightPx = this.host?.clientHeight || 600;
    this.distance = Math.max(80, Math.min(250000, distanceForZoom(v.zoom, v.lat, heightPx, this.camera?.fov || 50)));
    if (this.origin && !this.placePendingView() && !this.pendingView) this.fitCamera();
    this.updateControls();this.invalidate();
    return true;
  }
  placePendingView() {
    const v = this.pendingView;if (!v || !this.origin) return false;
    const l = this.local(v.lat, v.lon, this.origin[2]);if (!l) return false;
    // Beyond VIEW_REACH_M the scene's flat frame no longer holds: the scene moves its origin under the view (placed after the rebuild).
    if (!viewInReach(l)) {this.viewOrigin = [v.lat, v.lon];Promise.resolve().then(() => this.rebuild());return false;}
    // Its scale too (a scene fit while the origin moved must not keep its own).
    this.target.set(l[0], this.heightAt(l[0], l[2]), l[2]);this.distance = clampDistance(distanceForZoom(v.zoom, v.lat, this.host?.clientHeight || 600, this.camera?.fov || 50));this.pendingView = null;this.cameraPlaced = true;
    return true;
  }
  /** [lat, lon] of a local point on the ground. */
  gpsOf(x, z) {return localToGps(this.origin[0], this.origin[1], x, -z);}
  /** Where the ground should be centred: the view's centre once it is well away from the ground built so far. */
  wantedTerrainCentre() {
    if (!this.origin) return null;
    const u = this.follow !== 'idle' ? this.userPosition() : null, centre = u ? [u[0], u[2]] : [this.target.x, this.target.z];
    if (!centre.every(Number.isFinite)) return null;
    // The ground nearest the camera too: at a low tilt the camera is up to its distance (6 km)
    // behind the view's centre, and the bottom of the screen must be the DEM square (its relief,
    // imagery and finer DEM), not the far ring beyond it.
    const near = this.camera ? this.nearestGroundAhead() : null, focus = near ? [centre, near] : centre;
    const current = this.terrainCentre || [this.origin[0], this.origin[1]];
    const extent = Number(this.heightmap?.extent_m) || this.opts.extent_m || TERRAIN_DEFAULTS.extent_m;
    const place = gps => {const l = this.local(gps[0], gps[1], this.origin[2]) || [0, 0, 0];return {gps, at: [l[0], l[2]]};};
    const recent = (this.recentCentres || []).map(place);
    // A new centre on a grid of a quarter of the side (in degrees at this latitude).
    const snap = f => {
      const [lat, lon] = this.gpsOf(f[0], f[1]), step = extent / 4, dLat = step / 111195, dLon = step / (111195 * Math.max(0.01, Math.cos(rad(lat))));
      return [Math.round(lat / dLat) * dLat, Math.round(lon / dLon) * dLon].map(v => Math.round(v * 1e6) / 1e6);
    };
    return chooseTerrainCentre(focus, place(current), recent, extent, snap);
  }

  // ---- inputs
  setTrack(doc, {at_ms} = {}) {
    this.doc = doc && typeof doc === 'object' ? doc : null;this.atMs = at_ms;
    // The same place and ground: only the track changes (appended to), and what stands on its offset.
    const origin = this.pickOrigin(), offset = this.offset;
    if (!this.origin || !origin || this.farFrom(origin) || !this.terrain || this.terrain.placeholder) {this.rebuild();return;}
    this.updateTrack();if (offset !== this.offset) this.rebuildOverlays();
    this.rebuildGuide();this.renderLegend();this.renderStatus();this.invalidate();
  }
  /** Whether a new origin is far enough from the current one (1.5 km) to place the scene again. */
  farFrom(origin) {return Math.hypot(...(gpsToLocal([origin[0], origin[1], this.origin[2]], this.origin) || [1e9, 0, 0]).filter((_, i) => i !== 1)) > 1500;}
  /** The replay's cursor (null: the live map): the track up to its time, the rocket at its fix; following it (a drag ends that); the tail from the last fix to the rocket. */
  readReplayCursor(c) {const ok = c && typeof c === 'object' && Number.isFinite(c.at_ms);this.replay = ok ? {at_ms: c.at_ms, fix: validLatLon(Number(c.lat), Number(c.lon)) && Number.isFinite(c.alt) ? [Number(c.lat), Number(c.lon), Number(c.alt)] : null} : null;this.atMs = ok ? c.at_ms : undefined;}
  setReplayCursor(c) {const was = !!this.replay;this.readReplayCursor(c);if (!this.replay && !was) return;if (!this.replay) this.replayFollow = false;if (this.renderer && this.origin && this.doc) this.updateTrack();this.updateReplayTail();this.invalidate();} setReplayFollow(on) {this.replayFollow = !!on;if (this.replayFollow && this.follow !== 'idle') this.setFollowMode('idle');this.invalidate();}
  updateReplayTail() { const from = this.trackRocket?.position, to = this.replay ? this.rocketPosition()?.position : null, t = this.replayTail;if (!this.renderer) return;if (!from || !to || !this.shown('actual_path')) {if (t) t.visible = false;return;}if (!t) {const g = new T.BufferGeometry();g.setAttribute('position', new T.Float32BufferAttribute(new Float32Array(6), 3));this.replayTail = new T.Line(g, lineMaterial({color: '#ffffff', opacity: 1}));this.replayTail.name = 'replay-tail';this.replayTail.frustumCulled = false;this.world.add(this.replayTail);}const pos = this.replayTail.geometry.getAttribute('position');pos.setXYZ(0, ...from);pos.setXYZ(1, ...to);pos.needsUpdate = true;this.replayTail.material.color.set(phaseColor(this.trackRuns.at(-1)?.phase));this.replayTail.visible = true;}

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
    // The grounds built so far (most recent last): revisiting one asks for the same data again.
    if (nextCentre) {this.recentCentres = (this.recentCentres || []).filter(c => String(c) !== String(nextCentre));this.recentCentres.push(nextCentre);if (this.recentCentres.length > RECENT_GROUNDS) this.recentCentres.shift();}
    if (same) return;
    this.terrainKey = '';this.rebuild();
  }
  setOrigin(origin) {this.fallbackOrigin = origin;this.rebuild();}
  setDropLines(on) {this.dropLines = !!on;this.rebuildTrack();this.invalidate();}
  setShadow(on) {this.shadow = !!on;this.rebuildTrack();this.invalidate();}
  /** GET /api/buildings around the pad (null clears them). */
  setBuildings(doc) {this.buildingsDoc = doc && typeof doc === 'object' ? doc : null;this.rebuildBuildings();this.invalidate();}
  setBuildingsEnabled(on) {this.buildingsEnabled = !!on;this.buildings?.setEnabled(this.buildingsEnabled);if (this.host) this.host.dataset.buildingsEnabled = String(this.buildingsEnabled);this.rebuildStations();this.invalidate();}
  /** The viewer's and the live rocket's positions from the window (Rust's js_update_markers). */
  readPositions() {
    const pair = (a, b) => {const lat = Number(window[a]), lon = Number(window[b]);return window[a] != null && window[b] != null && validLatLon(lat, lon) ? [lat, lon] : null;};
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
    const was = this.follow;
    this.follow = mode === 'follow' || mode === 'user-up' ? mode : 'idle';
    // Starting to follow the viewer: the rocket and the stations near them come into view (frameNearby).
    if (this.follow !== 'idle' && was === 'idle') this.frameNearbyPending = true;
    if (this.follow === 'idle') this.frameNearbyPending = false;
    if (this.follow === 'user-up' && this.distance > 6000) this.distance = 2500;
    if (this.follow !== 'idle' && this.distance > 20000) this.distance = 4000;
    this.northAnim = null;this.updateControls();this.invalidate();
  }
  onLocate() {
    requestCompass();
    this.setFollowMode(nextFollowMode(this.follow, compassPossible(this.heading)));
    // A scene moved under a far view goes back to its own origin, the camera onto the viewer (or a scene fit without one).
    if (this.viewOrigin) {const u = this.user;this.viewOrigin = null;this.cameraPlaced = !!u;this.pendingView = u ? {lat: u[0], lon: u[1], zoom: zoomForDistance(this.distance, u[0], this.host?.clientHeight || 600, this.camera?.fov || 50)} : null;this.rebuild();}
  }
  onNorth() {
    if (this.follow === 'user-up') this.follow = 'follow';
    this.northAnim = {from: this.bearing, t0: performance.now(), ms: 300};this.updateControls();this.invalidate();
  }
  zoomBy(f) {this.frameNearbyPending = false;this.distance = clampDistance(this.distance * f);this.invalidate();}

  /** Whether a layer is shown (the Layers sheet), and an overlay element's layer (13_layers.js; shown without the 2D runtime). */
  shown(id) {return (window.__gs26_map_layers || {})[id] !== false;}
  overlayShown(overlay, part, element) {const id = window.gs26MapOverlayLayer?.(overlay, part, element);return !id || this.shown(id);}
  /** A new choice: rebuilds what it hides or shows and draws one frame; the same choices again do nothing. */
  applyLayers() {const key = Object.keys(window.__gs26_map_layers || {}).filter(k => !this.shown(k)).sort().join(',');if (!this.renderer || key === (this.host.dataset.layersHidden || '')) return;this.trackGroup.visible = this.shown('actual_path');this.rebuildOverlays();this.rebuildStations();this.rebuildGuide();this.renderLegend();setData(this.host, 'layersHidden', key);this.invalidate();}

  rebuildBuildings() {
    if (!this.renderer || !this.buildings) return;
    const stats = this.buildings.setData(this.origin ? this.buildingsDoc : null, (lat, lon) => this.local(lat, lon, this.origin[2]), (x, z) => this.heightAt(x, z));
    // Roofs show the ground's own imagery (terrain.js `imagery`), drawn as it arrives.
    this.buildings.setImagery(this.roofImagery());
    // Station markers stand on these roofs.
    this.rebuildStations();
    this.host.dataset.buildingTiles = String(stats.tiles);this.host.dataset.buildings = String(stats.buildings);
    const doc = this.buildingsDoc;
    if (doc && this.origin && this.buildingsEnabled && stats.tiles) info3d('buildings-decoded', `${doc.lat_deg},${doc.lon_deg},${stats.buildings}`, `3D buildings: ${stats.buildings} buildings in ${stats.tiles} tiles ready around ${placeText(this.origin, doc.lat_deg, doc.lon_deg)}`);
    if (doc && this.origin && this.buildingsEnabled) {
      if (doc.available !== true) report3d('buildings-unavailable', `the station sent no 3D buildings${doc.reason ? ': ' + doc.reason : ''}`);
      else if (!stats.tiles) report3d('buildings-undecoded', `the station's buildings reply (${doc.buildings ?? '?'} buildings, ${Array.isArray(doc.tiles) ? doc.tiles.length : 0} tiles) had no usable tile`);
    }
  }

  /**
   * The scene origin: under a handed-over view beyond VIEW_REACH_M (until locate), else the track's first fix (the pad), else
   * the app's fallback (the station's launch site), else the station's saved pad, else the viewer. Never 0,0: a missing point is no origin.
   */
  pickOrigin() {
    if (this.viewOrigin) return [...this.viewOrigin, Number.isFinite(this.heightmap?.min_m) ? this.heightmap.min_m : 0];
    const first = (this.doc?.points || []).find(p => validLatLon(p.latitude, p.longitude) && validGps([p.latitude, p.longitude, p.altitude_m]));
    if (first) return [first.latitude, first.longitude, first.altitude_m];
    const alt = () => Number.isFinite(this.heightmap?.min_m) ? this.heightmap.min_m : 0;
    const usable = validLatLon;
    const f = this.fallbackOrigin;
    if (Array.isArray(f) && usable(f[0], f[1])) return [f[0], f[1], Number.isFinite(f[2]) ? f[2] : alt()];
    const pad = this.stations.find(s => s?.role === 'pad' && usable(Number(s.lat), Number(s.lon)));
    if (pad) return [Number(pad.lat), Number(pad.lon), alt()];
    if (this.user && usable(this.user[0], this.user[1])) return [this.user[0], this.user[1], alt()];
    return null;
  }

  async rebuild() {
    if (!this.renderer || this.disposed) return;
    const origin = this.pickOrigin();
    const moved = !this.origin || !origin || this.farFrom(origin);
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
      const source = this.tileSource();
      this.clipmap?.configure(this.origin, source);
      const terrain = await loadTerrain(T, this.origin, {
        ...source,
        clipmap: this.clipmap,
        centre,
        extent_m: this.opts.extent_m || TERRAIN_DEFAULTS.extent_m,
        // The heightmap comes from the app (it holds the station credentials); imagery uses the
        // 2D map's own tile source and caches (static/ground_map/06_controls_and_sources.js gs26FetchMapTileBitmap).
        bundle: {heightmap: hm, nearHeightmap: hm ? this.nearHeightmap : null, tiles: this.opts.tiles || null},
        // 2048 on phones too: at 1024 the ground under the camera was blurry (about 5 m a pixel).
        maxTextureSize: Math.min(this.opts.maxTextureSize || 2048, this.renderer.capabilities.maxTextureSize || 2048),
        maxTriangles: this.opts.lowPower ? 30000 : 60000,
        // The ground shown now: the new one starts from its imagery (never empty while tiles load).
        previousImagery: this.terrain?.imagerySources?.() || [],
        onUpdate: () => this.invalidate(), signal: this.life.signal, gate: () => whenVisible(this.life.signal), imageryFlushMs: this.opts.lowPower ? 1000 : undefined,
      });
      clearTimeout(slow);
      if (generation !== this.generation || this.disposed) {terrain.dispose();return;}
      if (this.terrain) {this.world.remove(this.terrain.group);this.terrain.dispose();}
      this.terrain = terrain;if (terrain.group) this.world.add(terrain.group);
      this.host.dataset.terrainSource = terrain.source;this.host.dataset.terrainCentre = centre.map(v => v.toFixed(4)).join(',');
      if (!terrain.group) report3d('terrain-failed', `no 3D ground could be built around ${placeText(this.origin, centre[0], centre[1])}`);
      const where = placeText(this.origin, centre[0], centre[1]), info = terrain.group?.userData || {};
      if (terrain.source === 'dem') info3d('terrain-built', where, `3D ground around ${where}: DEM zoom ${info.zoom ?? '?'}, ${info.gridSize ?? '?'} samples${info.near ? `, near ${Math.round(info.near.extent_m / 100) / 10} km at ${Math.round(info.near.spacing_m)} m (zoom ${info.near.zoom ?? '?'})` : ''}, imagery zoom ${(info.imageryZooms || []).join('/') || 'none'}, ${Math.round(performance.now() - started)} ms`);
      else report3d('imagery-fallback', terrain.source === 'flat-imagery' ? `no DEM around ${where}: flat ground with imagery` : `no DEM and no imagery around ${where}: plain ground`);
      this.host.dataset.terrainNear = info.near ? String(info.near.gridSize) : '0';this.host.dataset.terrainNearBlock = info.near?.block ? info.near.block.join(',') : '';
      this.clipDirty = true;
      // No camera level as coarse as the ground's own square texture.
      this.clipmap?.setFloor(info.imageryZooms?.at(-1));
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

  /**
   * Where the imagery comes from (the 3D ground's textures and the clipmap alike). Tile bytes go
   * through the shared tile cache (terrain.js TileCache), keyed with the station's data version,
   * and the 2D map's source and caches behind it (its memory and persistent store): a ground
   * rebuilt over an area already seen asks the station for nothing.
   */
  tileSource() {
    const stationMax = Number(this.status?.imagery?.max_zoom);
    return {
      fetchTileBytes: this.opts.fetchTileBytes || (!this.opts.fetchTile && typeof window.gs26FetchMapTileBytes === 'function' ? (z, x, y) => window.gs26FetchMapTileBytes(z, x, y) : null),
      fetchTile: this.opts.fetchTile || (typeof window.gs26FetchMapTileBitmap === 'function' ? (z, x, y) => window.gs26FetchMapTileBitmap(z, x, y) : null),
      cacheVersion: stationDataVersion(this.status), tone: this.opts.tone, signal: this.life?.signal,
      fetchImage: this.opts.fetchImage,
      bundle: this.opts.tiles ? {tiles: this.opts.tiles} : undefined,
      // Only zooms the station has: its deepest imagery zoom (the clipmap asks for no finer tile).
      maxImageryZoom: Math.min(this.opts.maxImageryZoom || 17, Number.isFinite(stationMax) && stationMax > 0 ? stationMax : 17),
    };
  }
  /** The buildings' roof imagery: the clipmap level over the view centre, then the ground's own texture. */
  roofImagery() {
    const own = this.terrain?.imagery || [], level = this.clipmap?.slotAt(this.target.x, this.target.z);
    return level ? [level, own.at(-1)].filter(Boolean) : own;
  }
  /** Places the clipmap's levels for the camera (cheap when it has not moved a tile). */
  updateClipmap(w, h) {
    if (!this.clipmap || !this.terrain || this.terrain.placeholder || !this.origin) return;
    const eye = this.camera.position, moved = this.clipmap.update({eye: [eye.x, eye.y, eye.z], target: [this.target.x, this.target.y, this.target.z],
      ground: this.heightAt(eye.x, eye.z), fovDeg: this.camera.fov, heightPx: h * this.renderer.getPixelRatio()});
    if (!moved && !this.clipDirty) return;
    this.clipDirty = false;
    this.buildings?.setImagery(this.roofImagery());
    setData(this.host, 'clipZooms', this.clipmap.info().map(l => l.z).join(','));
  }
  /**
   * Where the finer DEM should be next ([lat, lon] of its block's centre on the ground's grid), or
   * null: the block under the ground the camera looks at nearest (ahead of the camera's foot), kept
   * while that point is well inside the current block, so small moves fetch nothing.
   */
  wantedNearCentre() {
    const t = this.terrain;if (!this.clipmap || !t?.nearCentreFor || !this.origin || !this.camera) return null;
    this.placeCamera();
    const eye = this.camera.position, height = eye.y - this.heightAt(eye.x, eye.z);
    const current = t.group?.userData?.near;
    if (!(height < 4000)) return current?.centre || null;
    const dx = this.target.x - eye.x, dz = this.target.z - eye.z, hd = Math.hypot(dx, dz), ahead = Math.min(hd, 1000);
    const p = hd > 1 ? [eye.x + dx / hd * ahead, eye.z + dz / hd * ahead] : [eye.x, eye.z];
    const want = t.nearCentreFor(p[0], p[1]), cells = t.group.userData.nearCells || 32;
    if (current?.block) {
      const fc = want.at[1], fr = want.at[0], [r0, c0] = current.block, margin = cells / 4;
      if (fc >= c0 + margin && fc <= c0 + cells - margin && fr >= r0 + margin && fr <= r0 + cells - margin) return current.centre;
    }
    return want.gps;
  }
  /**
   * Local [x, z] of the nearest ground on screen (where the bottom edge's ray meets the ground,
   * or under the camera looking straight down), or null without a camera.
   */
  nearestGroundAhead() {
    this.placeCamera();
    const eye = this.camera.position, height = Math.max(2, eye.y - this.heightAt(eye.x, eye.z));
    const dx = this.target.x - eye.x, dz = this.target.z - eye.z, hd = Math.hypot(dx, dz);
    if (!(hd > 1)) return [eye.x, eye.z];
    const pitch = Math.atan2(eye.y - this.target.y, hd), bottom = pitch + rad(this.camera.fov) / 2;
    const ahead = bottom >= Math.PI / 2 ? 0 : Math.min(hd, height / Math.tan(Math.max(0.02, bottom)));
    return [eye.x + dx / hd * ahead, eye.z + dz / hd * ahead];
  }
  /** The station's finer heightmap of a block of the ground (GET /api/terrain/heightmap, extent / 4) around `centre`. */
  setNearTerrain(doc) {
    if (!doc || doc.available !== true || !this.terrain?.setNear) return false;
    // The block already shown (the ground was built with it): nothing to rebuild.
    const shown = this.terrain.group?.userData?.near;
    if (shown?.centre && Math.abs(shown.centre[0] - doc.lat_deg) < 1e-7 && Math.abs(shown.centre[1] - doc.lon_deg) < 1e-7 && shown.gridSize === doc.size) return true;
    if (!this.terrain.setNear(doc)) return false;
    this.nearHeightmap = doc;
    const info = this.terrain.group.userData.near;
    if (this.host) {this.host.dataset.terrainNear = info ? String(info.gridSize) : '0';this.host.dataset.terrainNearBlock = info?.block ? info.block.join(',') : '';}
    // Markers, the track and the buildings stand on the new heights.
    this.rebuildTrack();this.rebuildStations();this.rebuildGuide();this.rebuildBuildings();this.invalidate();
    return true;
  }
  /**
   * The imagery zoom drawn at a screen point (host pixels): the clipmap's where it has the tile,
   * else the ground texture's under that point. {zoom, clip, base, distance} or null off the ground.
   */
  imageryZoomAt(sx, sy) {
    if (!this.terrain?.group || !this.camera) return null;
    this.placeCamera();
    const [w, h] = this.hostSize || [this.host.clientWidth, this.host.clientHeight];
    const ray = new T.Raycaster();ray.setFromCamera(new T.Vector2(sx / w * 2 - 1, 1 - sy / h * 2), this.camera);
    const meshes = [];this.terrain.group.traverse(o => {if (o.isMesh) meshes.push(o);});
    const hit = ray.intersectObjects(meshes, false)[0];if (!hit) return null;
    const clip = this.clipmap?.zoomAt(hit.point.x, hit.point.z) ?? null, base = hit.object.userData.imageryZoom ?? null;
    return {zoom: clip ?? base, clip, base, mesh: hit.object.name, distance: hit.distance};
  }
  heightAt(x, z) {return this.terrain ? this.terrain.heightAt(x, z) : 0;}
  local(lat, lon, alt) {return this.origin ? gpsToLocal([lat, lon, alt], this.origin) : null;}

  /** The track drawn again from nothing (a new origin, ground, shadow or drop-line choice). */
  rebuildTrack() {this.clearTrack();this.updateTrack();}
  clearTrack(keepPath = false) {
    this.trackGroup.children.slice().forEach(c => {this.trackGroup.remove(c);retireTree(c, this.retired);});
    this.trackRuns = [];this.marks = null;this.marksKey = '';this.markers = [];this.trackRocket = null;this.offset = 0;
    if (!keepPath) this.trackPath = null;
  }
  /**
   * The flown track: trajectory-path.js PhasedTrack (the same smooth path as Mission Live's and the
   * 2D map's), one line per phase run. A reply that only adds points appends to it: each line is
   * written and uploaded from its first changed vertex on; earlier runs are not touched.
   */
  updateTrack() {
    if (!this.renderer) return;
    this.trackGroup.visible = this.shown('actual_path');
    if (!this.origin || !this.doc) {this.clearTrack();return;}
    const path = this.trackPath ||= new PhasedTrack({frame: {toLocal: (lat, lon, alt) => {const l = this.local(lat, lon, alt);return l && [l[0], -l[2], l[1]];}}});
    if (path.sync(this.doc, this.atMs) === 'reset') this.clearTrack(true);
    const runs = path.runs(), dirty = path.spans.map(sp => sp.track.buffer.take().from), drawn = this.trackRuns;
    // The whole track is lifted so that its lowest sample stands on the ground (terrain.js groundOffset).
    let low = null;for (const sp of path.spans) for (const q of sp.track.p) if (!low || q[2] < low[2]) low = q;
    this.offset = low ? groundOffset([[low[0], low[2], -low[1]]], (x, z) => this.heightAt(x, z)) : 0;
    const drop = d => {for (const o of [d?.line, d?.shadow]) if (o) {this.trackGroup.remove(o);retireTree(o, this.retired);}};
    runs.forEach((run, k) => {
      let d = drawn[k];
      if (d && (d.phase !== run.phase || d.span !== run.span || d.from !== run.from)) {drop(d);d = null;}
      d = drawn[k] = d || {phase: run.phase, span: run.span, from: run.from, count: 0, line: null, shadow: null};
      const count = run.to - run.from + 1, start = Math.max(0, Math.min(d.count, dirty[run.span] - run.from)), v = path.spans[run.span].track.buffer.positions;
      if (count < 2 || (start >= count && d.count === count)) return;
      const at = (i, out, j) => {const q = (run.from + i) * 3;out[j] = v[q];out[j + 1] = v[q + 2];out[j + 2] = -v[q + 1];};
      const line = (name, style) => {const l = new T.Line(new T.BufferGeometry(), lineMaterial(style));l.name = name;l.frustumCulled = false;this.trackGroup.add(l);return l;};
      if (!d.line) {d.line = line('track-' + run.phase, {color: phaseColor(run.phase), opacity: 1});d.line.userData.phase = run.phase;}
      growLine(d.line, count, start, at);
      if (this.shadow) growLine(d.shadow ||= line('ground-track', {color: '#0f172a', opacity: 0.45}), count, start, (i, out, j) => {at(i, out, j);out[j + 1] = this.heightAt(out[j], out[j + 2]) + 1.5;});
      d.count = count;
    });
    drawn.splice(runs.length).forEach(drop);
    for (const d of drawn) if (d.line) d.line.position.y = this.offset;
    this.host.dataset.trackRuns = String(runs.length);this.host.dataset.trackPhases = [...new Set(runs.map(r => r.phase))].join(',');
    this.updateTrackMarks(path);if (this.replay) this.updateReplayTail();
  }
  /** Drop lines, the apogee and the rocket's last fix (for its glyph and direction) from the track's samples. */
  updateTrackMarks(path) {
    const samples = path.spans.flatMap(sp => sp.track.p), apogee = apogeeOf(this.doc, this.atMs);
    const three = q => [q[0], q[2] + this.offset, -q[1]];
    const fixes = samples.slice(-64).map(three);
    this.trackRocket = fixes.length ? {position: fixes.at(-1), movement: lastMovement(fixes)} : null;
    const key = `${samples.length}|${this.offset}|${apogee ? [apogee.latitude, apogee.longitude, apogee.altitude_m] : ''}`;
    if (key === this.marksKey) return;
    this.marksKey = key;
    if (this.marks) {this.trackGroup.remove(this.marks);retireTree(this.marks, this.retired);}
    this.marks = new T.Group();this.marks.name = 'path-marks';this.trackGroup.add(this.marks);this.markers = [];
    if (this.dropLines && samples.length) {
      const step = Math.max(1, Math.ceil(samples.length / MAX_DROP_LINES)), seg = [];
      for (let i = 0; i < samples.length; i += step) {
        const [x, y, z] = three(samples[i]), g = this.heightAt(x, z);if (y - g < 20) continue;
        seg.push(x, y, z, x, g, z);
      }
      if (seg.length) {const g = new T.BufferGeometry();g.setAttribute('position', new T.Float32BufferAttribute(seg, 3));const d = new T.LineSegments(g, new T.LineBasicMaterial({color: 0xe2e8f0, transparent: true, opacity: 0.25}));d.name = 'drop-lines';this.marks.add(d);}
    }
    if (apogee) this.addMarker(this.marks, apogee.latitude, apogee.longitude, apogee.altitude_m, PHASE_COLORS.apogee, `Apogee ${Math.round(apogee.altitude_m - (this.origin?.[2] ?? 0))} m AGL`, {outline: '#0f172a', size: 1.4, name: 'apogee-marker'});
  }

  /**
   * Where the rocket glyph goes: the track's last fix, else the live GPS fix (on the ground when it
   * is not above it: on the roof of a building drawn there, as the pad's marker stands).
   */
  rocketPosition() {
    // Replaying: the cursor's fix on the drawn path (lifted with it), else no rocket; never the live one.
    if (this.replay) {const l = this.replay.fix && this.origin ? this.local(...this.replay.fix) : null;return l ? {position: [l[0], l[1] + (this.offset || 0), l[2]], movement: this.trackRocket?.movement || null} : null;}
    if (this.trackRocket) return this.trackRocket;
    if (!this.liveRocket || !this.origin) return null;
    const at = this.placeMarker(this.liveRocket[0], this.liveRocket[1], this.rocketAlt, 2);
    if (!at) return null;
    if (!(at.aboveGround > 0)) {
      const stand = this.standAt(at.position[0], at.position[2]), y = markerStandHeight(stand.ground, this.buildings?.roofShown(stand.roof) ? stand.roof.height : null);
      if (y > at.ground) at.position = [at.position[0], y + 0.6, at.position[2]];
    }
    return {position: at.position, movement: null, aboveGround: at.aboveGround, clamped: at.clamped};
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
  /** The guide line from the viewer to the rocket, as on the 2D map (guideLineStyle). */
  rebuildGuide() {
    if (!this.renderer) return;
    if (this.guide) {this.world.remove(this.guide);retireTree(this.guide, this.retired);this.guide = null;}
    if (this.dropGroup) {this.world.remove(this.dropGroup);retireTree(this.dropGroup, this.retired);this.dropGroup = null;}
    // A thin line down to the ground under the viewer and the live rocket when above it.
    const drops = [];
    const uh = this.userHeight(), lr = this.trackRocket ? null : this.rocketPosition();
    if (uh && uh.aboveGround > 0 && this.shown('me')) drops.push(['drop-user', uh.position, uh.ground]);
    if (lr && lr.aboveGround > 0 && this.shown('rocket')) drops.push(['drop-rocket', lr.position, lr.position[1] - lr.aboveGround]);
    if (this.host) {this.host.dataset.userAboveGround = uh ? String(Math.round(uh.aboveGround)) : '';this.host.dataset.userAltitude = uh ? (uh.clamped ? 'none' : 'known') : '';}
    if (drops.length) {
      this.dropGroup = new T.Group();this.dropGroup.name = 'marker-drop-lines';
      for (const [name, p, g] of drops) {const line = makeLine([p[0], p[1], p[2], p[0], g, p[2]], {color: '#f8fafc', opacity: 0.8});line.name = name;this.dropGroup.add(line);}
      this.world.add(this.dropGroup);
    }
    const u = this.userPosition(), r = this.rocketPosition();
    if (!u || !r || !this.shown('guide')) return;
    const style = guideLineStyle(), c = color(style.color);
    this.guide = makeLine([...u, ...r.position], {...style, opacity: 0.99});this.guide.name = 'guide-line';this.guide.renderOrder = 2;
    // Fades from the viewer to the rocket (per-vertex alpha).
    this.guide.geometry.setAttribute('color', new T.Float32BufferAttribute([c.r, c.g, c.b, style.fade[0], c.r, c.g, c.b, style.fade[1]], 4));
    this.guide.material.vertexColors = true;this.guide.material.color.set('#ffffff');this.guide.material.transparent = true;this.guide.material.depthWrite = false;
    this.world.add(this.guide);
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
    this.overlayGroup.children.slice().forEach(c => {this.overlayGroup.remove(c);retireTree(c, this.retired);});
    this.overlayMarkers = [];
    if (!this.origin) return;
    const saved = this.markers;this.markers = this.overlayMarkers;this.drawnOverlays = [];
    this.overlays.forEach(overlay => {
      if (!overlay || typeof overlay !== 'object') return;
      const shown = (part, list, max) => (list || []).slice(0, max).filter(e => this.overlayShown(overlay, part, e)), tracks = shown('track', overlay.tracks, 32), areas = shown('area', overlay.areas, 16), markers = shown('marker', overlay.markers, 16);
      if (!tracks.length && !areas.length && !markers.length) return;
      this.drawnOverlays.push(overlay);
      // Each object drawn for an element carries its overlay and layer id (13_layers.js).
      const each = (part, list, draw) => list.forEach((e, i) => {const from = this.overlayGroup.children.length;draw(e, i);for (const c of this.overlayGroup.children.slice(from)) {c.userData.overlay ??= overlay.id;c.userData.layer = window.gs26MapOverlayLayer?.(overlay, part, e) || '';}});
      each('track', tracks, (track, i) => {
        const style = overlayStyle(overlay, track, i), pos = [];
        for (const p of (track.points || []).slice(0, 4096)) {
          if (!Array.isArray(p) || !validLatLon(p[0], p[1])) continue;
          const msl = Number.isFinite(p[2]), l = this.local(p[0], p[1], msl ? p[2] : this.origin[2]);if (!l) continue;
          pos.push(l[0], msl ? l[1] + (this.offset || 0) : this.heightAt(l[0], l[2]) + 3, l[2]);
        }
        if (pos.length >= 6) {const line = makeLine(pos, style);line.name = `overlay-track-${overlay.kind}`;line.userData = {overlay: overlay.id, phase: track.phase, dashed: !!style.dashed};this.overlayGroup.add(line);}
      });
      each('area', areas, area => this.addArea(area, overlayStyle(overlay, area), overlay));
      each('marker', markers, m => {
        if (!validLatLon(m?.lat_deg, m?.lon_deg)) return;
        const style = overlayStyle(overlay, m), fill = m.kind === 'apogee' ? PHASE_COLORS.apogee : style.color;
        const label = overlay.kind === 'los_prediction' ? `Predicted: no signal · ${m.label || m.kind}` : (m.label || m.kind);
        this.addMarker(this.overlayGroup, m.lat_deg, m.lon_deg, m.kind === 'landing' ? null : m.alt_msl_m, fill, label, {ring: !style.outline && (style.ring || overlay.predicted !== false && m.kind !== 'last_fix'), outline: m.kind === 'apogee' ? '#0f172a' : style.outline, name: `overlay-marker-${m.kind}`});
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
      const fill = new T.Mesh(g, new T.MeshBasicMaterial({color: color(style.fillColor || style.color), transparent: true, opacity: style.fill ?? 0.15, depthWrite: false, side: T.DoubleSide}));
      fill.name = `overlay-area-${area.kind}`;fill.userData = {overlay: overlay.id, kind: area.kind};fill.renderOrder = 2;this.overlayGroup.add(fill);
    }
    const outline = makeLine([...pos, ...pos.slice(0, 3)], {color: style.color, opacity: style.opacity ?? 0.9, dashed: style.dashed});outline.name = `overlay-outline-${area.kind}`;this.overlayGroup.add(outline);
  }

  /**
   * Where a station marker stands at a local point: on the ground, or on the roof of the building
   * drawn there (BuildingsLayer.roofAt / roofShown). {ground, roof} with roof null when none.
   */
  standAt(x, z) {
    const ground = this.heightAt(x, z), roof = this.buildingsEnabled && this.buildings ? this.buildings.roofAt(x, z) : null;
    return {ground, roof};
  }
  rebuildStations() {
    if (!this.renderer) return;
    this.stationGroup.children.slice().forEach(c => {this.stationGroup.remove(c);retireTree(c, this.retired);});
    this.stationMarkers = [];this.stationStands = [];
    if (!this.origin) return;
    const saved = this.markers;this.markers = this.stationMarkers;
    // Every station marker stands on the ground or on the roof of the building under it, never in
    // the air: a station's GPS altitude (5-15 m vertical error, and the antenna's own height) is not
    // used to place it, nor shown (it read as "42 m above ground" for an antenna on a roof).
    // Each marker is a group at its stand height (markerStandHeight); the frame moves it between
    // roof and ground as the building's tile is drawn or not (placeStations).
    const stand = (x, z, name) => {
      const g = new T.Group();g.name = name;const at = this.standAt(x, z);
      g.position.set(x, markerStandHeight(at.ground, this.buildings?.roofShown(at.roof) ? at.roof.height : null), z);
      this.stationGroup.add(g);this.stationStands.push({group: g, ...at});return g;
    };
    // The pad: a flat ring at the station's saved pad (its badge comes with the stations below),
    // else at the scene origin with a plain label (the rocket glyph marks the rocket).
    const served = this.stations.find(s => s?.role === 'pad' && s.lat != null && s.lon != null && validLatLon(Number(s.lat), Number(s.lon)));
    const padAt = (served && this.local(Number(served.lat), Number(served.lon), this.origin[2])) || null;
    const [padX, padZ] = padAt ? [padAt[0], padAt[2]] : [0, 0];
    const padStand = stand(padX, padZ, 'pad-stand');
    // The pad's ring: just around the concrete (buildings.js stationModel), the pad colour on a dark casing.
    const ring = (inner, outer, fill, opacity) => {const m = new T.Mesh(new T.RingGeometry(inner, outer, 48), new T.MeshBasicMaterial({color: color(fill), side: T.DoubleSide, transparent: true, opacity, depthWrite: false}));m.rotation.x = -Math.PI / 2;m.position.set(0, 1.5, 0);m.renderOrder = 3;padStand.add(m);return m;};
    ring(10.2, 11.4, '#0f172a', 0.75).name = 'pad-casing';
    const pad = ring(8.4, 10.2, PHASE_COLORS.pad, 0.95);pad.name = 'pad-marker';pad.userData = {served: !!padAt};
    const tower = stationModel('pad');tower.name = 'pad-tower';padStand.add(tower);padStand.visible = this.shown('station.pad');
    if (!padAt && padStand.visible) this.markers.push({position: new T.Vector3(0, 30, 0), stand: padStand, label: 'Pad', color: PHASE_COLORS.pad});
    // Stations as the 2D map draws them: a badge (solid when live, dashed amber when saved) over
    // the marker; the pad's badge sits over its ring.
    this.stationLabelData = [];
    for (const s of this.stations.slice(0, 8)) {
      const lat = Number(s?.lat), lon = Number(s?.lon);if (s?.lat == null || s?.lon == null || !validLatLon(lat, lon) || !this.shown('station.' + (s.role || 'station'))) continue;
      const l = this.local(lat, lon, this.origin[2]);if (!l) continue;
      const role = s.role || 'station', name = STATION_NAMES[s.role] || String(s.role || 'Station').toUpperCase();
      const g = s.role === 'pad' && padAt ? padStand : stand(l[0], l[2], 'stand-' + role);
      if (s.role !== 'pad') {const model = stationModel(s.role, s.live === true);model.name = 'station-' + role;g.add(model);}
      this.stationLabelData.push({position: new T.Vector3(0, STATION_TOPS[s.role] ?? STATION_TOPS.other, 0), stand: g, label: s.role === 'pad' ? STATION_NAMES.pad : name, live: s.live === true, role: s.role});
    }
    this.markers = saved;
  }
  /**
   * Each frame: a marker over a building stands on its roof while that building is drawn, else on
   * the ground (the layer off, its tile not built or out of range). Moves only what changed.
   */
  placeStations() {
    for (const st of this.stationStands || []) {
      const y = markerStandHeight(st.ground, this.buildings?.roofShown(st.roof) ? st.roof.height : null);
      if (st.group.position.y !== y) st.group.position.y = y;
    }
  }

  renderLegend() {
    if (!this.legend) return;
    const rows = legendEntries(this.shown('actual_path') ? this.doc : null, this.drawnOverlays || [], this.atMs);
    // Rebuilt only when its rows change (the track grows every poll; its phases rarely do).
    const key = JSON.stringify(rows);if (key === this.legendKey) return;this.legendKey = key;
    this.legend.replaceChildren(...rows.map(r => {
      const item = document.createElement('span');item.setAttribute('role', 'listitem');item.dataset.key = r.key;item.style.cssText = 'display:inline-flex;align-items:center;gap:5px;white-space:nowrap';
      const sw = document.createElement('span');
      sw.style.cssText = r.style === 'marker' ? `width:9px;height:9px;border-radius:50%;background:${r.color};border:2px solid #0f172a;box-shadow:0 0 0 1px #fff` : r.style === 'area' ? `width:12px;height:9px;background:${r.fill || r.color}${r.fill ? '80' : '4d'};border:1px solid ${r.color};box-shadow:0 0 0 1px #0f172a` : `width:16px;height:0;border-top:3px ${r.style === 'dashed' ? 'dashed' : 'solid'} ${r.color}`;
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

  /**
   * Centred on the viewer: zoomed out (never in) until the rocket and the stations within
   * NEARBY_FRAME_M of them are on screen. Once each time the view starts following, as soon as
   * something is near (a zoom by hand first cancels it). True when it framed something.
   */
  frameNearby() {
    const u = this.userPosition();if (!u || !this.camera) return false;
    const pts = [], r = this.shown('rocket') && this.rocketPosition();if (r) pts.push(r.position);
    for (const st of this.stationStands || []) if (st.group.visible) pts.push([st.group.position.x, st.group.position.y + 10, st.group.position.z]);
    const near = pts.filter(p => Math.hypot(p[0] - u[0], p[2] - u[2]) <= NEARBY_FRAME_M);
    if (!near.length) return false;
    const v = new T.Vector3();
    const inView = () => {this.placeCamera();return near.every(p => {v.set(p[0], p[1], p[2]).project(this.camera);return v.z < 1 && Math.abs(v.x) <= 0.8 && Math.abs(v.y) <= 0.75;});};
    this.target.set(u[0], u[1], u[2]);
    for (let i = 0; i < 30 && !inView() && this.distance < NEARBY_FRAME_M * 3; i++) this.distance = clampDistance(this.distance * 1.2);
    return true;
  }
  /** The camera over the scene: the track, the plans' and predictions' tracks and markers, the pad. */
  fitCamera() {
    const marks = this.overlays.flatMap(o => [...(o?.tracks || []).flatMap(t => (t?.points || []).slice(0, 4096)), ...(o?.markers || []).map(m => [m?.lat_deg, m?.lon_deg, m?.alt_msl_m])]);
    const pts = [...(this.doc?.points || []).map(p => [p.latitude, p.longitude, p.altitude_m]), ...marks].filter(p => Array.isArray(p) && validLatLon(p[0], p[1]))
      .map(p => this.local(p[0], p[1], Number.isFinite(p[2]) ? p[2] : this.origin[2])).filter(viewInReach);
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
    const next = clampDistance(this.distance * f);this.frameNearbyPending = false;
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
    if (zoom) {this.distance = clampDistance(this.distance * m.zoom);this.frameNearbyPending = false;}
    // The map turns with the fingers (a clockwise twist turns it clockwise).
    if (rotate) {this.theta -= m.turn;this.northAnim = null;}
    if (at) this.reanchor(at, m.to.mid, rect);
  }
  clock() {return typeof this.now === 'function' ? this.now() : performance.now();}
  stopGestureAnim() {this.gestures?.stop();}
  /** The gestures (replay-scene.js attachMapGestures, shared with the replay views) and the keyboard. */
  controls() {
    const el = this.host;
    // Panning, turning or tilting the map ends following (zoom keeps it), as on the 2D map.
    const release = () => {if (this.follow !== 'idle') this.setFollowMode('idle');if (this.replayFollow) {this.replayFollow = false;window.dispatchEvent(new CustomEvent('gs26-replay-follow', {detail: {follow: false}}));}};
    this.gestures = attachMapGestures(el, {
      pan: (from, to, rect) => this.panScreen(from, to, rect),
      orbit: (dx, dy) => {const a = orbitAngles(this.theta, this.phi, dx, dy);this.theta = a.theta;this.phi = a.phi;this.northAnim = null;},
      tilt: dy => {this.phi = tiltAngle(this.phi, dy);this.northAnim = null;},
      turn: d => {this.bearing = this.bearing + d;this.northAnim = null;},
      twoFingerStep: (prev, now, rect, o) => this.twoFingerStep(prev, now, rect, o),
      zoomAround: (p, f, rect) => this.zoomAround(p, f, rect),
      release, invalidate: () => this.invalidate(), clock: () => this.clock(), disposed: () => !!this.disposed,
    });
    // The host's box, read when a key is pressed.
    const box = () => el.getBoundingClientRect();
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

  invalidate() {if (this.renderer && !this.disposed) this.pacer.request();}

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
      if (u && this.frameNearbyPending && this.frameNearby()) this.frameNearbyPending = false;
    }
    if (this.replayFollow && this.replay) {const r = this.rocketPosition();if (r) this.target.set(r.position[0], r.position[1], r.position[2]);}
    this.updateControls();
    this.checkCamera();
    this.placeCamera();
    // New imagery tiles go into the clipmap's textures a few a frame (the rest next frame).
    this.updateClipmap(w, h);if (this.clipmap?.upload(this.renderer)) again = true;
    // The sky dome stays around the camera; the haze fades the far ground into its horizon.
    this.sky.position.copy(this.camera.position);
    const extent = Number(this.heightmap?.extent_m) || this.opts.extent_m || TERRAIN_DEFAULTS.extent_m;
    const height = this.camera.position.y - this.heightAt(this.camera.position.x, this.camera.position.z), haze = hazeRange(this.distance, extent, height);
    this.scene.fog.near = haze.near;this.scene.fog.far = haze.far;
    // Clip planes follow the height: the ground to the horizon fits, with depth precision kept.
    const clip = clipPlanes(height, haze.far);
    if (Math.abs(clip.near - this.camera.near) > this.camera.near * 0.1 || Math.abs(clip.far - this.camera.far) > this.camera.far * 0.1) {this.camera.near = clip.near;this.camera.far = clip.far;this.camera.updateProjectionMatrix();}
    // The sky dome stays inside the far plane.
    this.sky.scale.setScalar(this.camera.far * 0.9 / 300000);
    // Buildings near the view centre (a few tiles built per frame until done).
    const pending = this.buildings?.update(this.target, this.distance);
    this.placeStations();
    setData(this.host, 'buildingsShown', String(this.buildings?.group.visible ? this.buildings.stats.shown : 0));
    this.renderer.render(this.scene, this.camera);flushRetired(this.retired);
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

  /**
   * The labels on screen: the stations' badges and the markers' labels, decluttered (declutterLabels:
   * by priority, a label that would overlap one placed before it, the rocket or the viewer stacks
   * up over its point with a thin leader line, or hides). Positions and sizes are computed, not
   * measured: a frame reads no layout and writes only what changed.
   */
  renderLabels(w, h) {
    const v3 = this.tmpV ||= new T.Vector3();
    const screen = (x, y, z) => {v3.set(x, y, z).project(this.camera);return v3.z > 1 || Math.abs(v3.x) > 1.2 || Math.abs(v3.y) > 1.2 ? null : [(v3.x + 1) / 2 * w, (1 - v3.y) / 2 * h];};
    const at = m => m.stand ? screen(m.position.x + m.stand.position.x, m.position.y + m.stand.position.y, m.position.z + m.stand.position.z) : screen(m.position.x, m.position.y, m.position.z);
    const items = this.labelItems ||= [];items.length = 0;
    // Station badges: centred over their point.
    const stations = this.stationLabelData || [];
    while (this.stationLabels.length < stations.length) {const d = document.createElement('div');d.className = 'gs26-map3d-station';this.labelLayer.insertBefore(d, this.userEl);this.stationLabels.push(d);}
    // Stations a few metres apart (close on screen) share one badge, on the first one's element.
    const placedStations = [];
    this.stationLabels.forEach((d, i) => {
      const s = stations[i], p = s && at(s);if (!p) {setStyle(d, 'display', 'none');return;}
      placedStations.push({el: d, data: s, x: p[0], y: p[1], ...labelBox('station', s.label, !!STATION_GLYPHS[s.role]), priority: STATION_PRIORITY[s.role] ?? 4});
    });
    for (const group of groupStationLabels(placedStations)) {
      const lead = group[0], parts = group.map(g => g.data);
      for (const g of group.slice(1)) setStyle(g.el, 'display', 'none');
      const box = labelBox('station', parts.map(q => [q.label, !!STATION_GLYPHS[q.role]]));
      // Above the model's top whatever the zoom (a fixed height in metres floated far off close up).
      const y = lead.y - box.h / 2 - STATION_BADGE_GAP_PX;
      // Kept whole on screen near an edge (a grouped badge is wide).
      const x = Math.min(Math.max(lead.x, box.w / 2 + 4), Math.max(box.w / 2 + 4, w - box.w / 2 - 4));
      items.push({el: lead.el, kind: 'station', data: lead.data, parts, x, y, cy: y, dy: lead.el.__gs26Lift, ...box, priority: lead.priority});
    }
    // Track, overlay and plain station labels: just above their point.
    const all = (this.allMarkers ||= []);all.length = 0;
    // The flight's own labels (apogee) come before the stations, the overlays' after them.
    const rank = this.labelRank ||= new Map();rank.clear();
    for (const [list, priority] of [[this.shown('actual_path') ? this.markers : [], 0.5], [this.stationMarkers, STATION_PRIORITY.pad], [this.overlayMarkers, 4.5]]) for (const m of list || []) if (all.length < MAX_LABELS) {all.push(m);rank.set(m, priority);}
    while (this.labels.length < all.length) {const d = document.createElement('div');d.className = 'gs26-map3d-label';this.labelLayer.append(d);this.labels.push(d);}
    this.labels.forEach((d, i) => {
      const m = all[i], p = m && at(m);if (!p || Math.abs(p[0] / w * 2 - 1) > 1.1 || Math.abs(p[1] / h * 2 - 1) > 1.1) {setStyle(d, 'display', 'none');return;}
      const box = labelBox('marker', m.label);
      items.push({el: d, kind: 'marker', data: m, x: p[0], y: p[1], cy: p[1] - box.h * 0.7, dy: d.__gs26Lift, ...box, priority: rank.get(m) ?? 5});
    });
    // The rocket glyph, the viewer's dot and the viewer's height under it are never covered.
    const rocket = this.shown('rocket') && this.rocketPosition(), rAt = rocket && screen(...rocket.position);
    const user = this.shown('me') && this.userPosition(), uAt = user && screen(...user);
    const uh = uAt && this.userHeight(), userText = uh ? aboveGroundText(uh.aboveGround) : '';
    const obstacles = this.labelObstacles ||= [];obstacles.length = 0;
    // On the ground the glyph stands on its point (its fins at the point), else it is centred on it.
    const rAbove = rAt ? rocket.aboveGround ?? rocket.position[1] - this.heightAt(rocket.position[0], rocket.position[2]) : 0;
    const rLift = rAt && !(rAbove > ROCKET_GROUNDED_M) ? ROCKET_STAND_PX : 0;
    if (rAt) obstacles.push({x: rAt[0], y: rAt[1] - rLift, w: 30, h: 34});
    if (uAt) obstacles.push({x: uAt[0], y: uAt[1], w: 22, h: 22});
    // The height text: 18 px under the dot's centre, 11 px bold (about 6.5 px a character).
    if (uAt && userText) obstacles.push({x: uAt[0], y: uAt[1] + 26, w: userText.length * 6.5 + 12, h: 18});
    declutterLabels(items, obstacles);
    for (const it of items) {
      const d = it.el;
      if (it.hidden) {setStyle(d, 'display', 'none');continue;}
      if (it.kind === 'station') {
        const s = it.data, parts = it.parts || [s];setStyle(d, 'display', 'flex');
        const key = parts.map(q => `${q.role}|${q.label}|${q.live === true}`).join(',');
        if (d.dataset.key !== key) {d.dataset.key = key;d.innerHTML = stationBadgeHtml(parts);d.querySelectorAll('span').forEach((el, k) => {el.textContent = parts[k].label;});}
        setData(d, 'station', s.role || '');setData(d, 'live', String(s.live));setData(d, 'group', parts.length > 1 ? parts.map(q => q.role).join(',') : '');
      } else {setStyle(d, 'display', 'block');setText(d, it.data.label);setStyle(d, 'borderLeft', `3px solid ${it.data.color}`);}
      setStyle(d, 'left', `${it.x.toFixed(1)}px`);setStyle(d, 'top', `${(it.y + it.dy).toFixed(1)}px`);
      // A lifted label keeps a leader line down to its point (a badge: to where it would sit).
      const lift = Math.round(-it.dy), lead = lift > 0 ? Math.round(it.kind === 'station' ? lift - it.h : lift + it.h * 0.2) : 0;
      d.__gs26Lift = it.dy;setData(d, 'lift', String(lift));
      if (written(d).lead !== lead) {written(d).lead = lead;d.style.setProperty('--gs26-lead', `${lead}px`);}
    }
    // The rocket glyph points along the station's attitude (its nose on screen), whether or not it moves; without
    // one along its last movement on screen (upright when it has not moved).
    if (rAt) {
      let angle = 0;const att = this.replay ? null : this.rocketAttitude;
      if (att) angle = rocketScreenAngle(screen, rocket.position, attitudeNose(att), att.heading, Math.max(5, this.distance * 0.04));
      else if (rocket.movement) {const a = screen(...rocket.movement[0]), b = screen(...rocket.movement[1]);if (a && b && Math.hypot(b[0] - a[0], b[1] - a[1]) > 0.5) angle = deg(Math.atan2(b[0] - a[0], a[1] - b[1]));}
      setStyle(this.rocketEl, 'display', 'block');setStyle(this.rocketEl, 'transform', `translate(${(rAt[0] - 17).toFixed(1)}px,${(rAt[1] - 17 - rLift).toFixed(1)}px) rotate(${angle.toFixed(1)}deg)`);setData(this.rocketEl, 'angle', angle.toFixed(1));setData(this.rocketEl, 'grounded', String(rLift > 0));
    } else setStyle(this.rocketEl, 'display', 'none');
    // The viewer: the dot, and the heading fan turned to the heading as seen from the camera.
    if (uAt) {
      setStyle(this.userEl, 'display', 'block');setStyle(this.userEl, 'transform', `translate(${(uAt[0] - 32).toFixed(1)}px,${(uAt[1] - 32).toFixed(1)}px)`);
      let fan = null;
      if (Number.isFinite(this.heading)) {
        const d = 60, ahead = screen(user[0] + d * Math.sin(rad(this.heading)), user[1], user[2] - d * Math.cos(rad(this.heading)));
        fan = ahead ? deg(Math.atan2(ahead[0] - uAt[0], uAt[1] - ahead[1])) : null;
      }
      setStyle(this.userHeadingEl, 'display', fan == null ? 'none' : '');if (fan != null) setStyle(this.userHeadingEl, 'transform', `rotate(${fan.toFixed(1)}deg)`);
      setData(this.userEl, 'heading', fan == null ? '' : fan.toFixed(1));
      const text = userText;
      if (this.userHeightEl.textContent !== text) {this.userHeightEl.textContent = text;this.userHeightEl.style.display = text ? 'block' : 'none';}
    } else setStyle(this.userEl, 'display', 'none');
  }

  dispose() {
    if (this.disposed) return;this.disposed = true;VIEWS.delete(this);this.pacer?.dispose();this.life?.abort();clearTimeout(this.positionsTimer);
    window.removeEventListener('gs26-map-overlays', this.onOverlays);window.removeEventListener('gs26-map-stations', this.onStations);window.removeEventListener('gs26-flight-track', this.onTrack);window.removeEventListener('gs26-replay-cursor', this.onReplay);
    window.removeEventListener('gs26-map-markers', this.onMarkers);window.removeEventListener('gs26-user-heading', this.onHeading);window.removeEventListener('gs26-rocket-attitude', this.onAttitude);window.removeEventListener('gs26-map-layers', this.onLayers);this.resizeObserver?.disconnect();
    for (const g of [this.trackGroup, this.overlayGroup, this.stationGroup, this.guide, this.dropGroup, this.replayTail]) disposeTree(g);
    flushRetired(this.retired);this.buildings?.dispose();this.terrain?.dispose();this.clipmap?.dispose();this.renderer?.dispose();this.renderer?.forceContextLoss?.();this.host.remove();if (this.container.__gs26Map3d === this) this.container.__gs26Map3d = null;
  }
}

/**
 * "Clear map tile cache" (dashboard_storage.rs): the 3D map's tiles in memory and every view's
 * imagery levels; the persistent store behind them is the 2D map's, cleared with it.
 */
export function clearMap3dCaches() {
  tileCache.clear();
  for (const v of VIEWS) {v.clipmap?.clear();v.invalidate();}
}
if (typeof window !== 'undefined') window.gs26ClearMap3dCaches = clearMap3dCaches;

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
