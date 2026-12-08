//
// GroundStation26 map runtime
// Map engine: MapLibre GL JS
//

let groundMap = null;
let userMarkerDisplayedLatLng = null;
let userMarkerAnimationFrame = null;
let userMarkerAnimation = null;
let userMarkerHasLiveFix = false;
let headingAnimationFrame = null;
let headingAnimationLastFrameAt = 0;
let browserHeadingSyncTimer = null;
let followCameraFrame = null;
let pendingFollowCameraLatLng = null;
let followCameraLastFrameAt = 0;
let followCameraVisualPoint = null;
let followCameraVelocityXPps = 0;
let followCameraVelocityYPps = 0;
let followCameraCenterLocked = false;
let currentTilesUrl = null;
let configuredMaxNativeZoom = null;
let configuredMaxDisplayZoom = null;
let currentMaxNativeZoom = null;
let currentMaxZoom = null;
let currentMinZoom = null;

let lastRocketLatLng = null;
let lastUserLatLng = null;
let prefetchRocketLatLng = null;
let prefetchUserLatLng = null;
let rocketGpsStability = null;
let userGpsStability = null;
let lastMapView = null;
let lastMapZoom = null;
let pendingRestoreZoom = null;
let tileCacheSweepTimer = null;
let tilePrefetchTimer = null;
let tileZoomDiscoveryTimer = null;
let tileZoomDiscoveryKey = "";
let tileZoomDiscoveryRunId = 0;
let currentPrefetchKey = null;
let tilePrefetchRunId = 0;
let autoHighResPrefetchCompleted = false;
let tileTrackingPrefetchTimer = null;
let tileTrackingPrefetchInterval = null;
let currentTrackingPrefetchKey = null;
let tileTrackingPrefetchRunId = 0;
let tileTrackingPrefetchActive = false;
let tileCacheUsageMeasureTimer = null;
let tileMemoryCacheBytes = 0;
let tilePersistentClearPromise = null;
let browserTileCacheQueue = Promise.resolve();
const tileMissingCache = new Map();
let missingTileRefreshTimer = null;
const tileFetchInflight = new Map();
let transparentTileArrayBufferPromise = null;
let wheelRotateFrame = null;
let wheelRotateTargetBearing = null;
let wheelGestureMode = null;
let wheelGestureLastAtMs = 0;
let zoomButtonTargetZoom = null;
let zoomButtonAnimationFrame = null;
let zoomButtonAnimationLastAtMs = 0;
let followZoomAnimationFrame = null;
let followZoomHoldUntilMs = 0;
let prefetchSuppressedUntilMs = 0;
let mapInitStartedAtMs = 0;
let mapInitTimingLogged = false;
let firstTileTimingLogged = false;
let mapFirstPaintGateActive = false;
let mapFirstPaintTimer = null;
let mapFirstPaintTargetZoom = null;
let mapMainThreadWatchdogTimer = null;
let mapMainThreadWatchdogLastTickAt = 0;
let overlaySourceSyncFrame = null;
let lastOverlaySyncKey = "";
// GroundStation/RRLS positions from /api/antenna/status: live GPS or a saved fallback.
let stationMarkers = [];
// Integrated ground test: the FC's replayed (SIMULATED) GPS track, [[lat, lon], ...].
let simTrack = [];
let lastOverlaySyncAtMs = 0;
let mapInitPhase = "idle";
let mapInitTrace = [];
let lastPersistedMapStateAtMs = 0;
let lastMarkerSyncAtMs = 0;
let markerSyncTimer = null;
let pendingMarkerSync = null;
let followUserEnabled = false;
let orientationMode = "north";
let mapBearingDeg = 0;
let suppressFollowCameraUntilMs = 0;
let suppressFollowDisableUntilMs = 0;
let followEnableGuardUntilMs = 0;
let internalCameraUpdateUntilMs = 0;
let orientationModeAnimationUntilMs = 0;
let orientationModeSettleUntilMs = 0;
let suppressManualOrientationDropUntilMs = 0;
let pendingUserUpRealign = false;
let userHeadingDegRaw = null;
let userHeadingDeg = null;
let userHeadingDisplayDeg = null;
let userHeadingCameraDeg = null;
let userHeadingIndicatorDeg = null;
let userHeadingArrowDeg = null;
let nativeHeadingDeg = null;
let deviceHeadingDeg = null;
let lastHeadingVisualSyncAtMs = 0;
let compassInitialized = false;
const BROWSER_HEADING_SYNC_INTERVAL_MS = 100;
let maplibreProtocolInstalled = false;
let mapRuntimeGuardsInstalled = false;
let mapReady = false;
// The first fix of the viewer centres the map once per map instance, unless a
// tracked target exists, the viewer already moved the map, or follow is on.
let userAutoCenterDone = false;
let stationAutoCenterDone = false;
let mapMovedByViewer = false;
let mapRuntimeActive = true;
// The map tab asks for the runtime (setGroundMapRuntimeActive); the 3D view
// covers the map while it shows (setGroundMapCovered). Either one off pauses
// the marker, overlay and camera work that makes MapLibre redraw.
let mapRuntimeRequested = true;
let mapCoveredBy3d = false;
let trackedAssetLabel = "Tracked Asset";
let mapNavigationControl = null;
let mapCenterControl = null;
let mapNorthControl = null;
let rasterFallbackActive = false;
let rasterFallbackReason = "";
let rasterFallbackCenterLat = null;
let rasterFallbackCenterLon = null;
let rasterFallbackZoom = null;
const TILE_PROTOCOL = "gs26map";
const SOURCE_EMPTY_KEY = "__empty__";

let tilePrefetchState = {
    key: "", state: "idle", detail: "", pending: 0, completed: 0, failed: 0, lastStartedAt: 0, lastCompletedAt: 0,
};

let tilePrefetchEstimateState = {
    tiles: 0,
    estimatedBytes: 0,
    estimatedTileBytes: 96 * 1024,
    budgetBytes: 500 * 1024 * 1024,
    tooLarge: false,
    updatedAt: 0,
};
let tilePrefetchContextState = {
    userAvailable: false,
    rocketAvailable: false,
    userStatus: "waiting",
    rocketStatus: "waiting",
    summaryStatus: "waiting",
    userMessage: "Waiting for user location.",
    rocketMessage: "Waiting for rocket telemetry.",
    summaryMessage: "Waiting for user location and rocket telemetry.",
    updatedAt: 0,
};
let tilePrefetchEstimatedTileBytes = 96 * 1024;
let tilePrefetchSizeSampleToken = "";

function shallowPrefetchStateEqual(a, b) {
    if (a === b) return true;
    if (!a || !b) return false;
    const keys = Object.keys(a);
    if (keys.length !== Object.keys(b).length) return false;
    for (const key of keys) {
        if (a[key] !== b[key]) return false;
    }
    return true;
}

const MIN_ZOOM = 0;
const DEFAULT_SAFE_MIN_ZOOM = 5;
const DEFAULT_MAX_NATIVE_ZOOM = 12;
const MAX_NATIVE_ZOOM_LIMIT = 18;
const DEFAULT_MAX_OVERZOOM_DELTA = 1;
const MAX_DISPLAY_ZOOM_LIMIT = MAX_NATIVE_ZOOM_LIMIT + DEFAULT_MAX_OVERZOOM_DELTA;
const HIGH_RES_PREFETCH_DEFAULT_RADIUS_M = 1609.344;
const HIGH_RES_PREFETCH_MIN_RADIUS_M = 100;
const HIGH_RES_PREFETCH_MAX_RADIUS_M = 20000;
const HIGH_RES_PREFETCH_CONCURRENCY = 8;
const HIGH_RES_PREFETCH_STATE_UPDATE_INTERVAL_MS = 250;
const HIGH_RES_PREFETCH_VIEWPORT_BUFFER_TILES = 5;
const HIGH_RES_PREFETCH_LOCATION_BUFFER_TILES = 5;
const HIGH_RES_PREFETCH_FOCUS_ZOOM_DELTA = 3;
const HIGH_RES_PREFETCH_STARTUP_DELAY_MS = 500;
const HIGH_RES_PREFETCH_IDLE_DELAY_MS = 2500;
const HIGH_RES_PREFETCH_IDLE_DELAY_MS_WEB = 12000;
const HIGH_RES_PREFETCH_IDLE_DELAY_MS_NATIVE_DESKTOP = 20000;
const TRACKING_PREFETCH_TILE_RADIUS = 14;
const TRACKING_PREFETCH_ZOOM_DELTA = 3;
const TRACKING_PREFETCH_ZOOM_OUT_VIEWPORT_LEVELS = 3;
const TRACKING_PREFETCH_ZOOM_IN_VIEWPORT_LEVELS = 3;
const TRACKING_PREFETCH_VIEWPORT_BUFFER_TILES = 4;
const TRACKING_PREFETCH_MAX_TILES = 800;
const TRACKING_PREFETCH_INTERVAL_MS = 2500;
const TRACKING_PREFETCH_INTERVAL_MS_WEB = 12000;
const TRACKING_PREFETCH_DELAY_MS = 80;
const TRACKING_PREFETCH_DELAY_MS_WEB = 2000;
const TRACKING_PREFETCH_CONCURRENCY = 3;
const TRACKING_PREFETCH_CONCURRENCY_WEB = 1;
const HIGH_RES_PREFETCH_CONCURRENCY_WEB = 1;
const HIGH_RES_PREFETCH_CONCURRENCY_NATIVE_DESKTOP = 1;
const NATIVE_DESKTOP_PREFETCH_YIELD_MS = 32;
const BROWSER_VISIBLE_PREFETCH_YIELD_MS = 16;
const RASTER_FALLBACK_BADGE_TEXT = "Raster fallback";

function configuredPrefetchRadiusM(kind) {
    const key = kind === "rocket" ? "__gs26_prefetch_rocket_radius_m" : "__gs26_prefetch_user_radius_m";
    const value = Number(typeof window !== "undefined" ? window[key] : NaN);
    if (!Number.isFinite(value)) return HIGH_RES_PREFETCH_DEFAULT_RADIUS_M;
    return Math.max(HIGH_RES_PREFETCH_MIN_RADIUS_M, Math.min(HIGH_RES_PREFETCH_MAX_RADIUS_M, value));
}

const MARKER_SYNC_MIN_INTERVAL_MS = 100;
const ZOOM_BUTTON_ANIMATION_MS = 240;
const ZOOM_BUTTON_UNITS_PER_SECOND = 6.5;
const ZOOM_BUTTON_MAX_DISTANCE_SPEEDUP = 2.6;
const ZOOM_BUTTON_SETTLE_EPSILON = 0.002;
const ORIENTATION_MODE_ANIMATION_MS = 520;
const WHEEL_ROTATE_DEG_PER_PIXEL = 0.18;
const WHEEL_ROTATE_EASE = 0.24;
const WHEEL_ROTATE_SETTLE_DEG = 0.08;
const WHEEL_ROTATE_AXIS_DOMINANCE = 1.0;
const WHEEL_GESTURE_LOCK_MS = 180;
const WHEEL_ZOOM_LIMIT_EPSILON = 0.001;
const CACHE_SWEEP_DELAY_MS = 15000;
const TILE_CACHE_ENABLED_BY_DEFAULT = true;
// v3: earlier stores may hold a station's made-up tiles (x-gs26-tile-source: fallback, kept as if
// real while its download ran); the sweep drops them (05_prefetch.js scheduleTileCacheSweep).
const TILE_CACHE_PREFIXES = ["gs26-tiles-v1:", "gs26-tiles-v2:", "gs26-tiles-v3:"];
const TILE_CACHE_PREFIX = "gs26-tiles-v3:";
const TILE_CACHE_USAGE_BYTES_STORAGE_KEY = "gs26_tile_cache_usage_bytes";
const TILE_MEMORY_CACHE_MAX_BYTES = 8 * 1024 * 1024;
const TILE_CACHE_MAX_TILE_BYTES = 2 * 1024 * 1024;
const TILE_CACHE_DEFAULT_BUDGET_BYTES = 500 * 1024 * 1024;
const TILE_PREFETCH_ESTIMATED_TILE_BYTES = 96 * 1024;
const TILE_MISSING_CACHE_TTL_MS = 5 * 60 * 1000;
const TRANSPARENT_TILE_BYTES = Uint8Array.from([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 96, 0, 2, 0, 0, 5, 0, 1, 122, 94, 171, 63, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130]);
const MAP_FIRST_PAINT_GATE_TIMEOUT_MS = 180;
const MAP_FIRST_PAINT_FADE_MS = 45;
const MAP_MAIN_THREAD_WATCHDOG_INTERVAL_MS = 250;
const MAP_MAIN_THREAD_STALL_WARN_MS = 1500;
const MAP_INIT_TRACE_MAX_ENTRIES = 120;
const STARTUP_CACHE_WARM_MAX_TILES = 16;
const STARTUP_CACHE_WARM_CONCURRENCY = 4;
const STARTUP_ZOOM_DISCOVERY_DELAY_MS = 1200;
const STARTUP_TILE_CACHE_LOOKUP_BUDGET_MS = 45;
const STARTUP_CACHE_BYPASS_MS = 10000;
const tileCacheHandles = new Map();
const tileMemoryCache = new Map();
const USER_MARKER_SMOOTH_MIN_MS = 260;
const USER_MARKER_SMOOTH_MAX_MS = 1400;
const USER_MARKER_SMOOTH_SKIP_M = 0.04;
const USER_MARKER_PREDICTION_MIN_MS = 180;
const USER_MARKER_PREDICTION_MAX_MS = 1600;
const USER_MARKER_PREDICTION_RATIO = 1.05;
const USER_MARKER_PREDICTION_STALE_RATIO = 2.6;
const USER_MARKER_RATE_MIN_CATCHUP_MS = 420;
const USER_MARKER_RATE_MAX_CATCHUP_MS = 1800;
const USER_MARKER_RATE_INTERVAL_RATIO = 1.18;
const USER_MARKER_VISUAL_MIN_SPEED_MPS = 0.2;
const USER_MARKER_VISUAL_MAX_SPEED_MPS = 90;
const USER_MARKER_VISUAL_SPEED_GAIN = 1.08;
const USER_MARKER_VISUAL_CATCHUP_MS = 980;
const USER_MARKER_FRAME_STALL_SNAP_MS = 220;
const USER_MARKER_FRAME_MIN_INTERVAL_MS = 33;
const USER_MARKER_TARGET_SETTLE_DISTANCE_M = 0.45;
const USER_GPS_SNAP_DISTANCE_M = 120;
const USER_GPS_SNAP_SPEED_MPS = 45;
const FOLLOW_CAMERA_FRAME_MIN_INTERVAL_MS = 33;
const OVERLAY_SYNC_MIN_INTERVAL_MS = 33;
const USER_ORIENTATION_DEADZONE_DEG = 2.2;
const USER_ORIENTATION_INPUT_DEADZONE_DEG = 0.9;
const USER_ORIENTATION_CAMERA_SETTLE_DEG = 0.035;
const USER_ORIENTATION_CAMERA_CATCHUP_MS = 105;
const USER_ORIENTATION_MAX_STEP_DEG = 6.0;
const USER_ORIENTATION_INDICATOR_DEADZONE_DEG = 0.8;
const USER_ORIENTATION_EASE_MS = 320;
const USER_ORIENTATION_DISPLAY_DEADZONE_DEG = 0.18;
const USER_ORIENTATION_DISPLAY_CATCHUP_MS = 160;
const USER_ORIENTATION_INDICATOR_CATCHUP_MS = 180;
const USER_ORIENTATION_ARROW_CATCHUP_MS = 95;
const USER_ORIENTATION_ARROW_DEADZONE_DEG = 0.12;
const USER_ORIENTATION_SMALL_ERROR_GAIN = 0.025;
const USER_HEADING_VISUAL_SYNC_MIN_MS = 33;
const GPS_STABLE_FIX_REQUIRED = 1;
const GPS_STABLE_DISTANCE_M = 50;
const FOLLOW_CAMERA_SETTLE_EPSILON_PX = 0.2;
const FOLLOW_CAMERA_MIN_STEP_PX = 90.0;
const FOLLOW_CAMERA_MAX_STEP_PX = 900.0;
const FOLLOW_CAMERA_STEP_DISTANCE_RATIO = 0.42;
const FOLLOW_CAMERA_CATCHUP_MS = 110;
const FOLLOW_CAMERA_LOCK_DISTANCE_PX = 6.0;
const FOLLOW_CAMERA_FRAME_STALL_SNAP_MS = 180;
const TILE_SOURCE_ID = "gs26-raster-source";
const TILE_LAYER_ID = "gs26-raster-layer";
const MAP_BACKGROUND_LAYER_ID = "gs26-map-background-layer";
// A latitude/longitude grid under the raster tiles: the map always shows a
// usable base, even where the station has no offline tiles.
const GRATICULE_SOURCE_ID = "gs26-graticule-source";
const GRATICULE_LAYER_ID = "gs26-graticule-layer";
const GRATICULE_STEPS_DEG = [20, 10, 5, 2, 1, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01, 0.005, 0.002, 0.001];
const GRATICULE_TARGET_LINES = 8;
// Zoom used when the map centres itself on the viewer's first fix.
const USER_AUTO_CENTER_ZOOM = 13;
const MAP_BACKGROUND_COLOR = "#111827";
const OVERLAY_SOURCE_ID = "gs26-overlay-source";
const GUIDE_LAYER_ID = "gs26-guide-layer";
// The guide line (viewer to rocket) is drawn over a soft halo so it reads over satellite imagery.
const GUIDE_HALO_LAYER_ID = "gs26-guide-halo-layer";
// Its colours come from the theme (--gs26-info-accent, the halo --gs26-app-background); these are
// the defaults when the theme has not set them yet. Not a status red: it is a pointer, not an alarm.
const GUIDE_FALLBACK_ACCENT = "#7cc6ff";
const GUIDE_FALLBACK_HALO = "#0b1220";
const USER_LAYER_ID = "gs26-user-layer";
const ROCKET_LAYER_ID = "gs26-rocket-layer";
const USER_HEADING_LAYER_ID = "gs26-user-heading-layer";
const STATION_LAYER_ID = "gs26-station-layer";
const SIM_TRACK_LAYER_ID = "gs26-sim-track-layer";
const SIM_TRACK_HEAD_LAYER_ID = "gs26-sim-track-head-layer";
const OVERLAY_ROLE_SIM_TRACK = "sim-track";
const SIM_TRACK_COLOR = "#e879f9";
const OVERLAY_ROLE_GUIDE = "guide";
const OVERLAY_ROLE_ROCKET = "rocket";
const OVERLAY_ROLE_USER = "user";
const OVERLAY_ROLE_USER_HEADING = "user-heading";
const OVERLAY_ROLE_STATION = "station";
// Station badges by role; the pad is the station-served saved pad (always a saved badge).
const STATION_LABELS = {gs: "GS", rrls: "RRLS", pad: "Pad"};
// The badges' glyphs (24 x 24 strokes), shared with the 3D map (station_ui/rendering/three/map-3d.js
// STATION_GLYPHS; tests/map-3d.test.mjs checks they stay identical): the ground station a laptop,
// the pad a launch tower with its rocket, the RRLS a backpack (the relay is carried).
const GS26_STATION_GLYPHS = {
    gs: "M4.5 15.5V6A1.5 1.5 0 0 1 6 4.5H18A1.5 1.5 0 0 1 19.5 6V15.5M2 18.5H22L20.5 15.5H3.5ZM10.5 17H13.5",
    pad: "M3.5 21.5H20.5M7 21.5L9 3.5H11L13 21.5M8.4 9H11.6M7.7 15H12.3M12 11H15.4M17 6.5C18.3 7.8 18.6 9.5 18.6 11.5V18.5H15.4V11.5C15.4 9.5 15.7 7.8 17 6.5ZM15.4 16.5L14.2 18.8M18.6 16.5L19.8 18.8",
    rrls: "M4.5 21.5V11.5A7.5 7.5 0 0 1 19.5 11.5V21.5ZM9.5 4.6V2.5H14.5V4.6M8 21.5V15H16V21.5M8 18H16M10 10.5H14",
};
const MAP_STATE_STORAGE_KEY = "gs26_ground_map_state_v3";
const MAP_MAX_ZOOM_STORAGE_KEY = "gs26_ground_map_max_zoom_v1";
const USER_ICON_IMAGE_ID = "gs26-user-icon";
const ROCKET_ICON_IMAGE_ID = "gs26-rocket-icon";
const USER_HEADING_IMAGE_ID = "gs26-user-heading-icon";

const NA_BOUNDS = {
    lonMin: -170.0, latMin: 5.0, lonMax: -50.0, latMax: 83.0,
};

// Gestures (10_map_hooks.js), the same as the 3D view's (station_ui/rendering/three/map-3d.js):
// MapLibre's own handlers pan, pinch, turn, tilt and tap-zoom; these tune the rest.
/** The steepest tilt (MapLibre's default; the 3D view goes further). */
const MAP_MAX_PITCH_DEG = 60;
/** Shift-drag turns and tilts at MapLibre's right-drag rates. */
const MOUSE_ROTATE_DEG_PER_PIXEL = 0.8;
const MOUSE_PITCH_DEG_PER_PIXEL = 0.5;
/** A two-finger gesture while following is decided from the fingers' first ~10 px (map-3d.js GESTURE_DECIDE_PX, ROTATE_WEIGHT). */
const TWO_TOUCH_DECIDE_PX = 10;
const TWO_TOUCH_ROTATE_WEIGHT = 0.75;
/** A finger or mouse button is down on the map: the follow camera and heading-up wait, so they never cut a gesture short. */
let mapGestureActive = false;
/** The map is moving from the viewer's gesture (from movestart with a DOM event to moveend), including a double tap's zoom and a fling. */
let viewerMoveActive = false;

function getMapLibre() {
    if (!window.maplibregl || typeof window.maplibregl.Map !== "function") {
        throw new Error("MapLibre GL JS is not available on window.maplibregl");
    }
    return window.maplibregl;
}

function isAndroidPlatform() {
    if (typeof navigator === "undefined") return false;
    const userAgent = navigator.userAgent || navigator.platform || "";
    return /Android/i.test(userAgent);
}

function isIosPlatform() {
    if (typeof navigator === "undefined") return false;
    const userAgent = navigator.userAgent || "";
    const platform = navigator.platform || "";
    return /iPad|iPhone|iPod/i.test(userAgent) || /iPad|iPhone|iPod/i.test(platform) || (platform === "MacIntel" && navigator.maxTouchPoints > 1);
}

function isDesktopNativeMapRuntime() {
    return !isBrowserHostedMapRuntime() && !isIosPlatform() && !isAndroidPlatform();
}

function normalizeAngle(deg) {
    let value = Number(deg) || 0;
    value %= 360;
    if (value < 0) value += 360;
    return value;
}

function reportMapRuntimeError(label, error) {
    try {
        if (isExpectedTileFallbackError(error)) return;
        const message = String(error && (error.message || error) || "");
        const next = label ? `${label}: ${message}` : message;
        window.__gs26_map_runtime_error = next;
        window.__gs26_map_runtime_error_token = String(Date.now());
        console.warn("[GS26 map]", label, error);
    } catch (e) {
    }
}

function safeMapCallback(label, fn) {
    return function safeMapCallbackWrapper(...args) {
        try {
            const result = fn.apply(this, args);
            if (result && typeof result.then === "function") {
                result.catch((error) => {
                    reportMapRuntimeError(label, error);
                });
            }
            return result;
        } catch (error) {
            reportMapRuntimeError(label, error);
            return undefined;
        }
    };
}

function installMapRuntimeGuardsOnce() {
    if (mapRuntimeGuardsInstalled || typeof window === "undefined") return;
    mapRuntimeGuardsInstalled = true;
    window.addEventListener("unhandledrejection", (event) => {
        const reason = event && event.reason;
        reportMapRuntimeError("unhandled promise rejection", reason);
    });
}

function isExpectedTileFallbackError(error) {
    const message = String(error && (error.message || error) || "");
    return message.includes("tile fetch failed:") || message.includes("tile known missing") || message.includes("tile cache miss") || message.includes("unsupported tile url") || message.includes("tile url missing");
}

function mapDebugLoggingEnabled() {
    try {
        return window.__gs26_map_debug === true || window.localStorage?.getItem("gs26_map_debug") === "on";
    } catch (e) {
        return false;
    }
}

function pushMapTrace(label, extra = {}) {
    const entry = {
        atMs: Date.now(),
        sinceInitMs: mapInitStartedAtMs > 0 ? Math.round(Date.now() - mapInitStartedAtMs) : null,
        label, ...extra,
    };
    mapInitPhase = label;
    mapInitTrace.push(entry);
    if (mapInitTrace.length > MAP_INIT_TRACE_MAX_ENTRIES) {
        mapInitTrace.splice(0, mapInitTrace.length - MAP_INIT_TRACE_MAX_ENTRIES);
    }
}

function logMapRuntimeBoundary(_label, _extra = {}) {
}

function startMapMainThreadWatchdog(source) {
    if (!mapDebugLoggingEnabled()) return;
    if (mapMainThreadWatchdogTimer != null) return;
    mapMainThreadWatchdogLastTickAt = Date.now();
    pushMapTrace("watchdog-start", {source});
    mapMainThreadWatchdogTimer = setInterval(() => {
        const now = Date.now();
        const deltaMs = now - mapMainThreadWatchdogLastTickAt;
        mapMainThreadWatchdogLastTickAt = now;
        if (deltaMs < MAP_MAIN_THREAD_STALL_WARN_MS) return;
        const snapshot = mapInitTrace.slice(-12);
        try {
            window.__gs26_map_stall = {
                detectedAtMs: now, blockedForMs: deltaMs, phase: mapInitPhase, trace: snapshot,
            };
        } catch (e) {
        }
    }, MAP_MAIN_THREAD_WATCHDOG_INTERVAL_MS);
}

function stopMapMainThreadWatchdog(reason) {
    if (mapMainThreadWatchdogTimer == null) return;
    clearInterval(mapMainThreadWatchdogTimer);
    mapMainThreadWatchdogTimer = null;
    pushMapTrace("watchdog-stop", {reason});
}

function markInternalCameraUpdate(durationMs) {
    internalCameraUpdateUntilMs = Date.now() + Math.max(0, Number(durationMs) || 0);
}

function isInternalCameraUpdate() {
    return Date.now() < internalCameraUpdateUntilMs;
}

/** The viewer is moving the map: a finger or button is down, or a gesture's move (a double tap's zoom, a fling) goes on. */
function viewerGestureInProgress() {
    return mapGestureActive || viewerMoveActive;
}

function orientationModeAnimationRemainingMs() {
    return Math.max(0, orientationModeAnimationUntilMs - Date.now());
}

function isOrientationModeAnimationActive() {
    return orientationModeAnimationRemainingMs() > 0;
}

function isOrientationModeSettling() {
    return Date.now() < orientationModeSettleUntilMs;
}

function shortestAngleDiff(a, b) {
    let diff = normalizeAngle(b) - normalizeAngle(a);
    if (diff > 180) diff -= 360;
    if (diff < -180) diff += 360;
    return diff;
}

function clampLat(lat) {
    return Math.max(-85.05112878, Math.min(85.05112878, lat));
}

function clampLon(lon) {
    let value = lon;
    while (value < -180.0) value += 360.0;
    while (value > 180.0) value -= 360.0;
    return value;
}

