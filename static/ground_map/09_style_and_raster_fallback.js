function worldSizeAtZoom(zoom) {
    return 256 * Math.pow(2, Math.max(MIN_ZOOM, Math.floor(Number(zoom) || MIN_ZOOM)));
}

function latLonToWorldPointAtZoom(lat, lon, zoom) {
    const z = Math.max(MIN_ZOOM, Math.floor(Number(zoom) || MIN_ZOOM));
    const scale = worldSizeAtZoom(z);
    const clampedLat = clampLat(Number(lat));
    const clampedLon = clampLon(Number(lon));
    const sinLat = Math.sin((clampedLat * Math.PI) / 180.0);
    return {
        x: ((clampedLon + 180.0) / 360.0) * scale,
        y: (0.5 - Math.log((1 + sinLat) / (1 - sinLat)) / (4 * Math.PI)) * scale,
    };
}

function worldPointToLatLonAtZoom(x, y, zoom) {
    const z = Math.max(MIN_ZOOM, Math.floor(Number(zoom) || MIN_ZOOM));
    const scale = worldSizeAtZoom(z);
    const lon = (Number(x) / scale) * 360.0 - 180.0;
    const n = Math.PI - (2.0 * Math.PI * Number(y)) / scale;
    const lat = (180.0 / Math.PI) * Math.atan(0.5 * (Math.exp(n) - Math.exp(-n)));
    return [clampLat(lat), clampLon(lon)];
}

/** The guide line's colours from the theme: the accent over a halo of the page background. */
function guideLineColors() {
    let accent = "", halo = "";
    try {
        const css = getComputedStyle(document.documentElement);
        accent = css.getPropertyValue("--gs26-info-accent").trim();
        halo = css.getPropertyValue("--gs26-app-background").trim();
    } catch (_) {
        // No document (tests) or no styles yet: the defaults.
    }
    return {accent: accent || GUIDE_FALLBACK_ACCENT, halo: halo || GUIDE_FALLBACK_HALO};
}

/** The guide line from the viewer to the rocket: a thin, rounded, softly dashed line in the theme's
 *  accent over a wider blurred halo, so it reads over satellite imagery in light and dark themes
 *  (the 3D view draws the same, station_ui/rendering/three/map-3d.js guideLineStyle). */
function guideLineLayerSpecs() {
    const colors = guideLineColors();
    const common = {
        type: "line",
        source: OVERLAY_SOURCE_ID,
        filter: ["==", ["get", "role"], OVERLAY_ROLE_GUIDE],
    };
    return [{
        ...common,
        id: GUIDE_HALO_LAYER_ID,
        layout: {visibility: mapLayerVisibility("guide"), "line-cap": "round", "line-join": "round"},
        paint: {"line-color": colors.halo, "line-width": 5, "line-blur": 1.5, "line-opacity": 0.55},
    }, {
        ...common,
        id: GUIDE_LAYER_ID,
        layout: {visibility: mapLayerVisibility("guide"), "line-cap": "round", "line-join": "round"},
        paint: {"line-color": colors.accent, "line-width": 2, "line-opacity": 0.9, "line-dasharray": [2, 1.6]},
    }];
}

let guideLineThemeKey = "";
let guideLineThemeObserved = false;

/** Re-colour the guide line when the theme changes (its CSS variables on the page). */
function applyGuideLineTheme() {
    if (!guideLineThemeObserved && typeof MutationObserver === "function" && typeof document !== "undefined" && document.documentElement) {
        guideLineThemeObserved = true;
        new MutationObserver(() => {
            applyGuideLineTheme();
            applyPlainBaseTheme();
        }).observe(document.documentElement, {attributes: true, attributeFilter: ["style", "class", "data-theme"]});
    }
    if (!groundMap || !groundMap.getLayer || !groundMap.getLayer(GUIDE_LAYER_ID)) return;
    const colors = guideLineColors();
    const key = colors.accent + "|" + colors.halo;
    if (key === guideLineThemeKey) return;
    guideLineThemeKey = key;
    groundMap.setPaintProperty(GUIDE_LAYER_ID, "line-color", colors.accent);
    if (groundMap.getLayer(GUIDE_HALO_LAYER_ID)) groundMap.setPaintProperty(GUIDE_HALO_LAYER_ID, "line-color", colors.halo);
}

function makeMapStyle(tilesUrl, effectiveMaxNativeZoom) {
    const plain = plainBaseTheme();
    const rasterTemplate = shouldUseNativeTileTemplate(tilesUrl) ? String(tilesUrl || "") : tileProtocolTemplate();
    const sourceMaxZoom = Math.max(effectiveMinZoom(), MAX_NATIVE_ZOOM_LIMIT);
    return {
        version: 8, sources: {
            [TILE_SOURCE_ID]: {
                type: "raster",
                tiles: [rasterTemplate],
                tileSize: 256,
                bounds: [NA_BOUNDS.lonMin, NA_BOUNDS.latMin, NA_BOUNDS.lonMax, NA_BOUNDS.latMax],
                minzoom: effectiveMinZoom(),
                maxzoom: sourceMaxZoom,
            }, [GRATICULE_SOURCE_ID]: {
                type: "geojson", data: emptyFeatureCollection(),
            }, [OVERLAY_SOURCE_ID]: {
                type: "geojson", data: emptyFeatureCollection(),
            }, [MAP_OVERLAYS_SOURCE_ID]: {
                type: "geojson", data: emptyFeatureCollection(),
            },
        }, layers: [{
            id: MAP_BACKGROUND_LAYER_ID, type: "background", paint: {
                "background-color": plain.background,
            },
        }, {
            id: GRATICULE_LAYER_ID, type: "line", source: GRATICULE_SOURCE_ID, paint: {
                "line-color": plain.grid, "line-width": 1, "line-opacity": plain.gridOpacity,
            },
        }, {
            id: TILE_LAYER_ID, type: "raster", source: TILE_SOURCE_ID, paint: {
                "raster-opacity": 1,
            },
        }, ...guideLineLayerSpecs(), ...mapOverlayLayerSpecs(), {
            id: SIM_TRACK_LAYER_ID,
            type: "line",
            source: OVERLAY_SOURCE_ID,
            filter: ["all", ["==", ["geometry-type"], "LineString"], ["==", ["get", "role"], OVERLAY_ROLE_SIM_TRACK]],
            layout: {visibility: mapLayerVisibility("sim_track")},
            paint: {
                "line-color": SIM_TRACK_COLOR, "line-width": 3, "line-opacity": 0.9, "line-dasharray": [2, 1.5],
            },
        }, {
            id: SIM_TRACK_HEAD_LAYER_ID,
            type: "circle",
            source: OVERLAY_SOURCE_ID,
            filter: ["all", ["==", ["geometry-type"], "Point"], ["==", ["get", "role"], OVERLAY_ROLE_SIM_TRACK]],
            layout: {visibility: mapLayerVisibility("sim_track")},
            paint: {
                "circle-radius": 6, "circle-color": SIM_TRACK_COLOR, "circle-stroke-color": "#111827", "circle-stroke-width": 2,
            },
        }, {
            id: STATION_LAYER_ID,
            type: "symbol",
            source: OVERLAY_SOURCE_ID,
            filter: ["all", ["==", ["geometry-type"], "Point"], ["==", ["get", "role"], OVERLAY_ROLE_STATION]],
            layout: {
                "icon-image": ["get", "icon"],
                "icon-size": 0.9,
                "icon-allow-overlap": true,
                "icon-ignore-placement": true,
            },
        }, {
            // The rocket glyph: upright on screen until it has a course, then along it.
            id: ROCKET_LAYER_ID,
            type: "symbol",
            source: OVERLAY_SOURCE_ID,
            filter: ["all", ["==", ["geometry-type"], "Point"], ["==", ["get", "role"], OVERLAY_ROLE_ROCKET], ["!=", ["get", "course"], true]],
            layout: {
                "icon-image": ROCKET_ICON_IMAGE_ID,
                "icon-size": 0.8,
                visibility: mapLayerVisibility("rocket"),
                "icon-allow-overlap": true,
                "icon-ignore-placement": true,
            },
        }, {
            id: ROCKET_LAYER_ID + "-course",
            type: "symbol",
            source: OVERLAY_SOURCE_ID,
            filter: ["all", ["==", ["geometry-type"], "Point"], ["==", ["get", "role"], OVERLAY_ROLE_ROCKET], ["==", ["get", "course"], true]],
            layout: {
                "icon-image": ROCKET_ICON_IMAGE_ID,
                "icon-size": 0.8,
                visibility: mapLayerVisibility("rocket"),
                "icon-rotation-alignment": "map",
                "icon-rotate": ["get", "bearing"],
                "icon-allow-overlap": true,
                "icon-ignore-placement": true,
            },
        }, {
            id: USER_LAYER_ID,
            type: "symbol",
            source: OVERLAY_SOURCE_ID,
            filter: ["all", ["==", ["geometry-type"], "Point"], ["==", ["get", "role"], OVERLAY_ROLE_USER]],
            layout: {
                "icon-image": USER_ICON_IMAGE_ID,
                "icon-size": 1.3,
                visibility: mapLayerVisibility("me"),
                "icon-allow-overlap": true,
                "icon-ignore-placement": true,
            },
        }, {
            id: USER_HEADING_LAYER_ID,
            type: "symbol",
            source: OVERLAY_SOURCE_ID,
            filter: ["all", ["==", ["geometry-type"], "Point"], ["==", ["get", "role"], OVERLAY_ROLE_USER_HEADING]],
            layout: {
                "icon-image": USER_HEADING_IMAGE_ID,
                "icon-size": 0.9,
                visibility: mapLayerVisibility("me"),
                "icon-allow-overlap": true,
                "icon-ignore-placement": true,
                "icon-rotation-alignment": "map",
                "icon-rotate": ["get", "bearing"],
            },
        },],
    };
}

function usingRasterFallback() {
    return rasterFallbackActive === true;
}

function rememberRasterFallbackView() {
    if (!usingRasterFallback()) return;
    if (!Number.isFinite(rasterFallbackCenterLat) || !Number.isFinite(rasterFallbackCenterLon) || !Number.isFinite(rasterFallbackZoom)) {
        return;
    }
    lastMapZoom = rasterFallbackZoom;
    lastMapView = {
        lat: rasterFallbackCenterLat, lon: rasterFallbackCenterLon, zoom: rasterFallbackZoom,
    };
    syncWindowMapControlState();
}

function createRasterFallbackMarker(parent, label, color, left, top, station) {
    const marker = document.createElement("div");
    marker.textContent = label;
    if (station && GS26_STATION_GLYPHS[station.role] && typeof document.createElementNS === "function" && typeof marker.prepend === "function") {
        // The role's glyph before its name, as on the MapLibre badge and the 3D map.
        const ns = "http://www.w3.org/2000/svg", svg = document.createElementNS(ns, "svg"), path = document.createElementNS(ns, "path");
        for (const [k, v] of Object.entries({viewBox: "0 0 24 24", width: "15", height: "15", fill: "none", stroke: "currentColor", "stroke-width": "2", "stroke-linecap": "round", "stroke-linejoin": "round", "aria-hidden": "true"})) svg.setAttribute(k, v);
        path.setAttribute("d", GS26_STATION_GLYPHS[station.role]);
        svg.appendChild(path);
        marker.prepend(svg);
        marker.style.display = "flex";
        marker.style.alignItems = "center";
        marker.style.gap = "4px";
    }
    if (station) {
        marker.style.padding = "2px 6px";
        marker.style.background = station.live ? "#0f766e" : "rgba(15, 23, 42, 0.88)";
        marker.style.border = station.live ? "2px solid #f8fafc" : "2px dashed #fbbf24";
        marker.style.color = "#f8fafc";
        marker.style.fontWeight = "700";
    }
    marker.style.position = "absolute";
    marker.style.left = `${Math.round(left)}px`;
    marker.style.top = `${Math.round(top)}px`;
    marker.style.transform = "translate(-50%, -50%)";
    marker.style.fontSize = station ? "14px" : "26px";
    marker.style.lineHeight = "1";
    marker.style.textShadow = "0 0 2px #000, 0 0 5px #000, 0 2px 8px rgba(0,0,0,0.35)";
    marker.style.filter = `drop-shadow(0 0 0 ${color})`;
    marker.style.pointerEvents = "none";
    parent.appendChild(marker);
}

// ---- the raster fallback (no WebGL): the 2D map's gestures and controls, by hand
// MapLibre needs WebGL; without it the map is <img> tiles in a div. It moves as the MapLibre map
// does (and the 3D view: station_ui/rendering/three/replay-scene.js attachMapGestures, whose
// thresholds these are): one finger grabs the ground and pans, with a fling; a pinch zooms about
// the fingers (fractional zoom, the nearest tile level scaled) and a twist turns the map about
// them (a CSS rotation of the tile layer); double tap zooms in, a two-finger tap zooms out, a
// double tap held zooms as it drags; scroll and a trackpad pinch zoom at the cursor, sideways or
// Shift scrolling turns; right- or Ctrl-drag turns. Tilt is left out: a tilted map needs a
// perspective projection of every tile and marker, which plain images and a CSS transform cannot
// keep exact (the ground under a finger would slide) and which is what WebGL is for. Two fingers
// sliding up or down together therefore do nothing, as a MapLibre map at its tilt limit.
// Following: the viewer stays in the middle; zooming keeps following, panning and turning end it.
const RASTER_TILE_PX = 256;
const RASTER_FALLBACK_DEFAULT_ZOOM = 12;
const RASTER_TAP_SLOP_PX = 10, RASTER_TAP_MAX_MS = 500, RASTER_DOUBLE_TAP_MS = 500, RASTER_DOUBLE_TAP_PX = 30;
const RASTER_ROTATE_JOIN_PX = 25, RASTER_ZOOM_JOIN_LOG2 = 0.1, RASTER_TAP_DRAG_PX_PER_LEVEL = 128, RASTER_ZOOM_EASE_MS = 300;
const RASTER_WHEEL_PX_PER_LEVEL = 450, RASTER_PINCH_WHEEL_PX_PER_LEVEL = 100, RASTER_DRAG_ROTATE_DEG_PER_PX = 0.8;
const RASTER_FLING = {sampleMs: 100, restMs: 50, minSpeed: 0.08, maxSpeed: 1.4, tauMs: 250, stopSpeed: 0.01};

/** Web Mercator, 0..1 across the world: [x, y] of a latitude and longitude. */
function rasterMercator(lat, lon) {
    const s = Math.sin(clampLat(Number(lat)) * Math.PI / 180);
    return [(clampLon(Number(lon)) + 180) / 360, 0.5 - Math.log((1 + s) / (1 - s)) / (4 * Math.PI)];
}

function rasterLatLon(x, y) {
    const n = Math.PI - 2 * Math.PI * y;
    return [clampLat(180 / Math.PI * Math.atan(0.5 * (Math.exp(n) - Math.exp(-n)))), clampLon(x * 360 - 180)];
}

function rasterFallbackMaxZoom() {
    return Number.isFinite(currentMaxZoom) ? currentMaxZoom : DEFAULT_MAX_NATIVE_ZOOM;
}

function clampRasterZoom(zoom) {
    return Math.max(effectiveMinZoom(), Math.min(rasterFallbackMaxZoom(), Number.isFinite(Number(zoom)) ? Number(zoom) : RASTER_FALLBACK_DEFAULT_ZOOM));
}

/** Whether the fallback follows the viewer now (the locate button is on and there is a position). */
function rasterFollowTarget() {
    if (!followUserEnabled) return null;
    const user = currentUserAnchorLatLng();
    return Array.isArray(user) && Number.isFinite(user[0]) && Number.isFinite(user[1]) ? user : null;
}

/**
 * The fallback's view: centre, fractional zoom and bearing (degrees: the direction at the top of
 * the screen, as MapLibre's), with the container's size. Following puts the viewer in the middle,
 * heading up turns the map to the heading.
 */
function rasterFallbackView(width, height) {
    const follow = rasterFollowTarget();
    if (follow) {
        rasterFallbackCenterLat = clampLat(follow[0]);
        rasterFallbackCenterLon = clampLon(follow[1]);
    }
    if (followUserEnabled && orientationMode === "user") {
        const heading = currentUserUpBearingTarget();
        if (Number.isFinite(heading)) mapBearingDeg = normalizeAngle(heading);
    }
    const lat = Number.isFinite(rasterFallbackCenterLat) ? rasterFallbackCenterLat : (lastMapView && Number.isFinite(lastMapView.lat) ? lastMapView.lat : 0);
    const lon = Number.isFinite(rasterFallbackCenterLon) ? rasterFallbackCenterLon : (lastMapView && Number.isFinite(lastMapView.lon) ? lastMapView.lon : 0);
    rasterFallbackCenterLat = clampLat(lat);
    rasterFallbackCenterLon = clampLon(lon);
    rasterFallbackZoom = clampRasterZoom(rasterFallbackZoom);
    return {lat: rasterFallbackCenterLat, lon: rasterFallbackCenterLon, zoom: rasterFallbackZoom, bearing: normalizeAngle(Number(mapBearingDeg) || 0), width, height};
}

/** A screen vector [x, y] (pixels, y down) turned into the map's frame (x east, y south) for a bearing. */
function rasterScreenToMapVector(v, bearing) {
    const a = bearing * Math.PI / 180, c = Math.cos(a), s = Math.sin(a);
    return [v[0] * c - v[1] * s, v[0] * s + v[1] * c];
}

/** Container pixels of a latitude and longitude in a view. */
function rasterFallbackProject(view, lat, lon) {
    const k = RASTER_TILE_PX * Math.pow(2, view.zoom), c = rasterMercator(view.lat, view.lon), p = rasterMercator(lat, lon);
    const v = rasterScreenToMapVector([(p[0] - c[0]) * k, (p[1] - c[1]) * k], -view.bearing);
    return [view.width / 2 + v[0], view.height / 2 + v[1]];
}

/** The latitude and longitude under container pixels in a view. */
function rasterFallbackUnproject(view, x, y) {
    const k = RASTER_TILE_PX * Math.pow(2, view.zoom), c = rasterMercator(view.lat, view.lon);
    const v = rasterScreenToMapVector([x - view.width / 2, y - view.height / 2], view.bearing);
    return rasterLatLon(c[0] + v[0] / k, c[1] + v[1] / k);
}

/**
 * The view moved so that the ground point `ground` ([lat, lon]) is under container pixels p, at
 * a zoom and bearing: sets the fallback's centre (and zoom and bearing).
 */
function rasterPlaceGroundAt(view, ground, p, zoom, bearing) {
    const k = RASTER_TILE_PX * Math.pow(2, zoom), m = rasterMercator(ground[0], ground[1]);
    const v = rasterScreenToMapVector([p[0] - view.width / 2, p[1] - view.height / 2], bearing);
    [rasterFallbackCenterLat, rasterFallbackCenterLon] = rasterLatLon(m[0] - v[0] / k, m[1] - v[1] / k);
    rasterFallbackZoom = zoom;
    mapBearingDeg = normalizeAngle(bearing);
}

/** The tile level drawn for a zoom: the nearest whole level (scaled by 0.71 to 1.41 between levels). */
function rasterTileZoom(zoom) {
    return Math.max(effectiveMinZoom(), Math.min(rasterFallbackMaxZoom(), Math.round(zoom)));
}

/** The tiles of one level that cover a view (turned, so its whole diagonal): {z, x0, x1, y0, y1}. */
function rasterTileRange(view, z) {
    const scale = Math.pow(2, view.zoom - z), c = rasterMercator(view.lat, view.lon), world = RASTER_TILE_PX * Math.pow(2, z);
    const reach = Math.hypot(view.width, view.height) / 2 / scale, cx = c[0] * world, cy = c[1] * world;
    return {z, scale, cx, cy, x0: Math.floor((cx - reach) / RASTER_TILE_PX), x1: Math.floor((cx + reach) / RASTER_TILE_PX),
        y0: Math.max(0, Math.floor((cy - reach) / RASTER_TILE_PX)), y1: Math.min(Math.pow(2, z) - 1, Math.floor((cy + reach) / RASTER_TILE_PX))};
}

/** A level's tile layer: a div at the container's centre, turned and scaled for the view. */
function rasterLevelLayer(layers, z) {
    let level = layers.levels.get(z);
    if (!level) {
        const el = document.createElement("div");
        el.style.position = "absolute";
        el.style.left = "50%";
        el.style.top = "50%";
        el.style.width = "0";
        el.style.height = "0";
        el.style.transformOrigin = "0 0";
        el.dataset && (el.dataset.level = String(z));
        layers.tileLayer.appendChild(el);
        level = {z, el, tiles: new Map()};
        layers.levels.set(z, level);
    }
    return level;
}

function drawRasterLevel(layers, view, z) {
    const level = rasterLevelLayer(layers, z), range = rasterTileRange(view, z), count = Math.pow(2, z), needed = new Set();
    level.el.style.transform = `rotate(${(-view.bearing).toFixed(4)}deg) scale(${range.scale.toFixed(6)})`;
    let loaded = true;
    for (let tileX = range.x0; tileX <= range.x1; tileX += 1) {
        for (let tileY = range.y0; tileY <= range.y1; tileY += 1) {
            const wrappedTileX = ((tileX % count) + count) % count;
            const url = resolveTileUrl(z, wrappedTileX, tileY);
            if (!url) continue;
            const key = `${url}|${tileX}`;
            needed.add(key);
            let img = level.tiles.get(key);
            // A tile the missing-tile refresh took out (01_tile_cache.js) is asked for again.
            if (img && !img.parentNode) { level.tiles.delete(key); img = null; }
            if (!img) {
                img = document.createElement("img");
                img.onerror = scheduleMissingTileRefresh;
                img.src = url;
                img.alt = "";
                img.draggable = false;
                img.loading = "eager";
                img.decoding = "async";
                img.style.position = "absolute";
                img.style.width = `${RASTER_TILE_PX}px`;
                img.style.height = `${RASTER_TILE_PX}px`;
                img.style.objectFit = "cover";
                img.style.userSelect = "none";
                img.style.pointerEvents = "none";
                level.el.appendChild(img);
                level.tiles.set(key, img);
            }
            img.style.left = `${(tileX * RASTER_TILE_PX - range.cx).toFixed(2)}px`;
            img.style.top = `${(tileY * RASTER_TILE_PX - range.cy).toFixed(2)}px`;
            if (!(img.complete && img.naturalWidth > 0)) loaded = false;
        }
    }
    for (const [key, img] of level.tiles) {
        if (!needed.has(key)) { img.remove(); level.tiles.delete(key); }
    }
    return loaded;
}

function renderRasterFallbackMap() {
    if (!usingRasterFallback()) return;
    const container = document.getElementById("ground-map");
    if (!container) return;
    const width = Math.max(256, Math.round(container.clientWidth || 0));
    const height = Math.max(256, Math.round(container.clientHeight || 0));
    const view = rasterFallbackView(width, height);
    rememberRasterFallbackView();

    let layers = container.__gs26RasterLayers;
    if (!layers) {
    container.innerHTML = "";
    // Positioned for the layers, keeping a position the page gave it (absolute, inset 0).
    const position = typeof getComputedStyle === "function" ? getComputedStyle(container).position : "";
    if (!position || position === "static") container.style.position = "relative";
    container.style.overflow = "hidden";
    container.style.background = plainBaseTheme().background;

    // The plain base's grid under the tiles (16_plain_base.js), and its scale bar over the map.
    const gridLayer = document.createElement("div");
    gridLayer.className = "gs26-raster-grid";
    gridLayer.setAttribute("aria-hidden", "true");
    gridLayer.style.cssText = "position:absolute;inset:0;z-index:0;pointer-events:none;";
    container.appendChild(gridLayer);

    const tileLayer = document.createElement("div");
    tileLayer.style.position = "absolute";
    tileLayer.style.inset = "0";
    tileLayer.style.overflow = "hidden";
    tileLayer.className = "gs26-raster-tiles";
    // Its own stacking context: the levels' z-index stays under the markers and the badge.
    tileLayer.style.zIndex = "0";
    container.appendChild(tileLayer);

    const overlay = document.createElement("div");
    overlay.style.position = "absolute";
    overlay.style.inset = "0";
    overlay.style.pointerEvents = "none";
    container.appendChild(overlay);

    const badge = document.createElement("div");
    badge.textContent = RASTER_FALLBACK_BADGE_TEXT;
    badge.style.position = "absolute";
    badge.style.left = "10px";
    badge.style.top = "10px";
    badge.style.padding = "4px 8px";
    badge.style.borderRadius = "999px";
    badge.style.border = "1px solid rgba(191, 219, 254, 0.75)";
    badge.style.background = "rgba(15, 23, 42, 0.72)";
    badge.style.color = "#dbeafe";
    badge.style.fontSize = "11px";
    badge.style.fontWeight = "800";
    badge.style.letterSpacing = "0.04em";
    overlay.appendChild(badge);
    const scale = new PlainScaleControl().onAdd();
    scale.style.cssText = "position:absolute;left:0;bottom:0;";
    overlay.appendChild(scale);
    layers = container.__gs26RasterLayers = {tileLayer, overlay, badge, gridLayer, scale: plainScaleControl, levels: new Map(), tiles: new Map()};
    installRasterFallbackControls(container);
    }
    const {overlay} = layers;
    // Keep decoded tile images alive across telemetry updates and dragging.
    for (const marker of layers.markers || []) marker.remove();
    layers.markers = [];

    // The level drawn; until its tiles have loaded, the last complete level stays under it, scaled.
    const z = rasterTileZoom(view.zoom);
    if (layers.currentLevel !== z) { layers.previousLevel = layers.currentLevel; layers.currentLevel = z; }
    const loaded = drawRasterLevel(layers, view, z);
    if (loaded) layers.previousLevel = null;
    for (const [levelZ, level] of layers.levels) {
        if (levelZ === z) { level.el.style.zIndex = "1"; continue; }
        if (levelZ === layers.previousLevel) { drawRasterLevel(layers, view, levelZ); level.el.style.zIndex = "0"; continue; }
        level.el.remove();
        layers.levels.delete(levelZ);
    }
    // All the images on the map, for the missing-tile refresh (01_tile_cache.js).
    layers.tiles = new Map();
    for (const level of layers.levels.values()) for (const [key, img] of level.tiles) layers.tiles.set(key, img);
    container.dataset && (container.dataset.rasterZoom = view.zoom.toFixed(4), container.dataset.rasterBearing = view.bearing.toFixed(3), container.dataset.rasterTileZoom = String(z));

    const project = (lat, lon) => rasterFallbackProject(view, lat, lon);
    drawRasterFallbackGrid(layers, view, width, height, project);
    const addMarkerIfVisible = (latLng, label, color, station) => {
        if (!Array.isArray(latLng)) return;
        const [left, top] = project(latLng[0], latLng[1]);
        if (left < -24 || left > width + 24 || top < -24 || top > height + 24) return;
        createRasterFallbackMarker(overlay, label, color, left, top, station);
        layers.markers.push(overlay.lastChild);
    };

    const overlaySvg = rasterFallbackOverlaySvg(project, width, height);
    if (overlaySvg) {
        overlay.appendChild(overlaySvg);
        layers.markers.push(overlaySvg);
    }
    // Only the layers shown (13_layers.js).
    const show = shownOverlaySourceParts();
    for (const station of show.stations) {
        addMarkerIfVisible(station.latLng, STATION_LABELS[station.role], "#0f766e", station);
    }
    if (show.rocket) addMarkerIfVisible(lastRocketLatLng, "🚀", "#fca5a5");
    if (show.me) addMarkerIfVisible(currentUserAnchorLatLng(), "🧍", "#93c5fd");
    updateRasterFallbackControls();
}

/** The plain grid under the fallback's tiles, and its scale bar (a 256 px world tile is MapLibre's zoom - 1). */
function drawRasterFallbackGrid(layers, view, width, height, project) {
    const svg = layers.gridLayer;
    if (!svg) return;
    const theme = plainBaseTheme();
    const step = plainGridStep(view.lat, view.zoom - 1, plainDistanceMetric());
    if (layers.scale && step) layers.scale.update(step);
    if (!step) {
        svg.innerHTML = "";
        return;
    }
    const halfM = Math.hypot(width, height) / 2 * plainMetersPerPixel(view.lat, view.zoom - 1) + step.stepM;
    const dLat = halfM / PLAIN_M_PER_DEG_LAT, dLon = halfM / (PLAIN_M_PER_DEG_LAT * Math.max(0.01, Math.cos(view.lat * Math.PI / 180)));
    const lines = plainGridFeatures(view.lon - dLon, view.lat - dLat, view.lon + dLon, view.lat + dLat, step.stepM);
    let d = "";
    for (const f of lines) {
        const [a, b] = f.geometry.coordinates;
        const p = project(a[1], a[0]), q = project(b[1], b[0]);
        d += `M${p[0].toFixed(1)} ${p[1].toFixed(1)}L${q[0].toFixed(1)} ${q[1].toFixed(1)}`;
    }
    svg.innerHTML = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" style="position:absolute;inset:0">`
        + `<path d="${d}" fill="none" stroke="${theme.grid}" stroke-opacity="${theme.gridOpacity}" stroke-width="1"/></svg>`;
}

/** The fallback's locate, compass and zoom buttons show the map's state (as MapLibre's do). */
function updateRasterFallbackControls() {
    if (!usingRasterFallback()) return;
    const container = document.getElementById("ground-map");
    const controls = container && container.__gs26RasterControls;
    if (!controls) return;
    applyLocateButtonMode(controls.locate, centerControlMode());
    const rotated = shouldShowNorthControl();
    controls.north.hidden = !rotated;
    if (controls.northIcon) controls.northIcon.style.transform = `rotate(${-mapBearingDeg}deg)`;
    const zoom = clampRasterZoom(rasterFallbackZoom);
    setZoomButtonState(controls.zoomIn, zoom < rasterFallbackMaxZoom() - WHEEL_ZOOM_LIMIT_EPSILON, "Zoom In");
    setZoomButtonState(controls.zoomOut, zoom > effectiveMinZoom() + WHEEL_ZOOM_LIMIT_EPSILON, "Zoom Out");
}

/** A pan, a turn or a tilt began: following ends, as on the 2D map (zooming keeps it). */
function releaseRasterFollow() {
    mapMovedByViewer = true;
    if (followUserEnabled || orientationMode === "user") disableFollowUserFromMapInteraction();
}

/** The fallback's gesture steps, in container pixels (all of them redraw on the next frame). */
const rasterGestures = {
    view(container) {
        const width = Math.max(256, Math.round(container.clientWidth || 0)), height = Math.max(256, Math.round(container.clientHeight || 0));
        return rasterFallbackView(width, height);
    },
    /** The ground under `from` moves to `to`. */
    pan(container, from, to) {
        const view = this.view(container), ground = rasterFallbackUnproject(view, from[0], from[1]);
        rasterPlaceGroundAt(view, ground, to, view.zoom, view.bearing);
    },
    /** Zoom to `zoom` about p; while following, about the middle (the viewer stays there). */
    zoomAround(container, p, zoom) {
        const view = this.view(container), next = clampRasterZoom(zoom);
        if (rasterFollowTarget() || !p) { rasterFallbackZoom = next; return; }
        rasterPlaceGroundAt(view, rasterFallbackUnproject(view, p[0], p[1]), p, next, view.bearing);
    },
    /** Turn by deg (the bearing rises: the map turns anticlockwise) about p (the middle when none). */
    turnAround(container, p, deg) {
        const view = this.view(container), at = p || [view.width / 2, view.height / 2];
        if (orientationMode !== "manual") { orientationMode = "manual"; pendingUserUpRealign = false; }
        rasterPlaceGroundAt(view, rasterFallbackUnproject(view, at[0], at[1]), at, view.zoom, view.bearing + deg);
    },
    /** A pinch or twist step from the fingers' last positions to now: about the midpoint, which slides with them. */
    twoFinger(container, prev, now, zoom, rotate) {
        const view = this.view(container), m = rasterFingerMotion(prev, now);
        const nextZoom = zoom ? clampRasterZoom(view.zoom + Math.log2(Math.max(1, m.to.d) / Math.max(1, m.from.d))) : view.zoom;
        // The map turns with the fingers (a clockwise twist turns it clockwise: the bearing falls).
        const nextBearing = rotate ? view.bearing - m.turn * 180 / Math.PI : view.bearing;
        if (rotate && orientationMode !== "manual") { orientationMode = "manual"; pendingUserUpRealign = false; }
        if (rasterFollowTarget() && !rotate) { rasterFallbackZoom = nextZoom; return; }
        rasterPlaceGroundAt(view, rasterFallbackUnproject(view, m.from.mid[0], m.from.mid[1]), m.to.mid, nextZoom, nextBearing);
    },
};

/** Midpoints, spacings and the twist (radians, clockwise positive) of two fingers from `from` to `to`. */
function rasterFingerMotion(from, to) {
    const pair = f => ({mid: [(f[0][0] + f[1][0]) / 2, (f[0][1] + f[1][1]) / 2], d: Math.hypot(f[1][0] - f[0][0], f[1][1] - f[0][1]), angle: Math.atan2(f[1][1] - f[0][1], f[1][0] - f[0][0])});
    const p = pair(from), q = pair(to);
    return {from: p, to: q, turn: Math.atan2(Math.sin(q.angle - p.angle), Math.cos(q.angle - p.angle))};
}

/** What joins a decided two-finger gesture (as the 3D view's twoFingerJoins): a zoom past a 7% spread, a turn past 25 px of arc. */
function rasterFingerJoins(from, to) {
    const m = rasterFingerMotion(from, to);
    return {zoom: Math.abs(Math.log2(Math.max(1, m.to.d) / Math.max(1, m.from.d))) >= RASTER_ZOOM_JOIN_LOG2, rotate: Math.abs(m.turn) * Math.min(m.from.d, m.to.d) / 2 >= RASTER_ROTATE_JOIN_PX};
}

/** The release velocity of a pan ([vx, vy] px/ms) from samples [[ms, x, y], ...]; null when too slow or rested. */
function rasterReleaseVelocity(samples, nowMs) {
    if (!samples || !samples.length) return null;
    const last = samples[samples.length - 1];
    if (nowMs - last[0] > RASTER_FLING.restMs) return null;
    const first = samples.find(s => last[0] - s[0] <= RASTER_FLING.sampleMs) || last, dt = last[0] - first[0];
    if (!(dt > 0)) return null;
    let vx = (last[1] - first[1]) / dt, vy = (last[2] - first[2]) / dt;
    const speed = Math.hypot(vx, vy);
    if (!(speed >= RASTER_FLING.minSpeed)) return null;
    if (speed > RASTER_FLING.maxSpeed) { vx *= RASTER_FLING.maxSpeed / speed; vy *= RASTER_FLING.maxSpeed / speed; }
    return [vx, vy];
}

function installRasterFallbackControls(container) {
    container.style.touchAction = "none";
    container.style.cursor = "grab";
    container.tabIndex = 0;
    container.setAttribute("role", "application");
    container.setAttribute("aria-label", "Map: drag to move it, pinch or scroll to zoom, twist two fingers to turn, double-tap to zoom in, tap with two fingers to zoom out. Right-drag or Ctrl-drag turns. Arrow keys move, Shift+arrows turn, plus and minus zoom.");
    let frame = null, anim = null;
    const redraw = () => {
        if (frame !== null) return;
        frame = requestAnimationFrame(() => { frame = null; renderRasterFallbackMap(); });
    };
    const now = () => performance.now();
    const stamp = e => (Number.isFinite(e.timeStamp) && e.timeStamp > 0 ? e.timeStamp : now());
    const local = e => {
        const r = container.getBoundingClientRect ? container.getBoundingClientRect() : {};
        return [Number(e.clientX) - (r.left || 0), Number(e.clientY) - (r.top || 0)];
    };
    const settle = () => {
        rememberRasterFallbackView();
        syncWindowMapControlState();
        persistMapStateSoon();
        updateRasterFallbackControls();
    };
    const stopAnim = () => { if (anim !== null) { cancelAnimationFrame(anim); anim = null; } };
    /** Runs step(ms) each frame (a fling, an eased zoom) until it returns false. */
    const run = step => {
        stopAnim();
        const tick = () => {
            anim = null;
            if (!usingRasterFallback()) return;
            const more = step(now());
            renderRasterFallbackMap();
            if (more) anim = requestAnimationFrame(tick); else settle();
        };
        anim = requestAnimationFrame(tick);
    };
    /** An eased zoom by `levels` about p (double tap, two-finger tap, the zoom buttons). */
    const zoomEased = (p, levels) => {
        const t0 = now(), target = clampRasterZoom(clampRasterZoom(rasterFallbackZoom) + levels);
        let done = 0;
        run(ms => {
            const t = Math.min(1, (ms - t0) / RASTER_ZOOM_EASE_MS), e = 1 - Math.pow(1 - t, 3);
            rasterGestures.zoomAround(container, p, t < 1 ? clampRasterZoom(rasterFallbackZoom) + levels * (e - done) : target);
            done = e;
            return t < 1 && rasterFallbackZoom !== target;
        });
    };
    const fling = (at, v) => {
        const t0 = now();
        let off = [0, 0];
        run(ms => {
            const t = ms - t0, k = RASTER_FLING.tauMs * (1 - Math.exp(-Math.max(0, t) / RASTER_FLING.tauMs)), next = [v[0] * k, v[1] * k];
            rasterGestures.pan(container, [at[0] + off[0], at[1] + off[1]], [at[0] + next[0], at[1] + next[1]]);
            off = next;
            return Math.hypot(v[0], v[1]) * Math.exp(-t / RASTER_FLING.tauMs) > RASTER_FLING.stopSpeed;
        });
    };

    // One pointer: {id, kind: pan | rotate | tapzoom, start, t0, samples, moved, multi, second, twoTap}.
    // Two: {start, prev, mode, zoom, rotate, t0, moved, tap}.
    const pointers = new Map();
    let drag = null, pair = null, lastTap = null, wheelMode = null, wheelAt = -1e9;
    const startDrag = (id, at, ms, kind, extra = {}) => ({id, kind, start: at.slice(), t0: ms, samples: [[ms, at[0], at[1]]], moved: false, ...extra});
    container.addEventListener("pointerdown", event => {
        if (event.target && event.target.closest && event.target.closest("button")) return;
        if (event.pointerType === "mouse" && event.button !== undefined && event.button !== 0 && event.button !== 2) return;
        stopAnim();
        try { container.focus && container.focus({preventScroll: true}); } catch (e) {}
        container.setPointerCapture && container.setPointerCapture(event.pointerId);
        const at = local(event), ms = stamp(event);
        pointers.set(event.pointerId, at);
        if (pointers.size === 1) {
            const type = event.pointerType || "mouse";
            const second = !!lastTap && lastTap.type === type && ms - lastTap.t <= RASTER_DOUBLE_TAP_MS && Math.hypot(at[0] - lastTap.x, at[1] - lastTap.y) <= RASTER_DOUBLE_TAP_PX;
            // Right- or Ctrl-drag turns; a second tap held on a touch screen zooms.
            const kind = event.button === 2 || event.ctrlKey ? "rotate" : second && type !== "mouse" ? "tapzoom" : "pan";
            drag = startDrag(event.pointerId, at, ms, kind, {second, type});
            if (!second) lastTap = null;
            container.style.cursor = "grabbing";
        } else if (pointers.size === 2) {
            const f = [...pointers.values()].map(p => p.slice());
            pair = {start: f, prev: f, mode: null, zoom: false, rotate: false, t0: ms, moved: false, tap: !!drag && !drag.moved && ms - drag.t0 < RASTER_TAP_MAX_MS};
            if (drag) drag.multi = true;
            lastTap = null;
        }
    });
    container.addEventListener("pointermove", event => {
        if (!pointers.has(event.pointerId)) return;
        const prev = pointers.get(event.pointerId), at = local(event);
        pointers.set(event.pointerId, at);
        if (pointers.size >= 2) {
            if (!pair) return;
            const nowPoints = [...pointers.values()].slice(0, 2).map(p => p.slice());
            if (nowPoints.some((p, i) => Math.hypot(p[0] - pair.start[i][0], p[1] - pair.start[i][1]) > RASTER_TAP_SLOP_PX)) pair.moved = true;
            // Undecided, nothing moves; once decided, the motion so far is applied, so none is lost.
            const settled = (() => {
                const moved = pair.start.map((p, i) => Math.hypot(nowPoints[i][0] - p[0], nowPoints[i][1] - p[1]));
                return (moved[0] > 0 && moved[1] > 0) || Math.max(...moved) >= 3 * TWO_TOUCH_DECIDE_PX;
            })();
            if (!pair.mode && settled) pair.mode = twoTouchIntent(pair.start, nowPoints);
            if (!pair.mode) return;
            if (pair.mode !== "tilt") {
                const joins = rasterFingerJoins(pair.start, nowPoints);
                pair.zoom = pair.zoom || pair.mode === "zoom" || joins.zoom;
                pair.rotate = pair.rotate || pair.mode === "rotate" || joins.rotate;
                if (pair.mode === "pan" || pair.rotate) releaseRasterFollow();
                rasterGestures.twoFinger(container, pair.prev, nowPoints, pair.zoom, pair.rotate);
            }
            pair.prev = nowPoints;
        } else if (drag && drag.id === event.pointerId) {
            const dx = at[0] - prev[0], dy = at[1] - prev[1], ms = stamp(event);
            if (!dx && !dy) return;
            drag.samples.push([ms, at[0], at[1]]);
            if (drag.samples.length > 32) drag.samples.splice(0, 16);
            if (Math.hypot(at[0] - drag.start[0], at[1] - drag.start[1]) > RASTER_TAP_SLOP_PX) drag.moved = true;
            if (drag.kind === "rotate") { releaseRasterFollow(); rasterGestures.turnAround(container, null, dx * RASTER_DRAG_ROTATE_DEG_PER_PX); }
            // A double tap held: dragging down zooms in about where it was tapped.
            else if (drag.kind === "tapzoom") { if (drag.moved) { mapMovedByViewer = true; rasterGestures.zoomAround(container, drag.start, clampRasterZoom(rasterFallbackZoom) + dy / RASTER_TAP_DRAG_PX_PER_LEVEL); } }
            else { releaseRasterFollow(); rasterGestures.pan(container, prev, at); }
        } else return;
        redraw();
    });
    const up = (event, cancelled) => {
        if (!pointers.has(event.pointerId)) return;
        const at = pointers.get(event.pointerId), ms = stamp(event);
        pointers.delete(event.pointerId);
        if (!pointers.size) container.style.cursor = "grab";
        if (pair) {
            // A two-finger tap zooms out once both fingers are up (nothing decided, nothing moved, quick).
            const twoTap = !cancelled && pair.tap && !pair.mode && !pair.moved && ms - pair.t0 < RASTER_TAP_MAX_MS
                ? {mid: [(pair.start[0][0] + pair.start[1][0]) / 2, (pair.start[0][1] + pair.start[1][1]) / 2], t0: pair.t0} : null;
            if (pointers.size === 1) {
                // The finger left goes on panning; no tap or fling comes of it.
                const [id, rest] = [...pointers.entries()][0];
                drag = {...startDrag(id, rest, ms, "pan"), multi: true, twoTap};
            } else if (!pointers.size) drag = null;
            if (pointers.size < 2) pair = null;
            settle();
            return;
        }
        if (pointers.size || !drag || drag.id !== event.pointerId) { if (!pointers.size) drag = null; return; }
        const d = drag;
        drag = null;
        if (cancelled) { settle(); return; }
        const quick = !d.moved && ms - d.t0 < RASTER_TAP_MAX_MS;
        if (d.twoTap) { if (quick && ms - d.twoTap.t0 < RASTER_TAP_MAX_MS) zoomEased(d.twoTap.mid, -1); return; }
        if (d.multi) { settle(); return; }
        if (d.second && quick && d.kind !== "rotate") {
            // Double tap (or double click): zoom in one level at the point.
            lastTap = null;
            zoomEased(d.start, 1);
            return;
        }
        if (quick && d.kind === "pan") { lastTap = {x: at[0], y: at[1], t: ms, type: d.type}; return; }
        lastTap = null;
        const v = d.kind === "pan" && d.moved ? rasterReleaseVelocity(d.samples, ms) : null;
        if (v) fling(at, v); else settle();
    };
    container.addEventListener("pointerup", event => up(event, false));
    container.addEventListener("pointercancel", event => up(event, true));
    container.addEventListener("contextmenu", event => event.preventDefault && event.preventDefault());
    container.addEventListener("wheel", event => {
        if (event.preventDefault) event.preventDefault();
        stopAnim();
        const dx = wheelDeltaPixels(event, event.deltaX || 0), dy = wheelDeltaPixels(event, event.deltaY || 0), ms = stamp(event);
        // A scroll gesture keeps what it started as (zoom or turn) until it pauses, as on the 2D map.
        if (!wheelMode || ms - wheelAt > 300) wheelMode = !event.ctrlKey && (event.shiftKey ? Math.abs(dy) >= 1 : horizontalWheelDominates(dx, dy)) ? "rotate" : "zoom";
        wheelAt = ms;
        if (wheelMode === "rotate") {
            releaseRasterFollow();
            rasterGestures.turnAround(container, null, (event.shiftKey ? dy : dx) * WHEEL_ROTATE_DEG_PER_PIXEL);
        } else {
            mapMovedByViewer = true;
            const p = Number.isFinite(event.clientX) ? local(event) : null;
            rasterGestures.zoomAround(container, p, clampRasterZoom(rasterFallbackZoom) - dy / (event.ctrlKey ? RASTER_PINCH_WHEEL_PX_PER_LEVEL : RASTER_WHEEL_PX_PER_LEVEL));
        }
        renderRasterFallbackMap();
        settle();
    }, {passive: false});
    container.addEventListener("keydown", event => {
        // As MapLibre's keyboard: arrows pan 100 px, Shift+arrows turn 15 degrees, + and - zoom a level.
        const arrows = {ArrowLeft: [100, 0], ArrowRight: [-100, 0], ArrowUp: [0, 100], ArrowDown: [0, -100]}, move = arrows[event.key];
        const view = rasterGestures.view(container), c = [view.width / 2, view.height / 2];
        if (move && event.shiftKey) {
            if (event.key === "ArrowUp" || event.key === "ArrowDown") return;
            releaseRasterFollow();
            rasterGestures.turnAround(container, null, event.key === "ArrowRight" ? 15 : -15);
        } else if (move) {
            releaseRasterFollow();
            rasterGestures.pan(container, c, [c[0] + move[0], c[1] + move[1]]);
        } else if (event.key === "+" || event.key === "=") rasterFallbackZoom = clampRasterZoom(Math.round(clampRasterZoom(rasterFallbackZoom)) + 1);
        else if (event.key === "-") rasterFallbackZoom = clampRasterZoom(Math.round(clampRasterZoom(rasterFallbackZoom)) - 1);
        else return;
        if (event.preventDefault) event.preventDefault();
        stopAnim();
        renderRasterFallbackMap();
        settle();
    });
    // Heading up turns the map as the heading changes.
    try {
        window.addEventListener("gs26-user-heading", () => { if (usingRasterFallback() && followUserEnabled && orientationMode === "user") redraw(); });
    } catch (e) {}

    // The 2D map's controls, top right: zoom, locate (off -> follow -> heading up -> off), compass.
    const bar = document.createElement("div");
    bar.className = "gs26-raster-controls";
    bar.style.cssText = "position:absolute;right:10px;top:calc(var(--gs26-map-ctrl-top,0px) + 10px);z-index:3;display:flex;flex-direction:column;align-items:flex-end;gap:10px";
    const group = (...buttons) => {
        const g = document.createElement("div");
        g.className = "gs26-map-zoom-controls";
        g.style.cssText = "display:flex;flex-direction:column";
        for (const b of buttons) g.appendChild(b);
        bar.appendChild(g);
        return g;
    };
    const button = (className, label, html, onClick) => {
        const b = document.createElement("button");
        b.type = "button";
        b.className = className;
        b.title = label;
        b.setAttribute("aria-label", label);
        b.innerHTML = html;
        b.addEventListener("pointerdown", event => event.stopPropagation && event.stopPropagation());
        b.addEventListener("click", event => {
            if (event.preventDefault) event.preventDefault();
            if (event.stopPropagation) event.stopPropagation();
            if (b.disabled) return;
            onClick();
        });
        return b;
    };
    // The zoom buttons zoom a whole level about the middle and keep following, as MapLibre's.
    const zoomButton = delta => () => {
        const target = clampRasterZoom((delta > 0 ? Math.floor(clampRasterZoom(rasterFallbackZoom) + WHEEL_ZOOM_LIMIT_EPSILON) : Math.ceil(clampRasterZoom(rasterFallbackZoom) - WHEEL_ZOOM_LIMIT_EPSILON)) + delta);
        zoomEased(null, target - clampRasterZoom(rasterFallbackZoom));
    };
    const zoomIn = button("gs26-raster-zoom-in", "Zoom In", "+", zoomButton(1));
    const zoomOut = button("gs26-raster-zoom-out", "Zoom Out", "−", zoomButton(-1));
    group(zoomIn, zoomOut);
    const locate = button("gs26-map-center-control", locateLabel("idle", false), `<span class="gs26-map-center-control-icon" aria-hidden="true">${locateIconFor("idle")}</span>`, () => {
        stopAnim();
        activateLocateControl();
        renderRasterFallbackMap();
        settle();
    });
    group(locate);
    const north = button("gs26-map-north-control", "Reset North Up", "<span class=\"gs26-map-north-control-icon\" aria-hidden=\"true\"></span>", () => {
        stopAnim();
        setGroundMapOrientationMode("north");
        renderRasterFallbackMap();
        settle();
    });
    north.hidden = true;
    group(north);
    container.appendChild(bar);
    container.__gs26RasterControls = {bar, zoomIn, zoomOut, locate, north, northIcon: north.firstChild || null, stop: stopAnim};
}

function activateRasterFallback(reason, centerLat, centerLon, zoom) {
    rasterFallbackActive = true;
    rasterFallbackReason = String(reason || "Map renderer fallback active.");
    rasterFallbackCenterLat = Number.isFinite(centerLat) ? centerLat : rasterFallbackCenterLat;
    rasterFallbackCenterLon = Number.isFinite(centerLon) ? centerLon : rasterFallbackCenterLon;
    rasterFallbackZoom = Number.isFinite(zoom) ? zoom : rasterFallbackZoom;
    try {
        window.__gs26_map_fallback_mode = "raster";
    } catch (e) {
    }
    renderRasterFallbackMap();
}

function addOverlayControls() {
    if (!groundMap || mapNavigationControl) return;
    const maplibre = getMapLibre();
    mapNavigationControl = new maplibre.NavigationControl({
        showZoom: true, showCompass: false, visualizePitch: false,
    });
    groundMap.addControl(mapNavigationControl, "top-right");
    installImmediateZoomButtonHandlers();

    class CenterOnUserControl {
        onAdd() {
            const container = document.createElement("div");
            container.className = "maplibregl-ctrl maplibregl-ctrl-group";

            const button = document.createElement("button");
            button.type = "button";
            button.className = "gs26-map-center-control";
            button.innerHTML = '<span class="gs26-map-center-control-icon" aria-hidden="true"></span>';
            applyLocateButtonMode(button, "idle");
            button.addEventListener("click", safeMapCallback("center control click", (event) => {
                event.preventDefault();
                activateLocateControl();
            }));

            container.appendChild(button);
            this._container = container;
            this._button = button;
            updateCenterControlAppearance();
            return container;
        }

        onRemove() {
            if (this._container && this._container.parentNode) {
                this._container.parentNode.removeChild(this._container);
            }
            this._container = null;
            this._button = null;
        }
    }

    class NorthIndicatorControl {
        onAdd() {
            const container = document.createElement("div");
            container.className = "maplibregl-ctrl maplibregl-ctrl-group";

            const button = document.createElement("button");
            button.type = "button";
            button.className = "gs26-map-north-control";
            button.hidden = true;
            button.title = "Reset North Up";
            button.setAttribute("aria-label", "Reset North Up");
            button.innerHTML = '<span class="gs26-map-north-control-icon" aria-hidden="true"></span>';
            button.addEventListener("click", safeMapCallback("north control click", (event) => {
                event.preventDefault();
                setGroundMapOrientationMode("north");
                updateNorthControlAppearance();
            }));

            container.appendChild(button);
            this._container = container;
            this._button = button;
            this._icon = button.querySelector(".gs26-map-north-control-icon");
            updateNorthControlAppearance();
            return container;
        }

        onRemove() {
            if (this._container && this._container.parentNode) {
                this._container.parentNode.removeChild(this._container);
            }
            this._container = null;
            this._button = null;
            this._icon = null;
        }
    }

    mapCenterControl = new CenterOnUserControl();
    groundMap.addControl(mapCenterControl, "top-right");
    mapNorthControl = new NorthIndicatorControl();
    groundMap.addControl(mapNorthControl, "top-right");
    groundMap.addControl(new PlainScaleControl(), "bottom-left");
    applyPlainBaseTheme();
}

