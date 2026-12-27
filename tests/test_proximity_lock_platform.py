"""Proximity lock platform contracts (docs/proximity-lock.md).

Android: background location permission, the location foreground service
(no geofence receiver), the Play Services location dependency. iOS: the usage
strings and the "location" background mode, added once. No SDK, device or
Apple tool is used; the iOS script runs through the test PlistBuddy adapter.
"""
import importlib.util
from pathlib import Path
import plistlib
import shlex
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]


def load(name, relative):
    spec = importlib.util.spec_from_file_location(name, ROOT / relative)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


build = load("proximity_platform_build", "build.py")
ios_tests = load("proximity_platform_ios_tests", "tests/test_ios_bundle_platform.py")
ANDROID = "{http://schemas.android.com/apk/res/android}"


class AndroidManifestContract(unittest.TestCase):
    def setUp(self):
        self.root = ET.parse(ROOT / "platform/android/AndroidManifest.xml").getroot()

    def test_background_location_permissions(self):
        names = {e.get(ANDROID + "name") for e in self.root.findall("uses-permission")}
        for permission in [
            "android.permission.ACCESS_FINE_LOCATION",
            "android.permission.ACCESS_COARSE_LOCATION",
            "android.permission.ACCESS_BACKGROUND_LOCATION",
            "android.permission.FOREGROUND_SERVICE",
            "android.permission.FOREGROUND_SERVICE_LOCATION",
        ]:
            self.assertIn(permission, names)

    def test_location_service_without_a_geofence_receiver(self):
        app = self.root.find("application")
        services = {s.get(ANDROID + "name"): s for s in app.findall("service")}
        service = services["com.ubseds.gs26.ProximityService"]
        self.assertEqual(service.get(ANDROID + "foregroundServiceType"), "location")
        self.assertEqual(service.get(ANDROID + "exported"), "false")
        self.assertEqual(service.get(ANDROID + "stopWithTask"), "true")
        # A geofence broadcast would start the app's process after it was closed.
        self.assertEqual(app.findall("receiver"), [])

    def test_jni_bridge_survives_minification(self):
        rules = (ROOT / "platform/android/proguard-rules.pro").read_text()
        self.assertIn("-keep class com.ubseds.gs26.ProximityBridge { *; }", rules)

    def test_gradle_gets_play_services_location_once(self):
        with tempfile.TemporaryDirectory() as temp:
            project = Path(temp)
            (project / "app").mkdir()
            gradle = project / "app/build.gradle.kts"
            gradle.write_text('android {\n    compileSdk = 34\n    minSdk = 24\n    targetSdk = 34\n'
                              '    buildTypes {\n        getByName("release") {\n        }\n    }\n}\ndependencies {\n}\n')
            for _ in range(2):
                build._configure_android_app_gradle(ROOT, project)
            raw = gradle.read_text()
            self.assertEqual(raw.count('implementation("com.google.android.gms:play-services-location:21.4.0")'), 1)
            self.assertEqual(raw.count("play-services-wearable"), 1)
            self.assertEqual(raw.count('debugSymbolLevel = "SYMBOL_TABLE"'), 1)


class ApplePlistContract(unittest.TestCase):
    def test_shared_plist_explains_background_location(self):
        with (ROOT / "platform/macos/Info.plist").open("rb") as f:
            info = plistlib.load(f)
        for key in ["NSLocationWhenInUseUsageDescription", "NSLocationAlwaysAndWhenInUseUsageDescription"]:
            self.assertIn("stays on this", info[key], key)
        self.assertIn("proximity lock", info["NSLocationAlwaysAndWhenInUseUsageDescription"])
        # The full list (location, and audio for voice calls) is pinned in
        # tests/test_background_launch_policy.py.
        self.assertIn("location", info["UIBackgroundModes"])

    def test_ios_patch_adds_strings_and_location_mode_once(self):
        harness = ios_tests.IOSPlistMetadataTests("test_legacy_manual_script_defaults_to_device_labels")
        harness.setUp()
        try:
            app = harness.app(2)
            harness.script((ROOT / "scripts/patch_plist.sh").read_text())
            info = plistlib.loads((app / "Info.plist").read_bytes())
            info["UIBackgroundModes"] = ["audio"]
            (app / "Info.plist").write_bytes(plistlib.dumps(info))
            for _ in range(2):
                build.patch_plist(harness.root, app, ios_target="aarch64-apple-ios")
            info = plistlib.loads((app / "Info.plist").read_bytes())
            self.assertEqual(info["UIBackgroundModes"], ["audio", "location"])
            for key in [
                "NSLocationWhenInUseUsageDescription",
                "NSLocationAlwaysAndWhenInUseUsageDescription",
                "NSLocationAlwaysUsageDescription",
            ]:
                self.assertIn("stays on this phone", info[key], key)
        finally:
            harness.doCleanups()

    def test_ios_build_compiles_the_proximity_shim(self):
        source = (ROOT / "build.rs").read_text()
        self.assertIn('assets/ProximityShim.m', source)
        self.assertIn('sources.push((proximity_src, out_dir.join("ProximityShim.o")));', source)
        shim = (ROOT / "assets/ProximityShim.m").read_text()
        for symbol in [
            "gs26_proximity_auth_status", "gs26_proximity_request", "gs26_proximity_start",
            "gs26_proximity_stop", "gs26_proximity_last_fix",
            "gs26_proximity_open_settings",
        ]:
            self.assertIn(symbol, shim)
            self.assertIn(symbol, (ROOT / "src/telemetry_dashboard/safety/proximity_native.rs").read_text())
        self.assertIn("allowsBackgroundLocationUpdates = YES", shim)
        self.assertIn("pausesLocationUpdatesAutomatically = NO", shim)
        self.assertNotIn("CLCircularRegion", shim)
        self.assertNotIn("take_wake", shim)
        # The shim never sends anything: no networking API in it.
        for api in ["NSURLSession", "NSURLConnection", "dataTaskWith"]:
            self.assertNotIn(api, shim)


if __name__ == "__main__":
    unittest.main()


class ProximityNotificationPermission(unittest.TestCase):
    def test_starting_the_service_asks_for_notifications(self):
        """Android 13+ hides a foreground service's notification without
        POST_NOTIFICATIONS; the proximity flow never asked for it, so its
        "Proximity lock" notification was invisible (API 36 emulator)."""
        root = Path(__file__).resolve().parents[1] / "platform/android/kotlin/com/ubseds/gs26"
        bridge = (root / "ProximityBridge.kt").read_text(encoding="utf-8")
        start = bridge[bridge.index("fun start(context: Context)"):]
        start = start[:start.index("startForegroundService")]
        self.assertIn("SearchTrackBridge.askForNotifications(context)", start)
        search = (root / "SearchTrackBridge.kt").read_text(encoding="utf-8")
        self.assertIn("internal fun askForNotifications(context: Context)", search)

    def test_services_post_their_notification_once_allowed(self):
        """The prompt and the service start together; a notification posted
        before the answer is dropped, so each service posts it again on its
        first location fix after notifications are allowed."""
        root = Path(__file__).resolve().parents[1] / "platform/android/kotlin/com/ubseds/gs26"
        for name in ["ProximityService.kt", "SearchTrackService.kt"]:
            service = (root / name).read_text(encoding="utf-8")
            forward = service[service.index("private fun forward(location: Location) {"):]
            self.assertIn("showNotificationOnceAllowed()", forward.split("\n")[1], name)
            self.assertIn("manager.areNotificationsEnabled()", service, name)
            self.assertIn("manager.notify(NOTIFICATION_ID, notification(this))", service, name)


class ProximityLocationWithoutReference(unittest.TestCase):
    """Build 41 field report: an iPhone stayed "cannot tell" because, with no
    rocket fix and no launch site, the native layer never started location
    (and iOS suspended the app in the background). Location now runs while
    the device takes part; only the OS fence needs a reference."""

    def test_ios_shim_starts_location_for_a_nan_centre(self):
        shim = (ROOT / "assets/ProximityShim.m").read_text(encoding="utf-8")
        start = shim[shim.index("- (void)startAtLat:"):shim.index("// Coarse and sparse")]
        updates = start.index("[m startUpdatingLocation]")
        centre = start.index("BOOL hasCentre")
        self.assertLess(updates, centre, "location starts before the centre is checked")
        self.assertIn("isnan(lat)", start)
        rust = (ROOT / "src/telemetry_dashboard/safety/proximity_native.rs").read_text(encoding="utf-8")
        self.assertIn("Background::Location(fence) =>", rust)
        self.assertIn("lat: f64::NAN", rust)

    def test_android_bridge_starts_the_service_without_a_fence(self):
        root = ROOT / "platform/android/kotlin/com/ubseds/gs26"
        bridge = (root / "ProximityBridge.kt").read_text(encoding="utf-8")
        start = bridge[bridge.index("fun start(context: Context)"):]
        start = start[:start.index("startForegroundService")]
        self.assertNotIn("validCenter", start, "no centre is needed for the service")
        service = (root / "ProximityService.kt").read_text(encoding="utf-8")
        self.assertNotIn("Geofenc", service)

    def test_reports_carry_the_reason_they_cannot_tell(self):
        model = (ROOT / "src/telemetry_dashboard/safety/proximity_lock.rs").read_text(encoding="utf-8")
        for value in ["NoFix", "NoReference", "AwaitingPermission"]:
            self.assertIn(value, model)
        self.assertIn("pub cannot_tell: Option<CannotTell>,", model)
        self.assertIn("pub unknown_reason: Option<String>,", model)
