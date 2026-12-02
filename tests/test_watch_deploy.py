"""Watch deploy actions: device discovery parsing, selection, profile checks,
command lines and error messages.

Runs anywhere: xcrun, ios-deploy, adb and Gradle are never started (the
process helpers are mocked with the tools' sample output)."""
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import plistlib
import shlex
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from scripts import build_targets as targets  # noqa: E402
from scripts import watch_deploy as wd  # noqa: E402

APPLE_WATCH_TOOL_PROBLEM = targets.apple_watch_tool_problem  # unpatched, for the preflight tests

spec = importlib.util.spec_from_file_location("watch_deploy_build", ROOT / "build.py")
build = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = build
spec.loader.exec_module(build)

PHONE_ID = "com.UBSEDS.GS26"
WATCH_ID = "com.UBSEDS.GS26.watchkitapp"
WIDGET_ID = "com.UBSEDS.GS26.watchkitapp.widgets"
WATCH_CORE_ID = "8A3C1F52-6E0B-4F3D-9C2A-1B7E5D4C3B2A"
WATCH_UDID = "00008301-0012345678901234"

DEVICECTL_JSON = {
    "info": {"outcome": "success"},
    "result": {"devices": [
        {"identifier": "11111111-2222-3333-4444-555555555555",
         "connectionProperties": {"pairingState": "paired", "transportType": "wired", "tunnelState": "connected"},
         "deviceProperties": {"name": "Rylan's iPhone", "osVersionNumber": "18.1", "developerModeStatus": "enabled"},
         "hardwareProperties": {"deviceType": "iPhone", "platform": "iOS", "udid": "00008110-000A11112222801E",
                                "marketingName": "iPhone 15 Pro", "reality": "physical"}},
        {"identifier": WATCH_CORE_ID,
         "connectionProperties": {"pairingState": "paired", "tunnelState": "disconnected"},
         "deviceProperties": {"name": "Rylan's Apple Watch", "osVersionNumber": "11.1", "developerModeStatus": "enabled"},
         "hardwareProperties": {"deviceType": "appleWatch", "platform": "watchOS", "udid": WATCH_UDID,
                                "marketingName": "Apple Watch Series 9", "productType": "Watch7,3", "reality": "physical"}},
        {"identifier": "99999999-0000-0000-0000-000000000000",
         "deviceProperties": {"name": "Virtual watch"},
         "hardwareProperties": {"deviceType": "appleWatch", "platform": "watchOS", "reality": "virtual"}},
    ]},
}

DEVICECTL_TABLE = """\
Devices:
Name                  Hostname                                  Identifier                             State                Model
-------------------   ---------------------------------------   ------------------------------------   ------------------   -----------------------------
Rylan's iPhone        Rylans-iPhone.coredevice.local            11111111-2222-3333-4444-555555555555   available (paired)   iPhone 15 Pro (iPhone16,1)
Rylan's Apple Watch   Rylans-Apple-Watch.coredevice.local       8A3C1F52-6E0B-4F3D-9C2A-1B7E5D4C3B2A   available (paired)   Apple Watch Series 9 (Watch7,3)
"""

SIMCTL_PAIRS = {"pairs": {
    "PAIR-A": {"watch": {"name": "Apple Watch Series 10 (46mm)", "udid": "W-A", "state": "Shutdown"},
               "phone": {"name": "iPhone 16 Pro", "udid": "P-A", "state": "Shutdown"}, "state": "(active, disconnected)"},
    "PAIR-B": {"watch": {"name": "Apple Watch Ultra 2 (49mm)", "udid": "W-B", "state": "Shutdown"},
               "phone": {"name": "iPhone 16", "udid": "P-B", "state": "Booted"}, "state": "(inactive, disconnected)"},
}}

SIMCTL_PAIRS_INACTIVE = {"pairs": {
    "PAIR-A": dict(SIMCTL_PAIRS["pairs"]["PAIR-A"], state="(inactive, disconnected)"),
    "PAIR-B": SIMCTL_PAIRS["pairs"]["PAIR-B"],
}}

# The Mac's case: a second, disconnected pairing of the same two devices next to the live one.
SIMCTL_PAIRS_STALE = {"pairs": {
    "99946B82-0000-0000-0000-000000000000": {
        "watch": {"name": "Apple Watch Series 10 (46mm)", "udid": "W-LIVE", "state": "Booted"},
        "phone": {"name": "iPhone 16 Pro", "udid": "P-LIVE", "state": "Booted"}, "state": "(active, disconnected)"},
    "0FBEFB9B-0000-0000-0000-000000000000": {
        "watch": {"name": "Apple Watch Series 10 (46mm)", "udid": "W-LIVE", "state": "Booted"},
        "phone": {"name": "iPhone 16 Pro", "udid": "P-LIVE", "state": "Booted"}, "state": "(active, connected)"},
    "OTHER-PAIR": {
        "watch": {"name": "Apple Watch Ultra 2 (49mm)", "udid": "W-OTHER", "state": "Shutdown"},
        "phone": {"name": "iPhone 16", "udid": "P-OTHER", "state": "Shutdown"}, "state": "(inactive, disconnected)"},
}}

SIMCTL_RUNTIMES = {"runtimes": [
    {"identifier": "com.apple.CoreSimulator.SimRuntime.iOS-17-5", "name": "iOS 17.5", "version": "17.5",
     "platform": "iOS", "isAvailable": True,
     "supportedDeviceTypes": [{"identifier": "iPhone-15", "name": "iPhone 15", "productFamily": "iPhone"}]},
    {"identifier": "com.apple.CoreSimulator.SimRuntime.iOS-18-1", "name": "iOS 18.1", "version": "18.1",
     "platform": "iOS", "isAvailable": True,
     "supportedDeviceTypes": [{"identifier": "iPad-Air", "name": "iPad Air", "productFamily": "iPad"},
                              {"identifier": "iPhone-16", "name": "iPhone 16", "productFamily": "iPhone"},
                              {"identifier": "iPhone-16-Pro", "name": "iPhone 16 Pro", "productFamily": "iPhone"}]},
    {"identifier": "com.apple.CoreSimulator.SimRuntime.watchOS-11-1", "name": "watchOS 11.1", "version": "11.1",
     "platform": "watchOS", "isAvailable": True,
     "supportedDeviceTypes": [{"identifier": "Watch-S10-46", "name": "Apple Watch Series 10 (46mm)",
                               "productFamily": "Apple Watch"}]},
    {"identifier": "com.apple.CoreSimulator.SimRuntime.watchOS-12-0", "name": "watchOS 12.0", "version": "12.0",
     "platform": "watchOS", "isAvailable": False, "supportedDeviceTypes": []},
]}

ADB_DEVICES = """\
* daemon started successfully
List of devices attached
R5CT1234ABC\tdevice
192.168.1.42:41235\tdevice
emulator-5554\tdevice
emulator-5556\tdevice
"""
CHARACTERISTICS = {"R5CT1234ABC": "phone", "192.168.1.42:41235": "nosdcard,watch",
                   "emulator-5554": "emulator,watch", "emulator-5556": "emulator"}


def dev_profile(bundle, devices=("00008110-000A11112222801E", WATCH_UDID), task_allow=True):
    return {"Entitlements": {"application-identifier": f"TEAMID1234.{bundle}", "get-task-allow": task_allow},
            "ProvisionedDevices": list(devices)}


def write_plist(path, data):
    path.mkdir(parents=True, exist_ok=True)
    with (path / "Info.plist").open("wb") as f:
        plistlib.dump(data, f)


def fake_watch_app(path, bundle=WATCH_ID, companion=PHONE_ID, version="0.4.0", build_number="44", binary=b"watch"):
    write_plist(path, {"CFBundleIdentifier": bundle, "WKCompanionAppBundleIdentifier": companion,
                       "CFBundleShortVersionString": version, "CFBundleVersion": build_number,
                       "CFBundleExecutable": "GS26Watch"})
    (path / "GS26Watch").write_bytes(binary)
    return path


class FakeClock:
    """Stands in for time.monotonic/time.sleep in the companion-install wait."""
    def __init__(self):
        self.now = 0.0
        self.sleeps = []

    def clock(self):
        return self.now

    def sleep(self, seconds):
        self.sleeps.append(seconds)
        self.now += seconds


def add_widget(watch_app):
    """A built watch app carrying the push-to-talk widget extension."""
    write_plist(Path(watch_app) / "PlugIns" / targets.WATCH_WIDGET_APPEX, {"CFBundleIdentifier": WIDGET_ID})
    return Path(watch_app) / "PlugIns" / targets.WATCH_WIDGET_APPEX


def commands(run_mock):
    return [[str(p) for p in c.args[0]] for c in run_mock.call_args_list]


class DevicectlParsing(unittest.TestCase):
    def test_json_lists_physical_phone_and_watch(self):
        devices = wd.parse_devicectl_json(json.dumps(DEVICECTL_JSON))
        self.assertEqual([d.kind for d in devices], ["phone", "watch"])
        watch = devices[1]
        self.assertEqual((watch.identifier, watch.udid, watch.name), (WATCH_CORE_ID, WATCH_UDID, "Rylan's Apple Watch"))
        self.assertEqual((watch.developer_mode, watch.tunnel_state), ("enabled", "disconnected"))

    def test_table_fallback(self):
        devices = wd.parse_devicectl_table(DEVICECTL_TABLE)
        self.assertEqual([(d.name, d.kind) for d in devices], [("Rylan's iPhone", "phone"), ("Rylan's Apple Watch", "watch")])
        self.assertEqual(devices[1].identifier, WATCH_CORE_ID)

    def test_bad_json_is_a_clear_error(self):
        with self.assertRaisesRegex(wd.WatchDeployError, "devicectl device list"):
            wd.parse_devicectl_json("not json")

    def test_select_single_watch_by_default_and_by_name_udid_identifier(self):
        devices = wd.parse_devicectl_json(json.dumps(DEVICECTL_JSON))
        self.assertEqual(wd.select_apple_watch(devices).identifier, WATCH_CORE_ID)
        for wanted in ["rylan's apple watch", WATCH_UDID, WATCH_CORE_ID.lower()]:
            self.assertEqual(wd.select_apple_watch(devices, wanted).identifier, WATCH_CORE_ID)

    def test_no_watch(self):
        phone_only = [d for d in wd.parse_devicectl_json(json.dumps(DEVICECTL_JSON)) if d.kind == "phone"]
        with self.assertRaises(wd.WatchDeployError) as ctx:
            wd.select_apple_watch(phone_only)
        self.assertIn("No paired Apple Watch", str(ctx.exception))
        self.assertIn("watch=skip", str(ctx.exception))

    def test_several_watches_need_a_choice(self):
        a = wd.AppleDevice("A", "Work Watch", "watch")
        b = wd.AppleDevice("B", "Home Watch", "watch")
        with self.assertRaisesRegex(wd.WatchDeployError, "watch=<name"):
            wd.select_apple_watch([a, b])
        self.assertEqual(wd.select_apple_watch([a, b], "home watch").identifier, "B")
        with self.assertRaisesRegex(wd.WatchDeployError, "No Apple Watch matches watch=Other"):
            wd.select_apple_watch([a, b], "Other")

    def test_wanted_device_that_is_not_a_watch(self):
        devices = wd.parse_devicectl_json(json.dumps(DEVICECTL_JSON))
        with self.assertRaisesRegex(wd.WatchDeployError, "not an Apple Watch"):
            wd.select_apple_watch(devices, "Rylan's iPhone")

    def test_developer_mode_off(self):
        watch = wd.AppleDevice("A", "Rylan's Apple Watch", "watch", developer_mode="disabled")
        with self.assertRaisesRegex(wd.WatchDeployError, "Developer Mode is off on Rylan's Apple Watch"):
            wd.select_apple_watch([watch])

    def test_command_lines(self):
        self.assertEqual(wd.devicectl_list_command("/tmp/d.json"),
                         ["xcrun", "devicectl", "list", "devices", "--json-output", "/tmp/d.json"])
        self.assertEqual(wd.devicectl_install_command("ID", Path("/a/GS26.app/Watch/GS26Watch.app")),
                         ["xcrun", "devicectl", "device", "install", "app", "--device", "ID", "/a/GS26.app/Watch/GS26Watch.app"])
        self.assertFalse(hasattr(wd, "devicectl_launch_command"))  # install only, like ios_deploy

    def test_unreachable_note_and_manual_instructions(self):
        for state in ["connected", "disconnected", ""]:
            self.assertIsNone(wd.watch_unreachable_note(wd.AppleDevice("A", "W", "watch", tunnel_state=state)))
        self.assertIn("charger", wd.watch_unreachable_note(wd.AppleDevice("A", "W", "watch", tunnel_state="unavailable")))
        text = wd.watch_manual_install_instructions(PHONE_ID)
        self.assertIn("Available Apps", text)
        self.assertIn("Automatic App Install", text)

    def test_install_failure_help(self):
        idle = wd.AppleDevice("A", "Rylan's Apple Watch", "watch", tunnel_state="disconnected")
        text = wd.watch_install_failure_help(idle)
        for needle in ["Rylan's Apple Watch", "unlocked", "charger", "Developer Mode", "Devices and",
                       "watchos_deploy with_ios", "companion install"]:
            self.assertIn(needle, text)
        self.assertNotIn("unavailable to Xcode", text)
        self.assertIn("unavailable to Xcode", wd.watch_install_failure_help(
            wd.AppleDevice("A", "W", "watch", tunnel_state="unavailable")))


class BundleAndProfileChecks(unittest.TestCase):
    def test_watch_bundle_id_must_be_phone_id_plus_watchkitapp(self):
        with tempfile.TemporaryDirectory() as d:
            ok = fake_watch_app(Path(d) / "ok.app")
            self.assertEqual(wd.check_watch_app_bundle(ok, PHONE_ID), WATCH_ID)
            wrong = fake_watch_app(Path(d) / "wrong.app", bundle="com.UBSEDS.GS26.watch")
            with self.assertRaisesRegex(wd.WatchDeployError, r"'com\.UBSEDS\.GS26\.watch', expected 'com\.UBSEDS\.GS26\.watchkitapp'"):
                wd.check_watch_app_bundle(wrong, PHONE_ID)
            companion = fake_watch_app(Path(d) / "companion.app", companion="com.example.Other")
            with self.assertRaisesRegex(wd.WatchDeployError, "WKCompanionAppBundleIdentifier"):
                wd.check_watch_app_bundle(companion, PHONE_ID)

    def test_development_profile_problems(self):
        match = build._profile_matches_bundle
        self.assertIsNone(wd.development_profile_problem(dev_profile(WATCH_ID), WATCH_ID, match, WATCH_UDID))
        self.assertIsNone(wd.development_profile_problem(dev_profile("com.UBSEDS.*"), WATCH_ID, match))
        self.assertIn("not a development profile",
                      wd.development_profile_problem(dev_profile(WATCH_ID, task_allow=False), WATCH_ID, match))
        self.assertIn(f"not {WATCH_ID}", wd.development_profile_problem(dev_profile(PHONE_ID), WATCH_ID, match))
        self.assertIn("no ProvisionedDevices", wd.development_profile_problem(dev_profile(WATCH_ID, devices=()), WATCH_ID, match))
        self.assertIn("does not list device 0000-OTHER",
                      wd.development_profile_problem(dev_profile(WATCH_ID), WATCH_ID, match, "0000-OTHER"))

    def test_watch_development_profile_lookup_mirrors_the_ios_one(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            profile = root / "elsewhere.mobileprovision"
            profile.write_bytes(b"x")
            with patch.dict(os.environ, {"IOS_WATCH_DEVELOPMENT_MOBILEPROVISION": str(profile)}):
                self.assertEqual(build.ios_watch_mobileprovision_path("development", root, bundle_id=WATCH_ID), profile)
            with patch.dict(os.environ, {"IOS_WATCH_DEVELOPMENT_MOBILEPROVISION": str(root / "missing")}):
                with self.assertRaisesRegex(FileNotFoundError, "IOS_WATCH_DEVELOPMENT_MOBILEPROVISION does not exist"):
                    build.ios_watch_mobileprovision_path("development", root, bundle_id=WATCH_ID)
            with patch.dict(os.environ, {"IOS_WATCH_DEVELOPMENT_MOBILEPROVISION": ""}), \
                 patch.object(build, "_find_installed_ios_development_profile", return_value=None) as installed:
                with self.assertRaisesRegex(RuntimeError, "Missing Apple Watch development provisioning profile") as ctx:
                    build.ios_watch_mobileprovision_path("development", root, bundle_id=WATCH_ID)
                self.assertIn("Groundstation_watch_dev.mobileprovision", str(ctx.exception))
                installed.assert_called_once_with(root, WATCH_ID)
                local = root / "Groundstation_watch_dev.mobileprovision"
                local.write_bytes(b"x")
                self.assertEqual(build.ios_watch_mobileprovision_path("development", root, bundle_id=WATCH_ID), local)
            with patch.dict(os.environ, {"IOS_WATCH_DISTRIBUTION_MOBILEPROVISION": ""}):
                with self.assertRaisesRegex(RuntimeError, "IOS_WATCH_DISTRIBUTION_MOBILEPROVISION"):
                    build.ios_watch_mobileprovision_path("distribution", root)


class WatchOSDeviceDeploy(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.product = fake_watch_app(targets.watchos_product(self.root, "watchos", False))
        self.app = self.root / "dist" / build.APP_BUNDLE_NAME
        self.profiles = {"phone.mobileprovision": dev_profile(PHONE_ID), "watch.mobileprovision": dev_profile(WATCH_ID)}
        self.stack = contextlib.ExitStack()
        self.addCleanup(self.stack.close)
        self.addCleanup(self.tmp.cleanup)
        p = lambda *a, **k: self.stack.enter_context(patch.object(*a, **k))
        p(build.platform, "system", return_value="Darwin")
        self.preflight = p(targets, "apple_watch_tool_problem", return_value=None)
        p(build, "_bundle_identifier", return_value=PHONE_ID)
        self.devices = p(build, "_devicectl_devices", return_value=wd.parse_devicectl_json(json.dumps(DEVICECTL_JSON)))
        p(build, "ios_development_mobileprovision_path", return_value=Path("phone.mobileprovision"))
        p(build, "ios_watch_mobileprovision_path", return_value=Path("watch.mobileprovision"))
        p(build, "_decode_mobileprovision", side_effect=lambda path, _root: self.profiles[path.name])
        self.build_frontend = p(build, "build_frontend")
        self.package = p(build, "package_ios_ipa_with_script", side_effect=self._sign)
        p(build, "_select_ios_device_udids", return_value=["00008110-000A11112222801E"])
        self.run = p(build, "run", side_effect=self._run)
        # Installed versions per (device identifier, bundle id); ios-deploy of the phone app
        # makes the fake iPhone deliver its embedded watch app after `companion_polls` probes.
        self.installed = {}
        self.companion_polls = 2
        self.companion_arrives = True
        self.probes = []
        p(build, "_devicectl_app_version", side_effect=self._app_version)
        self.fake_clock = FakeClock()
        p(build, "_companion_clock", side_effect=self.fake_clock.clock)
        p(build, "_companion_sleep", side_effect=self.fake_clock.sleep)
        self.out = self.stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
        self.err = self.stack.enter_context(contextlib.redirect_stderr(io.StringIO()))
        self.signed = self.root / "target/watch/watchos-signed" / targets.WATCH_APP_NAME
        (self.root / "scripts").mkdir()
        (self.root / "scripts/ios_package_sign.sh").write_text("")  # never run: `run` is mocked

    def _run(self, cmd, **_kwargs):
        if cmd and cmd[0] == "ios-deploy":
            self.phone_installed_at = len(self.probes)

    def _app_version(self, _root, identifier, bundle_id):
        self.probes.append((identifier, bundle_id))
        start = getattr(self, "phone_installed_at", None)
        if (identifier, bundle_id) == (WATCH_CORE_ID, WATCH_ID) and start is not None and self.companion_arrives \
                and len(self.probes) - start > self.companion_polls:
            return wd.read_bundle_version(self.app / "Watch" / targets.WATCH_APP_NAME)
        return self.installed.get((identifier, bundle_id))

    def _sign(self, root, *, sign_kind, debug_mode, watch_app):
        self.assertEqual(sign_kind, "development")
        fake_watch_app(self.app / "Watch" / targets.WATCH_APP_NAME)
        return root / "dist/ipas/UBSEDS GS Development.ipa"

    # Default: only the watch app is built, signed and installed.

    def test_default_builds_signs_and_installs_only_the_watch_app(self):
        udids, watch, bundle = build.watchos_device_deploy(self.root)
        self.assertEqual((udids, watch, bundle), ([], "Rylan's Apple Watch", PHONE_ID))
        self.build_frontend.assert_not_called()
        self.package.assert_not_called()
        build._select_ios_device_udids.assert_not_called()
        cmds = commands(self.run)
        self.assertEqual([c[0] for c in cmds[:2]], ["xcodegen", "xcodebuild"])
        self.assertIn("-sdk", cmds[1])
        self.assertEqual(cmds[1][cmds[1].index("-sdk") + 1], "watchos")
        # The watch app is signed on its own with the watch profile (dev, get-task-allow).
        self.assertEqual(cmds[2][:4], ["bash", str(self.root / "scripts/ios_package_sign.sh"),
                                       str(self.signed.resolve()), str(Path("watch.mobileprovision").resolve())])
        self.assertEqual(self.run.call_args_list[2].kwargs["env"]["GET_TASK_ALLOW"], "true")
        self.assertTrue((self.signed / "Info.plist").is_file())
        self.assertEqual(cmds[3], wd.devicectl_install_command(WATCH_CORE_ID, self.signed))
        self.assertEqual(len(cmds), 4)
        joined = " ".join(" ".join(c) for c in cmds)
        self.assertNotIn("ios-deploy", joined)
        self.assertNotIn("dx", [c[0] for c in cmds])
        self.assertFalse(any("launch" in c for c in cmds))
        self.preflight.assert_called_once_with(xcodegen=True, ios_deploy=False)
        self.assertIn("open GS26 from the app list on Rylan's Apple Watch", self.out.getvalue())

    def test_default_checks_only_the_watch_profile(self):
        build.watchos_device_deploy(self.root, use_existing=True)
        build.ios_development_mobileprovision_path.assert_not_called()
        build.ios_watch_mobileprovision_path.assert_called_once_with("development", self.root, bundle_id=WATCH_ID)
        self.profiles["phone.mobileprovision"] = dev_profile(PHONE_ID, task_allow=False)  # irrelevant by default
        build.watchos_device_deploy(self.root, use_existing=True)
        self.run.reset_mock()
        self.profiles["watch.mobileprovision"] = dev_profile(WATCH_ID, devices=("OTHER",))
        with self.assertRaisesRegex(wd.WatchDeployError, f"Apple Watch .* does not list device {WATCH_UDID}"):
            build.watchos_device_deploy(self.root)
        self.run.assert_not_called()  # checked before building

    def test_default_preflight_does_not_need_ios_deploy(self):
        build.watchos_device_deploy(self.root, use_existing=True)
        self.preflight.assert_called_once_with(xcodegen=False, ios_deploy=False)
        # Without ios-deploy installed, the watch-only preflight passes; with_ios still asks for it.
        which = {"xcodegen": "/b/xcodegen", "xcrun": "/b/xcrun", "xcodebuild": "/b/xcodebuild"}.get
        self.assertIsNone(APPLE_WATCH_TOOL_PROBLEM(ios_deploy=False, which=which, xcode_ok=lambda: True))
        self.assertIn("brew install ios-deploy",
                      APPLE_WATCH_TOOL_PROBLEM(ios_deploy=True, which=which, xcode_ok=lambda: True))

    def test_default_companion_id_is_still_checked(self):
        fake_watch_app(self.product, companion="com.other.app")
        with self.assertRaisesRegex(wd.WatchDeployError, "WKCompanionAppBundleIdentifier"):
            build.watchos_device_deploy(self.root, use_existing=True)
        self.run.assert_not_called()

    def test_default_install_failure_explains_and_suggests_with_ios(self):
        self.run.side_effect = lambda cmd, **_: (_ for _ in ()).throw(subprocess.CalledProcessError(1, cmd)) \
            if cmd[:3] == ["xcrun", "devicectl", "device"] else None
        with self.assertRaises(wd.WatchDeployError) as ctx:
            build.watchos_device_deploy(self.root, use_existing=True)
        text = str(ctx.exception)
        for needle in ["unlocked", "charger", "Developer Mode", "Devices and", "watchos_deploy with_ios"]:
            self.assertIn(needle, text)
        self.assertNotIn("ios-deploy", " ".join(" ".join(c) for c in commands(self.run)))

    def test_default_rejects_phone_only_options(self):
        with self.assertRaisesRegex(wd.WatchDeployError, "with_ios"):
            build.watchos_device_deploy(self.root, watch_wanted="skip")
        with self.assertRaisesRegex(wd.WatchDeployError, "with_ios"):
            build.watchos_device_deploy(self.root, phone_wanted="PHONE-UDID")
        self.run.assert_not_called()

    def test_default_never_installs_the_phone_app_and_warns_about_a_different_phone_version(self):
        self.installed[("11111111-2222-3333-4444-555555555555", PHONE_ID)] = wd.BundleVersion("0.3.9", "38")
        build.watchos_device_deploy(self.root, use_existing=True)
        self.package.assert_not_called()
        self.assertNotIn("ios-deploy", " ".join(" ".join(c) for c in commands(self.run)))
        self.assertIn(("11111111-2222-3333-4444-555555555555", PHONE_ID), self.probes)
        self.assertIn(f"has {PHONE_ID} 0.3.9 (38), this watch build is 0.4.0 (44)", self.err.getvalue())
        self.assertIn("watchos_deploy with_ios", self.err.getvalue())

    def test_default_same_phone_version_is_quiet(self):
        self.installed[("11111111-2222-3333-4444-555555555555", PHONE_ID)] = wd.BundleVersion("0.4.0", "44")
        build.watchos_device_deploy(self.root, use_existing=True)
        self.assertNotIn("Warning", self.err.getvalue())

    # with_ios: the phone app only; the iPhone's companion install delivers the watch app.

    def test_builds_signs_installs_phone_then_waits_for_the_companion_install(self):
        udids, watch, bundle = build.watchos_device_deploy(self.root, with_ios=True)
        self.assertEqual((udids, watch, bundle), (["00008110-000A11112222801E"], "Rylan's Apple Watch", PHONE_ID))
        self.build_frontend.assert_called_once_with(self.root, platform_name="ios", rust_target="aarch64-apple-ios",
                                                    debug_mode=False, max_size=False)
        self.package.assert_called_once_with(self.root, sign_kind="development", debug_mode=False, watch_app=self.product)
        cmds = commands(self.run)
        self.assertEqual([c[0] for c in cmds[:2]], ["xcodegen", "xcodebuild"])
        self.assertIn("ARCHS=arm64_32 arm64", cmds[1])
        self.assertEqual(cmds[2], ["ios-deploy", "--id", "00008110-000A11112222801E", "--bundle", str(self.app)])
        # No direct watch install: it would race the iPhone's own companion install.
        self.assertEqual(len(cmds), 3)
        self.assertFalse(any(c[:4] == ["xcrun", "devicectl", "device", "install"] for c in cmds))
        # Polled the watch until it reported the embedded 0.4.0 (44), then re-checked after the settle delay.
        watch_probes = [x for x in self.probes if x == (WATCH_CORE_ID, WATCH_ID)]
        self.assertEqual(len(watch_probes), 1 + self.companion_polls + 1 + 1)  # pre-check, misses, hit, settle
        self.assertIn(build.WATCH_COMPANION_SETTLE_S, self.fake_clock.sleeps)
        self.assertIn(f"Companion install done: Rylan's Apple Watch has {WATCH_ID} 0.4.0 (44)", self.out.getvalue())
        self.assertFalse(any("launch" in c for c in cmds))
        self.preflight.assert_called_once_with(xcodegen=True, ios_deploy=True)
        self.assertIn("open GS26 from the app list on Rylan's Apple Watch", self.out.getvalue())

    def test_missing_tools_stop_before_any_device_or_build_work(self):
        self.preflight.return_value = "xcodegen and ios-deploy not found: brew install xcodegen ios-deploy"
        with self.assertRaisesRegex(wd.WatchDeployError, "(?s)watchos_deploy needs tools.*brew install xcodegen ios-deploy"):
            build.watchos_device_deploy(self.root, with_ios=True)
        self.devices.assert_not_called()
        self.build_frontend.assert_not_called()
        self.run.assert_not_called()

    def test_existing_does_not_need_xcodegen(self):
        build.watchos_device_deploy(self.root, use_existing=True, with_ios=True)
        self.preflight.assert_called_once_with(xcodegen=False, ios_deploy=True)

    def test_existing_reuses_builds_and_phone_flag_selects_the_iphone(self):
        build.watchos_device_deploy(self.root, use_existing=True, phone_wanted="PHONE-UDID", watch_wanted="Rylan's Apple Watch",
                                    with_ios=True)
        self.build_frontend.assert_not_called()
        cmds = commands(self.run)
        self.assertEqual(cmds[0], ["ios-deploy", "--id", "PHONE-UDID", "--bundle", str(self.app)])
        build._select_ios_device_udids.assert_not_called()

    def test_companion_install_timeout_explains_without_a_direct_install(self):
        self.companion_arrives = False
        self.installed[(WATCH_CORE_ID, WATCH_ID)] = wd.BundleVersion("0.4.0", "43")
        with patch.dict(os.environ, {"GS26_WATCH_COMPANION_TIMEOUT": "60"}), \
                self.assertRaises(wd.WatchDeployError) as ctx:
            build.watchos_device_deploy(self.root, use_existing=True, with_ios=True)
        text = str(ctx.exception)
        for needle in ["within 60 s", "reports 0.4.0 (43)", "NOT installed directly", "appconduitd", "Console.app",
                       f"devicectl device info apps --device {WATCH_CORE_ID} --bundle-id {WATCH_ID}"]:
            self.assertIn(needle, text)
        self.assertGreaterEqual(self.fake_clock.now, 60)
        self.assertFalse(any(c[:4] == ["xcrun", "devicectl", "device", "install"] for c in commands(self.run)))

    def test_companion_install_that_disappears_after_settling_fails(self):
        arrived = []

        def flaky(_root, identifier, bundle_id):
            if (identifier, bundle_id) != (WATCH_CORE_ID, WATCH_ID) or not hasattr(self, "phone_installed_at"):
                return None
            arrived.append(1)
            # Installed on the first poll, then appconduitd marks it not installed (ACXErrorDomain 12).
            return wd.read_bundle_version(self.app / "Watch" / targets.WATCH_APP_NAME) if len(arrived) == 1 else None
        build._devicectl_app_version.side_effect = flaky
        with patch.dict(os.environ, {"GS26_WATCH_COMPANION_TIMEOUT": "30"}), \
                self.assertRaisesRegex(wd.WatchDeployError, "does not report it installed"):
            build.watchos_device_deploy(self.root, use_existing=True, with_ios=True)

    def test_same_build_already_on_the_watch_is_noted(self):
        self.installed[(WATCH_CORE_ID, WATCH_ID)] = wd.BundleVersion("0.4.0", "44")
        build.watchos_device_deploy(self.root, use_existing=True, with_ios=True)
        self.assertIn("cannot tell", self.err.getvalue())

    def test_watch_skip_installs_through_the_iphone(self):
        _udids, watch, _bundle = build.watchos_device_deploy(self.root, use_existing=True, watch_wanted="skip", with_ios=True)
        self.assertIsNone(watch)
        self.devices.assert_not_called()
        self.assertEqual(self.probes, [])  # no watch to ask
        self.assertNotIn("devicectl", " ".join(" ".join(c) for c in commands(self.run)))
        self.assertIn("Available Apps", self.out.getvalue())

    def test_profiles_are_checked_before_building(self):
        cases = {
            "phone.mobileprovision": (dev_profile(PHONE_ID, task_allow=False), "iOS development provisioning profile .* not a development profile"),
            "watch.mobileprovision": (dev_profile(WATCH_ID, devices=("OTHER",)), f"Apple Watch .* does not list device {WATCH_UDID}"),
        }
        for name, (info, message) in cases.items():
            with self.subTest(name=name):
                saved = self.profiles[name]
                self.profiles[name] = info
                with self.assertRaisesRegex(wd.WatchDeployError, message):
                    build.watchos_device_deploy(self.root, with_ios=True)
                self.profiles[name] = saved
        self.build_frontend.assert_not_called()
        self.run.assert_not_called()

    def test_missing_watch_profile(self):
        build.ios_watch_mobileprovision_path.side_effect = RuntimeError("Missing Apple Watch development provisioning profile.")
        with self.assertRaisesRegex(wd.WatchDeployError, "Missing Apple Watch development provisioning profile"):
            build.watchos_device_deploy(self.root)

    def test_bundle_id_mismatch_stops_before_signing(self):
        fake_watch_app(self.product, bundle="com.UBSEDS.GS26.watch")
        with self.assertRaisesRegex(wd.WatchDeployError, "expected 'com.UBSEDS.GS26.watchkitapp'"):
            build.watchos_device_deploy(self.root, use_existing=True, with_ios=True)
        self.package.assert_not_called()

    # Optional push-to-talk widget extension.

    def test_without_a_widget_profile_the_watch_app_is_signed_without_the_widget(self):
        add_widget(self.product)
        with patch.object(build, "_find_installed_ios_development_profile", return_value=None):
            udids, watch, _bundle = build.watchos_device_deploy(self.root)
        self.assertEqual(watch, "Rylan's Apple Watch")
        self.assertIsNone(targets.watch_widget_appex(self.signed))
        self.assertFalse((self.signed / "PlugIns").exists())
        self.assertIsNotNone(targets.watch_widget_appex(self.product), "the unsigned build output keeps it")
        env = self.run.call_args_list[2].kwargs["env"]
        self.assertNotIn("WATCH_WIDGETS_PROVISION", env)
        self.assertIn(f"watch widget skipped: no development profile for {WIDGET_ID}; "
                      "create that App ID + profile to get the PTT complication", self.out.getvalue())
        self.assertEqual(commands(self.run)[-1], wd.devicectl_install_command(WATCH_CORE_ID, self.signed))

    def test_a_widget_profile_signs_and_keeps_the_widget(self):
        add_widget(self.product)
        local = self.root / "Groundstation_watch_widgets_dev.mobileprovision"
        local.write_bytes(b"x")
        self.profiles[local.name] = dev_profile(WIDGET_ID)
        with patch.object(build, "_find_installed_ios_development_profile", return_value=None):
            build.watchos_device_deploy(self.root)
        self.assertIsNotNone(targets.watch_widget_appex(self.signed))
        env = self.run.call_args_list[2].kwargs["env"]
        self.assertEqual(env["WATCH_WIDGETS_PROVISION"], str(local.resolve()))
        self.assertNotIn("watch widget skipped", self.out.getvalue())

    def test_a_widget_profile_without_this_watch_is_skipped_not_fatal(self):
        add_widget(self.product)
        local = self.root / "Groundstation_watch_widgets_dev.mobileprovision"
        local.write_bytes(b"x")
        self.profiles[local.name] = dev_profile(WIDGET_ID, devices=("OTHER",))
        with patch.object(build, "_find_installed_ios_development_profile", return_value=None):
            build.watchos_device_deploy(self.root)
        self.assertIsNone(targets.watch_widget_appex(self.signed))
        self.assertIn(f"does not list device {WATCH_UDID}", self.out.getvalue())
        self.assertIn("watch widget skipped", self.out.getvalue())

    def test_widget_profile_lookup_is_optional_and_newest_wins(self):
        with patch.dict(os.environ, {"IOS_WATCH_WIDGETS_DEVELOPMENT_MOBILEPROVISION": ""}), \
             patch.object(build, "_find_installed_ios_development_profile", return_value=None) as installed:
            self.assertIsNone(build.ios_watch_widgets_mobileprovision_path("development", self.root, bundle_id=WIDGET_ID))
            installed.assert_called_with(self.root, WIDGET_ID)
        installed_profile = Path("installed.mobileprovision")
        self.profiles[installed_profile.name] = dev_profile(WIDGET_ID)
        with patch.object(build, "_find_installed_ios_development_profile", return_value=installed_profile):
            self.assertEqual(build.ios_watch_widgets_mobileprovision_path("development", self.root, bundle_id=WIDGET_ID),
                             installed_profile)
        env_profile = self.root / "env.mobileprovision"
        env_profile.write_bytes(b"x")
        self.profiles[env_profile.name] = dev_profile(WIDGET_ID)
        with patch.dict(os.environ, {"IOS_WATCH_WIDGETS_DEVELOPMENT_MOBILEPROVISION": str(env_profile)}):
            self.assertEqual(build.ios_watch_widgets_mobileprovision_path("development", self.root, bundle_id=WIDGET_ID),
                             env_profile)
        with patch.dict(os.environ, {"IOS_WATCH_WIDGETS_DEVELOPMENT_MOBILEPROVISION": str(self.root / "missing")}):
            self.assertIsNone(build.ios_watch_widgets_mobileprovision_path("development", self.root, bundle_id=WIDGET_ID))
        self.assertIn("IOS_WATCH_WIDGETS_DEVELOPMENT_MOBILEPROVISION does not exist", self.err.getvalue())
        with patch.dict(os.environ, {"IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION": ""}):
            self.assertIsNone(build.ios_watch_widgets_mobileprovision_path("distribution", self.root, bundle_id=WIDGET_ID))

    def test_distribution_widget_profile_must_be_a_distribution_profile(self):
        store = self.root / "widget-appstore.mobileprovision"
        store.write_bytes(b"x")
        self.profiles[store.name] = {"Entitlements": {"application-identifier": f"TEAMID1234.{WIDGET_ID}",
                                                      "get-task-allow": False}}
        with patch.dict(os.environ, {"IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION": str(store)}):
            self.assertEqual(build.ios_watch_widgets_mobileprovision_path("distribution", self.root, bundle_id=WIDGET_ID),
                             store)
        development = self.root / "widget-dev.mobileprovision"
        development.write_bytes(b"x")
        self.profiles[development.name] = dev_profile(WIDGET_ID)
        with patch.dict(os.environ, {"IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION": str(development)}):
            self.assertIsNone(build.ios_watch_widgets_mobileprovision_path("distribution", self.root, bundle_id=WIDGET_ID))
        self.assertIn("is a development profile, not a distribution profile", self.out.getvalue())

    def test_embedded_watch_app_drops_or_keeps_the_widget_for_with_ios(self):
        embedded = add_widget(fake_watch_app(self.app / "Watch" / targets.WATCH_APP_NAME)).parent.parent
        with patch.object(build, "ios_watch_widgets_mobileprovision_path", return_value=None):
            self.assertIsNone(build._apply_watch_widget(self.root, embedded, "development", watch_bundle_id=WATCH_ID))
        self.assertIsNone(targets.watch_widget_appex(embedded))
        self.assertIn("watch widget skipped", self.out.getvalue())
        add_widget(embedded)
        with patch.object(build, "ios_watch_widgets_mobileprovision_path", return_value=Path("w.mobileprovision")) as lookup:
            self.assertEqual(build._apply_watch_widget(self.root, embedded, "distribution", watch_bundle_id=WATCH_ID),
                             Path("w.mobileprovision"))
        lookup.assert_called_once_with("distribution", self.root, bundle_id=WIDGET_ID, device_udid=None)
        self.assertIsNotNone(targets.watch_widget_appex(embedded))

    def test_devicectl_listing_is_read_from_the_json_file(self):
        self.stack.close()
        self.stack = contextlib.ExitStack()

        def fake_capture(cmd, cwd, env=None):
            Path(cmd[cmd.index("--json-output") + 1]).write_text(json.dumps(DEVICECTL_JSON))
            return ""
        with patch.object(build, "run_capture", side_effect=fake_capture) as capture, quiet():
            devices = build._devicectl_devices(self.root)
        self.assertEqual(capture.call_args.args[0][:4], ["xcrun", "devicectl", "list", "devices"])
        self.assertEqual([d.kind for d in devices], ["phone", "watch"])
        with patch.object(build, "run_capture", side_effect=subprocess.CalledProcessError(64, ["xcrun"])), quiet():
            with self.assertRaisesRegex(wd.WatchDeployError, "Xcode 15"):
                build._devicectl_devices(self.root)


def quiet():
    return contextlib.redirect_stdout(io.StringIO())


class SimctlParsing(unittest.TestCase):
    def test_pairs_prefer_active_then_booted(self):
        pairs = wd.parse_simctl_pairs(json.dumps(SIMCTL_PAIRS))
        self.assertEqual({p.pair_id for p in pairs}, {"PAIR-A", "PAIR-B"})
        self.assertEqual(wd.choose_sim_pair(pairs).pair_id, "PAIR-A")  # active beats booted
        self.assertEqual(wd.choose_sim_pair(wd.parse_simctl_pairs(json.dumps(SIMCTL_PAIRS_INACTIVE))).pair_id, "PAIR-B")
        shut = [p for p in pairs if p.pair_id == "PAIR-A"]
        self.assertTrue(shut[0].active)
        self.assertFalse([p for p in pairs if p.pair_id == "PAIR-B"][0].active)
        self.assertIsNone(wd.choose_sim_pair(wd.parse_simctl_pairs('{"pairs": {}}')))

    def test_runtime_and_device_type_choice(self):
        text = json.dumps(SIMCTL_RUNTIMES)
        ios, watch = wd.choose_runtime(text, "iOS"), wd.choose_runtime(text, "watchOS")
        self.assertEqual(ios["identifier"], "com.apple.CoreSimulator.SimRuntime.iOS-18-1")
        self.assertEqual(watch["identifier"], "com.apple.CoreSimulator.SimRuntime.watchOS-11-1")  # 12.0 unavailable
        self.assertEqual(wd.choose_device_type(ios, "iPhone")["identifier"], "iPhone-16-Pro")
        self.assertEqual(wd.choose_device_type(watch, "Apple Watch")["identifier"], "Watch-S10-46")
        with self.assertRaisesRegex(wd.WatchDeployError, "No watchOS simulator runtime"):
            wd.choose_runtime('{"runtimes": []}', "watchOS")

    def test_host_target(self):
        self.assertEqual(wd.simulator_target_name("arm64"), "watchos_sim")
        self.assertEqual(wd.simulator_target_name("x86_64"), "watchos_sim_intel")


APPCONDUITD_LOG = """\
Timestamp               Ty Process[PID:TID]
2026-11-30 21:04:10.120 Df appconduitd[812:9a1] [com.apple.appconduit:Install] Enqueued install of com.UBSEDS.GS26.watchkitapp
2026-11-30 21:14:11.502 E  appconduitd[812:9a1] [com.apple.appconduit:Install] Install failed: Error Domain=ACXErrorDomain Code=12 "Got error 12 in hello response from remote side"
2026-11-30 21:14:11.503 Df appconduitd[812:9a1] [com.apple.appconduit:Sync] Posting ACXApplicationsUpdated
"""


class WatchOSSimulatorDeploy(unittest.TestCase):
    def _deploy(self, machine, pairs_json, with_ios=False, *, companion="arrives", phone_app=None, log="",
                env=None, expect_error=None, registry="agrees", direct="ok"):
        """Runs watchos_simulator_deploy against fakes. companion: "arrives" (the iPhone simulator's
        companion install delivers the embedded watch app two polls after the phone install),
        "never", or "vanishes" (installed, then marked not installed). registry: what
        `simctl listapps` reports for the watch app: "agrees" (whatever the app container has) or
        "old" (an older build 43 whatever the container shows). direct: the fallback
        `simctl install` on the watch: "ok", "fails" (exit 1) or "stale" (exit 0 but listapps
        keeps build 43). phone_app: a phone app already installed on the iPhone simulator (its
        path), for the watch-only checks."""
        with tempfile.TemporaryDirectory() as d, quiet() as out, contextlib.redirect_stderr(io.StringIO()) as err:
            root = Path(d)
            name = wd.simulator_target_name(machine)
            product = fake_watch_app(targets.watchos_product(root, name, True))
            app = root / "dist" / build.APP_BUNDLE_NAME
            write_plist(app, {"CFBundleIdentifier": PHONE_ID})
            phone_app = phone_app(root) if callable(phone_app) else phone_app
            outputs = {("list", "pairs"): pairs_json, ("list", "runtimes"): json.dumps(SIMCTL_RUNTIMES)}
            created = iter(["NEW-PHONE\n", "NEW-WATCH\n"])
            state = {"phone_installed_at": None, "watch_polls": 0, "direct": False}
            probes = []
            clock = FakeClock()
            stale_watch = fake_watch_app(root / "sim-watch" / "old" / targets.WATCH_APP_NAME, build_number="43",
                                         binary=b"old")
            embedded = app / "Watch" / targets.WATCH_APP_NAME

            def container_path():
                if state["direct"]:
                    return stale_watch if direct == "stale" else embedded
                if state["phone_installed_at"] is None or companion == "never":
                    return None
                polls = state["watch_polls"] - state["phone_installed_at"]
                if companion == "vanishes" and polls > 3:
                    return None
                return embedded if polls > 2 else None

            def listapps():
                path = container_path()
                if registry == "old" and not (state["direct"] and direct == "ok"):
                    path = stale_watch
                apps = '{\n    "com.apple.Bridge" =     {\n        ApplicationType = System;\n' \
                       '        GroupContainers =         {\n            "group.com.apple.bridge" = "file:///g/";\n' \
                       '        };\n        SBAppTags =         (\n        );\n    };\n'
                if path is not None:
                    info = wd.read_bundle_version(path)
                    apps += (f'    "{WATCH_ID}" =     {{\n        ApplicationType = User;\n'
                             f'        Bundle = "file://{path}/";\n        CFBundleIdentifier = "{WATCH_ID}";\n'
                             f'        CFBundleShortVersionString = "{info.short}";\n'
                             f'        CFBundleVersion = {info.build};\n        Path = "{path}";\n'
                             '        SBAppTags =         (\n            hidden\n        );\n    };\n')
                return apps + "}\n"

            def capture(cmd, cwd, env=None):
                if cmd[2] == "create": return next(created)
                if cmd[2] == "pair": return "NEW-PAIR\n"
                return outputs[tuple(cmd[2:4])]

            def run_cmd(cmd, **_kw):
                if cmd[:3] == ["xcrun", "simctl", "install"] and Path(cmd[4]) == app:
                    state["phone_installed_at"] = state["watch_polls"]
                if with_ios and cmd[:3] == ["xcrun", "simctl", "install"] and Path(cmd[4]) == embedded:
                    if direct == "fails":
                        raise subprocess.CalledProcessError(1, cmd)
                    state["direct"] = True

            def probe(cmd, cwd):
                probes.append([str(c) for c in cmd])
                if cmd[2] == "spawn":
                    return log
                if cmd[2] == "listapps":
                    return listapps()
                udid, bundle = cmd[3], cmd[4]
                if bundle == PHONE_ID:
                    return f"{phone_app}\n" if phone_app else None
                state["watch_polls"] += 1
                path = container_path()
                return f"{path}\n" if path is not None else None
            tools = Mock()
            with patch.object(build.platform, "system", return_value="Darwin"), \
                 patch.object(targets, "apple_watch_tool_problem", return_value=None) as preflight, \
                 patch.object(build.platform, "machine", return_value=machine), \
                 patch.object(build, "_bundle_identifier", return_value=PHONE_ID), \
                 patch.object(build, "build_frontend") as build_frontend, \
                 patch.object(build, "_stage_app_bundle_from_dx", return_value=app) as stage, \
                 patch.object(build, "_ios_bundle_tools", return_value=tools), \
                 patch.object(build, "patch_plist"), \
                 patch.object(build, "run_capture", side_effect=capture) as run_capture, \
                 patch.object(build, "_probe_capture", side_effect=probe), \
                 patch.object(build, "_companion_clock", side_effect=clock.clock), \
                 patch.object(build, "_companion_sleep", side_effect=clock.sleep), \
                 patch.dict(os.environ, env or {}), \
                 patch.object(build, "run", side_effect=run_cmd) as run:
                if expect_error:
                    with self.assertRaises(wd.WatchDeployError) as ctx:
                        build.watchos_simulator_deploy(root, debug_mode=True, with_ios=with_ios)
                    result = ctx.exception
                else:
                    result = build.watchos_simulator_deploy(root, debug_mode=True, with_ios=with_ios)
            preflight.assert_called_once_with(xcodegen=True)
            if with_ios:
                build_frontend.assert_called_once_with(root, platform_name="ios", rust_target=targets.TARGETS[name].triple,
                                                       debug_mode=True, max_size=False)
                tools.validate_app.assert_called_once_with(app, targets.TARGETS[name].triple)
                self.assertTrue((app / "Watch/GS26Watch.app/Info.plist").is_file())
            else:
                build_frontend.assert_not_called()
                stage.assert_not_called()
                self.assertFalse((app / "Watch").exists())
            self.last = {"probes": probes, "clock": clock, "out": out.getvalue(), "err": err.getvalue()}
            return result, commands(run), [c.args[0] for c in run_capture.call_args_list], app, product

    def test_default_installs_only_the_watch_app_with_the_phone_booted(self):
        (phone, watch, bundle), cmds, captured, _app, product = self._deploy("arm64", '{"pairs": {}}')
        self.assertEqual((phone, watch, bundle), ("NEW-PHONE", "NEW-WATCH", PHONE_ID))
        self.assertIn(["xcrun", "simctl", "pair", "NEW-WATCH", "NEW-PHONE"], captured)
        self.assertEqual([c[0] for c in cmds[:2]], ["xcodegen", "xcodebuild"])
        self.assertEqual(cmds[2:], [
            ["codesign", "--force", "--sign", "-", "--timestamp=none", str(product)],
            ["xcrun", "simctl", "boot", "NEW-PHONE"], ["xcrun", "simctl", "bootstatus", "NEW-PHONE", "-b"],
            ["xcrun", "simctl", "boot", "NEW-WATCH"], ["xcrun", "simctl", "bootstatus", "NEW-WATCH", "-b"],
            ["open", "-a", "Simulator"],
            ["xcrun", "simctl", "install", "NEW-WATCH", str(product)],
            ["xcrun", "simctl", "launch", "NEW-WATCH", WATCH_ID],
        ])
        # The phone simulator's app was checked for an embedded watch app, but never reinstalled.
        self.assertEqual(self.last["probes"], [wd.simctl_app_container_command("NEW-PHONE", PHONE_ID)])

    def test_with_ios_installs_only_the_phone_and_waits_for_the_companion_install(self):
        (phone, watch, bundle), cmds, captured, app, _product = self._deploy("arm64", '{"pairs": {}}', with_ios=True)
        self.assertEqual((phone, watch, bundle), ("NEW-PHONE", "NEW-WATCH", PHONE_ID))
        self.assertIn(["xcrun", "simctl", "create", "GS26 iPhone", "iPhone-16-Pro", "com.apple.CoreSimulator.SimRuntime.iOS-18-1"], captured)
        self.assertIn(["xcrun", "simctl", "create", "GS26 Apple Watch", "Watch-S10-46", "com.apple.CoreSimulator.SimRuntime.watchOS-11-1"], captured)
        self.assertIn(["xcrun", "simctl", "pair", "NEW-WATCH", "NEW-PHONE"], captured)
        self.assertIn("ARCHS=arm64", cmds[1])
        embedded = str(app / "Watch/GS26Watch.app")
        self.assertEqual(cmds[2:], [
            ["codesign", "--force", "--sign", "-", "--timestamp=none", embedded],
            ["codesign", "--force", "--sign", "-", "--timestamp=none", str(app)],
            ["xcrun", "simctl", "boot", "NEW-PHONE"], ["xcrun", "simctl", "bootstatus", "NEW-PHONE", "-b"],
            ["xcrun", "simctl", "boot", "NEW-WATCH"], ["xcrun", "simctl", "bootstatus", "NEW-WATCH", "-b"],
            ["open", "-a", "Simulator"],
            ["xcrun", "simctl", "install", "NEW-PHONE", str(app)],
            ["xcrun", "simctl", "launch", "NEW-PHONE", PHONE_ID],
            ["xcrun", "simctl", "launch", "NEW-WATCH", WATCH_ID],
        ])
        # No direct watch install anywhere: it would race appconduitd's companion install.
        self.assertFalse(any(c[:4] == ["xcrun", "simctl", "install", "NEW-WATCH"] for c in cmds))
        self.assertNotIn("pair_activate", [c[2] for c in cmds if c[:2] == ["xcrun", "simctl"]])
        container = wd.simctl_app_container_command("NEW-WATCH", WATCH_ID)
        self.assertEqual(self.last["probes"].count(container), 4)  # 2 misses, the hit, the settle re-check
        self.assertIn(build.WATCH_COMPANION_SETTLE_S, self.last["clock"].sleeps)
        self.assertEqual(self.last["probes"][-1][:5], ["xcrun", "simctl", "spawn", "NEW-PHONE", "log"])
        self.assertEqual(self.last["probes"][-2], wd.simctl_listapps_command("NEW-WATCH"))  # registry confirms
        self.assertIn(f"Companion install done: GS26 Apple Watch has {WATCH_ID} 0.4.0 (44) (simctl listapps), still"
                      " installed after 15 s.", self.last["out"])
        self.assertIn("appconduitd logged no errors", self.last["out"])
        self.assertNotIn("Falling back", self.last["err"])
        self.assertNotIn("Direct install done", self.last["out"])

    def _assert_fell_back(self, cmds, app):
        embedded = str(app / "Watch/GS26Watch.app")
        direct = ["xcrun", "simctl", "install", "NEW-WATCH", embedded]
        self.assertIn(direct, cmds)
        self.assertLess(cmds.index(["xcrun", "simctl", "install", "NEW-PHONE", str(app)]), cmds.index(direct))
        self.assertLess(cmds.index(direct), cmds.index(["xcrun", "simctl", "launch", "NEW-PHONE", PHONE_ID]))
        self.assertIn("Falling back to a direct install of the watch app (the companion install did not land):\n"
                      f"  xcrun simctl install NEW-WATCH {shlex.quote(embedded)}", self.last["err"])
        self.assertIn("Direct install done (fallback; the companion install did not land): GS26 Apple Watch has "
                      f"{WATCH_ID} 0.4.0 (44) (simctl listapps), still installed after 15 s.", self.last["out"])
        self.assertEqual(self.last["probes"][-1], wd.simctl_listapps_command("NEW-WATCH"))

    def test_with_ios_matches_the_executable_not_only_the_version(self):
        # A leftover watch app with the same version/build but another binary is not the companion copy.
        stale = wd.BundleVersion("0.4.0", "44", "0" * 64)
        with patch.object(build, "_simctl_app_version", return_value=stale) as probe:
            _r, cmds, _c, app, _p = self._deploy("arm64", '{"pairs": {}}', with_ios=True, companion="never",
                                                 env={"GS26_WATCH_COMPANION_TIMEOUT": "20"})
        self.assertIn("within 20 s (the watch has 0.4.0 (44))", self.last["err"])
        self.assertGreater(probe.call_count, 1)
        self._assert_fell_back(cmds, app)

    def test_with_ios_timeout_falls_back_to_a_direct_install_and_says_so(self):
        result, cmds, _c, app, _p = self._deploy("arm64", '{"pairs": {}}', with_ios=True, companion="never",
                                                 log=APPCONDUITD_LOG, env={"GS26_WATCH_COMPANION_TIMEOUT": "45"})
        self.assertEqual(result, ("NEW-PHONE", "NEW-WATCH", PHONE_ID))
        err = self.last["err"]
        for needle in [f"Warning: The iPhone simulator's companion install did not deliver {WATCH_ID} 0.4.0 (44)",
                       "within 45 s (the watch does not have it)",
                       'appconduitd error: Error Domain=ACXErrorDomain Code=12 "Got error 12 in hello response'
                       ' from remote side"',
                       "appconduitd error lines (last 15 min):"]:
            self.assertIn(needle, err)
        self.assertNotIn("Enqueued install", err)  # only error lines
        self._assert_fell_back(cmds, app)
        self.assertGreaterEqual(self.last["clock"].now, 45 + build.WATCH_COMPANION_SETTLE_S)
        self.assertEqual(cmds[-1], ["xcrun", "simctl", "launch", "NEW-WATCH", WATCH_ID])

    def test_with_ios_failed_fallback_install_exits_with_the_appconduitd_error(self):
        err, cmds, _c, _app, _p = self._deploy("arm64", '{"pairs": {}}', with_ios=True, companion="never",
                                               log=APPCONDUITD_LOG, env={"GS26_WATCH_COMPANION_TIMEOUT": "45"},
                                               direct="fails", expect_error=True)
        text = str(err)
        for needle in ["did not deliver", "within 45 s",
                       "The direct fallback install `xcrun simctl install NEW-WATCH ...` failed too (exit 1).",
                       f"Expected {WATCH_ID} 0.4.0 (44) on the watch; simctl listapps reports not installed.",
                       "appconduitd error: Error Domain=ACXErrorDomain Code=12",
                       "xcrun simctl spawn NEW-PHONE log show --predicate 'process == \"appconduitd\"' --last 15m"
                       " --style compact",
                       f"xcrun simctl listapps NEW-WATCH | grep -A12 {WATCH_ID}"]:
            self.assertIn(needle, text)
        self.assertFalse(any(c[:3] == ["xcrun", "simctl", "launch"] for c in cmds))

    def test_with_ios_version_mismatch_after_the_fallback_install_fails(self):
        err, cmds, _c, _app, _p = self._deploy("arm64", '{"pairs": {}}', with_ios=True, companion="never",
                                               log=APPCONDUITD_LOG, env={"GS26_WATCH_COMPANION_TIMEOUT": "30"},
                                               direct="stale", expect_error=True)
        text = str(err)
        self.assertIn("does not have the watch app just built after the direct fallback install:", text)
        self.assertIn(f"expected {WATCH_ID} 0.4.0 (44), simctl listapps reports 0.4.0 (43).", text)
        self.assertIn("appconduitd error: Error Domain=ACXErrorDomain Code=12", text)
        self.assertIn("Falling back to a direct install", self.last["err"])
        self.assertNotIn("Direct install done", self.last["out"])
        self.assertFalse(any(c[:3] == ["xcrun", "simctl", "launch"] for c in cmds))

    def test_with_ios_container_match_that_listapps_does_not_confirm_falls_back(self):
        # The app container shows the new bundle while the registered app is still the old build.
        _r, cmds, _c, app, _p = self._deploy("arm64", '{"pairs": {}}', with_ios=True, registry="old")
        self.assertIn(f"did not land on\n  the watch simulator NEW-WATCH: its app container has 0.4.0 (44), but"
                      " simctl listapps\n  reports 0.4.0 (43).", self.last["err"])
        self.assertNotIn("Companion install done", self.last["out"])
        self._assert_fell_back(cmds, app)

    def test_with_ios_companion_install_that_vanishes_falls_back(self):
        _r, cmds, _c, app, _p = self._deploy("arm64", '{"pairs": {}}', with_ios=True, companion="vanishes",
                                             log=APPCONDUITD_LOG, env={"GS26_WATCH_COMPANION_TIMEOUT": "30"})
        self.assertIn("appconduitd error: Error Domain=ACXErrorDomain Code=12", self.last["err"])
        self._assert_fell_back(cmds, app)

    def test_watch_only_refuses_when_the_phone_embeds_another_watch_version(self):
        def old_phone(root):
            phone = root / "sim-phone" / build.APP_BUNDLE_NAME
            fake_watch_app(phone / "Watch" / targets.WATCH_APP_NAME, version="0.3.9", build_number="38")
            return phone
        err, cmds, _c, _app, _p = self._deploy("arm64", '{"pairs": {}}', phone_app=old_phone, expect_error=True)
        text = str(err)
        self.assertIn("embeds watch app 0.3.9 (38), but this build is\n  0.4.0 (44)", text)
        self.assertIn("watchos_sim_deploy with_ios", text)
        self.assertIn(f"xcrun simctl uninstall NEW-PHONE {PHONE_ID}", text)
        self.assertFalse(any(c[:3] == ["xcrun", "simctl", "install"] for c in cmds))  # neither phone nor watch
        self.assertFalse(any(c[:3] == ["xcrun", "simctl", "uninstall"] for c in cmds))

    def test_watch_only_with_a_matching_or_watchless_phone_app_installs_the_watch_directly(self):
        def same_phone(root):
            phone = root / "sim-phone" / build.APP_BUNDLE_NAME
            fake_watch_app(phone / "Watch" / targets.WATCH_APP_NAME, binary=b"older build, same version")
            return phone

        def watchless_phone(root):
            phone = root / "sim-phone" / build.APP_BUNDLE_NAME
            write_plist(phone, {"CFBundleIdentifier": PHONE_ID})
            return phone
        for phone_app in (same_phone, watchless_phone):
            with self.subTest(phone_app=phone_app.__name__):
                _r, cmds, _c, _app, product = self._deploy("arm64", '{"pairs": {}}', phone_app=phone_app)
                installs = [c for c in cmds if c[:3] == ["xcrun", "simctl", "install"]]
                self.assertEqual(installs, [["xcrun", "simctl", "install", "NEW-WATCH", str(product)]])

    def test_active_connected_pair_is_used_and_stale_pairs_are_reported_not_removed(self):
        for with_ios in (False, True):
            with self.subTest(with_ios=with_ios):
                (phone, watch, _), cmds, captured, _app, _product = self._deploy(
                    "arm64", json.dumps(SIMCTL_PAIRS_STALE), with_ios=with_ios)
                self.assertEqual((phone, watch), ("P-LIVE", "W-LIVE"))
                self.assertIn("Using simulator pair 0FBEFB9B-0000-0000-0000-000000000000", self.last["out"])
                self.assertIn("(active, connected)", self.last["out"])
                err = self.last["err"]
                self.assertIn("xcrun simctl unpair 99946B82-0000-0000-0000-000000000000", err)
                self.assertNotIn("OTHER-PAIR", err)  # different devices: not stale
                every = cmds + [list(c) for c in captured]
                self.assertFalse(any(c[:3] == ["xcrun", "simctl", "unpair"] for c in every))
                self.assertFalse(any(c[:3] == ["xcrun", "simctl", "pair_activate"] for c in every))
                self.assertFalse(any(c[:3] == ["xcrun", "simctl", "create"] for c in every))

    def test_missing_tools_stop_the_simulator_deploy_before_building(self):
        with patch.object(build.platform, "system", return_value="Darwin"), \
             patch.object(targets, "apple_watch_tool_problem", return_value="xcodegen not found: brew install xcodegen"), \
             patch.object(build, "build_frontend") as build_frontend, patch.object(build, "run") as run, \
             patch.object(build, "run_capture") as run_capture, quiet():
            with self.assertRaisesRegex(wd.WatchDeployError, "(?s)watchos_sim_deploy needs tools.*brew install xcodegen"):
                build.watchos_simulator_deploy(Path("/nonexistent"))
        build_frontend.assert_not_called()
        run.assert_not_called()
        run_capture.assert_not_called()

    def test_simulators_always_keep_the_widget_and_seal_it_first(self):
        with tempfile.TemporaryDirectory() as d:
            watch_app = fake_watch_app(Path(d) / "GS26Watch.app")
            appex = add_widget(watch_app)
            ios_app = Path(d) / "GS26.app"
            seal = lambda p: ["codesign", "--force", "--sign", "-", "--timestamp=none", str(p)]
            self.assertEqual(targets.simulator_watch_adhoc_sign_commands(watch_app), [seal(appex), seal(watch_app)])
            self.assertEqual(targets.simulator_adhoc_sign_commands(ios_app, watch_app),
                             [seal(appex), seal(watch_app), seal(ios_app)])
            self.assertTrue(appex.is_dir())

    def test_existing_inactive_pair_is_activated_and_booted_phone_reused_on_intel(self):
        for with_ios in (False, True):
            with self.subTest(with_ios=with_ios):
                (phone, watch, _), cmds, _captured, _app, _product = self._deploy(
                    "x86_64", json.dumps(SIMCTL_PAIRS_INACTIVE), with_ios=with_ios)
                self.assertEqual((phone, watch), ("P-B", "W-B"))
                self.assertIn("ARCHS=x86_64", cmds[1])
                self.assertIn(["xcrun", "simctl", "pair_activate", "PAIR-B"], cmds)
                self.assertNotIn(["xcrun", "simctl", "boot", "P-B"], cmds)
                self.assertIn(["xcrun", "simctl", "boot", "W-B"], cmds)
                self.assertEqual(any(c[:4] == ["xcrun", "simctl", "install", "P-B"] for c in cmds), with_ios)
                self.assertEqual(any(c[:4] == ["xcrun", "simctl", "install", "W-B"] for c in cmds), not with_ios)


class CompanionHelpers(unittest.TestCase):
    def test_bundle_versions_and_executable_match(self):
        with tempfile.TemporaryDirectory() as d:
            a = wd.read_bundle_version(fake_watch_app(Path(d) / "a.app"), with_hash=True)
            b = wd.read_bundle_version(fake_watch_app(Path(d) / "b.app", binary=b"other"), with_hash=True)
            self.assertEqual(a.label(), "0.4.0 (44)")
            self.assertTrue(a.same_release(b))
            self.assertFalse(a.matches(b))  # same version, different build output
            self.assertTrue(a.matches(wd.BundleVersion("0.4.0", "44")))  # no hash on one side (devicectl)
            self.assertFalse(a.matches(wd.BundleVersion("0.4.0", "43")))
            self.assertFalse(a.matches(None))
            self.assertIsNone(wd.read_bundle_version(Path(d) / "missing.app"))

    def test_devicectl_apps_parsing_and_command(self):
        text = json.dumps({"result": {"apps": [
            {"bundleIdentifier": "com.other", "version": "9", "bundleVersion": "9"},
            {"bundleIdentifier": WATCH_ID, "name": "GS26", "version": "0.4.0", "bundleVersion": "44"}]}})
        self.assertEqual(wd.parse_devicectl_apps(text, WATCH_ID), wd.BundleVersion("0.4.0", "44"))
        self.assertIsNone(wd.parse_devicectl_apps(json.dumps({"result": {"apps": []}}), WATCH_ID))
        self.assertIsNone(wd.parse_devicectl_apps("not json", WATCH_ID))
        self.assertEqual(wd.devicectl_apps_command("ID", WATCH_ID, "/t/a.json"),
                         ["xcrun", "devicectl", "device", "info", "apps", "--device", "ID", "--bundle-id", WATCH_ID,
                          "--json-output", "/t/a.json"])

    def test_appconduitd_error_lines(self):
        errors = wd.appconduitd_errors(APPCONDUITD_LOG)
        self.assertEqual(len(errors), 1)
        self.assertIn("ACXErrorDomain Code=12", errors[0])
        self.assertEqual(wd.appconduitd_errors(""), [])

    def test_simctl_listapps_parsing(self):
        with tempfile.TemporaryDirectory() as d:
            new = fake_watch_app(Path(d) / "new" / "GS26Watch.app", build_number="45", binary=b"new")
            text = ('{\n    "com.apple.Bridge" =     {\n        ApplicationType = System;\n'
                    '        GroupContainers =         {\n            "group.com.apple.bridge" = "file:///g/";\n'
                    '        };\n        SBAppTags =         (\n        );\n    };\n'
                    f'    "{WATCH_ID}" =     {{\n        Bundle = "file://{new}/";\n'
                    '        CFBundleDisplayName = "GS26 \\"Watch\\"";\n        CFBundleVersion = 45;\n'
                    '        SBAppTags =         (\n            a,\n            b\n        );\n    };\n}\n')
            apps = wd.parse_simctl_listapps(text)
            self.assertEqual(apps[WATCH_ID]["CFBundleDisplayName"], 'GS26 "Watch"')
            self.assertEqual(apps[WATCH_ID]["SBAppTags"], ["a", "b"])
            built = wd.read_bundle_version(new, with_hash=True)
            # No Path: the bundle is read through the Bundle file URL, executable hash included.
            self.assertEqual(wd.listapps_bundle_version(apps, WATCH_ID), built)
            self.assertTrue(wd.installed_matches(built, wd.listapps_bundle_version(apps, WATCH_ID)))
            # The registered build wins over the bundle on disk.
            apps[WATCH_ID]["CFBundleVersion"] = "44"
            self.assertEqual(wd.listapps_bundle_version(apps, WATCH_ID), wd.BundleVersion("0.4.0", "44"))
            self.assertFalse(wd.installed_matches(built, wd.listapps_bundle_version(apps, WATCH_ID)))
            # Unreadable bundle: the registry's own keys.
            apps[WATCH_ID] = {"CFBundleVersion": "45", "Path": str(Path(d) / "gone.app")}
            self.assertTrue(wd.installed_matches(built, wd.listapps_bundle_version(apps, WATCH_ID)))
            self.assertFalse(wd.installed_matches(built, wd.BundleVersion("0.4.0", "45", "f" * 64)))
            self.assertFalse(wd.installed_matches(built, wd.BundleVersion("0.5.0", "45")))
            self.assertFalse(wd.installed_matches(built, None))
            self.assertIsNone(wd.listapps_bundle_version(apps, "com.other"))
            self.assertIsNone(wd.parse_simctl_listapps("{ broken = ;"))
            self.assertIsNone(wd.parse_simctl_listapps(""))
            self.assertEqual(wd.simctl_listapps_command("W"), ["xcrun", "simctl", "listapps", "W"])

    def test_acx_error_and_mismatch_messages(self):
        errors = wd.appconduitd_errors(APPCONDUITD_LOG)
        self.assertEqual(wd.acx_error(errors),
                         'Error Domain=ACXErrorDomain Code=12 "Got error 12 in hello response from remote side"')
        self.assertEqual(wd.acx_error(["2026 E appconduitd install failed"]), "2026 E appconduitd install failed")
        self.assertIsNone(wd.acx_error([]))
        expected = wd.BundleVersion("0.4.0", "45", "a" * 64)
        text = wd.sim_install_mismatch_help("P", "W", WATCH_ID, expected, wd.BundleVersion("0.4.0", "45", "b" * 64), [])
        self.assertIn("simctl listapps reports 0.4.0 (45) (same version and build, different executable).", text)
        self.assertIn("appconduitd logged no errors in the last 15 min.", text)
        self.assertIn("reports not installed.", wd.sim_install_mismatch_help("P", "W", WATCH_ID, expected, None, []))

    def test_wait_for_polls_until_true_or_timeout(self):
        clock = FakeClock()
        answers = iter([None, None, "yes"])
        self.assertEqual(wd.wait_for(lambda: next(answers), timeout=60, interval=5, sleep=clock.sleep,
                                     clock=clock.clock), "yes")
        self.assertEqual(clock.now, 10)
        clock = FakeClock()
        self.assertFalse(wd.wait_for(lambda: False, timeout=12, interval=5, sleep=clock.sleep, clock=clock.clock))
        self.assertEqual(clock.now, 12)

    def test_companion_timeout_env(self):
        with patch.dict(os.environ, {"GS26_WATCH_COMPANION_TIMEOUT": "42"}):
            self.assertEqual(build._companion_timeout(300), 42)
        for bad in ("", "0", "soon"):
            with patch.dict(os.environ, {"GS26_WATCH_COMPANION_TIMEOUT": bad}), \
                    contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(build._companion_timeout(300), 300)


class AdbSelection(unittest.TestCase):
    def setUp(self):
        self.rows = wd.parse_adb_devices(ADB_DEVICES)

    def test_parse(self):
        self.assertEqual(self.rows[0], ("R5CT1234ABC", "device"))
        self.assertEqual(len(self.rows), 4)
        self.assertTrue(wd.is_watch_characteristics("nosdcard,watch"))
        self.assertFalse(wd.is_watch_characteristics("phone,smartwatchless"))

    def test_physical_watch_skips_phone_and_emulators(self):
        self.assertEqual(wd.select_wear_serial(self.rows, CHARACTERISTICS, emulator=False), "192.168.1.42:41235")

    def test_emulator_picks_the_wear_emulator(self):
        self.assertEqual(wd.select_wear_serial(self.rows, CHARACTERISTICS, emulator=True), "emulator-5554")

    def test_several_need_serial(self):
        chars = dict(CHARACTERISTICS, **{"emulator-5556": "emulator,watch"})
        with self.assertRaisesRegex(wd.WatchDeployError, "serial=<serial>"):
            wd.select_wear_serial(self.rows, chars, emulator=True)
        self.assertEqual(wd.select_wear_serial(self.rows, chars, emulator=True, wanted="emulator-5556"), "emulator-5556")

    def test_wanted_serial_errors(self):
        with self.assertRaisesRegex(wd.WatchDeployError, "not a Wear OS device"):
            wd.select_wear_serial(self.rows, CHARACTERISTICS, emulator=False, wanted="R5CT1234ABC")
        with self.assertRaisesRegex(wd.WatchDeployError, "adb does not list serial=nope"):
            wd.select_wear_serial(self.rows, CHARACTERISTICS, emulator=False, wanted="nope")

    def test_none_found_explains_wifi_pairing(self):
        with self.assertRaises(wd.WatchDeployError) as ctx:
            wd.select_wear_serial([("R5CT1234ABC", "device")], CHARACTERISTICS, emulator=False)
        self.assertIn("adb pair <ip>:<pairing-port>", str(ctx.exception))
        self.assertIn("adb connect <ip>:<port>", str(ctx.exception))
        with self.assertRaisesRegex(wd.WatchDeployError, "unauthorized"):
            wd.select_wear_serial([("10.0.0.5:5555", "unauthorized")], {}, emulator=False)
        with self.assertRaisesRegex(wd.WatchDeployError, "Start a Wear OS AVD"):
            wd.select_wear_serial([], {}, emulator=True)

    def test_wear_avds_from_config(self):
        with tempfile.TemporaryDirectory() as d:
            for name, config in {"Wear_OS_Large_Round_API_34": "tag.id=android-wear\nabi.type=x86_64\n",
                                 "Pixel_8_API_35": "tag.id=google_apis_playstore\n"}.items():
                (Path(d) / f"{name}.avd").mkdir()
                (Path(d) / f"{name}.avd" / "config.ini").write_text(config)
            self.assertEqual(wd.wear_avd_names(["Pixel_8_API_35", "Wear_OS_Large_Round_API_34", "Gone"], d),
                             ["Wear_OS_Large_Round_API_34"])

    def test_no_launch_helper(self):
        self.assertFalse(hasattr(wd, "wear_launch_command"))  # install only, like android_install


class WearOSDeploy(unittest.TestCase):
    def _deploy(self, *, simulator, existing=True, debug=False, adb_text=ADB_DEVICES, **kwargs):
        def capture(cmd, cwd, env=None):
            if cmd[1:] == ["devices"]: return adb_text
            if cmd[4:] == ["getprop", "ro.build.characteristics"]: return CHARACTERISTICS.get(cmd[2], "") + "\n"
            raise AssertionError(cmd)
        env = {"PATH": "/sdk/platform-tools", "ANDROID_HOME": "/sdk"}
        with patch.object(build, "_ensure_android_env", return_value=env), \
             patch.object(targets, "wear_tool_problem", return_value=self.tool_problem) as self.preflight, \
             patch.object(build, "_resolve_adb", return_value="adb"), \
             patch.object(build, "run_capture", side_effect=capture), \
             patch.object(build, "_wait_for_android_package_manager") as wait, \
             patch.object(build, "_install_android_apk_with_fallbacks") as install, \
             patch.object(build, "run") as run, quiet():
            result = build.wearos_device_deploy(self.root, simulator=simulator, use_existing=existing,
                                                debug_mode=debug, **kwargs)
        return result, wait, install, run

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.apk = self.root / "dist" / targets.WEAR_APK_NAME
        self.apk.parent.mkdir()
        self.apk.write_bytes(b"apk")
        self.tool_problem = None

    def test_physical_watch_install_without_launch(self):
        (serial, apk), wait, install, run = self._deploy(simulator=False)
        self.assertEqual((serial, apk), ("192.168.1.42:41235", self.apk))
        env = wait.call_args.args[2]
        wait.assert_called_once_with(self.root, serial, env)
        install.assert_called_once_with(self.root, serial, self.apk, env)
        run.assert_not_called()  # install only, like android_install
        self.preflight.assert_called_once_with(Path("/sdk"), adb=True, path="/sdk/platform-tools")

    def test_missing_adb_stops_before_device_discovery(self):
        self.tool_problem = "adb not found: install the SDK platform-tools"
        with patch.object(targets, "build_watch") as build_watch:
            with self.assertRaisesRegex(wd.WatchDeployError, "(?s)wearos_sim_deploy needs tools.*platform-tools"):
                self._deploy(simulator=True, existing=False)
        build_watch.assert_not_called()

    def test_emulator_with_serial_flag(self):
        (serial, _apk), *_ = self._deploy(simulator=True, serial_wanted="emulator-5554")
        self.assertEqual(serial, "emulator-5554")

    def test_no_emulator_lists_wear_avds(self):
        with patch.object(build, "_wear_avd_hint", return_value="\n  Wear OS AVDs: Wear_OS_Small"):
            with self.assertRaisesRegex(wd.WatchDeployError, "(?s)No Wear OS emulator.*Wear_OS_Small"):
                self._deploy(simulator=True, adb_text="List of devices attached\nR5CT1234ABC\tdevice\n")

    def test_missing_existing_apk(self):
        self.apk.unlink()
        with self.assertRaisesRegex(wd.WatchDeployError, "No Wear OS APK"):
            self._deploy(simulator=False)

    def test_build_uses_the_target_builder_and_refuses_an_unsigned_release(self):
        def fake_build(root, name, args):
            self.assertEqual((name, args.debug, args.dry_run, args.no_sign), ("wearos", False, False, False))
            unsigned = targets.wearos_product(root, False)
            unsigned.parent.mkdir(parents=True, exist_ok=True)
            unsigned.write_bytes(b"apk")
            return self.apk
        with patch.object(targets, "build_watch", side_effect=fake_build), patch.dict(os.environ, {}):
            with self.assertRaisesRegex(wd.WatchDeployError, "unsigned"):
                self._deploy(simulator=False, existing=False)

    def test_debug_build_installs(self):
        with patch.object(targets, "build_watch", return_value=self.apk) as build_watch, patch.dict(os.environ, {}):
            (serial, _apk), _wait, install, _run = self._deploy(simulator=True, existing=False, debug=True)
        self.assertEqual(build_watch.call_args.args[1], "wearos_sim")
        self.assertTrue(build_watch.call_args.args[2].debug)
        self.assertEqual(install.call_args.args[1], serial)


class Dispatch(unittest.TestCase):
    def _main(self, *argv):
        with patch.object(sys, "argv", ["build.py", *argv]), \
             patch.object(build, "_configure_log_file"), quiet():
            build.main()

    def test_actions_and_flags_reach_the_deploy_functions(self):
        with patch.object(build, "wearos_device_deploy", return_value=("emulator-5554", Path("x.apk"))) as wear:
            self._main("wearos_sim_deploy", "debug", "existing", "serial=emulator-5554")
        wear.assert_called_once_with(build._resolve_frontend_dir(), simulator=True, debug_mode=True,
                                     use_existing=True, no_sign=False, serial_wanted="emulator-5554")
        with patch.object(build, "watchos_device_deploy", return_value=(["P"], "W", PHONE_ID)) as watch:
            self._main("watchos_deploy", "watch=Rylan's Apple Watch", "phone=ABC")
        self.assertEqual(watch.call_args.kwargs["watch_wanted"], "Rylan's Apple Watch")
        self.assertEqual(watch.call_args.kwargs["phone_wanted"], "ABC")
        self.assertFalse(watch.call_args.kwargs["with_ios"])
        with patch.object(build, "watchos_device_deploy", return_value=(["P"], "W", PHONE_ID)) as watch:
            self._main("watchos_deploy", "with_ios")
        self.assertTrue(watch.call_args.kwargs["with_ios"])
        with patch.object(build, "watchos_simulator_deploy", return_value=("P", "W", PHONE_ID)) as sim:
            self._main("watchos_sim_deploy", "existing")
        self.assertTrue(sim.call_args.kwargs["use_existing"])
        self.assertFalse(sim.call_args.kwargs["with_ios"])
        with patch.object(build, "watchos_simulator_deploy", return_value=("P", "W", PHONE_ID)) as sim:
            self._main("watchos_sim_deploy", "with_ios")
        self.assertTrue(sim.call_args.kwargs["with_ios"])

    def test_with_ios_is_only_for_the_watchos_actions(self):
        err = io.StringIO()
        with patch.object(build, "wearos_device_deploy") as wear, contextlib.redirect_stderr(err), \
                self.assertRaises(SystemExit):
            self._main("wearos_deploy", "with_ios")
        wear.assert_not_called()
        self.assertIn("with_ios applies only to watchos_deploy", err.getvalue())

    def test_deploy_errors_exit_cleanly(self):
        err = io.StringIO()
        with patch.object(build, "wearos_device_deploy", side_effect=wd.WatchDeployError("No Wear OS watch found")), \
             contextlib.redirect_stderr(err), self.assertRaises(SystemExit) as ctx:
            self._main("wearos_deploy")
        self.assertEqual(ctx.exception.code, 1)
        self.assertIn("Error: No Wear OS watch found", err.getvalue())

    def test_help_lists_the_deploy_actions(self):
        out = io.StringIO()
        with patch.object(sys, "argv", ["build.py", "--help"]), contextlib.redirect_stdout(out), self.assertRaises(SystemExit):
            build.main()
        for text in ["watchos_deploy", "watchos_sim_deploy", "wearos_deploy", "wearos_sim_deploy",
                     "IOS_WATCH_DEVELOPMENT_MOBILEPROVISION", "serial=<adb serial>", "with_ios",
                     "ONLY the Apple Watch app"]:
            self.assertIn(text, out.getvalue())


if __name__ == "__main__":
    unittest.main()
