"""Build once, release that build: main's platform CI keeps unsigned release
candidates, and a release of the same commit signs and publishes them instead
of rebuilding; without them it builds as before. Nothing here runs a build,
apksigner, jarsigner, codesign or the GitHub API: those are fixtures."""
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import tarfile
import tempfile
import unittest
import urllib.error
from unittest.mock import patch
import zipfile

import yaml

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("frontend_ci_release_reuse", ROOT / "scripts/ci/frontend.py")
ci = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ci)

REPO = "owner/repo"
COMMIT = "a" * 40
TAG = "v0.4.0b43"
MAIN_ONLY = ("github.event_name == 'push' && github.ref == 'refs/heads/main' && matrix.profile == 'release' && "
             "contains(fromJSON('[\"linux\",\"linux-arm64\",\"windows\",\"android\",\"android-armv7\",\"macos\","
             "\"macos-intel\"]'), matrix.target)")
REUSE = "needs.version.outputs.reuse == 'true'"
BUILD = "needs.version.outputs.reuse != 'true'"
SECRET = re.compile(r"secrets\.([A-Za-z0-9_]+)")


def fixture_root(version="0.4.0", build="43"):
    directory = tempfile.TemporaryDirectory()
    root = Path(directory.name)
    (root / "Cargo.toml").write_text(f'[package]\nname = "x"\nversion = "{version}"\n')
    (root / "Dioxus.toml").write_text(f'[application]\nname = "x"\nbuild = "{build}"\n')
    return directory, root


def write_package(path, signed=False):
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr("AndroidManifest.xml", b"manifest")
        archive.writestr("META-INF/versions/9/OSGI-INF/MANIFEST.MF", "not a signature\n")
        if signed:
            archive.writestr("META-INF/CERT.SF", "Signature-Version: 1.0\n")
            archive.writestr("META-INF/CERT.RSA", b"block")


def write_build(root, name):
    """What `frontend.py build` leaves for a release target."""
    dist = root / "artifacts" / name / "dist"
    dist.mkdir(parents=True)
    if name.startswith("android"):
        write_package(dist / ci.ANDROID_APK)
        write_package(dist / ci.ANDROID_AAB)
    elif name.startswith("macos"):
        app = root / "dist" / ci.MACOS_APP / "Contents"
        (app / "MacOS").mkdir(parents=True)
        (app / "MacOS" / "gs").write_bytes(b"binary")
        (app / "MacOS" / "gs").chmod(0o755)
        (app / "Info.plist").write_text("plist")
        os.symlink("MacOS/gs", app / "current")
        (dist / ci.MACOS_DMG).write_bytes(b"unsigned dmg")
    else:
        for file in ci.RELEASE_ASSETS[name]:
            (dist / file).write_bytes(file.encode())


def run(**fields):
    base = {"id": 7, "run_number": 281, "path": ci.CANDIDATE_WORKFLOW, "event": "push", "head_branch": "main",
            "head_sha": COMMIT, "status": "completed", "conclusion": "success",
            "repository": {"full_name": REPO}, "head_repository": {"full_name": REPO},
            "html_url": "https://github.com/owner/repo/actions/runs/7"}
    base.update(fields)
    return base


def artifacts(expired=(), missing=()):
    return {"artifacts": [{"name": ci.CANDIDATE_ARTIFACT.format(t), "expired": t in expired}
                          for t in ci.RELEASE_TARGETS if t not in missing]
            + [{"name": "frontend-linux-release", "expired": False}]}


class PlatformCandidates(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.raw = (ROOT / ".github/workflows/platforms.yml").read_text()
        cls.github = yaml.safe_load(cls.raw)
        cls.steps = cls.github["jobs"]["build"]["steps"]

    def test_only_main_pushes_keep_candidates_of_exactly_the_release_targets(self):
        keep = next(s for s in self.steps if s.get("run") == "python scripts/ci/frontend.py candidate")
        upload = next(s for s in self.steps if s.get("with", {}).get("name") == "candidate-${{ matrix.target }}")
        self.assertEqual(keep["if"], MAIN_ONLY)
        self.assertEqual(upload["if"], MAIN_ONLY)
        listed = json.loads(re.search(r"fromJSON\('(\[.*?\])'\)", MAIN_ONLY).group(1))
        self.assertEqual(listed, list(ci.RELEASE_TARGETS))
        self.assertEqual(sorted(ci.CANDIDATE_FILES), sorted(ci.RELEASE_TARGETS))
        self.assertEqual(ci.CANDIDATE_ARTIFACT.format("${{ matrix.target }}"), upload["with"]["name"])
        self.assertEqual(upload["with"]["path"], "candidate/${{ matrix.target }}/")
        self.assertEqual(upload["with"]["if-no-files-found"], "error")
        self.assertLess(self.steps.index(next(s for s in self.steps if s.get("run") == "python scripts/ci/frontend.py build")),
                        self.steps.index(keep))
        self.assertLess(self.steps.index(keep), self.steps.index(upload))
        # Not always(): a failed build keeps no candidate.
        self.assertNotIn("always()", keep["if"] + upload["if"])

    def test_only_candidates_are_kept_long(self):
        retention = {}
        for job in self.github["jobs"].values():
            for step in job["steps"]:
                if step.get("uses", "").startswith("actions/upload-artifact@"):
                    retention[step["with"]["name"]] = step["with"]["retention-days"]
        self.assertEqual(retention.pop("candidate-${{ matrix.target }}"), ci.CANDIDATE_RETENTION_DAYS)
        self.assertTrue(30 <= ci.CANDIDATE_RETENTION_DAYS <= 90)
        self.assertTrue(retention)
        self.assertTrue(all(days <= 7 for days in retention.values()), retention)

    def test_candidates_hold_no_production_credentials(self):
        self.assertEqual(self.github["permissions"], {"contents": "read"})
        self.assertNotIn("secrets.", self.raw)
        self.assertNotIn("environment:", self.raw)
        self.assertNotIn("pull_request_target", self.raw)
        self.assertNotIn("workflow_run", self.raw)


class ReleaseSourceWorkflow(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.workflow = yaml.safe_load((ROOT / ".github/workflows/release.yml").read_text())
        cls.jobs = cls.workflow["jobs"]

    def runs(self, job):
        return [s.get("run") for s in self.jobs[job]["steps"]]

    def test_version_job_picks_the_source_after_the_guards(self):
        version = self.jobs["version"]
        rebuild = self.workflow["on"]["workflow_dispatch"]["inputs"]["rebuild"]
        self.assertEqual((rebuild["type"], rebuild["default"], rebuild["required"]), ("boolean", False, False))
        self.assertEqual(self.workflow["permissions"], {"contents": "read", "actions": "read"})
        runs = self.runs("version")
        source = runs.index("python scripts/ci/frontend.py release-source")
        self.assertLess(runs.index("python scripts/ci/frontend.py release-guard"), source)
        self.assertLess(runs.index('python scripts/ci/frontend.py release-version --tag "$RELEASE_TAG"'), source)
        step = version["steps"][source]
        self.assertEqual(step["id"], "source")
        self.assertEqual(step["env"], {"GH_TOKEN": "${{ github.token }}",
                                       "RELEASE_COMMIT": "${{ steps.guard.outputs.commit }}",
                                       "RELEASE_REBUILD": "${{ inputs.rebuild && 'true' || 'false' }}"})
        self.assertEqual({key: version["outputs"][key] for key in ("commit", "reuse", "reuse_run")},
                         {"commit": "${{ steps.guard.outputs.commit }}", "reuse": "${{ steps.source.outputs.reuse }}",
                          "reuse_run": "${{ steps.source.outputs.reuse_run }}"})

    def test_each_platform_job_builds_or_reuses_then_verifies_and_stages_alike(self):
        for job in ["unsigned", "android", "macos"]:
            with self.subTest(job=job):
                steps = self.jobs[job]["steps"]
                runs = self.runs(job)
                build = steps[runs.index("python scripts/ci/frontend.py release-build")]
                reuse = steps[runs.index("python scripts/ci/frontend.py release-reuse")]
                self.assertEqual(build["if"], BUILD)
                self.assertEqual(reuse["if"], REUSE)
                self.assertEqual(SECRET.findall(json.dumps(build)), SECRET.findall(json.dumps(reuse)))
                for name in ["bootstrap", "refetch"]:
                    self.assertEqual(steps[runs.index(f"python scripts/ci/frontend.py {name}")]["if"], BUILD)
                for step in steps:
                    if "cache/restore" in step.get("uses", "") or step.get("uses", "").startswith("Swatinem/"):
                        self.assertEqual(step["if"], BUILD)
                download = [s for s in steps if s.get("uses", "").startswith("actions/download-artifact@")]
                self.assertEqual(len(download), 1)
                self.assertEqual(download[0]["if"], REUSE)
                self.assertEqual(download[0]["with"], {"name": "candidate-${{ matrix.target }}",
                                                       "path": "candidate/${{ matrix.target }}",
                                                       "run-id": "${{ needs.version.outputs.reuse_run }}",
                                                       "github-token": "${{ github.token }}"})
                self.assertLess(steps.index(download[0]), steps.index(reuse))
                after = [runs.index("python scripts/ci/frontend.py release-stage")]
                if job != "unsigned":
                    after.append(runs.index("python scripts/ci/frontend.py release-verify"))
                for index in after:
                    self.assertNotIn("reuse", json.dumps(steps[index]))
                    self.assertLess(steps.index(reuse), index)
                self.assertEqual(self.jobs[job]["env"]["RELEASE_COMMIT"], "${{ needs.version.outputs.commit }}")
        self.assertEqual(self.jobs["unsigned"]["runs-on"],
                         "${{ needs.version.outputs.reuse == 'true' && 'ubuntu-24.04' || matrix.runner }}")

    def test_launch_gate_is_main_s_when_reusing(self):
        self.assertIn("needs.version.outputs.reuse != 'true'", self.jobs["android-launch"]["if"])
        accepted = ("(needs.android-launch.result == 'success' || (needs.version.outputs.reuse == 'true' && "
                    "needs.android-launch.result == 'skipped'))")
        for job in ["publish", "dry-run", "play"]:
            self.assertIn(accepted, self.jobs[job]["if"], job)
        self.assertIn("!cancelled()", self.jobs["play"]["if"])

    def test_play_signs_main_s_phone_aab_and_testflight_always_builds(self):
        steps = self.jobs["play"]["steps"]
        runs = self.runs("play")
        build = steps[runs.index("python scripts/ci/frontend.py release-store-build")]
        reuse = steps[runs.index("python scripts/ci/frontend.py release-store-reuse")]
        self.assertTrue(build["if"].endswith(BUILD))
        self.assertTrue(reuse["if"].endswith(REUSE))
        self.assertEqual(set(SECRET.findall(json.dumps(reuse))),
                         {"ANDROID_KEYSTORE_PASSWORD", "ANDROID_KEY_PASSWORD", "ANDROID_KEY_ALIAS"})
        download = next(s for s in steps if s.get("uses", "").startswith("actions/download-artifact@"))
        self.assertEqual(download["with"]["name"], ci.CANDIDATE_ARTIFACT.format("android"))
        self.assertEqual(download["with"]["path"], "candidate/android")
        self.assertTrue(download["if"].endswith(REUSE))
        for name in ["release-store-verify", "release-store-upload"]:
            self.assertNotIn("reuse", json.dumps(steps[runs.index(f"python scripts/ci/frontend.py {name}")]))
        wear_cache = next(s for s in steps if s.get("name") == "Cached Wear OS Gradle downloads")
        self.assertNotIn("reuse", wear_cache["if"])
        self.assertNotIn("reuse", json.dumps(self.jobs["testflight"]))
        self.assertNotIn("candidate", json.dumps(self.jobs["testflight"]))

    def test_candidates_come_only_from_the_run_the_version_job_named(self):
        for name, job in self.jobs.items():
            for step in job["steps"]:
                if not step.get("uses", "").startswith("actions/download-artifact@"):
                    continue
                if step["with"].get("pattern") == "release-*":
                    self.assertIn(name, {"publish", "dry-run"})
                    self.assertNotIn("run-id", step["with"])
                    continue
                self.assertEqual(step["with"]["run-id"], "${{ needs.version.outputs.reuse_run }}", name)
                self.assertTrue(step["with"]["name"].startswith("candidate-"), name)


class CandidateStaging(unittest.TestCase):
    def stage(self, name):
        directory, root = fixture_root()
        write_build(root, name)
        with patch.object(ci, "ROOT", root), patch.object(ci, "git_capture", return_value=COMMIT), \
                contextlib.redirect_stdout(io.StringIO()):
            manifest = ci.stage_candidate(name)
        return directory, root, manifest

    def test_each_target_keeps_exactly_its_release_files_and_a_manifest(self):
        for name in ci.RELEASE_TARGETS:
            with self.subTest(target=name):
                directory, root, manifest = self.stage(name)
                with directory:
                    out = root / "candidate" / name
                    self.assertEqual(sorted(p.name for p in out.iterdir()),
                                     sorted([*ci.CANDIDATE_FILES[name], ci.CANDIDATE_MANIFEST]))
                    saved = json.loads((out / ci.CANDIDATE_MANIFEST).read_text())
                    self.assertEqual(saved, manifest)
                    self.assertEqual((saved["target"], saved["version"], saved["build"], saved["commit"]),
                                     (name, "0.4.0", "43", COMMIT))
                    for file, entry in saved["files"].items():
                        self.assertEqual(entry["sha256"], ci.file_sha256(out / file))

    def test_unsigned_candidates_are_what_release_stage_publishes(self):
        for name in ["linux", "linux-arm64", "windows"]:
            self.assertEqual(ci.CANDIDATE_FILES[name], tuple(ci.RELEASE_ASSETS[name]))
        self.assertEqual(ci.CANDIDATE_FILES["android"], ("SEDS GS.apk", "SEDS GS.aab"))
        self.assertEqual(ci.STORE_OUTPUTS["android"].name, ci.ANDROID_AAB)

    def test_mac_app_round_trips_with_its_symlinks(self):
        directory, root, _ = self.stage("macos")
        with directory:
            dist = root / "restored"
            app = ci.extract_macos_app(root / "candidate/macos" / ci.MACOS_APP_ARCHIVE, dist)
            self.assertEqual(app, dist / ci.MACOS_APP)
            self.assertTrue((app / "Contents/current").is_symlink())
            self.assertEqual(os.readlink(app / "Contents/current"), "MacOS/gs")
            self.assertTrue(os.access(app / "Contents/MacOS/gs", os.X_OK))
            with tarfile.open(root / "candidate/macos" / ci.MACOS_APP_ARCHIVE) as tar:
                self.assertEqual({(m.uid, m.uname) for m in tar.getmembers()}, {(0, "")})
            with self.assertRaises(RuntimeError):
                ci.extract_macos_app(root / "candidate/macos" / ci.MACOS_APP_ARCHIVE, dist)

    def test_mac_archive_outside_the_bundle_is_refused(self):
        with tempfile.TemporaryDirectory() as temp:
            temp = Path(temp)
            for member in ["../evil", "other.app/x", "/abs"]:
                archive = temp / "bad.tar"
                archive.unlink(missing_ok=True)
                with tarfile.open(archive, "w") as tar:
                    info = tarfile.TarInfo(ci.MACOS_APP)
                    info.type = tarfile.DIRTYPE
                    tar.addfile(info)
                    data = tarfile.TarInfo(member)
                    tar.addfile(data, io.BytesIO(b""))
                with self.subTest(member=member), self.assertRaises(RuntimeError):
                    ci.extract_macos_app(archive, temp / "dist")
                self.assertFalse((temp / "evil").exists())

    def test_signed_android_packages_are_not_kept(self):
        directory, root = fixture_root()
        with directory, patch.object(ci, "ROOT", root), patch.object(ci, "git_capture", return_value=COMMIT):
            write_build(root, "android")
            write_package(root / "artifacts/android/dist" / ci.ANDROID_AAB, signed=True)
            with self.assertRaisesRegex(RuntimeError, "JAR signature"):
                ci.stage_candidate("android")

    def test_missing_output_or_stale_directory_fails(self):
        directory, root = fixture_root()
        with directory, patch.object(ci, "ROOT", root), patch.object(ci, "git_capture", return_value=COMMIT):
            (root / "artifacts/linux/dist").mkdir(parents=True)
            with self.assertRaisesRegex(RuntimeError, "missing"):
                ci.stage_candidate("linux")
            with self.assertRaisesRegex(RuntimeError, "stale"):
                ci.stage_candidate("linux")
            with self.assertRaises(RuntimeError):
                ci.stage_candidate("ios")


class FindingMainsRun(unittest.TestCase):
    def api(self, runs, listing=None):
        calls = []

        def fake(path):
            calls.append(path)
            if "/actions/workflows/" in path:
                return {"workflow_runs": runs}
            return listing if listing is not None else artifacts()
        return fake, calls

    def test_newest_successful_main_push_run_of_the_commit_with_every_candidate(self):
        fake, calls = self.api([run(id=5, run_number=279), run(id=7, run_number=281)])
        with patch.object(ci, "github_api", fake):
            found, reason = ci.find_candidate_run(REPO, COMMIT)
        self.assertEqual((found["id"], reason), (7, None))
        query = calls[0]
        self.assertTrue(query.startswith(f"/repos/{REPO}/actions/workflows/platforms.yml/runs?"))
        for part in ["branch=main", "event=push", f"head_sha={COMMIT}"]:
            self.assertIn(part, query)
        self.assertEqual(calls[1], f"/repos/{REPO}/actions/runs/7/artifacts?per_page=100")

    def test_runs_that_did_not_build_this_commit_on_main_are_ignored(self):
        bad = [run(path=".github/workflows/other.yml"), run(event="workflow_dispatch"), run(head_branch="dev"),
               run(head_sha="b" * 40), run(head_repository={"full_name": "fork/repo"}),
               run(conclusion="failure"), run(status="in_progress", conclusion=None)]
        for candidate in bad:
            fake, calls = self.api([candidate])
            with self.subTest(run=candidate), patch.object(ci, "github_api", fake):
                found, reason = ci.find_candidate_run(REPO, COMMIT)
                self.assertIsNone(found)
                self.assertTrue(reason)
                self.assertEqual(len(calls), 1, "no artifact listing for an unusable run")

    def test_expired_or_missing_candidates_fall_back(self):
        for listing in [artifacts(expired=("macos",)), artifacts(missing=("android-armv7",))]:
            fake, _ = self.api([run()], listing)
            with patch.object(ci, "github_api", fake):
                found, reason = ci.find_candidate_run(REPO, COMMIT)
            self.assertIsNone(found)
            self.assertIn("candidate-", reason)
        fake, _ = self.api([])
        with patch.object(ci, "github_api", fake):
            self.assertIsNone(ci.find_candidate_run(REPO, COMMIT)[0])

    def outputs(self, env, fake=None, error=None):
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / "out"
            environ = {"GITHUB_REPOSITORY": REPO, "GITHUB_OUTPUT": str(output), "GITHUB_STEP_SUMMARY": str(Path(temp) / "s"),
                       **env}

            def failing(path):
                raise error
            with patch.dict(os.environ, environ, clear=False), \
                    patch.object(ci, "github_api", failing if error else fake), \
                    contextlib.redirect_stdout(io.StringIO()):
                result = ci.release_source(COMMIT)
            written = dict(line.split("=", 1) for line in output.read_text().splitlines())
            summary = (Path(temp) / "s").read_text()
        self.assertEqual(result, written)
        return written, summary

    def test_source_reuses_main_s_run(self):
        fake, _ = self.api([run()])
        written, summary = self.outputs({"RELEASE_REBUILD": "false"}, fake)
        self.assertEqual(written, {"reuse": "true", "reuse_run": "7"})
        self.assertIn("main's CI build", summary)

    def test_source_builds_on_rebuild_api_failure_or_no_run(self):
        fake, calls = self.api([run()])
        written, summary = self.outputs({"RELEASE_REBUILD": "true"}, fake)
        self.assertEqual(written, {"reuse": "false", "reuse_run": ""})
        self.assertEqual(calls, [])
        self.assertIn("rebuild", summary)
        forbidden = urllib.error.HTTPError("u", 403, "Forbidden", None, io.BytesIO(b""))
        self.addCleanup(forbidden.close)
        for error in [forbidden, urllib.error.URLError("down"), ValueError("bad json")]:
            written, summary = self.outputs({"RELEASE_REBUILD": "false"}, error=error)
            self.assertEqual(written, {"reuse": "false", "reuse_run": ""})
            self.assertIn("built in this run", summary)
        fake, _ = self.api([])
        self.assertEqual(self.outputs({}, fake)[0]["reuse"], "false")


class UsingACandidate(unittest.TestCase):
    def candidate(self, name, version="0.4.0", build="43"):
        directory, root = fixture_root(version, build)
        write_build(root, name)
        with patch.object(ci, "ROOT", root), patch.object(ci, "git_capture", return_value=COMMIT), \
                contextlib.redirect_stdout(io.StringIO()):
            ci.stage_candidate(name)
        # A fresh release checkout: only the downloaded candidate.
        for path in ["artifacts", "dist"]:
            if (root / path).exists():
                import shutil
                shutil.rmtree(root / path)
        return directory, root

    def env(self, **extra):
        return patch.dict(os.environ, {"RELEASE_COMMIT": COMMIT, "GITHUB_STEP_SUMMARY": "", **extra})

    def test_unsigned_targets_land_where_release_stage_reads_them(self):
        directory, root = self.candidate("linux")
        with directory, patch.object(ci, "ROOT", root), self.env(), contextlib.redirect_stdout(io.StringIO()):
            ci.release_reuse("linux", TAG)
            ci.release_stage("linux")
            self.assertEqual(sorted(p.name for p in (root / "release-assets/linux").iterdir()),
                             sorted(ci.RELEASE_ASSETS["linux"].values()))

    def test_wrong_commit_version_or_tampered_file_is_refused(self):
        directory, root = self.candidate("windows")
        with directory, patch.object(ci, "ROOT", root), contextlib.redirect_stdout(io.StringIO()):
            with self.env(RELEASE_COMMIT="b" * 40), self.assertRaisesRegex(RuntimeError, "needs"):
                ci.load_candidate("windows", TAG)
            with self.env(), self.assertRaises(RuntimeError):
                ci.load_candidate("windows", "v0.4.0b44")
            # Another target's manifest.
            (root / "candidate/linux").mkdir()
            (root / "candidate/linux" / ci.CANDIDATE_MANIFEST).write_text(
                (root / "candidate/windows" / ci.CANDIDATE_MANIFEST).read_text())
            with self.env(), self.assertRaisesRegex(RuntimeError, "needs"):
                ci.load_candidate("linux", TAG)
            installer = root / "candidate/windows" / "UBSEDS GroundStation Installer.exe"
            installer.write_bytes(b"changed")
            with self.env(), self.assertRaisesRegex(RuntimeError, "does not match"):
                ci.load_candidate("windows", TAG)
            installer.unlink()
            with self.env(), self.assertRaisesRegex(RuntimeError, "holds"):
                ci.load_candidate("windows", TAG)

    def test_android_apk_is_re_signed_with_the_upload_key_passwords_by_reference(self):
        directory, root = self.candidate("android-armv7")
        signing = {"ANDROID_KEYSTORE_PATH": "/runner/temp/seds-release-signing/upload.jks",
                   "ANDROID_KEYSTORE_PASSWORD": "store-secret", "ANDROID_KEY_PASSWORD": "key-secret",
                   "ANDROID_KEY_ALIAS": "upload"}
        calls = []

        def fake_checked(argv, env, label, **options):
            calls.append((argv, env, label, options))
            Path(argv[argv.index("--out") + 1]).write_bytes(b"signed")
        with directory, patch.object(ci, "ROOT", root), self.env(), \
                patch.object(ci, "release_env", return_value=dict(signing)), \
                patch.object(ci, "find_apksigner", return_value="/sdk/build-tools/36.0.0/apksigner"), \
                patch.object(ci, "checked", fake_checked), contextlib.redirect_stdout(io.StringIO()):
            ci.release_reuse("android-armv7", TAG)
            self.assertEqual((root / "artifacts/android-armv7/dist" / ci.ANDROID_APK).read_bytes(), b"signed")
        (argv, env, label, options), = calls
        self.assertEqual(argv[:2], ["/sdk/build-tools/36.0.0/apksigner", "sign"])
        self.assertIn("env:GS_ANDROID_STORE_PASSWORD", argv)
        self.assertIn("env:GS_ANDROID_KEY_PASSWORD", argv)
        self.assertNotIn("store-secret", json.dumps(argv))
        self.assertNotIn("key-secret", json.dumps(argv))
        self.assertEqual((env["GS_ANDROID_STORE_PASSWORD"], env["GS_ANDROID_KEY_PASSWORD"]), ("store-secret", "key-secret"))
        self.assertEqual(argv[-1], str(root / "candidate/android-armv7" / ci.ANDROID_APK))

    def test_a_package_with_jar_signature_files_is_never_re_signed(self):
        with tempfile.TemporaryDirectory() as temp:
            apk = Path(temp) / "x.apk"
            write_package(apk, signed=True)
            with patch.object(ci, "checked") as checked, self.assertRaisesRegex(RuntimeError, "rebuild"):
                ci.resign_android_apk(apk, Path(temp) / "out.apk", {"ANDROID_KEYSTORE_PATH": "k",
                                                                    "ANDROID_KEYSTORE_PASSWORD": "p"}, "l")
            checked.assert_not_called()
            with patch.object(ci, "checked") as checked, self.assertRaisesRegex(RuntimeError, "rebuild"):
                ci.sign_android_aab(apk, Path(temp) / "out.aab", {"ANDROID_KEYSTORE_PATH": "k",
                                                                  "ANDROID_KEYSTORE_PASSWORD": "p"}, "l")
            checked.assert_not_called()

    def test_mac_app_is_signed_and_notarized_by_build_py_then_staged(self):
        directory, root = self.candidate("macos")
        calls = []

        def fake_checked(argv, env, label, **options):
            calls.append(argv[1:])
            self.assertTrue((root / "dist" / ci.MACOS_APP / "Contents/current").is_symlink())
            (root / "dist" / ci.MACOS_DMG).write_bytes(b"notarized")
        with directory, patch.object(ci, "ROOT", root), self.env(), \
                patch.object(ci, "validate_host"), patch.object(ci, "release_env", return_value={}), \
                patch.object(ci, "checked", fake_checked), contextlib.redirect_stdout(io.StringIO()):
            ci.release_reuse("macos", TAG)
            self.assertEqual((root / "artifacts/macos/dist" / ci.MACOS_DMG).read_bytes(), b"notarized")
        self.assertEqual(calls, [["build.py", "macos_sign", "existing"], ["build.py", "macos_notarize", "existing"]])

    def test_play_signs_main_s_aab_with_jarsigner_and_builds_the_wear_bundle(self):
        directory, root = self.candidate("android")
        signing = {"ANDROID_KEYSTORE_PATH": "/runner/temp/seds-release-signing/upload.jks",
                   "ANDROID_KEYSTORE_PASSWORD": "store-secret", "ANDROID_KEY_ALIAS": "upload"}
        calls = []

        def fake_checked(argv, env, label, **options):
            calls.append((argv, env, options))
            Path(argv[argv.index("-signedjar") + 1]).write_bytes(b"signed")
        with directory, patch.object(ci, "ROOT", root), self.env(), \
                patch.object(ci, "release_env", return_value=dict(signing)), \
                patch.object(ci, "install_bundletool") as bundletool, \
                patch.object(ci, "store_build_wear") as wear, \
                patch.object(ci, "checked", fake_checked), contextlib.redirect_stdout(io.StringIO()):
            ci.release_store_reuse("android", TAG)
            self.assertEqual((root / ci.STORE_OUTPUTS["android"]).read_bytes(), b"signed")
        bundletool.assert_called_once()
        wear.assert_called_once()
        (argv, env, options), = calls
        self.assertEqual(argv[0], "jarsigner")
        self.assertEqual(options, {"android_store_signing": True})
        self.assertEqual(argv[argv.index("-storetype") + 1], "JKS")
        self.assertEqual(argv[-2:], [str(root / "candidate/android" / ci.ANDROID_AAB), "upload"])
        self.assertNotIn("store-secret", json.dumps(argv))
        self.assertEqual(env["GS_ANDROID_KEY_PASSWORD"], "store-secret", "key password defaults to the store's")
        with self.assertRaises(RuntimeError):
            ci.release_store_reuse("ios", TAG)


if __name__ == "__main__":
    unittest.main()
