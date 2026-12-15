"""Verify the ordinary watch permission path without using any location provider."""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
WEAR = ROOT / "watch/wear/app/src/main/kotlin/com/ubseds/gs26/wear"


class WatchForegroundPermission(unittest.TestCase):
    def test_watch_settings_fallback_keeps_visible_and_spoken_steps(self):
        page = (WEAR / "ui/CompassPage.kt").read_text()
        fallback = page.split("if (!permitted && settingsUnavailable) {", 1)[1].split("} else if", 1)[0]
        self.assertIn("Settings › Apps › GS26 › Permissions", fallback)
        self.assertIn("face.isScreenRound", fallback)
        self.assertIn("Modifier.widthIn(max = 192.dp)", fallback)
        self.assertIn("verticalScroll(rememberScrollState())", fallback)
        self.assertIn("Open watch Settings, then Apps, GS26, Permissions, and Location.", fallback)

    def test_wear_rechecks_on_return_and_opens_own_permission_settings(self):
        page = (WEAR / "ui/CompassPage.kt").read_text()
        self.assertIn("Settings.ACTION_APPLICATION_DETAILS_SETTINGS", page)
        self.assertIn('Uri.fromParts("package", context.packageName, null)', page)
        self.assertRegex(page, r"LaunchedEffect\(visible\)\s*\{\s*if \(visible\)\s*\{\s*permitted = hasLocationPermission\(context\)")
        self.assertIn("shouldShowRequestPermissionRationale", page)

    def test_apple_discards_the_last_fix_when_authority_is_lost(self):
        native = (ROOT / "watch/apple/GS26Watch/LocationService.swift").read_text()
        change = native.split("func locationManagerDidChangeAuthorization", 1)[1]
        for field in ["location", "trueHeading", "declination"]:
            self.assertRegex(change, rf"\b{field} = nil\b")
        delivered = native.split("didUpdateLocations locations:", 1)[1].split("didUpdateHeading", 1)[0]
        self.assertLess(delivered.index("guard canUseLocation"), delivered.index("onFix?(fix)"))

    def test_wear_discards_cached_and_late_observations_after_revocation(self):
        sensors = (WEAR / "Sensors.kt").read_text().split("fun WatchLocationEffect", 1)[1].split("fun rememberHeading", 1)[0]
        self.assertRegex(sensors, r"if \(!hasLocationPermission\(context\)\)\s*\{\s*holder.value = null")
        self.assertIn("fun acceptLocation", sensors)
        self.assertGreaterEqual(sensors.count("acceptLocation("), 3)


if __name__ == "__main__":
    unittest.main()
