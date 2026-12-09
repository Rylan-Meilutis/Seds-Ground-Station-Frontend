"""The iOS Live Activity (docs/live-activity.md): the XcodeGen project and its
plists, the names the Rust app, the Swift framework and the Kotlin bridge
share, the build that embeds the widget extension only with its profile, the
optional App Store profile from IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION_B64,
and the IPA verification. Nothing here runs Apple tools or Gradle: Swift
cannot be compiled on Linux, so the wiring is checked from the sources."""
import contextlib
import datetime
import importlib.util
import io
import os
from pathlib import Path
import plistlib
import re
import sys
import tempfile
import unittest
from unittest.mock import patch

import yaml

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from scripts import build_targets as targets  # noqa: E402

spec = importlib.util.spec_from_file_location("frontend_ci_live_activity", ROOT / "scripts/ci/frontend.py")
ci = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ci)
build_spec = importlib.util.spec_from_file_location("live_activity_build", ROOT / "build.py")
build = importlib.util.module_from_spec(build_spec)
sys.modules[build_spec.name] = build
build_spec.loader.exec_module(build)

# Shared fixtures (profiles, fake IPA, fake codesign) from the watch store tests.
fixtures_spec = importlib.util.spec_from_file_location("live_activity_watch_fixtures", ROOT / "tests/test_ci_watch_store.py")
watch_store = importlib.util.module_from_spec(fixtures_spec)
fixtures_spec.loader.exec_module(watch_store)

TEAM = watch_store.TEAM
NOW = watch_store.NOW
CERT_SHA1 = watch_store.CERT_SHA1
AUTHORITY = watch_store.AUTHORITY
PHONE = "com.UBSEDS.GS26"
LIVE = "com.UBSEDS.GS26.liveactivity"
APPLE = ROOT / "liveactivity" / "apple"
profile = watch_store.profile
b64 = watch_store.b64
write_plist = watch_store.write_plist


class Identifiers(unittest.TestCase):
    def test_bundle_ids_and_names_agree_everywhere(self):
        self.assertEqual(ci.IOS_LIVE_ACTIVITY_BUNDLE_ID, LIVE)
        self.assertEqual(ci.IOS_LIVE_ACTIVITY_BUNDLE_ID, ci.IOS_BUNDLE_ID + targets.LIVE_ACTIVITY_BUNDLE_SUFFIX)
        self.assertEqual(ci.LIVE_ACTIVITY_APPEX, targets.LIVE_ACTIVITY_APPEX)
        self.assertEqual(ci.LIVE_ACTIVITY_FRAMEWORK, targets.LIVE_ACTIVITY_FRAMEWORK)
        self.assertEqual(ci.IOS_LIVE_ACTIVITY_PROFILE_ENV, targets.LIVE_ACTIVITY_DISTRIBUTION_PROFILE_ENV)
        self.assertEqual(ci.IOS_LIVE_ACTIVITY_PROFILE_SECRET, ci.IOS_LIVE_ACTIVITY_PROFILE_ENV + "_B64")
        build_py = (ROOT / "build.py").read_text()
        for name in [ci.IOS_LIVE_ACTIVITY_PROFILE_ENV, "IOS_LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION"]:
            self.assertIn(f'"{name}"', build_py)
        self.assertIn(ci.IOS_LIVE_ACTIVITY_PROFILE_ENV, ci.RELEASE_SIGNING_ENV["ios"])

    def test_xcodegen_project_builds_the_extension_and_the_framework(self):
        project = yaml.safe_load((APPLE / "project.yml").read_text())
        widget = project["targets"]["GS26LiveActivity"]
        kit = project["targets"]["GS26LiveActivityKit"]
        self.assertEqual(widget["type"], "app-extension")
        self.assertEqual(widget["platform"], "iOS")
        self.assertEqual(widget["deploymentTarget"], "16.2")
        self.assertEqual(widget["settings"]["base"]["PRODUCT_BUNDLE_IDENTIFIER"], LIVE)
        self.assertEqual(widget["settings"]["base"]["PRODUCT_NAME"] + ".appex", targets.LIVE_ACTIVITY_APPEX)
        self.assertEqual(widget["settings"]["base"]["INFOPLIST_FILE"], "Widget/Info.plist")
        self.assertEqual(kit["type"], "framework")
        # Like the app (MinimumOSVersion 15.0); ActivityKit weak linked, used on 16.2+.
        self.assertEqual(kit["deploymentTarget"], "15.0")
        self.assertEqual(kit["settings"]["base"]["OTHER_LDFLAGS"], ["-weak_framework", "ActivityKit"])
        self.assertEqual(kit["settings"]["base"]["PRODUCT_NAME"] + ".framework", targets.LIVE_ACTIVITY_FRAMEWORK)
        # One attributes definition, compiled into both.
        for target in (widget, kit):
            self.assertIn({"path": "Shared"}, target["sources"])
        self.assertEqual(set(project["schemes"]["GS26LiveActivity"]["build"]["targets"]),
                         {"GS26LiveActivity", "GS26LiveActivityKit"})
        commands = targets.live_activity_build_commands(ROOT, debug=False)
        self.assertEqual(commands[0][:2], ["xcodegen", "generate"])
        self.assertIn("CODE_SIGNING_ALLOWED=NO", commands[1])
        self.assertIn("GS26LiveActivity.xcodeproj", " ".join(commands[1]))
        appex, framework = targets.live_activity_products(ROOT, debug=False)
        self.assertEqual((appex.name, framework.name), (targets.LIVE_ACTIVITY_APPEX, targets.LIVE_ACTIVITY_FRAMEWORK))
        self.assertEqual(appex.parent.name, "Release-iphoneos")
        self.assertIn("/liveactivity/apple/GS26LiveActivity.xcodeproj/", (ROOT / ".gitignore").read_text())

    def test_widget_plist_is_a_widgetkit_extension(self):
        info = plistlib.loads((APPLE / "Widget" / "Info.plist").read_bytes())
        self.assertEqual(info["NSExtension"], {"NSExtensionPointIdentifier": "com.apple.widgetkit-extension"})
        self.assertEqual(info["CFBundleIdentifier"], "$(PRODUCT_BUNDLE_IDENTIFIER)")
        self.assertEqual(info["CFBundleShortVersionString"], "$(MARKETING_VERSION)")

    def test_swift_rust_and_kotlin_share_entry_points_and_fields(self):
        native = (ROOT / "src/telemetry_dashboard/live_activity/native.rs").read_text()
        bridge = (APPLE / "Kit" / "LiveActivityBridge.swift").read_text()
        exported = set(re.findall(r'@_cdecl\("(\w+)"\)', bridge))
        self.assertEqual(exported, {"gs26_live_activity_state", "gs26_live_activity_update", "gs26_live_activity_end",
                                    "gs26_live_activity_detail"})
        for name in exported:
            self.assertIn(f'symbol("{name}")', native)
        self.assertIn(f'"@executable_path/Frameworks/{targets.LIVE_ACTIVITY_FRAMEWORK}/GS26LiveActivityKit"', native)
        # Every field Rust sends (LiveStatus) is decoded by the Swift payload and the Kotlin bridge.
        for field in ["station", "title", "clock", "abort", "link", "readings", "stale_after_s", "target_ms"]:
            self.assertRegex(bridge, rf'\b{field}\b')
        kotlin = (ROOT / "platform/android/kotlin/com/ubseds/gs26/LiveStatusBridge.kt").read_text()
        for field in ["station", "title", "clock", "abort", "link", "readings", "target_ms", "kind", "text",
                      "label", "value", "unit"]:
            self.assertIn(f'"{field}"', kotlin)
        self.assertIn('"com.ubseds.gs26.LiveStatusBridge"', native)
        for method, signature in [("update", "(Landroid/content/Context;Ljava/lang/String;)I"),
                                  ("end", "(Landroid/content/Context;)V"),
                                  ("availability", "(Landroid/content/Context;)I")]:
            self.assertIn(f'"{method}"', native)
            self.assertIn(f'"{signature}"', native)
            self.assertRegex(kotlin, rf"@JvmStatic\s+fun {method}\(context: Context")
        # ActivityKit types appear only behind iOS 16.1/16.2 availability.
        attributes = (APPLE / "Shared" / "GS26LiveActivityAttributes.swift").read_text()
        self.assertIn("@available(iOS 16.1, *)\npublic struct GS26LiveActivityAttributes: ActivityAttributes", attributes)
        self.assertEqual(bridge.count("if #available(iOS 16.2, *)"), 4)
        self.assertIn("@available(iOS 16.2, *)\nfinal class LiveActivityController", bridge)
        self.assertIn("pushType: nil", bridge, "updated locally, no push server")
        widget = (APPLE / "Widget" / "GS26LiveActivityWidget.swift").read_text()
        self.assertIn("ActivityConfiguration(for: GS26LiveActivityAttributes.self)", widget)
        for region in ["compactLeading", "compactTrailing", "minimal", "DynamicIslandExpandedRegion(.bottom)"]:
            self.assertIn(region, widget)
        self.assertIn("Text(timerInterval:", widget)
        self.assertIn("style: .timer", widget)

    def test_policy_is_foundation_only_and_tested_as_a_package(self):
        policy = (APPLE / "Kit" / "LiveActivityPolicy.swift").read_text()
        self.assertEqual(re.findall(r"^import (\w+)", policy, re.M), ["Foundation"])
        package = (APPLE / "Package.swift").read_text()
        self.assertIn('sources: ["LiveActivityPolicy.swift"]', package)
        self.assertIn('path: "Tests/LiveActivityCoreTests"', package)
        self.assertTrue((APPLE / "Tests/LiveActivityCoreTests/LiveActivityPolicyTests.swift").exists())
        # Phase codes agree with Rust RunPhase::from_code.
        native = (ROOT / "src/telemetry_dashboard/live_activity/native.rs").read_text()
        for name, code in re.findall(r"case (\w+) = (\d)", policy):
            rust = {"idle": "Idle", "showing": "Showing", "waitingForForeground": "WaitingForForeground",
                    "failed": "Failed", "dismissedByUser": "DismissedByUser", "turnedOff": "TurnedOff"}[name]
            if code != "0":
                self.assertIn(f"{code} => RunPhase::{rust}", native)
        # The xcodegen framework target compiles the whole Kit folder, so the
        # app gets the same policy file; the package never reaches the app.
        project = yaml.safe_load((APPLE / "project.yml").read_text())
        self.assertIn({"path": "Kit"}, project["targets"]["GS26LiveActivityKit"]["sources"])

    def test_bridge_builds_warning_free_on_the_ios_27_sdk(self):
        # The TestFlight build makes Swift warnings fatal (b47's first release
        # run failed here). The iOS 27 SDK adds ActivityState.pending, so an
        # `@unknown default` switch warns "switch must be exhaustive"; Xcode 26
        # jobs don't know `.pending`, so it is matched by name under `default`.
        bridge = (APPLE / "Kit" / "LiveActivityBridge.swift").read_text()
        kind = bridge[bridge.index("func liveActivityStateKind"):]
        kind = kind[:kind.index("\n}\n")]
        self.assertNotIn("@unknown default", kind)
        self.assertIn('String(describing: state) == "pending" ? .pending : .unknown', kind)
        # NSLock.lock()/unlock() are unavailable from async contexts; the
        # activityStateUpdates loop takes the lock with withLock.
        task = bridge[bridge.index("for await state in activity.activityStateUpdates"):]
        task = task[:task.index("func endAll()")]
        self.assertNotIn(".lock()", task)
        self.assertNotIn(".unlock()", task)
        self.assertIn("self.lock.withLock {", task)

    def test_every_refusal_is_logged_and_left_overs_are_adopted(self):
        bridge = (APPLE / "Kit" / "LiveActivityBridge.swift").read_text()
        self.assertIn('Logger(subsystem: "com.UBSEDS.GS26", category: "LiveActivity")', bridge)
        # No silent failure: the request's catch and the JSON guard log.
        catch = bridge[bridge.index("} catch {"):]
        self.assertIn("note(tracker.requestFailed(liveActivityFailure(error)), error: true)", catch[:200])
        self.assertIn('liveActivityLog.error("GS26 live activity: unreadable status JSON")', bridge)
        self.assertNotIn("try?  Activity.request", bridge)
        self.assertNotIn("try? Activity.request", bridge)
        # Background refusals are recognised (ActivityKit starts only in the foreground).
        self.assertIn("case .visibility: return .notForeground", bridge)
        # A running activity (also one from an earlier run) is adopted, not duplicated.
        self.assertIn("Activity<GS26LiveActivityAttributes>.activities.filter", bridge)
        self.assertIn("tracker.adoptable(", bridge)
        self.assertIn("activityStateUpdates", bridge)
        # Rust no longer ends every activity when the dashboard opens (that
        # end raced the first update and killed the adopted activity).
        hook = (ROOT / "src/telemetry_dashboard/live_activity/mod.rs").read_text()
        body = hook[hook.index("pub(in crate::telemetry_dashboard) fn use_live_activity"):]
        future = body[body.index("use_future"):]
        self.assertNotIn("native::end()", future)
        self.assertIn("pub(crate) const DEFAULT_MODE: Mode = Mode::Connected;", hook)

    def test_signer_signs_the_extension_with_its_own_profile(self):
        signer = (ROOT / "scripts/ios_package_sign.sh").read_text()
        self.assertIn('"GS26LiveActivity.appex"', signer)
        self.assertIn('sign_with_profile "$appex" "$LIVE_ACTIVITY_PROVISION" "Live Activity"', signer)

    def test_android_status_notification_is_ongoing_silent_and_permission_aware(self):
        kotlin = (ROOT / "platform/android/kotlin/com/ubseds/gs26/LiveStatusBridge.kt").read_text()
        for needle in [".setOngoing(true)", "NotificationManager.IMPORTANCE_LOW", ".setOnlyAlertOnce(true)",
                       "setSound(null, null)", ".setUsesChronometer(true)", "setChronometerCountDown",
                       "Manifest.permission.POST_NOTIFICATIONS", "SearchTrackBridge.askForNotifications(context)"]:
            self.assertIn(needle, kotlin)
        manifest = (ROOT / "platform/android/AndroidManifest.xml").read_text()
        self.assertIn('android.permission.POST_NOTIFICATIONS', manifest)
        gradle = (ROOT / "platform/android/unit-tests/build.gradle.kts").read_text()
        self.assertIn('include("com/ubseds/gs26/LiveStatusPolicy.kt")', gradle)
        self.assertTrue((ROOT / "platform/android/unit-tests/src/test/kotlin/com/ubseds/gs26/LiveStatusPolicyTest.kt").exists())

    def test_android_16_promotes_the_status_to_a_live_update(self):
        kotlin = (ROOT / "platform/android/kotlin/com/ubseds/gs26/LiveStatusBridge.kt").read_text()
        policy = (ROOT / "platform/android/kotlin/com/ubseds/gs26/LiveStatusPolicy.kt").read_text()
        # Requested only on Android 16+, with the chip text; never colorized
        # (a promotion rule) and never a louder channel.
        self.assertIn("LiveStatusPolicy.requestPromotion(Build.VERSION.SDK_INT)", kotlin)
        self.assertIn("LiveStatusPolicy.EXTRA_REQUEST_PROMOTED_ONGOING, true", kotlin)
        self.assertIn("setShortCriticalText", kotlin)
        self.assertNotIn("setColorized(true)", kotlin)
        self.assertNotIn("IMPORTANCE_DEFAULT", kotlin)
        self.assertIn('EXTRA_REQUEST_PROMOTED_ONGOING = "android.requestPromotedOngoing"', policy)
        self.assertIn("SDK_LIVE_UPDATES = 36", policy)
        manifest = (ROOT / "platform/android/AndroidManifest.xml").read_text()
        self.assertIn("android.permission.POST_PROMOTED_NOTIFICATIONS", manifest)

    def test_release_workflow_passes_the_secret_to_the_signing_step_only(self):
        workflow = yaml.safe_load((ROOT / ".github/workflows/release.yml").read_text())
        steps = workflow["jobs"]["testflight"]["steps"]
        users = [s for s in steps if ci.IOS_LIVE_ACTIVITY_PROFILE_SECRET in str(s.get("env", {}))]
        self.assertEqual([s.get("id") for s in users], ["signing"])
        self.assertEqual(users[0]["env"][ci.IOS_LIVE_ACTIVITY_PROFILE_SECRET],
                         "${{ secrets.IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION_B64 }}")


class LiveActivityProfileFromSecret(unittest.TestCase):
    def run_prepare(self, secret, info):
        with tempfile.TemporaryDirectory() as runner:
            env_file, out_file = Path(runner) / "env", Path(runner) / "out"
            values = {"RUNNER_TEMP": runner, "GITHUB_ENV": str(env_file), "GITHUB_OUTPUT": str(out_file)}
            if secret:
                values[ci.IOS_LIVE_ACTIVITY_PROFILE_SECRET] = b64("live")
            with patch.dict(os.environ, values, clear=True), \
                 patch.object(ci, "mobileprovision_info", return_value=info), \
                 contextlib.redirect_stdout(io.StringIO()) as stdout:
                directory = ci.release_signing_dir(create=True)
                try:
                    outcome = ci.prepare_live_activity_release_signing(directory, TEAM, CERT_SHA1, now=NOW)
                except RuntimeError as error:
                    outcome = error
                files = sorted(p.name for p in directory.iterdir())
            read = lambda p: p.read_text() if p.exists() else ""
            return outcome, read(env_file), read(out_file), stdout.getvalue(), files, Path(runner).resolve()

    def test_profile_is_validated_and_exported_for_build_py(self):
        outcome, env, out, stdout, files, runner = self.run_prepare(True, profile(LIVE))
        self.assertEqual(files, ["liveactivity-appstore.mobileprovision"])
        self.assertEqual(env, f"IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION={runner}/seds-release-signing/"
                              "liveactivity-appstore.mobileprovision\n")
        self.assertEqual(out, "live_activity=true\n")
        self.assertIn("Live Activity: **embedded**", outcome[0])
        self.assertIn("Live Activity App Store profile: valid until 2027-11-01", stdout)

    def test_missing_secret_keeps_the_release_without_the_live_activity(self):
        outcome, env, out, _stdout, files, _ = self.run_prepare(False, None)
        self.assertEqual((env, files, out), ("", [], "live_activity=false\n"))
        self.assertIn("Live Activity: **not embedded**", outcome[0])
        self.assertIn(ci.IOS_LIVE_ACTIVITY_PROFILE_SECRET, outcome[0])

    def test_wrong_profiles_fail_and_export_nothing(self):
        for label, info, message in [
            ("phone profile", profile(PHONE), "is not a profile for com.UBSEDS.GS26.liveactivity"),
            ("other team", profile(LIVE, team="OTHERTEAM1"), "belongs to team OTHERTEAM1"),
            ("no certificate", profile(LIVE, DeveloperCertificates=[]), "does not include"),
            ("expired", profile(LIVE, ExpirationDate=datetime.datetime(2026, 1, 1)), "has expired"),
            ("development", profile(LIVE, ProvisionedDevices=["x"]), "development, ad hoc"),
        ]:
            with self.subTest(label):
                outcome, env, out, *_ = self.run_prepare(True, info)
                self.assertIsInstance(outcome, RuntimeError)
                self.assertRegex(str(outcome), message)
                self.assertEqual((env, out), ("", ""))


class LiveActivityStoreBuild(unittest.TestCase):
    def test_release_env_passes_only_a_job_local_profile(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp).resolve() / "seds-release-signing"
            values = {"RUNNER_TEMP": temp, "IOS_DISTRIBUTION_MOBILEPROVISION": str(directory / "appstore.mobileprovision"),
                      ci.IOS_LIVE_ACTIVITY_PROFILE_ENV: str(directory / "liveactivity-appstore.mobileprovision"),
                      ci.IOS_LIVE_ACTIVITY_PROFILE_SECRET: "fixture"}
            with patch.dict(os.environ, values, clear=True):
                env = ci.release_env("ios")
            self.assertEqual(env[ci.IOS_LIVE_ACTIVITY_PROFILE_ENV], values[ci.IOS_LIVE_ACTIVITY_PROFILE_ENV])
            self.assertNotIn(ci.IOS_LIVE_ACTIVITY_PROFILE_SECRET, env)
            elsewhere = {**values, ci.IOS_LIVE_ACTIVITY_PROFILE_ENV: "/elsewhere/p.mobileprovision"}
            with patch.dict(os.environ, elsewhere, clear=True), self.assertRaisesRegex(RuntimeError, "job-local"):
                ci.release_env("ios")

    def test_build_only_env_drops_the_profile_and_secret(self):
        names = [ci.IOS_LIVE_ACTIVITY_PROFILE_ENV, ci.IOS_LIVE_ACTIVITY_PROFILE_SECRET,
                 "IOS_LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION"]
        with patch.dict(os.environ, {name: "fixture" for name in names}):
            self.assertFalse(set(names) & set(ci.ci_env()))

    def test_store_build_needs_xcodegen_with_the_profile(self):
        with tempfile.TemporaryDirectory() as runner, tempfile.TemporaryDirectory() as temp:
            directory = Path(runner).resolve() / "seds-release-signing"
            values = {"RUNNER_TEMP": runner, "IOS_DISTRIBUTION_MOBILEPROVISION": str(directory / "appstore.mobileprovision"),
                      ci.IOS_LIVE_ACTIVITY_PROFILE_ENV: str(directory / "liveactivity-appstore.mobileprovision")}
            seen = []
            def checked(argv, env, label, **kwargs):
                seen.append((argv, env))
                output = Path(temp) / ci.STORE_OUTPUTS["ios"]
                output.parent.mkdir(parents=True, exist_ok=True)
                output.write_bytes(b"ipa")
            def which(tool, path=None, xcodegen=True):
                return None if tool == "xcodegen" and not xcodegen else f"/bin/{tool}"
            common = [patch.object(ci, "ROOT", Path(temp)), patch.dict(os.environ, values, clear=True),
                      patch.object(ci, "validate_host"), patch.object(ci, "checked", side_effect=checked)]
            with contextlib.ExitStack() as stack:
                for item in common:
                    stack.enter_context(item)
                stack.enter_context(patch.object(ci.shutil, "which", side_effect=which))
                ci.store_build("ios")
            (argv, env), = seen
            # The iPhone target: build.py embeds the extension when the profile is set.
            self.assertEqual(argv[1:4], ["build.py", "--target", "ios"])
            self.assertTrue(env[ci.IOS_LIVE_ACTIVITY_PROFILE_ENV].endswith("liveactivity-appstore.mobileprovision"))
            with contextlib.ExitStack() as stack:
                for item in common:
                    stack.enter_context(item)
                stack.enter_context(patch.object(ci.shutil, "which",
                                                 side_effect=lambda tool, path=None: which(tool, path, False)))
                with self.assertRaisesRegex(RuntimeError, "Live Activity needs xcodegen"):
                    ci.store_build("ios")


def make_products(root, bundle_id=LIVE):
    """A built widget extension and framework, as Xcode leaves them."""
    appex = root / "products" / targets.LIVE_ACTIVITY_APPEX
    write_plist(appex, {"CFBundleIdentifier": bundle_id, "CFBundleShortVersionString": "1.0", "CFBundleVersion": "1",
                        "NSExtension": {"NSExtensionPointIdentifier": "com.apple.widgetkit-extension"}})
    framework = root / "products" / targets.LIVE_ACTIVITY_FRAMEWORK
    write_plist(framework, {"CFBundleIdentifier": "com.UBSEDS.GS26.liveactivitykit",
                            "CFBundleShortVersionString": "1.0", "CFBundleVersion": "1"}, binary=True)
    return appex, framework


def make_app(root):
    app = root / "dist" / "UBSEDS GS.app"
    write_plist(app, {"CFBundleIdentifier": PHONE, "CFBundleShortVersionString": "0.4.0", "CFBundleVersion": "42"})
    return app


class EmbedLiveActivity(unittest.TestCase):
    def test_embedding_places_both_stamps_versions_and_declares_live_activities(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            app = make_app(root)
            appex, framework = make_products(root)
            embedded = targets.embed_live_activity(appex, framework, app)
            self.assertEqual(embedded, app / "PlugIns" / targets.LIVE_ACTIVITY_APPEX)
            kit = app / "Frameworks" / targets.LIVE_ACTIVITY_FRAMEWORK
            self.assertTrue((kit / "Info.plist").read_bytes().startswith(b"bplist"), "binary plists stay binary")
            for bundle in [embedded, kit]:
                info = plistlib.loads((bundle / "Info.plist").read_bytes())
                self.assertEqual((info["CFBundleShortVersionString"], info["CFBundleVersion"]), ("0.4.0", "42"))
            self.assertIs(plistlib.loads((app / "Info.plist").read_bytes())["NSSupportsLiveActivities"], True)
            # The Xcode products are left alone; embedding again replaces the copy.
            self.assertEqual(plistlib.loads((appex / "Info.plist").read_bytes())["CFBundleVersion"], "1")
            targets.embed_live_activity(appex, framework, app)
            self.assertEqual(sorted(p.name for p in (app / "PlugIns").iterdir()), [targets.LIVE_ACTIVITY_APPEX])

    def test_an_extension_for_another_app_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            app = make_app(root)
            appex, framework = make_products(root, bundle_id="com.example.other.liveactivity")
            with self.assertRaisesRegex(RuntimeError, "is not com.UBSEDS.GS26.liveactivity"):
                targets.embed_live_activity(appex, framework, app)
            self.assertFalse((app / "PlugIns").exists())


class ApplyLiveActivity(unittest.TestCase):
    """build.py: build and embed only with a profile; skip with one line otherwise."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.app = make_app(self.root)
        self.out = io.StringIO()

    def tearDown(self):
        self.temp.cleanup()

    def apply(self, sign_kind, *, profile_path, problem=None, build_products=True):
        ran = []
        def fake_run(command, cwd, env=None, **kwargs):
            ran.append(command)
            if build_products and command[0] == "xcodebuild":
                make_products(self.root / "built")
        products = (self.root / "built" / "products" / targets.LIVE_ACTIVITY_APPEX,
                    self.root / "built" / "products" / targets.LIVE_ACTIVITY_FRAMEWORK)
        with patch.object(build, "ios_live_activity_mobileprovision_path", return_value=profile_path) as lookup, \
             patch.object(targets, "apple_watch_tool_problem", return_value=problem), \
             patch.object(targets, "live_activity_products", return_value=products), \
             patch.object(build, "run", side_effect=fake_run), contextlib.redirect_stdout(self.out):
            result = build._apply_live_activity(self.root, self.app, sign_kind, debug_mode=False)
        lookup.assert_called_once_with(sign_kind, self.root, bundle_id=LIVE)
        return result, ran

    def test_without_a_profile_nothing_is_built(self):
        result, ran = self.apply("distribution", profile_path=None)
        self.assertIsNone(result)
        self.assertEqual(ran, [])
        self.assertIn(f"Live Activity skipped: no distribution profile for {LIVE}", self.out.getvalue())
        self.assertNotIn("NSSupportsLiveActivities", plistlib.loads((self.app / "Info.plist").read_bytes()))

    def test_with_a_profile_the_extension_is_built_and_embedded(self):
        result, ran = self.apply("distribution", profile_path=Path("live.mobileprovision"))
        self.assertEqual(result, Path("live.mobileprovision"))
        self.assertEqual([command[0] for command in ran], ["xcodegen", "xcodebuild"])
        self.assertTrue((self.app / "PlugIns" / targets.LIVE_ACTIVITY_APPEX).is_dir())
        self.assertTrue((self.app / "Frameworks" / targets.LIVE_ACTIVITY_FRAMEWORK).is_dir())

    def test_missing_tools_skip_a_development_build_and_fail_a_store_build(self):
        result, ran = self.apply("development", profile_path=Path("dev.mobileprovision"), problem="xcodegen not found")
        self.assertIsNone(result)
        self.assertEqual(ran, [])
        self.assertIn("Live Activity skipped: Building the Live Activity needs tools", self.out.getvalue())
        with self.assertRaisesRegex(RuntimeError, "xcodegen not found"):
            self.apply("distribution", profile_path=Path("live.mobileprovision"), problem="xcodegen not found")

    def test_a_build_without_products_fails(self):
        with self.assertRaisesRegex(RuntimeError, "produced no"):
            self.apply("distribution", profile_path=Path("live.mobileprovision"), build_products=False)

    def test_profile_lookup_is_optional_and_checks_the_kind(self):
        profiles = {}
        def decode(path, frontend_dir):
            return profiles[Path(path).name]
        store = self.root / "live-appstore.mobileprovision"
        store.write_bytes(b"x")
        profiles[store.name] = {"Entitlements": {"application-identifier": f"{TEAM}.{LIVE}", "get-task-allow": False}}
        dev = self.root / "live-dev.mobileprovision"
        dev.write_bytes(b"x")
        profiles[dev.name] = {"Entitlements": {"application-identifier": f"{TEAM}.{LIVE}", "get-task-allow": True},
                              "ProvisionedDevices": ["00008110-1"]}
        with patch.object(build, "_decode_mobileprovision", side_effect=decode), \
             patch.object(build, "_find_installed_ios_development_profile", return_value=None), \
             contextlib.redirect_stdout(self.out), contextlib.redirect_stderr(io.StringIO()):
            with patch.dict(os.environ, {"IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION": ""}):
                self.assertIsNone(build.ios_live_activity_mobileprovision_path("distribution", self.root, bundle_id=LIVE))
            with patch.dict(os.environ, {"IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION": str(store)}):
                self.assertEqual(build.ios_live_activity_mobileprovision_path("distribution", self.root, bundle_id=LIVE),
                                 store)
            with patch.dict(os.environ, {"IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION": str(dev)}):
                self.assertIsNone(build.ios_live_activity_mobileprovision_path("distribution", self.root, bundle_id=LIVE))
            with patch.dict(os.environ, {"IOS_LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION": str(dev)}):
                self.assertEqual(build.ios_live_activity_mobileprovision_path("development", self.root, bundle_id=LIVE),
                                 dev)
            with patch.dict(os.environ, {"IOS_LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION": str(store)}):
                self.assertIsNone(build.ios_live_activity_mobileprovision_path("development", self.root, bundle_id=LIVE))
            with patch.dict(os.environ, {"IOS_LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION": ""}):
                self.assertIsNone(build.ios_live_activity_mobileprovision_path("development", self.root, bundle_id=LIVE))
        self.assertIn("is a development profile, not a distribution profile", self.out.getvalue())


class FakeAppleWithLiveActivity(watch_store.FakeApple):
    KINDS = {"GS26.app": "phone", "GS26Watch.app": "watch", "GS26WatchWidgets.appex": "widget",
             targets.LIVE_ACTIVITY_APPEX: "live", targets.LIVE_ACTIVITY_FRAMEWORK: "kit"}

    @staticmethod
    def kind(path):
        return FakeAppleWithLiveActivity.KINDS[Path(path).name]

    def default_entitlements(self, kind):
        if kind == "live":
            return {"application-identifier": f"{TEAM}.{LIVE}", "com.apple.developer.team-identifier": TEAM,
                    "get-task-allow": False, "beta-reports-active": True}
        return super().default_entitlements(kind)


def add_live_activity(app, *, appex=True, framework=True, supports=True, appex_info=None):
    if appex:
        bundle = app / "PlugIns" / targets.LIVE_ACTIVITY_APPEX
        write_plist(bundle, {"CFBundleIdentifier": LIVE, "CFBundleShortVersionString": "0.4.0", "CFBundleVersion": "40",
                             "NSExtension": {"NSExtensionPointIdentifier": "com.apple.widgetkit-extension"},
                             **(appex_info or {})})
        (bundle / "embedded.mobileprovision").write_text("live")
    if framework:
        write_plist(app / "Frameworks" / targets.LIVE_ACTIVITY_FRAMEWORK, {"CFBundleIdentifier": "kit"})
    if supports:
        info = plistlib.loads((app / "Info.plist").read_bytes())
        info["NSSupportsLiveActivities"] = True
        (app / "Info.plist").write_bytes(plistlib.dumps(info))


class StoreVerifyLiveActivity(unittest.TestCase):
    def verify(self, *, expect=True, apple=None, **live):
        profiles = {"phone": profile(PHONE), "live": profile(LIVE)}
        with tempfile.TemporaryDirectory() as temp, tempfile.TemporaryDirectory() as source, \
             tempfile.NamedTemporaryFile() as summary:
            app = watch_store.fake_payload(Path(source), watch=False)
            if live.pop("embedded", True):
                add_live_activity(app, **live)
            fake = FakeAppleWithLiveActivity(Path(source), **(apple or {}))
            values = {"GITHUB_STEP_SUMMARY": summary.name}
            if expect:
                values[ci.IOS_LIVE_ACTIVITY_PROFILE_ENV] = "/runner/seds-release-signing/liveactivity.mobileprovision"
            with patch.object(ci, "ROOT", Path(temp)), patch.dict(os.environ, values, clear=True), \
                 patch.object(ci.subprocess, "run", side_effect=fake), \
                 patch.object(ci, "mobileprovision_info", side_effect=lambda p: profiles[Path(p).read_text()]), \
                 patch.object(ci, "utc_now", return_value=NOW), contextlib.redirect_stdout(io.StringIO()):
                try:
                    ci.verify_store_ios(watch_store.INFO)
                    outcome = Path(summary.name).read_text()
                except RuntimeError as error:
                    outcome = error
            return outcome, fake.calls

    def test_embedded_live_activity_passes_and_is_reported(self):
        summary, calls = self.verify()
        self.assertIsInstance(summary, str, summary)
        self.assertIn(f"Live Activity: **embedded** at `PlugIns/{targets.LIVE_ACTIVITY_APPEX}`", summary)
        checked = {Path(c[-1]).name for c in calls if c[:2] == ["codesign", "-dvv"]}
        self.assertEqual(checked, {"GS26.app", targets.LIVE_ACTIVITY_APPEX, targets.LIVE_ACTIVITY_FRAMEWORK})

    def test_without_the_profile_the_ipa_is_reported_without_it(self):
        summary, _ = self.verify(expect=False, embedded=False)
        self.assertIsInstance(summary, str, summary)
        self.assertIn("Live Activity: **not embedded**", summary)

    def test_inconsistent_live_activity_fails(self):
        for label, kwargs, message in [
            ("missing", dict(embedded=False), "Expected PlugIns/GS26LiveActivity.appex"),
            ("unexpected", dict(expect=False), "no Live Activity App Store profile"),
            ("no framework", dict(framework=False), "no Frameworks/GS26LiveActivityKit.framework"),
            ("no plist key", dict(supports=False), "NSSupportsLiveActivities"),
            ("version", dict(appex_info={"CFBundleVersion": "1"}), "Live Activity extension has version/build"),
            ("not a widget", dict(appex_info={"NSExtension": {"NSExtensionPointIdentifier": "com.apple.share-services"}}),
             "not a WidgetKit extension"),
            ("framework signer", dict(apple={"authority": {"kit": "Apple Development: UB SEDS (TEAM123456)"}}),
             "GS26LiveActivityKit.framework is not signed by"),
            ("extension team", dict(apple={"teams": {"live": "OTHERTEAM1"}}), "signed for team 'OTHERTEAM1'"),
        ]:
            with self.subTest(label):
                outcome, _ = self.verify(**kwargs)
                self.assertIsInstance(outcome, RuntimeError, label)
                self.assertRegex(str(outcome), message)


if __name__ == "__main__":
    unittest.main()
