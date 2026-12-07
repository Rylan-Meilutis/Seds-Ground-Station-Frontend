function emptyTilePrefetchPlan() {
    return {
        key: "", coords: [], breakdown: {
            userTiles: 0, rocketTiles: 0, combinedTiles: 0,
        },
    };
}

function metersPerDegreeLat() {
    return 111_320.0;
}

function metersPerDegreeLon(lat) {
    const cosLat = Math.cos((lat * Math.PI) / 180.0);
    return Math.max(1.0, 111_320.0 * Math.max(0.01, Math.abs(cosLat)));
}

function distanceMetersBetween(a, b) {
    if (!Array.isArray(a) || !Array.isArray(b)) return Infinity;
    const lat1 = Number(a[0]);
    const lon1 = Number(a[1]);
    const lat2 = Number(b[0]);
    const lon2 = Number(b[1]);
    if (![lat1, lon1, lat2, lon2].every(Number.isFinite)) return Infinity;
    const r = 6371000.0;
    const p1 = lat1 * Math.PI / 180.0;
    const p2 = lat2 * Math.PI / 180.0;
    const dLat = (lat2 - lat1) * Math.PI / 180.0;
    const dLon = (lon2 - lon1) * Math.PI / 180.0;
    const h = Math.sin(dLat / 2.0) ** 2 + Math.cos(p1) * Math.cos(p2) * Math.sin(dLon / 2.0) ** 2;
    return 2.0 * r * Math.atan2(Math.sqrt(h), Math.sqrt(Math.max(0.0, 1.0 - h)));
}

/// The app's one position rule (src/geo_position.rs; validLatLon in the 3D
/// view's replay-scene.js): finite, in range (here also inside Web Mercator's
/// ±85.05°) and not (0, 0), which is what a receiver without a fix reports.
function isUsableLatLng(lat, lon) {
    if (!Number.isFinite(lat) || !Number.isFinite(lon)) return false;
    if (Math.abs(lat) > 85.05112878 || Math.abs(lon) > 180.0) return false;
    return !(Math.abs(lat) < 1e-6 && Math.abs(lon) < 1e-6);
}

function isUsableUserLatLng(lat, lon) {
    return isUsableLatLng(lat, lon);
}

function stabilizeLatLng(stateName, lat, lon) {
    const state = stateName === "rocket" ? rocketGpsStability : userGpsStability;
    const nextState = state || {
        candidate: null, count: 0, accepted: false, acceptedLatLng: null,
    };
    const isUsable = stateName === "user" ? isUsableUserLatLng(lat, lon) : isUsableLatLng(lat, lon);
    if (!isUsable) {
        nextState.candidate = null;
        nextState.count = 0;
        if (stateName === "rocket") rocketGpsStability = nextState; else userGpsStability = nextState;
        return nextState.accepted ? nextState.acceptedLatLng : null;
    }

    const next = [Number(lat), Number(lon)];
    if (nextState.accepted) {
        nextState.acceptedLatLng = next;
        nextState.candidate = next;
        nextState.count = GPS_STABLE_FIX_REQUIRED;
        if (stateName === "rocket") rocketGpsStability = nextState; else userGpsStability = nextState;
        return next;
    }

    const acceptedDistanceM = Array.isArray(nextState.acceptedLatLng) ? distanceMetersBetween(nextState.acceptedLatLng, next) : Infinity;
    if (nextState.accepted && Number.isFinite(acceptedDistanceM) && acceptedDistanceM <= GPS_STABLE_DISTANCE_M) {
        nextState.acceptedLatLng = next;
        nextState.candidate = next;
        nextState.count = GPS_STABLE_FIX_REQUIRED;
        if (stateName === "rocket") rocketGpsStability = nextState; else userGpsStability = nextState;
        return next;
    }

    const candidateDistanceM = Array.isArray(nextState.candidate) ? distanceMetersBetween(nextState.candidate, next) : Infinity;
    if (Number.isFinite(candidateDistanceM) && candidateDistanceM <= GPS_STABLE_DISTANCE_M) {
        nextState.count += 1;
        nextState.candidate = next;
    } else {
        nextState.candidate = next;
        nextState.count = 1;
    }

    if (nextState.count >= GPS_STABLE_FIX_REQUIRED) {
        nextState.accepted = true;
        nextState.acceptedLatLng = next;
        if (stateName === "rocket") rocketGpsStability = nextState; else userGpsStability = nextState;
        return next;
    }

    if (stateName === "rocket") rocketGpsStability = nextState; else userGpsStability = nextState;
    return nextState.accepted ? nextState.acceptedLatLng : null;
}

function latLngOffsetMeters(fromLatLng, toLatLng) {
    if (!Array.isArray(fromLatLng) || !Array.isArray(toLatLng)) return null;
    const fromLat = Number(fromLatLng[0]);
    const fromLon = Number(fromLatLng[1]);
    const toLat = Number(toLatLng[0]);
    const toLon = Number(toLatLng[1]);
    if (![fromLat, fromLon, toLat, toLon].every(Number.isFinite)) return null;
    let lonDiff = clampLon(toLon) - clampLon(fromLon);
    if (lonDiff > 180.0) lonDiff -= 360.0;
    if (lonDiff < -180.0) lonDiff += 360.0;
    const midLat = (fromLat + toLat) * 0.5;
    return {
        north: (toLat - fromLat) * metersPerDegreeLat(), east: lonDiff * metersPerDegreeLon(midLat),
    };
}

function latLngFromOffsetMeters(fromLatLng, northM, eastM) {
    if (!Array.isArray(fromLatLng)) return null;
    const lat = Number(fromLatLng[0]);
    const lon = Number(fromLatLng[1]);
    if (![lat, lon, northM, eastM].every(Number.isFinite)) return null;
    const nextLat = clampLat(lat + northM / metersPerDegreeLat());
    const nextLon = clampLon(lon + eastM / metersPerDegreeLon((lat + nextLat) * 0.5));
    return [nextLat, nextLon];
}

function emptyFeatureCollection() {
    return {
        type: "FeatureCollection", features: [],
    };
}

function pointFeatureCollection(latLng) {
    if (!Array.isArray(latLng)) return emptyFeatureCollection();
    return {
        type: "FeatureCollection", features: [{
            type: "Feature", geometry: {
                type: "Point", coordinates: [latLng[1], latLng[0]],
            }, properties: {},
        }],
    };
}

function headingFeatureCollection(latLng, headingDeg) {
    if (!Array.isArray(latLng)) return emptyFeatureCollection();
    const resolvedHeadingDeg = Number.isFinite(headingDeg) ? normalizeAngle(headingDeg) : 0;
    return {
        type: "FeatureCollection", features: [{
            type: "Feature", geometry: {
                type: "Point", coordinates: [latLng[1], latLng[0]],
            }, properties: {bearing: resolvedHeadingDeg},
        }],
    };
}

function stationIconImageId(role, live) {
    return `gs26-station-${role}-${live ? "live" : "saved"}`;
}

function normalizeStationMarkers(list) {
    if (!Array.isArray(list)) return [];
    const out = [];
    for (const entry of list) {
        if (!entry || !Object.prototype.hasOwnProperty.call(STATION_LABELS, entry.role)) continue;
        const lat = Number(entry.lat);
        const lon = Number(entry.lon);
        if (!isUsableLatLng(lat, lon) || out.some(existing => existing.role === entry.role)) continue;
        out.push({role: entry.role, latLng: [lat, lon], live: entry.live === true});
    }
    return out;
}

function stationMarkersDataKey(stations) {
    return stations.map(station => `${station.role}:${station.live ? 1 : 0}:${pointDataKey(station.latLng)}`).join(";") || SOURCE_EMPTY_KEY;
}

function normalizeSimTrack(list) {
    if (!Array.isArray(list)) return [];
    const out = [];
    for (const entry of list) {
        if (!Array.isArray(entry)) continue;
        const lat = Number(entry[0]);
        const lon = Number(entry[1]);
        if (isUsableLatLng(lat, lon)) out.push([lat, lon]);
    }
    return out;
}

function simTrackDataKey(track) {
    if (!Array.isArray(track) || track.length === 0) return SOURCE_EMPTY_KEY;
    return `${track.length}:${pointDataKey(track[0])}:${pointDataKey(track[track.length - 1])}`;
}

/// `show` (13_layers.js shownOverlaySourceParts) leaves out the rocket, the viewer or the guide line a
/// device hid; null draws everything.
function overlayFeatureCollection(rocketLatLng, userLatLng, headingDeg, stations, simTrackPoints, rocketCourse = NaN, show = null) {
    const features = [];
    // No fix is no point: no marker and no guide line from (0, 0) or a missing value.
    if (!Array.isArray(rocketLatLng) || !isUsableLatLng(rocketLatLng[0], rocketLatLng[1])) rocketLatLng = null;
    if (!Array.isArray(userLatLng) || !isUsableUserLatLng(userLatLng[0], userLatLng[1])) userLatLng = null;
    const track = Array.isArray(simTrackPoints) ? simTrackPoints : [];
    if (track.length >= 2) {
        features.push({
            type: "Feature",
            geometry: {type: "LineString", coordinates: track.map(point => [point[1], point[0]])},
            properties: {role: OVERLAY_ROLE_SIM_TRACK},
        });
    }
    if (track.length >= 1) {
        const last = track[track.length - 1];
        features.push({
            type: "Feature",
            geometry: {type: "Point", coordinates: [last[1], last[0]]},
            properties: {role: OVERLAY_ROLE_SIM_TRACK},
        });
    }
    for (const station of Array.isArray(stations) ? stations : []) {
        features.push({
            type: "Feature",
            geometry: {
                type: "Point", coordinates: [station.latLng[1], station.latLng[0]],
            },
            properties: {role: OVERLAY_ROLE_STATION, station: station.role, icon: stationIconImageId(station.role, station.live)},
        });
    }
    if (Array.isArray(rocketLatLng) && (!show || show.rocket)) {
        features.push({
            type: "Feature",
            geometry: {
                type: "Point", coordinates: [rocketLatLng[1], rocketLatLng[0]],
            },
            // Along its course on the map when it has one, else upright on screen.
            properties: {role: OVERLAY_ROLE_ROCKET, course: Number.isFinite(rocketCourse), bearing: Number.isFinite(rocketCourse) ? normalizeAngle(rocketCourse) : 0},
        });
    }
    if (Array.isArray(userLatLng) && (!show || show.me)) {
        features.push({
            type: "Feature",
            geometry: {
                type: "Point", coordinates: [userLatLng[1], userLatLng[0]],
            },
            properties: {role: OVERLAY_ROLE_USER},
        });
        if (Number.isFinite(headingDeg)) {
            features.push({
                type: "Feature",
                geometry: {
                    type: "Point", coordinates: [userLatLng[1], userLatLng[0]],
                },
                properties: {
                    role: OVERLAY_ROLE_USER_HEADING,
                    bearing: normalizeAngle(headingDeg),
                },
            });
        }
    }
    if (Array.isArray(rocketLatLng) && Array.isArray(userLatLng) && (!show || show.guide)) {
        features.push({
            type: "Feature",
            geometry: {
                type: "LineString",
                coordinates: [[userLatLng[1], userLatLng[0]], [rocketLatLng[1], rocketLatLng[0]]],
            },
            properties: {role: OVERLAY_ROLE_GUIDE},
        });
    }
    return {
        type: "FeatureCollection",
        features,
    };
}

function blendLatLngToward(fromLatLng, toLatLng, alpha) {
    if (!Array.isArray(fromLatLng) || !Array.isArray(toLatLng)) return Array.isArray(toLatLng) ? [toLatLng[0], toLatLng[1]] : null;
    const clampedAlpha = Math.max(0.0, Math.min(1.0, Number(alpha) || 0));
    const fromLon = clampLon(fromLatLng[1]);
    let lonDiff = clampLon(toLatLng[1]) - fromLon;
    if (lonDiff > 180.0) lonDiff -= 360.0;
    if (lonDiff < -180.0) lonDiff += 360.0;
    return [clampLat(fromLatLng[0] + (toLatLng[0] - fromLatLng[0]) * clampedAlpha), clampLon(fromLon + lonDiff * clampedAlpha),];
}

function speedLimitedLatLngToward(fromLatLng, toLatLng, maxDistanceM) {
    const distanceM = distanceMetersBetween(fromLatLng, toLatLng);
    if (!Number.isFinite(distanceM)) return Array.isArray(toLatLng) ? [toLatLng[0], toLatLng[1]] : null;
    if (distanceM <= 0.001) return [toLatLng[0], toLatLng[1]];
    const allowedM = Math.max(0.0, Number(maxDistanceM) || 0.0);
    if (allowedM >= distanceM) return [toLatLng[0], toLatLng[1]];
    return blendLatLngToward(fromLatLng, toLatLng, allowedM / distanceM);
}

function createMarkerCanvas(size, draw) {
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext("2d");
    draw(ctx, size);
    return ctx.getImageData(0, 0, size, size);
}

// The rocket and viewer markers, shared with the 3D map (station_ui/rendering/three/map-3d.js draws
// the same path and colours; tests/map-3d.test.mjs checks they stay identical).
const GS26_ROCKET_PATH = "M12 1.5C14.7 3.7 16 7.2 16 11.2V16.4L18.8 19V22.5L15.2 20.6H8.8L5.2 22.5V19L8 16.4V11.2C8 7.2 9.3 3.7 12 1.5Z";
const GS26_ROCKET_FILL = "#f97316", GS26_ROCKET_STROKE = "#0f172a", GS26_ROCKET_WINDOW = "#f8fafc";
const GS26_USER_DOT_FILL = "#2563eb", GS26_USER_DOT_RING = "#f8fafc", GS26_USER_HEADING_FILL = "#3b82f6";

function createUserIconImage() {
    // A blue dot in a white ring (the heading fan is its own rotated image).
    return createMarkerCanvas(48, (ctx, size) => {
        ctx.clearRect(0, 0, size, size);
        const c = size * 0.5;
        ctx.fillStyle = GS26_USER_DOT_RING;
        ctx.beginPath();
        ctx.arc(c, c, 9.5, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = GS26_USER_DOT_FILL;
        ctx.beginPath();
        ctx.arc(c, c, 6.8, 0, Math.PI * 2);
        ctx.fill();
    });
}

function createRocketIconImage() {
    // The rocket glyph pointing up (north at bearing 0), 24-unit path drawn at 2x.
    return createMarkerCanvas(48, (ctx, size) => {
        ctx.clearRect(0, 0, size, size);
        if (typeof Path2D !== "function") {
            ctx.textAlign = "center";
            ctx.textBaseline = "middle";
            ctx.font = "32px system-ui, -apple-system, BlinkMacSystemFont, sans-serif";
            ctx.fillText("🚀", size * 0.5, size * 0.52);
            return;
        }
        const body = new Path2D(GS26_ROCKET_PATH);
        ctx.save();
        ctx.scale(size / 24, size / 24);
        ctx.lineJoin = "round";
        ctx.strokeStyle = GS26_ROCKET_WINDOW;
        ctx.lineWidth = 3.2;
        ctx.stroke(body);
        ctx.fillStyle = GS26_ROCKET_FILL;
        ctx.fill(body);
        ctx.strokeStyle = GS26_ROCKET_STROKE;
        ctx.lineWidth = 1.4;
        ctx.stroke(body);
        ctx.beginPath();
        ctx.arc(12, 9.6, 1.9, 0, Math.PI * 2);
        ctx.fillStyle = GS26_ROCKET_WINDOW;
        ctx.fill();
        ctx.lineWidth = 0.9;
        ctx.stroke();
        ctx.restore();
    });
}

function createHeadingArrowImage() {
    // The heading fan: from the dot's centre towards the heading (up at bearing 0).
    return createMarkerCanvas(64, (ctx, size) => {
        ctx.clearRect(0, 0, size, size);
        const c = size * 0.5;
        ctx.fillStyle = GS26_USER_HEADING_FILL;
        ctx.globalAlpha = 0.38;
        ctx.beginPath();
        ctx.moveTo(c, c);
        ctx.lineTo(c - 10.4, 2.8);
        ctx.arc(c, c, 31, -Math.PI / 2 - 0.34, -Math.PI / 2 + 0.34);
        ctx.closePath();
        ctx.fill();
        ctx.globalAlpha = 1;
    });
}

/** Course (degrees from north) of the rocket's last movement of at least minM metres, or NaN. */
function rocketCourseDeg(points, minM = 5) {
    if (!Array.isArray(points) || points.length < 2) return NaN;
    const last = points[points.length - 1];
    for (let i = points.length - 2; i >= Math.max(0, points.length - 64); i--) {
        const offset = latLngOffsetMeters(points[i], last);
        if (offset && Math.hypot(offset.north, offset.east) >= minM) {
            return normalizeAngle(Math.atan2(offset.east, offset.north) * 180 / Math.PI);
        }
    }
    return NaN;
}

// Live station GPS: solid badge. Saved fallback: dashed amber outline. The role's glyph
// (GS26_STATION_GLYPHS) before its name, as on the 3D map's badges.
const STATION_ICON_SIZE = [80, 32];
function createStationIconImage(label, live, role) {
    const [width, height] = STATION_ICON_SIZE;
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    ctx.clearRect(0, 0, width, height);
    ctx.font = "bold 14px system-ui, -apple-system, BlinkMacSystemFont, sans-serif";
    const glyph = GS26_STATION_GLYPHS[role] && typeof Path2D === "function" ? GS26_STATION_GLYPHS[role] : "";
    const text = Math.ceil(ctx.measureText(label).width || label.length * 8), inner = text + (glyph ? 20 : 0) + 12;
    const w = Math.min(width - 4, Math.max(40, inner)), h = 26, x = (width - w) / 2, y = (height - h) / 2;
    ctx.fillStyle = live ? "#0f766e" : "rgba(15, 23, 42, 0.88)";
    ctx.strokeStyle = live ? "#f8fafc" : "#fbbf24";
    ctx.lineWidth = 2;
    if (!live && typeof ctx.setLineDash === "function") ctx.setLineDash([4, 3]);
    ctx.beginPath();
    ctx.rect(x, y, w, h);
    ctx.fill();
    ctx.stroke();
    if (typeof ctx.setLineDash === "function") ctx.setLineDash([]);
    let tx = width * 0.5;
    if (glyph) {
        // 16 px glyph, stroked like the 3D badge's SVG.
        const gx = x + (w - (16 + 4 + text)) / 2;
        ctx.save();
        ctx.translate(gx, height * 0.5 - 8);
        ctx.scale(16 / 24, 16 / 24);
        ctx.strokeStyle = "#f8fafc";
        ctx.lineWidth = 2.2;
        ctx.lineCap = "round";
        ctx.lineJoin = "round";
        ctx.stroke(new Path2D(glyph));
        ctx.restore();
        tx = gx + 20 + text / 2;
    }
    ctx.fillStyle = "#f8fafc";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(label, tx, height * 0.5 + 1);
    return ctx.getImageData(0, 0, width, height);
}

function ensureMapMarkerImages() {
    if (!groundMap || typeof groundMap.hasImage !== "function" || typeof groundMap.addImage !== "function") return;
    for (const role of Object.keys(STATION_LABELS)) {
        for (const live of [true, false]) {
            const id = stationIconImageId(role, live);
            if (!groundMap.hasImage(id)) {
                groundMap.addImage(id, createStationIconImage(STATION_LABELS[role], live, role), {pixelRatio: 1});
            }
        }
    }
    if (!groundMap.hasImage(USER_ICON_IMAGE_ID)) {
        groundMap.addImage(USER_ICON_IMAGE_ID, createUserIconImage(), {pixelRatio: 1});
    }
    if (!groundMap.hasImage(ROCKET_ICON_IMAGE_ID)) {
        groundMap.addImage(ROCKET_ICON_IMAGE_ID, createRocketIconImage(), {pixelRatio: 1});
    }
    if (!groundMap.hasImage(USER_HEADING_IMAGE_ID)) {
        groundMap.addImage(USER_HEADING_IMAGE_ID, createHeadingArrowImage(), {pixelRatio: 1});
    }
}

