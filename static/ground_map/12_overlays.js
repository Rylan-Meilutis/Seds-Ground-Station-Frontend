function mapOverlayText(value, fallback) {
    if (typeof value !== "string") return fallback;
    const text = value.trim().slice(0, 120);
    return text || fallback;
}

function mapOverlayLatLng(lat, lon) {
    const la = Number(lat);
    const lo = Number(lon);
    return isUsableLatLng(la, lo) ? [la, lo] : null;
}

function normalizeMapOverlayPoint(entry) {
    if (!Array.isArray(entry)) return null;
    const point = mapOverlayLatLng(entry[0], entry[1]);
    if (!point) return null;
    const alt = entry.length > 2 && entry[2] !== null && entry[2] !== undefined ? Number(entry[2]) : NaN;
    return [point[0], point[1], Number.isFinite(alt) ? alt : null];
}

/// One MapOverlay as the contract defines it, with invalid parts dropped.
function normalizeMapOverlay(raw) {
    if (!raw || typeof raw !== "object") return null;
    const id = mapOverlayText(raw.id, "");
    if (!id) return null;
    const kind = mapOverlayText(raw.kind, "overlay");
    const overlay = {
        id, kind,
        label: mapOverlayText(raw.label, ""),
        predicted: raw.predicted === true,
        tracks: [], markers: [], areas: [],
    };
    // The layer an overlay or element names itself (13_layers.js), kept only when it is one.
    const withLayer = (out, source) => {
        const layer = cleanMapLayerId(source.layer);
        if (layer) out.layer = layer;
        return out;
    };
    withLayer(overlay, raw);
    let budget = MAP_OVERLAY_MAX_POINTS;
    for (const track of Array.isArray(raw.tracks) ? raw.tracks.slice(0, MAP_OVERLAY_MAX_TRACKS) : []) {
        if (!track || typeof track !== "object") continue;
        const points = [];
        for (const entry of Array.isArray(track.points) ? track.points : []) {
            if (budget <= 0) break;
            const point = normalizeMapOverlayPoint(entry);
            if (point) { points.push(point); budget -= 1; }
        }
        if (points.length === 0) continue;
        overlay.tracks.push(withLayer({
            id: mapOverlayText(track.id, `track${overlay.tracks.length}`),
            phase: mapOverlayText(track.phase, "unknown"),
            label: mapOverlayText(track.label, ""),
            style: mapOverlayText(track.style, overlay.predicted ? "predicted" : "actual"),
            points,
        }, track));
    }
    for (const marker of Array.isArray(raw.markers) ? raw.markers.slice(0, MAP_OVERLAY_MAX_MARKERS) : []) {
        if (!marker || typeof marker !== "object") continue;
        const point = mapOverlayLatLng(marker.lat_deg, marker.lon_deg);
        if (!point) continue;
        const alt = Number(marker.alt_msl_m);
        overlay.markers.push(withLayer({
            id: mapOverlayText(marker.id, `marker${overlay.markers.length}`),
            kind: mapOverlayText(marker.kind, "event"),
            label: mapOverlayText(marker.label, ""),
            lat_deg: point[0], lon_deg: point[1],
            alt_msl_m: marker.alt_msl_m !== null && Number.isFinite(alt) ? alt : null,
        }, marker));
    }
    for (const area of Array.isArray(raw.areas) ? raw.areas.slice(0, MAP_OVERLAY_MAX_AREAS) : []) {
        if (!area || typeof area !== "object") continue;
        const ring = [];
        for (const entry of Array.isArray(area.polygon) ? area.polygon.slice(0, MAP_OVERLAY_MAX_RING) : []) {
            const point = Array.isArray(entry) ? mapOverlayLatLng(entry[0], entry[1]) : null;
            if (point) ring.push(point);
        }
        // A closed ring per the contract: drop a repeated first point.
        if (ring.length > 1 && ring[0][0] === ring[ring.length - 1][0] && ring[0][1] === ring[ring.length - 1][1]) ring.pop();
        if (ring.length < 3) continue;
        const normalized = withLayer({
            id: mapOverlayText(area.id, `area${overlay.areas.length}`),
            kind: mapOverlayText(area.kind, "area"),
            label: mapOverlayText(area.label, ""),
            polygon: ring,
        }, area);
        // The station's own colour for an area (the searched area: one per user).
        if (typeof area.color === "string" && /^#[0-9a-fA-F]{6}$/.test(area.color)) normalized.color = area.color;
        overlay.areas.push(normalized);
    }
    return overlay;
}

function normalizeMapOverlays(list, provider = "") {
    const out = [];
    for (const raw of Array.isArray(list) ? list : []) {
        const overlay = normalizeMapOverlay(raw);
        // Who sent it, and the layer it names (13_layers.js mapOverlayLayerId).
        if (overlay && provider) overlay.provider = provider;
        if (overlay && !out.some(existing => existing.id === overlay.id)) out.push(overlay);
        if (out.length >= MAP_OVERLAY_MAX_OVERLAYS) break;
    }
    return out;
}

/// A landing area's kind (its ellipse, zone or area): drawn in the landing colours.
function mapOverlayIsLanding(kind) {
    return kind === "landing_ellipse" || kind === "landing_area" || kind === "landing_zone";
}

/// Colour, opacity and dash of one overlay element, from the shared palette.
function mapOverlayElementStyle(overlay, part, element, index) {
    const los = overlay.kind === "los_prediction";
    const search = overlay.kind === "search_coverage";
    if (part === "track") {
        if (los) return {color: MAP_OVERLAY_LOS_COLOR, opacity: 0.9, dashed: true, width: 3};
        if (search || element.style === "search") {
            return {color: MAP_OVERLAY_SEARCHER_COLORS[index % MAP_OVERLAY_SEARCHER_COLORS.length], opacity: 0.95, dashed: false, width: 3};
        }
        const color = MAP_OVERLAY_PHASE_COLORS[element.phase] || MAP_OVERLAY_PHASE_COLORS.unknown;
        const predicted = element.style === "predicted" || overlay.predicted;
        return {color, opacity: predicted ? 0.55 : 0.95, dashed: predicted, width: predicted ? 3 : 4};
    }
    if (part === "area") {
        if (element.kind === "search_swath") return {color: MAP_OVERLAY_SEARCH_COVERED_COLOR, fillOpacity: 0.30, opacity: 0.9, dashed: false};
        // Shared searched area: each user's colour, filled without an outline
        // (an outline would trace the rings' zero-width hole bridges).
        if (element.kind === "searched_area") return {color: element.color || MAP_OVERLAY_SEARCH_COVERED_COLOR, fillOpacity: 0.32, opacity: 0, dashed: false};
        if (element.kind === "uncovered") return {color: MAP_OVERLAY_SEARCH_UNCOVERED_COLOR, fillOpacity: 0.25, opacity: 0.9, dashed: false};
        if (los) return {color: MAP_OVERLAY_LOS_COLOR, fillOpacity: 0.15, opacity: 0.9, dashed: true};
        if (mapOverlayIsLanding(element.kind)) {
            return {color: MAP_OVERLAY_LANDING_COLOR, fillColor: MAP_OVERLAY_LANDING_FILL, casing: MAP_OVERLAY_LANDING_CASING, fillOpacity: 0.22, opacity: 1, dashed: true};
        }
        return {color: MAP_OVERLAY_PLAN_AREA_COLOR, fillOpacity: 0.12, opacity: 0.9, dashed: overlay.predicted || element.kind === "landing_ellipse"};
    }
    // Markers.
    if (element.kind === "apogee") return {color: "#111827", fill: MAP_OVERLAY_PHASE_COLORS.apogee, fillOpacity: 1, radius: 6, strokeWidth: 2};
    if (los) {
        if (element.kind === "predicted_position") return {color: MAP_OVERLAY_LOS_COLOR, fill: MAP_OVERLAY_LOS_COLOR, fillOpacity: 0, radius: 9, strokeWidth: 3};
        if (element.kind === "last_fix") return {color: "#111827", fill: MAP_OVERLAY_LOS_COLOR, fillOpacity: 1, radius: 5, strokeWidth: 2};
        return {color: "#111827", fill: MAP_OVERLAY_LOS_COLOR, fillOpacity: 0.85, radius: 7, strokeWidth: 2};
    }
    if (element.kind === "landing") return {color: MAP_OVERLAY_LANDING_CASING, fill: MAP_OVERLAY_LANDING_COLOR, fillOpacity: 1, radius: 7, strokeWidth: 2.5};
    if (element.kind === "predicted_position") return {color: MAP_OVERLAY_PLAN_AREA_COLOR, fill: MAP_OVERLAY_PLAN_AREA_COLOR, fillOpacity: 0, radius: 8, strokeWidth: 3};
    return {color: "#111827", fill: "#cbd5e1", fillOpacity: 0.9, radius: 5, strokeWidth: 2};
}

/// The text shown beside an element: its own label, else the overlay's.
function mapOverlayElementLabel(overlay, element) {
    const own = element.label || "";
    if (overlay.kind === "los_prediction" && overlay.label && own && !own.includes(overlay.label) && element.kind !== "last_fix") {
        return `${overlay.label} · ${own}`;
    }
    return own || overlay.label || "";
}

/// Where an area's label goes: its northernmost vertex, clear of the
/// marker that usually sits at its centre.
function mapOverlayAreaLabelPoint(ring) {
    let top = ring[0];
    for (const point of ring) if (point[0] > top[0]) top = point;
    return [top[0], top[1]];
}

/// GeoJSON for the 2D map plus the labels to place: only the elements whose layer is shown
/// (13_layers.js mapOverlayLayerId); the hidden ones are not drawn, nor labelled.
function mapOverlayFeatureCollection(overlays) {
    const features = [];
    const labels = [];
    for (const overlay of Array.isArray(overlays) ? overlays : []) {
        const shown = (part, element) => mapLayerShown(mapOverlayLayerId(overlay, part, element));
        overlay.areas.forEach((area, index) => {
            if (!shown("area", area)) return;
            const style = mapOverlayElementStyle(overlay, "area", area, index);
            const ring = area.polygon.map(point => [point[1], point[0]]);
            ring.push(ring[0]);
            features.push({
                type: "Feature",
                geometry: {type: "Polygon", coordinates: [ring]},
                properties: {role: MAP_OVERLAY_ROLE_AREA, overlay: overlay.id, id: area.id, kind: area.kind, color: style.color, fillColor: style.fillColor || style.color, opacity: style.opacity, fillOpacity: style.fillOpacity, dashed: style.dashed, ...(style.casing ? {casing: style.casing} : {})},
            });
            const label = area.label || overlay.kind === "los_prediction" ? mapOverlayElementLabel(overlay, area) : "";
            if (label) labels.push({latLng: mapOverlayAreaLabelPoint(area.polygon), text: label, color: style.color, kind: "area", role: area.kind, overlay: overlay.id});
        });
        let longest = null;
        overlay.tracks.forEach((track, index) => {
            if (!shown("track", track)) return;
            const style = mapOverlayElementStyle(overlay, "track", track, index);
            if (track.points.length >= 2) {
                features.push({
                    type: "Feature",
                    geometry: {type: "LineString", coordinates: track.points.map(point => [point[1], point[0]])},
                    properties: {role: MAP_OVERLAY_ROLE_TRACK, overlay: overlay.id, id: track.id, phase: track.phase, color: style.color, opacity: style.opacity, dashed: style.dashed, width: style.width},
                });
            }
            if (overlay.kind === "search_coverage" && track.label) {
                const last = track.points[track.points.length - 1];
                labels.push({latLng: [last[0], last[1]], text: track.label, color: style.color, kind: "track", role: "searcher", overlay: overlay.id});
            }
            if (!longest || track.points.length > longest.points.length) longest = track;
        });
        // A LOS overlay's markers already carry its label.
        const labelledByMarker = overlay.kind === "los_prediction" && overlay.markers.some(m => m.kind === "predicted_position");
        if (longest && overlay.label && overlay.kind !== "search_coverage" && !labelledByMarker) {
            const mid = longest.points[Math.floor(longest.points.length / 2)];
            const color = overlay.kind === "los_prediction" ? MAP_OVERLAY_LOS_COLOR : (MAP_OVERLAY_PHASE_COLORS[longest.phase] || MAP_OVERLAY_PHASE_COLORS.unknown);
            labels.push({latLng: [mid[0], mid[1]], text: overlay.label, color, kind: "overlay", role: overlay.kind, overlay: overlay.id});
        }
        overlay.markers.forEach((marker, index) => {
            if (!shown("marker", marker)) return;
            const style = mapOverlayElementStyle(overlay, "marker", marker, index);
            features.push({
                type: "Feature",
                geometry: {type: "Point", coordinates: [marker.lon_deg, marker.lat_deg]},
                properties: {role: MAP_OVERLAY_ROLE_MARKER, overlay: overlay.id, id: marker.id, kind: marker.kind, color: style.color, fill: style.fill, fillOpacity: style.fillOpacity, radius: style.radius, strokeWidth: style.strokeWidth},
            });
            const label = mapOverlayElementLabel(overlay, marker);
            if (label) labels.push({latLng: [marker.lat_deg, marker.lon_deg], text: label, color: style.fillOpacity > 0 ? style.fill : style.color, kind: "marker", role: marker.kind, overlay: overlay.id, radius: style.radius + style.strokeWidth / 2});
        });
    }
    return {collection: {type: "FeatureCollection", features}, labels};
}

function mergedMapOverlays() {
    const out = [];
    for (const list of mapOverlayProviders.values()) {
        for (const overlay of list) {
            if (!out.some(existing => existing.id === overlay.id)) out.push(overlay);
        }
    }
    return out;
}

function mapOverlayLayerSpecs() {
    const src = MAP_OVERLAYS_SOURCE_ID;
    const role = (name) => ["==", ["get", "role"], name];
    const dashed = ["==", ["get", "dashed"], true];
    return [{
        id: MAP_OVERLAYS_AREA_FILL_LAYER_ID, type: "fill", source: src, filter: role(MAP_OVERLAY_ROLE_AREA),
        paint: {"fill-color": ["get", "fillColor"], "fill-opacity": ["get", "fillOpacity"]},
    }, {
        // A dark casing under a landing area's outline: it stands out where the imagery is light.
        id: MAP_OVERLAYS_AREA_CASING_LAYER_ID, type: "line", source: src, filter: ["all", role(MAP_OVERLAY_ROLE_AREA), ["has", "casing"]],
        paint: {"line-color": ["get", "casing"], "line-opacity": ["get", "opacity"], "line-width": 4.5},
    }, {
        id: MAP_OVERLAYS_AREA_LINE_LAYER_ID, type: "line", source: src, filter: ["all", role(MAP_OVERLAY_ROLE_AREA), ["!", dashed]],
        paint: {"line-color": ["get", "color"], "line-opacity": ["get", "opacity"], "line-width": 2},
    }, {
        id: MAP_OVERLAYS_AREA_DASH_LAYER_ID, type: "line", source: src, filter: ["all", role(MAP_OVERLAY_ROLE_AREA), dashed],
        paint: {"line-color": ["get", "color"], "line-opacity": ["get", "opacity"], "line-width": 2, "line-dasharray": [2, 2]},
    }, {
        id: MAP_OVERLAYS_TRACK_LAYER_ID, type: "line", source: src, filter: ["all", role(MAP_OVERLAY_ROLE_TRACK), ["!", dashed]],
        layout: {"line-cap": "round", "line-join": "round"},
        paint: {"line-color": ["get", "color"], "line-opacity": ["get", "opacity"], "line-width": ["get", "width"]},
    }, {
        id: MAP_OVERLAYS_TRACK_DASH_LAYER_ID, type: "line", source: src, filter: ["all", role(MAP_OVERLAY_ROLE_TRACK), dashed],
        layout: {"line-join": "round"},
        paint: {"line-color": ["get", "color"], "line-opacity": ["get", "opacity"], "line-width": ["get", "width"], "line-dasharray": [2, 1.5]},
    }, {
        id: MAP_OVERLAYS_MARKER_LAYER_ID, type: "circle", source: src, filter: role(MAP_OVERLAY_ROLE_MARKER),
        paint: {
            "circle-radius": ["get", "radius"], "circle-color": ["get", "fill"], "circle-opacity": ["get", "fillOpacity"],
            "circle-stroke-color": ["get", "color"], "circle-stroke-width": ["get", "strokeWidth"],
        },
    }];
}

// ---------------------------------------------------------------------------
// Label decluttering. Labels are placed in priority order at the first spot
// around their point that overlaps no placed label and no marker (stations,
// rocket, overlay points). Pinned labels (last fix, predicted now, landing)
// are always shown; others are hidden when no spot is free and appear while
// the pointer is near their point, or for a few seconds after a tap on it.
// ---------------------------------------------------------------------------
const MAP_OVERLAY_LABEL_PINNED = 0;
const MAP_OVERLAY_LABEL_IMPORTANT = 1;
const MAP_OVERLAY_LABEL_NORMAL = 2;
const MAP_OVERLAY_LABEL_GAP_PX = 12;
const MAP_OVERLAY_LABEL_PAD_PX = 2;
const MAP_OVERLAY_LABEL_REVEAL_PX = 18;
const MAP_OVERLAY_LABEL_TAP_REVEAL_PX = 26;
const MAP_OVERLAY_LABEL_TAP_REVEAL_MS = 5000;
// Station badges are 80 x 32 images drawn at 0.9 (at most a 76 x 26 rect inside), the rocket a 48 px image at 0.8.
const MAP_OVERLAY_STATION_HALF_PX = [34, 12];
const MAP_OVERLAY_ROCKET_HALF_PX = [16, 16];
let mapOverlayLabelEntries = [];
let mapOverlayLabelLayoutFrame = null;
let mapOverlayLabelTapReveal = null;
let mapOverlayLabelHooksMap = null;

function mapOverlayLabelPriority(label) {
    const role = label && label.role;
    if (label && label.kind === "marker") {
        if (role === "last_fix" || role === "predicted_position" || role === "landing") return MAP_OVERLAY_LABEL_PINNED;
        if (role === "apogee") return MAP_OVERLAY_LABEL_IMPORTANT;
        return MAP_OVERLAY_LABEL_NORMAL;
    }
    // Searcher names identify people in the field.
    if (label && label.kind === "track") return MAP_OVERLAY_LABEL_IMPORTANT;
    return MAP_OVERLAY_LABEL_NORMAL;
}

/// Top-left offsets (px from the label's point) to try, best first: beside a
/// point (right, left, the four diagonals, then stacked rows), or above/below
/// an area's top vertex.
function mapOverlayLabelCandidates(kind, w, h) {
    const g = MAP_OVERLAY_LABEL_GAP_PX;
    const mid = -h / 2;
    const row = h + 3;
    if (kind === "area") {
        return [[-w / 2, -4 - h], [-w / 2, 4], [g, mid], [-g - w, mid], [-w / 2, -4 - h - row], [-w / 2, 4 + row]];
    }
    const out = [[g, mid], [-g - w, mid], [8, -h - 6], [8, 6], [-8 - w, -h - 6], [-8 - w, 6]];
    // One more row up or down; further away a label no longer reads as its point's.
    out.push([g, mid - 2 * row], [g, mid + 2 * row], [-g - w, mid - 2 * row], [-g - w, mid + 2 * row]);
    return out;
}

function labelCandidatesInViewport(item, viewport) {
    const offsets = mapOverlayLabelCandidates(item.kind, item.w, item.h);
    if (!viewport || !(viewport.width > 0 && viewport.height > 0) ||
        item.x < 0 || item.x > viewport.width || item.y < 0 || item.y > viewport.height) return offsets;
    const lastX = Math.max(0, viewport.width - item.w);
    const lastY = Math.max(0, viewport.height - item.h);
    const fits = ([dx, dy]) => item.x + dx >= 0 && item.x + dx <= lastX && item.y + dy >= 0 && item.y + dy <= lastY;
    const clamped = offsets.filter(offset => !fits(offset)).map(([dx, dy]) => [
        Math.max(0, Math.min(item.x + dx, lastX)) - item.x,
        Math.max(0, Math.min(item.y + dy, lastY)) - item.y,
    ]);
    return offsets.filter(fits).concat(clamped);
}

function mapOverlayBoxOverlap(a, b, pad) {
    const dx = Math.min(a.x1, b.x1) - Math.max(a.x0, b.x0) + pad;
    const dy = Math.min(a.y1, b.y1) - Math.max(a.y0, b.y0) + pad;
    return dx > 0 && dy > 0 ? dx * dy : 0;
}

/// Places labels. `items`: {x, y, w, h, priority, kind} in screen px (x, y the
/// labelled point); `obstacles`: boxes {x0, y0, x1, y1} nothing may cover.
/// Returns, in input order, {dx, dy, visible, crowded}: the label's top-left
/// offset from its point, whether it is shown, and whether a pinned label had
/// to overlap something because no spot was free.
function layoutMapOverlayLabels(items, obstacles, viewport) {
    const list = Array.isArray(items) ? items : [];
    const controls = viewport?.controls || [];
    const placed = [...(Array.isArray(obstacles) ? obstacles : []), ...controls].filter(Boolean);
    const order = list.map((_, i) => i).sort((a, b) => (list[a].priority - list[b].priority) || (a - b));
    const out = new Array(list.length);
    for (const i of order) {
        const item = list[i];
        const candidates = labelCandidatesInViewport(item, viewport);
        const boxAt = ([dx, dy]) => ({x0: item.x + dx, y0: item.y + dy, x1: item.x + dx + item.w, y1: item.y + dy + item.h});
        // At the edges a control can cover every ordinary caption position. Also try
        // the nearest positions just outside it, keeping the marker at its true point.
        if (controls.length && item.x >= 0 && item.x <= viewport.width && item.y >= 0 && item.y <= viewport.height) {
            const gap = MAP_OVERLAY_LABEL_PAD_PX + 1;
            for (const [dx, dy] of candidates.slice()) {
                const original = boxAt([dx,dy]);
                for (const control of controls) {
                    if (!mapOverlayBoxOverlap(original, control, MAP_OVERLAY_LABEL_PAD_PX)) continue;
                    for (const offset of [
                        [control.x0 - gap - item.w - item.x, dy], [control.x1 + gap - item.x, dy],
                        [dx, control.y0 - gap - item.h - item.y], [dx, control.y1 + gap - item.y],
                    ]) {
                        const box = boxAt(offset);
                        if (box.x0 >= 0 && box.y0 >= 0 && box.x1 <= viewport.width && box.y1 <= viewport.height) candidates.push(offset);
                    }
                }
            }
        }
        let chosen = null;
        let least = null;
        for (const candidate of candidates) {
            const box = boxAt(candidate);
            let overlap = 0;
            for (const other of placed) overlap += mapOverlayBoxOverlap(box, other, MAP_OVERLAY_LABEL_PAD_PX);
            if (overlap === 0) { chosen = candidate; break; }
            if (!least || overlap < least.overlap) least = {candidate, overlap};
        }
        if (chosen) {
            placed.push(boxAt(chosen));
            out[i] = {dx: chosen[0], dy: chosen[1], visible: true, crowded: false};
        } else if (item.priority === MAP_OVERLAY_LABEL_PINNED) {
            placed.push(boxAt(least.candidate));
            out[i] = {dx: least.candidate[0], dy: least.candidate[1], visible: true, crowded: true};
        } else {
            out[i] = {dx: candidates[0][0], dy: candidates[0][1], visible: false, crowded: false};
        }
    }
    return out;
}

/// Screen boxes of what labels must not cover, from `project(lat, lon)` -> [x, y].
function mapOverlayLabelObstacles(project, labels) {
    const out = [];
    const box = (latLng, [hx, hy]) => {
        if (!Array.isArray(latLng)) return;
        const p = project(latLng[0], latLng[1]);
        if (p && Number.isFinite(p[0]) && Number.isFinite(p[1])) out.push({x0: p[0] - hx, y0: p[1] - hy, x1: p[0] + hx, y1: p[1] + hy});
    };
    const show = shownOverlaySourceParts();
    for (const station of show.stations) box(station.latLng, MAP_OVERLAY_STATION_HALF_PX);
    if (show.rocket) box(lastRocketLatLng, MAP_OVERLAY_ROCKET_HALF_PX);
    for (const label of Array.isArray(labels) ? labels : []) {
        if (label.kind === "marker" && Number.isFinite(label.radius)) box(label.latLng, [label.radius, label.radius]);
    }
    return out;
}

/// A label's size before it has been laid out by the browser (11 px bold, 6 px padding).
function estimateMapOverlayLabelSize(text) {
    return [Math.ceil(String(text || "").length * 6.4 + 14), 18];
}

function staticPlaceLabelLines(text, availableWidth, measure = line => estimateMapOverlayLabelSize(line)[0]) {
    const lines = [];
    let line = "";
    for (const word of text.split(/\s+/)) {
        const joined = line ? `${line} ${word}` : word;
        if (measure(joined) <= availableWidth) { line = joined; continue; }
        if (line) lines.push(line);
        line = "";
        for (const letter of word) {
            if (line && measure(line + letter) > availableWidth) {
                lines.push(line);
                line = "";
            }
            line += letter;
        }
    }
    if (line || !lines.length) lines.push(line);
    return lines;
}

function staticPlaceLabelMeasure() {
    const context = document.createElement?.("canvas")?.getContext?.("2d");
    if (!context) return line => estimateMapOverlayLabelSize(line)[0];
    context.font = "700 11px system-ui,sans-serif";
    return line => Math.ceil(context.measureText(line).width) + 14;
}

function createMapOverlayLabelElement(label) {
    const el = document.createElement("div");
    el.className = "gs26-map-overlay-label";
    el.dataset.overlay = label.overlay;
    el.dataset.kind = label.kind;
    if (label.role) el.dataset.role = label.role;
    el.dataset.priority = String(mapOverlayLabelPriority(label));
    el.textContent = label.text;
    el.style.cssText = "pointer-events:none;white-space:normal;overflow-wrap:anywhere;width:max-content;box-sizing:border-box;font:700 11px/1.2 system-ui,sans-serif;"
        + "padding:2px 6px;border-radius:6px;background:rgba(15,23,42,0.82);color:#f8fafc;"
        + `border:1px solid ${label.color};`;
    return el;
}

function clearMapOverlayLabels() {
    for (const entry of mapOverlayLabelEntries) {
        try { entry.marker.remove(); } catch (e) {}
    }
    mapOverlayLabelEntries = [];
}

function mapOverlayLabelSize(entry) {
    if (!entry.size) {
        const el = entry.el;
        const w = el && Number(el.offsetWidth);
        const h = el && Number(el.offsetHeight);
        // Measured once it is in a visible map; estimated until then.
        if (w > 0 && h > 0) entry.size = [w, h];
        else return estimateMapOverlayLabelSize(entry.label.text);
    }
    return entry.size;
}

function groundMapProjector() {
    return (lat, lon) => {
        const p = groundMap.project({lat, lng: lon});
        return [p.x, p.y];
    };
}

function applyMapOverlayLabelState(entry) {
    const el = entry.el;
    if (!el || !el.style) return;
    const revealed = entry.hidden && entry.revealed;
    el.style.visibility = entry.hidden && !revealed ? "hidden" : "visible";
    el.style.zIndex = revealed ? "4" : (entry.priority === MAP_OVERLAY_LABEL_PINNED ? "3" : "2");
    if (el.dataset) el.dataset.declutter = entry.hidden ? (revealed ? "revealed" : "hidden") : (entry.crowded ? "crowded" : "placed");
}

// Floating controls share the Map stage, including the Rust-rendered view buttons outside
// the map container. Measure them in the same CSS pixels as the projected captions.
function mapOverlayControlBoxes(container) {
    const stage = container?.closest?.(".gs26-map-stage");
    if (!stage) return [];
    const origin = container.getBoundingClientRect();
    const boxes = [];
    for (const element of stage.querySelectorAll(".gs26-map-view-buttons, .maplibregl-ctrl, .gs26-map-zoom-controls")) {
        const rect = element.getBoundingClientRect();
        if (rect.width && rect.height) boxes.push({
            x0: rect.left - origin.left, y0: rect.top - origin.top,
            x1: rect.right - origin.left, y1: rect.bottom - origin.top,
        });
    }
    return boxes;
}

function layoutMapOverlayLabelsNow() {
    mapOverlayLabelLayoutFrame = null;
    if (!groundMap || typeof groundMap.project !== "function" || mapOverlayLabelEntries.length === 0) return;
    const project = groundMapProjector();
    const container = groundMap.getContainer?.();
    const viewport = container && {width: container.clientWidth, height: container.clientHeight,
        controls: mapOverlayControlBoxes(container)};
    if (viewport && viewport.width > 0) {
        for (const entry of mapOverlayLabelEntries) {
            if (entry.wrapWidth !== viewport.width) {
                entry.el.style.maxWidth = `${viewport.width}px`;
                entry.wrapWidth = viewport.width;
                entry.size = null;
            }
        }
    }
    const items = mapOverlayLabelEntries.map(entry => {
        const [x, y] = project(entry.label.latLng[0], entry.label.latLng[1]);
        const [w, h] = mapOverlayLabelSize(entry);
        entry.point = [x, y];
        return {x, y, w, h, priority: entry.priority, kind: entry.label.kind, role: entry.label.role};
    });
    const layout = layoutMapOverlayLabels(items, mapOverlayLabelObstacles(project, mapOverlayLabelEntries.map(e => e.label)), viewport);
    layout.forEach((place, i) => {
        const entry = mapOverlayLabelEntries[i];
        entry.hidden = !place.visible;
        entry.crowded = place.crowded;
        if (!entry.hidden) entry.revealed = false;
        try { if (typeof entry.marker.setOffset === "function") entry.marker.setOffset([Math.round(place.dx), Math.round(place.dy)]); } catch (e) {}
        applyMapOverlayLabelState(entry);
    });
}

function scheduleMapOverlayLabelLayout() {
    if (mapOverlayLabelLayoutFrame != null || mapOverlayLabelEntries.length === 0) return;
    mapOverlayLabelLayoutFrame = requestAnimationFrame(safeMapCallback("overlay label layout", layoutMapOverlayLabelsNow));
}

/// Shows the hidden labels whose point is within `radius` px of `point`; hides the rest again.
function revealMapOverlayLabelsNear(point, radius) {
    let changed = 0;
    for (const entry of mapOverlayLabelEntries) {
        if (!entry.hidden) continue;
        const near = !!(point && entry.point && Math.hypot(entry.point[0] - point[0], entry.point[1] - point[1]) <= radius);
        if (near !== !!entry.revealed) {
            entry.revealed = near;
            applyMapOverlayLabelState(entry);
            changed += 1;
        }
    }
    return changed;
}

function installMapOverlayLabelHooks() {
    if (!groundMap || mapOverlayLabelHooksMap === groundMap || typeof groundMap.on !== "function") return;
    mapOverlayLabelHooksMap = groundMap;
    // Recompute place-name edge placement after a pan as well as when scales change.
    for (const name of ["moveend", "zoom", "rotate", "pitch", "resize"]) {
        groundMap.on(name, safeMapCallback(`overlay labels ${name}`, scheduleMapOverlayLabelLayout));
    }
    groundMap.on("mousemove", safeMapCallback("overlay labels hover", (event) => {
        if (mapOverlayLabelTapReveal) return;
        const p = event && event.point;
        revealMapOverlayLabelsNear(p ? [p.x, p.y] : null, MAP_OVERLAY_LABEL_REVEAL_PX);
    }));
    groundMap.on("mouseout", safeMapCallback("overlay labels hover end", () => {
        if (!mapOverlayLabelTapReveal) revealMapOverlayLabelsNear(null, 0);
    }));
    // A tap (touch has no hover) shows the hidden labels at that point for a few seconds.
    groundMap.on("click", safeMapCallback("overlay labels tap", (event) => {
        const p = event && event.point;
        if (mapOverlayLabelTapReveal) { clearTimeout(mapOverlayLabelTapReveal); mapOverlayLabelTapReveal = null; }
        revealMapOverlayLabelsNear(p ? [p.x, p.y] : null, MAP_OVERLAY_LABEL_TAP_REVEAL_PX);
        if (mapOverlayLabelEntries.some(entry => entry.revealed)) {
            mapOverlayLabelTapReveal = setTimeout(() => {
                mapOverlayLabelTapReveal = null;
                revealMapOverlayLabelsNear(null, 0);
            }, MAP_OVERLAY_LABEL_TAP_REVEAL_MS);
        }
    }));
}

function syncMapOverlaysNow() {
    if (!groundMap || !mapReady || typeof groundMap.getSource !== "function") return;
    const source = groundMap.getSource(MAP_OVERLAYS_SOURCE_ID);
    if (!source) return;
    const overlays = mergedMapOverlays();
    const key = JSON.stringify(overlays) + mapLayersKey();
    if (key === mapOverlaySyncedKey && mapOverlayLabelMap === groundMap) return;
    mapOverlaySyncedKey = key;
    const {collection, labels} = mapOverlayFeatureCollection(overlays);
    source.setData(collection);
    clearMapOverlayLabels();
    mapOverlayLabelMap = groundMap;
    let MarkerClass = null;
    try { MarkerClass = getMapLibre().Marker; } catch (e) {}
    if (typeof MarkerClass !== "function") return;
    for (const label of labels) {
        try {
            const el = createMapOverlayLabelElement(label);
            // Beside the point (areas: above their top edge) until the layout places it.
            const [w, h] = estimateMapOverlayLabelSize(label.text);
            const first = mapOverlayLabelCandidates(label.kind, w, h)[0];
            const marker = new MarkerClass({element: el, anchor: "top-left", offset: [Math.round(first[0]), Math.round(first[1])]})
                .setLngLat([label.latLng[1], label.latLng[0]])
                .addTo(groundMap);
            mapOverlayLabelEntries.push({marker, el, label, priority: mapOverlayLabelPriority(label), hidden: false, revealed: false, crowded: false, size: null, point: null});
        } catch (e) {}
    }
    installMapOverlayLabelHooks();
    scheduleMapOverlayLabelLayout();
}

function publishMapOverlays() {
    const merged = mergedMapOverlays();
    window.__gs26_map_overlays = merged;
    try {
        window.dispatchEvent(new CustomEvent("gs26-map-overlays", {detail: {overlays: merged}}));
    } catch (e) {}
    return merged;
}

/// Replace one provider's overlays ([] clears it); returns the merged list.
function setGroundMapOverlays(providerId, overlays) {
    const provider = typeof providerId === "string" ? providerId.trim().slice(0, 64) : "";
    if (!provider) return mergedMapOverlays();
    const next = normalizeMapOverlays(overlays, provider);
    if (next.length === 0) mapOverlayProviders.delete(provider);
    else mapOverlayProviders.set(provider, next);
    const merged = publishMapOverlays();
    try {
        if (usingRasterFallback()) renderRasterFallbackMap();
        // Off screen or under the 3D view: synced when the map shows again.
        if (mapRuntimeActive) syncMapOverlaysNow();
    } catch (e) {}
    return merged;
}

/// SVG for the raster fallback map. `project(lat, lon)` gives container pixels.
function rasterFallbackOverlaySvg(project, width, height, container) {
    const overlays = mergedMapOverlays();
    if (overlays.length === 0) return null;
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("width", String(width));
    svg.setAttribute("height", String(height));
    svg.setAttribute("class", "gs26-map-overlay-svg");
    svg.style.cssText = "position:absolute;inset:0;pointer-events:none;overflow:visible;";
    const {collection, labels} = mapOverlayFeatureCollection(overlays);
    const path = (coords, close) => coords.map((c, i) => {
        const [x, y] = project(c[1], c[0]);
        return `${i === 0 ? "M" : "L"}${x.toFixed(1)} ${y.toFixed(1)}`;
    }).join("") + (close ? "Z" : "");
    for (const feature of collection.features) {
        const p = feature.properties;
        if (p.role === MAP_OVERLAY_ROLE_MARKER) {
            const [x, y] = project(feature.geometry.coordinates[1], feature.geometry.coordinates[0]);
            const circle = document.createElementNS(ns, "circle");
            circle.setAttribute("cx", x.toFixed(1));
            circle.setAttribute("cy", y.toFixed(1));
            circle.setAttribute("r", String(p.radius));
            circle.setAttribute("fill", p.fill);
            circle.setAttribute("fill-opacity", String(p.fillOpacity));
            circle.setAttribute("stroke", p.color);
            circle.setAttribute("stroke-width", String(p.strokeWidth));
            svg.appendChild(circle);
            continue;
        }
        const el = document.createElementNS(ns, "path");
        const area = p.role === MAP_OVERLAY_ROLE_AREA;
        const d = path(area ? feature.geometry.coordinates[0] : feature.geometry.coordinates, area);
        if (area && p.casing) {
            const casing = document.createElementNS(ns, "path");
            casing.setAttribute("d", d);
            casing.setAttribute("fill", "none");
            casing.setAttribute("stroke", p.casing);
            casing.setAttribute("stroke-width", "4.5");
            svg.appendChild(casing);
        }
        el.setAttribute("d", d);
        el.setAttribute("fill", area ? p.fillColor || p.color : "none");
        if (area) el.setAttribute("fill-opacity", String(p.fillOpacity));
        el.setAttribute("stroke", p.color);
        el.setAttribute("stroke-opacity", String(p.opacity));
        el.setAttribute("stroke-width", String(area ? 2 : p.width));
        if (p.dashed) el.setAttribute("stroke-dasharray", "8 6");
        svg.appendChild(el);
    }
    const measure = labels.length ? staticPlaceLabelMeasure() : null;
    const items = labels.map(label => {
        const [x, y] = project(label.latLng[0], label.latLng[1]);
        const lines = staticPlaceLabelLines(label.text, width, measure);
        const w = Math.max(...lines.map(measure));
        const h = 18 + 14 * (lines.length - 1);
        return {x, y, w, h, lines, priority: mapOverlayLabelPriority(label), kind: label.kind, role: label.role};
    });
    // The static fallback has no hover: hidden labels are left out.
    const viewport = {width, height, controls: mapOverlayControlBoxes(container)};
    const layout = layoutMapOverlayLabels(items, mapOverlayLabelObstacles(project, labels), viewport);
    labels.forEach((label, i) => {
        const place = layout[i];
        if (!place.visible) return;
        const item = items[i];
        const text = document.createElementNS(ns, "text");
        text.setAttribute("x", (item.x + place.dx + 6).toFixed(1));
        text.setAttribute("y", (item.y + place.dy + 13).toFixed(1));
        text.setAttribute("text-anchor", "start");
        text.setAttribute("fill", "#f8fafc");
        text.setAttribute("stroke", "#0f172a");
        text.setAttribute("stroke-width", "3");
        text.setAttribute("paint-order", "stroke");
        text.setAttribute("font-size", "11");
        text.setAttribute("font-weight", "700");
        text.setAttribute("font-family", "system-ui,sans-serif");
        text.setAttribute("data-priority", String(item.priority));
        if (item.lines.length === 1) {
            text.textContent = label.text;
        } else {
            item.lines.forEach((line, index) => {
                const span = document.createElementNS(ns, "tspan");
                span.setAttribute("x", text.getAttribute("x"));
                span.setAttribute("dy", index ? "14" : "0");
                span.textContent = line;
                text.appendChild(span);
            });
        }
        svg.appendChild(text);
    });
    return svg;
}

