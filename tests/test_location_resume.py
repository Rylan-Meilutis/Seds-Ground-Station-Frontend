"""The dashboard's own location (assets/LocationShim.m, the fix the map draws
and the proximity lock also uses on iOS) starts again whenever the app comes
to the foreground. A process launched in the background, or a manager whose
updates iOS stopped while suspended, must not leave the map with "Native GPS
has not provided coordinates yet" until the app is killed. Static checks: no
SDK, device or Apple tool is used.
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SHIM = (ROOT / "assets/LocationShim.m").read_text(encoding="utf-8")


def method(name):
    match = re.search(r"- \(void\)" + name + r"\b[^{;]*\{(.*?)\n\}", SHIM, re.S)
    if not match:
        raise AssertionError(f"{name} not found")
    return match.group(1)


class LocationResumesOnForeground(unittest.TestCase):
    def test_becoming_active_restarts_the_updates(self):
        observer = SHIM[SHIM.index("UIApplicationDidBecomeActiveNotification"):]
        observer = observer[: observer.index("}];")]
        self.assertIn("resumeSensorsOnForeground", observer)
        body = method("resumeSensorsOnForeground")
        # The "started" flags are cleared first, so startSensorsIfAuthorized
        # calls startUpdatingLocation again instead of skipping it.
        self.assertLess(body.index("g_gs26_location_started = 0"), body.index("startSensorsIfAuthorized"))
        self.assertIn("deliverCachedLocation", body)
        self.assertIn("startUpdatingLocation", method("startSensorsIfAuthorized"))

    def test_the_cached_fix_is_handed_over_once(self):
        body = method("deliverCachedLocation")
        self.assertIn("self.mgr.location", body)
        self.assertIn("didUpdateLocations", body)
        # Only a newer fix than the last delivered one, with a real accuracy.
        self.assertIn("at <= g_gs26_last_location_unix_s", body)
        self.assertIn("horizontalAccuracy < 0", body)

    def test_a_denied_error_allows_a_later_restart(self):
        failure = SHIM[SHIM.index("didFailWithError"):]
        failure = failure[: failure.index("\n}")]
        self.assertIn("kCLErrorDenied", failure)
        self.assertIn("g_gs26_location_started = 0", failure)

    def test_no_api_that_relaunches_a_closed_app(self):
        for api in ("startMonitoringSignificantLocationChanges", "startMonitoringForRegion", "startMonitoringVisits", "CLMonitor"):
            self.assertNotIn(api, SHIM)


if __name__ == "__main__":
    unittest.main()
