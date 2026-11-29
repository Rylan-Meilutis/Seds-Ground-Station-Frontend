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

function makeMapStyle(tilesUrl, effectiveMaxNativeZoom) {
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
                "background-color": MAP_BACKGROUND_COLOR,
            },
        }, {
            id: GRATICULE_LAYER_ID, type: "line", source: GRATICULE_SOURCE_ID, paint: {
                "line-color": "#334155", "line-width": 1, "line-opacity": 0.8,
            },
        }, {
            id: TILE_LAYER_ID, type: "raster", source: TILE_SOURCE_ID, paint: {
                "raster-opacity": 1,
            },
        }, {
            id: GUIDE_LAYER_ID,
            type: "line",
            source: OVERLAY_SOURCE_ID,
            filter: ["==", ["get", "role"], OVERLAY_ROLE_GUIDE],
            paint: {
                "line-color": "#ef4444", "line-width": 3, "line-opacity": 0.95,
            },
        }, ...mapOverlayLayerSpecs(), {
            id: SIM_TRACK_LAYER_ID,
            type: "line",
            source: OVERLAY_SOURCE_ID,
            filter: ["all", ["==", ["geometry-type"], "LineString"], ["==", ["get", "role"], OVERLAY_ROLE_SIM_TRACK]],
            paint: {
                "line-color": SIM_TRACK_COLOR, "line-width": 3, "line-opacity": 0.9, "line-dasharray": [2, 1.5],
            },
        }, {
            id: SIM_TRACK_HEAD_LAYER_ID,
            type: "circle",
            source: OVERLAY_SOURCE_ID,
            filter: ["all", ["==", ["geometry-type"], "Point"], ["==", ["get", "role"], OVERLAY_ROLE_SIM_TRACK]],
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

function renderRasterFallbackMap() {
    if (!usingRasterFallback()) return;
    const container = document.getElementById("ground-map");
    if (!container) return;
    const width = Math.max(256, Math.round(container.clientWidth || 0));
    const height = Math.max(256, Math.round(container.clientHeight || 0));
    const zoom = Math.max(effectiveMinZoom(), Math.min(currentMaxZoom || DEFAULT_MAX_NATIVE_ZOOM, Math.floor(Number(rasterFallbackZoom) || DEFAULT_MAP_ZOOM)));
    const centerLat = Number.isFinite(rasterFallbackCenterLat)
        ? rasterFallbackCenterLat
        : (lastMapView && Number.isFinite(lastMapView.lat) ? lastMapView.lat : DEFAULT_MAP_CENTER_LAT);
    const centerLon = Number.isFinite(rasterFallbackCenterLon)
        ? rasterFallbackCenterLon
        : (lastMapView && Number.isFinite(lastMapView.lon) ? lastMapView.lon : DEFAULT_MAP_CENTER_LON);
    rasterFallbackCenterLat = clampLat(centerLat);
    rasterFallbackCenterLon = clampLon(centerLon);
    rasterFallbackZoom = zoom;
    rememberRasterFallbackView();

    let layers = container.__gs26RasterLayers;
    if (!layers) {
    container.innerHTML = "";
    container.style.position = "relative";
    container.style.overflow = "hidden";
    container.style.background = "#0b1220";

    const tileLayer = document.createElement("div");
    tileLayer.style.position = "absolute";
    tileLayer.style.inset = "0";
    tileLayer.style.overflow = "hidden";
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
    layers = container.__gs26RasterLayers = {tileLayer, overlay, badge, tiles: new Map()};
    installRasterFallbackControls(container);
    }
    const {tileLayer, overlay, badge} = layers;
    // Keep decoded tile images alive across telemetry updates and dragging.
    for (const marker of layers.markers || []) marker.remove();
    layers.markers = [];
    const needed = new Set();

    const centerWorld = latLonToWorldPointAtZoom(rasterFallbackCenterLat, rasterFallbackCenterLon, zoom);
    const topLeftX = centerWorld.x - (width / 2);
    const topLeftY = centerWorld.y - (height / 2);
    const scale = Math.pow(2, zoom);
    const startTileX = Math.floor(topLeftX / 256);
    const endTileX = Math.floor((topLeftX + width) / 256);
    const startTileY = Math.floor(topLeftY / 256);
    const endTileY = Math.floor((topLeftY + height) / 256);

    for (let tileX = startTileX; tileX <= endTileX; tileX += 1) {
        for (let tileY = startTileY; tileY <= endTileY; tileY += 1) {
            if (tileY < 0 || tileY >= scale) continue;
            const wrappedTileX = ((tileX % scale) + scale) % scale;
            const url = resolveTileUrl(zoom, wrappedTileX, tileY);
            if (!url) continue;
            needed.add(url);
            let img = layers.tiles.get(url);
            if (!img) {
            img = document.createElement("img");
            img.onerror = scheduleMissingTileRefresh;
            img.src = url;
            img.alt = "";
            img.draggable = false;
            img.loading = "eager";
            img.decoding = "async";
            img.style.position = "absolute";
            img.style.left = `${Math.round((tileX * 256) - topLeftX)}px`;
            img.style.top = `${Math.round((tileY * 256) - topLeftY)}px`;
            img.style.width = "256px";
            img.style.height = "256px";
            img.style.objectFit = "cover";
            img.style.userSelect = "none";
            tileLayer.appendChild(img);
            layers.tiles.set(url, img);
            }
            img.style.left = `${Math.round((tileX * 256) - topLeftX)}px`;
            img.style.top = `${Math.round((tileY * 256) - topLeftY)}px`;
        }
    }
    for (const [url, img] of layers.tiles) {
        if (!needed.has(url)) { img.remove(); layers.tiles.delete(url); }
    }

    const addMarkerIfVisible = (latLng, label, color, station) => {
        if (!Array.isArray(latLng)) return;
        const point = latLonToWorldPointAtZoom(latLng[0], latLng[1], zoom);
        const left = point.x - topLeftX;
        const top = point.y - topLeftY;
        if (left < -24 || left > width + 24 || top < -24 || top > height + 24) return;
        createRasterFallbackMarker(overlay, label, color, left, top, station);
        layers.markers.push(overlay.lastChild);
    };

    const overlaySvg = rasterFallbackOverlaySvg((lat, lon) => {
        const point = latLonToWorldPointAtZoom(lat, lon, zoom);
        return [point.x - topLeftX, point.y - topLeftY];
    }, width, height);
    if (overlaySvg) {
        overlay.appendChild(overlaySvg);
        layers.markers.push(overlaySvg);
    }
    for (const station of stationMarkers) {
        addMarkerIfVisible(station.latLng, STATION_LABELS[station.role], "#0f766e", station);
    }
    addMarkerIfVisible(lastRocketLatLng, "🚀", "#fca5a5");
    addMarkerIfVisible(currentUserAnchorLatLng(), "🧍", "#93c5fd");
}

function installRasterFallbackControls(container) {
    container.style.touchAction = "none";
    container.style.cursor = "grab";
    container.tabIndex = 0;
    container.setAttribute("aria-label", "Map: drag to pan; scroll or use plus and minus to zoom");
    let drag = null, frame = null;
    const redraw = () => {
        if (frame !== null) return;
        frame = requestAnimationFrame(() => { frame = null; renderRasterFallbackMap(); });
    };
    const zoomBy = (delta) => {
        rasterFallbackZoom = Math.max(effectiveMinZoom(), Math.min(currentMaxZoom, rasterFallbackZoom + delta));
        renderRasterFallbackMap();
    };
    container.addEventListener("pointerdown", event => {
        if (event.target?.closest?.("button") || (event.button !== undefined && event.button !== 0)) return;
        drag = {x:event.clientX,y:event.clientY,center:latLonToWorldPointAtZoom(rasterFallbackCenterLat,rasterFallbackCenterLon,rasterFallbackZoom)};
        container.setPointerCapture?.(event.pointerId);
        container.style.cursor = "grabbing";
    });
    container.addEventListener("pointermove", event => {
        if (!drag) return;
        [rasterFallbackCenterLat,rasterFallbackCenterLon] = worldPointToLatLonAtZoom(
            drag.center.x-(event.clientX-drag.x),drag.center.y-(event.clientY-drag.y),rasterFallbackZoom);
        redraw();
    });
    const end = () => { drag=null;container.style.cursor="grab"; };
    container.addEventListener("pointerup", end);
    container.addEventListener("pointercancel", end);
    container.addEventListener("lostpointercapture", end);
    container.addEventListener("wheel", event => {event.preventDefault();if(event.deltaY)zoomBy(event.deltaY<0?1:-1);},{passive:false});
    container.addEventListener("keydown", event => {
        if (event.key === "+" || event.key === "=") {event.preventDefault();zoomBy(1);}
        if (event.key === "-") {event.preventDefault();zoomBy(-1);}
    });
    const controls=document.createElement("div");
    controls.className="gs26-map-zoom-controls";
    controls.style.cssText="position:absolute;right:10px;top:10px;z-index:3;display:flex;flex-direction:column";
    for(const [label,delta] of [["Zoom in",1],["Zoom out",-1]]) {
        const button=document.createElement("button");button.type="button";
        button.textContent=delta>0?"+":"−";button.setAttribute("aria-label",label);
        button.title=label;
        button.addEventListener("click",event=>{event.preventDefault();zoomBy(delta);});controls.appendChild(button);
    }
    container.appendChild(controls);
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
            button.title = "Center On Me";
            button.setAttribute("aria-label", "Center On Me");
            button.innerHTML = '<span class="gs26-map-center-control-icon" aria-hidden="true"></span>';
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
}

