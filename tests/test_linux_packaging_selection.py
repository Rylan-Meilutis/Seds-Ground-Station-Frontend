"""linux=LIST / GS26_LINUX_PACKAGES: parsing and which packaging steps run (stubbed packagers)."""
import importlib.util
import io
import os
from pathlib import Path
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from scripts import linux_packages  # noqa: E402


def load(name, relative):
    spec = importlib.util.spec_from_file_location(name, ROOT / relative)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


builder = load("linux_packaging_builder", "build.py")
targets = load("linux_packaging_targets", "scripts/build_targets.py")


class ParseTests(unittest.TestCase):
    def test_list_is_canonical_order_deduplicated_and_strict(self):
        selection = linux_packages.parse(" Flatpak,deb , appimage,deb ")
        self.assertEqual(selection.steps, ("appimage", "deb", "flatpak"))
        self.assertTrue(selection.strict)

    def test_all_is_every_step_and_lenient(self):
        selection = linux_packages.parse("all")
        self.assertEqual(selection.steps, ("appimage", "deb", "rpm", "arch", "flatpak"))
        self.assertFalse(selection.strict)

    def test_none_is_no_steps(self):
        self.assertEqual(linux_packages.parse("none").steps, ())

    def test_pi_list_without_flatpak(self):
        self.assertEqual(linux_packages.parse("appimage,deb,rpm,arch").steps, ("appimage", "deb", "rpm", "arch"))

    def test_unknown_name_lists_valid_steps(self):
        with self.assertRaises(ValueError) as caught:
            linux_packages.parse("deb,snap")
        message = str(caught.exception)
        self.assertIn("snap", message)
        for step in ("appimage", "deb", "rpm", "arch", "flatpak", "all", "none"):
            self.assertIn(step, message)

    def test_empty_and_mixed_keywords_are_refused(self):
        for value in ("", " , ", "all,deb", "none,rpm", "all,none"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                linux_packages.parse(value)

    def test_argument_wins_over_environment(self):
        environ = {linux_packages.ENV: "flatpak"}
        self.assertEqual(linux_packages.resolve("deb", environ).steps, ("deb",))
        self.assertEqual(linux_packages.resolve("deb", environ).source, "linux=")

    def test_environment_used_without_argument(self):
        selection = linux_packages.resolve(None, {linux_packages.ENV: "rpm,arch"})
        self.assertEqual(selection.steps, ("rpm", "arch"))
        self.assertEqual(selection.source, linux_packages.ENV)

    def test_default_without_either_is_every_step(self):
        for environ in ({}, {linux_packages.ENV: "  "}):
            self.assertEqual(linux_packages.resolve(None, environ), linux_packages.DEFAULT)

    def test_bad_environment_value_names_the_variable(self):
        with self.assertRaisesRegex(ValueError, linux_packages.ENV):
            linux_packages.resolve(None, {linux_packages.ENV: "dmg"})


class StepSelectionTests(unittest.TestCase):
    def run_bundle(self, selection, available=None):
        """Run package_linux_bundle with stubbed packagers; return (calls, built)."""
        calls = []

        def stub(step):
            def packager(frontend_dir, rust_target, debug_mode, required=False):
                calls.append((step, required))
                if available is not None and step not in available:
                    return builder._linux_tool_missing(f"{step} tool not found", required)
                return True
            return packager

        stubs = {name: stub(step) for step, name in builder.LINUX_PACKAGERS.items()}
        with tempfile.TemporaryDirectory() as directory, \
                patch.multiple(builder, **stubs), \
                patch.object(builder, "dist_dir", return_value=Path(directory)), \
                patch.object(builder, "_find_linux_app_binary", return_value=Path("/build/ubseds-groundstation")), \
                redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            built = builder.package_linux_bundle(Path(directory), None, False, selection)
        return calls, built

    def test_default_runs_every_step_in_order_without_requiring_tools(self):
        calls, built = self.run_bundle(linux_packages.DEFAULT)
        self.assertEqual(calls, [(step, False) for step in linux_packages.STEPS])
        self.assertEqual(built, list(linux_packages.STEPS))

    def test_pi_selection_skips_flatpak(self):
        calls, built = self.run_bundle(linux_packages.parse("appimage,deb,rpm,arch"))
        self.assertEqual([step for step, _ in calls], ["appimage", "deb", "rpm", "arch"])
        self.assertTrue(all(required for _, required in calls))
        self.assertNotIn("flatpak", built)

    def test_deb_and_rpm_are_separate_steps(self):
        calls, _ = self.run_bundle(linux_packages.parse("rpm"))
        self.assertEqual(calls, [("rpm", True)])
        calls, _ = self.run_bundle(linux_packages.parse("deb"))
        self.assertEqual(calls, [("deb", True)])

    def test_none_runs_no_packager(self):
        calls, built = self.run_bundle(linux_packages.parse("none"))
        self.assertEqual(calls, [])
        self.assertEqual(built, [])

    def test_missing_tool_is_skipped_by_default_but_fails_when_named(self):
        calls, built = self.run_bundle(linux_packages.DEFAULT, available={"appimage", "deb", "rpm", "arch"})
        self.assertEqual(built, ["appimage", "deb", "rpm", "arch"])
        with self.assertRaisesRegex(RuntimeError, "flatpak tool not found"):
            self.run_bundle(linux_packages.parse("deb,flatpak"), available={"deb"})

    def test_stale_packages_from_an_earlier_run_are_removed(self):
        with tempfile.TemporaryDirectory() as directory:
            dist = Path(directory)
            stale = [dist / f"{builder.APP_NAME}_x86_64.flatpak", dist / f"{builder.APP_NAME}_amd64.deb",
                     dist / f"{builder.APP_NAME}_x86_64.AppImage", dist / f"{builder.APP_NAME}_x86_64.pkg.tar.zst"]
            for path in stale:
                path.write_bytes(b"older build")
            keep = dist / "public"
            keep.mkdir()

            def fresh_deb(frontend_dir, rust_target, debug_mode, required=False):
                (dist / f"{builder.APP_NAME}_amd64.deb").write_bytes(b"this build")
                return True

            with patch.object(builder, "dist_dir", return_value=dist), \
                    patch.object(builder, "build_manual_deb_package", side_effect=fresh_deb), \
                    redirect_stdout(io.StringIO()):
                builder.package_linux_bundle(dist, None, False, linux_packages.parse("deb"))
            self.assertEqual(sorted(p.name for p in dist.iterdir()), sorted([f"{builder.APP_NAME}_amd64.deb", "public"]))
            self.assertEqual((dist / f"{builder.APP_NAME}_amd64.deb").read_bytes(), b"this build")

    def test_build_frontend_refuses_a_bad_list_before_building(self):
        with patch.object(builder, "_ensure_bundle_icon_compat") as started, redirect_stdout(io.StringIO()):
            with self.assertRaisesRegex(ValueError, "unknown Linux packaging"):
                builder.build_frontend(ROOT, platform_name="linux", linux_packaging="deb,msi")
            with patch.dict(os.environ, {linux_packages.ENV: "msi"}), \
                    self.assertRaisesRegex(ValueError, linux_packages.ENV):
                builder.build_frontend(ROOT, platform_name="linux")
        started.assert_not_called()


class CommandLineTests(unittest.TestCase):
    def main(self, *argv, environ=None):
        err = io.StringIO()
        with patch.object(sys, "argv", ["build.py", *argv]), patch.dict(os.environ, environ or {}), \
                patch.object(builder, "build_frontend") as build, \
                patch.object(builder, "_configure_log_file"), \
                redirect_stdout(io.StringIO()), redirect_stderr(err):
            try:
                builder.main()
                code = 0
            except SystemExit as exit_:
                code = exit_.code
        return code, build, err.getvalue()

    def test_linux_argument_reaches_build_frontend(self):
        code, build, _ = self.main("linux", "linux=appimage,deb,rpm,arch", environ={linux_packages.ENV: "none"})
        self.assertEqual(code, 0)
        self.assertEqual(build.call_args.kwargs["linux_packaging"].steps, ("appimage", "deb", "rpm", "arch"))

    def test_environment_reaches_build_frontend(self):
        code, build, _ = self.main("linux", environ={linux_packages.ENV: "deb"})
        self.assertEqual(code, 0)
        self.assertEqual(build.call_args.kwargs["linux_packaging"].steps, ("deb",))

    def test_unknown_step_is_an_error_listing_valid_names(self):
        code, build, err = self.main("linux", "linux=deb,snap")
        self.assertEqual(code, 1)
        build.assert_not_called()
        self.assertIn("valid: appimage, deb, rpm, arch, flatpak", err)

    def test_linux_argument_needs_the_linux_build(self):
        code, build, err = self.main("web", "linux=deb")
        self.assertEqual(code, 1)
        build.assert_not_called()
        self.assertIn("applies only to the linux build", err)

    def test_existing_cannot_stand_in_for_requested_packages(self):
        code, build, err = self.main("linux", "existing", "linux=deb")
        self.assertEqual(code, 1)
        self.assertIn("existing does not run Linux packaging", err)


class TargetTests(unittest.TestCase):
    def test_target_linux_option_is_validated(self):
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            targets.parse_args(["--target", "linux", "--linux", "deb,snap"])
        self.assertEqual(targets.parse_args(["--target", "linux", "--linux", "deb"]).linux, "deb")

    def test_docker_forwards_argument_or_environment(self):
        args = targets.parse_args(["--docker", "--target", "linux-arm64", "--linux", "appimage,deb"])
        run = targets.docker_commands(Path("/tmp/ui"), "linux-arm64", args)[-1]
        self.assertEqual(run[-2:], ["--linux", "appimage,deb"])
        args = targets.parse_args(["--docker", "--target", "linux-arm64"])
        with patch.dict(os.environ, {linux_packages.ENV: "none"}):
            run = targets.docker_commands(Path("/tmp/ui"), "linux-arm64", args)[-1]
        self.assertIn(f"{linux_packages.ENV}=none", run[:run.index("--user")])
        with patch.dict(os.environ, {linux_packages.ENV: "deb"}):
            web = targets.docker_commands(Path("/tmp/ui"), "web", targets.parse_args(["--docker", "--target", "web"]))[-1]
        self.assertFalse(any(linux_packages.ENV in part for part in web))

    def test_native_target_passes_selection_to_build_frontend(self):
        calls = []
        with patch.object(targets.subprocess, "run"), patch.dict(os.environ, {linux_packages.ENV: "rpm"}), \
                patch.object(targets, "native_requirement", return_value=None), redirect_stdout(io.StringIO()):
            targets.handle_target_args(["--target", "linux", "--linux", "deb"], ROOT,
                                       lambda *a, **k: calls.append(k), None)
        self.assertEqual(calls[0]["linux_packaging"].steps, ("deb",))

    def test_linux_option_refused_for_other_targets(self):
        with redirect_stdout(io.StringIO()), self.assertRaisesRegex(SystemExit, "--linux applies only"):
            targets.handle_target_args(["--target", "web", "--linux", "deb"], ROOT, lambda *a, **k: None, None)


if __name__ == "__main__":
    unittest.main()
