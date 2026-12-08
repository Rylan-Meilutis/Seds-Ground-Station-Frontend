"""Location modes: smooth while moving, cheap while still or hidden.

docs/native-map-and-gse.md "Location modes". The phones' map location
(assets/LocationShim.m, platform/android/.../LocationShim.kt) and the
watches (watch/apple/GS26Watch/LocationService.swift,
watch/wear/app/.../Sensors.kt) switch on the app's view and the fixes' own
speed, never by polling: every fix at about one a second while a location
view is on screen and the user moves; a 5 m filter plus a 10 s single-fix
refresh (iOS) or 5 s (Android) while still; with no view on screen (also in
the background) 5 m or 10 s, whichever comes first, at a cheap accuracy (iOS
ten-metre, Android network provider) with one single fix per refresh and no
heading.
Each fix keeps its speed and course for the map's smoothing. The rule itself
is unit-tested: Android LocationModePolicyTest, Wear core LocationModeTest,
WatchCore LocationModeTests (Mac).
"""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
IOS = ROOT / "assets/LocationShim.m"
ANDROID = ROOT / "platform/android/kotlin/com/ubseds/gs26"
WEAR = ROOT / "watch/wear"
APPLE_WATCH = ROOT / "watch/apple"
GPS = ROOT / "src/telemetry_dashboard/location/gps.rs"


def method(source, signature):
    start = source.index(signature)
    return source[start:source.index("\n}\n", start)]


def member(source, signature):
    """A Kotlin member function (four-space indent) up to its closing brace."""
    start = source.index(signature)
    return source[start:source.index("\n    }\n", start)]


def thresholds(source, moving, still, after):
    return tuple(float(re.search(rf"{name}\s*[:=]?\s*(?:Int64\s*=\s*)?=?\s*([\d._]+)", source).group(1).replace("_", ""))
                 for name in (moving, still, after))


class LocationModes(unittest.TestCase):
    def test_every_platform_uses_the_same_thresholds(self):
        ios = IOS.read_text()
        values = {
            "ios": thresholds(ios, "kMovingSpeedMps =", "kStillSpeedMps =", "kStillAfterS ="),
            "android": thresholds((ANDROID / "LocationModePolicy.kt").read_text(), "MOVING_SPEED_MPS =", "STILL_SPEED_MPS =", "STILL_AFTER_MS ="),
            "wear": thresholds((WEAR / "core/src/main/kotlin/com/ubseds/gs26/wear/core/LocationMode.kt").read_text(), "MOVING_SPEED_MPS =", "STILL_SPEED_MPS =", "STILL_AFTER_MS ="),
            "watchos": thresholds((APPLE_WATCH / "WatchCore/Sources/WatchCore/LocationMode.swift").read_text(), "movingSpeedMps =", "stillSpeedMps =", "stillAfterMs: Int64 ="),
        }
        values["ios"] = (values["ios"][0], values["ios"][1], values["ios"][2] * 1000)
        self.assertEqual(len(set(values.values())), 1, values)
        self.assertEqual(values["ios"], (0.8, 0.4, 20_000))

    def test_ios_switches_on_the_view_and_the_fix_speed(self):
        source = IOS.read_text()
        apply = method(source, "- (void)applyMode {")
        self.assertIn("kCLDistanceFilterNone", apply)
        self.assertIn("kCLLocationAccuracyBest", apply)
        self.assertIn("CLActivityTypeOtherNavigation", apply)
        self.assertIn("stopUpdatingHeading", apply, "no heading while no view is on screen")
        self.assertIn("scheduledTimerWithTimeInterval:kFixRefreshS", apply, "still or hidden: a fresh fix every 10 s")
        self.assertEqual(float(re.search(r"kFixRefreshS = ([\d.]+);", source).group(1)), 10.0)
        self.assertEqual(float(re.search(r"kHiddenFilterM = ([\d.]+);", source).group(1)), 5.0)
        tolerance = float(re.search(r"refreshTimer\.tolerance = ([\d.]+);", apply).group(1))
        self.assertLessEqual(tolerance, 1.0, "the refresh stays near 10 s")
        # Hidden: no hundred-metre accuracy or 50 m filter any more; the filter
        # is lifted only while one refresh fix is due (noteSpeed puts it back).
        self.assertNotIn("kCLLocationAccuracyHundredMeters", apply)
        self.assertNotIn("50.0", apply)
        self.assertIn("(fast || self.refreshing) ? kCLDistanceFilterNone : kHiddenFilterM", apply)
        self.assertIn("fast ? kCLLocationAccuracyBest : kCLLocationAccuracyNearestTenMeters", apply)
        self.assertIn("#if !TARGET_OS_OSX\n    [self.mgr stopUpdatingHeading];", apply, "macOS has no stopUpdatingHeading")
        self.assertIn("[self.refreshTimer invalidate]", apply)
        speed = method(source, "- (void)noteSpeed:(CLLocation *)loc {")
        self.assertIn("loc.speed >= 0 && loc.speedAccuracy >= 0", speed)
        self.assertIn("[self applyMode]", speed)
        update = method(source, "- (void)locationManager:(CLLocationManager *)manager\n     didUpdateLocations:")
        self.assertIn("g_gs26_last_speed_mps =", update)
        self.assertIn("g_gs26_last_course_deg =", update)
        self.assertIn("[self noteSpeed:last];", update)
        self.assertIn("_mgr.headingFilter = kHeadingFilterDeg;", source)
        self.assertEqual(float(re.search(r"kHeadingFilterDeg = ([\d.]+);", source).group(1)), 1.0)
        for name in ["gs26_location_set_view_active(int active)", "gs26_last_speed_mps(void)", "gs26_last_course_deg(void)"]:
            self.assertIn(name, source)
        self.assertNotIn("NSTimer scheduledTimerWithTimeInterval:1", source, "no polling")

    def test_android_switches_on_the_view_and_the_fix_speed(self):
        source = (ANDROID / "LocationShim.kt").read_text()
        self.assertIn("LocationModePolicy.minTimeMs(mode.mode)", source)
        self.assertIn("LocationModePolicy.minDistanceM(mode.mode)", source)
        self.assertIn("LocationModePolicy.gps(mode.mode)", source)
        # Hidden: one single fix per refresh (never a stream), rescheduled by every fix.
        refresh = member(source, "    private fun refreshFix() {")
        self.assertIn("getCurrentLocation(provider", refresh)
        self.assertIn("requestSingleUpdate(provider, SingleFix", refresh)
        self.assertNotIn("requestLocationUpdates", refresh)
        self.assertIn("LocationManager.NETWORK_PROVIDER", refresh)
        self.assertIn("LocationModePolicy.refreshMs(mode.mode)", member(source, "    private fun scheduleRefresh() {"))
        policy = (ANDROID / "LocationModePolicy.kt").read_text()
        self.assertIn("HIDDEN_MIN_DISTANCE_M = 5.0f", policy)
        self.assertIn("HIDDEN_REFRESH_MS = 10_000L", policy)
        self.assertNotIn("60_000", policy)
        changed = method(source, "    override fun onLocationChanged(location: Location) {")
        self.assertIn("location.hasSpeed()", changed)
        self.assertIn("scheduleRefresh()", changed, "every fix pushes the hidden refresh 10 s out")
        self.assertIn("LocationModePolicy.next(", changed)
        self.assertIn("LocationModePolicy.headingSensor(mode.mode)", source)
        self.assertIn("unregisterListener(this, it)", source)
        self.assertIn("fun setViewActive(active: Boolean)", source)
        emit = method(source, "    private fun emitLocation(location: Location) {")
        self.assertLess(emit.index("nativeOnLocationMotion("), emit.index("nativeOnLocationUpdate("))
        self.assertIn("location.hasBearing()", emit)
        self.assertIn('include("com/ubseds/gs26/LocationModePolicy.kt")',
                      (ROOT / "platform/android/unit-tests/build.gradle.kts").read_text())

    def test_rust_tells_the_native_side_which_view_is_on_screen(self):
        source = GPS.read_text()
        self.assertIn("pub fn use_location_view()", source)
        self.assertIn("pub fn latest_device_motion()", source)
        # The map tab also holds the recovery search sheet.
        for path in ["src/telemetry_dashboard/map/map_tab.rs"]:
            self.assertIn("use_location_view()", (ROOT / path).read_text(), path)

    def test_every_native_heading_is_true_north(self):
        android = (ANDROID / "LocationShim.kt").read_text()
        emit = method(android, "    private fun emitLocation(location: Location) {")
        self.assertIn("declinationDeg = GeomagneticField(", emit)
        self.assertIn("nativeOnHeadingUpdate(normalizeHeading(headingDeg + declinationDeg))", android)
        ios = method(IOS.read_text(), "- (void)locationManager:(CLLocationManager *)manager\n       didUpdateHeading:")
        self.assertIn("newHeading.trueHeading", ios)
        self.assertIn("magnetic + lastDeclinationDeg", ios)
        wear = (WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/Sensors.kt").read_text()
        self.assertIn("GeomagneticField(", wear)
        watch = (APPLE_WATCH / "GS26Watch/LocationService.swift").read_text()
        self.assertIn("newHeading.trueHeading", watch)

    def test_watches_switch_on_the_fix_speed(self):
        wear = (WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/Sensors.kt").read_text()
        self.assertIn("LocationMode.next(mode.value, true, speed", wear)
        self.assertIn("val fast = recovery || mode.value.mode == LocationMode.Mode.MOVING", wear)
        self.assertIn("DisposableEffect(active, fast, permitted)", wear)
        swift = (APPLE_WATCH / "GS26Watch/LocationService.swift").read_text()
        self.assertIn("LocationMode.next(mode, visible: running, speedMps: speed", swift)
        self.assertIn("kCLDistanceFilterNone", swift)
        self.assertIn("manager.headingFilter = 1", swift)


if __name__ == "__main__":
    unittest.main()
