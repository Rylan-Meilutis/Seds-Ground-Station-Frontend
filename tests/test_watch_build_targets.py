"""Command construction and dispatch for the watch companion targets.

These run anywhere: no Xcode, Gradle or SDK is started (subprocess is mocked).
"""
import contextlib
import importlib.util
import io
import os
from pathlib import Path
import plistlib
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("frontend_targets", ROOT / "scripts/build_targets.py")
targets = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = targets
spec.loader.exec_module(targets)

WATCH_TARGETS = ["watchos", "watchos_sim", "watchos_sim_intel", "wearos", "wearos_sim"]


def write_plist(path, data):
    path.mkdir(parents=True, exist_ok=True)
    with (path / "Info.plist").open("wb") as f:
        plistlib.dump(data, f)


def fake_ios_app(root, bundle_id="com.UBSEDS.GS26"):
    app = root / "dist" / "GS26.app"
    write_plist(app, {"CFBundleIdentifier": bundle_id})
    return app


def fake_watch_product(root, name, debug, companion="com.UBSEDS.GS26"):
    product = targets.watchos_product(root, name, debug)
    write_plist(product, {"CFBundleIdentifier": "com.UBSEDS.GS26.watchkitapp",
                          "WKCompanionAppBundleIdentifier": companion, "WKApplication": True})
    (product / "GS26Watch").write_bytes(b"binary")
    return product


def quiet():
    return contextlib.redirect_stdout(io.StringIO())


class Inventory(unittest.TestCase):
    def test_watch_targets_follow_mobile_naming_and_groups(self):
        for name in WATCH_TARGETS:
            self.assertIn(name, targets.TARGETS)
        self.assertEqual({n for n in targets.expand_targets("all") if targets.TARGETS[n].watch}, {"watchos", "wearos"})
        self.assertEqual({n for n in targets.expand_targets("sims") if targets.TARGETS[n].watch},
                         {"watchos_sim", "watchos_sim_intel", "wearos_sim"})

    def test_architectures(self):
        t = targets.TARGETS
        self.assertEqual(t["watchos"].watch_archs, ("arm64_32", "arm64"))
        self.assertEqual(t["watchos_sim"].watch_archs, ("arm64",))
        self.assertEqual(t["watchos_sim_intel"].watch_archs, ("x86_64",))
        self.assertEqual(t["wearos"].watch_archs, ("arm64-v8a", "armeabi-v7a"))
        self.assertEqual(t["wearos_sim"].watch_archs, ("x86_64",))
        # The Apple watch targets build the matching iOS phone app with Rust;
        # the Wear app is Kotlin only.
        self.assertEqual(t["watchos"].triple, t["ios"].triple)
        self.assertEqual(t["watchos_sim"].triple, t["ios_sim"].triple)
        self.assertEqual(t["watchos_sim_intel"].triple, t["ios_sim_intel"].triple)
        self.assertIsNone(t["wearos"].triple)
        self.assertIsNone(t["wearos_sim"].triple)

    def test_watchos_requires_macos_and_wear_requires_sdk_or_docker(self):
        with patch.object(targets.platform, "system", return_value="Linux"):
            for name in ["watchos", "watchos_sim", "watchos_sim_intel"]:
                self.assertIn("macOS", targets.native_requirement(targets.TARGETS[name]))
            with patch.dict(os.environ, {"ANDROID_HOME": "", "ANDROID_SDK_ROOT": ""}):
                self.assertIn("Android SDK", targets.native_requirement(targets.TARGETS["wearos"]))
            with patch.dict(os.environ, {"ANDROID_HOME": "/sdk"}):
                self.assertIsNone(targets.native_requirement(targets.TARGETS["wearos_sim"]))
        self.assertEqual(targets.TARGETS["wearos"].docker, "android")

    def test_list_shows_watch_targets_without_building(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertTrue(targets.handle_target_args(["--target", "list"], Path("/tmp"), Mock(), Mock()))
        text = out.getvalue()
        self.assertIn("watchos_sim_intel", text)
        self.assertIn("(none: Kotlin only)", text)
        self.assertIn("arm64_32 arm64", text)


class WatchOSCommands(unittest.TestCase):
    def setUp(self):
        # The tool preflight has its own tests (WatchToolPreflight).
        preflight = patch.object(targets, "watch_tool_problem", return_value=None)
        preflight.start()
        self.addCleanup(preflight.stop)

    def test_xcode_commands(self):
        root = Path("/w")
        cases = {
            ("watchos", False): ("watchos", "generic/platform=watchOS", "ARCHS=arm64_32 arm64", "Release"),
            ("watchos_sim", True): ("watchsimulator", "generic/platform=watchOS Simulator", "ARCHS=arm64", "Debug"),
            ("watchos_sim_intel", False): ("watchsimulator", "generic/platform=watchOS Simulator", "ARCHS=x86_64", "Release"),
        }
        for (name, debug), (sdk, destination, archs, config) in cases.items():
            with self.subTest(name=name):
                gen, build = targets.watchos_build_commands(root, name, debug)
                self.assertEqual(gen, ["xcodegen", "generate", "--spec", "/w/watch/apple/project.yml", "--project", "/w/watch/apple"])
                self.assertEqual(build[:3], ["xcodebuild", "-project", "/w/watch/apple/GS26Watch.xcodeproj"])
                for flag, value in [("-scheme", "GS26Watch"), ("-sdk", sdk), ("-destination", destination),
                                    ("-configuration", config), ("-derivedDataPath", f"/w/target/watch/{name}")]:
                    self.assertEqual(build[build.index(flag) + 1], value)
                self.assertIn(archs, build)
                self.assertIn("ONLY_ACTIVE_ARCH=NO", build)
                self.assertIn("CODE_SIGNING_ALLOWED=NO", build)
                self.assertEqual(build[-1], "build")
                self.assertEqual(targets.watchos_product(root, name, debug),
                                 Path(f"/w/target/watch/{name}/Build/Products/{config}-{sdk}/GS26Watch.app"))

    def test_xcodegen_spec_matches_scheme_and_companion(self):
        spec_text = (ROOT / "watch/apple/project.yml").read_text()
        self.assertIn("GS26Watch:", spec_text)
        self.assertIn("platform: watchOS", spec_text)
        with (ROOT / "watch/apple/GS26Watch/Info.plist").open("rb") as f:
            info = plistlib.load(f)
        self.assertEqual(info["WKCompanionAppBundleIdentifier"], "com.UBSEDS.GS26")

    def test_embed_checks_companion_and_replaces_previous_copy(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            app = fake_ios_app(root)
            product = fake_watch_product(root, "watchos", False)
            stale = app / "Watch" / "GS26Watch.app" / "old"
            stale.parent.mkdir(parents=True)
            stale.write_text("x")
            embedded = targets.embed_watch_app(product, app)
            self.assertEqual(embedded, app / "Watch" / "GS26Watch.app")
            self.assertTrue((embedded / "GS26Watch").is_file())
            self.assertFalse(stale.exists())
            other = fake_ios_app(Path(d) / "other", "com.example.Other")
            with self.assertRaisesRegex(RuntimeError, "companion id"):
                targets.embed_watch_app(product, other)

    def test_simulator_build_embeds_and_reseals(self):
        for name in ["watchos_sim", "watchos_sim_intel"]:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as d, quiet():
                root = Path(d)
                app = fake_ios_app(root)
                fake_watch_product(root, name, True)
                build_app, package_ios = Mock(), Mock()
                with patch.object(targets.platform, "system", return_value="Darwin"), \
                     patch.object(targets.subprocess, "run") as run:
                    self.assertTrue(targets.handle_target_args(["--target", name, "--debug"], root, build_app, package_ios))
                build_app.assert_called_once_with(root, platform_name="ios", rust_target=targets.TARGETS[name].triple,
                                                  debug_mode=True, max_size=False, android_package_type="apk", sign_macos=True)
                commands = [c.args[0] for c in run.call_args_list]
                self.assertEqual(commands[0], ["rustup", "target", "add", targets.TARGETS[name].triple])
                self.assertEqual(commands[1][0], "xcodegen")
                self.assertEqual(commands[2][0], "xcodebuild")
                self.assertEqual(commands[3], ["codesign", "--force", "--sign", "-", "--timestamp=none", str(app / "Watch/GS26Watch.app")])
                self.assertEqual(commands[4], ["codesign", "--force", "--sign", "-", "--timestamp=none", str(app)])
                self.assertTrue((app / "Watch/GS26Watch.app/GS26Watch").is_file())
                self.assertTrue((root / "artifacts" / name / "dist/GS26.app/Watch/GS26Watch.app").is_dir())
                package_ios.assert_not_called()

    def test_unsigned_device_build_embeds_without_signing(self):
        with tempfile.TemporaryDirectory() as d, quiet():
            root = Path(d)
            app = fake_ios_app(root)
            fake_watch_product(root, "watchos", False)
            package_ios = Mock()
            with patch.object(targets.platform, "system", return_value="Darwin"), \
                 patch.object(targets.subprocess, "run") as run:
                targets.handle_target_args(["--target", "watchos", "--no-sign"], root, Mock(), package_ios)
            self.assertNotIn("codesign", [c.args[0][0] for c in run.call_args_list])
            self.assertTrue((app / "Watch/GS26Watch.app").is_dir())
            package_ios.assert_not_called()

    def test_signed_device_build_hands_the_watch_app_to_the_ios_signer_once(self):
        with tempfile.TemporaryDirectory() as d, quiet():
            root = Path(d)
            fake_ios_app(root)
            product = fake_watch_product(root, "watchos", False)
            package_ios = Mock()
            with patch.object(targets.platform, "system", return_value="Darwin"), \
                 patch.object(targets.subprocess, "run"):
                targets.handle_target_args(["--target", "watchos"], root, Mock(), package_ios)
            package_ios.assert_called_once_with(root, sign_kind="distribution", debug_mode=False, watch_app=product)

    def test_final_is_refused_for_ad_hoc_and_wear_watch_targets(self):
        for name in ["watchos_sim", "watchos_sim_intel", "wearos", "wearos_sim"]:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as d, quiet(), \
                 patch.object(targets.platform, "system", return_value="Darwin"), \
                 patch.dict(os.environ, {"ANDROID_HOME": "/sdk"}), \
                 patch.object(targets.subprocess, "run") as run, \
                 contextlib.redirect_stderr(io.StringIO()) as err:
                with self.assertRaisesRegex(SystemExit, name):
                    targets.handle_target_args(["--target", name, "--final"], Path(d), Mock(), Mock(), Mock())
                run.assert_not_called()
                self.assertIn("only the watchos target", err.getvalue())

    def test_final_watchos_needs_the_watch_distribution_profile(self):
        with tempfile.TemporaryDirectory() as d, quiet(), \
             patch.object(targets.platform, "system", return_value="Darwin"), \
             patch.dict(os.environ, {"IOS_WATCH_DISTRIBUTION_MOBILEPROVISION": ""}), \
             patch.object(targets.subprocess, "run") as run, \
             contextlib.redirect_stderr(io.StringIO()) as err:
            finalize = Mock()
            with self.assertRaisesRegex(SystemExit, "watchos"):
                targets.handle_target_args(["--target", "watchos", "--final"], Path(d), Mock(), Mock(), finalize)
            run.assert_not_called()
            finalize.assert_not_called()
            self.assertIn("needs IOS_WATCH_DISTRIBUTION_MOBILEPROVISION", err.getvalue())
        self.assertIn("does not exist", targets.final_watch_target_problem(
            "watchos", {"IOS_WATCH_DISTRIBUTION_MOBILEPROVISION": "/missing/watch.mobileprovision"}))

    def test_final_watchos_builds_and_distribution_signs_the_embedded_watch_app(self):
        with tempfile.TemporaryDirectory() as d, quiet():
            root = Path(d)
            profile = root / "watch-appstore.mobileprovision"
            profile.write_bytes(b"profile")
            fake_ios_app(root)
            product = fake_watch_product(root, "watchos", False)
            events = []
            finalize = Mock(side_effect=lambda r, platform, package_type, *, prepare:
                            events.append(("prepare" if prepare else "finalize", platform)))
            builder = Mock(side_effect=lambda *a, **kw: events.append(("build", kw["rust_target"])))
            package_ios = Mock(side_effect=lambda *a, **kw: events.append(("ipa", kw["sign_kind"])))
            with patch.object(targets.platform, "system", return_value="Darwin"), \
                 patch.object(targets, "watch_tool_problem", return_value=None), \
                 patch.dict(os.environ, {"IOS_WATCH_DISTRIBUTION_MOBILEPROVISION": str(profile)}), \
                 patch.object(targets.subprocess, "run"):
                targets.handle_target_args(["--target", "watchos", "--final"], root, builder, package_ios, finalize)
            self.assertEqual(events, [("prepare", "ios"), ("build", "aarch64-apple-ios"), ("ipa", "distribution"),
                                      ("finalize", "ios")])
            package_ios.assert_called_once_with(root, sign_kind="distribution", debug_mode=False, watch_app=product)
            self.assertTrue((root / "artifacts" / "watchos").is_dir())
        # Never ad hoc or development: --final still refuses --no-sign and --debug.
        for option in ["--no-sign", "--debug"]:
            with self.subTest(option=option), self.assertRaises(SystemExit), \
                 contextlib.redirect_stderr(io.StringIO()):
                targets.parse_args(["--target", "watchos", "--final", option])

    def test_linux_refuses_explicit_watchos(self):
        with patch.object(targets.platform, "system", return_value="Linux"), quiet(), contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit):
                targets.handle_target_args(["--target", "watchos_sim", "--dry-run"], Path("/tmp"), Mock(), Mock())


class WearOSCommands(unittest.TestCase):
    def setUp(self):
        # The tool preflight has its own tests (WatchToolPreflight).
        preflight = patch.object(targets, "watch_tool_problem", return_value=None)
        preflight.start()
        self.addCleanup(preflight.stop)

    def test_debug_command_runs_core_tests_and_debug_apk(self):
        with patch.object(targets.platform, "system", return_value="Linux"):
            command = targets.wearos_build_command(Path("/w"), "wearos_sim", True)
        self.assertEqual(command, ["/w/watch/wear/gradlew", "-p", "/w/watch/wear", "--no-daemon", "--console=plain",
                                   f"-Pgs26.applicationId={targets.wear_application_id(ROOT)}", ":core:test", ":app:assembleDebug"])
        self.assertEqual(targets.wearos_product(Path("/w"), True), Path("/w/watch/wear/app/build/outputs/apk/debug/app-debug.apk"))
        self.assertEqual(targets.wearos_build_command(Path("/w"), "wearos", False)[-1], ":app:assembleRelease")

    def test_application_id_follows_dioxus_bundle_identifier(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "Dioxus.toml").write_text('[bundle]\nidentifier = "org.example.Phone"\n')
            self.assertEqual(targets.wear_application_id(Path(d)), "org.example.Phone")
            self.assertEqual(targets.wear_application_id(Path(d) / "missing"), "com.UBSEDS.GS26")

    def test_release_signing_uses_the_phone_key_through_the_environment(self):
        prefix = "ORG_GRADLE_PROJECT_gs26Signing"
        with tempfile.TemporaryDirectory() as d:
            password = Path(d) / "pw.txt"
            password.write_text("ci-secret\n")
            ci = {"SEDS_GS_CI_ANDROID_KEYSTORE": "/ci/dev.p12", "SEDS_GS_CI_ANDROID_KEYSTORE_PASSWORD_FILE": str(password)}
            # The release signingConfig (signs the APK and the bundle). Names
            # are shell identifiers: gradlew's /bin/sh (dash) drops others.
            self.assertEqual(targets.wearos_signing_properties(ci), {
                prefix + "StoreFile": "/ci/dev.p12", prefix + "StorePassword": "ci-secret",
                prefix + "KeyAlias": "androiddebugkey", prefix + "KeyPassword": "ci-secret"})
        secret = "fixture-wear-secret-41c9"  # distinctive: "pw" can occur in random temp paths
        local = {"ANDROID_KEYSTORE_PATH": "/k/upload.jks", "ANDROID_KEY_ALIAS": "upload", "ANDROID_KEYSTORE_PASSWORD": secret}
        self.assertEqual(targets.wearos_signing_properties(local)[prefix + "KeyPassword"], secret)
        self.assertEqual(targets.wearos_signing_properties({}), {})
        with tempfile.TemporaryDirectory() as d, quiet() as out, patch.dict(os.environ, {"ANDROID_HOME": "/sdk", **local}):
            root = Path(d)
            apk = targets.wearos_product(root, False)
            apk.parent.mkdir(parents=True)
            apk.write_bytes(b"apk")
            with patch.object(targets.subprocess, "run") as run:
                targets.handle_target_args(["--target", "wearos"], root, Mock(), Mock())
            command, kwargs = run.call_args.args[0], run.call_args.kwargs
            self.assertFalse(any(secret in part for part in command))
            self.assertEqual(kwargs["env"][prefix + "StorePassword"], secret)
            self.assertNotIn(secret, out.getvalue())
            with patch.object(targets.subprocess, "run") as run:
                targets.handle_target_args(["--target", "wearos", "--no-sign"], root, Mock(), Mock())
            self.assertNotIn("env", run.call_args.kwargs)

    def test_wear_build_copies_apk_without_rust(self):
        for name in ["wearos", "wearos_sim"]:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as d, quiet(), \
                 patch.dict(os.environ, {"ANDROID_HOME": "/sdk"}):
                root = Path(d)
                apk = targets.wearos_product(root, True)
                apk.parent.mkdir(parents=True)
                apk.write_bytes(b"apk")
                build_app = Mock()
                with patch.object(targets.subprocess, "run") as run:
                    targets.handle_target_args(["--target", name, "--debug"], root, build_app, Mock())
                build_app.assert_not_called()
                commands = [c.args[0] for c in run.call_args_list]
                self.assertEqual(len(commands), 1)
                self.assertTrue(commands[0][0].endswith("gradlew"))
                self.assertEqual((root / "artifacts" / name / "dist" / targets.WEAR_APK_NAME).read_bytes(), b"apk")

    def test_dry_run_prints_gradle_and_runs_nothing(self):
        out = io.StringIO()
        with patch.dict(os.environ, {"ANDROID_HOME": "/sdk"}), patch.object(targets.subprocess, "run") as run, \
             contextlib.redirect_stdout(out):
            targets.handle_target_args(["--target", "wearos,wearos_sim", "--dry-run"], Path("/tmp/x"), Mock(), Mock())
        run.assert_not_called()
        self.assertEqual(out.getvalue().count(":app:assembleRelease"), 2)

    def test_docker_runs_the_wear_build_in_the_android_image(self):
        args = targets.parse_args(["--docker", "--target", "wearos"])
        commands = targets.docker_commands(Path("/tmp/ui"), "wearos", args)
        self.assertIn("seds-gs-ui-builder:android-amd64", commands[1])
        self.assertEqual(commands[1][commands[1].index("build.py") + 1:][:2], ["--target", "wearos"])


class WatchToolPreflight(unittest.TestCase):
    """Missing xcodegen/Xcode/ios-deploy/Android SDK/adb stop a watch target
    before any build work, with the install command."""

    @staticmethod
    def which(present):
        return lambda tool, path=None: f"/usr/bin/{tool}" if tool in present else None

    def test_apple_tools(self):
        everything = self.which({"xcodegen", "xcrun", "xcodebuild", "ios-deploy"})
        self.assertIsNone(targets.apple_watch_tool_problem(ios_deploy=True, which=everything, xcode_ok=lambda: True))
        problem = targets.apple_watch_tool_problem(ios_deploy=True, which=self.which({"xcrun", "xcodebuild"}),
                                                   xcode_ok=lambda: True)
        self.assertIn("brew install xcodegen ios-deploy", problem)
        self.assertNotIn("Xcode", problem)
        # ios-deploy is only needed to install on a real iPhone.
        self.assertIsNone(targets.apple_watch_tool_problem(which=self.which({"xcodegen", "xcrun", "xcodebuild"}),
                                                           xcode_ok=lambda: True))
        # `existing` deploys skip the build and so xcodegen.
        self.assertIsNone(targets.apple_watch_tool_problem(xcodegen=False, which=self.which({"xcrun", "xcodebuild"}),
                                                           xcode_ok=lambda: True))
        no_xcode = targets.apple_watch_tool_problem(which=self.which({"xcodegen"}), xcode_ok=lambda: True)
        self.assertIn("xcrun and xcodebuild not found", no_xcode)
        self.assertIn("xcode-select -s /Applications/Xcode.app", no_xcode)
        clt_only = targets.apple_watch_tool_problem(which=everything, xcode_ok=lambda: False)
        self.assertIn("Command Line Tools", clt_only)

    def test_xcode_selected_runs_xcodebuild_version(self):
        with patch.object(targets.subprocess, "run") as run:
            self.assertTrue(targets.xcode_selected())
        self.assertEqual(run.call_args.args[0], ["xcodebuild", "-version"])
        with patch.object(targets.subprocess, "run", side_effect=subprocess.CalledProcessError(1, "xcodebuild")):
            self.assertFalse(targets.xcode_selected())
        with patch.object(targets.subprocess, "run", side_effect=FileNotFoundError("xcodebuild")):
            self.assertFalse(targets.xcode_selected())

    def test_wear_tools(self):
        with tempfile.TemporaryDirectory() as d:
            sdk = Path(d)
            self.assertIn("ANDROID_HOME", targets.wear_tool_problem(None))
            self.assertIn("does not exist", targets.wear_tool_problem(sdk / "missing"))
            self.assertIsNone(targets.wear_tool_problem(sdk, which=self.which(set())))
            self.assertIn("platform-tools", targets.wear_tool_problem(sdk, adb=True, which=self.which(set())))
            self.assertIsNone(targets.wear_tool_problem(sdk, adb=True, which=self.which({"adb"})))
            (sdk / "platform-tools").mkdir()
            (sdk / "platform-tools" / "adb").write_bytes(b"")
            self.assertIsNone(targets.wear_tool_problem(sdk, adb=True, which=self.which(set())))
            self.assertEqual(targets.android_sdk_root({"ANDROID_HOME": "", "ANDROID_SDK_ROOT": d}), sdk)

    def test_missing_tools_fail_the_target_before_building(self):
        for name, env in [("watchos", {}), ("watchos_sim", {}), ("wearos", {"ANDROID_HOME": "/no/such/sdk"})]:
            err = io.StringIO()
            with self.subTest(name=name), tempfile.TemporaryDirectory() as d, quiet(), contextlib.redirect_stderr(err), \
                 patch.object(targets.platform, "system", return_value="Darwin"), patch.dict(os.environ, env), \
                 patch.object(targets.shutil, "which", return_value=None), \
                 patch.object(targets.subprocess, "run") as run:
                build_app = Mock()
                with self.assertRaisesRegex(SystemExit, name):
                    targets.handle_target_args(["--target", name], Path(d), build_app, Mock())
                run.assert_not_called()
                build_app.assert_not_called()
                self.assertIn("brew install xcodegen" if name.startswith("watchos") else "Android SDK not found",
                              err.getvalue())

    def test_dry_run_and_docker_skip_the_preflight(self):
        with patch.object(targets, "watch_tool_problem") as preflight, quiet(), \
             patch.dict(os.environ, {"ANDROID_HOME": "/sdk"}), patch.object(targets.subprocess, "run"):
            targets.handle_target_args(["--target", "wearos", "--dry-run"], Path("/tmp/x"), Mock(), Mock())
            targets.handle_target_args(["--target", "wearos", "--docker", "--dry-run"], Path("/tmp/x"), Mock(), Mock())
        preflight.assert_not_called()


class WatchIcons(unittest.TestCase):
    """The committed icons are what each watch accepts (scripts/generate_app_icons.py)."""

    def test_watchos_app_icon_catalog(self):
        from PIL import Image
        import json
        apple = ROOT / "watch" / "apple"
        catalog = apple / "GS26Watch" / "Assets.xcassets"
        self.assertEqual(json.loads((catalog / "Contents.json").read_text())["info"]["version"], 1)
        iconset = catalog / "AppIcon.appiconset"
        images = json.loads((iconset / "Contents.json").read_text())["images"]
        self.assertEqual(images, [{"filename": "AppIcon.png", "idiom": "universal",
                                   "platform": "watchos", "size": "1024x1024"}])
        with Image.open(iconset / "AppIcon.png") as icon:
            self.assertEqual(icon.format, "PNG")
            self.assertEqual(icon.size, (1024, 1024))
            self.assertEqual(icon.mode, "RGB")  # watchOS rejects icons with alpha
            self.assertNotIn("transparency", icon.info)
            # Everything the circular mask removes is the flat background.
            corners = {icon.getpixel(p) for p in [(0, 0), (1023, 0), (0, 1023), (1023, 1023), (150, 150)]}
            self.assertEqual(corners, {(0x0B, 0x16, 0x28)})
        spec_text = (apple / "project.yml").read_text()
        self.assertIn("ASSETCATALOG_COMPILER_APPICON_NAME: AppIcon", spec_text)
        self.assertIn('deploymentTarget: "10.0"', spec_text)  # single-size icon needs watchOS 9+

    def test_watch_wordmark_matches_phone_art_at_launcher_size(self):
        from PIL import Image, ImageChops, ImageStat

        def lettering(image):
            # Only the existing UBSEDS lettering uses this ink in the station drawing.
            rgb = image.convert("RGB")
            diff = ImageChops.difference(rgb, Image.new("RGB", rgb.size, "#171c24"))
            channels = diff.split()
            distance = ImageChops.lighter(ImageChops.lighter(channels[0], channels[1]), channels[2])
            return distance.point(lambda value: 255 if value < 4 else 0)

        phone = ROOT / "assets/Assets.xcassets/AppIcon.appiconset/any.png"
        watch = ROOT / "watch/apple/GS26Watch/Assets.xcassets/AppIcon.appiconset/AppIcon.png"
        with Image.open(phone) as app, Image.open(watch) as wrist:
            reference = lettering(app)
            wanted = reference.crop(reference.getbbox()).resize((84, 20), Image.Resampling.LANCZOS)
            ink = lettering(wrist)
            box = ink.getbbox()
            self.assertIsNotNone(box, "the watch icon has no UBSEDS lettering")
            left, top, right, bottom = box
            self.assertGreaterEqual((right - left) * 48 / wrist.width, 25, "lettering width at 48 px")
            self.assertGreaterEqual((bottom - top) * 48 / wrist.height, 6, "lettering height at 48 px")
            actual = ink.crop(box).resize(wanted.size, Image.Resampling.LANCZOS)
            self.assertLess(ImageStat.Stat(ImageChops.difference(actual, wanted)).mean[0], 24)
            # Wear's adaptive painting occupies a 65.2 dp safe circle in its 108 dp layer.
            # Compare each shipped sign to the master at that file's own resolution.
            res = ROOT / "watch/wear/app/src/main/res"
            for density in ("mdpi", "hdpi", "xhdpi", "xxhdpi", "xxxhdpi"):
                for name, scale in (("ic_launcher", 1), ("ic_launcher_round", 1),
                                    ("ic_launcher_foreground", 32.6 / (108 * 0.45)),
                                    ("ic_launcher_monochrome", 32.6 / (108 * 0.45))):
                    with self.subTest(density=density, icon=name), Image.open(res / f"mipmap-{density}/{name}.png") as layer:
                        region = tuple(round(layer.width * (0.5 + scale * (v / wrist.width - 0.5))) for v in box)
                        crop = layer.crop(region)
                        if name.endswith("_monochrome"):
                            letters = ImageChops.invert(crop.getchannel("A"))
                        else:
                            # Map the silver wall to white paper and the dark original ink to a mark.
                            letters = crop.convert("L").point(lambda value: max(0, min(255, (190 - value) * 255 // 162)))
                        template = reference.crop(reference.getbbox()).resize(letters.size, Image.Resampling.LANCZOS)
                        difference = ImageStat.Stat(ImageChops.difference(template, letters)).mean[0]
                        self.assertLess(difference, 58, "lettering differs from the phone wordmark")

    def test_wear_legacy_launcher_icons(self):
        from PIL import Image
        res = ROOT / "watch/wear/app/src/main/res"
        for density, size in (("mdpi", 48), ("hdpi", 72), ("xhdpi", 96), ("xxhdpi", 144), ("xxxhdpi", 192)):
            for name in ("ic_launcher", "ic_launcher_round"):
                path = res / f"mipmap-{density}/{name}.png"
                with self.subTest(density=density, icon=name):
                    self.assertTrue(path.is_file(), path)
                    with Image.open(path) as icon:
                        self.assertEqual(icon.size, (size, size))
                        self.assertEqual(icon.convert("RGBA").getpixel((0, 0))[3], 0)

    def test_wear_adaptive_launcher_icons(self):
        from PIL import Image
        res = ROOT / "watch" / "wear" / "app" / "src" / "main" / "res"
        manifest = (res.parent / "AndroidManifest.xml").read_text()
        self.assertIn('android:icon="@mipmap/ic_launcher"', manifest)
        self.assertIn('android:roundIcon="@mipmap/ic_launcher_round"', manifest)
        for name in ["ic_launcher", "ic_launcher_round"]:
            text = (res / "mipmap-anydpi-v26" / f"{name}.xml").read_text()
            self.assertIn("@mipmap/ic_launcher_foreground", text)
            self.assertIn("@color/ic_launcher_background", text)
            self.assertIn("@mipmap/ic_launcher_monochrome", text)
        self.assertIn("#0b1628", (res / "values" / "colors.xml").read_text())
        for density, factor in {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}.items():
            for layer in ("foreground", "monochrome"):
                with Image.open(res / f"mipmap-{density}" / f"ic_launcher_{layer}.png") as image:
                    self.assertEqual(image.size, (round(108 * factor),) * 2, density)
                    alpha = image.getchannel("A").point(lambda value: 255 if value >= 128 else 0)
                    center = image.width / 2
                    radius = 33 * factor
                    for y in range(image.height):
                        row = alpha.crop((0, y, image.width, y + 1)).getbbox()
                        if row:
                            for x in (row[0], row[2] - 1):
                                distance = ((x + 0.5 - center)**2 + (y + 0.5 - center)**2)**0.5
                                self.assertLessEqual(distance, radius, (density, layer, x, y))


if __name__ == "__main__":
    unittest.main()
