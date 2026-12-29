import hashlib
import importlib.util
import os
import re
import stat
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

_SPEC = importlib.util.spec_from_file_location("frontend_build_dx", Path(__file__).parents[1] / "build.py")
build = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(build)


def _fake_dx(directory: Path, version_line: str) -> Path:
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / "dx"
    path.write_text(f"#!/bin/sh\necho '{version_line}'\n")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    return path


@unittest.skipIf(os.name == "nt", "fake dx scripts are POSIX shell")
class FindDxTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        build._DX_CACHE.clear()
        self.addCleanup(build._DX_CACHE.clear)
        env = {k: v for k, v in os.environ.items() if k not in ("DX", "DIOXUS_CLI")}
        env["HOME"] = str(self.root / "home")
        patcher = patch.dict(os.environ, env, clear=True)
        patcher.start()
        self.addCleanup(patcher.stop)
        # Keep the system install places (/usr/local/bin/dx etc.) out of the test.
        orig = build._dx_candidates
        prefix = str(self.root)
        p2 = patch.object(build, "_dx_candidates",
                          lambda pv: [c for c in orig(pv) if str(c).startswith(prefix)])
        p2.start()
        self.addCleanup(p2.stop)

    def test_skips_a_deno_dx_earlier_on_path_and_picks_dioxus(self):
        deno = _fake_dx(self.root / "brew", "dx 2.9.10 (deno package runner)")
        dioxus = _fake_dx(self.root / "cargo", "dioxus 0.7.10 (abc1234)")
        path_value = os.pathsep.join([str(deno.parent), str(dioxus.parent)])
        self.assertEqual(build._find_dx(path_value), dioxus)

    def test_only_a_non_dioxus_dx_gives_a_clear_error(self):
        deno = _fake_dx(self.root / "brew", "deno 2.9.10")
        with self.assertRaises(build.NotDioxusCliError) as ctx:
            build._find_dx(str(deno.parent))
        message = str(ctx.exception)
        self.assertIn(str(deno), message)
        self.assertIn("deno 2.9.10", message)
        self.assertIn("cargo install dioxus-cli", message)

    def test_cargo_bin_dx_is_found_when_path_has_only_deno(self):
        deno = _fake_dx(self.root / "brew", "deno 2.9.10")
        dioxus = _fake_dx(self.root / "home" / ".cargo" / "bin", "dioxus 0.7.10")
        self.assertEqual(build._find_dx(str(deno.parent)), dioxus)

    def test_no_dx_at_all_returns_none(self):
        self.assertIsNone(build._find_dx(str(self.root / "empty")))

    def test_env_override_wins_and_is_checked(self):
        dioxus = _fake_dx(self.root / "custom", "dioxus 0.7.10")
        deno = _fake_dx(self.root / "brew", "deno 2.9.10")
        with patch.dict(os.environ, {"DX": str(dioxus)}):
            self.assertEqual(build._find_dx(str(deno.parent)), dioxus)
        build._DX_CACHE.clear()
        with patch.dict(os.environ, {"DX": str(deno)}):
            with self.assertRaises(build.NotDioxusCliError):
                build._find_dx("")

    def test_installed_version_ignores_a_non_dioxus_dx(self):
        deno = _fake_dx(self.root / "brew", "deno 2.9.10")
        self.assertIsNone(build._installed_dx_version(self.root, {"PATH": str(deno.parent)}))


class FailureHintTests(unittest.TestCase):
    def test_wrong_binary_hint_for_unable_to_choose_binary(self):
        hints = build._contextual_failure_hints(
            "dx bundle --platform macos", "error: Unable to choose binary for bundle\nAvailable bins: (empty)")
        self.assertTrue(any("wrong `dx`" in h for h in hints))
        self.assertFalse(any("Gradle" in h for h in hints))


class DioxusCliPinTests(unittest.TestCase):
    ROOT = Path(__file__).parents[1]

    def test_one_cli_pin_everywhere(self):
        pin = build._pinned_dioxus_cli_version()
        self.assertEqual(pin, "0.7.12")
        self.assertEqual(build._dioxus_cli_install_command(), "cargo install dioxus-cli --version 0.7.12")
        self.assertIn(f"ARG DIOXUS_VERSION={pin}\n", (self.ROOT / "Dockerfile.builder").read_text())
        readme = (self.ROOT / "README.md").read_text()
        self.assertEqual(re.findall(r"cargo install dioxus-cli --version (\S+)", readme), [pin])
        # The library crates stay on 0.7.10; only the CLI moved.
        self.assertEqual(build._workspace_dioxus_versions(self.ROOT), ["0.7.10"])
        self.assertTrue(build._dx_patch_ahead_but_compatible(pin, ["0.7.10"]))


class DxVersionNoticeFilterTests(unittest.TestCase):
    # Verbatim stdout of a real `dx build --platform web` (dx 0.7.12, dioxus
    # 0.7.10, piped); dioxus-cli 0.7.12 src/workspace.rs logs it as one ERROR event.
    NOTICE = ("  1.19s ERROR \U0001F6ABdx and dioxus versions are incompatible!\n"
              "                  \u2022 dx version: 0.7.12\n"
              "                  \u2022 dioxus versions: [0.7.10]\n")
    AFTER = "  2.97s  INFO Compiled [  1/271]: unicode_ident\n"

    def feed(self, line_filter, text):
        return "".join(out for line in text.splitlines(keepends=True) for out in line_filter(line))

    def test_real_dx_0712_notice_becomes_one_info_line(self):
        before = "  0.01s  INFO Building project...\n"
        out = self.feed(build._dx_version_line_filter("0.7.12", ["0.7.10"]), before + self.NOTICE + self.AFTER)
        self.assertNotIn("incompatible", out)
        self.assertNotIn("ERROR", out)
        self.assertEqual(out, before + "Info: allowing Dioxus patch-version skew (dx 0.7.12, workspace dioxus 0.7.10) "
                         "because they share the same major/minor release line.\n" + self.AFTER)

    def test_versions_come_from_the_notice_when_detection_failed(self):
        # `dx --version` failed and the lock was unreadable: dx's own lines decide.
        out = self.feed(build._dx_version_line_filter(None, []), self.NOTICE + self.AFTER)
        self.assertNotIn("incompatible", out)
        self.assertTrue(out.startswith("Info: allowing Dioxus patch-version skew (dx 0.7.12, workspace dioxus 0.7.10)"))

    def test_a_real_skew_passes_through_unchanged(self):
        for cli, libs in [("0.7.9", "0.7.10"), ("0.8.0", "0.7.10"), ("0.7.12", "0.7.10, 0.8.0-alpha.4")]:
            with self.subTest(cli=cli, libs=libs):
                notice = self.NOTICE.replace("dx version: 0.7.12", f"dx version: {cli}").replace("[0.7.10]", f"[{libs}]")
                out = self.feed(build._dx_version_line_filter("0.7.12", ["0.7.10"]), notice + self.AFTER)
                self.assertEqual(out, notice + self.AFTER)

    def test_only_the_notice_lines_are_dropped(self):
        # A notice cut short is decided on what it showed; the next line is kept.
        header = self.NOTICE.splitlines(keepends=True)[0]
        out = self.feed(build._dx_version_line_filter("0.7.12", ["0.7.10"]), header + self.AFTER + self.AFTER)
        self.assertTrue(out.startswith("Info: allowing Dioxus patch-version skew"))
        self.assertTrue(out.endswith(self.AFTER + self.AFTER))
        # Each dx run in one build (retries) prints it again; one Info line is enough.
        out = self.feed(build._dx_version_line_filter("0.7.12", ["0.7.10"]), self.NOTICE * 2 + self.AFTER)
        self.assertEqual(out.count("Info:"), 1)
        self.assertTrue(out.endswith(self.AFTER))

    def test_every_dx_bundle_run_streams_through_the_filter(self):
        # A filter for every skew (never None), and no dx run outside run_filtered when one is set.
        self.assertIsNotNone(build._dx_version_line_filter("0.7.10", ["0.7.10"]))
        self.assertIsNotNone(build._dx_version_line_filter(None, []))
        source = (Path(__file__).parents[1] / "build.py").read_text()
        body = source[source.index('            cmd = [str(dx_path), "bundle"]'):source.index("        if platform_name in {None, \"web\"}:")]
        runs = re.findall(r"^\s*(run(?:_filtered)?)\(cmd\b.*$", body, flags=re.MULTILINE)
        filtered = re.findall(r"run_filtered\(cmd, cwd=frontend_dir, env=env, line_filter=dx_line_filter\)", body)
        self.assertEqual(len(filtered), 3)  # first run, Gradle-reset retry, wasm-bindgen retry
        self.assertEqual(runs.count("run_filtered"), 3)
        # Plain run() remains only behind `dx_line_filter is None` (unit-test patches).
        self.assertEqual(body.count("dx_line_filter is not None"), 3)


class DxOutputRootTests(unittest.TestCase):
    def test_target_inside_the_workspace_keeps_target_dx(self):
        with tempfile.TemporaryDirectory() as tmp:
            app = Path(tmp) / "app"
            app.mkdir()
            with patch.dict(os.environ, {"CARGO_TARGET_DIR": ""}):
                self.assertEqual(build._dx_out_root(app), app / "target" / "dx")
            with patch.dict(os.environ, {"CARGO_TARGET_DIR": "build-out"}):
                self.assertEqual(build._dx_out_root(app), app / "build-out" / "dx")

    def test_shared_target_gets_dx_0712_per_workspace_folder(self):
        # dioxus-cli 0.7.12 link.rs shared_target_scope: "<folder>-<sha256(path)[:8]>".
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp).resolve()
            app, worktree, shared = base / "app", base / "wt" / "app", base / "shared-target"
            for directory in (app, worktree):
                directory.mkdir(parents=True)
            with patch.dict(os.environ, {"CARGO_TARGET_DIR": str(shared)}):
                a, b = build._dx_out_root(app), build._dx_out_root(worktree)
            self.assertEqual(a, shared / "dx" / ("app-" + hashlib.sha256((str(app) + os.sep).encode()).hexdigest()[:8]))
            # The trailing separator matches what a real dx 0.7.12 build wrote (dx joins the canonical path with "").
            self.assertNotEqual(a, b)
            self.assertEqual(a.parent, b.parent)

    def test_stale_bundle_cache_in_a_shared_target_is_cleared(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp).resolve()
            app, shared = base / "app", base / "shared-target"
            app.mkdir()
            with patch.dict(os.environ, {"CARGO_TARGET_DIR": str(shared)}):
                stale = build._dx_out_root(app) / build._frontend_package_name(app) / "release" / "linux"
                stale.mkdir(parents=True)
                with patch("builtins.print") as said:
                    build._clear_dioxus_bundle_identity_cache(app, None, False, "linux")
            self.assertFalse(stale.exists())
            self.assertIn(str(stale), said.call_args.args[0])

    def test_macos_cargo_identity_files_in_an_external_target_are_cleared(self):
        # The macOS bundle run clears deps/.fingerprint under <target>/<triple>/desktop-release;
        # with CARGO_TARGET_DIR outside the checkout (absolute or ../ relative) printing them must not raise.
        for relative in (False, True):
            with self.subTest(relative=relative), tempfile.TemporaryDirectory() as tmp:
                base = Path(tmp).resolve()
                app, shared = base / "checkout" / "app", base / "app-target"
                app.mkdir(parents=True)
                configured = "../../app-target" if relative else str(shared)
                profile = shared / "aarch64-apple-darwin" / "desktop-release"
                stale = [profile / "deps" / "dioxus_cli_config-0123abcd.d",
                         profile / "deps" / "groundstation_frontend-0123abcd",
                         profile / ".fingerprint" / "dioxus-cli-config-0123abcd"]
                kept = profile / "deps" / "serde-0123abcd.d"
                for path in (*stale, kept):
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_text("")
                with patch.dict(os.environ, {"CARGO_TARGET_DIR": configured}), patch("builtins.print") as said:
                    build._clear_dioxus_bundle_identity_cache(app, "aarch64-apple-darwin", False, "macos")
                self.assertEqual([path for path in stale if path.exists()], [])
                self.assertTrue(kept.exists())
                message = said.call_args.args[0]
                for path in stale:
                    self.assertIn(str(path), message)
                self.assertNotIn("..", message)

    def test_cleared_paths_inside_the_workspace_print_relative(self):
        with tempfile.TemporaryDirectory() as tmp:
            app = Path(tmp).resolve() / "app"
            stale = app / "target" / "desktop-release" / "deps" / "dioxus_cli_config-0123abcd.d"
            stale.parent.mkdir(parents=True)
            stale.write_text("")
            with patch.dict(os.environ, {"CARGO_TARGET_DIR": ""}), patch("builtins.print") as said:
                build._clear_dioxus_bundle_identity_cache(app, None, False, "linux")
            self.assertFalse(stale.exists())
            self.assertIn(str(Path("target/desktop-release/deps/dioxus_cli_config-0123abcd.d")), said.call_args.args[0])
            self.assertNotIn(str(app), said.call_args.args[0])


if __name__ == "__main__":
    unittest.main()
