"""A held fix stays current while the device stays put (docs/proximity-lock.md).

Stale means fixes stopped arriving (no fix, services off, permission lost),
never "the position did not change". Every proximity location source
therefore refreshes a held fix on a timer, moving or not, well inside the
fix freshness (Rust proximity_lock::OWN_FIX_FRESH_MS, 5 min):

* iOS (assets/ProximityShim.m): its distance filter (5 m near the pad, 50 m
  far) delivers only movement, so a 60 s timer lifts the filter until the
  next update; the timer runs only while location does and stop ends it.
* Android (ProximityService.kt): fused updates are time-based (10 s, no
  minimum distance); the service runs only while the phone takes part.
* Browser (proximity_lock_view.rs): getCurrentPosition every
  FOREGROUND_FIX_REFRESH_MS besides its watchPosition.
The Rust tests (safety/proximity_lock/tests.rs) cover the age rule itself.
"""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
SHIM = ROOT / "assets/ProximityShim.m"
SERVICE = ROOT / "platform/android/kotlin/com/ubseds/gs26/ProximityService.kt"
MODEL = ROOT / "src/telemetry_dashboard/safety/proximity_lock.rs"
VIEW = ROOT / "src/telemetry_dashboard/safety/proximity_lock_view.rs"


def rust_ms(name):
    match = re.search(rf"const {name}: i64 = ([\d_]+);", MODEL.read_text())
    return int(match.group(1).replace("_", ""))


def method(source, signature):
    start = source.index(signature)
    end = source.index("\n}\n", start)
    return source[start:end]


class ProximityFreshFix(unittest.TestCase):
    def test_refresh_is_well_inside_the_freshness(self):
        fresh = rust_ms("OWN_FIX_FRESH_MS")
        refresh = rust_ms("FOREGROUND_FIX_REFRESH_MS")
        self.assertEqual(fresh, 300_000)
        self.assertLessEqual(refresh, 60_000)
        self.assertLess(rust_ms("OWN_FIX_WARN_AFTER_MS"), fresh)

    def test_ios_shim_requests_a_fresh_fix_every_minute_while_running(self):
        source = SHIM.read_text()
        seconds = float(re.search(r"kFixRefreshS = ([\d.]+);", source).group(1))
        self.assertEqual(seconds * 1000, rust_ms("FOREGROUND_FIX_REFRESH_MS"))
        timer = method(source, "- (void)startFixRefresh {")
        self.assertIn("scheduledTimerWithTimeInterval:kFixRefreshS", timer)
        self.assertIn("repeats:YES", timer)
        self.assertIn("requestFreshFix", timer)
        self.assertIn(".tolerance", timer, "the timer may be grouped with other wakes (power)")
        fresh = method(source, "- (void)requestFreshFix {")
        self.assertIn("self.mgr.distanceFilter = kCLDistanceFilterNone;", fresh)
        self.assertIn("self.refreshing = YES;", fresh)
        self.assertIn("if (!self.running", fresh, "no refresh while location is off")
        # The lifted filter survives adaptAccuracy until the update arrives,
        # and the update puts the movement filter back.
        self.assertIn("self.refreshing ? kCLDistanceFilterNone", method(source, "- (void)adaptAccuracy:"))
        update = method(source, "- (void)locationManager:(CLLocationManager *)manager didUpdateLocations:")
        self.assertLess(update.index("g_unix_s = loc.timestamp"), update.index("self.refreshing = NO;"))
        self.assertLess(update.index("self.refreshing = NO;"), update.index("[self adaptAccuracy:loc];"))
        # Started with location, ended with it.
        self.assertIn("[self startFixRefresh];", method(source, "- (void)startAtLat:"))
        stop = method(source, "- (void)stop {")
        self.assertLess(stop.index("[self stopFixRefresh];"), stop.index("if (!self.mgr)"))
        self.assertIn("[self.refreshTimer invalidate];", method(source, "- (void)stopFixRefresh {"))

    def test_android_updates_are_time_based_not_distance_based(self):
        source = SERVICE.read_text()
        builder = source[source.index("LocationRequest.Builder("):source.index(".build()")]
        self.assertIn("UPDATE_MS", builder)
        self.assertIn(".setMinUpdateDistanceMeters(0f)", builder)
        update_ms = int(re.search(r"UPDATE_MS = ([\d_]+)L", source).group(1).replace("_", ""))
        self.assertLessEqual(update_ms, rust_ms("FOREGROUND_FIX_REFRESH_MS"))
        self.assertIn("removeLocationUpdates(callback)", method(source, "    override fun onDestroy() {"))

    def test_browser_asks_for_a_fresh_fix_on_a_timer(self):
        source = VIEW.read_text()
        self.assertIn("model::FOREGROUND_FIX_REFRESH_MS", source)
        self.assertIn("setInterval(() => navigator.geolocation.getCurrentPosition(", source)
        self.assertIn("maximumAge:0", source)
        self.assertIn("clearInterval(refresh)", source)


if __name__ == "__main__":
    unittest.main()
