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
const TILE_CACHE_PREFIXES = ["gs26-tiles-v1:", "gs26-tiles-v2:"];
const TILE_CACHE_PREFIX = "gs26-tiles-v2:";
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
const STATION_LABELS = {gs: "GS", rrls: "RRLS"};
const MAP_STATE_STORAGE_KEY = "gs26_ground_map_state_v3";
const MAP_MAX_ZOOM_STORAGE_KEY = "gs26_ground_map_max_zoom_v1";
const USER_ICON_IMAGE_ID = "gs26-user-icon";
const ROCKET_ICON_IMAGE_ID = "gs26-rocket-icon";
const USER_HEADING_IMAGE_ID = "gs26-user-heading-icon";

const NA_BOUNDS = {
    lonMin: -170.0, latMin: 5.0, lonMax: -50.0, latMax: 83.0,
};

const TWO_TOUCH_ROTATE_THRESHOLD_DEG = 12;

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

function tileCacheSupported() {
    return typeof window !== "undefined" && typeof window.caches !== "undefined" && typeof window.fetch === "function";
}

function tilePrefetchSupported() {
    return typeof window !== "undefined" && typeof window.fetch === "function";
}

function shouldSerializeBrowserTileCacheOps() {
    return isBrowserHostedMapRuntime();
}

// Background tile work gives way to the visible map's frames. With the map
// off screen there is nothing to keep smooth: the cache and fetch calls are
// asynchronous already, and the pre-cache paces itself, so no timer (a
// zero-delay timer per cache call cost hundreds of wake-ups a second).
async function yieldBrowserTileWork() {
    if (!isGroundMapVisibleForPrefetch()) return;
    if (isBrowserHostedMapRuntime()) {
        await new Promise((resolve) => setTimeout(resolve, BROWSER_VISIBLE_PREFETCH_YIELD_MS));
        return;
    }
    if (isDesktopNativeMapRuntime()) {
        await new Promise((resolve) => setTimeout(resolve, NATIVE_DESKTOP_PREFETCH_YIELD_MS));
    }
}

function runBrowserTileCacheOp(task) {
    if (!shouldSerializeBrowserTileCacheOps()) {
        return Promise.resolve().then(task);
    }
    const wrapped = async () => {
        await yieldBrowserTileWork();
        try {
            return await task();
        } finally {
            await yieldBrowserTileWork();
        }
    };
    const next = browserTileCacheQueue.then(wrapped, wrapped);
    browserTileCacheQueue = next.catch(() => {
    });
    return next;
}

function tileCacheEnabled() {
    try {
        if (typeof window !== "undefined" && window.__gs26_tile_cache_disabled === true) {
            return false;
        }
        if (typeof window !== "undefined" && typeof window.__gs26_tile_cache_enabled === "boolean") {
            return window.__gs26_tile_cache_enabled;
        }
        if (typeof window !== "undefined" && window.localStorage) {
            const stored = window.localStorage.getItem("gs26_tile_cache_enabled");
            if (stored === "off") return false;
            if (stored === "on") return true;
        }
    } catch (e) {
    }
    return TILE_CACHE_ENABLED_BY_DEFAULT;
}

function persistentTileCacheEnabled() {
    if (!tileCacheEnabled()) return false;
    try {
        if (!isBrowserHostedMapRuntime()) return true;
        if (window.__gs26_enable_web_persistent_tile_cache === true) return true;
    } catch (e) {
    }
    return !isBrowserHostedMapRuntime();
}

function configuredCacheBudgetBytes() {
    try {
        const direct = Number(typeof window !== "undefined" ? window.__gs26_cache_budget_bytes : NaN);
        if (Number.isFinite(direct) && direct > 0) {
            return Math.max(1, direct);
        }
        if (typeof window !== "undefined" && window.localStorage) {
            const mb = Number(window.localStorage.getItem("gs_cache_budget_mb"));
            if (Number.isFinite(mb) && mb > 0) {
                return Math.max(1, mb * 1024 * 1024);
            }
        }
    } catch (e) {
    }
    return TILE_CACHE_DEFAULT_BUDGET_BYTES;
}

function rememberTileSizeSample(bytes) {
    const value = Number(bytes);
    if (!Number.isFinite(value) || value <= 0 || value > TILE_CACHE_MAX_TILE_BYTES) return;
    tilePrefetchEstimatedTileBytes = Math.max(1024, Math.round((tilePrefetchEstimatedTileBytes * 0.75) + (value * 0.25)));
}

function setTilePrefetchEstimate(plan, sampleTileSize = true) {
    const tiles = plan && Number.isFinite(Number(plan.totalTiles))
        ? Math.max(0, Number(plan.totalTiles))
        : (plan && Array.isArray(plan.coords) ? plan.coords.length : 0);
    const breakdown = plan && plan.breakdown ? plan.breakdown : {};
    const userTiles = Math.max(0, Number(breakdown.userTiles) || 0);
    const rocketTiles = Math.max(0, Number(breakdown.rocketTiles) || 0);
    const combinedTiles = Math.max(0, Number(breakdown.combinedTiles) || tiles);
    const budgetBytes = configuredCacheBudgetBytes();
    const estimatedTileBytes = Math.max(1024, tilePrefetchEstimatedTileBytes || TILE_PREFETCH_ESTIMATED_TILE_BYTES);
    const estimatedBytes = tiles * estimatedTileBytes;
    const context = publishTilePrefetchContextState();
    const nextEstimateState = {
        tiles,
        estimatedBytes,
        estimatedTileBytes,
        userTiles,
        userEstimatedBytes: userTiles * estimatedTileBytes,
        rocketTiles,
        rocketEstimatedBytes: rocketTiles * estimatedTileBytes,
        combinedTiles,
        combinedEstimatedBytes: combinedTiles * estimatedTileBytes,
        budgetBytes,
        tooLarge: estimatedBytes > budgetBytes,
        userAvailable: context.userAvailable,
        rocketAvailable: context.rocketAvailable,
        userStatus: context.userStatus,
        rocketStatus: context.rocketStatus,
        summaryStatus: context.summaryStatus,
        userMessage: context.userMessage,
        rocketMessage: context.rocketMessage,
        summaryMessage: context.summaryMessage,
        updatedAt: Date.now(),
    };
    const previousEstimateState = tilePrefetchEstimateState;
    const estimateChanged = !shallowPrefetchStateEqual(
        {...previousEstimateState, updatedAt: 0},
        {...nextEstimateState, updatedAt: 0},
    );
    tilePrefetchEstimateState = estimateChanged ? nextEstimateState : previousEstimateState;
    if (estimateChanged) {
        try {
            window.__gs26_ground_map_prefetch_estimate = {...tilePrefetchEstimateState};
        } catch (e) {
        }
    }
    if (sampleTileSize) {
        schedulePrefetchTileSizeSample(plan);
    }
    return tilePrefetchEstimateState;
}

function refreshTilePrefetchEstimate(options = {}) {
    const forceSample = options && options.sampleTileSize === true;
    const enabled = mapPrefetchEnabled();
    const context = publishTilePrefetchContextState();
    const hasRunnableContext = context.userAvailable || context.rocketAvailable;
    const canRunNow = enabled && hasRunnableContext && (shouldRunAutomaticHighResPrefetch() ? shouldRunHighResBrowserMapPrefetch() : shouldRunBrowserMapPrefetch());
    let plan = emptyTilePrefetchPlan();
    if (canRunNow) {
        plan = shouldRunAutomaticHighResPrefetch() ? buildHighResPrefetchPlan() : buildTrackingPrefetchPlan();
    }
    const estimate = setTilePrefetchEstimate(plan, forceSample);
    if (!enabled) {
        estimate.summaryStatus = "disabled";
        estimate.summaryMessage = "Map prefetch is disabled.";
        estimate.userMessage = context.userAvailable ? "Ready" : "Waiting for user location.";
        estimate.rocketMessage = context.rocketAvailable ? "Ready" : "Waiting for rocket telemetry.";
        estimate.tooLarge = false;
        try {
            window.__gs26_ground_map_prefetch_estimate = {...estimate};
        } catch (e) {
        }
    } else if (canRunNow && !shouldRunAutomaticHighResPrefetch()) {
        estimate.summaryStatus = "tracking";
        estimate.summaryMessage = context.userAvailable && !context.rocketAvailable
            ? "Map prefetch is active. Rocket tiles are deferred until telemetry appears."
            : "Map prefetch is active.";
        try {
            window.__gs26_ground_map_prefetch_estimate = {...estimate};
        } catch (e) {
        }
    } else if (canRunNow && context.userAvailable && !context.rocketAvailable && estimate.combinedTiles > 0) {
        estimate.summaryMessage = "Current estimate excludes rocket tiles. Cache need may increase when rocket telemetry appears.";
        try {
            window.__gs26_ground_map_prefetch_estimate = {...estimate};
        } catch (e) {
        }
    }
    return estimate;
}

function storedTileCacheUsageBytes() {
    try {
        const direct = Number(typeof window !== "undefined" ? window.__gs26_tile_cache_usage_bytes : NaN);
        if (Number.isFinite(direct) && direct >= 0) {
            return Math.max(0, Math.round(direct));
        }
        if (typeof window !== "undefined" && window.localStorage) {
            const stored = Number(window.localStorage.getItem(TILE_CACHE_USAGE_BYTES_STORAGE_KEY));
            if (Number.isFinite(stored) && stored >= 0) {
                return Math.max(0, Math.round(stored));
            }
        }
    } catch (e) {
    }
    return 0;
}

function setStoredTileCacheUsageBytes(bytes) {
    const next = Math.max(0, Math.round(Number(bytes) || 0));
    try {
        window.__gs26_tile_cache_usage_bytes = next;
        if (window.localStorage) {
            window.localStorage.setItem(TILE_CACHE_USAGE_BYTES_STORAGE_KEY, String(next));
        }
    } catch (e) {
    }
}

function bumpStoredTileCacheUsageBytes(deltaBytes) {
    const delta = Math.round(Number(deltaBytes) || 0);
    if (!Number.isFinite(delta) || delta === 0) return;
    setStoredTileCacheUsageBytes(storedTileCacheUsageBytes() + delta);
}

async function measurePersistentTileCacheUsageBytes() {
    return storedTileCacheUsageBytes();
}

function schedulePersistentTileCacheUsageMeasure(delayMs = 0) {
    void delayMs;
}

function schedulePrefetchTileSizeSample(plan) {
    if (!plan || !Array.isArray(plan.coords) || !plan.coords.length) return;
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl || !tileFetchAllowedForUrl(tilesUrl)) return;
    const coord = plan.coords.find((item) => item && Number.isFinite(item.z) && Number.isFinite(item.x) && Number.isFinite(item.y));
    if (!coord) return;
    const url = resolvePrefetchTileUrl(tilesUrl, coord.z, coord.x, coord.y);
    if (!url || isKnownMissingTile(tileCacheName(tilesUrl), url)) return;
    const token = `${plan.key || ""}|${url}`;
    if (tilePrefetchSizeSampleToken === token) return;
    tilePrefetchSizeSampleToken = token;

    Promise.resolve().then(async () => {
        let sampleBytes = NaN;
        try {
            const cached = await readCachedTileArrayBuffer(tileCacheName(tilesUrl), url);
            if (cached) {
                sampleBytes = cached.byteLength;
            }
        } catch (e) {
        }
        try {
            if (!Number.isFinite(sampleBytes) || sampleBytes <= 0) {
                const head = await fetch(url, {method: "HEAD"});
                if (head && head.ok && head.headers) {
                    sampleBytes = Number(head.headers.get("content-length"));
                }
            }
        } catch (e) {
        }
        if (!Number.isFinite(sampleBytes) || sampleBytes <= 0) {
            try {
                const response = await fetch(url);
                if (response && response.ok) {
                    const clone = response.clone();
                    const data = await response.arrayBuffer();
                    sampleBytes = data.byteLength;
                    if (tileCacheEnabled() && tileCacheSupported() && sampleBytes <= TILE_CACHE_MAX_TILE_BYTES) {
                        try {
                            const cache = await openTileCache(tileCacheName(tilesUrl));
                            if (cache) {
                                await cache.put(tileCacheRequestKey(url), clone);
                                bumpStoredTileCacheUsageBytes(sampleBytes);
                            }
                        } catch (e) {
                            schedulePersistentTileCacheUsageMeasure(0);
                        }
                    }
                }
            } catch (e) {
            }
        }
        if (tilePrefetchSizeSampleToken !== token) return;
        rememberTileSizeSample(sampleBytes);
        setTilePrefetchEstimate(plan, false);
    });
}

function tileFetchAllowedForUrl(url) {
    return /^https?:/i.test(String(url || "")) || /^gs26:\/\//i.test(String(url || ""));
}

function tileCacheRequestKey(url) {
    const raw = String(url || "");
    if (/^https?:/i.test(raw)) return raw;
    return `https://gs26.tile-cache.local/${encodeURIComponent(raw)}`;
}

function canonicalTileSourceKey(tilesUrl) {
    return String(tilesUrl || "").trim();
}

function hashTileSourceKey(tilesUrl) {
    const value = canonicalTileSourceKey(tilesUrl);
    let hash = 0x811c9dc5;
    for (let i = 0; i < value.length; i++) {
        hash ^= value.charCodeAt(i);
        hash = Math.imul(hash, 0x01000193) >>> 0;
    }
    return hash.toString(16).padStart(8, "0");
}

function isGroundMapTileCacheName(name) {
    return TILE_CACHE_PREFIXES.some((prefix) => String(name || "").startsWith(prefix));
}

function cloneTileArrayBuffer(data) {
    if (!data || typeof data.byteLength !== "number") return data;
    try {
        return data.slice(0);
    } catch (e) {
        return data;
    }
}

function tileMemoryKey(cacheName, url) {
    return `${cacheName}\n${tileCacheRequestKey(url)}`;
}

function isRasterTileData(data) {
    if (!data || data.byteLength < 3) return false;
    const b = new Uint8Array(data);
    return (b[0] === 255 && b[1] === 216 && b[2] === 255)
        || (b.length >= 8 && b[0] === 137 && b[1] === 80 && b[2] === 78 && b[3] === 71 && b[4] === 13 && b[5] === 10 && b[6] === 26 && b[7] === 10)
        || (b.length >= 12 && b[0] === 82 && b[1] === 73 && b[2] === 70 && b[3] === 70 && b[8] === 87 && b[9] === 69 && b[10] === 66 && b[11] === 80);
}

async function fetchRasterTile(cacheName, url) {
    const response = await fetch(url);
    if (response.status === 204 || !response.ok) {
        if ([204, 404, 410].includes(response.status)) rememberMissingTile(cacheName, url, response.status);
        throw new Error(`tile fetch failed: ${response.status}`);
    }
    // Validate before returning the response to any cache/prefetch branch.
    // An HTML fallback, SVG, or empty 200 response is not a raster tile.
    if (!isRasterTileData(await response.clone().arrayBuffer())) {
        rememberMissingTile(cacheName, url, response.status);
        throw new Error("tile fetch failed: response is not a PNG, JPEG or WebP image");
    }
    return response;
}

async function readValidatedCachedTile(cacheName, url, cached) {
    if (cached && cached.ok && cached.status !== 204) {
        const data = await cached.arrayBuffer();
        if (isRasterTileData(data)) return data;
    }
    if (cached) {
        await runBrowserTileCacheOp(async () => {
            const cache = await openTileCache(cacheName);
            if (cache) await cache.delete(tileCacheRequestKey(url));
        });
    }
    return null;
}

function transparentTileFallbackArrayBuffer() {
    return TRANSPARENT_TILE_BYTES.slice().buffer;
}

async function transparentTileArrayBuffer() {
    if (!transparentTileArrayBufferPromise) {
        transparentTileArrayBufferPromise = Promise.resolve(transparentTileFallbackArrayBuffer());
    }
    return cloneTileArrayBuffer(await transparentTileArrayBufferPromise);
}

function tileMissingKey(cacheName, url) {
    return tileMemoryKey(cacheName, url);
}

function rememberMissingTile(cacheName, url, status = 0) {
    if (!cacheName || !url) return;
    tileMissingCache.set(tileMissingKey(cacheName, url), {
        expiresAt: Date.now() + TILE_MISSING_CACHE_TTL_MS, status,
    });
}

function forgetMissingTile(cacheName, url) {
    if (!cacheName || !url) return;
    tileMissingCache.delete(tileMissingKey(cacheName, url));
}

function isKnownMissingTile(cacheName, url) {
    if (!cacheName || !url) return false;
    const key = tileMissingKey(cacheName, url);
    const entry = tileMissingCache.get(key);
    if (!entry) return false;
    if (Date.now() >= entry.expiresAt) {
        tileMissingCache.delete(key);
        return false;
    }
    return true;
}

function readTileMemoryCache(cacheName, url) {
    if (!tileCacheEnabled()) return null;
    const key = tileMemoryKey(cacheName, url);
    const entry = tileMemoryCache.get(key);
    if (!entry || !entry.data) return null;
    tileMemoryCache.delete(key);
    tileMemoryCache.set(key, entry);
    return cloneTileArrayBuffer(entry.data);
}

function hasTileMemoryCache(cacheName, url) {
    if (!tileCacheEnabled()) return false;
    const key = tileMemoryKey(cacheName, url);
    const entry = tileMemoryCache.get(key);
    if (!entry || !entry.data) return false;
    tileMemoryCache.delete(key);
    tileMemoryCache.set(key, entry);
    return true;
}

function writeTileMemoryCache(cacheName, url, data) {
    if (!tileCacheEnabled()) return;
    if (!isRasterTileData(data)) return;
    if (data.byteLength > TILE_CACHE_MAX_TILE_BYTES) return;
    if (TILE_MEMORY_CACHE_MAX_BYTES <= 0) return;
    const key = tileMemoryKey(cacheName, url);
    const existing = tileMemoryCache.get(key);
    if (existing && Number.isFinite(existing.bytes)) {
        tileMemoryCacheBytes = Math.max(0, tileMemoryCacheBytes - existing.bytes);
        tileMemoryCache.delete(key);
    }
    const bytes = data.byteLength;
    tileMemoryCache.set(key, {data: cloneTileArrayBuffer(data), bytes});
    tileMemoryCacheBytes += bytes;
    while (tileMemoryCacheBytes > TILE_MEMORY_CACHE_MAX_BYTES && tileMemoryCache.size > 0) {
        const firstKey = tileMemoryCache.keys().next().value;
        const removed = tileMemoryCache.get(firstKey);
        tileMemoryCache.delete(firstKey);
        if (removed && Number.isFinite(removed.bytes)) {
            tileMemoryCacheBytes = Math.max(0, tileMemoryCacheBytes - removed.bytes);
        }
    }
}

async function openTileCache(cacheName) {
    if (!tileCacheSupported() || !tileCacheEnabled()) return null;
    if (tilePersistentClearPromise) {
        try {
            await tilePersistentClearPromise;
        } catch (e) {
        }
    }
    if (!tileCacheHandles.has(cacheName)) {
        tileCacheHandles.set(cacheName, caches.open(cacheName).catch((e) => {
            tileCacheHandles.delete(cacheName);
            throw e;
        }));
    }
    return await tileCacheHandles.get(cacheName);
}

function inflightTileFetchKey(cacheName, url) {
    return `${cacheName}\n${tileCacheRequestKey(url)}`;
}

function runInflightTileFetch(cacheName, url, factory) {
    const key = inflightTileFetchKey(cacheName, url);
    const existing = tileFetchInflight.get(key);
    if (existing) return existing;
    const created = Promise.resolve()
        .then(factory)
        .finally(() => {
            if (tileFetchInflight.get(key) === created) {
                tileFetchInflight.delete(key);
            }
        });
    tileFetchInflight.set(key, created);
    return created;
}

function requestPersistentTileStorage() {
    try {
        if (!tileCacheEnabled()) return;
        if (!navigator.storage || typeof navigator.storage.persist !== "function") return;
        if (window.__gs26_tile_storage_persist_requested) return;
        window.__gs26_tile_storage_persist_requested = true;
        navigator.storage.persist().catch(() => {
        });
    } catch (e) {
    }
}

function clearTileRuntimeCaches(options = {}) {
    tileMemoryCache.clear();
    tileMemoryCacheBytes = 0;
    tileMissingCache.clear();
    tileCacheHandles.clear();
    tileFetchInflight.clear();
    if (tileCacheSweepTimer) {
        clearTimeout(tileCacheSweepTimer);
        tileCacheSweepTimer = null;
    }
    suppressHighResPrefetch(500);
    stopTrackingTilePrefetch();
    currentPrefetchKey = null;
    autoHighResPrefetchCompleted = false;
    setTilePrefetchState({
        key: "", state: "idle", pending: 0, completed: 0, failed: 0, lastStartedAt: 0, lastCompletedAt: 0,
    });
    if (options.clearZoomMetadata === true) {
        try {
            window.__gs26_ground_map_max_zoom_json = "";
            if (window.localStorage) {
                window.localStorage.removeItem(MAP_MAX_ZOOM_STORAGE_KEY);
            }
        } catch (e) {
        }
    }
}

async function clearPersistentTileCaches(options = {}) {
    if (!tileCacheSupported() || typeof caches.keys !== "function") return;
    const keepName = options.keepName || "";
    const keys = await caches.keys();
    await Promise.all(keys
        .filter((key) => isGroundMapTileCacheName(key) && key !== keepName)
        .map((key) => caches.delete(key)));
    if (!keepName) {
        setStoredTileCacheUsageBytes(0);
        forgetPrecacheDone();
    } else {
        schedulePersistentTileCacheUsageMeasure(0);
    }
}

async function clearAllGroundMapTileCaches() {
    clearTileRuntimeCaches({clearZoomMetadata: true});
    tilePersistentClearPromise = clearPersistentTileCaches()
        .finally(() => {
            tilePersistentClearPromise = null;
        });
    await tilePersistentClearPromise;
}

function invalidateTileCachesForUrlChange() {
    clearTileRuntimeCaches({clearZoomMetadata: true});
    tilePersistentClearPromise = Promise.resolve().then(async () => {
        try {
            await clearPersistentTileCaches();
        } catch (e) {
            if (mapDebugLoggingEnabled()) console.warn("[GS26 map] url cache invalidation failed", e);
        }
    }).finally(() => {
        tilePersistentClearPromise = null;
    });
}

function shouldRunAutomaticHighResPrefetch() {
    return !autoHighResPrefetchCompleted;
}

function idleDelay(callback, timeoutMs) {
    if (typeof window !== "undefined" && typeof window.requestIdleCallback === "function") {
        return {kind: "idle", handle: window.requestIdleCallback(callback, {timeout: timeoutMs})};
    }
    return {kind: "timeout", handle: setTimeout(callback, timeoutMs)};
}

function timeoutDelay(callback, timeoutMs) {
    return {kind: "timeout", handle: setTimeout(callback, timeoutMs)};
}

function cancelIdleDelay(timer) {
    if (!timer) return;
    if (timer.kind === "idle" && typeof window !== "undefined" && typeof window.cancelIdleCallback === "function") {
        try {
            window.cancelIdleCallback(timer.handle);
            return;
        } catch (e) {
        }
    }
    clearTimeout(timer.handle);
}

function suppressHighResPrefetch(ms) {
    prefetchSuppressedUntilMs = Math.max(prefetchSuppressedUntilMs, Date.now() + Math.max(0, Number(ms) || 0));
    if (tilePrefetchTimer) {
        cancelIdleDelay(tilePrefetchTimer);
        tilePrefetchTimer = null;
    }
    tilePrefetchRunId += 1;
}

function stopTrackingTilePrefetch() {
    if (tileTrackingPrefetchTimer) {
        cancelIdleDelay(tileTrackingPrefetchTimer);
        tileTrackingPrefetchTimer = null;
    }
    if (tileTrackingPrefetchInterval) {
        clearInterval(tileTrackingPrefetchInterval);
        tileTrackingPrefetchInterval = null;
    }
    currentTrackingPrefetchKey = null;
    tileTrackingPrefetchRunId += 1;
    tileTrackingPrefetchActive = false;
}

function tileCacheName(tilesUrl) {
    const label = canonicalTileSourceKey(tilesUrl)
        .replace(/[^a-z0-9]+/gi, "_")
        .replace(/^_+|_+$/g, "")
        .toLowerCase()
        .slice(0, 48) || "default";
    return `${TILE_CACHE_PREFIX}${hashTileSourceKey(tilesUrl)}:${label}`;
}

function resolveTileUrl(z, x, y) {
    if (!currentTilesUrl) return "";
    const coord = normalizeTileCoord(z, x, y);
    if (!coord) return "";
    return String(currentTilesUrl)
        .replace("{z}", String(coord.z))
        .replace("{x}", String(coord.x))
        .replace("{y}", String(coord.y));
}

function effectivePrefetchTilesUrl() {
    return String(currentTilesUrl || window.__gs26_tiles_url || "").trim();
}

function effectivePrefetchMaxNativeZoom(tilesUrl) {
    const candidates = [currentMaxNativeZoom, window.__gs26_max_native_zoom, loadPersistedMaxNativeZoom(tilesUrl), DEFAULT_MAX_NATIVE_ZOOM,];
    let best = null;
    for (const raw of candidates) {
        if (raw == null || raw === "") continue;
        const value = Number(raw);
        if (Number.isFinite(value)) {
            const zoom = clampMaxNativeZoom(value);
            best = best == null ? zoom : Math.max(best, zoom);
        }
    }
    return best == null ? DEFAULT_MAX_NATIVE_ZOOM : best;
}

function resolvePrefetchTileUrl(tilesUrl, z, x, y) {
    const coord = normalizeTileCoord(z, x, y);
    if (!coord) return "";
    return String(tilesUrl || "")
        .replace("{z}", String(coord.z))
        .replace("{x}", String(coord.x))
        .replace("{y}", String(coord.y));
}

function tileProtocolTemplate() {
    return `${TILE_PROTOCOL}://tiles/{z}/{x}/{y}.jpg`;
}

function isBrowserHostedMapRuntime() {
    try {
        const protocol = String(window.location && window.location.protocol || "");
        return /^https?:$/i.test(protocol);
    } catch (e) {
        return false;
    }
}

function shouldUseNativeTileTemplate(tilesUrl) {
    const url = String(tilesUrl || "");
    if (isAndroidPlatform() && /^https:\/\/gs26\.local\/tiles\//i.test(url)) {
        return true;
    }
    // Browser HTTP tiles must use the validating protocol too: proxies and
    // missing static assets can return an HTML/SVG body with HTTP 200.
    return /^gs26:\/\//i.test(url) && !isIosPlatform() && !tileCacheEnabled();
}

function tilesUseNativeProxy() {
    return shouldUseNativeTileTemplate(currentTilesUrl);
}

function effectiveMinZoom() {
    const runtimeMin = Number.isFinite(currentMinZoom) ? Math.max(DEFAULT_SAFE_MIN_ZOOM, currentMinZoom) : DEFAULT_SAFE_MIN_ZOOM;
    return Math.max(MIN_ZOOM, runtimeMin);
}

function raiseRuntimeMinZoom(minZoom) {
    const nextMin = Math.max(DEFAULT_SAFE_MIN_ZOOM, Math.floor(Number(minZoom)));
    if (!Number.isFinite(nextMin)) return;
    if (Number.isFinite(currentMinZoom) && currentMinZoom >= nextMin) return;
    currentMinZoom = nextMin;
    try {
        if (groundMap && typeof groundMap.setMinZoom === "function") {
            groundMap.setMinZoom(effectiveMinZoom());
        }
        if (groundMap && typeof groundMap.getZoom === "function" && groundMap.getZoom() < effectiveMinZoom()) {
            markInternalCameraUpdate(160);
            groundMap.jumpTo({
                zoom: effectiveMinZoom(), bearing: mapBearingDeg,
            });
            rememberMapView();
        }
    } catch (e) {
    }
    persistTileZoomRange(effectivePrefetchTilesUrl(), currentMinZoom, Number.isFinite(currentMaxNativeZoom) ? currentMaxNativeZoom : DEFAULT_MAX_NATIVE_ZOOM);
    updateZoomControlAppearance();
}

// An absent tile says nothing about the minimum usable zoom. Keep navigation
// enabled while an offline map download is incomplete, and retry visible gaps.
function refreshMissingMapTiles() {
    tileMissingCache.clear();
    if (rasterFallbackActive) {
        const container = document.getElementById("ground-map");
        const layers = container && container.__gs26RasterLayers;
        if (layers) for (const [url, img] of layers.tiles) {
            if (img.complete && img.naturalWidth === 0) { img.remove(); layers.tiles.delete(url); }
        }
        if (container) renderRasterFallbackMap();
    } else if (groundMap) {
        const source = groundMap.getSource(TILE_SOURCE_ID);
        if (source && typeof source.setTiles === "function") {
            source.setTiles([shouldUseNativeTileTemplate(currentTilesUrl) ? currentTilesUrl : tileProtocolTemplate()]);
        }
    }
}

function scheduleMissingTileRefresh() {
    if (missingTileRefreshTimer != null) return;
    missingTileRefreshTimer = setTimeout(safeMapCallback("missing map tile refresh", () => {
        missingTileRefreshTimer = null;
        const container = document.getElementById("ground-map");
        if (!container || container.clientWidth === 0) return;
        if (document.hidden) { scheduleMissingTileRefresh(); return; }
        refreshMissingMapTiles();
    }), 15000);
}

function normalizeTileCoord(z, x, y) {
    let zi = Math.floor(Number(z));
    if (!Number.isFinite(zi)) return null;
    const minZoom = effectiveMinZoom();
    if (zi < minZoom) {
        return null;
    }
    const scale = Math.pow(2, zi);
    if (!Number.isFinite(scale) || scale < 1) return null;
    let xi = Math.floor(Number(x));
    let yi = Math.floor(Number(y));
    if (!Number.isFinite(xi) || !Number.isFinite(yi)) return null;
    xi = Math.max(0, Math.min(scale - 1, xi));
    yi = Math.max(0, Math.min(scale - 1, yi));
    return {z: zi, x: xi, y: yi};
}

function mapPrefetchEnabled() {
    if (!tileCacheEnabled()) return false;
    try {
        if (typeof window !== "undefined" && typeof window.__gs26_prefetch_enabled === "boolean") {
            return window.__gs26_prefetch_enabled;
        }
        if (typeof window !== "undefined" && window.localStorage) {
            return (window.localStorage.getItem("gs_map_prefetch_enabled") || "on") !== "off";
        }
    } catch (e) {
    }
    return true;
}

function parseTileProtocolRequest(url) {
    const match = String(url || "").match(/^gs26map:\/\/tiles\/(-?\d+)\/(-?\d+)\/(-?\d+)\.jpg(?:\?.*)?$/i);
    if (!match) return null;
    return normalizeTileCoord(match[1], match[2], match[3]);
}

function mapFirstPaintNativeZoomFor(zoom) {
    const requested = Math.floor(Number(zoom));
    const nativeMax = Number.isFinite(currentMaxNativeZoom) ? currentMaxNativeZoom : DEFAULT_MAX_NATIVE_ZOOM;
    if (!Number.isFinite(requested)) return effectiveMinZoom();
    return Math.max(effectiveMinZoom(), Math.min(nativeMax, requested));
}

function setMapContainerFirstPaintHidden(hidden) {
    const container = document.getElementById("ground-map");
    if (!container) return;
    try {
        container.style.backgroundColor = MAP_BACKGROUND_COLOR;
    } catch (e) {
    }
    try {
        container.style.transition = hidden ? "none" : `opacity ${MAP_FIRST_PAINT_FADE_MS}ms ease-out`;
        container.style.opacity = "1";
    } catch (e) {
    }
}

function finishMapFirstPaintGate(reason) {
    if (!mapFirstPaintGateActive) return;
    mapFirstPaintGateActive = false;
    if (mapFirstPaintTimer != null) {
        clearTimeout(mapFirstPaintTimer);
        mapFirstPaintTimer = null;
    }
    mapFirstPaintTargetZoom = null;
    setMapContainerFirstPaintHidden(false);
    logMapInitTiming("first-paint", {reason});
}

function maybeFinishMapFirstPaintFromTile(coords) {
    if (!mapFirstPaintGateActive || !coords) return;
    const targetZoom = Number.isFinite(mapFirstPaintTargetZoom) ? mapFirstPaintTargetZoom : MIN_ZOOM;
    if (Number(coords.z) >= targetZoom) {
        requestAnimationFrame(safeMapCallback("map first paint frame", () => {
            requestAnimationFrame(safeMapCallback("map first paint frame", () => finishMapFirstPaintGate("target-tile")));
        }));
    }
}

function startMapFirstPaintGate(zoom) {
    if (mapFirstPaintTimer != null) {
        clearTimeout(mapFirstPaintTimer);
        mapFirstPaintTimer = null;
    }
    mapFirstPaintGateActive = true;
    mapFirstPaintTargetZoom = mapFirstPaintNativeZoomFor(zoom);
    setMapContainerFirstPaintHidden(true);
    mapFirstPaintTimer = setTimeout(safeMapCallback("map first paint timeout", () => {
        finishMapFirstPaintGate("timeout");
    }), MAP_FIRST_PAINT_GATE_TIMEOUT_MS);
}

function warmInitialMapTilesFromCache(tilesUrl, center, zoom, container = null) {
    try {
        if (typeof window !== "undefined" && window.location && /^https?:$/i.test(String(window.location.protocol || ""))) {
            return Promise.resolve(false);
        }
    } catch (e) {
    }
    if (!tileCacheSupported() || !tileFetchAllowedForUrl(tilesUrl) || !Array.isArray(center)) return Promise.resolve(false);
    const lon = Number(center[0]);
    const lat = Number(center[1]);
    if (!Number.isFinite(lat) || !Number.isFinite(lon)) return Promise.resolve(false);
    const nativeZoom = mapFirstPaintNativeZoomFor(zoom);
    let coords = [];
    if (container) {
        coords = tileCoordsForViewportAround(lat, lon, nativeZoom, 1);
    }
    if (!coords.length) {
        coords = tileCoordsAroundTileRadius(lat, lon, nativeZoom, 1);
    }
    coords = coords.slice(0, STARTUP_CACHE_WARM_MAX_TILES);
    if (!coords.length) return Promise.resolve(false);
    const cacheName = tileCacheName(tilesUrl);
    return Promise.resolve().then(async () => {
        let foundCachedTile = false;
        let nextIndex = 0;
        const workerCount = Math.max(1, Math.min(STARTUP_CACHE_WARM_CONCURRENCY, coords.length));
        const workers = Array.from({length: workerCount}, async () => {
            while (nextIndex < coords.length) {
                const coord = coords[nextIndex++];
                if (currentTilesUrl !== tilesUrl) return;
                const url = resolvePrefetchTileUrl(tilesUrl, coord.z, coord.x, coord.y);
                if (!url) continue;
                const cached = await readCachedTileArrayBuffer(cacheName, url);
                if (cached) {
                    foundCachedTile = true;
                    maybeFinishMapFirstPaintFromTile(coord);
                }
            }
        });
        await Promise.all(workers);
        if (foundCachedTile) {
            logMapInitTiming("first-tile", {source: "startup-cache-warm"});
            if (groundMap && typeof groundMap.triggerRepaint === "function") {
                groundMap.triggerRepaint();
            }
        }
        return foundCachedTile;
    }).catch(() => false);
}

function usePersistedCachedZoomForStartup(tilesUrl, desiredZoom) {
    const cachedNativeZoom = loadPersistedMaxNativeZoom(tilesUrl);
    const requestedNativeZoom = Math.floor(Number(desiredZoom));
    if (!Number.isFinite(cachedNativeZoom) || !Number.isFinite(requestedNativeZoom)) return;
    if (cachedNativeZoom < requestedNativeZoom || currentMaxNativeZoom >= requestedNativeZoom) return;
    currentMaxNativeZoom = Math.max(currentMaxNativeZoom, Math.min(cachedNativeZoom, requestedNativeZoom));
    currentMaxZoom = Math.max(Number.isFinite(currentMaxZoom) ? currentMaxZoom : DEFAULT_SAFE_MIN_ZOOM, Math.min(MAX_DISPLAY_ZOOM_LIMIT, currentMaxNativeZoom + DEFAULT_MAX_OVERZOOM_DELTA));
    try {
        window.__gs26_max_native_zoom = currentMaxNativeZoom;
    } catch (e) {
    }
}

function renderAfterStartupCacheWarm(warmPromise) {
    Promise.resolve(warmPromise).then((foundCachedTile) => {
        if (!foundCachedTile) return;
        if (groundMap && typeof groundMap.triggerRepaint === "function") {
            groundMap.triggerRepaint();
        }
    });
}

function ensureMapProtocolOnce() {
    if (maplibreProtocolInstalled) return;
    const maplibre = getMapLibre();
    if (typeof maplibre.addProtocol !== "function") return;

    maplibre.addProtocol(TILE_PROTOCOL, async (params) => {
        let coords = null;
        let url = "";
        let cacheName = "";
        try {
            coords = parseTileProtocolRequest(params && params.url);
            if (!coords) {
                return {data: await transparentTileArrayBuffer()};
            }
            const local = localStationTiles();
            if (local) {
                const bytes = local.get(`${coords.z}/${coords.x}/${coords.y}`);
                maybeFinishMapFirstPaintFromTile(coords);
                return {data: bytes ? bytes.slice().buffer : await transparentTileArrayBuffer()};
            }
            url = resolveTileUrl(coords.z, coords.x, coords.y);
            if (!url) {
                return {data: await transparentTileArrayBuffer()};
            }
            cacheName = tileCacheName(currentTilesUrl);
            if (isKnownMissingTile(cacheName, url)) {
                scheduleMissingTileRefresh();
                return {data: await transparentTileArrayBuffer()};
            }
            const cacheLookupOptions = mapFirstPaintGateActive ? {timeoutMs: STARTUP_TILE_CACHE_LOOKUP_BUDGET_MS} : undefined;
            const cached = await readCachedTileArrayBuffer(cacheName, url, cacheLookupOptions);
            if (cached) {
                logMapInitTiming("first-tile", {source: "cache", url});
                maybeFinishMapFirstPaintFromTile(coords);
                return {data: cached};
            }
            const data = await fetchAndCacheTileArrayBuffer(cacheName, url, {skipCacheLookup: true});
            logMapInitTiming("first-tile", {source: "fetch", url});
            maybeFinishMapFirstPaintFromTile(coords);
            return {data};
        } catch (primaryError) {
            try {
                const cached = await readCachedTileArrayBuffer(cacheName, url);
                if (cached) {
                    logMapInitTiming("first-tile", {source: "cache-after-error", url});
                    maybeFinishMapFirstPaintFromTile(coords);
                    return {data: cached};
                }
                rememberMissingTile(cacheName, url, 0);
                scheduleMissingTileRefresh();
                maybeFinishMapFirstPaintFromTile(coords);
            } catch (fallbackError) {
                reportMapRuntimeError("tile protocol fallback failed", fallbackError);
            }
            if (!isExpectedTileFallbackError(primaryError)) {
                reportMapRuntimeError("tile protocol returned transparent tile", primaryError);
            }
            return {data: await transparentTileArrayBuffer()};
        }
    });
    maplibreProtocolInstalled = true;
}

function logMapInitTiming(label, extra = {}) {
    if (!mapDebugLoggingEnabled()) return;
    if (label === "first-tile") {
        if (firstTileTimingLogged) return;
        firstTileTimingLogged = true;
    }
    if (mapInitTimingLogged && label !== "first-tile" && label !== "first-paint") return;
    try {
        const elapsed = mapInitStartedAtMs > 0 ? Math.round(Date.now() - mapInitStartedAtMs) : null;
        console.info("[GS26 map timing]", label, {elapsedMs: elapsed, ...extra});
    } catch (e) {
    }
    if (label === "load") {
        mapInitTimingLogged = true;
    }
}

function shouldBypassPersistentTileCacheRead() {
    if (mapInitStartedAtMs <= 0) return false;
    return (Date.now() - mapInitStartedAtMs) < STARTUP_CACHE_BYPASS_MS;
}

async function readCachedTileArrayBuffer(cacheName, url, options = {}) {
    if (!tileCacheEnabled() || !tileCacheSupported() || !url) return null;
    const hot = readTileMemoryCache(cacheName, url);
    if (hot) return hot;
    if (options.allowPersistent !== true && shouldBypassPersistentTileCacheRead()) {
        return null;
    }
    const originalPersistentPromise = readPersistentTileArrayBuffer(cacheName, url);
    let persistentPromise = originalPersistentPromise;
    const timeoutMs = Number(options.timeoutMs);
    if (Number.isFinite(timeoutMs) && timeoutMs > 0) {
        originalPersistentPromise.then((delayedPersistent) => {
            if (delayedPersistent) writeTileMemoryCache(cacheName, url, delayedPersistent);
        }).catch(() => {
        });
        persistentPromise = Promise.race([originalPersistentPromise, new Promise((resolve) => setTimeout(() => resolve(null), timeoutMs)),]);
    }
    const persistent = await persistentPromise;
    if (!persistent) return null;
    writeTileMemoryCache(cacheName, url, persistent);
    return cloneTileArrayBuffer(persistent);
}

async function readPersistentTileArrayBuffer(cacheName, url) {
    if (!tileCacheEnabled() || !tileCacheSupported() || !url) return null;
    try {
        const cached = await runBrowserTileCacheOp(async () => {
            const cache = await openTileCache(cacheName);
            return await cache.match(tileCacheRequestKey(url), {ignoreVary: true});
        });
        return await readValidatedCachedTile(cacheName, url, cached);
    } catch (e) {
        if (mapDebugLoggingEnabled()) console.warn("[GS26 map] cache read failed", url, e);
        return null;
    }
}

async function fetchAndCacheTileArrayBuffer(cacheName, url, options = {}) {
    if (!url) throw new Error("tile url missing");
    if (!tileFetchAllowedForUrl(url)) throw new Error(`unsupported tile url: ${url}`);
    if (isKnownMissingTile(cacheName, url)) {
        throw new Error("tile known missing");
    }

    if (!tileCacheEnabled() || !tileCacheSupported()) {
        await yieldBrowserTileWork();
        const response = await fetchRasterTile(cacheName, url);
        if (!response.ok) {
            if (response.status === 404 || response.status === 410) {
                rememberMissingTile(cacheName, url, response.status);
            }
            throw new Error(`tile fetch failed: ${response.status}`);
        }
        await yieldBrowserTileWork();
        return await response.arrayBuffer();
    }

    if (options.skipCacheLookup !== true) {
        const hot = await readCachedTileArrayBuffer(cacheName, url);
        if (hot) return hot;
    }

    if (options.skipCacheLookup === true) {
        const data = await runInflightTileFetch(cacheName, url, async () => {
            await yieldBrowserTileWork();
            const response = await fetchRasterTile(cacheName, url);
            if (!response.ok) {
                if (response.status === 404 || response.status === 410) {
                    rememberMissingTile(cacheName, url, response.status);
                }
                throw new Error(`tile fetch failed: ${response.status}`);
            }
            await yieldBrowserTileWork();
            const data = await response.arrayBuffer();
            await yieldBrowserTileWork();
            writeTileMemoryCache(cacheName, url, data);
            forgetMissingTile(cacheName, url);
            if (data.byteLength <= TILE_CACHE_MAX_TILE_BYTES) {
                const headers = new Headers(response.headers);
                const cacheResponse = new Response(cloneTileArrayBuffer(data), {
                    status: response.status, statusText: response.statusText, headers,
                });
                Promise.resolve().then(async () => {
                    try {
                        await runBrowserTileCacheOp(async () => {
                            const cache = await openTileCache(cacheName);
                            if (cache) {
                                await cache.put(tileCacheRequestKey(url), cacheResponse);
                                bumpStoredTileCacheUsageBytes(data.byteLength);
                            }
                        });
                    } catch (e) {
                        if (mapDebugLoggingEnabled()) console.warn("[GS26 map] cache put failed", url, e);
                        schedulePersistentTileCacheUsageMeasure(0);
                    }
                });
            }
            return cloneTileArrayBuffer(data);
        });
        return cloneTileArrayBuffer(data);
    }

    const cache = await runBrowserTileCacheOp(async () => await openTileCache(cacheName));
    if (!cache) {
        await yieldBrowserTileWork();
        const response = await fetchRasterTile(cacheName, url);
        if (!response.ok) {
            if (response.status === 404 || response.status === 410) {
                rememberMissingTile(cacheName, url, response.status);
            }
            throw new Error(`tile fetch failed: ${response.status}`);
        }
        await yieldBrowserTileWork();
        return await response.arrayBuffer();
    }
    const cacheKey = tileCacheRequestKey(url);
    const cached = await runBrowserTileCacheOp(async () => await cache.match(cacheKey, {ignoreVary: true}));
    const cachedData = await readValidatedCachedTile(cacheName, url, cached);
    if (cachedData) {
        writeTileMemoryCache(cacheName, url, cachedData);
        forgetMissingTile(cacheName, url);
        return cloneTileArrayBuffer(cachedData);
    }

    if (options.cacheOnly === true) {
        throw new Error("tile cache miss");
    }

    const data = await runInflightTileFetch(cacheName, url, async () => {
        await yieldBrowserTileWork();
        const response = await fetchRasterTile(cacheName, url);
        if (!response.ok) {
            if (response.status === 404 || response.status === 410) {
                rememberMissingTile(cacheName, url, response.status);
            }
            throw new Error(`tile fetch failed: ${response.status}`);
        }
        await yieldBrowserTileWork();
        const data = await response.arrayBuffer();
        await yieldBrowserTileWork();
        rememberTileSizeSample(data.byteLength);
        writeTileMemoryCache(cacheName, url, data);
        forgetMissingTile(cacheName, url);
        if (data.byteLength <= TILE_CACHE_MAX_TILE_BYTES) {
            const headers = new Headers(response.headers);
            const cacheResponse = new Response(cloneTileArrayBuffer(data), {
                status: response.status, statusText: response.statusText, headers,
            });
            Promise.resolve().then(async () => {
                try {
                    await runBrowserTileCacheOp(async () => {
                        await cache.put(cacheKey, cacheResponse);
                        bumpStoredTileCacheUsageBytes(data.byteLength);
                    });
                } catch (e) {
                    if (mapDebugLoggingEnabled()) console.warn("[GS26 map] cache put failed", url, e);
                    schedulePersistentTileCacheUsageMeasure(0);
                }
            });
        }
        return cloneTileArrayBuffer(data);
    });
    return cloneTileArrayBuffer(data);
}

async function prefetchTileToPersistentCache(cacheName, url) {
    if (!url) throw new Error("tile url missing");
    if (!tileFetchAllowedForUrl(url)) throw new Error(`unsupported tile url: ${url}`);
    if (!tileCacheEnabled() || !tileCacheSupported()) return;
    if (isKnownMissingTile(cacheName, url)) return;
    if (hasTileMemoryCache(cacheName, url)) return;

    const cache = await runBrowserTileCacheOp(async () => await openTileCache(cacheName));
    if (!cache) return;
    const cacheKey = tileCacheRequestKey(url);
    const cached = await runBrowserTileCacheOp(async () => await cache.match(cacheKey, {ignoreVary: true}));
    if (await readValidatedCachedTile(cacheName, url, cached)) {
        forgetMissingTile(cacheName, url);
        return;
    }

    await runInflightTileFetch(cacheName, url, async () => {
        await yieldBrowserTileWork();
        const response = await fetchRasterTile(cacheName, url);
        if (!response.ok) {
            if (response.status === 404 || response.status === 410) {
                rememberMissingTile(cacheName, url, response.status);
            }
            throw new Error(`tile fetch failed: ${response.status}`);
        }
        await yieldBrowserTileWork();
        const contentLengthRaw = response.headers ? response.headers.get("content-length") : null;
        const contentLength = contentLengthRaw == null ? NaN : Number(contentLengthRaw);
        rememberTileSizeSample(contentLength);
        if (Number.isFinite(contentLength) && contentLength > TILE_CACHE_MAX_TILE_BYTES) {
            return;
        }
        try {
            await runBrowserTileCacheOp(async () => {
                await cache.put(cacheKey, response);
            });
            forgetMissingTile(cacheName, url);
            if (Number.isFinite(contentLength) && contentLength >= 0) {
                bumpStoredTileCacheUsageBytes(contentLength);
            } else {
                schedulePersistentTileCacheUsageMeasure(0);
            }
        } catch (e) {
            if (mapDebugLoggingEnabled()) console.warn("[GS26 map] cache put failed", url, e);
            schedulePersistentTileCacheUsageMeasure(0);
        }
    });
}

function warmTileInBackground(cacheName, url) {
    Promise.resolve().then(async () => {
        try {
            await prefetchTileToPersistentCache(cacheName, url);
        } catch (e) {
        }
    });
}

function setTilePrefetchState(next) {
    const context = publishTilePrefetchContextState();
    const nextState = {
        ...tilePrefetchState,
        detail: "",
        userAvailable: context.userAvailable,
        rocketAvailable: context.rocketAvailable,
        userStatus: context.userStatus,
        rocketStatus: context.rocketStatus,
        contextStatus: context.summaryStatus,
        userMessage: context.userMessage,
        rocketMessage: context.rocketMessage,
        contextMessage: context.summaryMessage, ...next,
    };
    const stateChanged = !shallowPrefetchStateEqual(tilePrefetchState, nextState);
    tilePrefetchState = stateChanged ? nextState : tilePrefetchState;
    if (stateChanged) {
        try {
            window.__gs26_ground_map_cache_state = {...tilePrefetchState};
            window.__gs26_ground_map_cache_ready = tilePrefetchState.state === "ready";
        } catch (e) {
        }
    }
}

function buildTilePrefetchContextState() {
    const hasUser = Array.isArray(prefetchUserLatLng) && isUsableUserLatLng(prefetchUserLatLng[0], prefetchUserLatLng[1]);
    const hasRocket = Array.isArray(prefetchRocketLatLng) && isUsableLatLng(prefetchRocketLatLng[0], prefetchRocketLatLng[1]);
    let summaryStatus = "ready";
    let summaryMessage = "User and rocket prefetch are ready.";
    if (!hasUser && !hasRocket) {
        summaryStatus = "waiting-user-and-rocket";
        summaryMessage = "Waiting for user location and rocket telemetry.";
    } else if (!hasUser) {
        summaryStatus = "waiting-user";
        summaryMessage = "User prefetch is deferred until location is available.";
    } else if (!hasRocket) {
        summaryStatus = "waiting-rocket";
        summaryMessage = "Rocket prefetch is deferred until telemetry is available.";
    }
    return {
        userAvailable: hasUser,
        rocketAvailable: hasRocket,
        userStatus: hasUser ? "ready" : "waiting",
        rocketStatus: hasRocket ? "ready" : "waiting",
        summaryStatus,
        userMessage: hasUser ? "Ready" : "Waiting for user location.",
        rocketMessage: hasRocket ? "Ready" : "Waiting for rocket telemetry.",
        summaryMessage,
        updatedAt: Date.now(),
    };
}

function publishTilePrefetchContextState() {
    const nextContextState = buildTilePrefetchContextState();
    const contextChanged = !shallowPrefetchStateEqual(
        {...tilePrefetchContextState, updatedAt: 0},
        {...nextContextState, updatedAt: 0},
    );
    tilePrefetchContextState = contextChanged ? nextContextState : tilePrefetchContextState;
    if (contextChanged) {
        try {
            window.__gs26_ground_map_prefetch_context = {...tilePrefetchContextState};
        } catch (e) {
        }
    }
    return tilePrefetchContextState;
}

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

function isUsableLatLng(lat, lon) {
    if (!Number.isFinite(lat) || !Number.isFinite(lon)) return false;
    if (Math.abs(lat) > 85.05112878 || Math.abs(lon) > 180.0) return false;
    return true;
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

function overlayFeatureCollection(rocketLatLng, userLatLng, headingDeg, stations, simTrackPoints) {
    const features = [];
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
    if (Array.isArray(rocketLatLng)) {
        features.push({
            type: "Feature",
            geometry: {
                type: "Point", coordinates: [rocketLatLng[1], rocketLatLng[0]],
            },
            properties: {role: OVERLAY_ROLE_ROCKET},
        });
    }
    if (Array.isArray(userLatLng)) {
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
    if (Array.isArray(rocketLatLng) && Array.isArray(userLatLng)) {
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

function createUserIconImage() {
    return createMarkerCanvas(48, (ctx, size) => {
        ctx.clearRect(0, 0, size, size);
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.font = "20px system-ui, -apple-system, BlinkMacSystemFont, sans-serif";
        ctx.strokeStyle = "#000000";
        ctx.lineWidth = 3;
        ctx.strokeText("🧍", size * 0.5, size * 0.53);
        ctx.fillText("🧍", size * 0.5, size * 0.53);
    });
}

function createRocketIconImage() {
    return createMarkerCanvas(48, (ctx, size) => {
        ctx.clearRect(0, 0, size, size);
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.font = "32px system-ui, -apple-system, BlinkMacSystemFont, sans-serif";
        ctx.strokeStyle = "#000000";
        ctx.lineWidth = 3;
        ctx.strokeText("🚀", size * 0.5, size * 0.52);
        ctx.fillText("🚀", size * 0.5, size * 0.52);
    });
}

function createHeadingArrowImage() {
    return createMarkerCanvas(64, (ctx, size) => {
        ctx.clearRect(0, 0, size, size);
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.font = "18px system-ui, -apple-system, BlinkMacSystemFont, sans-serif";
        ctx.fillStyle = "#f8fafc";
        ctx.strokeStyle = "#000000";
        ctx.lineWidth = 3;
        // Keep the arrow visually above the user anchor while leaving the symbol
        // itself centered on the shared animation/follow point.
        ctx.strokeText("▲", size * 0.5, size * 0.12);
        ctx.fillText("▲", size * 0.5, size * 0.12);
    });
}

// Live station GPS: solid badge. Saved fallback: dashed amber outline.
function createStationIconImage(label, live) {
    return createMarkerCanvas(64, (ctx, size) => {
        ctx.clearRect(0, 0, size, size);
        const x = 4, y = size * 0.5 - 13, w = size - 8, h = 26;
        ctx.fillStyle = live ? "#0f766e" : "rgba(15, 23, 42, 0.88)";
        ctx.strokeStyle = live ? "#f8fafc" : "#fbbf24";
        ctx.lineWidth = 2;
        if (!live && typeof ctx.setLineDash === "function") ctx.setLineDash([4, 3]);
        ctx.beginPath();
        ctx.rect(x, y, w, h);
        ctx.fill();
        ctx.stroke();
        if (typeof ctx.setLineDash === "function") ctx.setLineDash([]);
        ctx.fillStyle = "#f8fafc";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.font = "bold 14px system-ui, -apple-system, BlinkMacSystemFont, sans-serif";
        ctx.fillText(label, size * 0.5, size * 0.5 + 1);
    });
}

function ensureMapMarkerImages() {
    if (!groundMap || typeof groundMap.hasImage !== "function" || typeof groundMap.addImage !== "function") return;
    for (const role of Object.keys(STATION_LABELS)) {
        for (const live of [true, false]) {
            const id = stationIconImageId(role, live);
            if (!groundMap.hasImage(id)) {
                groundMap.addImage(id, createStationIconImage(STATION_LABELS[role], live), {pixelRatio: 1});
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

function latLonToTileXY(lat, lon, zoom) {
    const scale = Math.pow(2, zoom);
    const clampedLat = clampLat(lat);
    const clampedLon = clampLon(lon);
    const latRad = clampedLat * Math.PI / 180.0;
    const x = Math.floor(((clampedLon + 180.0) / 360.0) * scale);
    const y = Math.floor(((1.0 - Math.log(Math.tan(latRad) + 1.0 / Math.cos(latRad)) / Math.PI) / 2.0) * scale);
    return {
        x: Math.max(0, Math.min(scale - 1, x)), y: Math.max(0, Math.min(scale - 1, y)),
    };
}

function tileCoordsAround(lat, lon, zoom, radiusM) {
    const dLat = radiusM / metersPerDegreeLat();
    const dLon = radiusM / metersPerDegreeLon(lat);
    const north = lat + dLat;
    const south = lat - dLat;
    const east = lon + dLon;
    const west = lon - dLon;
    const nw = latLonToTileXY(north, west, zoom);
    const se = latLonToTileXY(south, east, zoom);
    return tileCoordsForRange(nw, se, zoom, HIGH_RES_PREFETCH_LOCATION_BUFFER_TILES);
}

function tileCoordsForRange(nw, se, zoom, bufferTiles = 0) {
    const coords = [];
    const z = Math.max(effectiveMinZoom(), Math.floor(Number(zoom)));
    if (!Number.isFinite(z)) return coords;
    const scale = Math.pow(2, z);
    if (!Number.isFinite(scale) || scale < 1) return coords;
    const buffer = Math.max(0, Math.floor(Number(bufferTiles) || 0));
    const xMin = Math.max(0, Math.min(nw.x, se.x) - buffer);
    const xMax = Math.min(scale - 1, Math.max(nw.x, se.x) + buffer);
    const yMin = Math.max(0, Math.min(nw.y, se.y) - buffer);
    const yMax = Math.min(scale - 1, Math.max(nw.y, se.y) + buffer);
    for (let x = xMin; x <= xMax; x++) {
        for (let y = yMin; y <= yMax; y++) {
            coords.push({x, y, z});
        }
    }
    return coords;
}

function tileRangeForBounds(bounds, zoom, bufferTiles = 0) {
    if (!bounds) return null;
    const north = bounds.getNorth();
    const south = bounds.getSouth();
    const east = bounds.getEast();
    const west = bounds.getWest();
    const nw = latLonToTileXY(north, west, zoom);
    const se = latLonToTileXY(south, east, zoom);
    return tileRangeForCorners(nw, se, zoom, bufferTiles);
}

function tileRangeForRadius(lat, lon, zoom, radiusM) {
    const dLat = radiusM / metersPerDegreeLat();
    const dLon = radiusM / metersPerDegreeLon(lat);
    const north = lat + dLat;
    const south = lat - dLat;
    const east = lon + dLon;
    const west = lon - dLon;
    const nw = latLonToTileXY(north, west, zoom);
    const se = latLonToTileXY(south, east, zoom);
    return tileRangeForCorners(nw, se, zoom, HIGH_RES_PREFETCH_LOCATION_BUFFER_TILES);
}

function tileRangeForCorners(nw, se, zoom, bufferTiles = 0) {
    const z = Math.max(effectiveMinZoom(), Math.floor(Number(zoom)));
    if (!Number.isFinite(z)) return null;
    const scale = Math.pow(2, z);
    if (!Number.isFinite(scale) || scale < 1) return null;
    const buffer = Math.max(0, Math.floor(Number(bufferTiles) || 0));
    const xMin = Math.max(0, Math.min(nw.x, se.x) - buffer);
    const xMax = Math.min(scale - 1, Math.max(nw.x, se.x) + buffer);
    const yMin = Math.max(0, Math.min(nw.y, se.y) - buffer);
    const yMax = Math.min(scale - 1, Math.max(nw.y, se.y) + buffer);
    return xMax >= xMin && yMax >= yMin ? {z, xMin, xMax, yMin, yMax} : null;
}

function tileCountForRange(range) {
    if (!range) return 0;
    return Math.max(0, (range.xMax - range.xMin + 1) * (range.yMax - range.yMin + 1));
}

function tileCoordsForBounds(bounds, zoom) {
    if (!bounds) return [];
    const north = bounds.getNorth();
    const south = bounds.getSouth();
    const east = bounds.getEast();
    const west = bounds.getWest();
    const nw = latLonToTileXY(north, west, zoom);
    const se = latLonToTileXY(south, east, zoom);
    return tileCoordsForRange(nw, se, zoom, HIGH_RES_PREFETCH_VIEWPORT_BUFFER_TILES);
}

function tileCoordsAroundTileRadius(lat, lon, zoom, radiusTiles) {
    const center = latLonToTileXY(lat, lon, zoom);
    return tileCoordsForRange(center, center, zoom, radiusTiles);
}

function tileCoordsForViewportAround(lat, lon, zoom, bufferTiles = 0) {
    const z = Math.max(effectiveMinZoom(), Math.floor(Number(zoom)));
    const centerLat = Number(lat);
    const centerLon = Number(lon);
    if (!Number.isFinite(z) || !Number.isFinite(centerLat) || !Number.isFinite(centerLon)) return [];
    const container = groundMap && typeof groundMap.getContainer === "function" ? groundMap.getContainer() : null;
    const width = Math.max(320, Number(container && container.clientWidth) || window.innerWidth || 800);
    const height = Math.max(320, Number(container && container.clientHeight) || window.innerHeight || 600);
    const centerPoint = latLonToWorldPointAtZoom(centerLat, centerLon, z);
    const coverPx = Math.ceil(Math.hypot(width, height) / 2) + Math.max(0, Math.floor(Number(bufferTiles) || 0)) * 256;
    const nw = {
        x: Math.floor((centerPoint.x - coverPx) / 256), y: Math.floor((centerPoint.y - coverPx) / 256),
    };
    const se = {
        x: Math.ceil((centerPoint.x + coverPx) / 256), y: Math.ceil((centerPoint.y + coverPx) / 256),
    };
    return tileCoordsForRange(nw, se, z, 0);
}

function prefetchZoomLevels(maxNativeZoom, focusZoom) {
    void focusZoom;
    const top = Math.max(MIN_ZOOM, Math.floor(Number(maxNativeZoom) || DEFAULT_MAX_NATIVE_ZOOM));
    const bottom = effectiveMinZoom();
    const zooms = [];
    for (let z = top; z >= bottom; z--) {
        zooms.push(z);
    }
    return zooms;
}

function trackingZoomLevels(maxNativeZoom, focusZoom) {
    const top = Math.max(MIN_ZOOM, Math.floor(Number(maxNativeZoom) || DEFAULT_MAX_NATIVE_ZOOM));
    const bottom = effectiveMinZoom();
    const center = Math.max(bottom, Math.min(top, Math.floor(Number.isFinite(focusZoom) ? focusZoom : top)));
    const zooms = [];
    const seen = new Set();
    const add = (value) => {
        const z = Math.max(bottom, Math.min(top, Math.floor(Number(value))));
        if (!Number.isFinite(z) || seen.has(z)) return;
        seen.add(z);
        zooms.push(z);
    };
    add(center);
    for (let delta = 1; delta <= TRACKING_PREFETCH_ZOOM_DELTA; delta++) {
        add(center + delta);
        add(center - delta);
    }
    return zooms;
}

function appendUniqueCoords(target, seen, coords, maxTiles) {
    const hasLimit = Number.isFinite(Number(maxTiles)) && Number(maxTiles) > 0;
    const limit = hasLimit ? Number(maxTiles) : Infinity;
    for (const coord of coords) {
        const id = `${coord.z}/${coord.x}/${coord.y}`;
        if (seen.has(id)) continue;
        seen.add(id);
        target.push(coord);
        if (target.length >= limit) break;
    }
}

function clampMaxNativeZoom(value) {
    if (!Number.isFinite(value)) return DEFAULT_MAX_NATIVE_ZOOM;
    return Math.max(DEFAULT_SAFE_MIN_ZOOM, Math.min(MAX_NATIVE_ZOOM_LIMIT, Math.floor(value)));
}

function clampMaxDisplayZoom(value, maxNativeZoom) {
    const nativeZoom = clampMaxNativeZoom(maxNativeZoom);
    const requested = Math.floor(Number(value));
    if (!Number.isFinite(requested)) {
        return Math.min(MAX_DISPLAY_ZOOM_LIMIT, nativeZoom + DEFAULT_MAX_OVERZOOM_DELTA);
    }
    return Math.max(nativeZoom + DEFAULT_MAX_OVERZOOM_DELTA, Math.min(MAX_DISPLAY_ZOOM_LIMIT, requested));
}

function promoteNativeZoomForDisplayZoom(displayZoom, tilesUrl = currentTilesUrl) {
    const value = Number(displayZoom);
    if (!Number.isFinite(value)) return false;
    const targetNativeZoom = clampMaxNativeZoom(Math.floor(value));
    if (Number.isFinite(currentMaxNativeZoom) && currentMaxNativeZoom >= targetNativeZoom) {
        return false;
    }
    currentMaxNativeZoom = targetNativeZoom;
    currentMaxZoom = Math.max(Number.isFinite(currentMaxZoom) ? currentMaxZoom : DEFAULT_SAFE_MIN_ZOOM, Math.min(MAX_DISPLAY_ZOOM_LIMIT, currentMaxNativeZoom + DEFAULT_MAX_OVERZOOM_DELTA));
    try {
        window.__gs26_max_native_zoom = currentMaxNativeZoom;
    } catch (e) {
    }
    persistMaxNativeZoom(tilesUrl, currentMaxNativeZoom);
    return true;
}

function tileZoomCacheKey(tilesUrl) {
    return canonicalTileSourceKey(tilesUrl);
}

function loadPersistedMaxNativeZoom(tilesUrl) {
    const key = tileZoomCacheKey(tilesUrl);
    if (!key) return null;
    try {
        const storage = window.localStorage || null;
        const raw = (storage ? storage.getItem(MAP_MAX_ZOOM_STORAGE_KEY) : null) || window.__gs26_ground_map_max_zoom_json;
        if (!raw) return null;
        const parsed = JSON.parse(raw);
        const value = Number(parsed && parsed[key] && parsed[key].maxNativeZoom);
        if (!Number.isFinite(value)) return null;
        return clampMaxNativeZoom(value);
    } catch (e) {
        return null;
    }
}

function loadPersistedMinNativeZoom(tilesUrl) {
    const key = tileZoomCacheKey(tilesUrl);
    if (!key) return null;
    try {
        const storage = window.localStorage || null;
        const raw = (storage ? storage.getItem(MAP_MAX_ZOOM_STORAGE_KEY) : null) || window.__gs26_ground_map_max_zoom_json;
        if (!raw) return null;
        const parsed = JSON.parse(raw);
        const value = Number(parsed && parsed[key] && parsed[key].minNativeZoom);
        if (!Number.isFinite(value)) return null;
        return Math.max(DEFAULT_SAFE_MIN_ZOOM, Math.floor(value));
    } catch (e) {
        return null;
    }
}

function persistTileZoomRange(tilesUrl, minNativeZoom, maxNativeZoom) {
    if (!tileCacheEnabled()) return;
    const key = tileZoomCacheKey(tilesUrl);
    const maxValue = clampMaxNativeZoom(Number(maxNativeZoom));
    const minValue = Math.max(DEFAULT_SAFE_MIN_ZOOM, Math.min(maxValue, Math.floor(Number(minNativeZoom))));
    if (!key || !Number.isFinite(maxValue) || !Number.isFinite(minValue)) return;
    try {
        const storage = window.localStorage || null;
        const raw = (storage ? storage.getItem(MAP_MAX_ZOOM_STORAGE_KEY) : null) || window.__gs26_ground_map_max_zoom_json;
        let parsed = {};
        if (raw) {
            parsed = JSON.parse(raw) || {};
        }
        parsed[key] = {
            minNativeZoom: minValue, maxNativeZoom: maxValue, updatedAt: Date.now(),
        };
        const nextRaw = JSON.stringify(parsed);
        window.__gs26_ground_map_max_zoom_json = nextRaw;
        if (storage) {
            storage.setItem(MAP_MAX_ZOOM_STORAGE_KEY, nextRaw);
        }
    } catch (e) {
    }
}

function persistMaxNativeZoom(tilesUrl, maxNativeZoom) {
    const minZoom = loadPersistedMinNativeZoom(tilesUrl);
    persistTileZoomRange(tilesUrl, Number.isFinite(minZoom) ? minZoom : MIN_ZOOM, maxNativeZoom);
}

function cachedRequestUrlToOriginal(rawUrl) {
    const value = String(rawUrl || "");
    const prefix = "https://gs26.tile-cache.local/";
    if (value.startsWith(prefix)) {
        try {
            return decodeURIComponent(value.slice(prefix.length));
        } catch (e) {
            return value;
        }
    }
    return value;
}

function tileUrlZoomRegex(tilesUrl) {
    const template = String(tilesUrl || "");
    if (!template.includes("{z}") || !template.includes("{x}") || !template.includes("{y}")) return null;
    const escaped = template
        .replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
        .replace("\\{z\\}", "(\\d+)")
        .replace("\\{x\\}", "\\d+")
        .replace("\\{y\\}", "\\d+");
    return new RegExp(`^${escaped}$`);
}

async function discoverCachedNativeZoomRange(tilesUrl) {
    if (!tileCacheSupported()) return null;
    const key = tileZoomCacheKey(tilesUrl);
    if (!key) return null;
    const matcher = tileUrlZoomRegex(tilesUrl);
    if (!matcher) return null;
    try {
        const cache = await caches.open(tileCacheName(tilesUrl));
        const requests = await cache.keys();
        let minZoom = null;
        let maxZoom = null;
        for (const request of requests) {
            const raw = request && request.url ? request.url : "";
            const original = cachedRequestUrlToOriginal(raw);
            const match = original.match(matcher);
            if (!match) continue;
            const zoom = Number(match[1]);
            if (Number.isFinite(zoom)) {
                minZoom = minZoom == null ? zoom : Math.min(minZoom, zoom);
                maxZoom = maxZoom == null ? zoom : Math.max(maxZoom, zoom);
            }
        }
        return Number.isFinite(maxZoom) ? {
            minNativeZoom: Math.max(MIN_ZOOM, Math.floor(minZoom)), maxNativeZoom: clampMaxNativeZoom(maxZoom),
        } : null;
    } catch (e) {
        return null;
    }
}

async function discoverCachedMaxNativeZoom(tilesUrl) {
    const range = await discoverCachedNativeZoomRange(tilesUrl);
    return range ? range.maxNativeZoom : null;
}

function applyDiscoveredCachedMaxNativeZoom(tilesUrl) {
    if (!tileCacheEnabled()) return;
    discoverCachedNativeZoomRange(tilesUrl).then((range) => {
        if (!range || effectivePrefetchTilesUrl() !== tilesUrl) return;
        const zoom = range.maxNativeZoom;
        if (Number.isFinite(currentMaxNativeZoom) && zoom <= currentMaxNativeZoom) {
            persistTileZoomRange(tilesUrl, Number.isFinite(currentMinZoom) ? currentMinZoom : MIN_ZOOM, currentMaxNativeZoom);
            restorePendingZoomIfPossible();
            return;
        }
        currentMaxNativeZoom = clampMaxNativeZoom(zoom);
        currentMaxZoom = Math.max(currentMaxZoom || 0, currentMaxNativeZoom + DEFAULT_MAX_OVERZOOM_DELTA);
        persistTileZoomRange(tilesUrl, Number.isFinite(currentMinZoom) ? currentMinZoom : MIN_ZOOM, currentMaxNativeZoom);
        try {
            if (groundMap) {
                groundMap.setMaxZoom(currentMaxZoom);
                updateZoomControlAppearance();
                restorePendingZoomIfPossible();
            }
        } catch (e) {
        }
    }).catch(() => {
    });
}

function scheduleCachedZoomDiscoveryAfterStartup(tilesUrl) {
    if (!tileCacheEnabled() || !tilesUrl) return;
    if (Number.isFinite(loadPersistedMaxNativeZoom(tilesUrl))) return;
    idleDelay(safeMapCallback("startup cached zoom discovery", () => {
        if (currentTilesUrl === tilesUrl) {
            applyDiscoveredCachedMaxNativeZoom(tilesUrl);
        }
    }), STARTUP_ZOOM_DISCOVERY_DELAY_MS + 2500);
}

function refreshRasterTileSourceForZoom() {
    if (!groundMap || !currentTilesUrl) return;
    try {
        if (groundMap.getLayer && groundMap.getLayer(TILE_LAYER_ID)) {
            groundMap.removeLayer(TILE_LAYER_ID);
        }
        if (groundMap.getSource && groundMap.getSource(TILE_SOURCE_ID)) {
            groundMap.removeSource(TILE_SOURCE_ID);
        }
        const rasterTemplate = shouldUseNativeTileTemplate(currentTilesUrl) ? String(currentTilesUrl || "") : tileProtocolTemplate();
        groundMap.addSource(TILE_SOURCE_ID, {
            type: "raster",
            tiles: [rasterTemplate],
            tileSize: 256,
            bounds: [NA_BOUNDS.lonMin, NA_BOUNDS.latMin, NA_BOUNDS.lonMax, NA_BOUNDS.latMax],
            minzoom: effectiveMinZoom(),
            maxzoom: Math.max(effectiveMinZoom(), MAX_NATIVE_ZOOM_LIMIT),
        });
        const beforeLayer = groundMap.getLayer && groundMap.getLayer(GUIDE_LAYER_ID) ? GUIDE_LAYER_ID : undefined;
        groundMap.addLayer({
            id: TILE_LAYER_ID, type: "raster", source: TILE_SOURCE_ID, paint: {
                "raster-opacity": 1,
            },
        }, beforeLayer);
    } catch (e) {
    }
}

function loadPersistedMapState() {
    try {
        const storage = window.localStorage || null;
        const raw = (storage ? storage.getItem(MAP_STATE_STORAGE_KEY) : null) || window.__gs26_ground_map_state_json;
        if (!raw) return;
        const parsed = JSON.parse(raw);
        if (Number.isFinite(parsed.zoom)) {
            lastMapZoom = parsed.zoom;
            pendingRestoreZoom = parsed.zoom;
        }
        if (Number.isFinite(parsed.lat) && Number.isFinite(parsed.lon)) {
            lastMapView = {
                lat: parsed.lat, lon: parsed.lon, zoom: Number.isFinite(parsed.zoom) ? parsed.zoom : null,
            };
        }
        if (parsed.orientationMode === "manual" || parsed.orientationMode === "user" || parsed.orientationMode === "north") {
            orientationMode = parsed.orientationMode;
        }
        if (typeof parsed.followUserEnabled === "boolean") {
            followUserEnabled = parsed.followUserEnabled;
        }
        if (Number.isFinite(parsed.bearingDeg)) {
            mapBearingDeg = normalizeAngle(parsed.bearingDeg);
        }
        if (isUsableUserLatLng(parsed.userLat, parsed.userLon)) {
            lastUserLatLng = [Number(parsed.userLat), Number(parsed.userLon)];
            userMarkerDisplayedLatLng = [lastUserLatLng[0], lastUserLatLng[1]];
            userMarkerHasLiveFix = true;
            userGpsStability = {
                candidate: lastUserLatLng,
                count: GPS_STABLE_FIX_REQUIRED,
                accepted: true,
                acceptedLatLng: lastUserLatLng,
            };
        } else {
            lastUserLatLng = null;
            userMarkerDisplayedLatLng = null;
            userMarkerHasLiveFix = false;
            userGpsStability = null;
            try {
                delete window.__gs26_user_lat;
                delete window.__gs26_user_lon;
            } catch (e) {
                window.__gs26_user_lat = NaN;
                window.__gs26_user_lon = NaN;
            }
        }
    } catch (e) {
    }
}

function restorePendingZoomIfPossible() {
    if (!groundMap || !Number.isFinite(pendingRestoreZoom) || !Number.isFinite(currentMaxZoom)) {
        return false;
    }
    const targetZoom = Math.max(effectiveMinZoom(), Math.min(currentMaxZoom, pendingRestoreZoom));
    if (targetZoom + WHEEL_ZOOM_LIMIT_EPSILON < pendingRestoreZoom) {
        return false;
    }
    const currentZoom = Number(groundMap.getZoom && groundMap.getZoom());
    pendingRestoreZoom = null;
    lastMapZoom = targetZoom;
    if (Number.isFinite(currentZoom) && Math.abs(currentZoom - targetZoom) <= WHEEL_ZOOM_LIMIT_EPSILON) {
        rememberMapView();
        persistMapStateSoon();
        updateZoomControlAppearance();
        return true;
    }
    try {
        if (typeof groundMap.stop === "function") {
            groundMap.stop();
        }
    } catch (e) {
    }
    markInternalCameraUpdate(120);
    groundMap.jumpTo({
        zoom: targetZoom, bearing: mapBearingDeg,
    });
    rememberMapView();
    persistMapStateSoon();
    updateZoomControlAppearance();
    return true;
}

function persistMapState() {
    try {
        const storage = window.localStorage || null;
        const payload = {
            lat: lastMapView && Number.isFinite(lastMapView.lat) ? lastMapView.lat : null,
            lon: lastMapView && Number.isFinite(lastMapView.lon) ? lastMapView.lon : null,
            zoom: Number.isFinite(lastMapZoom) ? lastMapZoom : (lastMapView && Number.isFinite(lastMapView.zoom) ? lastMapView.zoom : null),
            orientationMode,
            followUserEnabled,
            bearingDeg: mapBearingDeg,
            userLat: Array.isArray(lastUserLatLng) && isUsableUserLatLng(lastUserLatLng[0], lastUserLatLng[1]) ? lastUserLatLng[0] : null,
            userLon: Array.isArray(lastUserLatLng) && isUsableUserLatLng(lastUserLatLng[0], lastUserLatLng[1]) ? lastUserLatLng[1] : null,
        };
        const raw = JSON.stringify(payload);
        window.__gs26_ground_map_state_json = raw;
        if (storage) {
            storage.setItem(MAP_STATE_STORAGE_KEY, raw);
        }
    } catch (e) {
    }
}

function persistMapStateSoon() {
    const now = Date.now();
    if (now - lastPersistedMapStateAtMs < 1000) return;
    lastPersistedMapStateAtMs = now;
    persistMapState();
}

loadPersistedMapState();

function rememberMapView() {
    if (usingRasterFallback()) {
        rememberRasterFallbackView();
        return;
    }
    if (!groundMap) return;
    const center = groundMap.getCenter();
    const zoom = groundMap.getZoom();
    const preservePendingZoom = Number.isFinite(pendingRestoreZoom) && pendingRestoreZoom > zoom && Number.isFinite(currentMaxZoom) && zoom >= currentMaxZoom - 0.001;
    if (!preservePendingZoom) {
        lastMapZoom = zoom;
        pendingRestoreZoom = null;
    }
    lastMapView = {
        lat: center.lat, lon: center.lng, zoom: preservePendingZoom ? pendingRestoreZoom : zoom,
    };
    mapBearingDeg = normalizeAngle(groundMap.getBearing());
    syncWindowMapControlState();
}

function pointDataKey(latLng) {
    if (!Array.isArray(latLng)) return SOURCE_EMPTY_KEY;
    return `${Number(latLng[0]).toFixed(6)},${Number(latLng[1]).toFixed(6)}`;
}

function guideLineDataKey(rocketLatLng, userLatLng) {
    if (!Array.isArray(rocketLatLng) || !Array.isArray(userLatLng)) return SOURCE_EMPTY_KEY;
    return `${pointDataKey(userLatLng)}|${pointDataKey(rocketLatLng)}`;
}

function currentUserVisualOrLastLatLng() {
    return currentUserMarkerVisualLatLng() || userMarkerDisplayedLatLng || lastUserLatLng;
}

function currentUserAnchorLatLng() {
    return currentUserMarkerVisualLatLng() || userMarkerDisplayedLatLng || lastUserLatLng || null;
}

function headingDataKey(latLng, bearingDeg) {
    if (!Array.isArray(latLng) || !Number.isFinite(bearingDeg)) return SOURCE_EMPTY_KEY;
    return `${pointDataKey(latLng)}|${normalizeAngle(bearingDeg).toFixed(0)}`;
}

function syncWindowMapControlState() {
    try {
        window.__gs26_follow_user_enabled = followUserEnabled ? "true" : "false";
        window.__gs26_follow_user_enable_guard_until = followEnableGuardUntilMs;
        window.__gs26_map_orientation_mode = orientationMode;
        window.__gs26_map_bearing_deg = mapBearingDeg;
    } catch (e) {
    }
}

function effectiveMaxNativeZoomFor(configMaxNativeZoom, tilesUrl) {
    const configured = clampMaxNativeZoom(configMaxNativeZoom);
    if (!tileCacheEnabled()) return configured;
    const cached = loadPersistedMaxNativeZoom(tilesUrl || currentTilesUrl);
    if (Number.isFinite(cached)) {
        return Math.max(configured, cached);
    }
    return configured;
}

function tileRangeKeyForBounds(bounds, zoom, bufferTiles = 0) {
    if (!bounds) return "";
    const z = Math.max(effectiveMinZoom(), Math.floor(Number(zoom) || effectiveMinZoom()));
    const nw = latLonToTileXY(bounds.getNorth(), bounds.getWest(), z);
    const se = latLonToTileXY(bounds.getSouth(), bounds.getEast(), z);
    const scale = Math.pow(2, z);
    const buffer = Math.max(0, Math.floor(Number(bufferTiles) || 0));
    const xMin = Math.max(0, Math.min(nw.x, se.x) - buffer);
    const xMax = Math.min(scale - 1, Math.max(nw.x, se.x) + buffer);
    const yMin = Math.max(0, Math.min(nw.y, se.y) - buffer);
    const yMax = Math.min(scale - 1, Math.max(nw.y, se.y) + buffer);
    return `${z}:${xMin}:${yMin}:${xMax}:${yMax}`;
}

function scheduleTileZoomDiscovery() {
    return;
}

function buildTrackingPrefetchPlan() {
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) {
        return {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    }

    const userLat = Array.isArray(prefetchUserLatLng) ? Number(prefetchUserLatLng[0]) : NaN;
    const userLon = Array.isArray(prefetchUserLatLng) ? Number(prefetchUserLatLng[1]) : NaN;
    const hasUser = isUsableUserLatLng(userLat, userLon);
    if (!hasUser) {
        return {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    }

    const maxNativeZoom = effectivePrefetchMaxNativeZoom(tilesUrl);
    const focusZoom = groundMap && typeof groundMap.getZoom === "function" ? groundMap.getZoom() : (lastMapView && Number.isFinite(lastMapView.zoom) ? lastMapView.zoom : maxNativeZoom);
    const zooms = trackingZoomLevels(maxNativeZoom, focusZoom);
    const focusZoomInt = Math.max(effectiveMinZoom(), Math.min(maxNativeZoom, Math.floor(focusZoom)));
    const userFocusTile = latLonToTileXY(userLat, userLon, focusZoomInt);
    const container = groundMap && typeof groundMap.getContainer === "function" ? groundMap.getContainer() : null;
    const key = ["tracking-user", tilesUrl, String(maxNativeZoom), Number.isFinite(focusZoom) ? Math.floor(focusZoom).toString() : "", userFocusTile.x, userFocusTile.y, container ? Math.round(container.clientWidth || 0) : "", container ? Math.round(container.clientHeight || 0) : "",].join("|");

    const coords = [];
    const seen = new Set();
    const maxTiles = TRACKING_PREFETCH_MAX_TILES;
    const viewportZooms = trackingZoomLevels(maxNativeZoom, focusZoom);
    for (const zoom of viewportZooms) {
        appendUniqueCoords(
            coords,
            seen,
            tileCoordsForViewportAround(
                userLat,
                userLon,
                zoom,
                TRACKING_PREFETCH_VIEWPORT_BUFFER_TILES,
            ),
            maxTiles,
        );
    }
    for (const zoom of zooms) {
        appendUniqueCoords(coords, seen, tileCoordsAroundTileRadius(userLat, userLon, zoom, TRACKING_PREFETCH_TILE_RADIUS), maxTiles);
    }

    return {
        key, coords, breakdown: {
            userTiles: coords.length, rocketTiles: 0, combinedTiles: coords.length,
        },
    };
}

function buildHighResPrefetchPlan() {
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) {
        return {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    }

    const nativeDesktop = isDesktopNativeMapRuntime();
    const maxNativeZoom = effectivePrefetchMaxNativeZoom(tilesUrl);
    const mapZoom = groundMap && typeof groundMap.getZoom === "function" ? groundMap.getZoom() : (lastMapView && Number.isFinite(lastMapView.zoom) ? lastMapView.zoom : NaN);
    const zooms = prefetchZoomLevels(maxNativeZoom, mapZoom);
    const coords = [];
    const seen = new Set();
    const userCoords = [];
    const userSeen = new Set();
    const rocketCoords = [];
    const rocketSeen = new Set();
    const userLat = Array.isArray(prefetchUserLatLng) ? prefetchUserLatLng[0] : NaN;
    const userLon = Array.isArray(prefetchUserLatLng) ? prefetchUserLatLng[1] : NaN;
    const rocketLat = Array.isArray(prefetchRocketLatLng) ? prefetchRocketLatLng[0] : NaN;
    const rocketLon = Array.isArray(prefetchRocketLatLng) ? prefetchRocketLatLng[1] : NaN;
    const hasUser = isUsableUserLatLng(userLat, userLon);
    const hasRocket = isUsableLatLng(rocketLat, rocketLon);
    const userRadiusM = configuredPrefetchRadiusM("user");
    const rocketRadiusM = configuredPrefetchRadiusM("rocket");
    if (!hasUser && !hasRocket) {
        return {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    }
    const userTile = hasUser ? latLonToTileXY(userLat, userLon, maxNativeZoom) : null;
    const rocketTile = hasRocket ? latLonToTileXY(rocketLat, rocketLon, maxNativeZoom) : null;
    const key = [tilesUrl, String(maxNativeZoom || ""), userTile ? `${userTile.x}:${userTile.y}` : "", rocketTile ? `${rocketTile.x}:${rocketTile.y}` : "", userRadiusM.toFixed(0), rocketRadiusM.toFixed(0),].join("|");

    if (nativeDesktop) {
        const segments = [];
        let userTiles = 0;
        let rocketTiles = 0;
        let combinedTiles = 0;
        const combinedSeen = new Set();
        const countCombinedRange = (range) => {
            if (!range) return 0;
            let added = 0;
            for (let x = range.xMin; x <= range.xMax; x++) {
                for (let y = range.yMin; y <= range.yMax; y++) {
                    const id = `${range.z}/${x}/${y}`;
                    if (combinedSeen.has(id)) continue;
                    combinedSeen.add(id);
                    added += 1;
                }
            }
            return added;
        };
        for (const zoom of zooms) {
            if (hasUser) {
                const range = tileRangeForRadius(userLat, userLon, zoom, userRadiusM);
                if (range) {
                    segments.push({kind: "user", range});
                    userTiles += tileCountForRange(range);
                    combinedTiles += countCombinedRange(range);
                }
            }
            if (hasRocket) {
                const range = tileRangeForRadius(rocketLat, rocketLon, zoom, rocketRadiusM);
                if (range) {
                    segments.push({kind: "rocket", range});
                    rocketTiles += tileCountForRange(range);
                    combinedTiles += countCombinedRange(range);
                }
            }
        }
        return {
            key,
            coords: [],
            totalTiles: combinedTiles,
            segments,
            breakdown: {userTiles, rocketTiles, combinedTiles},
        };
    }

    for (const zoom of zooms) {
        if (hasUser) {
            const aroundUser = tileCoordsAround(userLat, userLon, zoom, userRadiusM);
            appendUniqueCoords(userCoords, userSeen, aroundUser);
            appendUniqueCoords(coords, seen, aroundUser);
        }

        if (hasRocket) {
            const aroundRocket = tileCoordsAround(rocketLat, rocketLon, zoom, rocketRadiusM);
            appendUniqueCoords(rocketCoords, rocketSeen, aroundRocket);
            appendUniqueCoords(coords, seen, aroundRocket);
        }
    }

    return {
        key, coords, breakdown: {
            userTiles: userCoords.length, rocketTiles: rocketCoords.length, combinedTiles: coords.length,
        },
    };
}

async function runHighResTilePrefetch(runId, key) {
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) return;

    const plan = buildHighResPrefetchPlan();
    const estimate = setTilePrefetchEstimate(plan);
    if (estimate.tooLarge) {
        setTilePrefetchState({
            key,
            state: "budget-low",
            pending: 0,
            completed: 0,
            failed: 0,
            estimatedBytes: estimate.estimatedBytes,
            budgetBytes: estimate.budgetBytes,
        });
        return;
    }
    if (!plan.coords.length) {
        setTilePrefetchState({
            key, state: "ready", pending: 0, completed: 0, failed: 0, lastCompletedAt: Date.now(),
        });
        return;
    }

    const cacheName = tileCacheName(tilesUrl);
    let nextIndex = 0;
    let completed = 0;
    let failed = 0;
    const total = plan.coords.length;
    let lastStateUpdateAt = 0;

    setTilePrefetchState({
        key, state: "warming", pending: total, completed: 0, failed: 0, lastStartedAt: Date.now(),
    });

    const publishProgress = (force = false) => {
        if (runId !== tilePrefetchRunId) return;
        const now = Date.now();
        if (!force && completed < total && now - lastStateUpdateAt < HIGH_RES_PREFETCH_STATE_UPDATE_INTERVAL_MS) {
            return;
        }
        lastStateUpdateAt = now;
        setTilePrefetchState({
            key,
            state: completed >= total ? "ready" : "warming",
            pending: Math.max(0, total - completed),
            completed,
            failed,
            lastCompletedAt: completed >= total ? now : tilePrefetchState.lastCompletedAt,
        });
    };

    const processNativeDesktopSegments = async () => {
        const seen = new Set();
        for (const segment of Array.isArray(plan.segments) ? plan.segments : []) {
            const range = segment && segment.range;
            if (!range) continue;
            for (let x = range.xMin; x <= range.xMax; x++) {
                for (let y = range.yMin; y <= range.yMax; y++) {
                    await waitForVisiblePage();
                    if (runId !== tilePrefetchRunId || effectivePrefetchTilesUrl() !== tilesUrl) return;
                    const id = `${range.z}/${x}/${y}`;
                    if (seen.has(id)) continue;
                    seen.add(id);
                    const url = resolvePrefetchTileUrl(tilesUrl, range.z, x, y);
                    if (!url || isKnownMissingTile(cacheName, url)) {
                        completed += 1;
                        publishProgress();
                        continue;
                    }
                    try {
                        await prefetchTileToPersistentCache(cacheName, url);
                    } catch (e) {
                        failed += 1;
                    } finally {
                        completed += 1;
                        publishProgress();
                        await yieldBrowserTileWork();
                    }
                }
            }
        }
    };

    if (isDesktopNativeMapRuntime() && Array.isArray(plan.segments)) {
        await processNativeDesktopSegments();
        if (runId === tilePrefetchRunId) {
            publishProgress(true);
        }
        return;
    }

    const worker = async () => {
        while (true) {
            await waitForVisiblePage();
            if (runId !== tilePrefetchRunId || effectivePrefetchTilesUrl() !== tilesUrl) return;
            const index = nextIndex++;
            if (index >= total) return;
            const coord = plan.coords[index];
            const url = resolvePrefetchTileUrl(tilesUrl, coord.z, coord.x, coord.y);
            if (!url || isKnownMissingTile(cacheName, url)) {
                completed += 1;
                publishProgress();
                continue;
            }
            try {
                await prefetchTileToPersistentCache(cacheName, url);
            } catch (e) {
                failed += 1;
            } finally {
                completed += 1;
                publishProgress();
                await yieldBrowserTileWork();
            }
        }
    };

    const concurrency = Math.max(1, Math.min(highResPrefetchConcurrencyLimit(), total));
    await Promise.allSettled(Array.from({length: concurrency}, () => worker()));

    if (runId === tilePrefetchRunId) {
        publishProgress(true);
    }
}

async function runTrackingTilePrefetch(runId, plan) {
    if (tileTrackingPrefetchActive) return;
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl || !plan || !plan.coords.length) return;

    tileTrackingPrefetchActive = true;
    const cacheName = tileCacheName(tilesUrl);
    let nextIndex = 0;
    const total = plan.coords.length;

    const worker = async () => {
        while (true) {
            if (runId !== tileTrackingPrefetchRunId || effectivePrefetchTilesUrl() !== tilesUrl) return;
            if (!isGroundMapVisibleForPrefetch()) return;
            const index = nextIndex++;
            if (index >= total) return;
            const coord = plan.coords[index];
            const url = resolvePrefetchTileUrl(tilesUrl, coord.z, coord.x, coord.y);
            if (!url || isKnownMissingTile(cacheName, url)) continue;
            try {
                await prefetchTileToPersistentCache(cacheName, url);
            } catch (e) {
            }
            await yieldBrowserTileWork();
        }
    };

    try {
        const concurrency = Math.max(1, Math.min(trackingPrefetchConcurrencyLimit(), total));
        await Promise.allSettled(Array.from({length: concurrency}, () => worker()));
    } finally {
        tileTrackingPrefetchActive = false;
    }
}

function ensureTrackingTilePrefetchLoop() {
    return;
}

function scheduleTrackingTilePrefetch(options = {}) {
    const force = options.force === true;
    const tilesUrl = effectivePrefetchTilesUrl();
    // Around the user while the map is on screen; off screen the pre-cache
    // covers the first view. The visibility check reads the map's size (a
    // style recalculation each GPS fix), so it comes after the cheap checks.
    if (!shouldRunBrowserMapPrefetch() || !tilesUrl || !mapPrefetchEnabled() || !tileFetchAllowedForUrl(tilesUrl)
        || !tilePrefetchSupported() || !isGroundMapVisibleForPrefetch()) {
        stopTrackingTilePrefetch();
        refreshTilePrefetchEstimate();
        return;
    }
    const plan = buildTrackingPrefetchPlan();
    if (!plan.key || !plan.coords.length) {
        stopTrackingTilePrefetch();
        refreshTilePrefetchEstimate();
        return;
    }

    ensureTrackingTilePrefetchLoop();
    if (force && currentTrackingPrefetchKey === plan.key && (tileTrackingPrefetchActive || tileTrackingPrefetchTimer)) {
        return;
    }
    if (!force && currentTrackingPrefetchKey === plan.key) {
        return;
    }
    currentTrackingPrefetchKey = plan.key;

    if (tileTrackingPrefetchTimer) {
        cancelIdleDelay(tileTrackingPrefetchTimer);
    }
    const runId = ++tileTrackingPrefetchRunId;
    tileTrackingPrefetchTimer = idleDelay(safeMapCallback("tracking tile prefetch timer", async () => {
        tileTrackingPrefetchTimer = null;
        await runTrackingTilePrefetch(runId, plan);
    }), trackingPrefetchDelayMs());
}

function scheduleTileCacheSweep(tilesUrl) {
    if (!tileCacheEnabled() || !tileCacheSupported()) return;
    if (tileCacheSweepTimer) clearTimeout(tileCacheSweepTimer);
    tileCacheSweepTimer = setTimeout(safeMapCallback("tile cache sweep timer", async () => {
        try {
            const active = tileCacheName(tilesUrl);
            const keys = await caches.keys();
            await Promise.all(keys
                .filter((key) => isGroundMapTileCacheName(key) && key !== active)
                .map((key) => caches.delete(key)));
        } catch (e) {
            if (mapDebugLoggingEnabled()) console.warn("[GS26 map] cache sweep failed", e);
        }
    }), CACHE_SWEEP_DELAY_MS);
}

function scheduleHighResTilePrefetch(options = {}) {
    const force = options && options.force === true;
    if (!force) {
        // Automatic: the bounded pre-cache, not the whole radius.
        schedulePrecache();
        return;
    }
    cancelPrecache();
    if (!shouldRunBrowserMapPrefetch()) {
        currentPrefetchKey = "";
        if (tilePrefetchTimer) cancelIdleDelay(tilePrefetchTimer);
        tilePrefetchTimer = null;
        stopTrackingTilePrefetch();
        refreshTilePrefetchEstimate();
        setTilePrefetchState({
            key: "",
            state: "idle",
            detail: "",
            pending: 0,
            completed: 0,
            failed: 0,
        });
        return;
    }
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) return;
    if (!force && !mapPrefetchEnabled()) {
        currentPrefetchKey = "";
        if (tilePrefetchTimer) cancelIdleDelay(tilePrefetchTimer);
        tilePrefetchTimer = null;
        stopTrackingTilePrefetch();
        refreshTilePrefetchEstimate();
        setTilePrefetchState({
            key: "", state: "disabled", detail: "Map prefetch is disabled.", pending: 0, completed: 0, failed: 0,
        });
        return;
    }
    if (!tileCacheEnabled() || !tileFetchAllowedForUrl(tilesUrl) || !tilePrefetchSupported()) {
        const context = publishTilePrefetchContextState();
        currentPrefetchKey = "";
        stopTrackingTilePrefetch();
        refreshTilePrefetchEstimate();
        setTilePrefetchState({
            key: "",
            state: context.summaryStatus === "ready" ? "idle" : context.summaryStatus,
            detail: context.summaryStatus === "ready" ? "" : context.summaryMessage,
            pending: 0,
            completed: 0,
            failed: 0,
        });
        return;
    }
    const plan = buildHighResPrefetchPlan();
    const estimate = setTilePrefetchEstimate(plan);
    if (estimate.tooLarge) {
        currentPrefetchKey = "";
        if (tilePrefetchTimer) cancelIdleDelay(tilePrefetchTimer);
        tilePrefetchTimer = null;
        setTilePrefetchState({
            key: plan.key || "",
            state: "budget-low",
            pending: 0,
            completed: 0,
            failed: 0,
            estimatedBytes: estimate.estimatedBytes,
            budgetBytes: estimate.budgetBytes,
        });
        return;
    }
    const key = plan.key;
    if (!key) {
        const context = publishTilePrefetchContextState();
        refreshTilePrefetchEstimate();
        currentPrefetchKey = "";
        if (tilePrefetchTimer) cancelIdleDelay(tilePrefetchTimer);
        tilePrefetchTimer = null;
        setTilePrefetchState({
            key: "",
            state: context.summaryStatus === "ready" ? "idle" : context.summaryStatus,
            detail: context.summaryMessage,
            pending: 0,
            completed: 0,
            failed: 0,
        });
        return;
    }
    if (!force && currentPrefetchKey === key) return;
    currentPrefetchKey = key;

    if (tilePrefetchTimer) cancelIdleDelay(tilePrefetchTimer);
    const runId = ++tilePrefetchRunId;
    const pendingTiles = Number.isFinite(plan.totalTiles) ? Math.max(0, Math.floor(plan.totalTiles)) : plan.coords.length;
    setTilePrefetchState({
        key, state: "queued", pending: pendingTiles, completed: 0, failed: 0,
    });
    const now = Date.now();
    const sinceInitMs = mapInitStartedAtMs > 0 ? Math.max(0, now - mapInitStartedAtMs) : HIGH_RES_PREFETCH_STARTUP_DELAY_MS;
    const startupDelayMs = Math.max(highResPrefetchIdleDelayMs(), HIGH_RES_PREFETCH_STARTUP_DELAY_MS - sinceInitMs);
    const suppressionDelayMs = Math.max(0, prefetchSuppressedUntilMs - now);
    const delayMs = force ? 0 : Math.max(startupDelayMs, suppressionDelayMs);
    const schedulePrefetchDelay = (force || isDesktopNativeMapRuntime()) ? timeoutDelay : idleDelay;
    tilePrefetchTimer = schedulePrefetchDelay(safeMapCallback("high-res tile prefetch timer", async () => {
        tilePrefetchTimer = null;
        if (!force && Date.now() < prefetchSuppressedUntilMs) {
            scheduleHighResTilePrefetch();
            return;
        }
        await runHighResTilePrefetch(runId, key);
        if (runId === tilePrefetchRunId) {
            autoHighResPrefetchCompleted = true;
        }
    }), delayMs);
}

function prefetchGroundMapTilesNow() {
    scheduleHighResTilePrefetch({force: true});
}

// ---------------------------------------------------------------------------
// Map tile pre-cache (docs/map-tile-precache.md)
//
// A short, bounded background job that caches the tiles the map shows when it
// is first opened, so it paints at once (and offline) when the operator looks
// at it: the station's default view and the saved view, and the area around
// the pad/rocket and the user, at the zoom the map opens at and one level
// either side. It runs only while the page is visible and the map is not,
// a few tiles per batch with real delays between batches, stops at a tile,
// byte and time cap, and remembers that it finished for this station and map
// view so later page loads do nothing. Once the map is on screen, MapLibre's
// own tile loading (cached through the same protocol) takes over.
// "Prefetch Map Tiles" in Settings still caches the whole configured radius
// (runHighResTilePrefetch), paced the same way.
// ---------------------------------------------------------------------------
const PRECACHE_MAX_TILES = 240;
const PRECACHE_MAX_BYTES = 24 * 1024 * 1024;
const PRECACHE_MAX_ACTIVE_MS = 60 * 1000;
const PRECACHE_CONCURRENCY = 2;
const PRECACHE_BATCH_GAP_MS = 250;
const PRECACHE_IDLE_TIMEOUT_MS = 1000;
const PRECACHE_REMEMBER_MS = 7 * 24 * 60 * 60 * 1000;
const PRECACHE_STORAGE_PREFIX = "gs26_map_precache_v1:";
const PRECACHE_LOW_BATTERY_LEVEL = 0.2;

let configuredDefaultMapView = null;
let precacheRun = null;
let precacheStartTimer = null;
let precacheBattery = null;
let precacheBatteryRequested = false;
// Settled for this page load: the map was opened (it loads its own tiles), or
// the plan with this key was skipped (saver) and is tried again next load.
let precacheMapOpened = false;
// The last known rocket/pad and user fixes. Telemetry going stale clears the
// live fixes, but the first view still shows those places.
let precacheLastRocketLatLng = null;
let precacheLastUserLatLng = null;
let precacheSkippedKey = "";

function precacheOpeningView() {
    const fromView = (view) => view && Number.isFinite(Number(view.lat)) && Number.isFinite(Number(view.lon))
        ? {lat: Number(view.lat), lon: Number(view.lon), zoom: Number(view.zoom)} : null;
    return fromView(lastMapView) || fromView(configuredDefaultMapView);
}

function buildPrecachePlan() {
    const empty = {key: "", coords: [], breakdown: {userTiles: 0, rocketTiles: 0, combinedTiles: 0}};
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) return empty;
    const maxNativeZoom = effectivePrefetchMaxNativeZoom(tilesUrl);
    const minZoom = effectiveMinZoom();
    const clampZoom = (zoom, fallback) => {
        const z = Number.isFinite(Number(zoom)) ? Math.floor(Number(zoom)) : fallback;
        return Math.max(minZoom, Math.min(maxNativeZoom, z));
    };
    const opening = precacheOpeningView();
    const openingZoom = clampZoom(opening ? opening.zoom : NaN, maxNativeZoom);
    const anchors = [];
    const addAnchor = (kind, lat, lon, zoom) => {
        if (!Number.isFinite(Number(lat)) || !Number.isFinite(Number(lon))) return;
        const z = clampZoom(zoom, openingZoom);
        const tile = latLonToTileXY(Number(lat), Number(lon), z);
        const id = `${z}/${tile.x}/${tile.y}`;
        if (anchors.some((anchor) => anchor.id === id)) return;
        anchors.push({kind, lat: Number(lat), lon: Number(lon), zoom: z, id});
    };
    if (configuredDefaultMapView) {
        addAnchor("default", configuredDefaultMapView.lat, configuredDefaultMapView.lon, configuredDefaultMapView.zoom);
    }
    if (opening) addAnchor("opening", opening.lat, opening.lon, openingZoom);
    if (Array.isArray(prefetchRocketLatLng) && isUsableLatLng(prefetchRocketLatLng[0], prefetchRocketLatLng[1])) {
        precacheLastRocketLatLng = [prefetchRocketLatLng[0], prefetchRocketLatLng[1]];
    }
    if (Array.isArray(prefetchUserLatLng) && isUsableUserLatLng(prefetchUserLatLng[0], prefetchUserLatLng[1])) {
        precacheLastUserLatLng = [prefetchUserLatLng[0], prefetchUserLatLng[1]];
    }
    if (precacheLastRocketLatLng) addAnchor("rocket", precacheLastRocketLatLng[0], precacheLastRocketLatLng[1], openingZoom);
    if (precacheLastUserLatLng) addAnchor("user", precacheLastUserLatLng[0], precacheLastUserLatLng[1], openingZoom);
    if (!anchors.length) return empty;

    const estimatedTileBytes = Math.max(1024, tilePrefetchEstimatedTileBytes || TILE_PREFETCH_ESTIMATED_TILE_BYTES);
    const maxTiles = Math.max(1, Math.min(PRECACHE_MAX_TILES, Math.floor(PRECACHE_MAX_BYTES / estimatedTileBytes)));
    const coords = [];
    const seen = new Set();
    let userTiles = 0;
    let rocketTiles = 0;
    // The opening zoom for every anchor first, then one level in, then out.
    for (const delta of [0, 1, -1]) {
        for (const anchor of anchors) {
            const zoom = anchor.zoom + delta;
            if (zoom < minZoom || zoom > maxNativeZoom) continue;
            const before = coords.length;
            appendUniqueCoords(coords, seen, tileCoordsForViewportAround(anchor.lat, anchor.lon, zoom, 0), maxTiles);
            if (anchor.kind === "user") userTiles += coords.length - before;
            if (anchor.kind === "rocket") rocketTiles += coords.length - before;
            if (coords.length >= maxTiles) break;
        }
        if (coords.length >= maxTiles) break;
    }
    const key = ["precache", tilesUrl, String(maxNativeZoom), ...anchors.map((anchor) => `${anchor.kind}:${anchor.id}`)].join("|");
    return {key, coords, breakdown: {userTiles, rocketTiles, combinedTiles: coords.length}};
}

function precacheStorageKey(tilesUrl) {
    return PRECACHE_STORAGE_PREFIX + hashTileSourceKey(tilesUrl);
}

function precacheRememberedDone(plan) {
    try {
        const raw = window.localStorage ? window.localStorage.getItem(precacheStorageKey(effectivePrefetchTilesUrl())) : null;
        if (!raw) return false;
        const stored = JSON.parse(raw);
        return !!stored && stored.key === plan.key && Number.isFinite(stored.at) && Date.now() - stored.at < PRECACHE_REMEMBER_MS;
    } catch (e) {
        return false;
    }
}

function rememberPrecacheDone(plan, tiles) {
    try {
        if (window.localStorage) {
            window.localStorage.setItem(precacheStorageKey(effectivePrefetchTilesUrl()), JSON.stringify({key: plan.key, at: Date.now(), tiles}));
        }
    } catch (e) {
    }
}

function forgetPrecacheDone() {
    try {
        if (!window.localStorage) return;
        for (let i = window.localStorage.length - 1; i >= 0; i--) {
            const key = window.localStorage.key(i);
            if (key && key.startsWith(PRECACHE_STORAGE_PREFIX)) window.localStorage.removeItem(key);
        }
    } catch (e) {
    }
}

function requestPrecacheBatteryState() {
    if (precacheBatteryRequested) return;
    precacheBatteryRequested = true;
    try {
        if (typeof navigator !== "undefined" && navigator && typeof navigator.getBattery === "function") {
            navigator.getBattery().then((battery) => {
                precacheBattery = battery;
            }).catch(() => {
            });
        }
    } catch (e) {
    }
}

/** Why the pre-cache should not spend battery or data now, or "". */
function precacheSaverReason() {
    try {
        if (window.__gs26_power_saver === true) return "battery saver is on";
        const connection = typeof navigator !== "undefined" && navigator ? navigator.connection : null;
        if (connection) {
            if (connection.saveData === true) return "data saver is on";
            if (/^(slow-2g|2g)$/i.test(String(connection.effectiveType || ""))) return "the network is slow";
        }
        if (precacheBattery && precacheBattery.charging === false && Number(precacheBattery.level) <= PRECACHE_LOW_BATTERY_LEVEL) {
            return "the battery is low";
        }
    } catch (e) {
    }
    return "";
}

function pageHiddenForPrefetch() {
    return typeof document !== "undefined" && !!document && document.visibilityState === "hidden";
}

/** Resolves once the page is visible again; no timers while it waits. */
function waitForVisiblePage() {
    if (!pageHiddenForPrefetch()) return Promise.resolve();
    return new Promise((resolve) => {
        const check = () => {
            if (pageHiddenForPrefetch()) return;
            document.removeEventListener("visibilitychange", check);
            resolve();
        };
        document.addEventListener("visibilitychange", check);
    });
}

function cancelPrecache() {
    if (precacheStartTimer) cancelIdleDelay(precacheStartTimer);
    precacheStartTimer = null;
    const run = precacheRun;
    precacheRun = null;
    if (run) {
        if (run.timer) cancelIdleDelay(run.timer);
        run.timer = null;
        run.cancelled = true;
    }
}

function setPrecacheState(run, state, detail = "") {
    setTilePrefetchState({
        key: run.plan.key,
        state,
        detail,
        pending: Math.max(0, run.plan.coords.length - run.index),
        completed: run.completed,
        failed: run.failed,
        lastStartedAt: run.startedAt,
        lastCompletedAt: state === "ready" ? Date.now() : tilePrefetchState.lastCompletedAt,
    });
}

function finishPrecache(run, detail) {
    if (precacheRun === run) precacheRun = null;
    run.timer = null;
    // A station that answered most requests counts as done for this view;
    // one that did not is tried again on the next page load.
    if (run.completed > 0 && run.failed * 2 <= run.completed) {
        rememberPrecacheDone(run.plan, run.completed - run.failed);
        autoHighResPrefetchCompleted = true;
    }
    setPrecacheState(run, "ready", detail);
}

function queuePrecacheBatch(run) {
    if (run.cancelled || precacheRun !== run) return;
    // A real gap between batches, then an idle moment of the main thread.
    run.timer = timeoutDelay(() => {
        if (run.cancelled || precacheRun !== run) return;
        run.timer = idleDelay(safeMapCallback("map pre-cache batch", () => runPrecacheBatch(run)), PRECACHE_IDLE_TIMEOUT_MS);
    }, PRECACHE_BATCH_GAP_MS);
}

async function runPrecacheBatch(run) {
    run.timer = null;
    if (run.cancelled || precacheRun !== run) return;
    if (effectivePrefetchTilesUrl() !== run.tilesUrl) {
        cancelPrecache();
        return;
    }
    if (isGroundMapVisibleForPrefetch()) {
        // The operator is looking at the map: it loads its own tiles.
        precacheMapOpened = true;
        cancelPrecache();
        setPrecacheState(run, "idle", "the map is open");
        return;
    }
    if (pageHiddenForPrefetch()) {
        setPrecacheState(run, "paused", "the page is hidden");
        await waitForVisiblePage();
        queuePrecacheBatch(run);
        return;
    }
    const saver = precacheSaverReason();
    if (saver) {
        precacheSkippedKey = run.plan.key;
        cancelPrecache();
        setPrecacheState(run, "skipped", saver);
        return;
    }
    if (run.index >= run.plan.coords.length) {
        finishPrecache(run, "");
        return;
    }
    if (run.activeMs >= PRECACHE_MAX_ACTIVE_MS) {
        finishPrecache(run, "time limit reached");
        return;
    }
    const startedAt = Date.now();
    const batch = run.plan.coords.slice(run.index, run.index + PRECACHE_CONCURRENCY);
    run.index += batch.length;
    await Promise.allSettled(batch.map(async (coord) => {
        const url = resolvePrefetchTileUrl(run.tilesUrl, coord.z, coord.x, coord.y);
        try {
            if (url && !isKnownMissingTile(run.cacheName, url)) {
                await prefetchTileToPersistentCache(run.cacheName, url);
            }
        } catch (e) {
            run.failed += 1;
        } finally {
            run.completed += 1;
        }
    }));
    run.activeMs += Date.now() - startedAt;
    if (run.cancelled || precacheRun !== run) return;
    setPrecacheState(run, "warming");
    queuePrecacheBatch(run);
}

function startPrecache(plan) {
    if (!plan || !plan.key || !plan.coords.length) {
        // Nothing to cache yet (no view, no fix): wait for the next plan.
        setTilePrefetchState({key: "", state: "idle", detail: "", pending: 0, completed: 0, failed: 0});
        return;
    }
    const tilesUrl = effectivePrefetchTilesUrl();
    const run = {
        plan,
        tilesUrl,
        cacheName: tileCacheName(tilesUrl),
        index: 0,
        completed: 0,
        failed: 0,
        activeMs: 0,
        startedAt: Date.now(),
        timer: null,
        cancelled: false,
    };
    precacheRun = run;
    setPrecacheState(run, "warming");
    runPrecacheBatch(run);
}

/** (Re)plans the pre-cache; starts it after the usual startup delay when needed. */
function schedulePrecache() {
    const idle = (state, detail = "") => {
        cancelPrecache();
        setTilePrefetchState({key: "", state, detail, pending: 0, completed: 0, failed: 0});
    };
    if (!shouldRunBrowserMapPrefetch()) {
        idle("idle");
        return;
    }
    const tilesUrl = effectivePrefetchTilesUrl();
    if (!tilesUrl) return;
    if (!mapPrefetchEnabled()) {
        idle("disabled", "Map prefetch is disabled.");
        return;
    }
    if (!tileCacheEnabled() || !tileFetchAllowedForUrl(tilesUrl) || !tilePrefetchSupported() || !tileCacheSupported()) {
        idle("idle");
        return;
    }
    if (precacheMapOpened || isGroundMapVisibleForPrefetch()) {
        precacheMapOpened = true;
        cancelPrecache();
        return;
    }
    const plan = buildPrecachePlan();
    if (!plan.key || !plan.coords.length) {
        if (!precacheRun) idle("idle");
        return;
    }
    if (plan.key === precacheSkippedKey) return;
    if (precacheRun && precacheRun.plan.key === plan.key) return;
    if (precacheStartTimer && precacheStartTimer.planKey === plan.key) return;
    if (precacheRememberedDone(plan)) {
        cancelPrecache();
        autoHighResPrefetchCompleted = true;
        setTilePrefetchState({key: plan.key, state: "ready", detail: "already cached", pending: 0, completed: 0, failed: 0});
        return;
    }
    requestPrecacheBatteryState();
    // A better plan (a fix arrived, the view changed) replaces the running
    // one; tiles it already cached are found in the cache and skipped cheaply.
    cancelPrecache();
    const now = Date.now();
    const sinceInitMs = mapInitStartedAtMs > 0 ? Math.max(0, now - mapInitStartedAtMs) : HIGH_RES_PREFETCH_STARTUP_DELAY_MS;
    const delayMs = Math.max(highResPrefetchIdleDelayMs(), HIGH_RES_PREFETCH_STARTUP_DELAY_MS - sinceInitMs, prefetchSuppressedUntilMs - now);
    setTilePrefetchState({key: plan.key, state: "queued", pending: plan.coords.length, completed: 0, failed: 0});
    const timer = timeoutDelay(safeMapCallback("map pre-cache start", () => {
        if (precacheStartTimer !== timer) return;
        precacheStartTimer = null;
        startPrecache(buildPrecachePlan().key === plan.key ? plan : buildPrecachePlan());
    }), delayMs);
    timer.planKey = plan.key;
    precacheStartTimer = timer;
}

function ensureMarkerStylesOnce() {
    if (document.getElementById("gs26-marker-styles")) return;

    const style = document.createElement("style");
    style.id = "gs26-marker-styles";
    style.textContent = `
    #ground-map .maplibregl-ctrl-group,
    #ground-map .gs26-map-zoom-controls {
      background: var(--gs26-panel-background, #142033);
      border: 1px solid var(--gs26-border, #46566e);
      border-radius: 10px;
      overflow: hidden;
      box-shadow: 0 3px 12px #0003;
    }
    #ground-map .maplibregl-ctrl-group button,
    #ground-map .gs26-map-zoom-controls button {
      display: grid; place-items: center; box-sizing: border-box;
      width: 44px; min-width: 44px; height: 44px; min-height: 44px;
      padding: 0; margin: 0; border: 0; border-radius: 0;
      background: var(--gs26-button-background, #1e293b);
      color: var(--gs26-button-text, #e2e8f0);
      font: 500 25px/1 system-ui, sans-serif;
      cursor: pointer; touch-action: manipulation;
    }
    #ground-map .maplibregl-ctrl-group button + button,
    #ground-map .gs26-map-zoom-controls button + button { border-top: 1px solid var(--gs26-border, #46566e); }
    #ground-map .maplibregl-ctrl-group button:hover:not(:disabled),
    #ground-map .gs26-map-zoom-controls button:hover:not(:disabled) { filter: brightness(1.15); }
    #ground-map .maplibregl-ctrl-group button:focus-visible,
    #ground-map .gs26-map-zoom-controls button:focus-visible { outline: 2px solid #60a5fa; outline-offset: -3px; }
    #ground-map .maplibregl-ctrl-group button:disabled,
    #ground-map .gs26-map-zoom-controls button:disabled { opacity: .4; cursor: default; }
    #ground-map .maplibregl-ctrl-zoom-in .maplibregl-ctrl-icon,
    #ground-map .maplibregl-ctrl-zoom-out .maplibregl-ctrl-icon { background-image: none; display: grid; place-items: center; }
    #ground-map .maplibregl-ctrl-zoom-in .maplibregl-ctrl-icon::before { content: "+"; }
    #ground-map .maplibregl-ctrl-zoom-out .maplibregl-ctrl-icon::before { content: "−"; }
    .gs26-map-center-control {
      position: relative;
    }

    .gs26-map-center-control-icon {
      position: absolute;
      left: 50%;
      top: 50%;
      width: 17px;
      height: 17px;
      transform: translate(-50%, -50%);
      border: 2px solid #0f172a;
      border-radius: 999px;
      box-sizing: border-box;
      transition: background-color 140ms ease, border-color 140ms ease, transform 140ms ease;
    }

    .gs26-map-center-control-icon::before,
    .gs26-map-center-control-icon::after {
      content: "";
      position: absolute;
      background: #0f172a;
      left: 50%;
      top: 50%;
      transform: translate(-50%, -50%);
    }

    .gs26-map-center-control-icon::before {
      width: 2px;
      height: 11px;
    }

    .gs26-map-center-control-icon::after {
      width: 11px;
      height: 2px;
    }

    .gs26-map-center-control[data-mode="follow"] .gs26-map-center-control-icon {
      background: rgba(15, 23, 42, 0.16);
    }

    .gs26-map-center-control[data-mode="user-up"] .gs26-map-center-control-icon {
      width: 0;
      height: 0;
      border-left: 8px solid transparent;
      border-right: 8px solid transparent;
      border-bottom: 16px solid #0f172a;
      border-top: 0;
      border-radius: 0;
      background: transparent;
      transform: translate(-50%, calc(-50% - 1px));
    }

    .gs26-map-center-control[data-mode="user-up"] .gs26-map-center-control-icon::before,
    .gs26-map-center-control[data-mode="user-up"] .gs26-map-center-control-icon::after {
      display: none;
    }

    .gs26-map-north-control {
      position: relative;
      display: flex !important;
      align-items: center;
      justify-content: center;
      padding: 0 !important;
      line-height: 0;
    }

    .gs26-map-north-control[hidden] {
      display: none !important;
    }

    .gs26-map-north-control-icon {
      position: relative;
      width: 18px;
      height: 18px;
      display: block;
      flex: 0 0 auto;
      margin: 0;
      transform-origin: 50% 50%;
      transition: transform 140ms ease;
    }

    .gs26-map-north-control-icon::before {
      content: "";
      position: absolute;
      left: 50%;
      top: 1px;
      transform: translateX(-50%);
      width: 0;
      height: 0;
      border-left: 6px solid transparent;
      border-right: 6px solid transparent;
      border-bottom: 10px solid #dc2626;
    }

    .gs26-map-north-control-icon::after {
      content: "N";
      position: absolute;
      left: 50%;
      bottom: -1px;
      transform: translateX(-50%);
      font-size: 8px;
      font-weight: 800;
      line-height: 1;
      color: #0f172a;
      font-family: system-ui, -apple-system, BlinkMacSystemFont, sans-serif;
    }
  `;
    document.head.appendChild(style);
}

function touchAngle(touches) {
    const dx = touches[1].clientX - touches[0].clientX;
    const dy = touches[1].clientY - touches[0].clientY;
    return normalizeAngle(Math.atan2(dy, dx) * 180.0 / Math.PI);
}

function touchDistance(touches) {
    const dx = touches[1].clientX - touches[0].clientX;
    const dy = touches[1].clientY - touches[0].clientY;
    return Math.hypot(dx, dy);
}

function touchMidpoint(touches) {
    return {
        x: (touches[0].clientX + touches[1].clientX) / 2, y: (touches[0].clientY + touches[1].clientY) / 2,
    };
}

function updateUserMarkerRotation() {
    scheduleOverlaySourceSync();
}

function updateUserMarkerRotationThrottled(force = false) {
    const now = typeof performance !== "undefined" && typeof performance.now === "function" ? performance.now() : Date.now();
    if (!force && now - lastHeadingVisualSyncAtMs < USER_HEADING_VISUAL_SYNC_MIN_MS) return;
    lastHeadingVisualSyncAtMs = now;
    updateUserMarkerRotation();
}

function centerControlMode() {
    if (followUserEnabled && orientationMode === "user" && hasUsableUserHeading()) return "user-up";
    if (followUserEnabled) return "follow";
    return "idle";
}

function updateCenterControlAppearance() {
    if (!mapCenterControl || !mapCenterControl._button) return;
    const mode = centerControlMode();
    mapCenterControl._button.setAttribute("data-mode", mode);
    mapCenterControl._button.title = mode === "user-up" ? "User Up Enabled" : mode === "follow" ? "Auto Center Enabled" : "Center On Me";
    mapCenterControl._button.setAttribute("aria-label", mode === "user-up" ? "User Up Enabled" : mode === "follow" ? "Auto Center Enabled" : "Center On Me");
    updateNorthControlAppearance();
    updateZoomControlAppearance();
}

function findMapControlButton(className) {
    try {
        const container = groundMap && groundMap.getContainer ? groundMap.getContainer() : document;
        return container ? container.querySelector(`.${className}`) : null;
    } catch (e) {
        return null;
    }
}

function setZoomButtonState(button, enabled, label) {
    if (!button) return;
    button.disabled = !enabled;
    button.setAttribute("aria-disabled", enabled ? "false" : "true");
    button.title = enabled ? label : `${label} unavailable`;
}

function updateZoomControlAppearance() {
    if (!groundMap) return;
    const zoom = Number(groundMap.getZoom && groundMap.getZoom());
    const minZoom = effectiveMinZoom();
    const maxZoom = Number.isFinite(currentMaxZoom) ? currentMaxZoom : DEFAULT_MAX_NATIVE_ZOOM + DEFAULT_MAX_OVERZOOM_DELTA;
    const canZoomIn = Number.isFinite(zoom) && zoom < maxZoom - WHEEL_ZOOM_LIMIT_EPSILON;
    const canZoomOut = Number.isFinite(zoom) && zoom > minZoom + WHEEL_ZOOM_LIMIT_EPSILON;
    setZoomButtonState(findMapControlButton("maplibregl-ctrl-zoom-in"), canZoomIn, "Zoom In");
    setZoomButtonState(findMapControlButton("maplibregl-ctrl-zoom-out"), canZoomOut, "Zoom Out");
}

function applyZoomButtonCameraFrame(zoom) {
    const nextZoom = Number(zoom);
    if (!groundMap || !Number.isFinite(nextZoom)) return false;
    const followCenter = currentFollowUserZoomCenter();
    markInternalCameraUpdate(80);
    if (followCenter) {
        beginFollowZoomHold(120);
        return recenterFollowUserDuringZoom(nextZoom);
    }
    try {
        groundMap.jumpTo({
            zoom: nextZoom, bearing: mapBearingDeg,
        });
        return true;
    } catch (e) {
        return false;
    }
}

function finishZoomButtonAnimation() {
    zoomButtonAnimationFrame = null;
    zoomButtonAnimationLastAtMs = 0;
    zoomButtonTargetZoom = null;
    rememberMapView();
    persistMapStateSoon();
    scheduleTrackingTilePrefetch();
    updateZoomControlAppearance();
}

function cancelZoomButtonAnimation() {
    if (zoomButtonAnimationFrame != null) {
        try {
            cancelAnimationFrame(zoomButtonAnimationFrame);
        } catch (e) {
        }
        zoomButtonAnimationFrame = null;
    }
    zoomButtonAnimationLastAtMs = 0;
}

function startOrRetargetZoomButtonAnimation(targetZoom) {
    if (!groundMap || !Number.isFinite(Number(targetZoom))) return false;
    zoomButtonTargetZoom = Number(targetZoom);
    if (zoomButtonAnimationFrame != null) {
        return true;
    }
    zoomButtonAnimationLastAtMs = performance.now();
    const step = safeMapCallback("zoom button animation frame", () => {
        if (!groundMap || !Number.isFinite(zoomButtonTargetZoom)) {
            finishZoomButtonAnimation();
            return;
        }
        const now = performance.now();
        const elapsedSeconds = Math.max(0.001, Math.min(0.05, (now - zoomButtonAnimationLastAtMs) / 1000));
        zoomButtonAnimationLastAtMs = now;

        const currentZoom = Number(groundMap.getZoom && groundMap.getZoom());
        if (!Number.isFinite(currentZoom)) {
            finishZoomButtonAnimation();
            return;
        }
        const diff = zoomButtonTargetZoom - currentZoom;
        if (Math.abs(diff) <= ZOOM_BUTTON_SETTLE_EPSILON) {
            applyZoomButtonCameraFrame(zoomButtonTargetZoom);
            finishZoomButtonAnimation();
            return;
        }

        const distanceSpeedup = Math.min(ZOOM_BUTTON_MAX_DISTANCE_SPEEDUP, Math.max(1, Math.abs(diff)));
        const maxStep = ZOOM_BUTTON_UNITS_PER_SECOND * distanceSpeedup * elapsedSeconds;
        const nextZoom = currentZoom + Math.sign(diff) * Math.min(Math.abs(diff), maxStep);
        if (!applyZoomButtonCameraFrame(nextZoom)) {
            finishZoomButtonAnimation();
            return;
        }
        updateZoomControlAppearance();
        zoomButtonAnimationFrame = requestAnimationFrame(step);
    });
    zoomButtonAnimationFrame = requestAnimationFrame(step);
    return true;
}

function applyImmediateZoomStep(delta) {
    if (!groundMap) return;
    const currentZoom = Number(groundMap.getZoom && groundMap.getZoom());
    if (!Number.isFinite(currentZoom)) return;
    const maxZoom = Number.isFinite(currentMaxZoom) ? currentMaxZoom : DEFAULT_MAX_NATIVE_ZOOM + DEFAULT_MAX_OVERZOOM_DELTA;
    const baseZoom = Number.isFinite(zoomButtonTargetZoom) ? zoomButtonTargetZoom : currentZoom;
    const nextZoomTarget = delta > 0 ? Math.floor(baseZoom + WHEEL_ZOOM_LIMIT_EPSILON) + 1 : Math.ceil(baseZoom - WHEEL_ZOOM_LIMIT_EPSILON) - 1;
    const nextZoom = Math.max(effectiveMinZoom(), Math.min(maxZoom, nextZoomTarget));
    if (Math.abs(nextZoom - currentZoom) <= WHEEL_ZOOM_LIMIT_EPSILON && Math.abs(nextZoom - baseZoom) <= WHEEL_ZOOM_LIMIT_EPSILON) {
        updateZoomControlAppearance();
        return;
    }
    zoomButtonTargetZoom = nextZoom;
    try {
        if (typeof groundMap.stop === "function") {
            groundMap.stop();
        }
    } catch (e) {
    }
    startOrRetargetZoomButtonAnimation(nextZoom);
    scheduleTrackingTilePrefetch();
    updateZoomControlAppearance();
}

function installImmediateZoomButtonHandlers() {
    if (!groundMap) return;
    const zoomIn = findMapControlButton("maplibregl-ctrl-zoom-in");
    const zoomOut = findMapControlButton("maplibregl-ctrl-zoom-out");
    const install = (button, delta) => {
        if (!button || button.__gs26_immediate_zoom_installed) return;
        button.__gs26_immediate_zoom_installed = true;
        button.addEventListener("click", safeMapCallback("zoom control click", (event) => {
            event.preventDefault();
            event.stopPropagation();
            if (typeof event.stopImmediatePropagation === "function") {
                event.stopImmediatePropagation();
            }
            if (button.disabled || button.getAttribute("aria-disabled") === "true") return;
            applyImmediateZoomStep(delta);
        }), {capture: true});
    };
    install(zoomIn, 1);
    install(zoomOut, -1);
}

function shouldShowNorthControl() {
    return Math.abs(shortestAngleDiff(mapBearingDeg, 0)) >= 1.0;
}

function updateNorthControlAppearance() {
    if (!mapNorthControl || !mapNorthControl._button || !mapNorthControl._icon) return;
    const show = shouldShowNorthControl();
    mapNorthControl._button.hidden = !show;
    mapNorthControl._button.title = "Reset North Up";
    mapNorthControl._button.setAttribute("aria-label", "Reset North Up");
    mapNorthControl._icon.style.transform = `rotate(${-mapBearingDeg}deg)`;
}

function syncRocketGuideLine(rocketLatLng, userLatLng) {
    void rocketLatLng;
    void userLatLng;
    scheduleOverlaySourceSync();
}

function syncPointSource(sourceId, latLng) {
    void sourceId;
    void latLng;
    scheduleOverlaySourceSync();
}

function syncUserHeadingIndicator() {
    scheduleOverlaySourceSync();
}

function syncOverlaySourcesNow() {
    if (!groundMap || !mapReady) return;
    syncGroundMapFlightTrack();
    const source = groundMap.getSource(OVERLAY_SOURCE_ID);
    if (!source) return;
    const userLatLng = currentUserAnchorLatLng();
    const displayHeadingDeg = Number.isFinite(userHeadingArrowDeg)
        ? userHeadingArrowDeg
        : (Number.isFinite(userHeadingIndicatorDeg)
            ? userHeadingIndicatorDeg
            : (Number.isFinite(userHeadingDisplayDeg) ? userHeadingDisplayDeg : userHeadingDeg));
    const overlaySyncKey = [
        pointDataKey(lastRocketLatLng),
        pointDataKey(userLatLng),
        headingDataKey(userLatLng, displayHeadingDeg),
        guideLineDataKey(lastRocketLatLng, userLatLng),
        stationMarkersDataKey(stationMarkers),
        simTrackDataKey(simTrack),
    ].join("|");
    if (overlaySyncKey === lastOverlaySyncKey) {
        return;
    }
    lastOverlaySyncKey = overlaySyncKey;
    source.setData(
        overlayFeatureCollection(
            lastRocketLatLng,
            userLatLng,
            hasUsableUserHeading() ? displayHeadingDeg : NaN,
            stationMarkers,
            simTrack,
        ),
    );
    // Overlay labels keep clear of the stations and the rocket.
    scheduleMapOverlayLabelLayout();
}

// ---------------------------------------------------------------------------------------------
// Flight track coloured by phase (2D), the 3D map's data hand-off and its imagery source.
// The station segments the track (GET /api/flight_phases, GET .../replay/trajectory); this only
// draws it. The palette is CONTRACT.md's and matches station_ui/rendering/three/map-3d.js.
const GS26_PHASE_COLORS = Object.freeze({pad: "#94a3b8", boost: "#f97316", coast: "#facc15", apogee: "#ffffff", drogue: "#38bdf8", main: "#22c55e", landed: "#a78bfa", unknown: "#64748b"});
const FLIGHT_TRACK_SOURCE_ID = "gs26-flight-track";
const FLIGHT_TRACK_LAYER_ID = "gs26-flight-track-line";
const FLIGHT_TRACK_MARKER_LAYER_ID = "gs26-flight-track-markers";
let flightTrackDoc = null;
let flightTrackSyncKey = "";

function flightTrackPhaseAt(phases, t) {
    if (!Array.isArray(phases) || !Number.isFinite(t)) return null;
    let found = -1;
    for (let i = 0; i < phases.length; i++) {
        if (phases[i] && phases[i].start_ms <= t) found = i; else break;
    }
    if (found < 0) return null;
    const segment = phases[found];
    const last = found === phases.length - 1;
    if (Number.isFinite(segment.end_ms) && (t > segment.end_ms || (t === segment.end_ms && !last))) return null;
    return segment.phase;
}

/** GeoJSON of a phase-segmented track: one LineString per contiguous phase run, plus the apogee. */
function flightTrackFeatureCollection(doc) {
    const features = [];
    const points = Array.isArray(doc && doc.points) ? doc.points.slice(0, 8192) : [];
    let run = null;
    for (const p of points) {
        const lat = Number(p && p.latitude), lon = Number(p && p.longitude);
        if (!isUsableLatLng(lat, lon)) continue;
        const phase = (typeof p.phase === "string" && p.phase) || flightTrackPhaseAt(doc.phases, p.timestamp_ms) || "unknown";
        if (run && run.phase === phase && p.break_before !== true) {
            run.coordinates.push([lon, lat]);
            continue;
        }
        const start = run && p.break_before !== true ? [run.coordinates[run.coordinates.length - 1]] : [];
        run = {phase, coordinates: start.concat([[lon, lat]])};
        features.push({type: "Feature", geometry: {type: "LineString", coordinates: run.coordinates}, properties: {phase, color: GS26_PHASE_COLORS[phase] || GS26_PHASE_COLORS.unknown}});
    }
    const lines = features.filter(f => f.geometry.coordinates.length >= 2);
    const apogee = (Array.isArray(doc && doc.events) ? doc.events : []).find(e => e && e.kind === "apogee" && isUsableLatLng(Number(e.latitude), Number(e.longitude)));
    if (apogee) {
        lines.push({type: "Feature", geometry: {type: "Point", coordinates: [Number(apogee.longitude), Number(apogee.latitude)]}, properties: {phase: "apogee", color: GS26_PHASE_COLORS.apogee}});
    }
    return {type: "FeatureCollection", features: lines};
}

function syncGroundMapFlightTrack() {
    if (!groundMap || !mapReady || usingRasterFallback()) return;
    try {
        const data = flightTrackFeatureCollection(flightTrackDoc);
        const key = `${data.features.length}:${JSON.stringify(data.features.map(f => [f.properties.phase, f.geometry.coordinates.length, f.geometry.coordinates[f.geometry.coordinates.length - 1]]))}`;
        let source = groundMap.getSource(FLIGHT_TRACK_SOURCE_ID);
        if (!source) {
            const before = ((groundMap.getStyle() || {}).layers || []).find(layer => layer.source === OVERLAY_SOURCE_ID);
            groundMap.addSource(FLIGHT_TRACK_SOURCE_ID, {type: "geojson", data});
            groundMap.addLayer({id: FLIGHT_TRACK_LAYER_ID, type: "line", source: FLIGHT_TRACK_SOURCE_ID, filter: ["==", ["geometry-type"], "LineString"],
                layout: {"line-cap": "round", "line-join": "round"}, paint: {"line-color": ["get", "color"], "line-width": 3.5}}, before ? before.id : undefined);
            groundMap.addLayer({id: FLIGHT_TRACK_MARKER_LAYER_ID, type: "circle", source: FLIGHT_TRACK_SOURCE_ID, filter: ["==", ["geometry-type"], "Point"],
                paint: {"circle-radius": 6, "circle-color": ["get", "color"], "circle-stroke-color": "#0f172a", "circle-stroke-width": 2}}, before ? before.id : undefined);
            flightTrackSyncKey = key;
            return;
        }
        if (key === flightTrackSyncKey) return;
        flightTrackSyncKey = key;
        source.setData(data);
    } catch (error) {
        reportMapRuntimeError("flight track sync failed", error);
    }
}

/** The current flight's track with the station's phase segmentation (null clears it). */
function setGroundMapFlightTrack(doc) {
    flightTrackDoc = doc && typeof doc === "object" ? doc : null;
    window.__gs26_flight_track = flightTrackDoc;
    flightTrackSyncKey = flightTrackDoc ? flightTrackSyncKey : "";
    syncGroundMapFlightTrack();
    try {
        window.dispatchEvent(new CustomEvent("gs26-flight-track"));
    } catch (e) {
    }
}

/** One imagery tile for the 3D map through the 2D map's own source, caches and validation. */
async function fetchGroundMapTileBitmap(z, x, y) {
    const tilesUrl = effectivePrefetchTilesUrl();
    const url = resolvePrefetchTileUrl(tilesUrl, z, x, y);
    if (!url || typeof createImageBitmap !== "function") return null;
    const cacheName = tileCacheName(tilesUrl);
    const data = (await readCachedTileArrayBuffer(cacheName, url)) || (await fetchAndCacheTileArrayBuffer(cacheName, url, {skipCacheLookup: true}));
    if (!data || !isRasterTileData(data)) return null;
    return await createImageBitmap(new Blob([data]));
}

window.GS26_PHASE_COLORS = GS26_PHASE_COLORS;
window.setGroundMapFlightTrack = setGroundMapFlightTrack;
window.gs26FetchMapTileBitmap = fetchGroundMapTileBitmap;

function setGroundMapStations(list) {
    const next = normalizeStationMarkers(list);
    if (stationMarkersDataKey(next) === stationMarkersDataKey(stationMarkers)) return;
    stationMarkers = next;
    if (usingRasterFallback()) {
        renderRasterFallbackMap();
    }
    scheduleOverlaySourceSync();
    try {
        window.dispatchEvent(new CustomEvent("gs26-map-stations"));
    } catch (e) {
    }
}

function setGroundMapSimTrack(list) {
    const next = normalizeSimTrack(list);
    if (simTrackDataKey(next) === simTrackDataKey(simTrack)) return;
    simTrack = next;
    scheduleOverlaySourceSync();
}

function scheduleOverlaySourceSync() {
    if (!mapRuntimeActive || !groundMap || !mapReady) return;
    if (overlaySourceSyncFrame != null) return;
    overlaySourceSyncFrame = requestAnimationFrame(safeMapCallback("overlay source sync frame", () => {
        overlaySourceSyncFrame = null;
        const nowMs = performance.now();
        if (lastOverlaySyncAtMs > 0 && nowMs - lastOverlaySyncAtMs < OVERLAY_SYNC_MIN_INTERVAL_MS) {
            scheduleOverlaySourceSync();
            return;
        }
        lastOverlaySyncAtMs = nowMs;
        syncOverlaySourcesNow();
    }));
}

function snapFollowCameraTo(latLng) {
    if (!groundMap || !Array.isArray(latLng)) return;
    pendingFollowCameraLatLng = null;
    followCameraVisualPoint = null;
    followCameraVelocityXPps = 0;
    followCameraVelocityYPps = 0;
    if (followCameraFrame != null) {
        try {
            cancelAnimationFrame(followCameraFrame);
        } catch (e) {
        }
        followCameraFrame = null;
    }
    if (!followUserEnabled || Date.now() < suppressFollowCameraUntilMs) return;
    followCameraCenterLocked = true;
    markInternalCameraUpdate(120);
    try {
        groundMap.jumpTo({
            center: [latLng[1], latLng[0]], bearing: mapBearingDeg,
        });
        rememberMapView();
        persistMapStateSoon();
        syncWindowMapControlState();
    } catch (e) {
    }
}

function currentFollowUserZoomCenter() {
    if (!followUserEnabled) return null;
    const visual = currentUserAnchorLatLng();
    if (!Array.isArray(visual)) return null;
    const lat = Number(visual[0]);
    const lon = Number(visual[1]);
    if (!Number.isFinite(lat) || !Number.isFinite(lon)) return null;
    return [lon, lat];
}

function cancelFollowCameraAnimation() {
    pendingFollowCameraLatLng = null;
    followCameraVisualPoint = null;
    followCameraVelocityXPps = 0;
    followCameraVelocityYPps = 0;
    followCameraCenterLocked = false;
    if (followCameraFrame != null) {
        try {
            cancelAnimationFrame(followCameraFrame);
        } catch (e) {
        }
        followCameraFrame = null;
    }
}

function cancelFollowZoomAnimation() {
    if (followZoomAnimationFrame != null) {
        try {
            cancelAnimationFrame(followZoomAnimationFrame);
        } catch (e) {
        }
        followZoomAnimationFrame = null;
    }
}

function beginFollowZoomHold(durationMs) {
    const until = Date.now() + Math.max(120, Number(durationMs) || 0) + 140;
    followZoomHoldUntilMs = Math.max(followZoomHoldUntilMs, until);
    suppressFollowCameraUntilMs = Math.max(suppressFollowCameraUntilMs, until);
    cancelFollowCameraAnimation();
}

function isFollowZoomHolding() {
    return followUserEnabled && Date.now() < followZoomHoldUntilMs;
}

function recenterFollowUserDuringZoom(zoom) {
    const center = currentFollowUserZoomCenter();
    if (!groundMap || !center) return false;
    const nextZoom = Number(zoom);
    markInternalCameraUpdate(80);
    try {
        const options = {
            center, bearing: mapBearingDeg,
        };
        if (Number.isFinite(nextZoom)) {
            options.zoom = nextZoom;
        }
        groundMap.jumpTo(options);
        return true;
    } catch (e) {
        return false;
    }
}

function animateFollowZoomTo(targetZoom, durationMs) {
    if (!groundMap) return false;
    const startZoom = Number(groundMap.getZoom && groundMap.getZoom());
    const endZoom = Number(targetZoom);
    if (!Number.isFinite(startZoom) || !Number.isFinite(endZoom)) return false;
    cancelFollowZoomAnimation();
    beginFollowZoomHold(durationMs);
    const startedAt = performance.now();
    const duration = Math.max(1, Number(durationMs) || ZOOM_BUTTON_ANIMATION_MS);
    const ease = (t) => t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
    const step = safeMapCallback("follow zoom animation frame", () => {
        if (!groundMap || !followUserEnabled) {
            followZoomAnimationFrame = null;
            return;
        }
        const elapsed = performance.now() - startedAt;
        const t = Math.max(0, Math.min(1, elapsed / duration));
        const zoom = startZoom + (endZoom - startZoom) * ease(t);
        if (!recenterFollowUserDuringZoom(zoom)) {
            followZoomAnimationFrame = null;
            return;
        }
        updateZoomControlAppearance();
        if (t >= 1) {
            followZoomAnimationFrame = null;
            followZoomHoldUntilMs = Math.max(followZoomHoldUntilMs, Date.now() + 180);
            return;
        }
        followZoomAnimationFrame = requestAnimationFrame(step);
    });
    followZoomAnimationFrame = requestAnimationFrame(step);
    return true;
}

function holdFollowUserAtScreenCenterForZoom(options = {}) {
    if (!groundMap) return null;
    const center = currentFollowUserZoomCenter();
    if (!center) return null;
    beginFollowZoomHold(options && Number.isFinite(Number(options.durationMs)) ? Number(options.durationMs) : 120);
    const zoom = Number(options.zoom);
    markInternalCameraUpdate(120);
    try {
        const jumpOptions = {
            center, bearing: mapBearingDeg,
        };
        if (Number.isFinite(zoom)) {
            jumpOptions.zoom = zoom;
        }
        groundMap.jumpTo(jumpOptions);
    } catch (e) {
    }
    return center;
}

function applyFollowWheelZoom(deltaY) {
    if (!groundMap || !followUserEnabled) return false;
    const center = currentFollowUserZoomCenter();
    if (!center) return false;
    const currentZoom = Number(groundMap.getZoom && groundMap.getZoom());
    if (!Number.isFinite(currentZoom)) return false;
    const dy = Number(deltaY);
    if (!Number.isFinite(dy) || Math.abs(dy) < 0.01) return false;
    const maxZoom = Number.isFinite(currentMaxZoom) ? currentMaxZoom : DEFAULT_MAX_NATIVE_ZOOM + DEFAULT_MAX_OVERZOOM_DELTA;
    const nextZoom = Math.max(effectiveMinZoom(), Math.min(maxZoom, currentZoom - dy * 0.004));
    if (Math.abs(nextZoom - currentZoom) <= WHEEL_ZOOM_LIMIT_EPSILON) {
        holdFollowUserAtScreenCenterForZoom({zoom: currentZoom});
        updateZoomControlAppearance();
        return true;
    }
    zoomButtonTargetZoom = null;
    suppressHighResPrefetch(300);
    holdFollowUserAtScreenCenterForZoom({zoom: nextZoom});
    rememberMapView();
    persistMapStateSoon();
    scheduleTrackingTilePrefetch();
    updateZoomControlAppearance();
    return true;
}

function followCameraDistancePx(latLng) {
    if (!groundMap || !Array.isArray(latLng)) return Infinity;
    try {
        const center = groundMap.getCenter();
        const centerPoint = groundMap.project(center);
        const targetPoint = groundMap.project({lat: latLng[0], lng: latLng[1]});
        return Math.hypot(targetPoint.x - centerPoint.x, targetPoint.y - centerPoint.y);
    } catch (e) {
        return Infinity;
    }
}

function scheduleFollowCameraUpdate(latLng) {
    if (!mapRuntimeActive || !groundMap || !Array.isArray(latLng)) return;
    if (Date.now() < suppressFollowCameraUntilMs) return;
    if (followCameraDistancePx(latLng) <= FOLLOW_CAMERA_LOCK_DISTANCE_PX) {
        snapFollowCameraTo(latLng);
        return;
    }
    followCameraCenterLocked = false;
    pendingFollowCameraLatLng = [latLng[0], latLng[1]];
    if (followCameraFrame != null) return;
    followCameraLastFrameAt = performance.now();
    const step = safeMapCallback("follow camera frame", () => {
        const target = pendingFollowCameraLatLng;
        if (!mapRuntimeActive || !groundMap || !followUserEnabled || !Array.isArray(target) || Date.now() < suppressFollowCameraUntilMs) {
            followCameraFrame = null;
            return;
        }
        if (isOrientationModeSettling()) {
            followCameraFrame = requestAnimationFrame(step);
            return;
        }
        const now = performance.now();
        const rawDtMs = Math.max(1.0, now - (followCameraLastFrameAt || now));
        if (rawDtMs < FOLLOW_CAMERA_FRAME_MIN_INTERVAL_MS) {
            followCameraFrame = requestAnimationFrame(step);
            return;
        }
        const dtMs = Math.max(1.0, Math.min(50.0, rawDtMs));
        followCameraLastFrameAt = now;
        let center;
        let centerPoint;
        let targetPoint;
        try {
            center = groundMap.getCenter();
            centerPoint = groundMap.project(center);
            targetPoint = groundMap.project({lat: target[0], lng: target[1]});
        } catch (e) {
            followCameraFrame = null;
            return;
        }
        const errorX = targetPoint.x - centerPoint.x;
        const errorY = targetPoint.y - centerPoint.y;
        const distancePx = Math.hypot(errorX, errorY);
        if (rawDtMs >= FOLLOW_CAMERA_FRAME_STALL_SNAP_MS) {
            snapFollowCameraTo(target);
            followCameraVisualPoint = targetPoint;
            followCameraVelocityXPps = 0;
            followCameraVelocityYPps = 0;
            pendingFollowCameraLatLng = null;
            followCameraFrame = null;
            return;
        }
        if (distancePx <= FOLLOW_CAMERA_LOCK_DISTANCE_PX) {
            snapFollowCameraTo(target);
            followCameraVisualPoint = targetPoint;
            followCameraVelocityXPps = 0;
            followCameraVelocityYPps = 0;
            pendingFollowCameraLatLng = null;
            followCameraFrame = null;
            return;
        }
        const alpha = Math.min(1.0, 1.0 - Math.exp(-dtMs / FOLLOW_CAMERA_CATCHUP_MS));
        let stepX = errorX * alpha;
        let stepY = errorY * alpha;
        let stepLen = Math.hypot(stepX, stepY);
        if (stepLen >= distancePx - FOLLOW_CAMERA_SETTLE_EPSILON_PX) {
            stepX = errorX;
            stepY = errorY;
            stepLen = distancePx;
        }
        const adaptiveMaxStepPx = Math.max(FOLLOW_CAMERA_MIN_STEP_PX, Math.min(FOLLOW_CAMERA_MAX_STEP_PX, distancePx * FOLLOW_CAMERA_STEP_DISTANCE_RATIO));
        if (stepLen > adaptiveMaxStepPx) {
            const scale = adaptiveMaxStepPx / stepLen;
            stepX *= scale;
            stepY *= scale;
        }
        followCameraVelocityXPps = 0;
        followCameraVelocityYPps = 0;
        followCameraVisualPoint = {
            x: centerPoint.x + stepX, y: centerPoint.y + stepY,
        };
        let nextCenter;
        try {
            nextCenter = groundMap.unproject(followCameraVisualPoint);
        } catch (e) {
            followCameraFrame = null;
            return;
        }
        markInternalCameraUpdate(80);
        try {
            groundMap.jumpTo({
                center: [nextCenter.lng, nextCenter.lat], bearing: mapBearingDeg,
            });
        } catch (e) {
            followCameraFrame = null;
            return;
        }
        syncWindowMapControlState();
        persistMapStateSoon();
        followCameraFrame = requestAnimationFrame(step);
    });
    followCameraFrame = requestAnimationFrame(step);
}

function setUserMarkerVisualLatLng(latLng, options = {}) {
    if (!Array.isArray(latLng)) return;
    userMarkerDisplayedLatLng = [latLng[0], latLng[1]];
    const followTarget = options && Array.isArray(options.followTarget) ? options.followTarget : userMarkerDisplayedLatLng;
    if (mapRuntimeActive && followUserEnabled && groundMap && options.skipFollow !== true) {
        if (isFollowZoomHolding()) {
            recenterFollowUserDuringZoom();
        } else if (followCameraCenterLocked) {
            snapFollowCameraTo(followTarget);
        } else if (followCameraDistancePx(followTarget) <= FOLLOW_CAMERA_LOCK_DISTANCE_PX) {
            snapFollowCameraTo(followTarget);
        } else {
            scheduleFollowCameraUpdate(followTarget);
        }
    }
    scheduleOverlaySourceSync();
}

function currentUserMarkerVisualLatLng() {
    const displayed = Array.isArray(userMarkerDisplayedLatLng) ? userMarkerDisplayedLatLng : null;
    const anim = userMarkerAnimation;
    if (!anim) return displayed;
    return displayed || (Array.isArray(anim.target) ? [anim.target[0], anim.target[1]] : null);
}

function cancelUserMarkerAnimation() {
    if (followCameraFrame != null) {
        try {
            cancelAnimationFrame(followCameraFrame);
        } catch (e) {
        }
    }
    followCameraFrame = null;
    pendingFollowCameraLatLng = null;
    followCameraLastFrameAt = 0;
    followCameraVisualPoint = null;
    followCameraVelocityXPps = 0;
    followCameraVelocityYPps = 0;
    if (userMarkerAnimationFrame != null) {
        try {
            cancelAnimationFrame(userMarkerAnimationFrame);
        } catch (e) {
        }
    }
    userMarkerAnimationFrame = null;
    userMarkerAnimation = null;
}

function cancelHeadingAnimation() {
    if (headingAnimationFrame != null) {
        try {
            cancelAnimationFrame(headingAnimationFrame);
        } catch (e) {
        }
    }
    headingAnimationFrame = null;
}

function setGroundMapRuntimeActive(active) {
    mapRuntimeRequested = active !== false;
    applyGroundMapRuntimeActive();
}

function setGroundMapCovered(covered) {
    mapCoveredBy3d = covered === true;
    applyGroundMapRuntimeActive();
}

function applyGroundMapRuntimeActive() {
    const next = mapRuntimeRequested && !mapCoveredBy3d;
    if (mapRuntimeActive === next) return;
    mapRuntimeActive = next;
    try {
        window.__gs26_ground_map_runtime_active = next;
    } catch (e) {
    }

    if (!next) {
        cancelUserMarkerAnimation();
        cancelFollowZoomAnimation();
        cancelHeadingAnimation();
        stopTrackingTilePrefetch();
        if (overlaySourceSyncFrame != null) {
            try {
                cancelAnimationFrame(overlaySourceSyncFrame);
            } catch (e) {
            }
        }
        overlaySourceSyncFrame = null;
        if (markerSyncTimer != null) {
            try {
                clearTimeout(markerSyncTimer);
            } catch (e) {
            }
        }
        markerSyncTimer = null;
        return;
    }

    if (!groundMap) return;
    scheduleOverlaySourceSync();
    if (hasUsableUserHeading()) {
        scheduleHeadingAnimation();
    }
    const anchor = currentUserAnchorLatLng();
    if (followUserEnabled && Array.isArray(anchor)) {
        scheduleFollowCameraUpdate(anchor);
    }
}

function resetUserMotionSmoothing(latLng) {
    if (!Array.isArray(latLng)) return;
    cancelUserMarkerAnimation();
    userMarkerDisplayedLatLng = [latLng[0], latLng[1]];
    if (followUserEnabled && groundMap) {
        snapFollowCameraTo(userMarkerDisplayedLatLng);
    }
    scheduleOverlaySourceSync();
}

function shouldSnapUserGpsJump(from, target, previousTarget, previousFixAtMs) {
    if (!Array.isArray(from) || !Array.isArray(target)) return false;
    const visualDistanceM = distanceMetersBetween(from, target);
    if (!Number.isFinite(visualDistanceM) || visualDistanceM < USER_GPS_SNAP_DISTANCE_M) {
        return false;
    }
    if (!Array.isArray(previousTarget) || !Number.isFinite(previousFixAtMs)) {
        return true;
    }
    const dtSec = Math.max(0.001, (Date.now() - previousFixAtMs) / 1000.0);
    const fixDistanceM = distanceMetersBetween(previousTarget, target);
    const speedMps = Number.isFinite(fixDistanceM) ? fixDistanceM / dtSec : Infinity;
    return speedMps >= USER_GPS_SNAP_SPEED_MPS;
}

function animateUserMarkerTo(targetLatLng) {
    if (!Array.isArray(targetLatLng)) return;
    const target = [targetLatLng[0], targetLatLng[1]];
    if (!userMarkerHasLiveFix) {
        userMarkerHasLiveFix = true;
        resetUserMotionSmoothing(target);
        return;
    }
    const from = currentUserMarkerVisualLatLng() || target;
    const distanceM = distanceMetersBetween(from, target);
    const previousTarget = userMarkerAnimation && Array.isArray(userMarkerAnimation.target) ? userMarkerAnimation.target : null;
    const previousFixAtMs = userMarkerAnimation && Number.isFinite(userMarkerAnimation.targetFixAtMs) ? userMarkerAnimation.targetFixAtMs : NaN;

    if (shouldSnapUserGpsJump(from, target, previousTarget, previousFixAtMs)) {
        resetUserMotionSmoothing(target);
        snapFollowCameraTo(target);
        return;
    }

    if (!Number.isFinite(distanceM) || distanceM <= USER_MARKER_SMOOTH_SKIP_M) {
        cancelUserMarkerAnimation();
        setUserMarkerVisualLatLng(target);
        return;
    }

    const nowMs = Date.now();
    let velocityLatPerMs = 0.0;
    let velocityLonPerMs = 0.0;
    let fixSpeedMps = 0.0;
    let smoothedIntervalMs = userMarkerAnimation && Number.isFinite(userMarkerAnimation.smoothedIntervalMs) ? userMarkerAnimation.smoothedIntervalMs : USER_MARKER_SMOOTH_MAX_MS;
    if (Array.isArray(previousTarget) && Number.isFinite(previousFixAtMs)) {
        const dtMs = Math.max(1.0, nowMs - previousFixAtMs);
        if (dtMs <= 10_000) {
            const fixDistanceM = distanceMetersBetween(previousTarget, target);
            fixSpeedMps = Number.isFinite(fixDistanceM) ? fixDistanceM / (dtMs / 1000.0) : 0.0;
            velocityLatPerMs = (target[0] - previousTarget[0]) / dtMs;
            let lonDiff = target[1] - previousTarget[1];
            if (lonDiff > 180.0) lonDiff -= 360.0;
            if (lonDiff < -180.0) lonDiff += 360.0;
            velocityLonPerMs = lonDiff / dtMs;
            smoothedIntervalMs = Math.max(USER_MARKER_SMOOTH_MIN_MS, Math.min(USER_MARKER_SMOOTH_MAX_MS, smoothedIntervalMs * 0.7 + dtMs * 0.3));
        }
    }
    userMarkerAnimation = {
        target,
        targetFixAtMs: nowMs,
        velocityLatPerMs,
        velocityLonPerMs,
        fixSpeedMps,
        smoothedIntervalMs,
        lastFrameAt: performance.now(),
    };

    if (userMarkerAnimationFrame != null) return;

    const step = safeMapCallback("user marker animation frame", () => {
        const anim = userMarkerAnimation;
        if (!mapRuntimeActive || !anim) {
            userMarkerAnimationFrame = null;
            return;
        }
        const now = performance.now();
        const rawDtMs = Math.max(1.0, now - (anim.lastFrameAt || now));
        if (rawDtMs < USER_MARKER_FRAME_MIN_INTERVAL_MS) {
            userMarkerAnimationFrame = requestAnimationFrame(step);
            return;
        }
        const dtMs = Math.max(1.0, Math.min(80.0, rawDtMs));
        anim.lastFrameAt = now;
        const current = currentUserMarkerVisualLatLng() || anim.target;
        const fixAgeMs = Math.max(0.0, Date.now() - (anim.targetFixAtMs || Date.now()));
        const staleAtMs = Math.max(USER_MARKER_SMOOTH_MIN_MS, anim.smoothedIntervalMs * USER_MARKER_PREDICTION_STALE_RATIO);
        if (rawDtMs >= USER_MARKER_FRAME_STALL_SNAP_MS) {
            setUserMarkerVisualLatLng(anim.target, {
                followTarget: anim.target, holdCenter: followUserEnabled,
            });
            userMarkerAnimation = null;
            userMarkerAnimationFrame = null;
            return;
        }
        const predictiveLeadMs = fixAgeMs <= staleAtMs && (Number(anim.fixSpeedMps) || 0.0) >= 0.05
            ? Math.max(
                USER_MARKER_PREDICTION_MIN_MS,
                Math.min(
                    USER_MARKER_PREDICTION_MAX_MS,
                    Math.max(fixAgeMs, anim.smoothedIntervalMs * USER_MARKER_PREDICTION_RATIO),
                ),
            )
            : 0.0;
        const predictedTarget = [clampLat(anim.target[0] + anim.velocityLatPerMs * predictiveLeadMs), clampLon(anim.target[1] + anim.velocityLonPerMs * predictiveLeadMs),];
        const durationMs = Math.max(
            USER_MARKER_RATE_MIN_CATCHUP_MS,
            Math.min(
                USER_MARKER_RATE_MAX_CATCHUP_MS,
                Math.max(anim.smoothedIntervalMs * USER_MARKER_RATE_INTERVAL_RATIO, USER_MARKER_VISUAL_CATCHUP_MS),
            ),
        );
        const alpha = 1.0 - Math.exp(-dtMs / durationMs);
        const remainingToPredictionM = distanceMetersBetween(current, predictedTarget);
        const dynamicSpeedMps = Math.max(
            USER_MARKER_VISUAL_MIN_SPEED_MPS,
            Math.min(
                USER_MARKER_VISUAL_MAX_SPEED_MPS,
                Math.max(
                    (Number(anim.fixSpeedMps) || 0.0) * USER_MARKER_VISUAL_SPEED_GAIN,
                    Number.isFinite(remainingToPredictionM) ? remainingToPredictionM / (durationMs / 1000.0) : 0.0,
                ),
            ),
        );
        const maxStepM = dynamicSpeedMps * (dtMs / 1000.0);
        const easedTarget = blendLatLngToward(current, predictedTarget, alpha);
        const next = speedLimitedLatLngToward(current, easedTarget, maxStepM);
        const remainingDistanceM = distanceMetersBetween(next, anim.target);
        if (!Array.isArray(next) || !Number.isFinite(remainingDistanceM)) {
            setUserMarkerVisualLatLng(anim.target);
            userMarkerAnimation = null;
            userMarkerAnimationFrame = null;
            return;
        }
        if (fixAgeMs > staleAtMs && remainingDistanceM <= USER_MARKER_TARGET_SETTLE_DISTANCE_M) {
            setUserMarkerVisualLatLng(anim.target);
            userMarkerAnimation = null;
            userMarkerAnimationFrame = null;
            return;
        }
        setUserMarkerVisualLatLng(next, {
            followTarget: next, holdCenter: followUserEnabled,
        });
        userMarkerAnimationFrame = requestAnimationFrame(step);
    });
    userMarkerAnimationFrame = requestAnimationFrame(step);
}

function fusedHeadingTarget() {
    const hasNative = Number.isFinite(nativeHeadingDeg);
    const hasDevice = Number.isFinite(deviceHeadingDeg);
    if (hasNative) return normalizeAngle(nativeHeadingDeg);
    if (hasDevice) return normalizeAngle(deviceHeadingDeg);
    return null;
}

function hasUsableUserHeading() {
    return Number.isFinite(fusedHeadingTarget()) || Number.isFinite(userHeadingDeg);
}

function currentUserUpBearingTarget() {
    if (Number.isFinite(userHeadingDisplayDeg)) return normalizeAngle(userHeadingDisplayDeg);
    if (Number.isFinite(userHeadingDeg)) return normalizeAngle(userHeadingDeg);
    const fused = fusedHeadingTarget();
    return Number.isFinite(fused) ? normalizeAngle(fused) : null;
}

function applyKnownUserUpBearingNow() {
    const target = currentUserUpBearingTarget();
    if (!Number.isFinite(target)) return false;
    if (!Number.isFinite(userHeadingDeg)) {
        userHeadingDeg = target;
    }
    if (!Number.isFinite(userHeadingDisplayDeg)) {
        userHeadingDisplayDeg = target;
    }
    if (!Number.isFinite(userHeadingCameraDeg)) {
        userHeadingCameraDeg = target;
    }
    if (!Number.isFinite(userHeadingIndicatorDeg)) {
        userHeadingIndicatorDeg = target;
    }
    mapBearingDeg = target;
    pendingUserUpRealign = false;
    return true;
}

function scheduleHeadingAnimation() {
    if (!mapRuntimeActive) return;
    if (headingAnimationFrame != null) return;
    headingAnimationLastFrameAt = performance.now();
    const step = safeMapCallback("heading animation frame", () => {
        if (!mapRuntimeActive) {
            headingAnimationFrame = null;
            return;
        }
        headingAnimationFrame = null;
        const now = performance.now();
        const rawDtMs = Math.max(1.0, now - (headingAnimationLastFrameAt || now));
        if (rawDtMs < USER_HEADING_VISUAL_SYNC_MIN_MS) {
            headingAnimationFrame = requestAnimationFrame(step);
            return;
        }
        const dtMs = Math.max(1.0, Math.min(80.0, rawDtMs));
        headingAnimationLastFrameAt = now;
        let visualChanged = false;
        let mapChanged = false;

        const arrowTarget = Number.isFinite(userHeadingDegRaw) ? userHeadingDegRaw : fusedHeadingTarget();
        if (Number.isFinite(arrowTarget)) {
            if (!Number.isFinite(userHeadingArrowDeg)) {
                userHeadingArrowDeg = normalizeAngle(arrowTarget);
                visualChanged = true;
            } else {
                const arrowDiff = shortestAngleDiff(userHeadingArrowDeg, arrowTarget);
                if (Math.abs(arrowDiff) >= USER_ORIENTATION_ARROW_DEADZONE_DEG) {
                    const alpha = 1.0 - Math.exp(-dtMs / USER_ORIENTATION_ARROW_CATCHUP_MS);
                    const arrowStep = Math.max(-USER_ORIENTATION_MAX_STEP_DEG * 2.0, Math.min(USER_ORIENTATION_MAX_STEP_DEG * 2.0, arrowDiff * alpha));
                    userHeadingArrowDeg = normalizeAngle(userHeadingArrowDeg + arrowStep);
                    visualChanged = true;
                }
            }
        }

        if (Number.isFinite(arrowTarget)) {
            if (!Number.isFinite(userHeadingDeg)) {
                userHeadingDeg = normalizeAngle(arrowTarget);
            } else {
                const filterDiff = shortestAngleDiff(userHeadingDeg, arrowTarget);
                const absFilterDiff = Math.abs(filterDiff);
                if (absFilterDiff >= USER_ORIENTATION_ARROW_DEADZONE_DEG) {
                    const gain = absFilterDiff >= USER_ORIENTATION_INPUT_DEADZONE_DEG ? (Number.isFinite(nativeHeadingDeg) ? Math.min(0.42, Math.max(0.12, absFilterDiff / 105.0)) : Math.min(0.22, Math.max(0.06, absFilterDiff / 190.0))) : USER_ORIENTATION_SMALL_ERROR_GAIN;
                    const filterStep = Math.max(-USER_ORIENTATION_MAX_STEP_DEG, Math.min(USER_ORIENTATION_MAX_STEP_DEG, filterDiff * gain));
                    userHeadingDeg = normalizeAngle(userHeadingDeg + filterStep);
                }
            }
        }

        if (Number.isFinite(userHeadingDeg)) {
            if (!Number.isFinite(userHeadingDisplayDeg)) {
                userHeadingDisplayDeg = userHeadingDeg;
            } else {
                const displayDiff = shortestAngleDiff(userHeadingDisplayDeg, userHeadingDeg);
                if (Math.abs(displayDiff) >= USER_ORIENTATION_DISPLAY_DEADZONE_DEG) {
                    const alpha = 1.0 - Math.exp(-dtMs / USER_ORIENTATION_DISPLAY_CATCHUP_MS);
                    const displayStep = Math.max(-USER_ORIENTATION_MAX_STEP_DEG, Math.min(USER_ORIENTATION_MAX_STEP_DEG, displayDiff * alpha));
                    userHeadingDisplayDeg = normalizeAngle(userHeadingDisplayDeg + displayStep);
                }
            }
        }

        const indicatorTarget = Number.isFinite(userHeadingArrowDeg) ? userHeadingArrowDeg : (Number.isFinite(userHeadingDisplayDeg) ? userHeadingDisplayDeg : userHeadingDeg);
        if (Number.isFinite(indicatorTarget)) {
            if (followUserEnabled && orientationMode === "user") {
                if (!Number.isFinite(userHeadingIndicatorDeg) || Math.abs(shortestAngleDiff(userHeadingIndicatorDeg, indicatorTarget)) >= USER_ORIENTATION_ARROW_DEADZONE_DEG) {
                    userHeadingIndicatorDeg = indicatorTarget;
                    visualChanged = true;
                }
            } else if (!Number.isFinite(userHeadingIndicatorDeg)) {
                userHeadingIndicatorDeg = indicatorTarget;
                visualChanged = true;
            } else {
                const indicatorDiff = shortestAngleDiff(userHeadingIndicatorDeg, indicatorTarget);
                if (Math.abs(indicatorDiff) >= USER_ORIENTATION_INDICATOR_DEADZONE_DEG) {
                    const alpha = 1.0 - Math.exp(-dtMs / USER_ORIENTATION_INDICATOR_CATCHUP_MS);
                    const indicatorStep = Math.max(-USER_ORIENTATION_MAX_STEP_DEG, Math.min(USER_ORIENTATION_MAX_STEP_DEG, indicatorDiff * alpha));
                    userHeadingIndicatorDeg = normalizeAngle(userHeadingIndicatorDeg + indicatorStep);
                    visualChanged = true;
                }
            }
        }

        if (followUserEnabled && orientationMode === "user" && Number.isFinite(userHeadingDisplayDeg) && !isOrientationModeAnimationActive()) {
            const nextBearing = normalizeAngle(userHeadingDisplayDeg);
            if (!Number.isFinite(userHeadingCameraDeg)) {
                const currentBearing = groundMap ? normalizeAngle(groundMap.getBearing()) : (Number.isFinite(mapBearingDeg) ? normalizeAngle(mapBearingDeg) : nextBearing);
                userHeadingCameraDeg = currentBearing;
            }
            const cameraDiff = shortestAngleDiff(userHeadingCameraDeg, nextBearing);
            if (pendingUserUpRealign || Math.abs(cameraDiff) >= USER_ORIENTATION_CAMERA_SETTLE_DEG) {
                const alpha = 1.0 - Math.exp(-dtMs / USER_ORIENTATION_CAMERA_CATCHUP_MS);
                const cameraStep = Math.max(-USER_ORIENTATION_MAX_STEP_DEG, Math.min(USER_ORIENTATION_MAX_STEP_DEG, cameraDiff * alpha));
                userHeadingCameraDeg = normalizeAngle(userHeadingCameraDeg + cameraStep);
                mapBearingDeg = userHeadingCameraDeg;
                pendingUserUpRealign = false;
                mapChanged = true;
            }
        }

        if (mapChanged) {
            if (!isOrientationModeAnimationActive()) {
                applyMapOrientation();
            }
        } else if (visualChanged) {
            updateUserMarkerRotationThrottled();
        }

        const displaySettled = !Number.isFinite(userHeadingDeg) || !Number.isFinite(userHeadingDisplayDeg) || Math.abs(shortestAngleDiff(userHeadingDisplayDeg, userHeadingDeg)) < USER_ORIENTATION_DISPLAY_DEADZONE_DEG;
        const arrowSettled = !Number.isFinite(arrowTarget) || !Number.isFinite(userHeadingArrowDeg) || Math.abs(shortestAngleDiff(userHeadingArrowDeg, arrowTarget)) < USER_ORIENTATION_ARROW_DEADZONE_DEG;
        const filterSettled = !Number.isFinite(arrowTarget) || !Number.isFinite(userHeadingDeg) || Math.abs(shortestAngleDiff(userHeadingDeg, arrowTarget)) < USER_ORIENTATION_ARROW_DEADZONE_DEG;
        const indicatorSettled = !Number.isFinite(indicatorTarget) || !Number.isFinite(userHeadingIndicatorDeg) || Math.abs(shortestAngleDiff(userHeadingIndicatorDeg, indicatorTarget)) < USER_ORIENTATION_INDICATOR_DEADZONE_DEG;
        const bearingSettled = orientationMode !== "user" || !followUserEnabled || !Number.isFinite(userHeadingDisplayDeg) || (Number.isFinite(userHeadingCameraDeg) && Math.abs(shortestAngleDiff(userHeadingCameraDeg, userHeadingDisplayDeg)) < USER_ORIENTATION_CAMERA_SETTLE_DEG);

        if (!(arrowSettled && filterSettled && displaySettled && indicatorSettled && bearingSettled)) {
            headingAnimationFrame = requestAnimationFrame(step);
        }
    });
    headingAnimationFrame = requestAnimationFrame(step);
}

function applyMapOrientation(options = {}) {
    if (!groundMap) return;
    const animate = options && options.animate === true;
    const durationMs = Math.max(0, Number(options && options.durationMs) || ORIENTATION_MODE_ANIMATION_MS);
    const targetBearing = normalizeAngle(mapBearingDeg);
    const currentBearing = normalizeAngle(groundMap.getBearing());
    const cameraDiff = Math.abs(shortestAngleDiff(currentBearing, targetBearing));
    const minCameraDiff = orientationMode === "user" ? 0.005 : 0.05;
    if (cameraDiff > minCameraDiff) {
        markInternalCameraUpdate(animate ? durationMs + 80 : (orientationMode === "user" ? 32 : 250));
        if (animate && typeof groundMap.easeTo === "function") {
            const targetBeforeStop = targetBearing;
            orientationModeAnimationUntilMs = Date.now() + durationMs + 40;
            orientationModeSettleUntilMs = orientationModeAnimationUntilMs + 180;
            try {
                if (typeof groundMap.stop === "function") {
                    groundMap.stop();
                }
            } catch (e) {
            }
            mapBearingDeg = targetBeforeStop;
            groundMap.easeTo({
                bearing: targetBeforeStop, duration: durationMs, easing: (t) => 1 - Math.pow(1 - t, 3), essential: true,
            });
        } else {
            groundMap.jumpTo({bearing: targetBearing});
        }
    }
    updateUserMarkerRotation();
    if (animate) {
        syncWindowMapControlState();
        persistMapStateSoon();
    } else {
        rememberMapView();
    }
}

function applyFusedHeading() {
    const target = fusedHeadingTarget();
    if (!Number.isFinite(target)) return;

    userHeadingDegRaw = target;

    if (!Number.isFinite(userHeadingDeg)) {
        userHeadingDeg = target;
    } else {
        const diff = shortestAngleDiff(userHeadingDeg, target);
        const absDiff = Math.abs(diff);
        if (absDiff >= USER_ORIENTATION_ARROW_DEADZONE_DEG) {
            const gain = absDiff >= USER_ORIENTATION_INPUT_DEADZONE_DEG ? (Number.isFinite(nativeHeadingDeg) ? Math.min(0.42, Math.max(0.12, absDiff / 105.0)) : Math.min(0.22, Math.max(0.06, absDiff / 190.0))) : USER_ORIENTATION_SMALL_ERROR_GAIN;
            const step = Math.max(-USER_ORIENTATION_MAX_STEP_DEG, Math.min(USER_ORIENTATION_MAX_STEP_DEG, diff * gain));
            userHeadingDeg = normalizeAngle(userHeadingDeg + step);
        }
    }

    if (!Number.isFinite(userHeadingDisplayDeg)) {
        userHeadingDisplayDeg = userHeadingDeg;
    }

    if (followUserEnabled && orientationMode === "user") {
        userHeadingIndicatorDeg = userHeadingDisplayDeg;
    } else if (!Number.isFinite(userHeadingIndicatorDeg)) {
        userHeadingIndicatorDeg = userHeadingDisplayDeg;
    }

    scheduleHeadingAnimation();
}

function setGroundMapUserHeading(deg) {
    if (!Number.isFinite(deg)) return;
    nativeHeadingDeg = normalizeAngle(deg);
    applyFusedHeading();
}

function stopBrowserHeadingSyncLoop() {
    if (browserHeadingSyncTimer == null) return;
    try {
        clearTimeout(browserHeadingSyncTimer);
    } catch (e) {
    }
    browserHeadingSyncTimer = null;
}

function scheduleBrowserHeadingSyncLoop() {
    if (!mapRuntimeActive || !Number.isFinite(deviceHeadingDeg)) return;
    applyFusedHeading();
}

function handleOrientation(event) {
    let heading = null;
    if (typeof event.webkitCompassHeading === "number") {
        heading = normalizeAngle(event.webkitCompassHeading);
    } else if (event.absolute === true && typeof event.alpha === "number") {
        heading = normalizeAngle(event.alpha);
    } else if (typeof event.alpha === "number") {
        heading = normalizeAngle(360 - event.alpha);
    }
    if (heading == null) return;
    deviceHeadingDeg = heading;
    applyFusedHeading();
}

function initCompassOnce() {
    if (compassInitialized) return;
    if (window.__gs26_disable_compass === true) return;
    if (!window.DeviceOrientationEvent) return;

    const Dev = DeviceOrientationEvent;
    if (typeof Dev.requestPermission === "function") {
        const key = "gs26_compass_permission_v1";
        let saved = "";
        try {
            saved = window.localStorage ? (window.localStorage.getItem(key) || "") : "";
        } catch (e) {
        }

        if (saved === "granted") {
            compassInitialized = true;
            window.addEventListener("deviceorientation", safeMapCallback("device orientation", handleOrientation));
            return;
        }
        if (saved === "denied") return;
        if (window.__gs26_compass_permission_request_allowed !== true) return;

        compassInitialized = true;
        Dev.requestPermission()
            .then((value) => {
                try {
                    if (window.localStorage) window.localStorage.setItem(key, value || "denied");
                } catch (e) {
                }
                if (value === "granted") {
                    window.addEventListener("deviceorientation", safeMapCallback("device orientation", handleOrientation));
                }
            })
            .catch(() => {
                try {
                    if (window.localStorage) window.localStorage.setItem(key, "denied");
                } catch (e) {
                }
            });
    } else {
        compassInitialized = true;
        window.addEventListener("deviceorientation", safeMapCallback("device orientation", handleOrientation));
    }
}

function applyPendingCenterIfPossible() {
    if (!groundMap) return;
    try {
        const lat = Number(window.__gs26_pending_center_lat);
        const lon = Number(window.__gs26_pending_center_lon);
        if (!Number.isFinite(lat) || !Number.isFinite(lon)) return;
        window.__gs26_pending_center_lat = NaN;
        window.__gs26_pending_center_lon = NaN;
        markInternalCameraUpdate(250);
        groundMap.jumpTo({center: [lon, lat], bearing: mapBearingDeg});
        rememberMapView();
    } catch (e) {
    }
}

function applyFollowUserIfPossible() {
    if (!groundMap || !followUserEnabled) return;
    if (Date.now() < suppressFollowCameraUntilMs) return;
    const visualTarget = currentUserAnchorLatLng();
    if (!Array.isArray(visualTarget)) return;
    scheduleFollowCameraUpdate(visualTarget);
}

function unlockMapInteraction(options) {
    const force = !!(options && options.force);
    const dropFollow = options && Object.prototype.hasOwnProperty.call(options, "dropFollow") ? !!options.dropFollow : true;
    const dropOrientation = !!(options && options.dropOrientation);
    let changed = false;
    if (dropFollow && followUserEnabled) {
        followUserEnabled = false;
        followEnableGuardUntilMs = 0;
        followCameraCenterLocked = false;
        changed = true;
    }
    if (dropOrientation && (force || orientationMode !== "manual")) {
        orientationMode = "manual";
        pendingUserUpRealign = false;
        changed = true;
    }
    if (!changed) return;

    suppressFollowDisableUntilMs = 0;
    syncWindowMapControlState();
    persistMapState();
    try {
        if (!followUserEnabled) {
            window.dispatchEvent(new CustomEvent("gs26-follow-user-changed", {
                detail: {enabled: false},
            }));
        }
    } catch (e) {
    }
    updateCenterControlAppearance();
}

function disableFollowUserFromMapInteraction() {
    unlockMapInteraction({force: false, dropFollow: true, dropOrientation: true});
}

function syncRequestedMapControlState() {
    try {
        const requested = window.__gs26_follow_user_enabled;
        if (requested != null) {
            const enabled = String(requested) === "true";
            const guard = Number(window.__gs26_follow_user_enable_guard_until || 0);
            followUserEnabled = enabled || (Number.isFinite(guard) && guard > Date.now());
        }

        const requestedMode = String(window.__gs26_map_orientation_mode || "");
        if (requestedMode === "user" || requestedMode === "north" || requestedMode === "manual") {
            orientationMode = requestedMode;
        }

        const requestedBearing = Number(window.__gs26_map_bearing_deg);
        if (Number.isFinite(requestedBearing)) {
            mapBearingDeg = normalizeAngle(requestedBearing);
        }
    } catch (e) {
    }
    updateCenterControlAppearance();
}

function setGroundMapOrientationMode(mode) {
    cancelSmoothWheelRotation();
    const previousMode = orientationMode;
    orientationMode = mode === "user" ? "user" : (mode === "manual" ? "manual" : "north");
    pendingUserUpRealign = orientationMode === "user";
    if (orientationMode === "north") {
        mapBearingDeg = 0;
        pendingUserUpRealign = false;
    } else if (orientationMode === "user" && followUserEnabled) {
        const headingTarget = fusedHeadingTarget();
        if (Number.isFinite(headingTarget)) {
            userHeadingDegRaw = headingTarget;
        }
        applyKnownUserUpBearingNow();
    }
    syncWindowMapControlState();
    persistMapState();
    applyMapOrientation({
        animate: previousMode !== orientationMode || orientationMode === "north",
        durationMs: ORIENTATION_MODE_ANIMATION_MS,
    });
    scheduleHeadingAnimation();
    updateCenterControlAppearance();
}

function enterManualOrientationMode() {
    if (orientationMode !== "manual") {
        orientationMode = "manual";
        pendingUserUpRealign = false;
        syncWindowMapControlState();
    }
    updateCenterControlAppearance();
}

function wheelDeltaPixels(event, value) {
    const delta = Number(value);
    if (!Number.isFinite(delta)) return 0;
    if (event && event.deltaMode === 1) return delta * 16;
    if (event && event.deltaMode === 2) return delta * 120;
    return delta;
}

function wheelRotationDeltaDeg(event) {
    if (!event) return 0;
    const deltaX = wheelDeltaPixels(event, event.deltaX);
    const deltaY = wheelDeltaPixels(event, event.deltaY);
    if (event.shiftKey && Math.abs(deltaY) >= 1) {
        return deltaY * WHEEL_ROTATE_DEG_PER_PIXEL;
    }
    if (horizontalWheelDominates(deltaX, deltaY)) {
        return deltaX * WHEEL_ROTATE_DEG_PER_PIXEL;
    }
    return 0;
}

function wheelGestureIntent(event) {
    if (!event) return null;
    const now = Date.now();
    if (wheelGestureMode && now - wheelGestureLastAtMs <= WHEEL_GESTURE_LOCK_MS) {
        wheelGestureLastAtMs = now;
        return wheelGestureMode;
    }

    const deltaX = wheelDeltaPixels(event, event.deltaX);
    const deltaY = wheelDeltaPixels(event, event.deltaY);
    let nextMode = null;
    if (event.shiftKey && Math.abs(deltaY) >= 1) {
        nextMode = "rotate";
    } else if (verticalWheelDominates(deltaX, deltaY) || wheelZoomWouldExceedLimit(deltaY)) {
        nextMode = "zoom";
    } else if (horizontalWheelDominates(deltaX, deltaY)) {
        nextMode = "rotate";
    }

    wheelGestureMode = nextMode;
    wheelGestureLastAtMs = nextMode ? now : 0;
    return nextMode;
}

function horizontalWheelDominates(deltaX, deltaY) {
    const absX = Math.abs(deltaX);
    const absY = Math.abs(deltaY);
    return absX >= 1 && absX >= Math.max(1, absY * WHEEL_ROTATE_AXIS_DOMINANCE);
}

function verticalWheelDominates(deltaX, deltaY) {
    const absX = Math.abs(deltaX);
    const absY = Math.abs(deltaY);
    return absY >= 1 && absY > absX;
}

function wheelZoomWouldExceedLimit(deltaY) {
    if (!groundMap || !Number.isFinite(deltaY) || Math.abs(deltaY) < 1) return false;
    const zoom = groundMap.getZoom();
    if (!Number.isFinite(zoom)) return false;
    if (deltaY < 0 && Number.isFinite(currentMaxZoom)) {
        return zoom >= currentMaxZoom - WHEEL_ZOOM_LIMIT_EPSILON;
    }
    if (deltaY > 0) {
        return zoom <= effectiveMinZoom() + WHEEL_ZOOM_LIMIT_EPSILON;
    }
    return false;
}

function cancelSmoothWheelRotation() {
    if (wheelRotateFrame != null) {
        cancelAnimationFrame(wheelRotateFrame);
        wheelRotateFrame = null;
    }
    wheelRotateTargetBearing = null;
}

function stepSmoothWheelRotation() {
    try {
        wheelRotateFrame = null;
        if (!groundMap || !Number.isFinite(wheelRotateTargetBearing)) {
            cancelSmoothWheelRotation();
            return;
        }

        const currentBearing = normalizeAngle(groundMap.getBearing());
        const diff = shortestAngleDiff(currentBearing, wheelRotateTargetBearing);
        const settled = Math.abs(diff) <= WHEEL_ROTATE_SETTLE_DEG;
        const nextBearing = settled ? normalizeAngle(wheelRotateTargetBearing) : normalizeAngle(currentBearing + diff * WHEEL_ROTATE_EASE);

        markInternalCameraUpdate(80);
        mapBearingDeg = nextBearing;
        try {
            groundMap.jumpTo({bearing: nextBearing});
        } catch (e) {
            cancelSmoothWheelRotation();
            return;
        }
        syncWindowMapControlState();
        updateUserMarkerRotation();
        rememberMapView();
        updateCenterControlAppearance();

        if (settled) {
            wheelRotateTargetBearing = null;
            persistMapStateSoon();
            return;
        }

        wheelRotateFrame = requestAnimationFrame(stepSmoothWheelRotation);
    } catch (error) {
        reportMapRuntimeError("wheel rotation frame", error);
        cancelSmoothWheelRotation();
    }
}

function rotateMapFromWheel(deltaDeg) {
    const delta = Number(deltaDeg);
    if (!groundMap || !Number.isFinite(delta)) return;
    const baseBearing = Number.isFinite(wheelRotateTargetBearing) ? wheelRotateTargetBearing : normalizeAngle(groundMap.getBearing());
    wheelRotateTargetBearing = normalizeAngle(baseBearing + delta);
    if (wheelRotateFrame == null) {
        wheelRotateFrame = requestAnimationFrame(stepSmoothWheelRotation);
    }
}

function adjustGroundMapBearing(deltaDeg) {
    const delta = Number(deltaDeg);
    if (!Number.isFinite(delta)) return;
    cancelSmoothWheelRotation();
    orientationMode = "manual";
    pendingUserUpRealign = false;
    mapBearingDeg = normalizeAngle(mapBearingDeg + delta);
    syncWindowMapControlState();
    persistMapState();
    applyMapOrientation();
}

function setGroundMapBearing(deg) {
    if (!Number.isFinite(deg)) return;
    cancelSmoothWheelRotation();
    orientationMode = "manual";
    pendingUserUpRealign = false;
    mapBearingDeg = normalizeAngle(deg);
    syncWindowMapControlState();
    persistMapState();
    applyMapOrientation();
}

function setGroundMapFollowUser(enabled) {
    followUserEnabled = enabled === true;
    if (!followUserEnabled) {
        pendingUserUpRealign = false;
        followCameraCenterLocked = false;
    }
    followEnableGuardUntilMs = followUserEnabled ? Date.now() + 5000 : 0;
    syncWindowMapControlState();
    try {
        window.dispatchEvent(new CustomEvent("gs26-follow-user-changed", {
            detail: {enabled: followUserEnabled},
        }));
    } catch (e) {
    }
    if (followUserEnabled && orientationMode === "user") {
        applyKnownUserUpBearingNow();
    }
    if (followUserEnabled) {
        applyFollowUserIfPossible();
    }
    persistMapState();
    applyMapOrientation();
    updateCenterControlAppearance();
}

function centerOnUserNow() {
    if (!groundMap) return false;
    const visualTarget = currentUserAnchorLatLng();
    if (!Array.isArray(visualTarget)) return false;
    snapFollowCameraTo(visualTarget);
    return true;
}

function activateLocateControl() {
    if (!followUserEnabled) {
        setGroundMapFollowUser(true);
        centerOnUserNow();
        return;
    }

    if (orientationMode !== "user" && hasUsableUserHeading()) {
        setGroundMapOrientationMode("user");
        centerOnUserNow();
        return;
    }

    setGroundMapFollowUser(false);
    enterManualOrientationMode();
    updateCenterControlAppearance();
}

function trackedAssetTitle() {
    return window.__gs26_tracked_asset_title || trackedAssetLabel || "Tracked Asset";
}

function isGroundMapVisibleForPrefetch() {
    if (!groundMap || typeof document === "undefined") return false;
    if (document.visibilityState && document.visibilityState !== "visible") return false;
    try {
        const container = groundMap.getContainer ? groundMap.getContainer() : null;
        if (!container) return false;
        return (container.clientWidth || 0) > 0 && (container.clientHeight || 0) > 0;
    } catch (e) {
        return false;
    }
}

// Set by the app while a local station (demo, replay bundle) is selected:
// tiles come from it ("z/x/y" -> bytes) and nothing is fetched or cached.
function localStationTiles() {
    return window.__gs26LocalTiles instanceof Map ? window.__gs26LocalTiles : null;
}

function shouldRunBrowserMapPrefetch() {
    return !localStationTiles();
}

function shouldRunHighResBrowserMapPrefetch() {
    return !localStationTiles();
}

function highResPrefetchConcurrencyLimit() {
    if (isBrowserHostedMapRuntime()) return HIGH_RES_PREFETCH_CONCURRENCY_WEB;
    if (isDesktopNativeMapRuntime()) return HIGH_RES_PREFETCH_CONCURRENCY_NATIVE_DESKTOP;
    return HIGH_RES_PREFETCH_CONCURRENCY;
}

function trackingPrefetchIntervalMs() {
    return isBrowserHostedMapRuntime() ? TRACKING_PREFETCH_INTERVAL_MS_WEB : TRACKING_PREFETCH_INTERVAL_MS;
}

function trackingPrefetchDelayMs() {
    return isBrowserHostedMapRuntime() ? TRACKING_PREFETCH_DELAY_MS_WEB : TRACKING_PREFETCH_DELAY_MS;
}

function trackingPrefetchConcurrencyLimit() {
    return (isBrowserHostedMapRuntime() || isDesktopNativeMapRuntime()) ? TRACKING_PREFETCH_CONCURRENCY_WEB : TRACKING_PREFETCH_CONCURRENCY;
}

function highResPrefetchIdleDelayMs() {
    if (isBrowserHostedMapRuntime()) return HIGH_RES_PREFETCH_IDLE_DELAY_MS_WEB;
    if (isDesktopNativeMapRuntime()) return HIGH_RES_PREFETCH_IDLE_DELAY_MS_NATIVE_DESKTOP;
    return HIGH_RES_PREFETCH_IDLE_DELAY_MS;
}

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
            id: ROCKET_LAYER_ID,
            type: "symbol",
            source: OVERLAY_SOURCE_ID,
            filter: ["all", ["==", ["geometry-type"], "Point"], ["==", ["get", "role"], OVERLAY_ROLE_ROCKET]],
            layout: {
                "icon-image": ROCKET_ICON_IMAGE_ID,
                "icon-size": 0.8,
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

function installCustomGestureHooks() {
    if (!groundMap) return;
    const canvas = groundMap.getCanvasContainer ? groundMap.getCanvasContainer() : groundMap.getCanvas();
    if (!canvas || canvas.__gs26_custom_gestures_installed) return;

    const controller = new AbortController();
    const signal = controller.signal;
    const state = {
        shiftRotateActive: false,
        shiftRotateStartX: 0,
        shiftRotateStartBearing: 0,
        dragPanWasEnabled: false,
        touchGesture: null,
        touchRotateLatched: false,
        touchCarryId: null,
    };

    const stopShiftRotate = () => {
        if (!state.shiftRotateActive) return;
        state.shiftRotateActive = false;
        if (state.dragPanWasEnabled && groundMap && groundMap.dragPan && !groundMap.dragPan.isEnabled()) {
            groundMap.dragPan.enable();
        }
        state.dragPanWasEnabled = false;
    };

    canvas.__gs26_custom_gestures_installed = true;
    canvas.__gs26_custom_gestures_controller = controller;

    const rotateFromWheel = (event) => {
        if (!groundMap || event.__gs26WheelRotateHandled) return;
        const intent = wheelGestureIntent(event);
        if (intent === "zoom") {
            return;
        }
        if (intent !== "rotate") {
            return;
        }
        const deltaDeg = wheelRotationDeltaDeg(event);
        event.__gs26WheelRotateHandled = true;
        event.preventDefault();
        event.stopPropagation();
        if (typeof event.stopImmediatePropagation === "function") {
            event.stopImmediatePropagation();
        }
        if (!Number.isFinite(deltaDeg) || Math.abs(deltaDeg) < 0.01) return;
        suppressHighResPrefetch(1200);
        unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
        enterManualOrientationMode();
        rotateMapFromWheel(deltaDeg);
        persistMapStateSoon();
        updateCenterControlAppearance();
    };

    const zoomFollowFromWheel = (event) => {
        if (!groundMap || event.__gs26WheelRotateHandled) return;
        const intent = wheelGestureIntent(event);
        if (intent !== "zoom" || !followUserEnabled) return;
        const deltaY = wheelDeltaPixels(event, event.deltaY);
        if (!applyFollowWheelZoom(deltaY)) return;
        event.preventDefault();
        event.stopPropagation();
        if (typeof event.stopImmediatePropagation === "function") {
            event.stopImmediatePropagation();
        }
    };

    canvas.addEventListener("wheel", safeMapCallback("map wheel rotate", rotateFromWheel), {
        capture: true, passive: false, signal
    });
    canvas.addEventListener("wheel", safeMapCallback("map wheel follow zoom", zoomFollowFromWheel), {
        capture: true, passive: false, signal
    });
    try {
        const mapCanvas = groundMap.getCanvas ? groundMap.getCanvas() : null;
        if (mapCanvas && mapCanvas !== canvas) {
            mapCanvas.addEventListener("wheel", safeMapCallback("map canvas wheel rotate", rotateFromWheel), {
                capture: true, passive: false, signal
            });
            mapCanvas.addEventListener("wheel", safeMapCallback("map canvas wheel follow zoom", zoomFollowFromWheel), {
                capture: true, passive: false, signal
            });
        }
    } catch (e) {
    }

    canvas.addEventListener("mousedown", safeMapCallback("map mousedown", (event) => {
        if (!groundMap || event.button !== 0) return;
        cancelSmoothWheelRotation();
        if (!event.shiftKey) {
            unlockMapInteraction({force: true, dropFollow: true, dropOrientation: false});
            return;
        }
        event.preventDefault();
        unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
        enterManualOrientationMode();
        state.shiftRotateActive = true;
        state.shiftRotateStartX = event.clientX;
        state.shiftRotateStartBearing = mapBearingDeg;
        state.dragPanWasEnabled = !!(groundMap.dragPan && groundMap.dragPan.isEnabled());
        if (state.dragPanWasEnabled) {
            groundMap.dragPan.disable();
        }
    }), {signal});

    window.addEventListener("mousemove", safeMapCallback("map mousemove", (event) => {
        if (!state.shiftRotateActive || !groundMap) return;
        const dx = event.clientX - state.shiftRotateStartX;
        mapBearingDeg = normalizeAngle(state.shiftRotateStartBearing + dx * 0.45);
        applyMapOrientation();
    }), {signal});

    window.addEventListener("mouseup", safeMapCallback("map mouseup", () => {
        stopShiftRotate();
    }), {signal});

    canvas.addEventListener("touchstart", safeMapCallback("map touchstart", (event) => {
        if (!groundMap) return;
        if (event.touches.length === 1) {
            unlockMapInteraction({force: true, dropFollow: true, dropOrientation: false});
            state.touchGesture = null;
            state.touchCarryId = event.touches[0] ? event.touches[0].identifier : null;
            return;
        }
        if (event.touches.length !== 2) {
            state.touchGesture = null;
            if (event.touches.length === 0) {
                state.touchRotateLatched = false;
                state.touchCarryId = null;
            }
            return;
        }
        event.preventDefault();
        const carryId = state.touchCarryId;
        const continueLatchedRotation = state.touchRotateLatched && carryId != null && Array.from(event.touches).some((touch) => touch.identifier === carryId);
        state.touchGesture = {
            startAngle: touchAngle(event.touches),
            startDistance: Math.max(1, touchDistance(event.touches)),
            startMidpoint: touchMidpoint(event.touches),
            startCenter: groundMap.getCenter(),
            startZoom: groundMap.getZoom(),
            startBearing: mapBearingDeg,
            rotationUnlocked: continueLatchedRotation,
        };
    }), {passive: false, signal});

    canvas.addEventListener("touchmove", safeMapCallback("map touchmove", (event) => {
        if (!groundMap || !state.touchGesture || event.touches.length !== 2) return;
        event.preventDefault();

        const currentMidpoint = touchMidpoint(event.touches);
        const midpointDx = currentMidpoint.x - state.touchGesture.startMidpoint.x;
        const midpointDy = currentMidpoint.y - state.touchGesture.startMidpoint.y;
        const startCenterPoint = groundMap.project(state.touchGesture.startCenter);
        let nextCenter = groundMap.unproject([startCenterPoint.x - midpointDx, startCenterPoint.y - midpointDy,]);

        const currentDistance = Math.max(1, touchDistance(event.touches));
        const distanceScale = Math.max(0.25, Math.min(4.0, currentDistance / state.touchGesture.startDistance));
        const nextZoom = Math.min(currentMaxZoom, Math.max(effectiveMinZoom(), state.touchGesture.startZoom + Math.log2(distanceScale)));

        const currentAngle = touchAngle(event.touches);
        const angleDelta = shortestAngleDiff(state.touchGesture.startAngle, currentAngle);
        let nextBearing = normalizeAngle(groundMap.getBearing());
        let bearingChanged = false;
        if (!state.touchGesture.rotationUnlocked && Math.abs(angleDelta) >= TWO_TOUCH_ROTATE_THRESHOLD_DEG) {
            state.touchGesture.rotationUnlocked = true;
            state.touchRotateLatched = true;
        }
        if (state.touchGesture.rotationUnlocked) {
            unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
            enterManualOrientationMode();
            nextBearing = normalizeAngle(state.touchGesture.startBearing - angleDelta);
            bearingChanged = true;
        } else if (followUserEnabled) {
            const followCenter = currentFollowUserZoomCenter();
            if (followCenter) {
                nextCenter = {lng: followCenter[0], lat: followCenter[1]};
                cancelFollowCameraAnimation();
            }
        }

        if (bearingChanged) {
            mapBearingDeg = nextBearing;
        }
        markInternalCameraUpdate(16);
        groundMap.jumpTo({
            center: [nextCenter.lng, nextCenter.lat], zoom: nextZoom, bearing: nextBearing,
        });
        updateUserMarkerRotation();
        rememberMapView();
        updateCenterControlAppearance();
    }), {passive: false, signal});

    const clearTouchGesture = (event) => {
        state.touchGesture = null;
        const touches = event && event.touches ? event.touches : [];
        if (touches.length === 0) {
            state.touchRotateLatched = false;
            state.touchCarryId = null;
            return;
        }
        if (touches.length === 1) {
            state.touchCarryId = touches[0].identifier;
            return;
        }
        state.touchCarryId = null;
    };
    canvas.addEventListener("touchend", safeMapCallback("map touchend", clearTouchGesture), {signal});
    canvas.addEventListener("touchcancel", safeMapCallback("map touchcancel", clearTouchGesture), {signal});

}

function installMapHooks() {
    if (!groundMap) return;
    const onMap = (eventName, label, fn) => {
        groundMap.on(eventName, safeMapCallback(label, fn));
    };

    onMap("error", "map error", (event) => {
        reportMapRuntimeError("maplibre error", event && (event.error || event.message || event));
    });

    onMap("load", "map load", () => {
        pushMapTrace("map:event:load");
        logMapInitTiming("load");
        ensureMapMarkerImages();
        mapReady = true;
        restorePendingZoomIfPossible();
        updateZoomControlAppearance();
        syncOverlaySourcesNow();
        mapOverlaySyncedKey = "";
        syncMapOverlaysNow();
        updateGraticule();
        maybeAutoCenterOnUser();
        setTimeout(safeMapCallback("map load deferred prefetch", () => {
            scheduleTrackingTilePrefetch();
            scheduleHighResTilePrefetch();
            scheduleTileZoomDiscovery();
        }), STARTUP_CACHE_BYPASS_MS);
        stopMapMainThreadWatchdog("map-load");
    });

    onMap("movestart", "map movestart", (event) => {
        // Only a gesture carries the original DOM event; camera moves the
        // map makes itself do not.
        if (event && event.originalEvent) mapMovedByViewer = true;
    });
    onMap("moveend", "map moveend", () => {
        updateGraticule();
        rememberMapView();
        persistMapStateSoon();
        scheduleTileZoomDiscovery();
        updateZoomControlAppearance();
    });
    onMap("move", "map move", () => {
        scheduleTrackingTilePrefetch();
    });
    onMap("zoomend", "map zoomend", () => {
        try {
            const zoom = groundMap && typeof groundMap.getZoom === "function" ? groundMap.getZoom() : NaN;
            if (!Number.isFinite(zoomButtonTargetZoom) || (Number.isFinite(zoom) && Math.abs(zoom - zoomButtonTargetZoom) <= WHEEL_ZOOM_LIMIT_EPSILON)) {
                zoomButtonTargetZoom = null;
            }
        } catch (e) {
            zoomButtonTargetZoom = null;
        }
        suppressFollowCameraUntilMs = 0;
        suppressHighResPrefetch(300);
        try {
            const zoom = groundMap && typeof groundMap.getZoom === "function" ? groundMap.getZoom() : NaN;
            if (promoteNativeZoomForDisplayZoom(zoom, currentTilesUrl) && groundMap && typeof groundMap.setMaxZoom === "function") {
                groundMap.setMaxZoom(currentMaxZoom);
            }
        } catch (e) {
        }
        rememberMapView();
        persistMapStateSoon();
        scheduleTrackingTilePrefetch();
        if (followUserEnabled) {
            applyFollowUserIfPossible();
        }
        updateZoomControlAppearance();
    });
    onMap("zoom", "map zoom", () => {
        if (isFollowZoomHolding()) {
            recenterFollowUserDuringZoom();
        }
        updateZoomControlAppearance();
    });
    onMap("rotateend", "map rotateend", () => {
        if (isInternalCameraUpdate() && orientationMode === "north") {
            mapBearingDeg = 0;
        } else if (isInternalCameraUpdate() && orientationMode === "user") {
            userHeadingCameraDeg = normalizeAngle(groundMap.getBearing());
            mapBearingDeg = userHeadingCameraDeg;
        } else {
            mapBearingDeg = normalizeAngle(groundMap.getBearing());
        }
        if (isInternalCameraUpdate()) {
            orientationModeAnimationUntilMs = 0;
            orientationModeSettleUntilMs = Math.max(orientationModeSettleUntilMs, Date.now() + 180);
        }
        if (!isInternalCameraUpdate() && Date.now() >= suppressManualOrientationDropUntilMs && orientationMode !== "manual") {
            orientationMode = "manual";
            pendingUserUpRealign = false;
        }
        syncWindowMapControlState();
        updateUserMarkerRotation();
        rememberMapView();
        persistMapStateSoon();
        updateCenterControlAppearance();
    });
    onMap("rotate", "map rotate", () => {
        if (!groundMap || isInternalCameraUpdate()) return;
        if (Date.now() >= suppressManualOrientationDropUntilMs && orientationMode !== "manual") {
            orientationMode = "manual";
            pendingUserUpRealign = false;
        }
        mapBearingDeg = normalizeAngle(groundMap.getBearing());
        syncWindowMapControlState();
        updateUserMarkerRotation();
        updateCenterControlAppearance();
    });

    onMap("drag", "map drag", () => {
        updateUserMarkerRotation();
    });

    onMap("dragstart", "map dragstart", () => {
        cancelSmoothWheelRotation();
        suppressHighResPrefetch(300);
        unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
    });
    onMap("zoomstart", "map zoomstart", () => {
        cancelSmoothWheelRotation();
        suppressHighResPrefetch(300);
        if (followUserEnabled && currentFollowUserZoomCenter()) {
            beginFollowZoomHold(900);
        }
        suppressFollowCameraUntilMs = Date.now() + 1000;
        suppressManualOrientationDropUntilMs = Date.now() + 1500;
        unlockMapInteraction({force: true, dropFollow: false, dropOrientation: false});
    });
    onMap("rotatestart", "map rotatestart", () => {
        if (!isInternalCameraUpdate()) {
            cancelSmoothWheelRotation();
        }
        suppressHighResPrefetch(300);
        if (isInternalCameraUpdate()) return;
        suppressFollowCameraUntilMs = Date.now() + 1500;
        unlockMapInteraction({force: true, dropFollow: true, dropOrientation: true});
    });
    for (const eventName of ["pitchstart"]) {
        onMap(eventName, `map ${eventName}`, disableFollowUserFromMapInteraction);
    }

    try {
        const canvas = groundMap.getCanvas();
        if (canvas && !canvas.__gs26_follow_disable_hooks) {
            canvas.__gs26_follow_disable_hooks = true;
            canvas.addEventListener("wheel", safeMapCallback("map wheel unlock", () => {
                unlockMapInteraction({force: true, dropFollow: false, dropOrientation: false});
            }), {passive: true});
        }
    } catch (e) {
    }
}

function resetMapObjects(options = {}) {
    const clearTileRuntimeCache = !!(options && options.clearTileRuntimeCache);
    const preservedUserVisual = currentUserMarkerVisualLatLng();
    cancelSmoothWheelRotation();
    cancelZoomButtonAnimation();
    zoomButtonTargetZoom = null;
    cancelFollowZoomAnimation();
    followZoomHoldUntilMs = 0;
    cancelUserMarkerAnimation();
    if (groundMap) {
        try {
            const canvas = groundMap.getCanvasContainer ? groundMap.getCanvasContainer() : null;
            if (canvas && canvas.__gs26_custom_gestures_controller) {
                canvas.__gs26_custom_gestures_controller.abort();
                delete canvas.__gs26_custom_gestures_controller;
                delete canvas.__gs26_custom_gestures_installed;
            }
        } catch (e) {
        }
    }
    if (tileZoomDiscoveryTimer) {
        clearTimeout(tileZoomDiscoveryTimer);
        tileZoomDiscoveryTimer = null;
    }
    if (missingTileRefreshTimer != null) {
        clearTimeout(missingTileRefreshTimer);
        missingTileRefreshTimer = null;
    }
    if (mapFirstPaintTimer != null) {
        clearTimeout(mapFirstPaintTimer);
        mapFirstPaintTimer = null;
    }
    mapFirstPaintGateActive = false;
    mapFirstPaintTargetZoom = null;
    if (clearTileRuntimeCache) {
        clearTileRuntimeCaches();
    }
    if (markerSyncTimer) {
        clearTimeout(markerSyncTimer);
        markerSyncTimer = null;
    }
    pendingMarkerSync = null;
    mapReady = false;
    lastOverlaySyncKey = "";
    if (overlaySourceSyncFrame != null) {
        try {
            cancelAnimationFrame(overlaySourceSyncFrame);
        } catch (e) {
        }
        overlaySourceSyncFrame = null;
    }
    mapNavigationControl = null;
    mapCenterControl = null;
    mapNorthControl = null;
    if (Array.isArray(preservedUserVisual)) {
        userMarkerDisplayedLatLng = [preservedUserVisual[0], preservedUserVisual[1]];
    }
    userHeadingIndicatorDeg = Number.isFinite(userHeadingDeg) ? userHeadingDeg : userHeadingIndicatorDeg;
}

function mapCameraAlreadyAt(center, zoom, bearing) {
    if (!groundMap || !Array.isArray(center)) return false;
    try {
        const currentCenter = groundMap.getCenter && groundMap.getCenter();
        const currentZoom = groundMap.getZoom && Number(groundMap.getZoom());
        const currentBearing = groundMap.getBearing && Number(groundMap.getBearing());
        if (!currentCenter || !Number.isFinite(currentZoom) || !Number.isFinite(currentBearing)) return false;
        return Math.abs(Number(currentCenter.lng) - Number(center[0])) <= 0.000001 && Math.abs(Number(currentCenter.lat) - Number(center[1])) <= 0.000001 && Math.abs(currentZoom - Number(zoom)) <= 0.001 && Math.abs(shortestAngleDiff(currentBearing, Number(bearing))) <= 0.05;
    } catch (e) {
        return false;
    }
}

function initGroundMap(tilesUrl, centerLat, centerLon, zoom, maxNativeZoom, assetTitle) {
    logMapRuntimeBoundary("initGroundMap:start", {
        tilesUrl, zoom, maxNativeZoom,
    });
    startMapMainThreadWatchdog("initGroundMap");
    mapInitTrace = [];
    pushMapTrace("initGroundMap:start");
    installMapRuntimeGuardsOnce();
    logMapRuntimeBoundary("initGroundMap:after-runtime-guards");
    pushMapTrace("initGroundMap:runtime-guards");
    ensureMarkerStylesOnce();
    logMapRuntimeBoundary("initGroundMap:after-marker-styles");
    pushMapTrace("initGroundMap:marker-styles");
    setTimeout(() => {
        requestPersistentTileStorage();
    }, 0);
    initCompassOnce();
    logMapRuntimeBoundary("initGroundMap:after-compass");
    pushMapTrace("initGroundMap:compass");
    if (window.__gs26_prefer_raster_map !== true && !shouldUseNativeTileTemplate(tilesUrl)) {
        ensureMapProtocolOnce();
        logMapRuntimeBoundary("initGroundMap:after-protocol-ready");
        pushMapTrace("initGroundMap:protocol-ready");
    }
    mapInitStartedAtMs = Date.now();
    if (Number.isFinite(Number(centerLat)) && Number.isFinite(Number(centerLon))) {
        configuredDefaultMapView = {lat: Number(centerLat), lon: Number(centerLon), zoom: Number(zoom)};
    }
    mapInitTimingLogged = false;
    firstTileTimingLogged = false;
    logMapInitTiming("init");
    pushMapTrace("initGroundMap:timing-reset");
    if (groundMap) {
        rememberMapView();
        persistMapState();
        logMapRuntimeBoundary("initGroundMap:after-persist-existing-map");
        pushMapTrace("initGroundMap:persist-existing-map");
    } else {
        loadPersistedMapState();
        logMapRuntimeBoundary("initGroundMap:after-load-persisted-state");
        pushMapTrace("initGroundMap:load-persisted-state");
    }

    const previousTilesUrl = currentTilesUrl;
    const nextConfiguredMaxNativeZoom = clampMaxNativeZoom(maxNativeZoom);
    const nextConfiguredMaxDisplayZoom = clampMaxDisplayZoom(Number(window.__gs26_max_display_zoom), nextConfiguredMaxNativeZoom);
    let nextMaxNativeZoom = effectiveMaxNativeZoomFor(nextConfiguredMaxNativeZoom, tilesUrl);
    let nextMaxZoom = Math.max(DEFAULT_SAFE_MIN_ZOOM, nextConfiguredMaxDisplayZoom, nextMaxNativeZoom + DEFAULT_MAX_OVERZOOM_DELTA);
    trackedAssetLabel = assetTitle || trackedAssetTitle();
    currentTilesUrl = tilesUrl;
    configuredMaxNativeZoom = nextConfiguredMaxNativeZoom;
    configuredMaxDisplayZoom = nextConfiguredMaxDisplayZoom;
    currentMaxNativeZoom = nextMaxNativeZoom;
    currentMaxZoom = nextMaxZoom;
    currentMinZoom = DEFAULT_SAFE_MIN_ZOOM;
    currentPrefetchKey = null;
    if (previousTilesUrl && previousTilesUrl !== tilesUrl) {
        invalidateTileCachesForUrlChange();
        pushMapTrace("initGroundMap:invalidate-url-caches");
    }

    const container = document.getElementById("ground-map");
    if (!container) {
        logMapRuntimeBoundary("initGroundMap:no-container");
        pushMapTrace("initGroundMap:no-container");
        return;
    }
    logMapRuntimeBoundary("initGroundMap:container-ready");
    pushMapTrace("initGroundMap:container-ready");

    const desiredZoom = Number.isFinite(pendingRestoreZoom) ? pendingRestoreZoom : (Number.isFinite(lastMapZoom) ? lastMapZoom : (lastMapView && Number.isFinite(lastMapView.zoom) ? lastMapView.zoom : zoom));
    usePersistedCachedZoomForStartup(tilesUrl, desiredZoom);
    promoteNativeZoomForDisplayZoom(desiredZoom, tilesUrl);
    if (Number.isFinite(desiredZoom) && desiredZoom > currentMaxZoom) {
        currentMaxZoom = Math.min(MAX_DISPLAY_ZOOM_LIMIT, desiredZoom);
    }
    const clampedZoom = Math.min(currentMaxZoom, Math.max(effectiveMinZoom(), desiredZoom));
    if (Number.isFinite(pendingRestoreZoom) && pendingRestoreZoom <= currentMaxZoom) {
        pendingRestoreZoom = null;
        lastMapZoom = clampedZoom;
    } else if (!Number.isFinite(pendingRestoreZoom)) {
        lastMapZoom = clampedZoom;
    }
    const startCenter = lastMapView ? [lastMapView.lon, lastMapView.lat] : [centerLon, centerLat];
    const startBearing = orientationMode === "north" ? 0 : mapBearingDeg;
    logMapRuntimeBoundary("initGroundMap:computed-start-state", {
        clampedZoom, useNativeTemplate: shouldUseNativeTileTemplate(currentTilesUrl),
    });
    pushMapTrace("initGroundMap:computed-start-state", {
        desiredZoom, clampedZoom, usingNativeTiles: shouldUseNativeTileTemplate(currentTilesUrl),
    });

    if (window.__gs26_prefer_raster_map === true) {
        if (groundMap) {
            try { groundMap.remove(); } catch (_) {}
            groundMap = null;
            window.__gs26_ground_map = null;
        }
        activateRasterFallback("Native ARM Linux 2D compatibility renderer", startCenter[1], startCenter[0], clampedZoom);
        finishMapFirstPaintGate("native-raster-renderer");
        return;
    }

    if (usingRasterFallback()) {
        activateRasterFallback(rasterFallbackReason, startCenter[1], startCenter[0], clampedZoom);
        finishMapFirstPaintGate("raster-fallback-active");
        return;
    }

    const needsFullRecreate = !!groundMap && (previousTilesUrl !== tilesUrl);
    persistMaxNativeZoom(tilesUrl, currentMaxNativeZoom);

    if (!needsFullRecreate && groundMap && groundMap.getContainer && groundMap.getContainer() === container) {
        logMapRuntimeBoundary("initGroundMap:maplibre-reuse:start");
        pushMapTrace("initGroundMap:reuse-maplibre");
        groundMap.resize();
        groundMap.setMaxZoom(currentMaxZoom);
        updateZoomControlAppearance();
        if (!mapCameraAlreadyAt(startCenter, clampedZoom, startBearing)) {
            markInternalCameraUpdate(250);
            groundMap.jumpTo({
                center: startCenter, zoom: clampedZoom, bearing: startBearing,
            });
        }
        rememberMapView();
        applyMapOrientation();
        applyPendingCenterIfPossible();
        applyFollowUserIfPossible();
        scheduleTileZoomDiscovery();
        logMapRuntimeBoundary("initGroundMap:maplibre-reuse:complete");
        pushMapTrace("initGroundMap:reuse-maplibre-complete");
        return;
    }

    if (groundMap) {
        logMapRuntimeBoundary("initGroundMap:remove-existing-map");
        pushMapTrace("initGroundMap:remove-existing-map");
        try {
            groundMap.remove();
        } catch (e) {
        }
        groundMap = null;
        window.__gs26_ground_map = null;
    }
    resetMapObjects({clearTileRuntimeCache: previousTilesUrl && previousTilesUrl !== currentTilesUrl});
    userAutoCenterDone = false;
    mapMovedByViewer = false;
    scheduleCachedZoomDiscoveryAfterStartup(currentTilesUrl);
    if (!shouldUseNativeTileTemplate(currentTilesUrl)) {
        logMapRuntimeBoundary("initGroundMap:first-paint-gate:start");
        pushMapTrace("initGroundMap:first-paint-gate:start");
        startMapFirstPaintGate(clampedZoom);
        renderAfterStartupCacheWarm(warmInitialMapTilesFromCache(currentTilesUrl, startCenter, clampedZoom, container));
    } else {
        logMapRuntimeBoundary("initGroundMap:first-paint-gate:skip");
        pushMapTrace("initGroundMap:first-paint-gate:skip");
        finishMapFirstPaintGate("browser-direct-tiles");
    }

    let maplibre = null;
    try {
        logMapRuntimeBoundary("initGroundMap:maplibre-ctor:pre-get");
        pushMapTrace("initGroundMap:maplibre-ctor:start");
        maplibre = getMapLibre();
        logMapRuntimeBoundary("initGroundMap:maplibre-ctor:pre-new");
        groundMap = new maplibre.Map({
            container,
            style: makeMapStyle(currentTilesUrl, currentMaxNativeZoom),
            center: startCenter,
            zoom: clampedZoom,
            bearing: startBearing,
            minZoom: effectiveMinZoom(),
            maxZoom: currentMaxZoom,
            dragRotate: true,
            dragPan: true,
            scrollZoom: true,
            doubleClickZoom: true,
            boxZoom: false,
            touchZoomRotate: true,
            touchPitch: false,
            pitchWithRotate: false,
            maxPitch: 0,
            attributionControl: false,
            cooperativeGestures: false,
            renderWorldCopies: false,
            fadeDuration: 0,
            refreshExpiredTiles: false,
        });
        logMapRuntimeBoundary("initGroundMap:maplibre-ctor:post-new");
        pushMapTrace("initGroundMap:maplibre-ctor:done");
    } catch (error) {
        logMapRuntimeBoundary("initGroundMap:maplibre-ctor:error", {
            error: String(error && (error.message || error) || ""),
        });
        pushMapTrace("initGroundMap:maplibre-ctor:error", {
            error: String(error && (error.message || error) || ""),
        });
        reportMapRuntimeError("map construction failed", error);
        finishMapFirstPaintGate("map-construction-error");
        groundMap = null;
        window.__gs26_ground_map = null;
        activateRasterFallback(
            "MapLibre GL failed to initialize. Switched to raster fallback mode.",
            startCenter[1],
            startCenter[0],
            clampedZoom,
        );
        return;
    }
    groundMap.invalidateSize = () => {
        try {
            groundMap.resize();
        } catch (e) {
        }
    };
    logMapRuntimeBoundary("initGroundMap:after-maplibre-wrap");
    if (groundMap.dragPan && !groundMap.dragPan.isEnabled()) {
        groundMap.dragPan.enable();
    }
    if (groundMap.scrollZoom && !groundMap.scrollZoom.isEnabled()) {
        groundMap.scrollZoom.enable();
    }
    if (groundMap.touchZoomRotate && typeof groundMap.touchZoomRotate.enable === "function") {
        groundMap.touchZoomRotate.enable();
        if (typeof groundMap.touchZoomRotate.disableRotation === "function") {
            groundMap.touchZoomRotate.disableRotation();
        }
    }
    if (groundMap.touchPitch && typeof groundMap.touchPitch.disable === "function") {
        groundMap.touchPitch.disable();
    }
    addOverlayControls();
    logMapRuntimeBoundary("initGroundMap:after-addOverlayControls");
    pushMapTrace("initGroundMap:add-overlay-controls");
    updateZoomControlAppearance();
    installMapHooks();
    logMapRuntimeBoundary("initGroundMap:after-installMapHooks");
    pushMapTrace("initGroundMap:install-map-hooks");
    installCustomGestureHooks();
    logMapRuntimeBoundary("initGroundMap:after-installCustomGestureHooks");
    pushMapTrace("initGroundMap:install-gesture-hooks");
    rememberMapView();
    window.__gs26_ground_map = groundMap;
    syncRequestedMapControlState();

    if (Array.isArray(userMarkerDisplayedLatLng)) {
        userMarkerDisplayedLatLng = [userMarkerDisplayedLatLng[0], userMarkerDisplayedLatLng[1]];
    } else if (lastUserLatLng) {
        userMarkerDisplayedLatLng = [lastUserLatLng[0], lastUserLatLng[1]];
    }

    syncOverlaySourcesNow();

    applyPendingCenterIfPossible();
    applyFollowUserIfPossible();
    maybeAutoCenterOnUser();
    applyMapOrientation();
    updateCenterControlAppearance();
    logMapRuntimeBoundary("initGroundMap:complete");
    pushMapTrace("initGroundMap:complete");
}

function applyGroundMapMarkers(rLat, rLon, uLat, uLon) {
    if (markerSyncTimer != null) {
        clearTimeout(markerSyncTimer);
        markerSyncTimer = null;
    }
    markerSyncTimer = null;
    pendingMarkerSync = null;
    lastMarkerSyncAtMs = Date.now();

    const hasRocket = isUsableLatLng(rLat, rLon);
    const hasUser = isUsableLatLng(uLat, uLon);

    if (hasRocket) {
        lastRocketLatLng = [rLat, rLon];
        prefetchRocketLatLng = [rLat, rLon];
    } else {
        lastRocketLatLng = null;
        prefetchRocketLatLng = null;
        rocketGpsStability = null;
        try {
            delete window.__gs26_rocket_lat;
            delete window.__gs26_rocket_lon;
        } catch (e) {
            window.__gs26_rocket_lat = NaN;
            window.__gs26_rocket_lon = NaN;
        }
    }
    if (hasUser) {
        lastUserLatLng = [uLat, uLon];
        prefetchUserLatLng = [uLat, uLon];
        try {
            window.__gs26_user_lat = uLat;
            window.__gs26_user_lon = uLon;
        } catch (e) {
        }
    } else {
        prefetchUserLatLng = null;
    }
    publishTilePrefetchContextState();
    if (usingRasterFallback()) {
        renderRasterFallbackMap();
    }
    if (!groundMap) {
        if (hasRocket || hasUser) {
            scheduleTrackingTilePrefetch();
        }
        return;
    }

    if (hasUser) {
        let userMarkerCreated = false;
        if (!userMarkerHasLiveFix || !Array.isArray(userMarkerDisplayedLatLng)) {
            const seedUserLatLng = lastUserLatLng;
            resetUserMotionSmoothing(seedUserLatLng);
            userMarkerHasLiveFix = true;
            userMarkerCreated = true;
        } else {
            animateUserMarkerTo(lastUserLatLng);
        }
        syncRequestedMapControlState();
        if (userMarkerCreated && followUserEnabled) {
            applyFollowUserIfPossible();
        }
    }

    scheduleOverlaySourceSync();
    persistMapStateSoon();
    applyPendingCenterIfPossible();
    if (hasUser) {
        maybeAutoCenterOnUser();
    }
    applyMapOrientation();
    if (hasRocket || hasUser) {
        scheduleTileZoomDiscovery();
        scheduleTrackingTilePrefetch();
    }
}

function updateGroundMapMarkers(rLat, rLon, uLat, uLon) {
    const hasRocketInput = isUsableLatLng(rLat, rLon);
    const nextRocket = hasRocketInput ? stabilizeLatLng("rocket", rLat, rLon) : null;
    if (!hasRocketInput) {
        rocketGpsStability = null;
    }
    const nextUser = stabilizeLatLng("user", uLat, uLon);
    prefetchRocketLatLng = nextRocket ? [nextRocket[0], nextRocket[1]] : null;
    prefetchUserLatLng = nextUser ? [nextUser[0], nextUser[1]] : null;
    publishTilePrefetchContextState();
    refreshTilePrefetchEstimate();
    pendingMarkerSync = [nextRocket ? nextRocket[0] : NaN, nextRocket ? nextRocket[1] : NaN, nextUser ? nextUser[0] : NaN, nextUser ? nextUser[1] : NaN,];
    if (!hasRocketInput) {
        const args = pendingMarkerSync;
        applyGroundMapMarkers(args[0], args[1], args[2], args[3]);
        return;
    }
    const now = Date.now();
    const delayMs = Math.max(0, MARKER_SYNC_MIN_INTERVAL_MS - (now - lastMarkerSyncAtMs));
    if (delayMs <= 0) {
        const args = pendingMarkerSync;
        applyGroundMapMarkers(args[0], args[1], args[2], args[3]);
        return;
    }
    if (markerSyncTimer != null) return;
    markerSyncTimer = setTimeout(safeMapCallback("marker sync timer", () => {
        const args = pendingMarkerSync;
        if (!args) {
            markerSyncTimer = null;
            return;
        }
        applyGroundMapMarkers(args[0], args[1], args[2], args[3]);
    }), delayMs);
}

/// Lines every "nice" step so about GRATICULE_TARGET_LINES cross the view.
function graticuleFeatures(west, south, east, north) {
    const span = Math.max(east - west, north - south);
    if (!Number.isFinite(span) || span <= 0) return [];
    let step = GRATICULE_STEPS_DEG[GRATICULE_STEPS_DEG.length - 1];
    for (const candidate of GRATICULE_STEPS_DEG) {
        if (span / candidate >= GRATICULE_TARGET_LINES) {
            step = candidate;
            break;
        }
    }
    const features = [];
    const s = Math.max(-85, south - step), n = Math.min(85, north + step);
    const w = Math.max(-180, west - step), e = Math.min(180, east + step);
    for (let lon = Math.ceil(w / step) * step; lon <= e && features.length < 200; lon += step) {
        features.push({type: "Feature", properties: {}, geometry: {type: "LineString", coordinates: [[lon, s], [lon, n]]}});
    }
    for (let lat = Math.ceil(s / step) * step; lat <= n && features.length < 400; lat += step) {
        features.push({type: "Feature", properties: {}, geometry: {type: "LineString", coordinates: [[w, lat], [e, lat]]}});
    }
    return features;
}

function updateGraticule() {
    if (!groundMap || typeof groundMap.getSource !== "function") return;
    try {
        const source = groundMap.getSource(GRATICULE_SOURCE_ID);
        if (!source || typeof source.setData !== "function") return;
        const b = groundMap.getBounds();
        source.setData({type: "FeatureCollection", features: graticuleFeatures(b.getWest(), b.getSouth(), b.getEast(), b.getNorth())});
    } catch (e) {
    }
}

/// Centre on the viewer's position once when there is nothing else to show:
/// no tracked target, no follow mode and no gesture since the map opened.
function maybeAutoCenterOnUser() {
    if (userAutoCenterDone || mapMovedByViewer || followUserEnabled) return;
    if (Array.isArray(lastRocketLatLng) && isUsableLatLng(lastRocketLatLng[0], lastRocketLatLng[1])) return;
    if (!Array.isArray(lastUserLatLng) || !isUsableUserLatLng(lastUserLatLng[0], lastUserLatLng[1])) return;
    const [lat, lon] = lastUserLatLng;
    if (usingRasterFallback()) {
        userAutoCenterDone = true;
        centerGroundMapOn(lat, lon);
        return;
    }
    if (!groundMap) return;
    userAutoCenterDone = true;
    try {
        const zoom = Number(groundMap.getZoom());
        const target = Math.min(Number.isFinite(currentMaxZoom) ? currentMaxZoom : USER_AUTO_CENTER_ZOOM, Math.max(Number.isFinite(zoom) ? zoom : effectiveMinZoom(), USER_AUTO_CENTER_ZOOM));
        markInternalCameraUpdate(250);
        groundMap.jumpTo({center: [lon, lat], zoom: target, bearing: mapBearingDeg});
        rememberMapView();
        persistMapStateSoon();
        updateGraticule();
        scheduleTileZoomDiscovery();
    } catch (e) {
    }
}

function centerGroundMapOn(lat, lon) {
    if (usingRasterFallback()) {
        rasterFallbackCenterLat = clampLat(Number(lat));
        rasterFallbackCenterLon = clampLon(Number(lon));
        renderRasterFallbackMap();
        return;
    }
    if (!groundMap) return;
    markInternalCameraUpdate(250);
    groundMap.jumpTo({
        center: [lon, lat], bearing: mapBearingDeg,
    });
    rememberMapView();
    scheduleTileZoomDiscovery();
}

function getLastUserLatLng() {
    if (!Array.isArray(lastUserLatLng) || !isUsableUserLatLng(lastUserLatLng[0], lastUserLatLng[1])) {
        return null;
    }
    return {lat: lastUserLatLng[0], lon: lastUserLatLng[1]};
}

function setGroundMapPrefetchContext(tilesUrl, maxNativeZoom, rocketLat, rocketLon, userLat, userLon) {
    const nextTilesUrl = String(tilesUrl || "").trim();
    if (nextTilesUrl) {
        currentTilesUrl = nextTilesUrl;
        window.__gs26_tiles_url = nextTilesUrl;
    }

    const nextMaxNativeZoom = Number(maxNativeZoom);
    if (Number.isFinite(nextMaxNativeZoom)) {
        currentMaxNativeZoom = clampMaxNativeZoom(nextMaxNativeZoom);
        window.__gs26_max_native_zoom = currentMaxNativeZoom;
        persistMaxNativeZoom(effectivePrefetchTilesUrl(), currentMaxNativeZoom);
    }

    // This boundary receives numeric fixes or null from the Dashboard. Never
    // turn absent/non-number values into a fix through Number(null/"") === 0.
    // Numeric (0, 0) is a real geographic location for either source.
    const stableRocket = isUsableLatLng(rocketLat, rocketLon)
        ? stabilizeLatLng("rocket", rocketLat, rocketLon) : null;
    const stableUser = isUsableUserLatLng(userLat, userLon)
        ? stabilizeLatLng("user", userLat, userLon) : null;
    prefetchRocketLatLng = stableRocket ? [stableRocket[0], stableRocket[1]] : null;
    prefetchUserLatLng = stableUser ? [stableUser[0], stableUser[1]] : null;
    if (stableRocket) {
        lastRocketLatLng = [stableRocket[0], stableRocket[1]];
    }
    if (stableUser) {
        lastUserLatLng = [stableUser[0], stableUser[1]];
    }
    publishTilePrefetchContextState();
    refreshTilePrefetchEstimate();

    if (stableUser) {
        scheduleTrackingTilePrefetch();
    }
    if (stableRocket || stableUser) {
        if (shouldRunAutomaticHighResPrefetch()) {
            scheduleHighResTilePrefetch();
        }
    }
    if (usingRasterFallback()) {
        renderRasterFallbackMap();
    }
}

// ---------------------------------------------------------------------------
// Map overlays (CONTRACT: MapOverlay). Providers ("flight_plan", "los",
// "search", ...) each own a list of overlays; the merged list is published as
// window.__gs26_map_overlays with a "gs26-map-overlays" event so the 3D view
// can draw the same data. The 2D map draws them from its own GeoJSON source;
// labels are DOM markers because the style carries no glyphs.
// ---------------------------------------------------------------------------
const MAP_OVERLAYS_SOURCE_ID = "gs26-map-overlays-source";
const MAP_OVERLAYS_AREA_FILL_LAYER_ID = "gs26-map-overlays-area-fill";
const MAP_OVERLAYS_AREA_LINE_LAYER_ID = "gs26-map-overlays-area-line";
const MAP_OVERLAYS_AREA_DASH_LAYER_ID = "gs26-map-overlays-area-dash";
const MAP_OVERLAYS_TRACK_LAYER_ID = "gs26-map-overlays-track";
const MAP_OVERLAYS_TRACK_DASH_LAYER_ID = "gs26-map-overlays-track-dash";
const MAP_OVERLAYS_MARKER_LAYER_ID = "gs26-map-overlays-marker";
const MAP_OVERLAY_ROLE_AREA = "ov-area";
const MAP_OVERLAY_ROLE_TRACK = "ov-track";
const MAP_OVERLAY_ROLE_MARKER = "ov-marker";
const MAP_OVERLAY_MAX_OVERLAYS = 32;
const MAP_OVERLAY_MAX_TRACKS = 64;
const MAP_OVERLAY_MAX_POINTS = 5000;
const MAP_OVERLAY_MAX_MARKERS = 64;
const MAP_OVERLAY_MAX_AREAS = 32;
const MAP_OVERLAY_MAX_RING = 512;
const MAP_OVERLAY_PHASE_COLORS = {
    pad: "#94a3b8", boost: "#f97316", coast: "#facc15", apogee: "#ffffff",
    drogue: "#38bdf8", main: "#22c55e", landed: "#a78bfa", unknown: "#64748b",
};
const MAP_OVERLAY_LOS_COLOR = "#f472b6";
const MAP_OVERLAY_PLAN_AREA_COLOR = "#a78bfa";
const MAP_OVERLAY_SEARCH_COVERED_COLOR = "#22c55e";
const MAP_OVERLAY_SEARCH_UNCOVERED_COLOR = "#ef4444";
const MAP_OVERLAY_SEARCHER_COLORS = ["#0ea5e9", "#eab308", "#ec4899", "#14b8a6", "#f97316", "#8b5cf6"];
const mapOverlayProviders = new Map();
let mapOverlayLabelMap = null;
let mapOverlaySyncedKey = "";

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
        overlay.tracks.push({
            id: mapOverlayText(track.id, `track${overlay.tracks.length}`),
            phase: mapOverlayText(track.phase, "unknown"),
            label: mapOverlayText(track.label, ""),
            style: mapOverlayText(track.style, overlay.predicted ? "predicted" : "actual"),
            points,
        });
    }
    for (const marker of Array.isArray(raw.markers) ? raw.markers.slice(0, MAP_OVERLAY_MAX_MARKERS) : []) {
        if (!marker || typeof marker !== "object") continue;
        const point = mapOverlayLatLng(marker.lat_deg, marker.lon_deg);
        if (!point) continue;
        const alt = Number(marker.alt_msl_m);
        overlay.markers.push({
            id: mapOverlayText(marker.id, `marker${overlay.markers.length}`),
            kind: mapOverlayText(marker.kind, "event"),
            label: mapOverlayText(marker.label, ""),
            lat_deg: point[0], lon_deg: point[1],
            alt_msl_m: marker.alt_msl_m !== null && Number.isFinite(alt) ? alt : null,
        });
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
        overlay.areas.push({
            id: mapOverlayText(area.id, `area${overlay.areas.length}`),
            kind: mapOverlayText(area.kind, "area"),
            label: mapOverlayText(area.label, ""),
            polygon: ring,
        });
    }
    return overlay;
}

function normalizeMapOverlays(list) {
    const out = [];
    for (const raw of Array.isArray(list) ? list : []) {
        const overlay = normalizeMapOverlay(raw);
        if (overlay && !out.some(existing => existing.id === overlay.id)) out.push(overlay);
        if (out.length >= MAP_OVERLAY_MAX_OVERLAYS) break;
    }
    return out;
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
        if (element.kind === "uncovered") return {color: MAP_OVERLAY_SEARCH_UNCOVERED_COLOR, fillOpacity: 0.25, opacity: 0.9, dashed: false};
        if (los) return {color: MAP_OVERLAY_LOS_COLOR, fillOpacity: 0.15, opacity: 0.9, dashed: true};
        return {color: MAP_OVERLAY_PLAN_AREA_COLOR, fillOpacity: 0.12, opacity: 0.9, dashed: overlay.predicted || element.kind === "landing_ellipse"};
    }
    // Markers.
    if (element.kind === "apogee") return {color: "#111827", fill: MAP_OVERLAY_PHASE_COLORS.apogee, fillOpacity: 1, radius: 6, strokeWidth: 2};
    if (los) {
        if (element.kind === "predicted_position") return {color: MAP_OVERLAY_LOS_COLOR, fill: MAP_OVERLAY_LOS_COLOR, fillOpacity: 0, radius: 9, strokeWidth: 3};
        if (element.kind === "last_fix") return {color: "#111827", fill: MAP_OVERLAY_LOS_COLOR, fillOpacity: 1, radius: 5, strokeWidth: 2};
        return {color: "#111827", fill: MAP_OVERLAY_LOS_COLOR, fillOpacity: 0.85, radius: 7, strokeWidth: 2};
    }
    if (element.kind === "landing") return {color: "#111827", fill: MAP_OVERLAY_PLAN_AREA_COLOR, fillOpacity: 0.95, radius: 7, strokeWidth: 2};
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

/// GeoJSON for the 2D map plus the labels to place.
function mapOverlayFeatureCollection(overlays) {
    const features = [];
    const labels = [];
    for (const overlay of Array.isArray(overlays) ? overlays : []) {
        overlay.areas.forEach((area, index) => {
            const style = mapOverlayElementStyle(overlay, "area", area, index);
            const ring = area.polygon.map(point => [point[1], point[0]]);
            ring.push(ring[0]);
            features.push({
                type: "Feature",
                geometry: {type: "Polygon", coordinates: [ring]},
                properties: {role: MAP_OVERLAY_ROLE_AREA, overlay: overlay.id, id: area.id, kind: area.kind, color: style.color, opacity: style.opacity, fillOpacity: style.fillOpacity, dashed: style.dashed},
            });
            const label = area.label || overlay.kind === "los_prediction" ? mapOverlayElementLabel(overlay, area) : "";
            if (label) labels.push({latLng: mapOverlayAreaLabelPoint(area.polygon), text: label, color: style.color, kind: "area", role: area.kind, overlay: overlay.id});
        });
        let longest = null;
        overlay.tracks.forEach((track, index) => {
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
        paint: {"fill-color": ["get", "color"], "fill-opacity": ["get", "fillOpacity"]},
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
// Station badges are 64 px images drawn at 0.9 (a 56 x 26 rect inside), the rocket a 48 px image at 0.8.
const MAP_OVERLAY_STATION_HALF_PX = [26, 12];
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
function layoutMapOverlayLabels(items, obstacles) {
    const list = Array.isArray(items) ? items : [];
    const placed = (Array.isArray(obstacles) ? obstacles : []).filter(Boolean).map(b => ({x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1}));
    const order = list.map((_, i) => i).sort((a, b) => (list[a].priority - list[b].priority) || (a - b));
    const out = new Array(list.length);
    for (const i of order) {
        const item = list[i];
        const candidates = mapOverlayLabelCandidates(item.kind, item.w, item.h);
        const boxAt = ([dx, dy]) => ({x0: item.x + dx, y0: item.y + dy, x1: item.x + dx + item.w, y1: item.y + dy + item.h});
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
    for (const station of stationMarkers) box(station.latLng, MAP_OVERLAY_STATION_HALF_PX);
    box(lastRocketLatLng, MAP_OVERLAY_ROCKET_HALF_PX);
    for (const label of Array.isArray(labels) ? labels : []) {
        if (label.kind === "marker" && Number.isFinite(label.radius)) box(label.latLng, [label.radius, label.radius]);
    }
    return out;
}

/// A label's size before it has been laid out by the browser (11 px bold, 6 px padding).
function estimateMapOverlayLabelSize(text) {
    return [Math.ceil(String(text || "").length * 6.4 + 14), 18];
}

function createMapOverlayLabelElement(label) {
    const el = document.createElement("div");
    el.className = "gs26-map-overlay-label";
    el.dataset.overlay = label.overlay;
    el.dataset.kind = label.kind;
    if (label.role) el.dataset.role = label.role;
    el.dataset.priority = String(mapOverlayLabelPriority(label));
    el.textContent = label.text;
    el.style.cssText = "pointer-events:none;white-space:nowrap;font:700 11px/1.2 system-ui,sans-serif;"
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

function layoutMapOverlayLabelsNow() {
    mapOverlayLabelLayoutFrame = null;
    if (!groundMap || typeof groundMap.project !== "function" || mapOverlayLabelEntries.length === 0) return;
    const project = groundMapProjector();
    const items = mapOverlayLabelEntries.map(entry => {
        const [x, y] = project(entry.label.latLng[0], entry.label.latLng[1]);
        const [w, h] = mapOverlayLabelSize(entry);
        entry.point = [x, y];
        return {x, y, w, h, priority: entry.priority, kind: entry.label.kind};
    });
    const layout = layoutMapOverlayLabels(items, mapOverlayLabelObstacles(project, mapOverlayLabelEntries.map(e => e.label)));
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
    // Panning keeps screen distances; zoom, rotation, pitch and size change them.
    for (const name of ["zoom", "rotate", "pitch", "resize"]) {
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
    const key = JSON.stringify(overlays);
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
    const next = normalizeMapOverlays(overlays);
    if (next.length === 0) mapOverlayProviders.delete(provider);
    else mapOverlayProviders.set(provider, next);
    const merged = publishMapOverlays();
    try {
        if (usingRasterFallback()) renderRasterFallbackMap();
        syncMapOverlaysNow();
    } catch (e) {}
    return merged;
}

/// SVG for the raster fallback map. `project(lat, lon)` gives container pixels.
function rasterFallbackOverlaySvg(project, width, height) {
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
        el.setAttribute("d", path(area ? feature.geometry.coordinates[0] : feature.geometry.coordinates, area));
        el.setAttribute("fill", area ? p.color : "none");
        if (area) el.setAttribute("fill-opacity", String(p.fillOpacity));
        el.setAttribute("stroke", p.color);
        el.setAttribute("stroke-opacity", String(p.opacity));
        el.setAttribute("stroke-width", String(area ? 2 : p.width));
        if (p.dashed) el.setAttribute("stroke-dasharray", "8 6");
        svg.appendChild(el);
    }
    const items = labels.map(label => {
        const [x, y] = project(label.latLng[0], label.latLng[1]);
        const [w, h] = estimateMapOverlayLabelSize(label.text);
        return {x, y, w, h, priority: mapOverlayLabelPriority(label), kind: label.kind};
    });
    // The static fallback has no hover: hidden labels are left out.
    const layout = layoutMapOverlayLabels(items, mapOverlayLabelObstacles(project, labels));
    labels.forEach((label, i) => {
        const place = layout[i];
        if (!place.visible) return;
        const item = items[i];
        const text = document.createElementNS(ns, "text");
        text.setAttribute("x", (item.x + place.dx + 6).toFixed(1));
        text.setAttribute("y", (item.y + place.dy + item.h - 5).toFixed(1));
        text.setAttribute("text-anchor", "start");
        text.setAttribute("fill", "#f8fafc");
        text.setAttribute("stroke", "#0f172a");
        text.setAttribute("stroke-width", "3");
        text.setAttribute("paint-order", "stroke");
        text.setAttribute("font-size", "11");
        text.setAttribute("font-weight", "700");
        text.setAttribute("data-priority", String(item.priority));
        text.textContent = label.text;
        svg.appendChild(text);
    });
    return svg;
}

(function pinGroundStation26() {
    const api = (window.GS26 = window.GS26 || {});
    setStoredTileCacheUsageBytes(storedTileCacheUsageBytes());

    api.initGroundMap = safeMapCallback("api initGroundMap", initGroundMap);
    api.updateGroundMapMarkers = safeMapCallback("api updateGroundMapMarkers", updateGroundMapMarkers);
    api.setGroundMapStations = safeMapCallback("api setGroundMapStations", setGroundMapStations);
    api.setGroundMapSimTrack = safeMapCallback("api setGroundMapSimTrack", setGroundMapSimTrack);
    api.centerGroundMapOn = safeMapCallback("api centerGroundMapOn", centerGroundMapOn);
    api.getLastUserLatLng = safeMapCallback("api getLastUserLatLng", getLastUserLatLng);
    api.scheduleHighResTilePrefetch = safeMapCallback("api scheduleHighResTilePrefetch", scheduleHighResTilePrefetch);
    api.prefetchGroundMapTiles = safeMapCallback("api prefetchGroundMapTiles", prefetchGroundMapTilesNow);
    api.setGroundMapPrefetchContext = safeMapCallback("api setGroundMapPrefetchContext", setGroundMapPrefetchContext);
    api.setGroundMapFollowUser = safeMapCallback("api setGroundMapFollowUser", setGroundMapFollowUser);
    api.setGroundMapOrientationMode = safeMapCallback("api setGroundMapOrientationMode", setGroundMapOrientationMode);
    api.disableFollowUserFromMapInteraction = safeMapCallback("api disableFollowUserFromMapInteraction", disableFollowUserFromMapInteraction);
    api.adjustGroundMapBearing = safeMapCallback("api adjustGroundMapBearing", adjustGroundMapBearing);
    api.setGroundMapBearing = safeMapCallback("api setGroundMapBearing", setGroundMapBearing);
    api.syncRequestedMapControlState = safeMapCallback("api syncRequestedMapControlState", syncRequestedMapControlState);
    api.initCompassOnce = safeMapCallback("api initCompassOnce", initCompassOnce);
    api.handleOrientation = safeMapCallback("api handleOrientation", handleOrientation);
    api.getMapLibre = getMapLibre;
    api.normalizeAngle = normalizeAngle;
    api.shortestAngleDiff = shortestAngleDiff;
    api.setTileCacheEnabled = safeMapCallback("api setTileCacheEnabled", (enabled) => {
        const nextEnabled = enabled === true;
        window.__gs26_tile_cache_enabled = nextEnabled;
        window.__gs26_tile_cache_disabled = !nextEnabled;
        try {
            if (window.localStorage) {
                window.localStorage.setItem("gs26_tile_cache_enabled", nextEnabled ? "on" : "off");
            }
        } catch (e) {
        }
        if (!nextEnabled) {
            clearTileRuntimeCaches();
            stopTrackingTilePrefetch();
            suppressHighResPrefetch(60_000);
        }
    });
    api.setCacheBudgetBytes = safeMapCallback("api setCacheBudgetBytes", (bytes) => {
        const nextBytes = Number(bytes);
        if (!Number.isFinite(nextBytes) || nextBytes <= 0) return;
        window.__gs26_cache_budget_bytes = Math.max(1, nextBytes);
        try {
            if (window.localStorage) {
                window.localStorage.setItem("gs_cache_budget_mb", String(Math.round(window.__gs26_cache_budget_bytes / 1024 / 1024)));
            }
        } catch (e) {
        }
        refreshTilePrefetchEstimate({sampleTileSize: true});
    });
    api.clearGroundMapTileCaches = safeMapCallback("api clearGroundMapTileCaches", clearAllGroundMapTileCaches);
    api.ensureMarkerStylesOnce = ensureMarkerStylesOnce;
    api.rememberMapView = safeMapCallback("api rememberMapView", rememberMapView);
    api.updateUserMarkerRotation = safeMapCallback("api updateUserMarkerRotation", updateUserMarkerRotation);
    api.setGroundMapUserHeading = safeMapCallback("api setGroundMapUserHeading", setGroundMapUserHeading);
    api.setGroundMapRuntimeActive = safeMapCallback("api setGroundMapRuntimeActive", setGroundMapRuntimeActive);
    api.applyMapOrientation = safeMapCallback("api applyMapOrientation", applyMapOrientation);
    api.syncRocketGuideLine = safeMapCallback("api syncRocketGuideLine", syncRocketGuideLine);
    api.reloadPersistedMapState = safeMapCallback("api reloadPersistedMapState", loadPersistedMapState);
    window.__gs26_reload_persisted_map_state = api.reloadPersistedMapState;
    window.setGroundMapRuntimeActive = api.setGroundMapRuntimeActive;
    api.setGroundMapCovered = safeMapCallback("api setGroundMapCovered", setGroundMapCovered);
    window.setGroundMapCovered = api.setGroundMapCovered;

    api.state = api.state || {};
    Object.assign(api.state, {
        NA_BOUNDS, MIN_ZOOM, DEFAULT_MAX_NATIVE_ZOOM, get groundMap() {
            return groundMap;
        }, get lastRocketLatLng() {
            return lastRocketLatLng;
        }, get lastUserLatLng() {
            return lastUserLatLng;
        }, get followUserEnabled() {
            return followUserEnabled;
        }, get orientationMode() {
            return orientationMode;
        }, get mapBearingDeg() {
            return mapBearingDeg;
        }, get mapRuntimeActive() {
            return mapRuntimeActive;
        }, get lastMapView() {
            return lastMapView;
        }, get userHeadingDegRaw() {
            return userHeadingDegRaw;
        }, get userHeadingDeg() {
            return userHeadingDeg;
        }, get compassInitialized() {
            return compassInitialized;
        }, get tilePrefetchState() {
            return tilePrefetchState;
        }, get tilePrefetchEstimateState() {
            return tilePrefetchEstimateState;
        }, get tilePrefetchContextState() {
            return tilePrefetchContextState;
        },
    });

    window.initGroundMap = api.initGroundMap;
    window.updateGroundMapMarkers = api.updateGroundMapMarkers;
    window.setGroundMapStations = api.setGroundMapStations;
    window.setGroundMapSimTrack = api.setGroundMapSimTrack;
    window.centerGroundMapOn = api.centerGroundMapOn;
    window.getLastUserLatLng = api.getLastUserLatLng;
    window.setGroundMapPrefetchContext = api.setGroundMapPrefetchContext;
    window.initCompassOnce = api.initCompassOnce;
    window.setGroundMapUserHeading = api.setGroundMapUserHeading;
    window.setGroundMapFollowUser = api.setGroundMapFollowUser;
    window.setGroundMapOrientationMode = api.setGroundMapOrientationMode;
    window.adjustGroundMapBearing = api.adjustGroundMapBearing;
    window.setGroundMapBearing = api.setGroundMapBearing;
    window.syncRequestedMapControlState = api.syncRequestedMapControlState;
    window.scheduleHighResTilePrefetch = api.scheduleHighResTilePrefetch;
    window.prefetchGroundMapTiles = api.prefetchGroundMapTiles;
    window.setGroundMapTileCacheEnabled = api.setTileCacheEnabled;
    window.setGroundMapCacheBudgetBytes = api.setCacheBudgetBytes;
    window.clearGroundMapTileCaches = api.clearGroundMapTileCaches;
    api.setGroundMapOverlays = setGroundMapOverlays;
    window.setGroundMapOverlays = setGroundMapOverlays;
    if (window.__gs26_pending_map_overlays && typeof window.__gs26_pending_map_overlays === "object") {
        for (const [provider, overlays] of Object.entries(window.__gs26_pending_map_overlays)) {
            setGroundMapOverlays(provider, overlays);
        }
    }

    if (Array.isArray(window.__gs26_pending_stations)) {
        api.setGroundMapStations(window.__gs26_pending_stations);
    }
    if (Array.isArray(window.__gs26_pending_sim_track)) {
        api.setGroundMapSimTrack(window.__gs26_pending_sim_track);
    }
    window.__gs26_ground_station_loaded = true;
    try {
        window.dispatchEvent(new CustomEvent("gs26-ground-map-ready"));
    } catch (e) {
    }
    window.__gs26_ground_map_cache_state = {...tilePrefetchState};
    window.__gs26_ground_map_prefetch_estimate = {...tilePrefetchEstimateState};
    window.__gs26_ground_map_prefetch_context = {...publishTilePrefetchContextState()};
    window.__gs26_ground_map_cache_ready = false;
})();
