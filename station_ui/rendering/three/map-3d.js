// The map tab's 3D view: the station's terrain and imagery (terrain.js, the same offline-cached
// sources as the 2D map), the rocket track coloured by flight phase, map overlays (flight plans,
// loss-of-signal predictions, search coverage), the stations and the pad. Phases, overlays and
// stations all come from the station; nothing here derives physics or phases.
//
// Inputs (all optional, any order):
//   view.setTrack(doc, {at_ms})  doc = GET /api/flight_phases or GET /api/recordings/{id}/replay/trajectory
//   view.setTerrain(heightmapDoc, status)   GET /api/terrain/heightmap (+ /api/terrain/status)
//   view.setBuildings(doc), view.setBuildingsEnabled(on)   GET /api/buildings (buildings.js)
//   window.__gs26_map_overlays + 'gs26-map-overlays' event   MapOverlay[] (CONTRACT.md)
//   window.__gs26_pending_stations + 'gs26-map-stations' event   [{role, lat, lon, live}] (gs, rrls, pad)
//   window.__gs26_flight_track + 'gs26-flight-track' event   the same doc as setTrack
//   window.__gs26_user_lat/lon, __gs26_rocket_lat/lon + 'gs26-map-markers' event   the viewer's and the rocket's position
//   window.__gs26_user_heading_deg + 'gs26-user-heading' event   the device heading (compass), degrees from north
// On-map controls match the 2D map's (static/ground_map/): zoom, locate (off -> follow me -> follow me
// heading up -> off; dragging the map ends following) and the compass (reset north, shown when rotated).
// One-finger drag orbits the way MapLibre rotates: dragging right turns the map with the finger.
// Rendering is on demand (no continuous loop) with the pixel ratio capped, for phones and the Pi.
// No attribution or status text is drawn on the map: the station's credits (GET /api/credits) and
// its offline coverage (GET /api/terrain/status) are on the About page.
import * as T from './three.module.js';
import {gpsToLocal, validGps} from './replay-scene.js';
import {loadTerrain, groundOffset, TERRAIN_DEFAULTS} from './terrain.js';
import {BuildingsLayer} from './buildings.js';

export const PHASE_COLORS = Object.freeze({pad: '#94a3b8', boost: '#f97316', coast: '#facc15', apogee: '#ffffff', drogue: '#38bdf8', main: '#22c55e', landed: '#a78bfa', unknown: '#64748b'});
export const PHASE_LABELS = Object.freeze({pad: 'Pad', boost: 'Powered ascent', coast: 'Coast', apogee: 'Apogee', drogue: 'Drogue descent', main: 'Main descent', landed: 'Landed', unknown: 'Unknown'});
export const PHASE_ORDER = Object.freeze(['pad', 'boost', 'coast', 'apogee', 'drogue', 'main', 'landed']);
export const LOS_COLOR = '#f472b6', PLAN_ELLIPSE_COLOR = '#a78bfa', SWATH_COLOR = '#22c55e', UNCOVERED_COLOR = '#ef4444';
export const SEARCHER_COLORS = Object.freeze(['#0ea5e9', '#eab308', '#ec4899', '#14b8a6', '#f97316', '#8b5cf6']);
const VIEWS = new Set();
// The rocket and viewer markers, shared with the 2D map (static/ground_map/03_geometry_and_markers.js
// draws the same path and colours; tests/map-3d.test.mjs checks they stay identical).
export const ROCKET_PATH = 'M12 1.5C14.7 3.7 16 7.2 16 11.2V16.4L18.8 19V22.5L15.2 20.6H8.8L5.2 22.5V19L8 16.4V11.2C8 7.2 9.3 3.7 12 1.5Z';
export const ROCKET_FILL = '#f97316', ROCKET_STROKE = '#0f172a', ROCKET_WINDOW = '#f8fafc';
export const USER_DOT_FILL = '#2563eb', USER_DOT_RING = '#f8fafc', USER_HEADING_FILL = '#3b82f6';
export const GUIDE_COLOR = '#ef4444';
/** One-finger orbit: radians of turn per pixel dragged. */
export const ORBIT_RAD_PER_PX = 0.005;
const STATION_NAMES = Object.freeze({gs: 'GS', rrls: 'RRLS', pad: 'Pad'});

const rad = d => d * Math.PI / 180, deg = r => r * 180 / Math.PI;
export const normalizeDeg = d => ((d % 360) + 360) % 360;
/** The camera's compass bearing (the direction it looks, degrees from north) for an orbit angle. */
export function bearingOfTheta(theta) {return normalizeDeg(deg(theta - Math.PI / 2));}
export function thetaOfBearing(bearing) {return Math.PI / 2 + rad(bearing);}
/**
 * One-finger orbit: dragging right raises the bearing, as MapLibre's rotate does, so the ground
 * under the finger follows it; dragging down tilts the view towards straight down.
 */
export function orbitAngles(theta, phi, dx, dy) {
  return {theta: theta + dx * ORBIT_RAD_PER_PX, phi: Math.max(0.12, Math.min(1.52, phi - dy * ORBIT_RAD_PER_PX))};
}
/** The locate button's next mode: off -> follow -> heading up (when a compass can answer) -> off. */
export function nextFollowMode(mode, compass) {
  if (mode === 'follow') return compass ? 'user-up' : 'idle';
  return mode === 'user-up' ? 'idle' : 'follow';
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
.gs26-map3d-locate i{position:absolute;left:50%;top:50%;width:17px;height:17px;transform:translate(-50%,-50%);border:2px solid currentColor;border-radius:999px;box-sizing:border-box}
.gs26-map3d-locate i::before,.gs26-map3d-locate i::after{content:"";position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);background:currentColor}
.gs26-map3d-locate i::before{width:2px;height:11px}.gs26-map3d-locate i::after{width:11px;height:2px}
.gs26-map3d-locate[data-mode="follow"]{color:#60a5fa}.gs26-map3d-locate[data-mode="follow"] i{background:#60a5fa33}
.gs26-map3d-locate[data-mode="user-up"]{color:#60a5fa}
.gs26-map3d-locate[data-mode="user-up"] i{width:0;height:0;border:0;border-left:8px solid transparent;border-right:8px solid transparent;border-bottom:16px solid currentColor;border-radius:0;background:transparent;transform:translate(-50%,calc(-50% - 1px))}
.gs26-map3d-locate[data-mode="user-up"] i::before,.gs26-map3d-locate[data-mode="user-up"] i::after{display:none}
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
    host.tabIndex = 0;host.setAttribute('role', 'application');host.setAttribute('aria-label', '3D map: terrain, flight track coloured by phase, predictions, stations, the rocket and you. Drag to orbit, two fingers or right-drag to pan, pinch or scroll to zoom.');
    container.append(host);this.host = host;
    try {
      this.renderer = new T.WebGLRenderer({antialias: !opts.lowPower, alpha: false, powerPreference: 'low-power'});
    } catch {this.renderer = null;}
    if (!this.renderer) {host.textContent = '3D needs WebGL, which this device does not provide. The 2D map stays available.';host.dataset.webgl = 'false';return;}
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, opts.maxPixelRatio || 1.5));
    this.renderer.outputColorSpace = T.SRGBColorSpace;
    host.append(this.renderer.domElement);this.renderer.domElement.style.cssText = 'display:block;width:100%;height:100%';
    this.scene = new T.Scene();this.scene.background = new T.Color(0x9ec5e8);this.scene.fog = new T.Fog(0x9ec5e8, 60000, 160000);
    this.scene.add(new T.HemisphereLight(0xffffff, 0x4b5563, 2.2));const sun = new T.DirectionalLight(0xffffff, 1.4);sun.position.set(-3, 5, 2);this.scene.add(sun);
    this.camera = new T.PerspectiveCamera(50, 1, 5, 400000);
    this.world = new T.Group();this.scene.add(this.world);
    this.trackGroup = new T.Group();this.overlayGroup = new T.Group();this.stationGroup = new T.Group();this.world.add(this.trackGroup, this.overlayGroup, this.stationGroup);
    this.buildings = new BuildingsLayer(T, {lowPower: opts.lowPower, enabled: this.buildingsEnabled});this.world.add(this.buildings.group);
    this.labelLayer = document.createElement('div');this.labelLayer.style.cssText = 'position:absolute;inset:0;pointer-events:none;font:12px/1.2 system-ui;color:#f8fafc;overflow:hidden';host.append(this.labelLayer);
    // The viewer and the rocket: DOM markers drawn like the 2D map's, placed at each render.
    this.userEl = document.createElement('div');this.userEl.className = 'gs26-map3d-marker gs26-map3d-user';this.userEl.innerHTML = userSvg();this.userEl.style.display = 'none';
    this.userHeadingEl = this.userEl.querySelector('.gs26-map3d-user-heading');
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
    this.resizeObserver = typeof ResizeObserver === 'function' ? new ResizeObserver(() => this.invalidate()) : null;this.resizeObserver?.observe(host);
    if (Array.isArray(window.__gs26_map_overlays)) this.overlays = window.__gs26_map_overlays.slice(0, MAX_OVERLAYS);
    if (Array.isArray(window.__gs26_pending_stations)) this.stations = window.__gs26_pending_stations;
    if (window.__gs26_flight_track) this.doc = window.__gs26_flight_track;
    if (window.__gs26_map3d_buildings) this.buildingsDoc = window.__gs26_map3d_buildings;
    host.dataset.webgl = 'true';VIEWS.add(this);this.rebuild();
  }

  // ---- inputs
  setTrack(doc, {at_ms} = {}) {this.doc = doc && typeof doc === 'object' ? doc : null;this.atMs = at_ms;this.rebuild();}
  setOverlays(list) {this.overlays = Array.isArray(list) ? list.slice(0, MAX_OVERLAYS) : [];this.rebuildOverlays();this.renderLegend();this.invalidate();}
  setStations(list) {this.stations = Array.isArray(list) ? list : [];this.rebuildStations();this.invalidate();}
  setTerrain(heightmap, status) {this.heightmap = heightmap || null;if (status !== undefined) this.status = status;this.terrainKey = '';this.rebuild();}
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
    // About a metre; the live rocket matters only while there is no track to draw it from.
    const same = (a, b) => (!a && !b) || (a && b && Math.abs(a[0] - b[0]) < 1e-5 && Math.abs(a[1] - b[1]) < 1e-5);
    const changed = !same(user, this.user) || (!this.trackRocket && !same(rocket, this.liveRocket));
    if (changed || !same(user, this.user)) this.user = user;
    if (!same(rocket, this.liveRocket)) this.liveRocket = rocket;
    const flag = user ? 'true' : 'false';
    if (this.host && this.host.dataset.user !== flag) this.host.dataset.user = flag;
    return changed;
  }
  /** Telemetry moves the markers many times a second: redraw at most every 250 ms, and only for a visible change. */
  setPositions() {
    if (!this.readPositions() || this.positionsTimer) return;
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
  zoomBy(f) {this.distance = Math.max(80, Math.min(250000, this.distance * f));this.invalidate();}

  rebuildBuildings() {
    if (!this.renderer || !this.buildings) return;
    const stats = this.buildings.setData(this.origin ? this.buildingsDoc : null, (lat, lon) => this.local(lat, lon, this.origin[2]), (x, z) => this.heightAt(x, z));
    this.host.dataset.buildingTiles = String(stats.tiles);this.host.dataset.buildings = String(stats.buildings);
  }

  /** The scene origin: the track's first fix (the pad), else the configured fallback. */
  pickOrigin() {
    const first = (this.doc?.points || []).find(p => validGps([p.latitude, p.longitude, p.altitude_m]));
    if (first) return [first.latitude, first.longitude, first.altitude_m];
    const f = this.fallbackOrigin;
    if (Array.isArray(f) && Number.isFinite(f[0]) && Number.isFinite(f[1])) return [f[0], f[1], Number.isFinite(f[2]) ? f[2] : (this.heightmap?.min_m ?? 0)];
    return null;
  }

  async rebuild() {
    if (!this.renderer) return;
    const origin = this.pickOrigin();
    const moved = !this.origin || !origin || Math.hypot(...(gpsToLocal([origin[0], origin[1], this.origin[2]], this.origin) || [1e9, 0, 0]).filter((_, i) => i !== 1)) > 1500;
    if (origin && (moved || !this.terrain)) {this.origin = origin;this.terrainKey = '';this.resetCamera = true;}
    const key = this.origin ? `${this.origin.join(',')}:${this.heightmap ? (this.heightmap.available ? this.heightmap.lat_deg + ',' + this.heightmap.lon_deg : 'none') : 'pending'}` : '';
    if (this.origin && key !== this.terrainKey) {
      this.terrainKey = key;
      const generation = (this.generation = (this.generation || 0) + 1);
      const hm = this.heightmap?.available ? this.heightmap : null;
      const terrain = await loadTerrain(T, this.origin, {
        extent_m: this.opts.extent_m || TERRAIN_DEFAULTS.extent_m,
        // The heightmap comes from the app (it holds the station credentials); imagery uses the
        // 2D map's own tile source and caches (static/ground_map/06_controls_and_sources.js gs26FetchMapTileBitmap).
        bundle: {heightmap: hm, tiles: this.opts.tiles || null},
        fetchTile: this.opts.fetchTile || (typeof window.gs26FetchMapTileBitmap === 'function' ? (z, x, y) => window.gs26FetchMapTileBitmap(z, x, y) : null),
        fetchImage: this.opts.fetchImage,
        maxTextureSize: Math.min(this.opts.maxTextureSize || (this.opts.lowPower ? 1024 : 2048), this.renderer.capabilities.maxTextureSize || 2048),
        maxTriangles: this.opts.lowPower ? 30000 : 60000,
        maxImageryZoom: this.opts.maxImageryZoom || 17,
        onUpdate: () => this.invalidate(),
      });
      if (generation !== this.generation) {terrain.dispose();return;}
      if (this.terrain) {this.world.remove(this.terrain.group);this.terrain.dispose();}
      this.terrain = terrain;if (terrain.group) this.world.add(terrain.group);
      this.host.dataset.terrainSource = terrain.source;
      // Buildings stand on this terrain: rebuild them on it.
      this.rebuildBuildings();
      terrain.ready.then(() => {this.host.dataset.imageryReady = 'true';this.invalidate();});
    }
    this.rebuildTrack();this.rebuildOverlays();this.rebuildStations();this.rebuildGuide();this.renderLegend();this.renderStatus();
    if (this.resetCamera) {this.fitCamera();this.resetCamera = false;}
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
    const l = this.local(this.liveRocket[0], this.liveRocket[1], this.origin[2]);
    return l ? {position: [l[0], this.heightAt(l[0], l[2]) + 2, l[2]], movement: null} : null;
  }
  userPosition() {
    if (!this.user || !this.origin) return null;
    const l = this.local(this.user[0], this.user[1], this.origin[2]);
    return l ? [l[0], this.heightAt(l[0], l[2]) + 1.5, l[2]] : null;
  }
  /** The red line from the viewer to the rocket, as on the 2D map. */
  rebuildGuide() {
    if (!this.renderer) return;
    if (this.guide) {this.world.remove(this.guide);disposeTree(this.guide);this.guide = null;}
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
      const mast = new T.Mesh(new T.CylinderGeometry(3, 5, 30, 8), new T.MeshLambertMaterial({color: s.live ? 0x0f766e : 0x64748b}));mast.position.set(l[0], y + 15, l[2]);mast.name = 'station-' + (s.role || 'station');this.stationGroup.add(mast);
      this.stationLabelData.push({position: new T.Vector3(l[0], y + 42, l[2]), label: STATION_NAMES[s.role] || String(s.role || 'Station').toUpperCase(), live: s.live === true, role: s.role});
    }
    this.markers = saved;
  }

  renderLegend() {
    if (!this.legend) return;
    const rows = legendEntries(this.doc, this.overlays, this.atMs);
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
  }

  // ---- interaction (orbit / pan / zoom, mouse, touch, keyboard)
  controls() {
    const el = this.host, pointers = new Map();let last = null, pinch = null;
    const orbit = (dx, dy) => {const a = orbitAngles(this.theta, this.phi, dx, dy);this.theta = a.theta;this.phi = a.phi;this.northAnim = null;};
    // Dragging the map ends following (zoom keeps it), as on the 2D map.
    const release = () => {if (this.follow !== 'idle') this.setFollowMode('idle');};
    const pan = (dx, dy) => {
      const s = this.distance * 0.0015, right = new T.Vector3(Math.cos(this.theta + Math.PI / 2), 0, Math.sin(this.theta + Math.PI / 2)), fwd = new T.Vector3(Math.cos(this.theta), 0, Math.sin(this.theta));
      this.target.addScaledVector(right, -dx * s).addScaledVector(fwd, dy * s);
    };
    const zoom = f => {this.distance = Math.max(80, Math.min(250000, this.distance * f));};
    el.addEventListener('pointerdown', e => {el.setPointerCapture?.(e.pointerId);pointers.set(e.pointerId, [e.clientX, e.clientY]);last = {x: e.clientX, y: e.clientY, pan: e.button === 2 || e.shiftKey};});
    el.addEventListener('pointermove', e => {
      if (!pointers.has(e.pointerId)) return;
      const prev = pointers.get(e.pointerId);pointers.set(e.pointerId, [e.clientX, e.clientY]);
      if (pointers.size >= 2) {
        const [a, b] = [...pointers.values()], d = Math.hypot(a[0] - b[0], a[1] - b[1]), mid = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
        if (pinch) {zoom(pinch.d / Math.max(1, d));if (this.follow === 'idle') pan(mid[0] - pinch.mid[0], mid[1] - pinch.mid[1]);}
        pinch = {d, mid};
      } else if (last) {
        const dx = e.clientX - prev[0], dy = e.clientY - prev[1];
        if (dx || dy) {release();last.pan ? pan(dx, dy) : orbit(dx, dy);}
      }
      this.invalidate();
    });
    const up = e => {pointers.delete(e.pointerId);if (pointers.size < 2) pinch = null;if (!pointers.size) last = null;};
    el.addEventListener('pointerup', up);el.addEventListener('pointercancel', up);
    el.addEventListener('contextmenu', e => e.preventDefault());
    el.addEventListener('wheel', e => {e.preventDefault();zoom(Math.exp(e.deltaY * 0.0012));this.invalidate();}, {passive: false});
    el.addEventListener('keydown', e => {
      const k = e.key, step = 30;
      if (k === 'ArrowLeft') {release();orbit(-step, 0);} else if (k === 'ArrowRight') {release();orbit(step, 0);} else if (k === 'ArrowUp') orbit(0, -step); else if (k === 'ArrowDown') orbit(0, step);
      else if (k === '+' || k === '=') zoom(0.8); else if (k === '-') zoom(1.25); else if (k === 'r' || k === 'R') this.fitCamera(); else return;
      e.preventDefault();this.invalidate();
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
    this.locateButton = button('gs26-map3d-locate', 'Center On Me', '<i aria-hidden="true"></i>', () => this.onLocate());group(this.locateButton);
    this.northButton = button('gs26-map3d-north', 'Reset North Up', '<i aria-hidden="true"></i>', () => this.onNorth());this.northGroup = group(this.northButton);
    this.host.append(bar);this.controlBar = bar;this.updateControls();
  }
  updateControls() {
    if (!this.locateButton) return;
    // Written only on change: an idle map makes no DOM changes.
    const b = this.bearing, rotated = Math.abs(((b + 540) % 360) - 180) >= 1, key = `${this.follow}|${rotated ? Math.round(b) : 0}`;
    if (key === this.controlsKey) return;
    this.controlsKey = key;
    const label = this.follow === 'user-up' ? 'User Up Enabled' : this.follow === 'follow' ? 'Auto Center Enabled' : 'Center On Me';
    this.locateButton.dataset.mode = this.follow;this.locateButton.title = label;this.locateButton.setAttribute('aria-label', label);
    this.host.dataset.follow = this.follow;
    this.northGroup.hidden = !rotated;this.northButton.firstChild.style.transform = `rotate(${-Math.round(b)}deg)`;
  }

  invalidate() {if (!this.renderer || this.frame) return;this.frame = requestAnimationFrame(() => {this.frame = null;this.render();});}

  render() {
    if (!this.renderer || this.disposed) return;
    const w = this.host.clientWidth || 1, h = this.host.clientHeight || 1;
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
    const c = Math.cos(this.phi), s = Math.sin(this.phi);
    this.camera.position.set(this.target.x + this.distance * s * Math.cos(this.theta), this.target.y + this.distance * c, this.target.z + this.distance * s * Math.sin(this.theta));
    // Never under the terrain.
    const ground = this.heightAt(this.camera.position.x, this.camera.position.z) + 20;if (this.camera.position.y < ground) this.camera.position.y = ground;
    this.camera.lookAt(this.target);
    // Buildings near the view centre (a few tiles built per frame until done).
    const pending = this.buildings?.update(this.target, this.distance);
    if (this.host.dataset) this.host.dataset.buildingsShown = String(this.buildings?.group.visible ? this.buildings.stats.shown : 0);
    this.renderer.render(this.scene, this.camera);
    this.renderLabels(w, h);
    this.host.dataset.rendered = String((Number(this.host.dataset.rendered) || 0) + 1);
    if (pending || again) this.invalidate();
  }

  renderLabels(w, h) {
    const all = [...(this.markers || []), ...(this.overlayMarkers || []), ...(this.stationMarkers || [])].slice(0, MAX_LABELS);
    while (this.labels.length < all.length) {const d = document.createElement('div');d.style.cssText = 'position:absolute;transform:translate(-50%,-120%);padding:1px 5px;border-radius:5px;background:#0f172acc;white-space:nowrap;font-size:11px';this.labelLayer.append(d);this.labels.push(d);}
    this.labels.forEach((d, i) => {
      const m = all[i];if (!m) {d.style.display = 'none';return;}
      const p = m.position.clone().project(this.camera);
      if (p.z > 1 || Math.abs(p.x) > 1.1 || Math.abs(p.y) > 1.1) {d.style.display = 'none';return;}
      d.style.display = 'block';d.textContent = m.label;d.style.borderLeft = `3px solid ${m.color}`;
      d.style.left = `${(p.x + 1) / 2 * w}px`;d.style.top = `${(1 - p.y) / 2 * h}px`;
    });
    const screen = v => {const p = (v.isVector3 ? v.clone() : new T.Vector3(v[0], v[1], v[2])).project(this.camera);return p.z > 1 || Math.abs(p.x) > 1.2 || Math.abs(p.y) > 1.2 ? null : [(p.x + 1) / 2 * w, (1 - p.y) / 2 * h];};
    const stations = this.stationLabelData || [];
    while (this.stationLabels.length < stations.length) {const d = document.createElement('div');d.className = 'gs26-map3d-station';this.labelLayer.insertBefore(d, this.userEl);this.stationLabels.push(d);}
    this.stationLabels.forEach((d, i) => {
      const s = stations[i], at = s && screen(s.position);if (!at) {d.style.display = 'none';return;}
      d.style.display = 'block';d.textContent = s.label;d.dataset.station = s.role || '';d.dataset.live = String(s.live);
      d.style.background = s.live ? '#0f766e' : 'rgba(15,23,42,0.88)';d.style.border = s.live ? '2px solid #f8fafc' : '2px dashed #fbbf24';
      d.style.left = `${at[0]}px`;d.style.top = `${at[1]}px`;
    });
    // The rocket glyph points along its last movement on screen (upright when it has not moved).
    const rocket = this.rocketPosition(), rAt = rocket && screen(rocket.position);
    if (rAt) {
      let angle = 0;
      if (rocket.movement) {const a = screen(rocket.movement[0]), b = screen(rocket.movement[1]);if (a && b && Math.hypot(b[0] - a[0], b[1] - a[1]) > 0.5) angle = deg(Math.atan2(b[0] - a[0], a[1] - b[1]));}
      this.rocketEl.style.display = 'block';this.rocketEl.style.transform = `translate(${rAt[0] - 17}px,${rAt[1] - 17}px) rotate(${angle.toFixed(1)}deg)`;this.rocketEl.dataset.angle = angle.toFixed(1);
    } else this.rocketEl.style.display = 'none';
    // The viewer: the dot, and the heading fan turned to the heading as seen from the camera.
    const user = this.userPosition(), uAt = user && screen(user);
    if (uAt) {
      this.userEl.style.display = 'block';this.userEl.style.transform = `translate(${uAt[0] - 32}px,${uAt[1] - 32}px)`;
      let fan = null;
      if (Number.isFinite(this.heading)) {
        const d = 60, ahead = screen([user[0] + d * Math.sin(rad(this.heading)), user[1], user[2] - d * Math.cos(rad(this.heading))]);
        fan = ahead ? deg(Math.atan2(ahead[0] - uAt[0], uAt[1] - ahead[1])) : null;
      }
      this.userHeadingEl.style.display = fan == null ? 'none' : '';if (fan != null) this.userHeadingEl.style.transform = `rotate(${fan.toFixed(1)}deg)`;
      this.userEl.dataset.heading = fan == null ? '' : fan.toFixed(1);
    } else this.userEl.style.display = 'none';
  }

  dispose() {
    if (this.disposed) return;
    this.disposed = true;VIEWS.delete(this);if (this.frame) cancelAnimationFrame(this.frame);clearTimeout(this.positionsTimer);
    window.removeEventListener('gs26-map-overlays', this.onOverlays);window.removeEventListener('gs26-map-stations', this.onStations);window.removeEventListener('gs26-flight-track', this.onTrack);
    window.removeEventListener('gs26-map-markers', this.onMarkers);window.removeEventListener('gs26-user-heading', this.onHeading);
    this.resizeObserver?.disconnect();
    for (const g of [this.trackGroup, this.overlayGroup, this.stationGroup, this.guide]) disposeTree(g);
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
    unmountMap3d(container);container.dataset.mapView = '2d';container.style.display = 'none';
    if (map2d) map2d.style.visibility = '';
    window.setGroundMapCovered?.(false);
    return null;
  }
  container.style.display = 'block';container.dataset.mapView = '3d';
  const view = mountMap3d(container, opts);
  if (!view?.renderer) {container.dataset.mapView = '3d-unavailable';return view;}
  if (map2d) map2d.style.visibility = 'hidden';
  // The 2D map under the 3D view stops redrawing until it shows again.
  window.setGroundMapCovered?.(!!map2d);
  return view;
}
