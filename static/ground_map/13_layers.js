// ---------------------------------------------------------------------------
// Map layers: what the map's Layers sheet (src/telemetry_dashboard/map/map_layers.rs)
// shows or hides. The app hands this device's choices over as
// window.__gs26_map_layers = {id: false, ...} (the hidden ids only) with a
// "gs26-map-layers" event; the 2D map (here) and the 3D view
// (station_ui/rendering/three/map-3d.js) both draw only what is shown.
// Hiding a layer stops only its drawing: positions, tracks and overlays keep
// arriving, are kept and published as before (the 3D view, the cards, the
// recording and the search tracking read them), and a hidden layer that
// changes asks the map for no frame.
//
// Layer ids are stable (the app stores each as gs26_map_layer_v1.<id>):
//   rocket, me (the viewer), guide (the line from the viewer to the rocket),
//   station.<role> (one per station role on the map), actual_path (the flight's
//   real track), flight_plan (the planned trajectory of the station's flight
//   plan), predicted_path (the predictor's path), landing_area, searched_area,
//   searchers (search teams' tracks), sim_track (a simulated GPS track),
//   signal_loss (a loss-of-signal prediction) and overlay.<kind> for any other
//   overlay kind.
// An overlay, or one of its tracks, areas or markers, can name its layer itself
// (a `layer` field, or an id or provider equal to a stable id such as
// "landing_area" or "searched_area"); a MapLibre layer added by another feature
// follows the toggle whose id it carries (`<id>` or `<id>-...`, or metadata
// "gs26:layer"). So a feature added later lands under its toggle unchanged here.
// ---------------------------------------------------------------------------
const MAP_LAYER_STABLE_IDS = ["rocket", "me", "guide", "actual_path", "flight_plan", "predicted_path", "landing_area", "searched_area", "searchers", "sim_track", "signal_loss"];
/** The MapLibre layers that draw only one layer id (the rest are filtered per feature). */
const MAP_LAYER_STYLE_LAYERS = {
    [ROCKET_LAYER_ID]: "rocket", [ROCKET_LAYER_ID + "-course"]: "rocket",
    [USER_LAYER_ID]: "me", [USER_HEADING_LAYER_ID]: "me",
    [GUIDE_LAYER_ID]: "guide", [GUIDE_HALO_LAYER_ID]: "guide",
    [SIM_TRACK_LAYER_ID]: "sim_track", [SIM_TRACK_HEAD_LAYER_ID]: "sim_track",
    [FLIGHT_TRACK_LAYER_ID]: "actual_path", [FLIGHT_TRACK_MARKER_LAYER_ID]: "actual_path",
};

function cleanMapLayerId(value) {
    if (typeof value !== "string") return "";
    const id = value.trim();
    return id.length <= 64 && /^[A-Za-z0-9_.:-]+$/.test(id) ? id : "";
}

function mapLayerChoices() {
    const choices = window.__gs26_map_layers;
    return choices && typeof choices === "object" ? choices : {};
}

/** Whether layer `id` is drawn (everything is, unless this device hid it). */
function mapLayerShown(id) {
    return mapLayerChoices()[id] !== false;
}

/** The hidden ids, sorted: part of every draw key, so a toggle redraws once and nothing else does. */
function mapLayersKey() {
    const choices = mapLayerChoices();
    return Object.keys(choices).filter(id => choices[id] === false).sort().join(",");
}

function mapLayerVisibility(id) {
    return mapLayerShown(id) ? "visible" : "none";
}

/** The layer id of one overlay element (`part`: "track", "area" or "marker"). */
function mapOverlayLayerId(overlay, part, element) {
    const o = overlay && typeof overlay === "object" ? overlay : {};
    const e = element && typeof element === "object" ? element : {};
    const named = cleanMapLayerId(e.layer) || cleanMapLayerId(o.layer);
    if (named) return named;
    for (const name of [o.id, o.provider]) if (MAP_LAYER_STABLE_IDS.includes(name)) return name;
    const kind = e.kind;
    // A loss-of-signal prediction: its landing point and ellipse are the landing area, the rest its own layer.
    if (o.kind === "los_prediction") {
        return (part === "area" && kind === "landing_ellipse") || (part === "marker" && kind === "landing") ? "landing_area" : "signal_loss";
    }
    if (MAP_LAYER_STABLE_IDS.includes(e.id)) return e.id;
    const search = o.kind === "search_coverage";
    if (part === "area") {
        if (kind === "landing_ellipse" || kind === "landing_area" || kind === "landing_zone") return "landing_area";
        if (search || kind === "search_swath" || kind === "uncovered" || kind === "searched_area") return "searched_area";
    } else if (part === "marker") {
        if (kind === "landing") return "landing_area";
    } else if (part === "track" && (search || e.style === "search" || e.style === "local")) {
        return "searchers";
    }
    if (o.kind === "flight_plan") return "flight_plan";
    if (o.kind === "predicted_path" || o.kind === "prediction") return "predicted_path";
    return "overlay." + (cleanMapLayerId(o.kind) || "other");
}

/** What the overlay source draws now: which of its parts are shown, and the stations shown. */
function shownOverlaySourceParts() {
    return {
        rocket: mapLayerShown("rocket"), me: mapLayerShown("me"), guide: mapLayerShown("guide"),
        simTrack: mapLayerShown("sim_track"),
        stations: stationMarkers.filter(station => mapLayerShown("station." + station.role)),
    };
}

/** The layer id a MapLibre style layer belongs to, or "" for one no toggle owns. */
function styleLayerMapLayerId(layer) {
    if (!layer || typeof layer.id !== "string") return "";
    if (Object.prototype.hasOwnProperty.call(MAP_LAYER_STYLE_LAYERS, layer.id)) return MAP_LAYER_STYLE_LAYERS[layer.id];
    const tagged = layer.metadata && cleanMapLayerId(layer.metadata["gs26:layer"]);
    if (tagged) return tagged;
    const head = layer.id.split(/[-:]/)[0];
    return MAP_LAYER_STABLE_IDS.includes(head) ? head : "";
}

/** Shows or hides whole MapLibre layers; a layer already in that state is left alone. */
function applyGroundMapLayerStyles() {
    if (!groundMap || !mapReady || typeof groundMap.getStyle !== "function") return;
    try {
        for (const layer of (groundMap.getStyle() || {}).layers || []) {
            const id = styleLayerMapLayerId(layer);
            if (!id) continue;
            const want = mapLayerVisibility(id);
            const now = groundMap.getLayoutProperty(layer.id, "visibility") || "visible";
            if (now !== want) groundMap.setLayoutProperty(layer.id, "visibility", want);
        }
    } catch (error) {
        reportMapRuntimeError("map layers apply failed", error);
    }
}

/** A new choice from the app: redraw what changed (the draw keys carry the hidden ids). */
function applyGroundMapLayers() {
    applyGroundMapLayerStyles();
    if (usingRasterFallback()) renderRasterFallbackMap();
    if (!mapRuntimeActive) return;
    scheduleOverlaySourceSync();
    syncMapOverlaysNow();
}

/** The layers the map has something to draw for now, [{id, label}] (the sheet lists them). */
function groundMapLayerKinds() {
    const out = new Map();
    const add = (id, label) => {
        if (id && !out.has(id)) out.set(id, label || "");
    };
    const user = currentUserAnchorLatLng();
    if (Array.isArray(lastRocketLatLng)) add("rocket");
    if (Array.isArray(user)) add("me");
    if (Array.isArray(lastRocketLatLng) && Array.isArray(user)) add("guide");
    for (const station of stationMarkers) add("station." + station.role, STATION_LABELS[station.role]);
    if (simTrack.length > 0) add("sim_track");
    if (flightTrackDoc && Array.isArray(flightTrackDoc.points) && flightTrackDoc.points.length > 0) add("actual_path");
    for (const overlay of mergedMapOverlays()) {
        for (const [part, list] of [["track", overlay.tracks], ["area", overlay.areas], ["marker", overlay.markers]]) {
            for (const element of list) add(mapOverlayLayerId(overlay, part, element), overlay.label);
        }
    }
    return [...out].map(([id, label]) => ({id, label}));
}

/** For tests and diagnostics: what the 2D map draws per layer id now. */
function groundMapLayerState() {
    const styles = {};
    try {
        for (const layer of (groundMap && mapReady ? groundMap.getStyle().layers : []) || []) {
            const id = styleLayerMapLayerId(layer);
            if (id) styles[layer.id] = groundMap.getLayoutProperty(layer.id, "visibility") || "visible";
        }
    } catch (e) {
    }
    const shown = shownOverlaySourceParts();
    return {hidden: mapLayersKey(), styles, stations: shown.stations.map(station => station.role)};
}

try {
    window.addEventListener("gs26-map-layers", safeMapCallback("map layers", applyGroundMapLayers));
    // The station's vehicle attitude turns the rocket glyph (rocketDisplayHeadingDeg).
    window.addEventListener("gs26-rocket-attitude", safeMapCallback("rocket attitude", scheduleOverlaySourceSync));
} catch (e) {
}
window.gs26MapLayerShown = mapLayerShown;
window.gs26MapOverlayLayer = mapOverlayLayerId;
window.gs26MapLayerKinds = groundMapLayerKinds;
window.gs26MapLayerState = groundMapLayerState;
