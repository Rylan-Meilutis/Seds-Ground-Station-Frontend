"""Keeps the source tree browsable: no own source file over 1500 lines.

Vendored and third-party code is not counted. The allowlist names the few
files that are knowingly larger, each with the reason; a file that drops
under the limit must leave the list.
"""
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIMIT = 1500
EXTENSIONS = {".rs", ".py", ".js", ".mjs", ".cjs", ".swift", ".kt"}

# Third-party code kept as shipped.
VENDORED_PREFIXES = (
    "vendor-",
    "station_ui/vendor/",
    "static/vendor/",
)
VENDORED_FILES = {
    "station_ui/rendering/three/three.core.js",
    "station_ui/rendering/three/three.module.js",
    "station_ui/rendering/three/GLTFLoader.js",
    "station_ui/rendering/three/BufferGeometryUtils.js",
}
GENERATED_PREFIXES = ("tests/fixtures/",)

ALLOWED = {
    # One build script; splitting it makes the build harder to follow.
    "build.py": "build script",
    # Single Dioxus components: cutting them into sub-components changes hook
    # scopes and re-rendering, so they wait for a dedicated refactor.
    "src/telemetry_dashboard/dashboard_component.rs": "TelemetryDashboardInner component",
    "src/telemetry_dashboard/settings/layout_settings_tab.rs": "SettingsPage component",
    "src/telemetry_dashboard/calibration/calibration_tab.rs": "CalibrationTab component",
    # 725 of its lines are the EGM96 geoid grid (data, BEGIN/END EGM96 GRID); the code is
    # about 1,130 lines in the one terrain module the station and the replay files carry.
    "station_ui/rendering/three/terrain.js": "terrain code plus the EGM96 grid data",
    # A copy of GroundStation26's file, kept identical (scripts/check_review_port.py).
    "src/telemetry_dashboard/local_station/exports/review/hybrid.rs": "GroundStation26 copy",
}


def tracked_files():
    try:
        out = subprocess.run(["git", "-C", str(ROOT), "ls-files"], capture_output=True, text=True, check=True).stdout
        return [line for line in out.splitlines() if line]
    except (OSError, subprocess.CalledProcessError):
        return [str(p.relative_to(ROOT)) for p in ROOT.rglob("*") if p.is_file() and ".git" not in p.parts]


def own_source(path):
    return (Path(path).suffix in EXTENSIONS
            and not path.startswith(VENDORED_PREFIXES + GENERATED_PREFIXES)
            and path not in VENDORED_FILES)


def line_count(path):
    with open(ROOT / path, "rb") as handle:
        return sum(1 for _ in handle)


class SourceFileSize(unittest.TestCase):
    def test_no_own_source_file_exceeds_the_limit(self):
        too_long = []
        for path in tracked_files():
            if own_source(path) and path not in ALLOWED and (ROOT / path).is_file():
                lines = line_count(path)
                if lines > LIMIT:
                    too_long.append(f"{path}: {lines} lines")
        self.assertEqual(too_long, [], f"split these into focused modules (limit {LIMIT})")

    def test_allowlist_names_only_files_still_over_the_limit(self):
        for path in ALLOWED:
            self.assertTrue((ROOT / path).is_file(), path)
            self.assertGreater(line_count(path), LIMIT, f"{path} fits now; drop it from ALLOWED")


class FormattingGate(unittest.TestCase):
    def test_github_ci_checks_rust_formatting_with_the_pinned_toolchain(self):
        import re
        driver = (ROOT / "scripts/ci/frontend.py").read_text(encoding="utf-8")
        rust = re.search(r'^RUST = "([^"]+)"', driver, re.M).group(1)
        workflow = (ROOT / ".github/workflows/platforms.yml").read_text(encoding="utf-8")
        self.assertIn(f"rustup toolchain install {rust} --profile minimal --component rustfmt", workflow)
        self.assertIn(f"cargo +{rust} fmt --check", workflow)
        self.assertIn("unittest tests.test_source_layout", workflow)


if __name__ == "__main__":
    unittest.main()
