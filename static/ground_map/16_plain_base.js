// ---- the plain base under the imagery (docs/native-map-and-gse.md "Without map tiles")
//
// The map never goes empty for want of tiles: under the raster layer there is always a themed
// background with a metric grid (light or dark with the app's theme), a scale bar that measures one
// grid cell, and the north indicator. Where the station has no tiles, the device is offline or a
// tile is not cached, the markers, paths and the landing area draw on this base; where tiles load
// they cover it.

const PLAIN_BASE_THEMES = {
    dark: {background: "#111827", grid: "#334155", gridOpacity: 0.85, text: "#e2e8f0", plate: "rgba(15, 23, 42, 0.78)"},
    light: {background: "#e7ecf2", grid: "#9aa9bc", gridOpacity: 0.75, text: "#0f172a", plate: "rgba(255, 255, 255, 0.85)"},
};
// Grid steps: metres, and for imperial units feet then miles (each with its label).
const PLAIN_GRID_STEPS_METRIC = [[10, "10 m"], [20, "20 m"], [50, "50 m"], [100, "100 m"], [200, "200 m"], [500, "500 m"],
    [1000, "1 km"], [2000, "2 km"], [5000, "5 km"], [10000, "10 km"], [20000, "20 km"], [50000, "50 km"], [100000, "100 km"],
    [200000, "200 km"], [500000, "500 km"], [1000000, "1000 km"], [2000000, "2000 km"]];
const PLAIN_GRID_STEPS_IMPERIAL = [[25 * 0.3048, "25 ft"], [50 * 0.3048, "50 ft"], [100 * 0.3048, "100 ft"],
    [200 * 0.3048, "200 ft"], [500 * 0.3048, "500 ft"], [1000 * 0.3048, "1000 ft"], [0.5 * 1609.344, "0.5 mi"],
    [1609.344, "1 mi"], [2 * 1609.344, "2 mi"], [5 * 1609.344, "5 mi"], [10 * 1609.344, "10 mi"], [20 * 1609.344, "20 mi"],
    [50 * 1609.344, "50 mi"], [100 * 1609.344, "100 mi"], [200 * 1609.344, "200 mi"], [500 * 1609.344, "500 mi"],
    [1000 * 1609.344, "1000 mi"]];
// A grid cell is at least this wide on screen (CSS px): a few cells across a phone.
const PLAIN_GRID_MIN_CELL_PX = 70;
const PLAIN_M_PER_DEG_LAT = 111320;

/** "dark" or "light": the app's theme, from its page background (--gs26-app-background). */
function plainBaseThemeName() {
    let bg = "";
    try {
        bg = getComputedStyle(document.documentElement).getPropertyValue("--gs26-app-background").trim();
    } catch (_) {
        // No document (tests) or no styles yet: dark.
    }
    const rgb = plainCssRgb(bg);
    if (!rgb) return "dark";
    const [r, g, b] = rgb.map(v => v / 255);
    return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.5 ? "light" : "dark";
}

function plainBaseTheme() {
    return PLAIN_BASE_THEMES[plainBaseThemeName()];
}

/** [r, g, b] of a #rgb, #rrggbb or rgb()/rgba() colour; null for anything else. */
function plainCssRgb(css) {
    const s = String(css || "").trim();
    let m = s.match(/^#([0-9a-f]{3})$/i);
    if (m) return m[1].split("").map(c => parseInt(c + c, 16));
    m = s.match(/^#([0-9a-f]{6})([0-9a-f]{2})?$/i);
    if (m) return [0, 2, 4].map(i => parseInt(m[1].slice(i, i + 2), 16));
    m = s.match(/^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)/i);
    if (m) return [Number(m[1]), Number(m[2]), Number(m[3])];
    return null;
}

/** Metres per CSS pixel at a latitude and zoom (512 px world tiles at zoom 0, as MapLibre draws). */
function plainMetersPerPixel(lat, zoom) {
    return 2 * Math.PI * 6378137 * Math.cos(lat * Math.PI / 180) / (512 * Math.pow(2, zoom));
}

/**
 * The grid for a view: the smallest step (metric or imperial) whose cell is at least
 * PLAIN_GRID_MIN_CELL_PX wide. {stepM, label, cellPx}; null without a usable view.
 */
function plainGridStep(lat, zoom, metric = true) {
    const mpp = plainMetersPerPixel(Number(lat), Number(zoom));
    if (!Number.isFinite(mpp) || mpp <= 0) return null;
    const steps = metric ? PLAIN_GRID_STEPS_METRIC : PLAIN_GRID_STEPS_IMPERIAL;
    let chosen = steps[steps.length - 1];
    for (const step of steps) {
        if (step[0] / mpp >= PLAIN_GRID_MIN_CELL_PX) {
            chosen = step;
            break;
        }
    }
    return {stepM: chosen[0], label: chosen[1], cellPx: chosen[0] / mpp};
}

/** Grid lines every stepM metres (east-west lines by latitude, north-south lines by longitude at the view's middle latitude) across the bounds. */
function plainGridFeatures(west, south, east, north, stepM) {
    if (![west, south, east, north, stepM].every(Number.isFinite) || stepM <= 0) return [];
    const midLat = Math.max(-85, Math.min(85, (south + north) / 2));
    const latStep = stepM / PLAIN_M_PER_DEG_LAT;
    const lonStep = stepM / (PLAIN_M_PER_DEG_LAT * Math.max(0.01, Math.cos(midLat * Math.PI / 180)));
    const s = Math.max(-85, south - latStep), n = Math.min(85, north + latStep);
    const w = Math.max(-180, west - lonStep), e = Math.min(180, east + lonStep);
    const features = [];
    for (let lon = Math.ceil(w / lonStep) * lonStep; lon <= e && features.length < 200; lon += lonStep) {
        features.push({type: "Feature", properties: {}, geometry: {type: "LineString", coordinates: [[lon, s], [lon, n]]}});
    }
    for (let lat = Math.ceil(s / latStep) * latStep; lat <= n && features.length < 400; lat += latStep) {
        features.push({type: "Feature", properties: {}, geometry: {type: "LineString", coordinates: [[w, lat], [e, lat]]}});
    }
    return features;
}

/** Distance units for the scale bar: metric unless the app says imperial (GS26.setGroundMapDistanceUnits). */
function plainDistanceMetric() {
    try {
        return window.__gs26_distance_metric !== false;
    } catch (_) {
        return true;
    }
}

function setGroundMapDistanceUnits(metric) {
    try {
        window.__gs26_distance_metric = metric !== false;
    } catch (_) {
    }
    updateGraticule();
}

let plainBaseThemeKey = "";

/** The background, the grid and the scale bar in the app's theme (on start and when it changes). */
function applyPlainBaseTheme() {
    const theme = plainBaseTheme();
    const key = theme.background + "|" + theme.grid;
    const container = typeof document !== "undefined" ? document.getElementById("ground-map") : null;
    if (container) {
        container.style.setProperty("--gs26-plain-bg", theme.background);
        container.style.setProperty("--gs26-plain-text", theme.text);
        container.style.setProperty("--gs26-plain-plate", theme.plate);
        container.dataset.plainTheme = plainBaseThemeName();
    }
    if (key === plainBaseThemeKey || !groundMap || typeof groundMap.getLayer !== "function") return;
    try {
        if (groundMap.getLayer(MAP_BACKGROUND_LAYER_ID)) groundMap.setPaintProperty(MAP_BACKGROUND_LAYER_ID, "background-color", theme.background);
        if (groundMap.getLayer(GRATICULE_LAYER_ID)) {
            groundMap.setPaintProperty(GRATICULE_LAYER_ID, "line-color", theme.grid);
            groundMap.setPaintProperty(GRATICULE_LAYER_ID, "line-opacity", theme.gridOpacity);
        }
        plainBaseThemeKey = key;
    } catch (_) {
    }
}

let plainScaleControl = null;

/** The scale bar: one grid cell long, labelled with its length ("500 m"), bottom left. */
class PlainScaleControl {
    onAdd() {
        const container = document.createElement("div");
        container.className = "maplibregl-ctrl gs26-map-scale";
        container.setAttribute("data-map-scale", "");
        container.setAttribute("role", "img");
        const label = document.createElement("span");
        label.className = "gs26-map-scale-label";
        const bar = document.createElement("span");
        bar.className = "gs26-map-scale-bar";
        bar.setAttribute("aria-hidden", "true");
        container.appendChild(label);
        container.appendChild(bar);
        this._container = container;
        this._label = label;
        this._bar = bar;
        plainScaleControl = this;
        updateGraticule();
        return container;
    }

    update(step) {
        if (!this._container || !this._label || !this._bar || !step) return;
        this._label.textContent = step.label;
        this._bar.style.width = `${Math.round(step.cellPx)}px`;
        this._container.setAttribute("aria-label", `Scale: one grid square is ${step.label}`);
    }

    onRemove() {
        if (this._container && this._container.parentNode) this._container.parentNode.removeChild(this._container);
        this._container = null;
        if (plainScaleControl === this) plainScaleControl = null;
    }
}

const PLAIN_BASE_CSS = `
    #ground-map { background: var(--gs26-plain-bg, ${PLAIN_BASE_THEMES.dark.background}); }
    #ground-map .gs26-map-scale { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; margin: 0 0 10px 10px;
      padding: 3px 6px 4px; border-radius: 8px; background: var(--gs26-plain-plate, ${PLAIN_BASE_THEMES.dark.plate});
      color: var(--gs26-plain-text, ${PLAIN_BASE_THEMES.dark.text}); font: 600 11px/1.2 system-ui, sans-serif; pointer-events: none; }
    #ground-map .gs26-map-scale-bar { display: block; height: 5px; box-sizing: border-box; border: 2px solid currentColor; border-top: none; }
`;
