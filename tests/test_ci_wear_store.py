"""The Wear OS app in the Play release: the Wear bundle built beside the phone
AAB with the same upload key, its version scheme, its verification, and its
upload to a Wear OS form-factor track (PLAY_WEAR_TRACK). Nothing here runs
Gradle, bundletool or jarsigner, or contacts Google: those are fixtures."""
import base64
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib
import unittest
from unittest.mock import Mock, patch

import yaml

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("frontend_ci_wear_store", ROOT / "scripts/ci/frontend.py")
ci = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ci)
targets_spec = importlib.util.spec_from_file_location("wear_store_targets", ROOT / "scripts/build_targets.py")
targets = importlib.util.module_from_spec(targets_spec)
targets_spec.loader.exec_module(targets)

INFO = {"tag": "v0.4.0b41", "version": "0.4.0", "build": "41", "name": "Version 0.4.0 Build 41",
        "version_code": 400041, "wear_version_code": 1_000_400_041}
WEAR_CODE = "1000400041"
CERT = "ab" * 32


def write_bundle(path, signed):
    """A minimal AAB-shaped zip, with or without a JAR signature."""
    import zipfile
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr("base/manifest/AndroidManifest.xml", b"manifest")
        if signed:
            archive.writestr("META-INF/MANIFEST.MF", "Manifest-Version: 1.0\n")
            archive.writestr("META-INF/UPLOAD.SF", "Signature-Version: 1.0\n")
            archive.writestr("META-INF/UPLOAD.RSA", b"block")


def fixture_root(version="0.4.0", build="41"):
    directory = tempfile.TemporaryDirectory()
    root = Path(directory.name)
    (root / "Cargo.toml").write_text(f'[package]\nname = "x"\nversion = "{version}"\n')
    (root / "Dioxus.toml").write_text(f'[application]\nname = "x"\nbuild = "{build}"\n')
    return directory, root


class VersionScheme(unittest.TestCase):
    def test_wear_version_is_the_phone_name_and_offset_phone_code(self):
        self.assertEqual(ci.WEAR_VERSION_CODE_OFFSET, targets.WEAR_VERSION_CODE_OFFSET)
        self.assertEqual(ci.WEAR_STORE_OUTPUT, Path("dist") / targets.WEAR_AAB_NAME)
        directory, root = fixture_root()
        with directory, patch.object(ci, "ROOT", root):
            info = ci.release_version("v0.4.0b41")
            self.assertEqual(info["version_code"], 400041)
            self.assertEqual(info["wear_version_code"], 1_000_400_041)
            self.assertEqual(targets.wear_version(root), (1_000_400_041, "0.4.0"))
        # The real repository: both scripts agree on the current version.
        cargo = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
        build = tomllib.loads((ROOT / "Dioxus.toml").read_text())["application"]["build"]
        info = ci.release_version(f"v{cargo}b{build}")
        self.assertEqual(targets.wear_version(ROOT), (info["wear_version_code"], info["version"]))
        # Always above every phone code (99.99.99 build 999 is the largest).
        self.assertGreater(ci.WEAR_VERSION_CODE_OFFSET, 99 * 10_000_000 + 99 * 100_000 + 99 * 1_000 + 999)
        self.assertLessEqual(ci.WEAR_VERSION_CODE_OFFSET * 2, 2_100_000_000, "Play's versionCode limit")
        directory, root = fixture_root(version="0.100.0")
        with directory, self.assertRaises(ValueError):
            targets.wear_version(root)

    def test_gradle_reads_the_properties_and_keeps_local_defaults(self):
        gradle = (ROOT / "watch/wear/app/build.gradle.kts").read_text()
        self.assertIn('versionCode = (findProperty("gs26.versionCode") as String?)?.toInt() ?: 1', gradle)
        self.assertIn('versionName = (findProperty("gs26.versionName") as String?) ?: "1.0"', gradle)
        manifest = (ROOT / "watch/wear/app/src/main/AndroidManifest.xml").read_text()
        self.assertIn('<uses-feature android:name="android.hardware.type.watch" />', manifest)

    def test_bundle_command_stamps_the_version_and_apk_commands_do_not(self):
        directory, root = fixture_root()
        with directory, patch.object(targets.platform, "system", return_value="Linux"):
            bundle = targets.wearos_build_command(root, "wearos", False, "aab")
            apk = targets.wearos_build_command(root, "wearos", False)
        self.assertEqual(bundle[-1], ":app:bundleRelease")
        self.assertIn("-Pgs26.versionCode=1000400041", bundle)
        self.assertIn("-Pgs26.versionName=0.4.0", bundle)
        self.assertEqual(apk[-1], ":app:assembleRelease")
        self.assertFalse([part for part in apk if "versionCode" in part or "versionName" in part])
        self.assertEqual(targets.wearos_product(root, False, "aab"),
                         root / "watch/wear/app/build/outputs/bundle/release/app-release.aab")

    def test_build_py_bundle_is_signed_through_the_environment_and_staged(self):
        prefix = "ORG_GRADLE_PROJECT_gs26Signing"
        local = {"ANDROID_HOME": "/sdk", "ANDROID_KEYSTORE_PATH": "/k/upload.jks", "ANDROID_KEY_ALIAS": "upload",
                 "ANDROID_KEYSTORE_PASSWORD": "fixture-keystore-secret-7f3a"}
        directory, root = fixture_root()
        with directory, patch.dict(os.environ, local), patch.object(targets, "watch_tool_problem", return_value=None), \
             contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            product = targets.wearos_product(root, False, "aab")
            product.parent.mkdir(parents=True)
            write_bundle(product, signed=True)
            with patch.object(targets.subprocess, "run") as run:
                targets.handle_target_args(["--target", "wearos", "--release", "--package-type", "aab"],
                                           root, Mock(), Mock())
            command, kwargs = run.call_args.args[0], run.call_args.kwargs
            self.assertEqual(command[-1], ":app:bundleRelease")
            # A distinctive value: a short one can match random temp paths.
            self.assertFalse(any("fixture-keystore-secret-7f3a" in part for part in command))
            self.assertEqual(kwargs["env"][prefix + "StorePassword"], "fixture-keystore-secret-7f3a")
            self.assertEqual((root / ci.WEAR_STORE_OUTPUT).read_bytes(), product.read_bytes())
            # An unsigned bundle (the signing never reached Gradle) is refused, not staged.
            (root / ci.WEAR_STORE_OUTPUT).unlink()
            write_bundle(product, signed=False)
            errors = io.StringIO()
            with patch.object(targets.subprocess, "run"), contextlib.redirect_stdout(errors), \
                 contextlib.redirect_stderr(errors), self.assertRaises(SystemExit):
                targets.handle_target_args(["--target", "wearos", "--release", "--package-type", "aab"],
                                           root, Mock(), Mock())
            self.assertIn("Wear OS release AAB is unsigned although signing was configured", errors.getvalue())
            self.assertFalse((root / ci.WEAR_STORE_OUTPUT).exists())

    def test_signing_reaches_gradle_through_a_posix_sh_wrapper(self):
        # gradlew is a /bin/sh script. dash (Ubuntu's /bin/sh, the CI runners')
        # drops environment variables whose names are not shell identifiers, so
        # ORG_GRADLE_PROJECT_gs26.signing.* never reached Gradle and release dry
        # run 46220119889 built an unsigned Wear bundle (no validateSigningRelease).
        local = {"ANDROID_KEYSTORE_PATH": "/k/upload.jks", "ANDROID_KEY_ALIAS": "upload",
                 "ANDROID_KEYSTORE_PASSWORD": "pw", "ANDROID_KEY_PASSWORD": "kpw", "ANDROID_KEYSTORE_TYPE": "PKCS12"}
        properties = targets.wearos_signing_properties(local)
        self.assertEqual(len(properties), 5)
        for key in properties:
            self.assertRegex(key, r"^[A-Za-z_][A-Za-z0-9_]*$")
        gradle = (Path(__file__).resolve().parents[1] / "watch/wear/app/build.gradle.kts").read_text(encoding="utf-8")
        for key in properties:
            name = key.removeprefix("ORG_GRADLE_PROJECT_")
            self.assertIn(f'findProperty("{name}")', gradle)
        self.assertNotIn('findProperty("gs26.signing.', gradle)


class WearTrack(unittest.TestCase):
    def test_track_ids(self):
        self.assertIsNone(ci.play_wear_track(""))
        self.assertIsNone(ci.play_wear_track("  "))
        with patch.dict(os.environ, {}, clear=True):
            self.assertIsNone(ci.play_wear_track())
        with patch.dict(os.environ, {"PLAY_WEAR_TRACK": "wear:internal"}, clear=True):
            self.assertEqual(ci.play_wear_track(), "wear:internal")
        for raw, track in [("wear:internal", "wear:internal"), ("WEAR:Internal", "wear:internal"),
                           ("wear:beta", "wear:beta"), ("wear:Watch testers", "wear:Watch testers")]:
            self.assertEqual(ci.play_wear_track(raw), track, raw)
        for raw in ["wear:production", "WEAR:Production", "internal", "beta", "tv:internal", "wear:", "wear:a/b", "wear: x"]:
            with self.subTest(raw=raw), self.assertRaises(RuntimeError):
                ci.play_wear_track(raw)
        self.assertEqual(ci.play_track_path("wear:internal"), "wear%3Ainternal")
        self.assertEqual(ci.play_track_path("internal"), "internal")
        self.assertTrue(ci.play_testing_track("wear:beta"))
        self.assertFalse(ci.play_testing_track("wear:production"))
        self.assertFalse(ci.play_testing_track("production"))

    def test_store_check_reports_and_validates_the_wear_track_before_any_build(self):
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp) / "out"
            base = {"GITHUB_OUTPUT": str(out), "PLAY_SERVICE_ACCOUNT_JSON_B64": "x",
                    "ANDROID_UPLOAD_KEYSTORE_B64": "x", "ANDROID_KEYSTORE_PASSWORD": "x"}
            with patch.dict(os.environ, {**base, "PLAY_WEAR_TRACK": "wear:internal"}, clear=True), \
                 contextlib.redirect_stdout(io.StringIO()):
                self.assertTrue(ci.store_check("play"))
            self.assertIn("wear_track=wear:internal\n", out.read_text())
            for track in ["wear:production", "alpha"]:
                with patch.dict(os.environ, {**base, "PLAY_WEAR_TRACK": track}, clear=True), \
                     contextlib.redirect_stdout(io.StringIO()), self.assertRaises(RuntimeError):
                    ci.store_check("play")
            # Promotion never looks at it.
            with patch.dict(os.environ, {"PLAY_WEAR_TRACK": "wear:production"}, clear=True):
                self.assertEqual(ci.store_options("play-promote"), {"track": "internal"})


class WearStoreBuild(unittest.TestCase):
    def run_store_build(self, stale=False, alias=True):
        with tempfile.TemporaryDirectory() as runner, tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            keystore = Path(runner).resolve() / "seds-release-signing" / "upload.jks"
            values = {"RUNNER_TEMP": runner, "ANDROID_KEYSTORE_PATH": str(keystore),
                      "ANDROID_KEYSTORE_PASSWORD": "pw", "ANDROID_KEY_PASSWORD": "kpw"}
            if alias:
                values["ANDROID_KEY_ALIAS"] = "release-upload"
            if stale:
                (root / ci.WEAR_STORE_OUTPUT).parent.mkdir(parents=True)
                (root / ci.WEAR_STORE_OUTPUT).write_bytes(b"old")
            seen = []
            def build(argv, env, label, **kwargs):
                seen.append((argv, env, label, kwargs))
                output = root / (ci.WEAR_STORE_OUTPUT if "wearos" in argv else ci.STORE_OUTPUTS["android"])
                output.parent.mkdir(parents=True, exist_ok=True)
                output.write_bytes(b"aab")
            with patch.object(ci, "ROOT", root), patch.dict(os.environ, values, clear=True), \
                 patch.object(ci, "validate_host"), patch.object(ci, "verify_bundletool"), \
                 patch.object(ci.shutil, "which", return_value="/bin/tool"), \
                 patch.object(ci, "checked_gradle_build", side_effect=build):
                ci.store_build("android")
            return seen, root

    def test_phone_then_wear_bundle_with_the_same_upload_key(self):
        seen, root = self.run_store_build()
        self.assertEqual([label for _, _, label, _ in seen], ["store-android", "store-wearos"])
        argv, env, _, options = seen[1]
        self.assertEqual(argv[1:], ["build.py", "--target", "wearos", "--release", "--package-type", "aab"])
        self.assertNotIn("--no-sign", argv)
        self.assertEqual(options, {})
        for key in ["ANDROID_KEYSTORE_PATH", "ANDROID_KEYSTORE_PASSWORD", "ANDROID_KEY_PASSWORD"]:
            self.assertEqual(env[key], seen[0][1][key])
        self.assertEqual(env["ANDROID_KEY_ALIAS"], "release-upload")
        self.assertEqual(env["GRADLE_USER_HOME"], str(root / ".gradle-user-home"))
        self.assertFalse([key for key in env if key.startswith("SEDS_GS_CI_ANDROID_")])
        # build_targets signs with exactly these variables.
        properties = targets.wearos_signing_properties(env)
        # The app's signingConfig signs the bundle (and the APK).
        self.assertEqual(properties["ORG_GRADLE_PROJECT_gs26SigningKeyAlias"], "release-upload")
        self.assertEqual(properties["ORG_GRADLE_PROJECT_gs26SigningKeyPassword"], "kpw")
        self.assertEqual(properties["ORG_GRADLE_PROJECT_gs26SigningStorePassword"], "pw")
        self.assertTrue(properties["ORG_GRADLE_PROJECT_gs26SigningStoreFile"].endswith("upload.jks"))

    def test_alias_defaults_to_upload_and_stale_bundles_are_refused(self):
        seen, _ = self.run_store_build(alias=False)
        self.assertEqual(seen[1][1]["ANDROID_KEY_ALIAS"], "upload")
        with self.assertRaisesRegex(RuntimeError, "stale"):
            self.run_store_build(stale=True)


class WearVerify(unittest.TestCase):
    MANIFEST = {"/manifest/@package": "com.UBSEDS.GS26", "/manifest/@android:versionCode": WEAR_CODE,
                "/manifest/@android:versionName": "0.4.0",
                "/manifest/uses-feature/@android:name": "android.hardware.type.watch\nandroid.hardware.microphone",
                "/manifest/uses-feature[@android:name='android.hardware.type.watch']/@android:required": ""}

    def verify(self, signer=CERT, track="", **manifest):
        values = {**self.MANIFEST, **manifest}
        def run(argv, **kwargs):
            if argv[0] == "jarsigner":
                return subprocess.CompletedProcess(argv, 0, "jar verified.\n", "")
            digest = ":".join(re.findall("..", signer.upper()))
            return subprocess.CompletedProcess(argv, 0, f"Signer #1:\n\t SHA256: {digest}\n", "")
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / ci.WEAR_STORE_OUTPUT).parent.mkdir(parents=True)
            (root / ci.WEAR_STORE_OUTPUT).write_bytes(b"aab")
            env = {"SEDS_GS_RELEASE_ANDROID_CERT_SHA256": CERT, "PLAY_WEAR_TRACK": track}
            with patch.object(ci, "ROOT", root), patch.dict(os.environ, env, clear=True), \
                 patch.object(ci.subprocess, "run", side_effect=run), patch.object(ci, "android_page_alignment") as align, \
                 patch.object(ci, "bundletool_value", side_effect=lambda aab, xpath: values[xpath]), \
                 contextlib.redirect_stdout(io.StringIO()) as out:
                ci.verify_store_wear(INFO)
            align.assert_called_once_with([root / ci.WEAR_STORE_OUTPUT], require_native=False)
            return out.getvalue()

    def test_good_bundle_is_reported_with_its_upload_target(self):
        summary = self.verify()
        self.assertIn(f"versionCode {WEAR_CODE}", summary)
        self.assertIn("PLAY_WEAR_TRACK unset", summary)
        self.assertIn("**wear:internal** Wear OS track", self.verify(track="wear:internal"))

    def test_wrong_identity_version_feature_or_signer_fails(self):
        for change, needle in [({"/manifest/@package": "com.example"}, "package"),
                               ({"/manifest/@android:versionCode": "1"}, "versionCode"),
                               ({"/manifest/@android:versionCode": "400041"}, "versionCode"),
                               ({"/manifest/@android:versionName": "1.0"}, "versionName"),
                               ({"/manifest/uses-feature/@android:name": "android.hardware.microphone"}, "type.watch"),
                               ({"/manifest/uses-feature[@android:name='android.hardware.type.watch']/@android:required":
                                 "false"}, "type.watch")]:
            with self.subTest(change=change), self.assertRaisesRegex(RuntimeError, needle):
                self.verify(**change)
        with self.assertRaisesRegex(RuntimeError, "upload keystore"):
            self.verify(signer="cd" * 32)

    def test_phone_verification_also_verifies_the_wear_bundle(self):
        source = ci.verify_store_android.__code__.co_names
        self.assertIn("verify_store_wear", source)


class WearUpload(unittest.TestCase):
    def run_upload(self, responses, track="wear:internal"):
        calls = []
        def call(token, method, url, *, body=None, data=None, content_type="application/json", timeout=120):
            calls.append((method, url, body, data))
            for (want_method, suffix), result in responses.items():
                if method == want_method and url.endswith(suffix):
                    if isinstance(result, list):
                        result = result.pop(0)
                    if isinstance(result, Exception):
                        raise result
                    return result
            return {}
        account = {"client_email": "u@example.iam.gserviceaccount.com", "private_key": "PEM",
                   "token_uri": ci.GOOGLE_TOKEN_URI}
        with tempfile.TemporaryDirectory() as temp, tempfile.TemporaryDirectory() as runner:
            root = Path(temp)
            for path, data in [(ci.WEAR_STORE_OUTPUT, b"wear-aab"), (ci.STORE_OUTPUTS["android"], b"phone-aab")]:
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_bytes(data)
            env = {"RUNNER_TEMP": runner, "PLAY_WEAR_TRACK": track,
                   "PLAY_SERVICE_ACCOUNT_JSON_B64": base64.b64encode(json.dumps(account).encode()).decode()}
            with patch.object(ci, "ROOT", root), patch.dict(os.environ, env, clear=True), \
                 patch.object(ci, "google_access_token", return_value="fixture-token"), \
                 contextlib.redirect_stdout(io.StringIO()) as out:
                try:
                    outcome = ci.upload_play_wear(INFO, call=call)
                except RuntimeError as error:
                    outcome = error
        return outcome, calls, out.getvalue()

    def test_unset_track_skips_loudly_without_any_call(self):
        outcome, calls, out = self.run_upload({}, track="")
        self.assertEqual(outcome, "skipped")
        self.assertEqual(calls, [])
        self.assertIn("::warning title=Wear OS app not uploaded::", out)
        self.assertIn("Wear OS app: skipped (PLAY_WEAR_TRACK unset)", out)
        self.assertIn("Form factors", out)

    def test_first_upload_creates_the_release_on_a_new_wear_track_in_one_edit(self):
        outcome, calls, out = self.run_upload({("POST", "/edits"): {"id": "e1"},
                                               ("POST", "bundles?uploadType=media"): {"versionCode": int(WEAR_CODE)}})
        self.assertEqual(outcome, "uploaded")
        self.assertEqual([method for method, *_ in calls], ["POST", "POST", "PUT", "POST"])
        self.assertTrue(calls[1][1].startswith(ci.PLAY_UPLOAD_API + "/com.UBSEDS.GS26/edits/e1/bundles"))
        self.assertEqual(calls[1][3], b"wear-aab")
        self.assertEqual(calls[2][1], ci.PLAY_API + "/com.UBSEDS.GS26/edits/e1/tracks/wear%3Ainternal")
        self.assertEqual(calls[2][2], {"track": "wear:internal", "releases": [
            {"name": "Version 0.4.0 Build 41", "versionCodes": [WEAR_CODE], "status": "completed"}]})
        self.assertEqual(calls[3][1], ci.PLAY_API + "/com.UBSEDS.GS26/edits/e1:commit")
        self.assertIn(f"Wear OS app: uploaded to wear:internal (versionCode {WEAR_CODE})", out)

    def test_draft_app_falls_back_to_a_draft_wear_release(self):
        draft = ci.PlayError(400, "Only releases with status draft may be created on draft app.")
        outcome, calls, _ = self.run_upload({("POST", "/edits"): {"id": "e1"},
                                             ("POST", "bundles?uploadType=media"): {"versionCode": int(WEAR_CODE)},
                                             ("POST", ":commit"): [draft, {}]})
        self.assertEqual(outcome, "uploaded")
        self.assertEqual([body["releases"][0]["status"] for method, _, body, _ in calls if method == "PUT"],
                         ["completed", "draft"])

    def test_form_factor_not_enabled_fails_with_the_console_steps(self):
        for responses in [{("POST", "bundles?uploadType=media"):
                           ci.PlayError(403, "This app does not support the Wear OS form factor.")},
                          {("POST", "bundles?uploadType=media"): {"versionCode": int(WEAR_CODE)},
                           ("PUT", "/tracks/wear%3Ainternal"): ci.PlayError(404, "Track not found: wear:internal")}]:
            with self.subTest(responses=list(responses)):
                outcome, calls, _ = self.run_upload({("POST", "/edits"): {"id": "e1"}, **responses})
                self.assertIsInstance(outcome, RuntimeError)
                self.assertIn("Advanced settings > Form factors", str(outcome))
                self.assertIn("PLAY_WEAR_TRACK", str(outcome))
                self.assertEqual(calls[-1][0], "DELETE")

    def test_reruns_and_other_failures(self):
        used = ci.PlayError(403, "APK specifies a version code that has already been used.")
        outcome, calls, out = self.run_upload({("POST", "/edits"): {"id": "e1"}, ("POST", "bundles?uploadType=media"): used,
                                               ("GET", "/tracks/wear%3Ainternal"): {"releases": [{"versionCodes": [WEAR_CODE]}]}})
        self.assertEqual(outcome, "already-uploaded")
        self.assertIn("already on wear:internal", out)
        self.assertEqual(calls[-1][0], "DELETE")
        # A new track Play has no entry for yet answers 404: the code is not there.
        for lookup in [ci.PlayError(404, "Not found"), {}]:
            outcome, calls, _ = self.run_upload({("POST", "/edits"): {"id": "e1"}, ("POST", "bundles?uploadType=media"): used,
                                                 ("GET", "/tracks/wear%3Ainternal"): lookup})
            self.assertIsInstance(outcome, RuntimeError)
            self.assertIn("already used", str(outcome))
            self.assertEqual(calls[-1][0], "DELETE")
        for responses in [{("POST", "bundles?uploadType=media"): {"versionCode": 400041}},
                          {("POST", "bundles?uploadType=media"): ci.PlayError(403, "The caller does not have permission")}]:
            outcome, calls, _ = self.run_upload({("POST", "/edits"): {"id": "e1"}, **responses})
            self.assertIsInstance(outcome, RuntimeError)
            self.assertEqual(calls[-1][0], "DELETE")
        outcome, calls, _ = self.run_upload({}, track="wear:production")
        self.assertIsInstance(outcome, RuntimeError)
        self.assertEqual(calls, [])

    def test_store_upload_sends_the_phone_then_the_wear_bundle(self):
        order = []
        with patch.object(ci, "release_version", return_value=INFO), \
             patch.object(ci, "upload_play", side_effect=lambda info: order.append("phone") or "uploaded"), \
             patch.object(ci, "upload_play_wear", side_effect=lambda info: order.append("wear") or "skipped"):
            self.assertEqual(ci.store_upload("android", INFO["tag"]), "uploaded")
        self.assertEqual(order, ["phone", "wear"])
        with patch.object(ci, "release_version", return_value=INFO), \
             patch.object(ci, "upload_play", return_value="uploaded"), \
             patch.object(ci, "upload_play_wear", side_effect=RuntimeError("Form factors")), \
             self.assertRaisesRegex(RuntimeError, "phone app is on Google Play.*Wear OS upload failed.*Form factors"):
            ci.store_upload("android", INFO["tag"])


class Workflow(unittest.TestCase):
    def test_play_job_reads_the_variable_and_gates_only_the_upload_on_dry_run(self):
        workflow = yaml.safe_load((ROOT / ".github/workflows/release.yml").read_text())
        play = workflow["jobs"]["play"]
        self.assertEqual(play["env"]["PLAY_WEAR_TRACK"], "${{ vars.PLAY_WEAR_TRACK }}")
        runs = [step.get("run") for step in play["steps"]]
        for action in ["release-store-build", "release-store-verify", "release-store-upload"]:
            self.assertEqual(runs.count(f"python scripts/ci/frontend.py {action}"), 1)
        gated = [step for step in play["steps"] if "dry_run" in json.dumps(step)]
        self.assertEqual([step["run"] for step in gated], ["python scripts/ci/frontend.py release-store-upload"])
        # Signing the Wear bundle needs the same step secrets as the phone AAB.
        build = play["steps"][runs.index("python scripts/ci/frontend.py release-store-build")]
        self.assertEqual(set(build["env"]), {"ANDROID_KEYSTORE_PASSWORD", "ANDROID_KEY_PASSWORD", "ANDROID_KEY_ALIAS"})
        raw = (ROOT / ".github/workflows/release.yml").read_text()
        self.assertNotIn("wear:production", raw)

    def test_releasing_doc_has_the_play_console_steps(self):
        doc = (ROOT / "docs/releasing.md").read_text()
        for needle in ["PLAY_WEAR_TRACK", "wear:internal", "Form factors", "android.hardware.type.watch",
                       "1000000000", "screenshot"]:
            self.assertIn(needle, doc)


if __name__ == "__main__":
    unittest.main()


class WearGradleSigning(unittest.TestCase):
    def test_release_build_type_uses_a_signing_config_from_the_gs26_properties(self):
        gradle = (Path(__file__).resolve().parents[1] / "watch/wear/app/build.gradle.kts").read_text(encoding="utf-8")
        self.assertIn('findProperty("gs26SigningStoreFile")', gradle)
        self.assertIn('signingConfig = signingConfigs.getByName("gs26Release")', gradle)
        for key in ("StorePassword", "KeyAlias", "KeyPassword", "StoreType"):
            self.assertIn(f'findProperty("gs26Signing{key}")', gradle)
        self.assertNotIn('findProperty("gs26.signing.', gradle)
