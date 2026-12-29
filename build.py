#!/usr/bin/env python3
import gzip
from collections import deque
import hashlib
import shlex
import stat
import tarfile
import json
import os
import platform
import plistlib
import re
import shutil
import subprocess
import tempfile
import zipfile
import xml.etree.ElementTree as ET

import errno
import sys
import time

try:
    import tomllib  # py3.11+
except ImportError:  # pragma: no cover
    tomllib = None

from pathlib import Path
from subprocess import DEVNULL
from typing import Optional, Literal, BinaryIO, cast, Callable

if str(Path(__file__).resolve().parent) not in sys.path:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
from scripts import linux_packages  # noqa: E402

APP_NAME = "UBSEDS GS"
WINDOWS_APP_NAME = "UBSEDS GroundStation"
ANDROID_APP_NAME = "SEDS GS"
MACOS_ALT_APP_NAME = "SEDS GS"
LINUX_PACKAGE_NAME = "ubseds-groundstation"
LEGACY_APP_NAME = "GroundstationFrontend"
DIST_DIRNAME = "dist"
APP_BUNDLE_NAME = f"{APP_NAME}.app"
# Matches Dioxus.toml [bundle.macos] minimum_system_version and Info.plist.
MACOS_DEPLOYMENT_TARGET = "13.0"
ANDROID_PAGE_SIZE_LINK_ARG = "link-arg=-Wl,-z,max-page-size=16384"
# NDK r28c: the CI pin (workflows, GitLab prereqs, Dockerfile.builder). AGP
# strips release native libraries and extracts their symbol tables with it.
ANDROID_NDK_VERSION = "28.2.13676358"
MACOS_ALT_APP_BUNDLE_NAME = f"{MACOS_ALT_APP_NAME}.app"
LEGACY_APP_BUNDLE_NAME = f"{LEGACY_APP_NAME}.app"

# fixed development provisioning profile path (repo-local)
DEVELOPMENT_MOBILEPROVISION_REL = Path("Groundstation_dev.mobileprovision")
DISTRIBUTION_MOBILEPROVISION_REL = Path("UBSEDS_GroundStation.mobileprovision")
WATCH_DEVELOPMENT_MOBILEPROVISION_REL = Path("Groundstation_watch_dev.mobileprovision")
WATCH_WIDGETS_DEVELOPMENT_MOBILEPROVISION_REL = Path("Groundstation_watch_widgets_dev.mobileprovision")
LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION_REL = Path("Groundstation_liveactivity_dev.mobileprovision")

LOG_FILE: Optional[Path] = None
INTERRUPTED_EXIT_CODE = 130


def _load_toml_file(path: Path) -> dict:
    if tomllib is None or not path.exists():
        return {}
    try:
        return tomllib.loads(path.read_text(encoding="utf-8"))
    except Exception:
        return {}


def _frontend_script_dir() -> Path:
    return Path(__file__).resolve().parent


def _resolve_frontend_dir() -> Path:
    script_dir = _frontend_script_dir()

    if (script_dir / "Cargo.toml").exists() and (script_dir / "Dioxus.toml").exists():
        return script_dir

    nested_frontend = script_dir / "frontend"
    if (nested_frontend / "Cargo.toml").exists() and (nested_frontend / "Dioxus.toml").exists():
        return nested_frontend

    raise FileNotFoundError(
        "Could not locate the frontend directory relative to build.py. "
        "Expected Cargo.toml and Dioxus.toml next to build.py or under ./frontend/."
    )


def _workspace_root(frontend_dir: Path) -> Path:
    parent = frontend_dir.parent
    cargo_toml = parent / "Cargo.toml"
    if cargo_toml.exists():
        data = _load_toml_file(cargo_toml)
        if isinstance(data.get("workspace"), dict):
            return parent
    return frontend_dir


def _target_root(frontend_dir: Path) -> Path:
    configured = os.environ.get("CARGO_TARGET_DIR")
    if configured:
        path = Path(configured)
        return path if path.is_absolute() else frontend_dir / path
    return _workspace_root(frontend_dir) / "target"


def _dx_out_root(frontend_dir: Path) -> Path:
    """Where dx writes its build and bundle output (`<this>/<package>/<profile>/<platform>`).

    Since dx 0.7.12 (dioxus-cli: "When using a shared target dir, keep
    intermediate files separate per workspace") a target dir outside the
    workspace (CARGO_TARGET_DIR shared between checkouts or worktrees) gets a
    per-workspace folder, `target/dx/<workspace folder>-<first 8 hex of
    sha256(workspace path)>`, the path canonicalized. The default
    `<workspace>/target` keeps `target/dx`. Mirrors link.rs shared_target_scope
    (checked against a real dx 0.7.12 build)."""
    target = _target_root(frontend_dir)

    def resolve(path: Path) -> Path:
        path = Path(os.path.abspath(path))
        for ancestor in (path, *path.parents):
            if ancestor.exists():
                return ancestor.resolve() / path.relative_to(ancestor)
        return path

    workspace = resolve(_workspace_root(frontend_dir))
    if resolve(target).is_relative_to(workspace):
        return target / "dx"
    # dx hashes the canonical path joined with "" (Rust PathBuf::join), which
    # adds a trailing separator: ".../app/" on Unix, "...\\app\\" on Windows.
    digest = hashlib.sha256((str(workspace) + os.sep).encode("utf-8")).hexdigest()
    return target / "dx" / f"{workspace.name}-{digest[:8]}"


def _append_log(line: str) -> None:
    if LOG_FILE is None:
        return
    with LOG_FILE.open("a", encoding="utf-8") as f:
        f.write(line)


def _cmd_to_str(cmd: object) -> str:
    if isinstance(cmd, (list, tuple)):
        parts = [str(x) for x in cmd]
        return " ".join("<redacted>" if i and parts[i - 1] == "--password" else x for i, x in enumerate(parts))
    return str(cmd)


def _print_command_failure(context: str, err: subprocess.CalledProcessError, cwd: Path) -> None:
    print(f"\nError: {context} failed.", file=sys.stderr)
    print(f"  Command : {_cmd_to_str(err.cmd)}", file=sys.stderr)
    print(f"  CWD     : {cwd}", file=sys.stderr)
    print(f"  Exit    : {err.returncode}", file=sys.stderr)
    if LOG_FILE is not None:
        print(f"  Log file: {LOG_FILE}", file=sys.stderr)

    cmd_s = _cmd_to_str(err.cmd).lower()
    log_text = _tail_log_text()
    printed_specific = False
    for line in _contextual_failure_hints(cmd_s, log_text):
        print(line, file=sys.stderr)
        printed_specific = True

    if printed_specific:
        return
    if "dx bundle" in cmd_s and "android" in cmd_s:
        print("Hint: `dx` launched successfully; the failure came from a downstream build step.", file=sys.stderr)
        print("      Read the Gradle/Android error block above for the actual cause.", file=sys.stderr)
        print("      This usually means an Android SDK/Gradle/project issue, not a missing Dioxus install.",
              file=sys.stderr)
    elif "dx bundle" in cmd_s:
        print("Hint: `dx` launched; the failure came from the bundle step. Read the dx output above.",
              file=sys.stderr)
    elif "cargo build" in cmd_s:
        print("Hint: run `cargo build` directly in the same cwd for full compiler diagnostics.", file=sys.stderr)
    elif "docker" in cmd_s:
        print("Hint: verify Docker daemon is running and build context paths are valid.", file=sys.stderr)


def _print_missing_tool(context: str, err: FileNotFoundError, cwd: Path) -> None:
    missing = err.filename or "<unknown>"
    print(f"\nError: {context} could not start because a required tool is missing.", file=sys.stderr)
    print(f"  Missing : {missing}", file=sys.stderr)
    details = str(err).strip()
    if details and details != missing:
        print(f"  Details : {details}", file=sys.stderr)
    print(f"  CWD     : {cwd}", file=sys.stderr)
    if LOG_FILE is not None:
        print(f"  Log file: {LOG_FILE}", file=sys.stderr)

    low = str(missing).lower()
    if low.endswith("/dx") or low == "dx":
        print("Hint: install Dioxus CLI and ensure `dx` is on PATH.", file=sys.stderr)
        print(f"      Example: `{_dioxus_cli_install_command()}`", file=sys.stderr)
    elif low == "cargo":
        print("Hint: install Rust via rustup and ensure cargo is on PATH.", file=sys.stderr)
        print("      Example: https://rustup.rs", file=sys.stderr)
    elif low in {"bash", "/bin/bash"}:
        print("Hint: bash is required by parts of the build scripts.", file=sys.stderr)


def _contextual_failure_hints(cmd_s: str, text: str) -> list[str]:
    low = text.lower()
    hints: list[str] = []

    if "dx bundle" in cmd_s and "unable to choose binary for bundle" in low:
        hints.append("Hint: `dx` could not find the app binary to bundle (\"Available bins: (empty)\").")
        hints.append("      This usually means the wrong `dx` ran or the dx/Dioxus versions differ: check the")
        hints.append("      \"Using Dioxus CLI\" line above, or set DX=/path/to/dioxus/dx.")
        return hints

    if "dx bundle" in cmd_s:
        if "gradle could not start your build" in low or "filelockcontentionhandler" in low:
            hints.append(
                "Hint: Gradle failed to start inside the current environment."
            )
            hints.append(
                "      This is usually a sandbox/permissions problem around Gradle file locking, not a Dioxus issue."
            )
            return hints
        if "immutable workspace" in low:
            hints.append(
                "Hint: Gradle detected a corrupted local cache workspace."
            )
            hints.append(
                "      Reset the repo-local `.gradle-user-home` cache and rerun the Android build."
            )
            return hints
        if "aar-metadata.properties" in low and "no such file or directory" in low:
            hints.append(
                "Hint: the repo-local Gradle cache is incomplete or stale."
            )
            hints.append(
                "      Reset `.gradle-user-home` and let Gradle repopulate it on the next Android build."
            )
            return hints
        if "gradle wrapper" in low and "could not create service" in low:
            hints.append(
                "Hint: Gradle initialization failed before the Android build actually started."
            )
            hints.append(
                "      Check the Java/Gradle environment and any sandbox restrictions first."
            )
            return hints
        if "compiledebugkotlin" in low and "classpath-snapshot" in low:
            hints.append(
                "Hint: Kotlin incremental compilation failed in the generated Android project."
            )
            hints.append(
                "      Inspect the generated `target/dx/.../android/app` Gradle project and retry the patched rebuild "
                "path."
            )
            return hints

    if "gradlew" in cmd_s:
        if "bundletool" in low and "unsafe" in low:
            hints.append(
                "Hint: bundletool emitted JVM deprecation warnings, but those are not the root build failure."
            )
        if "deprecated gradle features were used" in low:
            hints.append(
                "Hint: run the same Gradle task with `--warning-mode all` to isolate the Gradle 10 deprecations that "
                "still come from this repo."
            )
        if "task ':app:minifyreleasewithr8'" in low and "warning:" in low:
            hints.append(
                "Hint: the remaining R8 constructor warnings come from AGP/AndroidX rule files, not this repo's own "
                "ProGuard rules."
            )
            return hints

    if "cargo build" in cmd_s and "linker" in low:
        hints.append(
            "Hint: this is a Rust linker/toolchain failure."
        )
        hints.append(
            "      Re-run `cargo build` directly to inspect the linker invocation and missing native dependencies."
        )
        return hints

    if ("adb" in cmd_s or "android_install" in cmd_s) and "no android emulator/device found" in low:
        hints.append(
            "Hint: no Android device is connected."
        )
        hints.append(
            "      Start one emulator or connect one physical device, then rerun the install step."
        )
        return hints

    if "bundletool" in cmd_s and "universal.apk" in low:
        hints.append(
            "Hint: bundletool ran, but it did not produce the expected universal APK entry."
        )
        hints.append(
            "      Inspect the generated `.apks` archive contents and bundletool version."
        )
        return hints

    return hints


def run(cmd: list[str], cwd: Path, env: Optional[dict[str, str]] = None,
        *, capture_failure: bool = False) -> None:
    if capture_failure:
        run_filtered(cmd, cwd=cwd, env=env)
        return
    cmd = [str(part) for part in cmd]
    cmd_line = f"Running: {_cmd_to_str(cmd)} (cwd={cwd})"
    print(cmd_line)
    _append_log(cmd_line + "\n")
    merged = os.environ.copy()
    if env:
        merged.update(env)
    if LOG_FILE is None:
        try:
            subprocess.run(cmd, cwd=cwd, check=True, env=merged)
        except KeyboardInterrupt:
            raise
        return

    proc = subprocess.Popen(
        cmd,
        cwd=cwd,
        env=merged,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        bufsize=1,
    )
    assert proc.stdout is not None
    try:
        for line in proc.stdout:
            print(line, end="")
            _append_log(line)
        rc = proc.wait()
    except KeyboardInterrupt:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        raise
    if rc != 0:
        raise subprocess.CalledProcessError(rc, cmd)


class CapturedCommandFailure(subprocess.CalledProcessError):
    def __init__(self, returncode, cmd, output, rust_compile_failed):
        super().__init__(returncode, cmd, output=output)
        self.rust_compile_failed = rust_compile_failed


def _looks_like_rust_compile_failure(text: str) -> bool:
    plain = re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", text).lower()
    return ("cargo build finished with errors" in plain
            or "could not compile `" in plain or "compile_error!" in plain
            or re.search(r"\berror\[e[0-9]+\]", plain) is not None)


def _failure_diagnostic_line(line: str, environment: dict[str, str]) -> str:
    # Retain at most 128 lines of 4096 characters; never add credentials to an
    # exception. The original streamed tool output remains unchanged.
    for name, value in environment.items():
        if value and not name.upper().endswith("_FILE") and any(
                marker in name.upper() for marker in ("PASSWORD", "TOKEN", "SECRET")):
            line = line.replace(value, "<redacted>")
    line = re.sub(r"(?i)(authorization:\s*bearer\s+)\S+", r"\1<redacted>", line)
    return line[-4096:]


def _looks_like_transient_dependency_download_failure(text: str) -> bool:
    return re.search(r"Received status code (?:429|5[0-9]{2}) from server", text) is not None


def _android_gradle_fallback_allowed(failure: subprocess.CalledProcessError, project: Path) -> bool:
    text = failure.output if isinstance(failure.output, str) else ""
    if getattr(failure, "rust_compile_failed", False) or _looks_like_rust_compile_failure(text):
        return False
    # The repository answered "try again later": rebuilding the same project
    # at once cannot help, and the failure must stay visible as what it is.
    if _looks_like_transient_dependency_download_failure(text):
        return False
    # A staged directory alone is not compilation evidence. Only a current
    # explicit Gradle failure can enter the repo's known project-patching path.
    return ((project / "app" / "src" / "main").is_dir()
            and "FAILURE: Build failed with an exception." in text
            and ("Execution failed for task" in text
                 or "A problem occurred configuring project" in text))


def run_filtered(
        cmd: list[str],
        cwd: Path,
        env: Optional[dict[str, str]] = None,
        line_filter: Optional[Callable[[str], list[str]]] = None,
) -> None:
    cmd = [str(part) for part in cmd]
    cmd_line = f"Running: {_cmd_to_str(cmd)} (cwd={cwd})"
    print(cmd_line)
    _append_log(cmd_line + "\n")
    merged = os.environ.copy()
    if env:
        merged.update(env)
    failure_tail = deque(maxlen=128)
    rust_compile_failed = False
    if LOG_FILE is None:
        proc = subprocess.Popen(
            cmd,
            cwd=cwd,
            env=merged,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            bufsize=1,
        )
        assert proc.stdout is not None
        try:
            for raw_line in proc.stdout:
                rust_compile_failed |= _looks_like_rust_compile_failure(raw_line)
                failure_tail.append(_failure_diagnostic_line(raw_line, merged))
                lines = line_filter(raw_line) if line_filter else [raw_line]
                for line in lines:
                    print(line, end="")
            rc = proc.wait()
            proc.stdout.close()
        except KeyboardInterrupt:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
            raise
        if rc != 0:
            raise CapturedCommandFailure(rc, cmd, "".join(failure_tail), rust_compile_failed)
        return

    proc = subprocess.Popen(
        cmd,
        cwd=cwd,
        env=merged,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        bufsize=1,
    )
    assert proc.stdout is not None
    try:
        for raw_line in proc.stdout:
            rust_compile_failed |= _looks_like_rust_compile_failure(raw_line)
            failure_tail.append(_failure_diagnostic_line(raw_line, merged))
            lines = line_filter(raw_line) if line_filter else [raw_line]
            for line in lines:
                print(line, end="")
                _append_log(line)
        rc = proc.wait()
        proc.stdout.close()
    except KeyboardInterrupt:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        raise
    if rc != 0:
        raise CapturedCommandFailure(rc, cmd, "".join(failure_tail), rust_compile_failed)


def run_capture(cmd: list[str], cwd: Path, env: Optional[dict[str, str]] = None) -> str:
    cmd = [str(part) for part in cmd]
    print(f"Running: {_cmd_to_str(cmd)} (cwd={cwd})")
    out = subprocess.check_output(cmd, cwd=cwd, env=(os.environ | (env or {})))
    return out.decode("utf-8", errors="replace")


def run_script(path: Path, cwd: Path, env: Optional[dict[str, str]] = None) -> None:
    if not path.exists():
        raise FileNotFoundError(f"Script not found: {path}")
    if not path.is_file():
        raise FileNotFoundError(f"Not a file: {path}")
    run(["bash", str(path)], cwd=cwd, env=env)


def _list_connected_ios_device_ids(frontend_dir: Path) -> list[str]:
    return [udid for udid, _label in _list_connected_ios_devices(frontend_dir)]


def _list_connected_ios_devices(frontend_dir: Path) -> list[tuple[str, str]]:
    if platform.system() != "Darwin":
        print("Error: iOS device deploy requires macOS.", file=sys.stderr)
        sys.exit(1)

    try:
        out = run_capture(["ios-deploy", "--detect"], cwd=frontend_dir)
    except subprocess.CalledProcessError:
        print(
            "Warning: failed to run `ios-deploy --detect`; falling back to single-device deploy.",
            file=sys.stderr,
        )
        return []
    except FileNotFoundError:
        print("Error: ios-deploy not found. Install it first (e.g. `brew install ios-deploy`).", file=sys.stderr)
        sys.exit(1)

    devices: list[tuple[str, str]] = []
    pat = re.compile(r"\bFound\s+([0-9A-Fa-f-]+)\s+\(([^)]*)\)(.*)$")

    for line in out.splitlines():
        m = pat.search(line)
        if not m:
            continue

        udid = m.group(1).strip()
        meta = m.group(2).lower()
        tail = m.group(3).lower()
        label = f"{m.group(2).strip()} {m.group(3).strip()}".strip()

        if "watch" in meta or "watch" in tail or "companion" in tail:
            continue

        if "iphoneos" in meta or "ipados" in meta:
            devices.append((udid, label))
            continue

        if "unknownos" in meta or "uknownos" in meta:
            if "a.k.a." in tail and ("ipad" in tail or "iphone" in tail):
                devices.append((udid, label))
                continue
            if "connected through usb" in tail and "a.k.a." in tail:
                devices.append((udid, label))
                continue

    seen = set()
    deduped: list[tuple[str, str]] = []
    for udid, label in devices:
        if udid not in seen:
            seen.add(udid)
            deduped.append((udid, label))

    return deduped


def is_raspberry_pi() -> bool:
    if platform.system() != "Linux":
        return False

    candidates = [
        Path("/sys/firmware/devicetree/base/model"),
        Path("/proc/device-tree/model"),
    ]

    for path in candidates:
        try:
            txt = path.read_text(errors="ignore").lower()
            if "raspberry pi" in txt:
                return True
        except FileNotFoundError:
            continue

    return False


def is_container() -> bool:
    if Path("/.dockerenv").exists():
        return True

    try:
        cgroup = Path("/proc/1/cgroup")
        if cgroup.exists():
            txt = cgroup.read_text(errors="ignore").lower()
            if "docker" in txt or "containerd" in txt or "kubepods" in txt:
                return True
    except Exception:
        pass

    return False


def no_parallel_requested() -> bool:
    return os.environ.get("GROUNDSTATION_NO_PARALLEL", "").strip().lower() in {
        "1",
        "true",
        "yes",
        "on",
    }


def in_docker_build() -> bool:
    if no_parallel_requested():
        return True
    return is_container()


def get_compose_base_cmd() -> list[str]:
    try:
        subprocess.run(
            ["docker", "compose", "version"],
            stdout=DEVNULL,
            stderr=DEVNULL,
            check=True,
        )
        return ["docker", "compose"]
    except (FileNotFoundError, subprocess.CalledProcessError):
        pass

    try:
        subprocess.run(
            ["docker-compose", "version"],
            stdout=DEVNULL,
            stderr=DEVNULL,
            check=True,
        )
        return ["docker-compose"]
    except (FileNotFoundError, subprocess.CalledProcessError):
        print(
            "Error: Neither 'docker compose' nor 'docker-compose' is available.\n"
            "Please install Docker and Docker Compose.",
            file=sys.stderr,
        )
        sys.exit(1)


def build_docker(repo_root: Path, pi_build: bool, testing: bool, plain_progress: bool) -> None:
    compose_cmd = get_compose_base_cmd()
    cmd: list[str] = [*compose_cmd, "build"]
    if plain_progress and compose_cmd == ["docker", "compose"]:
        cmd.extend(["--progress", "plain"])

    if pi_build:
        print("Pi build (docker) → passing --build-arg PI_BUILD=TRUE")
        cmd.extend(["--build-arg", "PI_BUILD=TRUE"])
    if testing:
        print("Testing mode (docker) → passing --build-arg TESTING=TRUE")
        cmd.extend(["--build-arg", "TESTING=TRUE"])

    run(cmd, cwd=repo_root)


def patch_plist(frontend_dir: Path, app_dir: Optional[Path] = None, *, ios_target: str = "aarch64-apple-ios") -> None:
    app = app_dir or app_bundle_path(frontend_dir)
    tools = _ios_bundle_tools()
    tools.validate_app(app, ios_target)
    _cpu, _platform, sdk, _clang = tools.target_spec(ios_target)
    script = frontend_dir / "scripts" / "patch_plist.sh"
    version = _read_frontend_version(frontend_dir)
    build = _read_dioxus_build(frontend_dir)
    env = {
        "APP_VERSION": version,
        "APP_BUILD": build,
        "GS26_IOS_BUNDLE_PLATFORM": sdk,
    }
    if app_dir is not None:
        env["APP_DIR"] = str(app_dir)
    run_script(script, cwd=frontend_dir, env=env)


def _read_frontend_version(frontend_dir: Path) -> str:
    cargo_toml = frontend_dir / "Cargo.toml"
    raw = cargo_toml.read_text(encoding="utf-8")

    if tomllib is not None:
        data = tomllib.loads(raw)
        version = data.get("package", {}).get("version")
        if version:
            return str(version)

    in_package = False
    for line in raw.splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            in_package = stripped == "[package]"
            continue
        if in_package:
            m = re.match(r'version\s*=\s*"([^"]+)"\s*$', stripped)
            if m:
                return m.group(1)

    raise ValueError(f"Failed to read frontend version from: {cargo_toml}")


def _read_dioxus_build(frontend_dir: Path) -> str:
    dioxus_toml = frontend_dir / "Dioxus.toml"
    raw = dioxus_toml.read_text(encoding="utf-8")
    in_application = False
    for line in raw.splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            in_application = stripped == "[application]"
            continue
        if in_application:
            m = re.match(r'build\s*=\s*"([^"]+)"\s*$', stripped)
            if m:
                return m.group(1)
    raise ValueError(f"Failed to read [application].build from: {dioxus_toml}")


def _android_version_code(frontend_dir: Path) -> int:
    version_name = _read_frontend_version(frontend_dir)
    build_raw = _read_dioxus_build(frontend_dir)
    semver = _parse_semver_triplet(version_name)
    if semver is None:
        raise ValueError(f"Android versionName must be semver-compatible, got: {version_name}")

    try:
        build_num = int(build_raw)
    except ValueError as exc:
        raise ValueError(f"Android build number must be an integer, got: {build_raw}") from exc

    if build_num < 0 or build_num > 999:
        raise ValueError(
            f"Android build number must be between 0 and 999 inclusive, got: {build_num}"
        )

    major, minor, patch = semver
    if major > 99 or minor > 99 or patch > 99:
        raise ValueError(
            "Android semantic version components must be 99 or less to fit versionCode encoding: "
            f"{version_name}"
        )

    return (major * 10_000_000) + (minor * 100_000) + (patch * 1_000) + build_num


def dist_dir(frontend_dir: Path) -> Path:
    return frontend_dir / DIST_DIRNAME


def app_bundle_path(frontend_dir: Path) -> Path:
    dist = dist_dir(frontend_dir)
    preferred = dist / APP_BUNDLE_NAME
    alt = dist / MACOS_ALT_APP_BUNDLE_NAME
    legacy = dist / LEGACY_APP_BUNDLE_NAME
    if preferred.exists():
        return preferred
    if alt.exists():
        return alt
    if legacy.exists():
        return legacy
    return preferred


def _ios_bundle_tools():
    # Resolve relative to this source, including when build.py is imported by tooling.
    import importlib.util
    spec = importlib.util.spec_from_file_location("gs26_ios_bundle", _frontend_script_dir() / "scripts" / "ios_bundle.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _stage_app_bundle_from_dx(
        frontend_dir: Path,
        *,
        platform_name: str,
        preferred_bundle_name: str,
        debug_mode: bool = False,
        ios_target: str = "aarch64-apple-ios",
) -> Optional[Path]:
    dist = dist_dir(frontend_dir)
    dist.mkdir(parents=True, exist_ok=True)
    preferred = dist / preferred_bundle_name
    pkg_name = _frontend_package_name(frontend_dir)
    target_root = _dx_out_root(frontend_dir) / pkg_name
    preferred_profile = "debug" if debug_mode else "release"
    fallback_profile = "release" if debug_mode else "debug"
    candidates = [
        target_root / preferred_profile / platform_name / LEGACY_APP_BUNDLE_NAME,
        target_root / preferred_profile / platform_name / APP_BUNDLE_NAME,
        target_root / preferred_profile / platform_name / MACOS_ALT_APP_BUNDLE_NAME,
        target_root / fallback_profile / platform_name / LEGACY_APP_BUNDLE_NAME,
        target_root / fallback_profile / platform_name / APP_BUNDLE_NAME,
        target_root / fallback_profile / platform_name / MACOS_ALT_APP_BUNDLE_NAME,
    ]

    if platform_name == "ios":
        # Device and simulator dx output share a directory. Never guess a profile
        # or a bundle alias, and inspect the binary before copying/plist mutation.
        candidates = [path for path in candidates[:3] if path.exists()]
        if len(candidates) > 1:
            raise RuntimeError("Ambiguous iOS bundles in the requested profile; rebuild without existing artifacts")
        if candidates:
            _ios_bundle_tools().validate_app(candidates[0], ios_target)

    for src in candidates:
        if not src.exists():
            continue
        print(f"Staging {platform_name} app bundle: {src} -> {preferred}")
        if preferred.exists():
            shutil.rmtree(preferred)
        shutil.copytree(src, preferred, symlinks=True)
        return preferred
    return None


def rename_macos_app_bundle(frontend_dir: Path, debug_mode: bool = False) -> Optional[Path]:
    dist = dist_dir(frontend_dir)
    preferred = dist / APP_BUNDLE_NAME
    alt = dist / MACOS_ALT_APP_BUNDLE_NAME
    legacy = dist / LEGACY_APP_BUNDLE_NAME

    if preferred.exists():
        return preferred
    if alt.exists():
        print(f"Renaming macOS app bundle: {alt.name} -> {preferred.name}")
        if preferred.exists():
            shutil.rmtree(preferred)
        alt.rename(preferred)
        return preferred
    if legacy.exists():
        print(f"Renaming macOS app bundle: {legacy.name} -> {preferred.name}")
        if preferred.exists():
            shutil.rmtree(preferred)
        legacy.rename(preferred)
        return preferred
    return _stage_app_bundle_from_dx(
        frontend_dir,
        platform_name="macos",
        preferred_bundle_name=APP_BUNDLE_NAME,
        debug_mode=debug_mode,
    )


def remove_legacy_app_bundle(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    preferred = dist / APP_BUNDLE_NAME
    alt = dist / MACOS_ALT_APP_BUNDLE_NAME
    legacy = dist / LEGACY_APP_BUNDLE_NAME
    if preferred.exists() and alt.exists():
        print(f"Removing alternate app bundle: {alt}")
        shutil.rmtree(alt)
    if preferred.exists() and legacy.exists():
        print(f"Removing legacy app bundle: {legacy}")
        shutil.rmtree(legacy)


def remove_legacy_dmgs(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    for dmg in sorted(dist.glob(f"{LEGACY_APP_NAME}*.dmg")):
        print(f"Removing legacy dmg: {dmg}")
        dmg.unlink()


def _remove_path(path: Path) -> None:
    if not path.exists():
        return
    if path.is_dir():
        shutil.rmtree(path)
    else:
        path.unlink()


def _rename_binary_in_dir(dir_path: Path, platform_name: str) -> None:
    legacy_exe = dir_path / f"{LEGACY_APP_NAME}.exe"
    current_exe = dir_path / f"{APP_NAME}.exe"
    target_exe_name = WINDOWS_APP_NAME if platform_name == "windows" else APP_NAME
    if legacy_exe.exists():
        dst = dir_path / f"{target_exe_name}.exe"
        print(f"Renaming Windows binary: {legacy_exe} -> {dst}")
        _remove_path(dst)
        legacy_exe.rename(dst)
    elif platform_name == "windows" and current_exe.exists() and target_exe_name != APP_NAME:
        dst = dir_path / f"{target_exe_name}.exe"
        print(f"Renaming Windows binary: {current_exe} -> {dst}")
        _remove_path(dst)
        current_exe.rename(dst)

    legacy_bin = dir_path / LEGACY_APP_NAME
    current_bin = dir_path / APP_NAME
    target_bin_name = WINDOWS_APP_NAME if platform_name == "windows" else APP_NAME
    if legacy_bin.exists():
        dst = dir_path / target_bin_name
        print(f"Renaming Linux binary: {legacy_bin} -> {dst}")
        _remove_path(dst)
        legacy_bin.rename(dst)
    elif current_bin.exists() and target_bin_name != APP_NAME:
        dst = dir_path / target_bin_name
        print(f"Renaming binary: {current_bin} -> {dst}")
        _remove_path(dst)
        current_bin.rename(dst)


def _strip_version_from_filename(name: str) -> str:
    new = re.sub(r"([_-])\d+\.\d+\.\d+([_-])?", r"\1", name)
    new = new.replace("-.", ".").replace("_.", ".")
    while "__" in new:
        new = new.replace("__", "_")
    while "--" in new:
        new = new.replace("--", "-")
    new = new.replace("_-", "_").replace("-_", "-")
    return new


def _strip_android_target_suffix(name: str) -> str:
    return re.sub(r"-(aarch64|armv7|arm|x86_64|i686)-linux-android(?=\.)", "", name)


def rename_windows_linux_artifacts(frontend_dir: Path, platform_name: str) -> None:
    dist = dist_dir(frontend_dir)
    if not dist.exists():
        return

    target_name = WINDOWS_APP_NAME if platform_name == "windows" else APP_NAME
    legacy_inputs = [item for item in dist.iterdir() if item.name.startswith(LEGACY_APP_NAME)]
    renamed_any = False
    for item in sorted(dist.iterdir()):
        name = item.name
        if not (
                name.startswith(LEGACY_APP_NAME)
                or name.startswith(APP_NAME)
                or name.startswith(target_name)
        ):
            continue
        if name.startswith(LEGACY_APP_NAME):
            new_name = target_name + name[len(LEGACY_APP_NAME):]
            dst = dist / new_name
            print(f"Renaming {platform_name} artifact: {name} -> {new_name}")
            _remove_path(dst)
            item.rename(dst)
            item = dst
            name = new_name
            renamed_any = True
        elif name.startswith(APP_NAME) and target_name != APP_NAME:
            new_name = target_name + name[len(APP_NAME):]
            dst = dist / new_name
            print(f"Renaming {platform_name} artifact: {name} -> {new_name}")
            _remove_path(dst)
            item.rename(dst)
            item = dst
            name = new_name
            renamed_any = True

        stripped = _strip_version_from_filename(name)
        if stripped != name:
            dst = dist / stripped
            print(f"Removing version from {platform_name} artifact: {name} -> {stripped}")
            _remove_path(dst)
            item.rename(dst)
            item = dst
            renamed_any = True

        if item.is_dir():
            _rename_binary_in_dir(item, platform_name)

    _rename_binary_in_dir(dist, platform_name)

    if not renamed_any:
        if legacy_inputs:
            raise RuntimeError(f"Legacy {platform_name} artifacts were not renamed")
        print(f"No legacy {platform_name} artifact names require renaming.")


def patch_linux_bundle_metadata(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    if not dist.exists():
        return

    icon_src = frontend_dir / "assets" / "icon.png"
    desktop_files = sorted(dist.rglob("*.desktop"))
    for desktop_file in desktop_files:
        try:
            original = desktop_file.read_text(encoding="utf-8")
        except OSError:
            continue

        patched_lines: list[str] = []
        saw_name = False
        saw_exec = False
        saw_icon = False

        for line in original.splitlines():
            if line.startswith("Name="):
                patched_lines.append(f"Name={WINDOWS_APP_NAME}")
                saw_name = True
            elif line.startswith("Exec="):
                patched_lines.append(f"Exec={LINUX_PACKAGE_NAME}")
                saw_exec = True
            elif line.startswith("Icon="):
                patched_lines.append(f"Icon={LINUX_PACKAGE_NAME}")
                saw_icon = True
            else:
                patched_lines.append(line)

        if not saw_name:
            patched_lines.append(f"Name={WINDOWS_APP_NAME}")
        if not saw_exec:
            patched_lines.append(f"Exec={LINUX_PACKAGE_NAME}")
        if not saw_icon:
            patched_lines.append(f"Icon={LINUX_PACKAGE_NAME}")

        patched = "\n".join(patched_lines) + "\n"
        if patched != original:
            print(f"Patching Linux desktop entry: {desktop_file}")
            desktop_file.write_text(patched, encoding="utf-8")

        if icon_src.exists():
            icon_dst = desktop_file.parent / f"{LINUX_PACKAGE_NAME}.png"
            shutil.copy2(icon_src, icon_dst)


def _windows_installer_name() -> str:
    return f"{WINDOWS_APP_NAME} Installer.exe"


def _linux_deb_name() -> str:
    return "UBSEDS GS_amd64.deb"


def _linux_rpm_name() -> str:
    return "UBSEDS GS_x86_64.rpm"


def _resolve_makensis() -> Optional[str]:
    def _recursive_find(root: Path) -> Optional[str]:
        if not root.exists():
            return None
        try:
            for candidate in root.rglob("makensis.exe"):
                if candidate.is_file():
                    return str(candidate)
            for candidate in root.rglob("makensis"):
                if candidate.is_file():
                    return str(candidate)
        except Exception:
            return None
        return None

    candidates = [
        str(_which_in_path("makensis", os.environ.get("PATH", ""))) if _which_in_path("makensis", os.environ.get("PATH",
                                                                                                                 ""))
        else None,
        str(_which_in_path("makensis.exe", os.environ.get("PATH", ""))) if _which_in_path("makensis.exe",
                                                                                          os.environ.get("PATH",
                                                                                                         "")) else None,
        "C:/Program Files (x86)/NSIS/makensis.exe",
        "C:/Program Files/NSIS/makensis.exe",
    ]
    for cand in candidates:
        if not cand:
            continue
        path = Path(cand)
        if path.exists():
            return str(path)

    search_roots: list[Path] = []
    local_app_data = os.environ.get("LOCALAPPDATA", "").strip()
    app_data = os.environ.get("APPDATA", "").strip()
    user_profile = os.environ.get("USERPROFILE", "").strip()
    if local_app_data:
        search_roots.extend([
            Path(local_app_data) / "tauri",
            Path(local_app_data) / "Tauri",
            Path(local_app_data) / "dioxus",
            Path(local_app_data) / "Dioxus",
            Path(local_app_data) / ".tauri",
        ])
    if app_data:
        search_roots.extend([
            Path(app_data) / "tauri",
            Path(app_data) / "Tauri",
            Path(app_data) / "dioxus",
            Path(app_data) / "Dioxus",
        ])
    if user_profile:
        search_roots.extend([
            Path(user_profile) / ".cache" / "tauri",
            Path(user_profile) / ".cache" / "dioxus",
        ])

    repo_root = _workspace_root(_resolve_frontend_dir())
    search_roots.extend([
        repo_root / ".tauri",
        repo_root / "dx",
        repo_root / "target" / ".tauri",
        repo_root / "target" / "dx",
    ])

    seen: set[Path] = set()
    for root in search_roots:
        if root in seen:
            continue
        seen.add(root)
        found = _recursive_find(root)
        if found:
            return found
    return None


def _resolve_iexpress() -> Optional[str]:
    candidates = [
        str(_which_in_path("iexpress", os.environ.get("PATH", ""))) if _which_in_path("iexpress", os.environ.get("PATH",
                                                                                                                 ""))
        else None,
        str(_which_in_path("iexpress.exe", os.environ.get("PATH", ""))) if _which_in_path("iexpress.exe",
                                                                                          os.environ.get("PATH",
                                                                                                         "")) else None,
        "C:/Windows/System32/iexpress.exe",
    ]
    for cand in candidates:
        if not cand:
            continue
        path = Path(cand)
        if path.exists():
            return str(path)
    return None


def _is_probable_windows_installer(path: Path) -> bool:
    lowered = path.name.lower()
    return (
            "installer" in lowered
            or "setup" in lowered
            or lowered.endswith(".msi")
            or lowered.startswith("uninstall")
    )


def cleanup_windows_installer_artifacts(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    if not dist.exists():
        return

    canonical = dist / _windows_installer_name()
    for item in sorted(dist.iterdir()):
        if item == canonical:
            continue
        lowered = item.name.lower()
        if item.suffix.lower() == ".msi" or "installer" in lowered or "setup" in lowered:
            print(f"Removing stale Windows installer artifact: {item.name}")
            _remove_path(item)


def prepare_windows_dist_for_bundle(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    if not dist.exists():
        return

    patterns = [
        "*.msi",
        "*setup.exe",
        f"{LEGACY_APP_NAME}*.exe",
        f"{LEGACY_APP_NAME}*.msi",
        f"{WINDOWS_APP_NAME}*.exe",
        f"{WINDOWS_APP_NAME}*.msi",
    ]
    seen: set[Path] = set()
    for pattern in patterns:
        for item in sorted(dist.glob(pattern)):
            if item in seen:
                continue
            seen.add(item)
            print(f"Removing pre-bundle Windows artifact: {item.name}")
            _remove_path(item)


def cleanup_linux_package_artifacts(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    if not dist.exists():
        return

    for item in sorted(dist.iterdir()):
        if _is_linux_package_artifact(item):
            print(f"Removing stale Linux package artifact: {item.name}")
            _remove_path(item)


def _is_linux_package_artifact(path: Path) -> bool:
    return path.is_file() and (
        path.suffix.lower() in {".deb", ".rpm", ".appimage", ".flatpak"}
        or ".pkg.tar." in path.name
    )


def cleanup_linux_generated_package_artifacts(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    if not dist.exists():
        return

    package_prefix = _frontend_package_name(frontend_dir)
    for item in sorted(dist.iterdir()):
        if not _is_linux_package_artifact(item):
            continue
        if not item.name.startswith(package_prefix):
            continue
        print(f"Removing generated Linux package artifact: {item.name}")
        _remove_path(item)


def cleanup_linux_loose_binary_artifacts(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    if not dist.exists():
        return

    loose_names = {
        "groundstation_frontend",
        LEGACY_APP_NAME,
        APP_NAME,
        LINUX_PACKAGE_NAME,
    }
    for item in sorted(dist.iterdir()):
        if not item.is_file() or item.name not in loose_names:
            continue
        print(f"Removing loose Linux binary artifact: {item.name}")
        _remove_path(item)


def _windows_bundle_search_roots(
        frontend_dir: Path,
        rust_target: Optional[str],
        debug_mode: bool,
) -> list[Path]:
    target_root = _target_root(frontend_dir)
    desktop_profile = "desktop-debug" if debug_mode else "desktop-release"
    profile = "debug" if debug_mode else "release"
    pkg_name = _frontend_package_name(frontend_dir)

    dx_pkg_root = _dx_out_root(frontend_dir) / pkg_name
    roots: list[Path] = [
        dx_pkg_root / profile / "windows",
        dx_pkg_root / profile / "bundle" / "windows",
        dx_pkg_root / "bundle" / "windows",
    ]

    if dx_pkg_root.exists():
        for candidate in sorted(dx_pkg_root.glob("**/windows")):
            roots.append(candidate)

    if rust_target:
        roots.append(target_root / rust_target / desktop_profile)
    roots.append(target_root / desktop_profile)
    roots.append(dist_dir(frontend_dir))

    deduped: list[Path] = []
    seen: set[Path] = set()
    for root in roots:
        if root in seen:
            continue
        seen.add(root)
        deduped.append(root)
    return deduped


def _find_windows_app_exe(frontend_dir: Path, rust_target: Optional[str], debug_mode: bool) -> Path:
    preferred_names = [
        f"{WINDOWS_APP_NAME}.exe",
        f"{APP_NAME}.exe",
        f"{LEGACY_APP_NAME}.exe",
        "groundstation_frontend.exe",
    ]
    search_roots = _windows_bundle_search_roots(frontend_dir, rust_target, debug_mode)

    for root in search_roots:
        if not root.exists():
            continue
        for name in preferred_names:
            for candidate in root.rglob(name):
                if _is_probable_windows_installer(candidate):
                    continue
                return candidate

    raise FileNotFoundError(
        f"Could not find Windows app executable after bundle. Looked for {preferred_names} under: "
        + ", ".join(str(p) for p in search_roots)
    )


def _linux_architecture(rust_target: Optional[str]) -> tuple[str, str]:
    target = (rust_target or "").lower()
    if "aarch64" in target or "arm64" in target:
        return "arm64", "aarch64"
    if "armv7" in target or "armhf" in target:
        return "armhf", "armv7hl"
    return "amd64", "x86_64"


def _read_workspace_description(repo_root: Path) -> str:
    cargo_toml = repo_root / "Cargo.toml"
    raw = cargo_toml.read_text(encoding="utf-8")
    if tomllib is not None:
        data = tomllib.loads(raw)
        desc = data.get("workspace", {}).get("package", {}).get("description")
        if isinstance(desc, str) and desc.strip():
            return desc.strip()
    m = re.search(r'description\s*=\s*"([^"]+)"', raw)
    if m:
        return m.group(1)
    return "UBSEDS GroundStation"


def _find_linux_app_binary(frontend_dir: Path, rust_target: Optional[str], debug_mode: bool) -> Path:
    preferred_names = [
        LINUX_PACKAGE_NAME,
        APP_NAME,
        LEGACY_APP_NAME,
        "groundstation_frontend",
    ]
    target_root = _target_root(frontend_dir)
    desktop_profile = "desktop-debug" if debug_mode else "desktop-release"
    effective_target = rust_target or _default_rust_target_for_frontend("linux")
    profile = "debug" if debug_mode else "release"
    pkg_name = _frontend_package_name(frontend_dir)
    search_roots: list[Path] = []
    search_roots.append(_dx_out_root(frontend_dir) / pkg_name / profile / "linux" / "app")
    if effective_target:
        search_roots.append(target_root / effective_target / desktop_profile)
    search_roots.append(target_root / desktop_profile)
    search_roots.append(dist_dir(frontend_dir))

    for root in search_roots:
        if not root.exists():
            continue
        for name in preferred_names:
            for candidate in root.rglob(name):
                if candidate.is_file() and candidate.suffix.lower() not in {".deb", ".rpm", ".appimage"}:
                    return candidate

    raise FileNotFoundError(
        f"Could not find Linux app binary after bundle. Looked for {preferred_names} under: "
        + ", ".join(str(p) for p in search_roots)
    )


def _linux_appstream_id(frontend_dir: Path) -> str:
    # AppStream DNS domains must be lowercase. This projection does not change
    # Dioxus/runtime identifiers or application/desktop/icon contents.
    identifier = _bundle_identifier(frontend_dir).lower()
    if not re.fullmatch(r"[a-z0-9_-]+(?:\.[a-z0-9_-]+){2,}", identifier):
        raise ValueError("Dioxus identifier cannot be projected to a valid AppStream ID")
    return identifier


def _linux_desktop_filename(frontend_dir: Path, appimage_mode: bool) -> str:
    name = _linux_appstream_id(frontend_dir) if appimage_mode else LINUX_PACKAGE_NAME
    return name + ".desktop"


def _write_linux_appstream_metadata(frontend_dir: Path, pkg_root: Path, desktop_name: str) -> None:
    repo_root = _workspace_root(frontend_dir)
    package = _load_toml_file(repo_root / "Cargo.toml").get("package", {})
    description = _read_workspace_description(repo_root)
    project_url = package.get("homepage") or package.get("repository")
    if not isinstance(project_url, str) or not project_url.startswith("https://"):
        raise ValueError("AppStream metadata requires the existing HTTPS project URL")
    project_license = package.get("license")
    if not project_license:
        license_path = package.get("license-file")
        if not isinstance(license_path, str):
            raise ValueError("AppStream metadata requires the existing project license")
        license_text = (repo_root / license_path).read_text(encoding="utf-8")
        if license_text.startswith("GNU GENERAL PUBLIC LICENSE\nVersion 2,"):
            project_license = "GPL-2.0-only"
        else:
            raise ValueError("Add an explicit SPDX package.license for this existing license-file")
    identifier = _linux_appstream_id(frontend_dir)
    summary = description.rstrip(".")
    if len(summary) > 80:
        summary = summary[:80].rsplit(" ", 1)[0]
    component = ET.Element("component", {"type": "desktop-application"})
    for name, text in [
        ("id", identifier),
        # Applies only to this newly generated metadata, not project code.
        ("metadata_license", "CC0-1.0"),
        ("project_license", project_license),
        ("name", WINDOWS_APP_NAME),
        ("summary", summary),
    ]:
        ET.SubElement(component, name).text = text
    ET.SubElement(ET.SubElement(component, "description"), "p").text = description
    ET.SubElement(component, "url", {"type": "homepage"}).text = project_url
    ET.SubElement(component, "launchable", {"type": "desktop-id"}).text = desktop_name
    ET.SubElement(ET.SubElement(component, "provides"), "binary").text = LINUX_PACKAGE_NAME
    ET.SubElement(ET.SubElement(component, "developer", {"id": "edu.buffalo.seds"}), "name").text = "UB SEDS"
    ET.SubElement(component, "content_rating", {"type": "oars-1.1"})
    ET.indent(component)
    metadata = pkg_root / "usr" / "share" / "metainfo" / (identifier + ".appdata.xml")
    metadata.parent.mkdir(parents=True, exist_ok=True)
    metadata.write_bytes(ET.tostring(component, encoding="utf-8", xml_declaration=True) + b"\n")


GSREPLAY_MEDIA_TYPE = "application/vnd.seds.gsreplay+zip"


def _write_linux_mime_package(pkg_root: Path) -> None:
    """shared-mime-info type for .gsreplay replay bundles (docs/replay-bundle.md).

    Package triggers (dpkg, rpm) run update-mime-database for this directory.
    """
    xml = "\n".join([
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">',
        f'  <mime-type type="{GSREPLAY_MEDIA_TYPE}">',
        "    <comment>Ground Station replay</comment>",
        '    <sub-class-of type="application/zip"/>',
        '    <glob pattern="*.gsreplay"/>',
        '    <generic-icon name="package-x-generic"/>',
        "  </mime-type>",
        "</mime-info>",
        "",
    ])
    target = pkg_root / "usr" / "share" / "mime" / "packages" / f"{LINUX_PACKAGE_NAME}.xml"
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(xml, encoding="utf-8")


def _stage_linux_app_payload(
        frontend_dir: Path,
        rust_target: Optional[str],
        debug_mode: bool,
        *,
        appimage_mode: bool = False,
) -> tuple[tempfile.TemporaryDirectory, Path]:
    app_bin = _find_linux_app_binary(frontend_dir, rust_target, debug_mode)
    source_dir = app_bin.parent
    print(f"Staging Linux package payload from: {source_dir}")

    temp_dir = tempfile.TemporaryDirectory(prefix="gs26-linux-pkg-")
    pkg_root = Path(temp_dir.name) / "pkgroot"
    if appimage_mode:
        app_dir = pkg_root / "usr" / "bin"
        staged_bin = app_dir / LINUX_PACKAGE_NAME
    else:
        app_dir = pkg_root / "opt" / LINUX_PACKAGE_NAME
        staged_bin = app_dir / LINUX_PACKAGE_NAME
    app_dir.mkdir(parents=True, exist_ok=True)

    for item in sorted(source_dir.iterdir()):
        if item.is_dir():
            shutil.copytree(item, app_dir / item.name, dirs_exist_ok=True)
            continue
        if item.suffix.lower() in {".deb", ".rpm", ".appimage", ".pdb"}:
            continue
        if item == app_bin:
            shutil.copy2(item, staged_bin)
        else:
            shutil.copy2(item, app_dir / item.name)

    public_dir = frontend_dir / "dist" / "public"
    if public_dir.exists():
        for item in sorted(public_dir.iterdir()):
            target = app_dir / item.name
            if item.is_dir():
                shutil.copytree(item, target, dirs_exist_ok=True)
            else:
                shutil.copy2(item, target)

    bin_dir = pkg_root / "usr" / "bin"
    bin_dir.mkdir(parents=True, exist_ok=True)
    if not appimage_mode:
        launcher = bin_dir / LINUX_PACKAGE_NAME
        launcher.write_text(
            "\n".join([
                "#!/bin/sh",
                f'exec "/opt/{LINUX_PACKAGE_NAME}/{LINUX_PACKAGE_NAME}" "$@"',
                "",
            ]),
            encoding="utf-8",
        )
        launcher.chmod(0o755)

    applications_dir = pkg_root / "usr" / "share" / "applications"
    applications_dir.mkdir(parents=True, exist_ok=True)
    desktop_name = _linux_desktop_filename(frontend_dir, appimage_mode)
    desktop_file = applications_dir / desktop_name
    description = _read_workspace_description(_workspace_root(frontend_dir))
    desktop_file.write_text(
        "\n".join([
            "[Desktop Entry]",
            "Type=Application",
            f"Name={WINDOWS_APP_NAME}",
            f"Comment={description}",
            # %f: a replay opened from the file manager (src/opened_file.rs).
            f"Exec={LINUX_PACKAGE_NAME} %f",
            f"Icon={LINUX_PACKAGE_NAME}",
            "Terminal=false",
            "Categories=Utility;",
            f"MimeType={GSREPLAY_MEDIA_TYPE};",
            "",
        ]),
        encoding="utf-8",
    )
    _write_linux_mime_package(pkg_root)

    pixmap_icon_src = frontend_dir / "icons" / "icon.png"
    sized_icon_src = frontend_dir / "icons" / "256x256.png"
    if not pixmap_icon_src.exists():
        pixmap_icon_src = frontend_dir / "assets" / "icon.png"
    if not sized_icon_src.exists():
        sized_icon_src = pixmap_icon_src

    # AppImage discovery uses the sized hicolor icon. A duplicate in pixmaps
    # has no size in its path and linuxdeploy warns while scanning it.
    if pixmap_icon_src.exists() and not appimage_mode:
        pixmaps_dir = pkg_root / "usr" / "share" / "pixmaps"
        pixmaps_dir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(pixmap_icon_src, pixmaps_dir / f"{LINUX_PACKAGE_NAME}.png")

    if sized_icon_src.exists():
        icons_dir = pkg_root / "usr" / "share" / "icons" / "hicolor" / "256x256" / "apps"
        icons_dir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(sized_icon_src, icons_dir / f"{LINUX_PACKAGE_NAME}.png")

    _write_linux_appstream_metadata(frontend_dir, pkg_root, desktop_name)
    return temp_dir, pkg_root


def _linux_pkg_arch(rust_target: Optional[str]) -> str:
    target = (rust_target or "").lower()
    if "aarch64" in target or "arm64" in target:
        return "aarch64"
    if "armv7" in target or "armhf" in target:
        return "armv7h"
    return "x86_64"


def _flatpak_arch(rust_target: Optional[str]) -> str:
    target = (rust_target or "").lower()
    if "aarch64" in target or "arm64" in target:
        return "aarch64"
    if "armv7" in target or "armhf" in target:
        return "arm"
    return "x86_64"


def _resolve_linuxdeploy() -> Optional[Path]:
    # Prefer an explicitly prepared native tool (including the checksum-pinned
    # CI tool) over a different or stale downloader's home-directory cache.
    binary = _which_in_path("linuxdeploy", os.environ.get("PATH", ""))
    if binary is not None:
        return Path(binary)
    arch = "aarch64" if platform.machine().lower() in {"aarch64", "arm64"} else "x86_64"
    cache_candidate = Path.home() / ".cache" / "tauri" / f"linuxdeploy-{arch}.AppImage"
    if cache_candidate.is_file():
        return cache_candidate
    return None


def _clone_tree(src: Path, dst: Path) -> None:
    if dst.exists():
        shutil.rmtree(dst)
    shutil.copytree(src, dst)


def _stage_windows_app_payload(
        frontend_dir: Path,
        rust_target: Optional[str],
        debug_mode: bool,
) -> tuple[tempfile.TemporaryDirectory, Path, Path]:
    app_exe = _find_windows_app_exe(frontend_dir, rust_target, debug_mode)
    source_dir = app_exe.parent
    print(f"Staging Windows installer payload from: {source_dir}")
    temp_dir = tempfile.TemporaryDirectory(prefix="gs26-win-installer-")
    stage_dir = Path(temp_dir.name) / "payload"
    stage_dir.mkdir(parents=True, exist_ok=True)

    for item in sorted(source_dir.iterdir()):
        if item == app_exe:
            shutil.copy2(item, stage_dir / f"{WINDOWS_APP_NAME}.exe")
            continue
        if _is_probable_windows_installer(item):
            continue
        if item.is_dir():
            shutil.copytree(item, stage_dir / item.name, dirs_exist_ok=True)
            continue
        if item.suffix.lower() == ".pdb":
            continue
        shutil.copy2(item, stage_dir / item.name)

    public_dir = frontend_dir / "dist" / "public"
    if public_dir.exists():
        for item in sorted(public_dir.iterdir()):
            target = stage_dir / item.name
            if item.is_dir():
                shutil.copytree(item, target, dirs_exist_ok=True)
            else:
                shutil.copy2(item, target)

    app_icons = stage_dir / "app-icons"
    app_icons.mkdir(exist_ok=True)
    catalog = json.loads((frontend_dir / "icons/app-icons.json").read_text(encoding="utf-8"))
    for entry in catalog["icons"]:
        icon_id = entry["id"]
        if not re.fullmatch(r"[a-z0-9_-]+", icon_id):
            raise ValueError("Invalid app icon identifier")
        shutil.copy2(frontend_dir / "icons" / "app" / icon_id / "icon.ico", app_icons / f"{icon_id}.ico")

    staged_exe = stage_dir / f"{WINDOWS_APP_NAME}.exe"
    if not staged_exe.exists():
        raise FileNotFoundError(f"Staged Windows app executable missing: {staged_exe}")

    return temp_dir, stage_dir, staged_exe


WINDOWS_GSREPLAY_PROGID = "UBSEDS.GroundStation.Replay"


def _write_windows_nsis_script(
        script_path: Path,
        stage_dir: Path,
        icon_path: Path,
        installer_path: Path,
) -> None:
    # Keep this generated NSIS block as explicit lines. The registry/path entries
    # must stay on one physical line or NSIS reports an unterminated string.
    script = "\n".join([
        "Unicode True",
        "SetCompressor /SOLID lzma",
        '!include "MUI2.nsh"',
        f'!include "{Path(__file__).resolve().parent / "platform/windows/shortcut-uninstall.nsh"}"',
        "",
        f'Name "{WINDOWS_APP_NAME}"',
        f'OutFile "{installer_path}"',
        f'InstallDir "$LOCALAPPDATA\\{WINDOWS_APP_NAME}"',
        f'InstallDirRegKey HKCU "Software\\UBSEDS\\{WINDOWS_APP_NAME}" "InstallDir"',
        "RequestExecutionLevel user",
        'BrandingText "UBSEDS"',
        "",
        "!define MUI_ABORTWARNING",
        f'!define MUI_ICON "{icon_path}"',
        f'!define MUI_UNICON "{icon_path}"',
        "",
        "!insertmacro MUI_PAGE_WELCOME",
        "!insertmacro MUI_PAGE_DIRECTORY",
        "!insertmacro MUI_PAGE_INSTFILES",
        "!insertmacro MUI_PAGE_FINISH",
        "!insertmacro MUI_UNPAGE_CONFIRM",
        "!insertmacro MUI_UNPAGE_INSTFILES",
        '!insertmacro MUI_LANGUAGE "English"',
        "",
        'Section "Install"',
        '  SetOutPath "$INSTDIR"',
        f'  File /r "{stage_dir}\\*"',
        '  WriteUninstaller "$INSTDIR\\Uninstall.exe"',
        "",
        f'  CreateDirectory "$SMPROGRAMS\\{WINDOWS_APP_NAME}"',
        # Capture links with native NSIS, including the installer's exact working directory.
        # The byte-identical templates let the app preserve any user-edited shortcut.
        '  FindFirst $0 $1 "$INSTDIR\\app-icons\\*.ico"',
        'icons_loop:',
        '  StrCmp $1 "" icons_done',
        '  StrCpy $2 $1 -4',
        '  IfFileExists "$INSTDIR\\app-icons\\$2.lnk" next_icon 0',
        '  StrCpy $3 "$INSTDIR\\app-icons\\$1"',
        '  StrCmp $2 "station" 0 +2',
        f'    StrCpy $3 "$INSTDIR\\{WINDOWS_APP_NAME}.exe"',
        f'  CreateShortCut "$INSTDIR\\app-icons\\$2.lnk" "$INSTDIR\\{WINDOWS_APP_NAME}.exe" "" "$3" 0',
        'next_icon:',
        '  FindNext $0 $1',
        '  Goto icons_loop',
        'icons_done:',
        '  FindClose $0',
        '  FileOpen $0 "$INSTDIR\\app-icons\\menu.path" w',
        f'  FileWriteUTF16LE $0 "$SMPROGRAMS\\{WINDOWS_APP_NAME}\\{WINDOWS_APP_NAME}.lnk"',
        '  FileClose $0',
        # CopyFileW takes an exact destination and a fail-if-exists flag. Preserve existing links.
        f'  System::Call \'kernel32::CopyFileW(w "$INSTDIR\\app-icons\\station.lnk", '
        f'w "$SMPROGRAMS\\{WINDOWS_APP_NAME}\\{WINDOWS_APP_NAME}.lnk", i 1)i\'',
        f'  CreateShortcut "$SMPROGRAMS\\{WINDOWS_APP_NAME}\\Uninstall {WINDOWS_APP_NAME}.lnk" '
        f'"$INSTDIR\\Uninstall.exe"',
        "",
        f'  WriteRegStr HKCU "Software\\UBSEDS\\{WINDOWS_APP_NAME}" "InstallDir" "$INSTDIR"',
        f'  WriteRegStr HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{WINDOWS_APP_NAME}" '
        f'"DisplayName" "{WINDOWS_APP_NAME}"',
        f'  WriteRegStr HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{WINDOWS_APP_NAME}" '
        f'"DisplayIcon" "$INSTDIR\\{WINDOWS_APP_NAME}.exe"',
        f'  WriteRegStr HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{WINDOWS_APP_NAME}" '
        f'"UninstallString" "$INSTDIR\\Uninstall.exe"',
        f'  WriteRegStr HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{WINDOWS_APP_NAME}" '
        f'"InstallLocation" "$INSTDIR"',
        f'  WriteRegDWORD HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{WINDOWS_APP_NAME}" '
        f'"NoModify" 1',
        f'  WriteRegDWORD HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{WINDOWS_APP_NAME}" '
        f'"NoRepair" 1',
        "",
        # Replay bundles open in the app (docs/replay-bundle.md, src/opened_file.rs).
        f'  WriteRegStr HKCU "Software\\Classes\\.gsreplay" "" "{WINDOWS_GSREPLAY_PROGID}"',
        f'  WriteRegStr HKCU "Software\\Classes\\.gsreplay" "Content Type" "{GSREPLAY_MEDIA_TYPE}"',
        f'  WriteRegStr HKCU "Software\\Classes\\{WINDOWS_GSREPLAY_PROGID}" "" "Ground Station replay"',
        f'  WriteRegStr HKCU "Software\\Classes\\{WINDOWS_GSREPLAY_PROGID}\\DefaultIcon" "" '
        f'"$INSTDIR\\{WINDOWS_APP_NAME}.exe,0"',
        f'  WriteRegStr HKCU "Software\\Classes\\{WINDOWS_GSREPLAY_PROGID}\\shell\\open\\command" "" '
        f'\'"$INSTDIR\\{WINDOWS_APP_NAME}.exe" "%1"\'',
        '  System::Call \'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)\'',
        "SectionEnd",
        "",
        'Section "Uninstall"',
        f'  Push "$SMPROGRAMS\\{WINDOWS_APP_NAME}\\{WINDOWS_APP_NAME}.lnk"',
        '  Call un.RemoveInstalledMenuLink',
        f'  Delete "$SMPROGRAMS\\{WINDOWS_APP_NAME}\\Uninstall {WINDOWS_APP_NAME}.lnk"',
        f'  RMDir "$SMPROGRAMS\\{WINDOWS_APP_NAME}"',
        '  RMDir /r "$INSTDIR"',
        f'  DeleteRegKey HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{WINDOWS_APP_NAME}"',
        f'  DeleteRegKey HKCU "Software\\UBSEDS\\{WINDOWS_APP_NAME}"',
        f'  DeleteRegKey HKCU "Software\\Classes\\{WINDOWS_GSREPLAY_PROGID}"',
        '  DeleteRegValue HKCU "Software\\Classes\\.gsreplay" ""',
        '  DeleteRegValue HKCU "Software\\Classes\\.gsreplay" "Content Type"',
        '  DeleteRegKey /ifempty HKCU "Software\\Classes\\.gsreplay"',
        "SectionEnd",
    ])
    script_path.write_text(script, encoding="utf-8")


def _write_windows_uninstall_script(script_path: Path) -> None:
    script = f"""
$ErrorActionPreference = "Stop"
$appName = "{WINDOWS_APP_NAME}"
$installDir = Split-Path -Parent $MyInvocation.MyCommand.Path

$startMenuDir = Join-Path ([Environment]::GetFolderPath("Programs")) $appName
$desktopShortcut = Join-Path ([Environment]::GetFolderPath("Desktop")) "$appName.lnk"
$iconDir = Join-Path $installDir "app-icons"
$ownedHashes = @()
if (Test-Path -LiteralPath $iconDir -PathType Container) {{
    $ownedHashes = @(Get-ChildItem -LiteralPath $iconDir -Filter "*.lnk" -File | Get-FileHash | ForEach-Object Hash)
}}
foreach ($shortcut in @((Join-Path $startMenuDir "$appName.lnk"), $desktopShortcut)) {{
    if ((Test-Path -LiteralPath $shortcut -PathType Leaf) -and $ownedHashes -contains (Get-FileHash -LiteralPath $shortcut).Hash) {{
        Remove-Item -LiteralPath $shortcut -Force
    }}
}}
if ((Test-Path -LiteralPath $startMenuDir) -and -not (Get-ChildItem -LiteralPath $startMenuDir -Force)) {{
    Remove-Item -LiteralPath $startMenuDir
}}

$uninstallKey = "HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\$appName"
if (Test-Path $uninstallKey) {{
    Remove-Item $uninstallKey -Recurse -Force
}}

$vendorKey = "HKCU:\\Software\\UBSEDS\\$appName"
if (Test-Path $vendorKey) {{
    Remove-Item $vendorKey -Recurse -Force
}}

Set-Location ([System.IO.Path]::GetTempPath())
Remove-Item $installDir -Recurse -Force
""".strip()
    script_path.write_text(script, encoding="utf-8")


def _write_windows_install_script(script_path: Path) -> None:
    # Keep this generated PowerShell block as explicit lines. The path and
    # registry commands must stay on one physical line for reliable execution.
    script = "\n".join([
        '$ErrorActionPreference = "Stop"',
        '$logPath = Join-Path $env:TEMP "gs26-install.log"',
        'function Write-InstallLog($message) { Add-Content -Path $logPath -Value ("[{0}] {1}" -f (Get-Date -Format '
        '"s"), $message) }',
        'Write-InstallLog "install.ps1 started"',
        "Add-Type -AssemblyName System.Windows.Forms",
        "",
        f'$appName = "{WINDOWS_APP_NAME}"',
        "$defaultInstallDir = Join-Path $env:LOCALAPPDATA $appName",
        '$zipPath = Join-Path $PSScriptRoot "payload.zip"',
        "$folderDialog = New-Object System.Windows.Forms.FolderBrowserDialog",
        '$folderDialog.Description = "Choose install folder for $appName"',
        "$folderDialog.SelectedPath = $defaultInstallDir",
        'Write-InstallLog ("showing folder picker with default path: " + $defaultInstallDir)',
        "$dialogResult = $folderDialog.ShowDialog()",
        'if ($dialogResult -ne [System.Windows.Forms.DialogResult]::OK -or [string]::IsNullOrWhiteSpace('
        '$folderDialog.SelectedPath)) {',
        '    Write-InstallLog "installation cancelled from folder picker"',
        '    throw "Installation cancelled"',
        "}",
        "$installDir = $folderDialog.SelectedPath",
        '$uninstallScript = Join-Path $installDir "uninstall.ps1"',
        f'$exePath = Join-Path $installDir "{WINDOWS_APP_NAME}.exe"',
        '$startMenuDir = Join-Path ([Environment]::GetFolderPath("Programs")) $appName',
        '$desktopShortcut = Join-Path ([Environment]::GetFolderPath("Desktop")) "$appName.lnk"',
        "",
        'Write-InstallLog ("installing to: " + $installDir)',
        "New-Item -ItemType Directory -Force -Path $installDir | Out-Null",
        "Expand-Archive -LiteralPath $zipPath -DestinationPath $installDir -Force",
        "",
        "try {",
        "    $wsh = New-Object -ComObject WScript.Shell",
        "    New-Item -ItemType Directory -Force -Path $startMenuDir | Out-Null",
        '    $iconDir = Join-Path $installDir "app-icons"',
        '    foreach ($ico in (Get-ChildItem -LiteralPath $iconDir -Filter "*.ico" -File)) {',
        '        $templatePath = Join-Path $iconDir ($ico.BaseName + ".lnk")',
        '        if (Test-Path -LiteralPath $templatePath) { continue }',
        '        $template = $wsh.CreateShortcut($templatePath)',
        '        $template.TargetPath = $exePath',
        '        $template.WorkingDirectory = $installDir',
        '        $template.IconLocation = if ($ico.BaseName -eq "station") { $exePath } else { $ico.FullName }',
        '        $template.Save()',
        '    }',
        '    $startLink = Join-Path $startMenuDir "$appName.lnk"',
        '    [IO.File]::WriteAllText((Join-Path $iconDir "menu.path"), $startLink, [Text.Encoding]::Unicode)',
        '    [IO.File]::WriteAllText((Join-Path $iconDir "desktop.path"), $desktopShortcut, [Text.Encoding]::Unicode)',
        '    $defaultLink = Join-Path $iconDir "station.lnk"',
        '    foreach ($installedLink in @($startLink, $desktopShortcut)) {',
        '        if (-not (Test-Path -LiteralPath $installedLink)) {',
        '            Copy-Item -LiteralPath $defaultLink -Destination $installedLink',
        '        }',
        '    }',
        "} catch {",
        '    $warning = "The application was installed. Windows could not create its shortcuts. You can open $exePath directly."',
        '    Write-InstallLog $warning',
        '    [void][System.Windows.Forms.MessageBox]::Show($warning, $appName)',
        "}",
        "",
        'New-Item -Path "HKCU:\\Software\\UBSEDS\\$appName" -Force | Out-Null',
        'Set-ItemProperty -Path "HKCU:\\Software\\UBSEDS\\$appName" -Name "InstallDir" -Value $installDir',
        "",
        'New-Item -Path "HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\$appName" -Force | Out-Null',
        'Set-ItemProperty -Path "HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\$appName" -Name '
        '"DisplayName" -Value $appName',
        'Set-ItemProperty -Path "HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\$appName" -Name '
        '"DisplayIcon" -Value $exePath',
        'Set-ItemProperty -Path "HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\$appName" -Name '
        '"InstallLocation" -Value $installDir',
        'Set-ItemProperty -Path "HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\$appName" -Name '
        '"UninstallString" -Value ("powershell.exe -ExecutionPolicy Bypass -File `"" + $uninstallScript + "`"")',
        'Set-ItemProperty -Path "HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\$appName" -Name '
        '"NoModify" -Type DWord -Value 1',
        'Set-ItemProperty -Path "HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\$appName" -Name '
        '"NoRepair" -Type DWord -Value 1',
        'Write-InstallLog "install.ps1 completed successfully"',
    ])
    script_path.write_text(script, encoding="utf-8")


def _write_windows_iexpress_sed(
        sed_path: Path,
        source_dir: Path,
        installer_path: Path,
) -> None:
    sed = f"""
[Version]
Class=IEXPRESS
SEDVersion=3

[Options]
PackagePurpose=InstallApp
ShowInstallProgramWindow=1
HideExtractAnimation=0
UseLongFileName=1
InsideCompressed=1
CAB_FixedSize=0
CAB_ResvCodeSigning=0
RebootMode=N
InstallPrompt=%InstallPrompt%
DisplayLicense=%DisplayLicense%
FinishMessage=%FinishMessage%
TargetName=%TargetName%
FriendlyName=%FriendlyName%
AppLaunched=%AppLaunched%
PostInstallCmd=<None>
AdminQuietInstCmd=%AdminQuietInstCmd%
UserQuietInstCmd=%UserQuietInstCmd%
SourceFiles=SourceFiles

[Strings]
InstallPrompt=Do you want to install {WINDOWS_APP_NAME}?
DisplayLicense=
FinishMessage={WINDOWS_APP_NAME} installation completed.
TargetName={installer_path}
FriendlyName={WINDOWS_APP_NAME} Installer
AppLaunched=cmd.exe /c powershell.exe -NoProfile -ExecutionPolicy Bypass -STA -File install.ps1
AdminQuietInstCmd=cmd.exe /c powershell.exe -NoProfile -ExecutionPolicy Bypass -STA -File install.ps1
UserQuietInstCmd=cmd.exe /c powershell.exe -NoProfile -ExecutionPolicy Bypass -STA -File install.ps1
FILE0="payload.zip"
FILE1="install.ps1"

[SourceFiles]
SourceFiles0={source_dir}\\

[SourceFiles0]
%FILE0%=
%FILE1%=
""".strip()
    sed_path.write_text(sed, encoding="utf-8")


def build_manual_windows_installer(
        frontend_dir: Path,
        rust_target: Optional[str],
        debug_mode: bool,
) -> Path:
    makensis = _resolve_makensis()
    iexpress = _resolve_iexpress()
    if makensis is None and iexpress is None:
        raise FileNotFoundError(
            "Neither NSIS makensis nor Windows IExpress was found, so the Windows installer cannot be built."
        )

    icon_path = frontend_dir / "assets" / "icon.ico"
    if not icon_path.exists():
        raise FileNotFoundError(f"Windows installer icon not found: {icon_path}")

    dist = dist_dir(frontend_dir)
    dist.mkdir(parents=True, exist_ok=True)
    installer_path = dist / _windows_installer_name()

    cleanup_windows_installer_artifacts(frontend_dir)
    if installer_path.exists():
        print(f"Removing existing Windows installer artifact: {installer_path.name}")
        _remove_path(installer_path)

    temp_dir, stage_dir, _staged_exe = _stage_windows_app_payload(frontend_dir, rust_target, debug_mode)
    try:
        uninstall_script = stage_dir / "uninstall.ps1"
        _write_windows_uninstall_script(uninstall_script)

        if makensis is not None:
            script_path = Path(temp_dir.name) / "installer.nsi"
            _write_windows_nsis_script(script_path, stage_dir, icon_path, installer_path)
            run([makensis, str(script_path)], cwd=frontend_dir)
        else:
            source_dir = Path(temp_dir.name) / "iexpress-src"
            source_dir.mkdir(parents=True, exist_ok=True)
            payload_zip = source_dir / "payload.zip"
            install_script = source_dir / "install.ps1"
            _write_windows_install_script(install_script)
            shutil.make_archive(str(payload_zip.with_suffix("")), "zip", stage_dir)
            sed_path = Path(temp_dir.name) / "installer.sed"
            _write_windows_iexpress_sed(sed_path, source_dir, installer_path)
            run([iexpress, "/N", str(sed_path)], cwd=frontend_dir)
    finally:
        temp_dir.cleanup()

    if not installer_path.exists():
        raise FileNotFoundError(f"Manual Windows installer was not created: {installer_path}")

    cleanup_windows_installer_artifacts(frontend_dir)
    print(f"✅ Windows installer created: {installer_path}")
    return installer_path


def _linux_tool_missing(message: str, required: bool) -> bool:
    """A packager's tool is missing: fail when the step was chosen by name, else warn and skip."""
    if required:
        raise RuntimeError(f"{message}; it was chosen with linux= / {linux_packages.ENV}. "
                           "Install it or leave this step out of the list.")
    print(f"Warning: {message}; skipping.", file=sys.stderr)
    return False


def build_manual_deb_package(
        frontend_dir: Path,
        rust_target: Optional[str],
        debug_mode: bool,
        required: bool = False,
) -> bool:
    dpkg_deb = _which_in_path("dpkg-deb", os.environ.get("PATH", ""))
    if dpkg_deb is None:
        return _linux_tool_missing("dpkg-deb not found for the .deb package", required)

    # Stale packages were removed before bundling. Preserve the packages just
    # created by the preceding packaging steps while adding this one.
    temp_dir, base_pkg_root = _stage_linux_app_payload(frontend_dir, rust_target, debug_mode)
    try:
        version = _read_frontend_version(frontend_dir)
        description = _read_workspace_description(_workspace_root(frontend_dir))
        deb_arch, _rpm_arch = _linux_architecture(rust_target)
        dist = dist_dir(frontend_dir)
        dist.mkdir(parents=True, exist_ok=True)

        deb_pkg_root = Path(temp_dir.name) / "deb-root"
        _clone_tree(base_pkg_root, deb_pkg_root)
        control = "\n".join([
            f"Package: {LINUX_PACKAGE_NAME}",
            f"Version: {version}",
            "Section: utils",
            "Priority: optional",
            f"Architecture: {deb_arch}",
            "Maintainer: UBSEDS",
            "Depends: libwebkit2gtk-4.1-0, gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, gstreamer1.0-plugins-bad, gstreamer1.0-libav",
            f"Description: {description}",
            "",
        ])
        debian_dir = deb_pkg_root / "DEBIAN"
        debian_dir.mkdir(parents=True, exist_ok=True)
        (debian_dir / "control").write_text(control, encoding="utf-8")
        deb_path = dist / f"{APP_NAME}_{deb_arch}.deb"
        run([str(dpkg_deb), "--build", "--root-owner-group", str(deb_pkg_root), str(deb_path)], cwd=frontend_dir)
        print(f"✅ Linux deb created: {deb_path}")
    finally:
        temp_dir.cleanup()
    return True


def build_manual_rpm_package(
        frontend_dir: Path,
        rust_target: Optional[str],
        debug_mode: bool,
        required: bool = False,
) -> bool:
    rpmbuild = _which_in_path("rpmbuild", os.environ.get("PATH", ""))
    if rpmbuild is None:
        return _linux_tool_missing("rpmbuild not found for the .rpm package", required)

    temp_dir, base_pkg_root = _stage_linux_app_payload(frontend_dir, rust_target, debug_mode)
    try:
        version = _read_frontend_version(frontend_dir)
        description = _read_workspace_description(_workspace_root(frontend_dir))
        repo_url = "https://github.com/University-at-Buffalo-SEDS/GroundStation26"
        _deb_arch, rpm_arch = _linux_architecture(rust_target)
        dist = dist_dir(frontend_dir)
        dist.mkdir(parents=True, exist_ok=True)

        rpm_pkg_root = Path(temp_dir.name) / "rpm-root"
        _clone_tree(base_pkg_root, rpm_pkg_root)
        rpm_root = Path(temp_dir.name) / "rpmbuild"
        for dirname in ["BUILD", "BUILDROOT", "RPMS", "SOURCES", "SPECS", "SRPMS"]:
            (rpm_root / dirname).mkdir(parents=True, exist_ok=True)

        spec_path = rpm_root / "SPECS" / f"{LINUX_PACKAGE_NAME}.spec"
        spec_path.write_text(
            "\n".join([
                f"Name: {LINUX_PACKAGE_NAME}",
                f"Version: {version}",
                "Release: 1%{?dist}",
                f"Summary: {WINDOWS_APP_NAME}",
                "License: LicenseRef-UBSEDS",
                f"URL: {repo_url}",
                f"BuildArch: {rpm_arch}",
                "AutoReqProv: no",
                "",
                "%description",
                description,
                "",
                "%install",
                "rm -rf %{buildroot}",
                "mkdir -p %{buildroot}",
                f"cp -a \"{rpm_pkg_root}\"/. %{{buildroot}}/",
                "",
                "%files",
                f"/usr/bin/{LINUX_PACKAGE_NAME}",
                f"/opt/{LINUX_PACKAGE_NAME}",
                f"/usr/share/applications/{LINUX_PACKAGE_NAME}.desktop",
                f"/usr/share/pixmaps/{LINUX_PACKAGE_NAME}.png",
                f"/usr/share/icons/hicolor/256x256/apps/{LINUX_PACKAGE_NAME}.png",
                f"/usr/share/metainfo/{_linux_appstream_id(frontend_dir)}.appdata.xml",
                f"/usr/share/mime/packages/{LINUX_PACKAGE_NAME}.xml",
                "",
            ]),
            encoding="utf-8",
        )
        run(
            [
                str(rpmbuild),
                "-bb",
                str(spec_path),
                "--define",
                f"_topdir {rpm_root}",
                "--define",
                "_build_id_links none",
            ],
            cwd=frontend_dir,
        )
        built_rpms = sorted((rpm_root / "RPMS" / rpm_arch).glob("*.rpm"))
        if not built_rpms:
            raise FileNotFoundError(f"Manual Linux rpm was not created under {(rpm_root / 'RPMS' / rpm_arch)}")
        rpm_path = dist / f"{APP_NAME}_{rpm_arch}.rpm"
        shutil.copy2(built_rpms[-1], rpm_path)
        print(f"✅ Linux rpm created: {rpm_path}")
    finally:
        temp_dir.cleanup()
    return True


def build_manual_appimage(
        frontend_dir: Path,
        rust_target: Optional[str],
        debug_mode: bool,
        required: bool = False,
) -> bool:
    linuxdeploy = _resolve_linuxdeploy()
    if linuxdeploy is None:
        return _linux_tool_missing("linuxdeploy not found for the AppImage", required)

    temp_dir, base_pkg_root = _stage_linux_app_payload(
        frontend_dir,
        rust_target,
        debug_mode,
        appimage_mode=True,
    )
    try:
        appdir = Path(temp_dir.name) / "AppDir"
        appdir.mkdir(parents=True, exist_ok=True)
        for item in sorted(base_pkg_root.iterdir()):
            target = appdir / item.name
            if item.is_dir():
                shutil.copytree(item, target, dirs_exist_ok=True)
            else:
                shutil.copy2(item, target)

        env = os.environ.copy()
        env["APPIMAGE_EXTRACT_AND_RUN"] = "1"
        # Skip the online AppStream lint so offline builds still package.
        env.setdefault("LDAI_NO_APPSTREAM", "1")
        desktop_file = appdir / "usr" / "share" / "applications" / _linux_desktop_filename(frontend_dir, True)
        icon_file = appdir / "usr" / "share" / "icons" / "hicolor" / "256x256" / "apps" / f"{LINUX_PACKAGE_NAME}.png"
        if not desktop_file.is_file() or not icon_file.is_file():
            raise FileNotFoundError("AppImage desktop and owned hicolor icon must be staged first")
        run(
            [
                str(linuxdeploy),
                "--appdir",
                str(appdir),
                "--desktop-file",
                str(desktop_file),
                # The icon is already owned by AppDir. Passing it as an
                # external file asks dpkg-query to attribute our own artwork.
                "--output",
                "appimage",
            ],
            cwd=Path(temp_dir.name),
            env=env,
        )

        built = sorted(Path(temp_dir.name).glob("*.AppImage"))
        if not built:
            raise FileNotFoundError(f"Manual AppImage was not created under {temp_dir.name}")
        arch = _linux_pkg_arch(rust_target)
        dist = dist_dir(frontend_dir)
        dist.mkdir(parents=True, exist_ok=True)
        appimage_path = dist / f"{APP_NAME}_{arch}.AppImage"
        shutil.copy2(built[-1], appimage_path)
        print(f"✅ Linux AppImage created: {appimage_path}")
    finally:
        temp_dir.cleanup()
    return True


def _arch_payload_recipe(version: str, description: str, arch: str, pkg_root: Path) -> str:
    # Generator-owned prebuilt-payload recipe: no source/build/prepare/check stages.
    return "\n".join([
        f"pkgname={shlex.quote(LINUX_PACKAGE_NAME)}", f"pkgver={shlex.quote(version)}", "pkgrel=1",
        f"pkgdesc={shlex.quote(description)}", f"arch=({shlex.quote(arch)})",
        'url="https://github.com/University-at-Buffalo-SEDS/GroundStation26"',
        'license=("custom")', 'depends=("gtk3" "webkit2gtk-4.1")',
        "options=(!strip !debug)", "", "package() {",
        f'  cp -a {shlex.quote(str(pkg_root) + "/.")} "$pkgdir/"', "}", "",
    ])


def _validate_arch_payload_archive(archive: Path, payload: Path, version: str, arch: str) -> None:
    """Validate bytes, paths, modes and root ownership without extracting/running."""
    expected = {p.relative_to(payload).as_posix(): p for p in payload.rglob("*")}
    seen = set()
    metadata = {".BUILDINFO", ".MTREE", ".PKGINFO"}
    with tarfile.open(archive, "r:gz") as package:
        for member in package.getmembers():
            name = member.name.removeprefix("./").rstrip("/")
            if not name or name in seen or member.name.startswith("/") or ".." in Path(name).parts:
                raise RuntimeError(f"Invalid Arch archive path: {member.name}")
            seen.add(name)
            if member.uid != 0 or member.gid != 0:
                raise RuntimeError(f"Arch archive has non-root ownership: {name}")
            if name in metadata:
                if not member.isfile():
                    raise RuntimeError(f"Invalid Arch package metadata: {name}")
                continue
            original = expected.get(name)
            if original is None or stat.S_IMODE(original.lstat().st_mode) != member.mode:
                raise RuntimeError(f"Arch payload path/mode mismatch: {name}")
            if original.is_symlink():
                valid = member.issym() and member.linkname == os.readlink(original)
            elif original.is_dir():
                valid = member.isdir()
            else:
                stream = package.extractfile(member) if member.isfile() else None
                if stream is None:
                    valid = False
                else:
                    with stream, original.open("rb") as source:
                        valid = hashlib.file_digest(stream, "sha256").digest() == hashlib.file_digest(source, "sha256").digest()
            if not valid:
                raise RuntimeError(f"Arch payload contents/type mismatch: {name}")
        if seen != set(expected) | metadata:
            raise RuntimeError("Arch archive is missing payload or metadata")
        info = package.extractfile(".PKGINFO")
        if info is None:
            raise RuntimeError("Arch package metadata missing")
        fields = info.read().decode("utf-8").splitlines()
        for field in [f"pkgname = {LINUX_PACKAGE_NAME}", f"pkgver = {version}-1", f"arch = {arch}",
                      "depend = gtk3", "depend = webkit2gtk-4.1"]:
            if field not in fields:
                raise RuntimeError(f"Arch package metadata mismatch: {field}")


def build_manual_arch_package(
        frontend_dir: Path,
        rust_target: Optional[str],
        debug_mode: bool,
        required: bool = False,
) -> bool:
    tools = {name: _which_in_path(name, os.environ.get("PATH", ""))
             for name in ["makepkg", "fakeroot", "pacman"]}
    if any(path is None for path in tools.values()):
        missing = ", ".join(name for name, path in tools.items() if path is None)
        return _linux_tool_missing(f"Arch packaging tools unavailable ({missing})", required)
    makepkg = str(tools["makepkg"])
    if not re.search(r"^makepkg \(pacman\) 6\.0\.2$", run_capture([makepkg, "--version"], frontend_dir), re.MULTILINE):
        raise RuntimeError("Prebuilt Arch packaging supports qualified makepkg 6.0.2 only; internal -F requires review on other versions")

    temp_dir, base_pkg_root = _stage_linux_app_payload(frontend_dir, rust_target, debug_mode)
    try:
        version = _read_frontend_version(frontend_dir)
        description = _read_workspace_description(_workspace_root(frontend_dir))
        arch = _linux_pkg_arch(rust_target)
        build_root = Path(temp_dir.name) / "archpkg"
        src_root = build_root / "src"
        pkg_root = build_root / "pkgsrc"
        src_root.mkdir(parents=True, exist_ok=True)
        _clone_tree(base_pkg_root, pkg_root)

        pkgbuild = build_root / "PKGBUILD"
        pkgbuild.write_text(_arch_payload_recipe(version, description, arch, pkg_root), encoding="utf-8")
        # makepkg -F is its version-bound internal fakeroot package phase, ONLY
        # for the generated already-built payload above. Never use for sources.
        (build_root / "pkg").mkdir()
        database = build_root / "validation-db"
        (database / "local").mkdir(parents=True)
        # makepkg's official pacman -Qi metadata query initializes this empty
        # owned local database. A legacy database-upgrade pass is unnecessary.
        pacman_wrapper = build_root / "owned-pacman"
        pacman_wrapper.write_text("#!/bin/sh\nexec " + shlex.quote(str(tools["pacman"])) +
                                  " --dbpath " + shlex.quote(str(database)) + ' "$@"\n', encoding="utf-8")
        pacman_wrapper.chmod(0o755)
        dist = dist_dir(frontend_dir)
        dist.mkdir(parents=True, exist_ok=True)
        run([str(tools["fakeroot"]), "--", makepkg, "-F", "--force"], cwd=build_root,
            env={"PACMAN": str(pacman_wrapper), "PKGDEST": str(build_root), "BUILDDIR": str(build_root),
                 "PKGEXT": ".pkg.tar.gz"})

        built = sorted(build_root.glob(f"{LINUX_PACKAGE_NAME}-{version}-1-{arch}.pkg.tar.*"))
        if not built:
            raise FileNotFoundError(f"Manual Arch package was not created under {build_root}")
        built_pkg = built[-1]
        run([str(tools["pacman"]), "--dbpath", str(database), "-Qip", str(built_pkg)], cwd=build_root)
        _validate_arch_payload_archive(built_pkg, pkg_root, version, arch)
        built_name = built_pkg.name
        suffix_start = built_name.find(".pkg.tar.")
        built_suffix = built_name[suffix_start:] if suffix_start != -1 else "".join(built_pkg.suffixes[-3:])
        pkg_path = dist / f"{APP_NAME}_{arch}{built_suffix}"
        shutil.copy2(built_pkg, pkg_path)
        print(f"✅ Linux Arch package created: {pkg_path}")
    finally:
        temp_dir.cleanup()
    return True


def build_manual_flatpak_package(
        frontend_dir: Path,
        rust_target: Optional[str],
        debug_mode: bool,
        required: bool = False,
) -> bool:
    flatpak = _which_in_path("flatpak", os.environ.get("PATH", ""))
    if flatpak is None:
        return _linux_tool_missing("flatpak not found for the Flatpak bundle", required)

    temp_dir, base_pkg_root = _stage_linux_app_payload(frontend_dir, rust_target, debug_mode)
    try:
        version = _read_frontend_version(frontend_dir)
        flatpak_arch = _flatpak_arch(rust_target)
        app_id = _bundle_identifier(frontend_dir)
        runtime = f"org.freedesktop.Platform/{flatpak_arch}/24.08"
        sdk = f"org.freedesktop.Sdk/{flatpak_arch}/24.08"
        branch = "stable"
        app_root = Path(temp_dir.name) / "flatpak-app"
        files_root = app_root / "files"
        export_repo = Path(temp_dir.name) / "flatpak-repo"
        files_root.mkdir(parents=True, exist_ok=True)

        usr_root = base_pkg_root / "usr"
        if usr_root.exists():
            for item in sorted(usr_root.iterdir()):
                target = files_root / item.name
                if item.is_dir():
                    shutil.copytree(item, target, dirs_exist_ok=True)
                else:
                    shutil.copy2(item, target)

        opt_root = base_pkg_root / "opt"
        if opt_root.exists():
            target = files_root / "opt"
            shutil.copytree(opt_root, target, dirs_exist_ok=True)

        metadata = app_root / "metadata"
        metadata.write_text(
            "\n".join([
                "[Application]",
                f"name={app_id}",
                f"runtime={runtime}",
                f"sdk={sdk}",
                f"command={LINUX_PACKAGE_NAME}",
                "",
                "[Context]",
                "shared=network;ipc;",
                "sockets=wayland;x11;fallback-x11;",
                "devices=dri;",
                "filesystems=home;",
                "",
            ]),
            encoding="utf-8",
        )

        run(
            [
                str(flatpak),
                "build-finish",
                "--allow=bluetooth",
                "--share=network",
                "--share=ipc",
                "--socket=wayland",
                "--socket=fallback-x11",
                "--socket=x11",
                "--device=dri",
                "--filesystem=home",
                str(app_root),
            ],
            cwd=frontend_dir,
        )
        run(
            [
                str(flatpak),
                "build-export",
                "--arch",
                flatpak_arch,
                str(export_repo),
                str(app_root),
                branch,
            ],
            cwd=frontend_dir,
        )

        dist = dist_dir(frontend_dir)
        dist.mkdir(parents=True, exist_ok=True)
        flatpak_path = dist / f"{APP_NAME}_{flatpak_arch}.flatpak"
        run(
            [
                str(flatpak),
                "build-bundle",
                str(export_repo),
                str(flatpak_path),
                app_id,
                branch,
                "--arch",
                flatpak_arch,
            ],
            cwd=frontend_dir,
        )
        if not flatpak_path.exists():
            raise FileNotFoundError(f"Manual Flatpak bundle was not created: {flatpak_path}")
        print(f"✅ Linux Flatpak created: {flatpak_path} (version {version})")
    finally:
        temp_dir.cleanup()
    return True


LINUX_PACKAGERS = {
    "appimage": "build_manual_appimage",
    "deb": "build_manual_deb_package",
    "rpm": "build_manual_rpm_package",
    "arch": "build_manual_arch_package",
    "flatpak": "build_manual_flatpak_package",
}


def package_linux_bundle(
        frontend_dir: Path,
        rust_target: Optional[str],
        debug_mode: bool,
        selection: linux_packages.LinuxPackaging,
) -> list[str]:
    """Run the chosen Linux packaging steps; return the ones that built.

    Every Linux package in dist/ is removed first, so a step that was left out
    (or skipped for a missing tool) never leaves an older package behind that
    looks like part of this build.
    """
    print(linux_packages.describe(selection))
    cleanup_linux_package_artifacts(frontend_dir)
    # Looked up at call time so tests can stub a packager on the module.
    packagers = {
        step: (lambda required, name=name: globals()[name](frontend_dir, rust_target, debug_mode, required))
        for step, name in LINUX_PACKAGERS.items()
    }
    built = linux_packages.run(selection, packagers)
    if built:
        print(f"Linux packages built: {', '.join(built)}")
    else:
        print("Linux packages built: none")
    if not selection.steps:
        try:
            print(f"Linux binary (no packages requested): {_find_linux_app_binary(frontend_dir, rust_target, debug_mode)}")
        except FileNotFoundError as error:
            print(f"Warning: {error}", file=sys.stderr)
    return built


def rename_android_artifacts(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    if not dist.exists():
        return

    matched_any = False
    for item in sorted(dist.iterdir()):
        if not item.is_file():
            continue
        name = item.name
        if item.suffix.lower() not in {".apk", ".aab", ".apks"}:
            continue
        if not (
                name.startswith("app-debug")
                or name.startswith("app-release")
                or name.startswith(LEGACY_APP_NAME)
                or name.startswith(APP_NAME)
                or name.startswith(ANDROID_APP_NAME)
        ):
            continue

        matched_any = True

        if name.startswith("app-debug"):
            new_name = ANDROID_APP_NAME + name[len("app-debug"):]
        elif name.startswith("app-release"):
            new_name = ANDROID_APP_NAME + name[len("app-release"):]
        elif name.startswith(LEGACY_APP_NAME):
            new_name = ANDROID_APP_NAME + name[len(LEGACY_APP_NAME):]
        elif name.startswith(APP_NAME):
            new_name = ANDROID_APP_NAME + name[len(APP_NAME):]
        else:
            new_name = name

        if new_name != name:
            dst = dist / new_name
            print(f"Renaming android artifact: {name} -> {new_name}")
            _remove_path(dst)
            item.rename(dst)
            item = dst
            name = new_name

        stripped = _strip_version_from_filename(name)
        stripped = _strip_android_target_suffix(stripped)
        if stripped != name:
            dst = dist / stripped
            print(f"Removing version from android artifact: {name} -> {stripped}")
            _remove_path(dst)
            item.rename(dst)

    if not matched_any:
        print("Warning: no android artifacts matched legacy name for rename.", file=sys.stderr)


def cleanup_android_dist_artifacts(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    if not dist.exists():
        return

    canonical_apk = f"{ANDROID_APP_NAME}.apk"
    canonical_aab = f"{ANDROID_APP_NAME}.aab"
    for item in sorted(dist.iterdir()):
        if item.suffix == ".apks":
            print(f"Removing android bundle artifact: {item.name}")
            _remove_path(item)
            continue
        if item.suffix == ".aab" and item.name != canonical_aab:
            print(f"Removing stale android aab artifact: {item.name}")
            _remove_path(item)
            continue
        if item.suffix == ".apk" and item.name != canonical_apk:
            print(f"Removing stale android apk artifact: {item.name}")
            _remove_path(item)


def _find_android_aab(frontend_dir: Path) -> Optional[Path]:
    dist = dist_dir(frontend_dir)
    if not dist.exists():
        return None
    candidates = sorted(dist.glob("*.aab"))
    return candidates[-1] if candidates else None


def _frontend_package_name(frontend_dir: Path) -> str:
    cargo_toml = frontend_dir / "Cargo.toml"
    if tomllib is not None and cargo_toml.exists():
        data = tomllib.loads(cargo_toml.read_text(encoding="utf-8"))
        pkg = data.get("package", {})
        name = pkg.get("name")
        if isinstance(name, str) and name.strip():
            return name.strip()
    return "groundstation_frontend"


def _generated_android_app_dir(frontend_dir: Path, debug_mode: bool) -> Path:
    profile = "debug" if debug_mode else "release"
    pkg_name = _frontend_package_name(frontend_dir)
    return _dx_out_root(frontend_dir) / pkg_name / profile / "android" / "app"


def _clear_dioxus_bundle_identity_cache(
        frontend_dir: Path,
        rust_target: Optional[str],
        debug_mode: bool,
        platform_name: str,
) -> None:
    target_root = _target_root(frontend_dir)
    profile = "debug" if debug_mode else "release"
    desktop_profile = "desktop-debug" if debug_mode else "desktop-release"
    pkg_name = _frontend_package_name(frontend_dir)
    removed: list[Path] = []

    def remove_path(path: Path) -> None:
        if not path.exists():
            return
        if path.is_dir():
            shutil.rmtree(path)
        else:
            path.unlink()
        removed.append(path)

    for path in [
        _dx_out_root(frontend_dir) / pkg_name / profile / platform_name,
        _dx_out_root(frontend_dir) / pkg_name / "bundle" / platform_name,
    ]:
        remove_path(path)

    target_dirs: list[Path] = []
    if rust_target:
        target_dirs.append(target_root / rust_target / desktop_profile)
    target_dirs.append(target_root / desktop_profile)

    for base in target_dirs:
        for pattern in [
            "deps/dioxus_cli_config-*",
            ".fingerprint/dioxus-cli-config-*",
            "deps/groundstation_frontend-*",
            ".fingerprint/groundstation_frontend-*",
        ]:
            for path in base.glob(pattern):
                remove_path(path)

    if removed:
        # A shared CARGO_TARGET_DIR (absolute, or relative like ../app-target) can be
        # outside the workspace: show those paths whole. Compare normalized paths so
        # relative_to never raises and no "frontend/../" prefix is printed.
        workspace = Path(os.path.abspath(_workspace_root(frontend_dir)))

        def shown(path: Path) -> str:
            path = Path(os.path.abspath(path))
            return str(path.relative_to(workspace) if path.is_relative_to(workspace) else path)

        rel = ", ".join(shown(p) for p in removed)
        print(f"Cleared stale {platform_name} Dioxus identity cache: {rel}")


def clear_generated_android_project(frontend_dir: Path, debug_mode: bool) -> None:
    project_dir = _generated_android_app_dir(frontend_dir, debug_mode)
    if project_dir.exists():
        print(f"Removing existing generated Android project: {project_dir}")
        last_error: Optional[OSError] = None
        for attempt in range(5):
            try:
                shutil.rmtree(project_dir)
                last_error = None
                break
            except OSError as exc:
                last_error = exc
                if exc.errno != errno.ENOTEMPTY:
                    raise
                if attempt == 4:
                    break
                time.sleep(0.2 * (attempt + 1))
        if project_dir.exists():
            shutil.rmtree(project_dir, ignore_errors=True)
        if project_dir.exists() and last_error is not None:
            raise last_error


def _merge_tree(src: Path, dst: Path) -> None:
    if not src.exists():
        return
    for path in src.rglob("*"):
        rel = path.relative_to(src)
        target = dst / rel
        if path.is_dir():
            target.mkdir(parents=True, exist_ok=True)
        else:
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, target)


def _kotlin_string_literal(value: str) -> str:
    escaped = value.replace("\\", "\\\\").replace('"', '\\"')
    return f'"{escaped}"'


def _keychain_password(service: str) -> Optional[str]:
    if platform.system() != "Darwin":
        return None
    try:
        out = subprocess.check_output(
            ["security", "find-generic-password", "-a", os.environ.get("USER", ""), "-s", service, "-w"],
            stderr=subprocess.DEVNULL,
        )
    except Exception:
        return None
    value = out.decode("utf-8", errors="replace").strip()
    return value or None


def _android_signing_settings(frontend_dir: Path) -> dict[str, str]:
    repo_root = _workspace_root(frontend_dir)
    defaults = {
        "ANDROID_KEYSTORE_PATH": str((Path.home() / "keys" / "groundstation-upload.jks").expanduser()),
        "ANDROID_KEY_ALIAS": "upload",
        "ANDROID_KEYSTORE_TYPE": "JKS",
    }
    settings: dict[str, str] = {}
    for key, default_value in defaults.items():
        value = os.environ.get(key, "").strip() or default_value
        settings[key] = value

    keystore_path = Path(settings["ANDROID_KEYSTORE_PATH"]).expanduser()
    if not keystore_path.is_absolute():
        keystore_path = (repo_root / keystore_path).resolve()
    settings["ANDROID_KEYSTORE_PATH"] = str(keystore_path)

    settings["ANDROID_KEYSTORE_PASSWORD"] = (
            os.environ.get("ANDROID_KEYSTORE_PASSWORD", "").strip()
            or _keychain_password("gs26-android-keystore-pass")
            or ""
    )
    settings["ANDROID_KEY_PASSWORD"] = (
            os.environ.get("ANDROID_KEY_PASSWORD", "").strip()
            or _keychain_password("gs26-android-key-pass")
            or settings["ANDROID_KEYSTORE_PASSWORD"]
    )
    return settings


# Lowest Android target API the app may be built for. Google Play requires 36
# and older targets are deprecated, so ANDROID_TARGET_SDK may raise the target
# but never lower it, and compileSdk must be at least the target.
ANDROID_MIN_TARGET_SDK = 36


def _android_sdk_levels() -> tuple[int, int, int]:
    min_sdk = int(os.environ.get("ANDROID_MIN_SDK", "24").strip() or "24")
    default_target = str(ANDROID_MIN_TARGET_SDK)
    target_sdk = int(os.environ.get("ANDROID_TARGET_SDK", default_target).strip() or default_target)
    compile_sdk = int(os.environ.get("ANDROID_COMPILE_SDK", str(target_sdk)).strip() or str(target_sdk))
    if target_sdk < ANDROID_MIN_TARGET_SDK:
        print(
            f"Error: ANDROID_TARGET_SDK={target_sdk} is below the minimum target API "
            f"{ANDROID_MIN_TARGET_SDK} (Google Play requires it; older targets are deprecated). "
            f"Unset it or use {ANDROID_MIN_TARGET_SDK} or higher.",
            file=sys.stderr,
        )
        sys.exit(1)
    if compile_sdk < target_sdk:
        print(
            f"Error: ANDROID_COMPILE_SDK={compile_sdk} is below the target API {target_sdk}; "
            "compileSdk must be at least targetSdk. Unset it to compile against the target.",
            file=sys.stderr,
        )
        sys.exit(1)
    return min_sdk, target_sdk, compile_sdk


def _find_rustls_platform_verifier_maven(frontend_dir: Path) -> Optional[Path]:
    repo_root = _workspace_root(frontend_dir)
    cargo_manifest = repo_root / "Cargo.toml"
    if not cargo_manifest.exists():
        return None

    try:
        out = subprocess.check_output(
            [
                "cargo",
                "metadata",
                "--format-version",
                "1",
                "--filter-platform",
                "aarch64-linux-android",
                "--manifest-path",
                str(cargo_manifest),
            ],
            cwd=repo_root,
            text=True,
        )
        payload = json.loads(out)
    except Exception:
        return None

    for pkg in payload.get("packages", []):
        if pkg.get("name") == "rustls-platform-verifier-android":
            manifest_path = pkg.get("manifest_path")
            if not manifest_path:
                continue
            maven_dir = Path(manifest_path).parent / "maven"
            if maven_dir.exists():
                return maven_dir
    return None


def _find_rustls_platform_verifier_version(maven_dir: Path) -> Optional[str]:
    base = maven_dir / "rustls" / "rustls-platform-verifier"
    if not base.exists():
        return None
    versions = sorted([p.name for p in base.iterdir() if p.is_dir()])
    if not versions:
        return None
    return versions[-1]


def _inject_settings_gradle_maven_repo(settings_raw: str, maven_path: str) -> tuple[str, bool]:
    cleaned = re.sub(
        r"\nallprojects\s*\{\s*repositories\s*\{.*?\}\s*\}\s*",
        "\n",
        settings_raw,
        flags=re.DOTALL,
    )
    changed = cleaned != settings_raw
    settings_raw = cleaned

    if maven_path in settings_raw:
        return settings_raw, changed

    repo_line = f'        maven {{ url uri({json.dumps(maven_path)}) }}\n'

    dep_idx = settings_raw.find("dependencyResolutionManagement")
    if dep_idx >= 0:
        repos_idx = settings_raw.find("repositories {", dep_idx)
        if repos_idx >= 0:
            insert_at = settings_raw.find("\n", repos_idx)
            if insert_at >= 0:
                insert_at += 1
                return settings_raw[:insert_at] + repo_line + settings_raw[insert_at:], True

    plugin_idx = settings_raw.find("pluginManagement")
    if plugin_idx >= 0:
        repos_idx = settings_raw.find("repositories {", plugin_idx)
        if repos_idx >= 0:
            insert_at = settings_raw.find("\n", repos_idx)
            if insert_at >= 0:
                insert_at += 1
                return settings_raw[:insert_at] + repo_line + settings_raw[insert_at:], True

    suffix = (
        "\ndependencyResolutionManagement {\n"
        "    repositories {\n"
        f"{repo_line}"
        "    }\n"
        "}\n"
    )
    return settings_raw + suffix, True


# Debug builds keep their native symbols, as the Dioxus template intends.
ANDROID_DEBUG_KEEP_SYMBOLS = ("*/arm64-v8a/*.so", "*/armeabi-v7a/*.so", "*/x86/*.so", "*/x86_64/*.so")
ANDROID_DEBUG_SYMBOLS_MARKER = "// gs26: debug builds keep native symbols"


def _configure_android_native_symbols(raw: str) -> str:
    """Strip release native libraries and ship their symbols in the AAB.

    The Dioxus CLI's Android template (dx 0.7.10 through 0.7.12) writes `packaging { jniLibs.keepDebugSymbols }`
    inside getByName("debug"), but `packaging` there resolves to
    android.packaging, so it applies to every build type: AGP's
    stripReleaseDebugSymbols copied libmain.so as is, and
    extractReleaseNativeSymbolTables then skipped it as "already stripped"
    (both only at --info). Build 38 shipped an 84 MB libmain.so with
    .symtab/.debug_* and no symbols for Play. The keep list moves to the debug
    variant (androidComponents), ndkVersion pins the NDK AGP strips with, and
    SYMBOL_TABLE puts the symbol tables in
    BUNDLE-METADATA/com.android.tools.build.debugsymbols/."""
    raw = re.sub(r'\n\s*ndkVersion\s*=\s*"[^"]*"', "", raw)
    raw = re.sub(r'\n\s*ndk\s*\{\s*debugSymbolLevel\s*=\s*"[^"]*"\s*\}', "", raw)
    raw = re.sub(r'\n\s*packaging\s*\{\s*(?:jniLibs\.keepDebugSymbols\.add\("[^"]*"\)\s*)+\}', "", raw)
    raw = re.sub(r"\n*" + re.escape(ANDROID_DEBUG_SYMBOLS_MARKER)
                 + r"\nandroidComponents \{\n(?:    .*\n)*\}\n", "\n", raw)
    android = re.search(r"^android\s*\{\n", raw, flags=re.MULTILINE)
    release = re.search(r'^(\s*)getByName\("release"\)\s*\{\n', raw, flags=re.MULTILINE)
    if android is None or release is None:
        raise RuntimeError("Generated Android app Gradle file has no android { } or release build type to configure")
    if "keepDebugSymbols" in raw:
        raise RuntimeError("Generated Android app Gradle file sets keepDebugSymbols in an unrecognised form; "
                           "it would stop release native libraries from being stripped")
    indent = release.group(1) + "    "
    raw = (raw[:release.end()] + f'{indent}ndk {{ debugSymbolLevel = "SYMBOL_TABLE" }}\n' + raw[release.end():])
    raw = raw[:android.end()] + f'    ndkVersion = "{ANDROID_NDK_VERSION}"\n' + raw[android.end():]
    patterns = ", ".join(f'"{pattern}"' for pattern in ANDROID_DEBUG_KEEP_SYMBOLS)
    return (raw.rstrip("\n") + "\n\n" + ANDROID_DEBUG_SYMBOLS_MARKER + "\n"
            "androidComponents {\n"
            '    onVariants(selector().withBuildType("debug")) { variant ->\n'
            f"        variant.packaging.jniLibs.keepDebugSymbols.addAll(listOf({patterns}))\n"
            "    }\n"
            "}\n")


def _configure_android_app_gradle(frontend_dir: Path, project_dir: Path) -> None:
    gradle_file = project_dir / "app" / "build.gradle.kts"
    if not gradle_file.exists():
        raise FileNotFoundError(f"Android app Gradle file not found: {gradle_file}")

    min_sdk, target_sdk, compile_sdk = _android_sdk_levels()
    version_name = _read_frontend_version(frontend_dir)
    version_code = _android_version_code(frontend_dir)
    raw = gradle_file.read_text(encoding="utf-8")
    raw = re.sub(r"compileSdk\s*=\s*\d+", f"compileSdk = {compile_sdk}", raw)
    raw = re.sub(r"minSdk\s*=\s*\d+", f"minSdk = {min_sdk}", raw)
    raw = re.sub(r"targetSdk\s*=\s*\d+", f"targetSdk = {target_sdk}", raw)
    raw = re.sub(r'versionCode\s*=\s*\d+', f"versionCode = {version_code}", raw)
    raw = re.sub(r'versionName\s*=\s*"[^"]+"', f'versionName = "{version_name}"', raw)
    if "org.jetbrains.kotlin.gradle.dsl.JvmTarget" not in raw:
        raw = 'import org.jetbrains.kotlin.gradle.dsl.JvmTarget\n\n' + raw
    raw = _configure_android_native_symbols(raw)
    raw = re.sub(
        r"\n\s*kotlinOptions\s*\{\s*\n\s*jvmTarget\s*=\s*\"17\"\s*\n\s*\}\n",
        "\n    kotlin {\n        compilerOptions {\n            jvmTarget.set(JvmTarget.JVM_17)\n        }\n    }\n",
        raw,
        flags=re.MULTILINE,
    )
    maven_dir = _find_rustls_platform_verifier_maven(frontend_dir)
    if maven_dir is not None:
        maven_path = str(maven_dir)
        version = _find_rustls_platform_verifier_version(maven_dir) or "0.1.1"
        dep_line = f'    implementation("rustls:rustls-platform-verifier:{version}")\n'

        raw = re.sub(
            r'^\s*implementation\("rustls:rustls-platform-verifier:[^"]+"\)\s*$',
            dep_line.rstrip(),
            raw,
            flags=re.MULTILINE,
        )
        if 'implementation("rustls:rustls-platform-verifier:' not in raw:
            marker = "dependencies {\n"
            if marker in raw:
                raw = raw.replace(marker, marker + dep_line, 1)

        if maven_path not in raw:
            repo_line = f'        maven {{ url = uri({json.dumps(maven_path)}) }}\n'
            repo_idx = raw.find("repositories {")
            if repo_idx >= 0:
                insert_at = raw.find("\n", repo_idx)
                if insert_at >= 0:
                    insert_at += 1
                    raw = raw[:insert_at] + repo_line + raw[insert_at:]
            else:
                raw += (
                    "\nrepositories {\n"
                    f"{repo_line}"
                    "}\n"
                )

    # Wear OS companion bridge (platform/android/kotlin/.../WatchBridge.kt).
    wearable_dep = '    implementation("com.google.android.gms:play-services-wearable:20.0.1")\n'
    if "play-services-wearable" not in raw and "dependencies {\n" in raw:
        raw = raw.replace("dependencies {\n", "dependencies {\n" + wearable_dep, 1)
    # Proximity lock and recovery search (ProximityService.kt, SearchTrackService.kt): fused location.
    location_dep = '    implementation("com.google.android.gms:play-services-location:21.4.0")\n'
    if "play-services-location" not in raw and "dependencies {\n" in raw:
        raw = raw.replace("dependencies {\n", "dependencies {\n" + location_dep, 1)

    gradle_file.write_text(raw, encoding="utf-8")

    settings_gradle = project_dir / "settings.gradle"
    if maven_dir is not None and settings_gradle.exists():
        settings_raw = settings_gradle.read_text(encoding="utf-8")
        maven_path = str(maven_dir)
        settings_raw, changed = _inject_settings_gradle_maven_repo(settings_raw, maven_path)
        if changed:
            settings_gradle.write_text(settings_raw, encoding="utf-8")
            print(f"Configured Android Gradle maven repo for rustls platform verifier: {maven_path}")

    print(
        "Configured Android app Gradle values: "
        f"minSdk={min_sdk}, targetSdk={target_sdk}, compileSdk={compile_sdk}, "
        f"versionCode={version_code}, versionName={version_name}"
    )


# Highest compileSdk the Android Gradle plugin in the Dioxus CLI template (dx 0.7.10-0.7.12)
# (AGP 8.7.0) was tested with. Above it AGP prints a "We recommend using a
# newer Android Gradle plugin" WARNING, which CI treats as fatal; the build
# itself is fine (release builds at compileSdk 36 verified on CI).
DIOXUS_TEMPLATE_AGP_MAX_COMPILE_SDK = 35


def _configure_android_gradle_properties(project_dir: Path) -> None:
    gradle_props = project_dir / "gradle.properties"
    if not gradle_props.exists():
        return
    raw = gradle_props.read_text(encoding="utf-8")
    filtered_lines = [
        line
        for line in raw.splitlines()
        if line.strip() != "android.defaults.buildfeatures.buildconfig=true"
        and not line.strip().startswith("android.suppressUnsupportedCompileSdk=")
    ]
    _min_sdk, _target_sdk, compile_sdk = _android_sdk_levels()
    if compile_sdk > DIOXUS_TEMPLATE_AGP_MAX_COMPILE_SDK:
        # Google Play requires target API 36 (compiled against 36).
        filtered_lines.append(f"android.suppressUnsupportedCompileSdk={compile_sdk}")
    next_raw = "\n".join(filtered_lines)
    if raw.endswith("\n") or next_raw:
        next_raw += "\n"
    gradle_props.write_text(next_raw, encoding="utf-8")


# Kotlin Gradle plugin for the phone app (the Dioxus template pins 2.0.20).
# Kotlin reads library metadata at most one minor version ahead, and Play
# services location 21.4.0 is built with Kotlin 2.3, which 2.0.20 rejects
# ("Module was compiled with an incompatible version of Kotlin"). 2.2 reads
# it; the Wear OS app's 2.5 would need the Android Gradle plugin 8.8.2 or
# newer, and the template's is 8.7.0.
ANDROID_KOTLIN_GRADLE_PLUGIN = "2.2.21"


def _configure_android_root_gradle(project_dir: Path) -> None:
    root_gradle = project_dir / "build.gradle.kts"
    if not root_gradle.exists():
        return
    raw = root_gradle.read_text(encoding="utf-8")
    pinned = re.sub(
        r'classpath\("org\.jetbrains\.kotlin:kotlin-gradle-plugin:[^"]+"\)',
        f'classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:{ANDROID_KOTLIN_GRADLE_PLUGIN}")',
        raw,
    )
    if pinned != raw:
        root_gradle.write_text(pinned, encoding="utf-8")


def _patch_generated_android_sources(project_dir: Path) -> None:
    rust_webview = (
            project_dir
            / "app"
            / "src"
            / "main"
            / "kotlin"
            / "dev"
            / "dioxus"
            / "main"
            / "RustWebView.kt"
    )
    if rust_webview.exists():
        raw = rust_webview.read_text(encoding="utf-8")
        raw = raw.replace("        settings.databaseEnabled = true\n", "")
        raw = _allow_station_media_frames(raw)
        rust_webview.write_text(raw, encoding="utf-8")
    main_activity = rust_webview.with_name("MainActivity.kt")
    if main_activity.exists():
        raw = main_activity.read_text(encoding="utf-8")
        main_activity.write_text(_forward_opened_files(raw), encoding="utf-8")


ANDROID_MAIN_ACTIVITY_DECLARATION = "class MainActivity : WryActivity()\n"
ANDROID_MAIN_ACTIVITY_OPENED_FILES = """class MainActivity : WryActivity() {
    // Replay files opened from other apps (OpenedFileBridge, src/opened_file.rs).
    override fun onCreate(savedInstanceState: android.os.Bundle?) {
        super.onCreate(savedInstanceState)
        keepContentClearOfSystemBars()
        if (savedInstanceState == null) {
            com.ubseds.gs26.OpenedFileBridge.accept(this, intent)
        }
    }

    // Apps targeting API 35+ are drawn edge to edge on Android 15+: the web
    // view reached under the status bar, where touches go to the system, so
    // the header (ABORT included) answered only on its bottom few pixels.
    // Pad the content by the status and navigation bars, the display cutout
    // and the keyboard instead (the keyboard as adjustResize did before
    // edge to edge); the padding takes the app's background.
    private fun keepContentClearOfSystemBars() {
        if (android.os.Build.VERSION.SDK_INT < 30) return
        val content = findViewById<android.view.View>(android.R.id.content) ?: return
        content.setBackgroundColor(0xFF020617.toInt())
        content.setOnApplyWindowInsetsListener { view, insets ->
            val clear = insets.getInsets(android.view.WindowInsets.Type.systemBars() or
                android.view.WindowInsets.Type.displayCutout() or android.view.WindowInsets.Type.ime())
            view.setPadding(clear.left, clear.top, clear.right, clear.bottom)
            insets
        }
        content.requestApplyInsets()
    }

    override fun onNewIntent(intent: android.content.Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        com.ubseds.gs26.OpenedFileBridge.accept(this, intent)
    }

    // Android still relaunches the activity for changes an app cannot take
    // over (configChanges in AndroidManifest.xml covers the rest): a theme
    // overlay or wallpaper colour update replaces its resources. The Rust
    // runtime ends with the activity and would close the app, so start the
    // app again in a fresh process instead.
    override fun onDestroy() {
        if (isChangingConfigurations) {
            android.util.Log.i("GS26", "[lifecycle] activity relaunched by the system; restarting the app")
            val launch = com.ubseds.gs26.PhoneAppIntent.open(this)
            launch.addFlags(android.content.Intent.FLAG_ACTIVITY_CLEAR_TASK)
            startActivity(launch)
            android.os.Process.killProcess(android.os.Process.myPid())
        }
        super.onDestroy()
    }
}
"""


def _forward_opened_files(raw: str) -> str:
    """Install the phone's startup and file-opening hooks in the generated activity.

    dx generates `class MainActivity : WryActivity()` with no body; the
    activity is singleTask (platform/android/AndroidManifest.xml), so a file
    opened while the app runs arrives through onNewIntent.
    """
    if "OpenedFileBridge.accept" not in raw:
        if ANDROID_MAIN_ACTIVITY_DECLARATION not in raw:
            raise RuntimeError("MainActivity.kt no longer has the generated declaration to extend")
        raw = raw.replace(ANDROID_MAIN_ACTIVITY_DECLARATION, ANDROID_MAIN_ACTIVITY_OPENED_FILES, 1)
    # Incremental Android builds can reuse an activity with the earlier file-opening overlay.
    publish = "        com.ubseds.gs26.AppIconBridge.publishCurrent(applicationContext)\n"
    if publish not in raw:
        start = "        super.onCreate(savedInstanceState)\n"
        if raw.count(start) != 1:
            raise RuntimeError("MainActivity.kt has no unique onCreate hook for the launcher icon")
        raw = raw.replace(start, start + publish, 1)
    # The task starts at this activity, not at the launcher alias: show the chosen icon in Recents.
    describe = "        com.ubseds.gs26.icons.LauncherIcons.describeTask(this)\n"
    if describe not in raw:
        raw = raw.replace(publish, publish + describe, 1)
    return raw


ANDROID_MIXED_CONTENT_LINE = "        settings.mixedContentMode = WebSettings.MIXED_CONTENT_ALWAYS_ALLOW\n"


def _allow_station_media_frames(raw: str) -> str:
    """Let the https app document embed a plain-HTTP station's media pages.

    The Android app document is https://dioxus.index.html, so a LAN station on
    http:// would be blocked as mixed content and the voice, camera and
    recording tabs would stay blank. Navigation is limited to station documents.
    """
    if ANDROID_MIXED_CONTENT_LINE in raw:
        return raw
    marker = "        settings.domStorageEnabled = true\n"
    if marker not in raw:
        raise RuntimeError("RustWebView.kt no longer has the settings block to extend")
    return raw.replace(marker, marker + ANDROID_MIXED_CONTENT_LINE, 1)


def _configure_android_signing(frontend_dir: Path, project_dir: Path) -> bool:
    if os.environ.get("SEDS_GS_CI_ANDROID_KEYSTORE"):
        # CI signs only the extracted APK with its fresh development key.
        # Do not inspect local upload identities or query a user's keychain.
        return False
    settings = _android_signing_settings(frontend_dir)
    keystore_raw = settings["ANDROID_KEYSTORE_PATH"].strip()
    alias = settings["ANDROID_KEY_ALIAS"].strip()
    store_password = settings["ANDROID_KEYSTORE_PASSWORD"].strip()
    key_password = settings["ANDROID_KEY_PASSWORD"].strip() or store_password
    store_type = settings["ANDROID_KEYSTORE_TYPE"].strip()

    if not Path(keystore_raw).exists() and not any(
            os.environ.get(key, "").strip()
            for key in [
                "ANDROID_KEYSTORE_PATH",
                "ANDROID_KEY_ALIAS",
                "ANDROID_KEYSTORE_PASSWORD",
                "ANDROID_KEY_PASSWORD",
                "ANDROID_KEYSTORE_TYPE",
            ]
    ):
        return False

    missing: list[str] = []
    if not keystore_raw:
        missing.append("ANDROID_KEYSTORE_PATH")
    if not alias:
        missing.append("ANDROID_KEY_ALIAS")
    if not store_password:
        missing.append("ANDROID_KEYSTORE_PASSWORD")
    if not key_password:
        missing.append("ANDROID_KEY_PASSWORD")
    if missing:
        raise RuntimeError("Android signing is partially configured. Missing: " + ", ".join(missing))

    keystore_path = Path(keystore_raw).expanduser()
    if not keystore_path.is_absolute():
        keystore_path = (_workspace_root(frontend_dir) / keystore_path).resolve()
    if not keystore_path.exists():
        raise FileNotFoundError(f"Android keystore not found: {keystore_path}")

    gradle_file = project_dir / "app" / "build.gradle.kts"
    if not gradle_file.exists():
        raise FileNotFoundError(f"Android app Gradle file not found: {gradle_file}")

    raw = gradle_file.read_text(encoding="utf-8")
    signing_block = "\n".join([
        "    signingConfigs {",
        "        create(\"release\") {",
        f"            storeFile = file({_kotlin_string_literal(str(keystore_path))})",
        f"            storePassword = {_kotlin_string_literal(store_password)}",
        f"            keyAlias = {_kotlin_string_literal(alias)}",
        f"            keyPassword = {_kotlin_string_literal(key_password)}",
        *([f"            storeType = {_kotlin_string_literal(store_type)}"] if store_type else []),
        "        }",
        "    }",
    ])
    if "signingConfigs {" not in raw:
        marker = "    buildTypes {\n"
        if marker not in raw:
            raise RuntimeError(f"Could not find Android buildTypes block in {gradle_file}")
        raw = raw.replace(marker, signing_block + "\n" + marker, 1)

    release_marker = "        getByName(\"release\") {\n"
    if release_marker not in raw:
        raise RuntimeError(f"Could not find Android release build type in {gradle_file}")
    release_block = "\n".join([
        release_marker.rstrip("\n"),
        "            signingConfig = signingConfigs.getByName(\"release\")",
    ]) + "\n"
    if "signingConfig = signingConfigs.getByName(\"release\")" not in raw:
        raw = raw.replace(release_marker, release_block, 1)

    gradle_file.write_text(raw, encoding="utf-8")
    print(f"Configured Android release signing with keystore: {keystore_path}")
    return True


def patch_generated_android_project(frontend_dir: Path, debug_mode: bool) -> Path:
    from scripts import android_launcher_catalog
    android_launcher_catalog.sync(frontend_dir)
    project_dir = _generated_android_app_dir(frontend_dir, debug_mode)
    app_src_main = project_dir / "app" / "src" / "main"
    if not app_src_main.exists():
        raise FileNotFoundError(f"Generated Android app sources not found: {app_src_main}")

    overlay_root = frontend_dir / "platform" / "android"
    for stale in [
        app_src_main / "java" / "com" / "ubseds" / "gs26",
        app_src_main / "kotlin" / "com" / "ubseds" / "gs26",
    ]:
        if stale.exists():
            shutil.rmtree(stale)

    manifest_src = overlay_root / "AndroidManifest.xml"
    if manifest_src.exists():
        shutil.copy2(manifest_src, app_src_main / "AndroidManifest.xml")

    _merge_tree(overlay_root / "res", app_src_main / "res")
    _merge_tree(overlay_root / "java", app_src_main / "java")
    _merge_tree(overlay_root / "launcher" / "java", app_src_main / "java")
    _merge_tree(overlay_root / "kotlin", app_src_main / "kotlin")
    _configure_android_app_gradle(frontend_dir, project_dir)
    _configure_android_root_gradle(project_dir)
    _configure_android_gradle_properties(project_dir)
    _configure_android_signing(frontend_dir, project_dir)
    _patch_generated_android_sources(project_dir)
    proguard_src = overlay_root / "proguard-rules.pro"
    if proguard_src.exists():
        shutil.copy2(proguard_src, project_dir / "app" / "proguard-rules.pro")

    patch_script = _workspace_root(frontend_dir) / "scripts" / "patch_android_webview_logging.py"
    if debug_mode and patch_script.exists():
        run([sys.executable, str(patch_script)], cwd=_workspace_root(frontend_dir))
    return project_dir


def rebuild_patched_android_bundle(frontend_dir: Path, debug_mode: bool, env: Optional[dict[str, str]]) -> Path:
    project_dir = patch_generated_android_project(frontend_dir, debug_mode)
    gradlew = project_dir / "gradlew"
    if not gradlew.exists():
        raise FileNotFoundError(f"Gradle wrapper not found: {gradlew}")
    gradlew.chmod(0o755)

    task = "bundleDebug" if debug_mode else "bundleRelease"
    for stale_dir in [
        project_dir / "app" / "build",
        project_dir / "build",
    ]:
        if stale_dir.exists():
            print(f"Removing stale Android Gradle output: {stale_dir}")
            shutil.rmtree(stale_dir, ignore_errors=True)
    run([str(gradlew), task], cwd=project_dir, env=env)

    outputs_dir = project_dir / "app" / "build" / "outputs" / "bundle" / ("debug" if debug_mode else "release")
    bundles = sorted(outputs_dir.glob("*.aab"))
    if not bundles:
        raise FileNotFoundError(f"No rebuilt Android bundle found in {outputs_dir}")

    rebuilt = bundles[-1]
    dist = dist_dir(frontend_dir)
    dist.mkdir(parents=True, exist_ok=True)
    dst = dist / rebuilt.name
    shutil.copy2(rebuilt, dst)
    return dst


def _resolve_bundletool_command() -> Optional[list[str]]:
    bundletool_jar = os.environ.get("BUNDLETOOL_JAR", "").strip()
    if bundletool_jar:
        jar_path = Path(bundletool_jar).expanduser()
        if jar_path.is_file():
            return ["java", "-jar", str(jar_path)]

    bundletool_bin = shutil.which("bundletool")
    if bundletool_bin:
        return [bundletool_bin]

    return None


def build_android_universal_apk(frontend_dir: Path) -> Path:
    aab = _find_android_aab(frontend_dir)
    if aab is None:
        raise FileNotFoundError(f"No Android .aab artifact found in {dist_dir(frontend_dir)}")

    bundletool_cmd = _resolve_bundletool_command()
    if bundletool_cmd is None:
        raise FileNotFoundError(
            "bundletool not found. Install bundletool or set BUNDLETOOL_JAR=/path/to/bundletool.jar"
        )

    dist = dist_dir(frontend_dir)
    apks_path = dist / f"{aab.stem}.apks"
    apk_path = dist / f"{aab.stem}.apk"

    cmd = bundletool_cmd + [
        "build-apks",
        f"--bundle={aab}",
        f"--output={apks_path}",
        "--mode=universal",
        "--overwrite",
    ]
    # CI uses a fresh development key, never a local/release signing identity.
    # Password files stay private; command/log text contains references only.
    ci_key = os.environ.get("SEDS_GS_CI_ANDROID_KEYSTORE", "")
    ci_password_file = os.environ.get("SEDS_GS_CI_ANDROID_KEYSTORE_PASSWORD_FILE", "")
    if ci_key or ci_password_file:
        if not ci_key or not ci_password_file:
            raise RuntimeError("CI Android development signing is incompletely configured")
        key_path = Path(ci_key)
        if not key_path.is_file() or key_path.is_symlink():
            raise FileNotFoundError("CI Android development keystore is not a regular file")
        password_path = Path(ci_password_file)
        if not password_path.is_file() or password_path.is_symlink():
            raise FileNotFoundError("CI Android development password file is not a regular file")
        cmd += [f"--ks={key_path}", "--ks-key-alias=androiddebugkey",
                f"--ks-pass=file:{password_path}", f"--key-pass=file:{password_path}"]
    run(cmd, cwd=frontend_dir)

    with zipfile.ZipFile(apks_path, "r") as zf:
        apk_member = next((n for n in zf.namelist() if n.endswith("universal.apk")), None)
        if apk_member is None:
            raise RuntimeError(f"bundletool output did not contain universal.apk: {apks_path}")
        with zf.open(apk_member) as src, apk_path.open("wb") as raw_dst:
            dst = cast(BinaryIO, raw_dst)
            shutil.copyfileobj(src, dst)

    rename_android_artifacts(frontend_dir)
    cleanup_android_dist_artifacts(frontend_dir)
    final_apk = dist / f"{ANDROID_APP_NAME}.apk"
    if not final_apk.exists():
        final_apks = sorted(dist.glob("*.apk"))
        final_apk = final_apks[-1] if final_apks else apk_path
    print(f"✅ Android APK created: {final_apk}")
    return final_apk


def _resolve_adb(env: Optional[dict[str, str]] = None) -> str:
    merged = dict(os.environ)
    if env:
        merged.update(env)
    adb_path = _which_in_path("adb", str(merged.get("PATH", "")))
    adb = str(adb_path) if adb_path is not None else None
    if adb:
        return adb
    raise FileNotFoundError("adb not found on PATH")


def _list_adb_devices(frontend_dir: Path, env: Optional[dict[str, str]] = None) -> list[str]:
    adb = _resolve_adb(env)
    out = run_capture([adb, "devices"], cwd=frontend_dir, env=env)
    serials: list[str] = []
    for line in out.splitlines():
        line = line.strip()
        if not line or line.startswith("List of devices attached"):
            continue
        parts = line.split()
        if len(parts) >= 2 and parts[1] == "device":
            serials.append(parts[0])
    return serials


def _adb_shell_text(frontend_dir: Path, serial: str, env: Optional[dict[str, str]], *args: str) -> str:
    adb = _resolve_adb(env)
    return run_capture([adb, "-s", serial, "shell", *args], cwd=frontend_dir, env=env).strip()


def _wait_for_android_package_manager(
        frontend_dir: Path,
        serial: str,
        env: Optional[dict[str, str]] = None,
        *,
        timeout_seconds: float = 90.0,
) -> None:
    adb = _resolve_adb(env)
    deadline = time.time() + timeout_seconds

    run([adb, "-s", serial, "wait-for-device"], cwd=frontend_dir, env=env)

    last_status = "device not ready"
    while time.time() < deadline:
        try:
            boot_completed = _adb_shell_text(
                frontend_dir,
                serial,
                env,
                "getprop",
                "sys.boot_completed",
            )
            if boot_completed != "1":
                last_status = f"sys.boot_completed={boot_completed or '<empty>'}"
                time.sleep(1.0)
                continue

            service_list = _adb_shell_text(frontend_dir, serial, env, "service", "list")
            if "package:" not in service_list and "package]" not in service_list:
                last_status = "Package Manager service not published yet"
                time.sleep(1.0)
                continue

            pm_path = _adb_shell_text(frontend_dir, serial, env, "cmd", "package", "path", "android")
            if "package:" not in pm_path:
                last_status = f"cmd package path android -> {pm_path or '<empty>'}"
                time.sleep(1.0)
                continue

            return
        except subprocess.CalledProcessError as exc:
            last_status = f"adb shell failed: {_cmd_to_str(exc.cmd)}"
            time.sleep(1.0)

    raise RuntimeError(
        "Android device/emulator connected, but Package Manager never became ready. "
        f"Last status: {last_status}. Wait for the emulator to finish booting, or cold-boot/wipe it if it is stuck."
    )


def _install_android_apk_with_fallbacks(
        frontend_dir: Path,
        serial: str,
        apk: Path,
        env: Optional[dict[str, str]] = None,
) -> None:
    adb = _resolve_adb(env)
    attempts: list[tuple[str, list[str]]] = [
        ("streamed", [adb, "-s", serial, "install", "-r", str(apk)]),
        ("no-streaming", [adb, "-s", serial, "install", "--no-streaming", "-r", str(apk)]),
    ]

    remote_apk = f"/data/local/tmp/{apk.name}"
    attempts.append(
        (
            "push+pm",
            [adb, "-s", serial, "shell", "pm", "install", "-r", remote_apk],
        )
    )

    failures: list[str] = []
    for mode, cmd in attempts:
        try:
            if mode == "push+pm":
                run([adb, "-s", serial, "push", str(apk), remote_apk], cwd=frontend_dir, env=env)
            run(cmd, cwd=frontend_dir, env=env)
            if mode == "push+pm":
                try:
                    run([adb, "-s", serial, "shell", "rm", "-f", remote_apk], cwd=frontend_dir, env=env)
                except subprocess.CalledProcessError:
                    pass
            return
        except subprocess.CalledProcessError as exc:
            failures.append(f"{mode}: exit {exc.returncode}")
            if mode == "push+pm":
                try:
                    run([adb, "-s", serial, "shell", "rm", "-f", remote_apk], cwd=frontend_dir, env=env)
                except subprocess.CalledProcessError:
                    pass
            time.sleep(1.0)

    raise RuntimeError(
        "Android APK install failed after all fallback modes "
        f"({', '.join(failures)}). The emulator is likely unstable; cold-boot or wipe it and retry."
    )


def install_android_apk(frontend_dir: Path, apk_path: Optional[Path] = None) -> tuple[str, Path]:
    env = _ensure_android_env(frontend_dir, None)
    devices = _list_adb_devices(frontend_dir, env)
    if not devices:
        raise RuntimeError("No Android emulator/device found. Start an emulator or connect a device first.")
    if len(devices) > 1:
        raise RuntimeError(f"Multiple Android devices found: {', '.join(devices)}. Leave only one connected.")

    adb = _resolve_adb(env)
    apk = apk_path
    if apk is None:
        candidates = sorted(dist_dir(frontend_dir).glob("*.apk"))
        apk = candidates[-1] if candidates else None
    if apk is None or not apk.exists():
        raise FileNotFoundError(f"No Android .apk artifact found in {dist_dir(frontend_dir)}")

    serial = devices[0]
    _wait_for_android_package_manager(frontend_dir, serial, env)
    _install_android_apk_with_fallbacks(frontend_dir, serial, apk, env)
    print(f"✅ Installed Android APK on {serial}: {apk}")
    return serial, apk


def _bundle_identifier(frontend_dir: Path) -> str:
    dioxus_toml = frontend_dir / "Dioxus.toml"
    if not dioxus_toml.exists():
        raise FileNotFoundError(f"Dioxus.toml not found: {dioxus_toml}")
    if tomllib is None:
        raise RuntimeError("Python tomllib is required to read Dioxus.toml")
    with dioxus_toml.open("rb") as f:
        data = tomllib.load(f)
    bundle = data.get("bundle") or {}
    identifier = bundle.get("identifier")
    if not identifier:
        raise RuntimeError(f"bundle.identifier missing in {dioxus_toml}")
    return str(identifier)


def _sanitize_screenshot_stem(name: str) -> str:
    stem = re.sub(r"[^A-Za-z0-9._-]+", "_", name.strip())
    stem = stem.strip("._-")
    return stem or "screenshot"


def _parse_screenshot_delay(raw: Optional[str]) -> float:
    if raw is None:
        return 1.5
    try:
        value = float(raw)
    except ValueError as exc:
        raise RuntimeError(f"Invalid screenshot_delay '{raw}'") from exc
    if value < 0:
        raise RuntimeError("screenshot_delay must be >= 0")
    return value


def _resolve_screenshot_output_dir(repo_root: Path, raw: Optional[str]) -> Path:
    if raw:
        out = Path(raw)
        if not out.is_absolute():
            out = repo_root / out
    else:
        out = repo_root / "artifacts" / "screenshots"
    out.mkdir(parents=True, exist_ok=True)
    return out


def _parse_size_arg(raw: Optional[str], *, default: tuple[int, int], label: str) -> tuple[int, int]:
    if raw is None:
        return default
    m = re.fullmatch(r"\s*(\d{2,5})[xX](\d{2,5})\s*", raw)
    if not m:
        raise RuntimeError(f"Invalid {label} '{raw}', expected WIDTHxHEIGHT")
    width = int(m.group(1))
    height = int(m.group(2))
    if width < 200 or height < 200:
        raise RuntimeError(f"{label} must be at least 200x200")
    return width, height


def _write_screenshot_manifest(output_dir: Path, lines: list[str]) -> None:
    manifest = output_dir / "manifest.txt"
    manifest.write_text("\n".join(lines).strip() + "\n", encoding="utf-8")


def _osascript_capture(lines: list[str], cwd: Path) -> str:
    cmd = ["osascript"]
    for line in lines:
        cmd.extend(["-e", line])
    return run_capture(cmd, cwd=cwd).strip()


def _kill_app(process_name: str, cwd: Path) -> None:
    try:
        _osascript_capture([f'tell application "{process_name}" to quit'], cwd)
    except subprocess.CalledProcessError:
        pass


def _macos_bundle_info(app: Path) -> tuple[str, str]:
    plist_path = app / "Contents" / "Info.plist"
    if not plist_path.exists():
        raise FileNotFoundError(f"Info.plist not found in app bundle: {plist_path}")
    with plist_path.open("rb") as f:
        info = plistlib.load(f)
    bundle_id = info.get("CFBundleIdentifier")
    executable = info.get("CFBundleExecutable")
    if not bundle_id:
        raise RuntimeError(f"CFBundleIdentifier missing in {plist_path}")
    if not executable:
        raise RuntimeError(f"CFBundleExecutable missing in {plist_path}")
    return str(bundle_id), str(executable)


def _kill_macos_app(bundle_id: str, executable: str, cwd: Path) -> None:
    try:
        _osascript_capture([f'tell application id "{bundle_id}" to quit'], cwd)
    except subprocess.CalledProcessError:
        pass
    try:
        run(["pkill", "-x", executable], cwd=cwd)
    except subprocess.CalledProcessError:
        pass


def _open_macos_app_for_capture(frontend_dir: Path) -> tuple[Path, str, str, int]:
    if platform.system() != "Darwin":
        print("Error: macOS screenshot requires macOS.", file=sys.stderr)
        sys.exit(1)

    app = app_bundle_path(frontend_dir)
    if not app.exists():
        raise FileNotFoundError(f"App bundle not found: {app}")

    bundle_id, executable = _macos_bundle_info(app)
    _kill_macos_app(bundle_id, executable, frontend_dir)
    run(["open", "-na", str(app)], cwd=frontend_dir)
    pid = -1
    for _ in range(60):
        try:
            out = run_capture(["pgrep", "-n", "-x", executable], cwd=frontend_dir).strip()
            if out:
                pid = int(out.splitlines()[-1].strip())
                break
        except subprocess.CalledProcessError:
            pass
        time.sleep(0.1)
    if pid <= 0:
        raise RuntimeError(f"Timed out waiting for macOS app process '{executable}'")
    return app, bundle_id, executable, pid


def _resize_macos_capture_window(
        frontend_dir: Path,
        process_pid: int,
        *,
        window_size: tuple[int, int],
        origin: tuple[int, int] = (80, 80),
) -> tuple[int, int, int, int]:
    width, height = window_size
    origin_x, origin_y = origin
    bounds = _osascript_capture(
        [
            'tell application "System Events"',
            f'set targetProc to first process whose unix id is {process_pid}',
            'tell targetProc',
            'set frontmost to true',
            'repeat 60 times',
            'if (count of windows) > 0 then exit repeat',
            'delay 0.1',
            'end repeat',
            'if (count of windows) is 0 then error "App window did not appear in time"',
            f'set position of front window to {{{origin_x}, {origin_y}}}',
            f'set size of front window to {{{width}, {height}}}',
            'delay 0.15',
            'set winPos to position of front window',
            'set winSize to size of front window',
            'return (item 1 of winPos as string) & "," & (item 2 of winPos as string) & "," & (item 1 of winSize as '
            'string) & "," & (item 2 of winSize as string)',
            'end tell',
            'end tell',
        ],
        frontend_dir,
    )
    try:
        x_str, y_str, w_str, h_str = [part.strip() for part in bounds.split(",", 3)]
        return int(x_str), int(y_str), int(w_str), int(h_str)
    except Exception as exc:
        raise RuntimeError(f"Failed to parse macOS window bounds: {bounds}") from exc


def _capture_macos_window_region(frontend_dir: Path, output_path: Path, region: tuple[int, int, int, int]) -> None:
    x, y, w, h = region
    run(["screencapture", "-x", "-R", f"{x},{y},{w},{h}", str(output_path)], cwd=frontend_dir)


def _fit_preview_window_size(
        target_size: tuple[int, int],
        *,
        max_width: int = 1600,
        max_height: int = 1400,
) -> tuple[int, int]:
    target_width, target_height = target_size
    scale = min(max_width / target_width, max_height / target_height, 1.0)
    width = max(320, int(round(target_width * scale)))
    height = max(320, int(round(target_height * scale)))
    return width, height


def _capture_macos_app_content(
        frontend_dir: Path,
        output_path: Path,
        *,
        window_region: tuple[int, int, int, int],
        target_size: tuple[int, int],
        top_chrome_px: int = 32,
) -> None:
    x, y, w, h = window_region
    content_y = y + top_chrome_px
    content_h = h - top_chrome_px
    if content_h <= 0:
        raise RuntimeError(f"Invalid content height after cropping macOS chrome: {window_region}")

    with tempfile.TemporaryDirectory(prefix="gs26-shot-") as temp_dir_name:
        raw_path = Path(temp_dir_name) / "raw.png"
        _capture_macos_window_region(frontend_dir, raw_path, (x, content_y, w, content_h))
        target_width, target_height = target_size
        run(
            ["sips", "-z", str(target_height), str(target_width), str(raw_path), "--out", str(output_path)],
            cwd=frontend_dir,
        )


def _adb_shell_capture(frontend_dir: Path, serial: str, env: Optional[dict[str, str]], *args: str) -> str:
    adb = _resolve_adb(env)
    return run_capture([adb, "-s", serial, "shell", *args], cwd=frontend_dir, env=env)


def _android_override_value(wm_output: str, label: str) -> Optional[str]:
    pat = re.compile(rf"{label}:\s*([0-9x]+)", re.IGNORECASE)
    m = pat.search(wm_output)
    return m.group(1) if m else None


def _restore_android_screen_config(
        frontend_dir: Path,
        serial: str,
        env: Optional[dict[str, str]],
        *,
        prior_size_override: Optional[str],
        prior_density_override: Optional[str],
) -> None:
    adb = _resolve_adb(env)
    if prior_size_override:
        run([adb, "-s", serial, "shell", "wm", "size", prior_size_override], cwd=frontend_dir, env=env)
    else:
        run([adb, "-s", serial, "shell", "wm", "size", "reset"], cwd=frontend_dir, env=env)

    if prior_density_override:
        run([adb, "-s", serial, "shell", "wm", "density", prior_density_override], cwd=frontend_dir, env=env)
    else:
        run([adb, "-s", serial, "shell", "wm", "density", "reset"], cwd=frontend_dir, env=env)


def capture_android_screenshot(
        frontend_dir: Path,
        *,
        output_dir: Path,
        delay_seconds: float,
        filename_stem: Optional[str] = None,
        screen_size: Optional[tuple[int, int]] = None,
) -> Path:
    env = _ensure_android_env(frontend_dir, None)
    devices = _list_adb_devices(frontend_dir, env)
    if not devices:
        raise RuntimeError("No Android emulator/device found. Start an emulator or connect a device first.")
    if len(devices) > 1:
        raise RuntimeError(f"Multiple Android devices found: {', '.join(devices)}. Leave only one connected.")

    adb = _resolve_adb(env)
    serial = devices[0]
    package_id = _bundle_identifier(frontend_dir)
    remote_path = f"/sdcard/{_sanitize_screenshot_stem(filename_stem or package_id)}.png"
    local_name = f"{_sanitize_screenshot_stem(filename_stem or package_id)}.png"
    local_path = output_dir / local_name
    prior_size_override = _android_override_value(
        _adb_shell_capture(frontend_dir, serial, env, "wm", "size"),
        "Override size",
    )
    prior_density_override = _android_override_value(
        _adb_shell_capture(frontend_dir, serial, env, "wm", "density"),
        "Override density",
    )

    try:
        if screen_size:
            width, height = screen_size
            print(f"Setting Android capture size on {serial} to {width}x{height}")
            run([adb, "-s", serial, "shell", "wm", "size", f"{width}x{height}"], cwd=frontend_dir, env=env)

        print(f"Launching Android app on {serial}: {package_id}")
        run(
            [adb, "-s", serial, "shell", "monkey", "-p", package_id, "-c", "android.intent.category.LAUNCHER", "1"],
            cwd=frontend_dir,
            env=env,
        )
        if delay_seconds > 0:
            print(f"Waiting {delay_seconds:.1f}s before Android screenshot capture")
            time.sleep(delay_seconds)

        run([adb, "-s", serial, "shell", "rm", "-f", remote_path], cwd=frontend_dir, env=env)
        run([adb, "-s", serial, "shell", "screencap", "-p", remote_path], cwd=frontend_dir, env=env)
        run([adb, "-s", serial, "pull", remote_path, str(local_path)], cwd=frontend_dir, env=env)
        run([adb, "-s", serial, "shell", "rm", "-f", remote_path], cwd=frontend_dir, env=env)
    finally:
        _restore_android_screen_config(
            frontend_dir,
            serial,
            env,
            prior_size_override=prior_size_override,
            prior_density_override=prior_density_override,
        )

    print(f"Android screenshot saved: {local_path}")
    return local_path


def clear_app_bundle(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    bundles = [dist / APP_BUNDLE_NAME, dist / MACOS_ALT_APP_BUNDLE_NAME, dist / LEGACY_APP_BUNDLE_NAME]
    for bundle in bundles:
        if bundle.exists():
            print(f"Removing existing app bundle: {bundle}")
            shutil.rmtree(bundle)

    dmgs = [dist / f"{APP_NAME}.dmg", dist / f"{LEGACY_APP_NAME}.dmg"]
    for dmg in dmgs:
        if dmg.exists():
            print(f"Removing existing dmg: {dmg}")
            dmg.unlink()
    remove_legacy_dmgs(frontend_dir)


def clear_ios_dx_bundle_cache(frontend_dir: Path, debug_mode: bool) -> None:
    profile = "debug" if debug_mode else "release"
    root = _dx_out_root(frontend_dir) / _frontend_package_name(frontend_dir) / profile / "ios"
    for name in (APP_BUNDLE_NAME, MACOS_ALT_APP_BUNDLE_NAME, LEGACY_APP_BUNDLE_NAME):
        path = root / name
        if path.is_symlink() or path.is_file():
            path.unlink()
        elif path.is_dir():
            shutil.rmtree(path)


def clear_ios_staging_bundle(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    bundles = [dist / APP_BUNDLE_NAME, dist / MACOS_ALT_APP_BUNDLE_NAME, dist / LEGACY_APP_BUNDLE_NAME]
    for bundle in bundles:
        if bundle.exists():
            print(f"Removing existing iOS staging bundle: {bundle}")
            shutil.rmtree(bundle)


def clear_android_staging_artifacts(frontend_dir: Path) -> None:
    dist = dist_dir(frontend_dir)
    if not dist.exists():
        return

    for item in sorted(dist.iterdir()):
        if not item.is_file():
            continue
        name = item.name
        if not (
                name.startswith("app-debug")
                or name.startswith("app-release")
                or name.startswith(f"{LEGACY_APP_NAME}-")
                or name.startswith(f"{APP_NAME}-")
                or name.startswith(f"{ANDROID_APP_NAME}-")
        ):
            continue
        if item.suffix.lower() not in {".apk", ".aab", ".apks"}:
            continue
        print(f"Removing existing Android staging artifact: {item}")
        item.unlink()


def rename_macos_dmg(frontend_dir: Path) -> Optional[Path]:
    dist = dist_dir(frontend_dir)
    expected = dist / f"{APP_NAME}.dmg"
    legacy = dist / f"{LEGACY_APP_NAME}.dmg"

    if expected.exists():
        return expected

    if legacy.exists():
        print(f"Renaming macOS dmg: {legacy.name} -> {expected.name}")
        legacy.rename(expected)
        return expected

    dmgs = sorted(dist.glob("*.dmg"))
    if not dmgs:
        print("Warning: no macOS .dmg found to rename.", file=sys.stderr)
        return None

    if len(dmgs) == 1:
        src = dmgs[0]
        print(f"Renaming macOS dmg: {src.name} -> {expected.name}")
        if expected.exists():
            expected.unlink()
        src.rename(expected)
        return expected

    print("Warning: multiple .dmg files found; leaving as-is.", file=sys.stderr)
    return None


def _macos_dmg_allocation(source: Path) -> dict[str, int]:
    """Budget logical data independently of APFS compression/sparse allocation."""
    block = 4096
    logical = 0
    allocated = block  # Root directory.
    entries = 1
    for directory, dirs, files in os.walk(source, followlinks=False):
        for name in dirs + files:
            item = Path(directory) / name
            size = item.lstat().st_size
            entries += 1
            logical += size
            # Include symlink and directory metadata without following links.
            allocated += max(block, ((size + block - 1) // block) * block)
    # Allow 25% plus 64MiB for filesystem/catalog overhead, rounded up to MiB.
    # This is an explicit packaging budget, not a measured hdiutil requirement.
    mib = 1 << 20
    image_mib = ((allocated * 5 + 3) // 4 + 64 * mib + mib - 1) // mib
    return {"logical_bytes": logical, "rounded_payload_bytes": allocated,
            "entries": entries, "image_mib": image_mib}


def _macos_major_version() -> int:
    try:
        return int(platform.mac_ver()[0].split(".")[0])
    except ValueError:
        return 0


# macOS 27 deprecates `hdiutil create` and `hdiutil imageinfo` (a WARNING on
# every call, fatal in CI) in favour of `diskutil image`. Older hosts, such as
# the macos-15-intel runner, keep hdiutil.
DISKUTIL_IMAGE_MIN_MACOS = 27


# `hdiutil create` sometimes fails with "Resource busy" while the disk-image
# service is still releasing a previous image (seen on the macos-15-intel CI
# runner). The image is written with -ov, so the same command is simply retried.
DMG_CREATE_ATTEMPTS = 4
DMG_CREATE_RETRY_SECONDS = 5


def _create_macos_dmg(frontend_dir: Path, source: Path, target: Path, image_mib: int) -> None:
    for attempt in range(1, DMG_CREATE_ATTEMPTS + 1):
        try:
            _create_macos_dmg_once(frontend_dir, source, target, image_mib)
            return
        except subprocess.CalledProcessError:
            if attempt == DMG_CREATE_ATTEMPTS:
                raise
            print(f"DMG creation failed (attempt {attempt} of {DMG_CREATE_ATTEMPTS}); "
                  f"retrying in {DMG_CREATE_RETRY_SECONDS * attempt} s")
            if target.exists() and not target.is_symlink():
                target.unlink()
            time.sleep(DMG_CREATE_RETRY_SECONDS * attempt)


def _create_macos_dmg_once(frontend_dir: Path, source: Path, target: Path, image_mib: int) -> None:
    if _macos_major_version() >= DISKUTIL_IMAGE_MIN_MACOS:
        # `create from` sizes the image itself and cannot overwrite (the
        # target was removed above). Its default format is ULFO, so UDZO is
        # explicit. It takes no HFS+ option; the volume is APFS (macOS 13+
        # minimum, so readable everywhere the app runs).
        run(["diskutil", "image", "create", "from", "--format", "UDZO", "--volumeName", APP_NAME,
             str(source), str(target)], cwd=frontend_dir)
        return
    run(
        [
            "hdiutil",
            "create",
            "-volname",
            APP_NAME,
            "-srcfolder",
            str(source),
            "-ov",
            "-format",
            "UDZO",
            "-fs",
            "HFS+",
            "-size",
            f"{image_mib}m",
            str(target),
        ],
        cwd=frontend_dir,
    )


def _inspect_macos_dmg(frontend_dir: Path, target: Path) -> None:
    if _macos_major_version() >= DISKUTIL_IMAGE_MIN_MACOS:
        info = plistlib.loads(run_capture(["diskutil", "image", "info", "--plist", str(target)],
                                          cwd=frontend_dir).encode("utf-8"))
        print("macOS DMG info: " + json.dumps({k: info.get(k) for k in ("Image Format", "Format Description")
                                               if k in info}, sort_keys=True))
        if info.get("Image Format") != "UDZO":
            raise RuntimeError(f"DMG format is {info.get('Image Format')!r}, expected UDZO: {target}")
    else:
        run(["hdiutil", "imageinfo", str(target)], cwd=frontend_dir)
    # `hdiutil verify` prints no deprecation warning on macOS 27 (CI run 45768623479).
    run(["hdiutil", "verify", str(target)], cwd=frontend_dir)


def rebuild_macos_dmg(frontend_dir: Path) -> Optional[Path]:
    dist = dist_dir(frontend_dir)
    app = rename_macos_app_bundle(frontend_dir) or app_bundle_path(frontend_dir)
    if not app.exists():
        raise FileNotFoundError(f"App bundle not found: {app}")

    target = dist / f"{APP_NAME}.dmg"
    legacy = dist / f"{LEGACY_APP_NAME}.dmg"

    for dmg in [target, legacy]:
        if dmg.exists():
            dmg.unlink()

    print(f"Creating macOS dmg: {target.name}")
    with tempfile.TemporaryDirectory(prefix="gs26_dmg_") as temp_dir:
        temp_path = Path(temp_dir)
        allocation = _macos_dmg_allocation(app)
        print("macOS DMG allocation: " + json.dumps({
            **allocation, "filesystem": "HFS+", "source": str(app),
            "staging_free_bytes": shutil.disk_usage(temp_path).free,
            "output_free_bytes": shutil.disk_usage(dist).free,
        }, sort_keys=True))
        # Preserve actual host-capacity evidence separately from image sizing.
        run(["df", "-Pk", str(app), str(dist), str(temp_path)], cwd=frontend_dir)
        run(["du", "-sk", str(app)], cwd=frontend_dir)
        staged_app = temp_path / APP_BUNDLE_NAME
        shutil.copytree(app, staged_app, symlinks=True)
        os.symlink("/Applications", temp_path / "Applications")
        _create_macos_dmg(frontend_dir, temp_path, target, allocation["image_mib"])
    if not target.is_file():
        raise FileNotFoundError(f"Disk image tool did not produce the requested DMG: {target}")
    _inspect_macos_dmg(frontend_dir, target)
    return target


def _pick_codesign_identity(frontend_dir: Path, regex: str, pick: str) -> str:
    out = run_capture(["security", "find-identity", "-v", "-p", "codesigning"], cwd=frontend_dir)
    matches: list[str] = []
    pat = re.compile(r'^\s*\d+\)\s+[0-9A-Fa-f]+\s+"([^"]+)"\s*$')
    rx = re.compile(regex)

    for line in out.splitlines():
        m = pat.match(line.strip())
        if not m:
            continue
        name = m.group(1)
        if rx.search(name):
            matches.append(name)

    if not matches:
        raise RuntimeError(f"No matching code signing identities for regex: {regex}")

    if pick == "first":
        return matches[-1]
    return matches[0]


def _macos_signing_identity(frontend_dir: Path) -> str:
    """The Developer ID identity used for the app and DMG.

    MACOS_SIGNING_IDENTITY names it exactly (the release workflow sets it from
    the certificate it imported); it must be a valid identity in the keychain
    search list. Otherwise CERT_REGEX/CERT_PICK choose, as before.
    """
    exact = os.environ.get("MACOS_SIGNING_IDENTITY", "").strip()
    if exact:
        return _pick_codesign_identity(frontend_dir, "^" + re.escape(exact) + "$", "newest")
    cert_regex = os.environ.get("CERT_REGEX", r"^Developer ID Application:")
    cert_pick = os.environ.get("CERT_PICK", "newest")
    return _pick_codesign_identity(frontend_dir, cert_regex, cert_pick)


def _macos_entitlements_path(frontend_dir: Path) -> Optional[Path]:
    ent = os.environ.get("MACOS_ENTITLEMENTS", "").strip()
    if not ent:
        # The hardened runtime denies camera and microphone access unless the
        # signature carries the device entitlements (voice, camera sharing).
        default = frontend_dir / "platform" / "macos" / "entitlements.plist"
        return default if default.exists() else None
    p = Path(ent)
    if not p.is_absolute():
        p = frontend_dir / p
    if not p.exists():
        raise FileNotFoundError(f"Entitlements file not found: {p}")
    return p


def sign_macos_app_and_dmg(
        frontend_dir: Path,
        include_dmg: bool = True,
        **_ignored: object,
) -> None:
    if platform.system() != "Darwin":
        print("Error: macOS signing requires macOS.", file=sys.stderr)
        sys.exit(1)

    app = rename_macos_app_bundle(frontend_dir) or app_bundle_path(frontend_dir)
    if not app.exists():
        raise FileNotFoundError(f"App bundle not found: {app}")

    identity = _macos_signing_identity(frontend_dir)
    entitlements = _macos_entitlements_path(frontend_dir)

    print(f"Signing macOS app with identity: {identity}")
    sign_cmd = [
        "codesign",
        "--force",
        "--options",
        "runtime",
        "--timestamp",
        "--sign",
        identity,
    ]
    if entitlements:
        sign_cmd.extend(["--entitlements", str(entitlements)])
    sign_cmd.extend(["--deep", str(app)])
    run(sign_cmd, cwd=frontend_dir)

    if not include_dmg:
        return

    dmg = rebuild_macos_dmg(frontend_dir)
    if not dmg:
        dmg = rename_macos_dmg(frontend_dir)
    if not dmg or not dmg.exists():
        print("Warning: no macOS .dmg found to sign.", file=sys.stderr)
        return

    sign_macos_dmg(frontend_dir, dmg, identity)


def sign_macos_dmg(frontend_dir: Path, dmg: Path, identity: str) -> None:
    print(f"Signing macOS dmg with identity: {identity}")
    run(
        [
            "codesign",
            "--force",
            "--timestamp",
            "--sign",
            identity,
            str(dmg),
        ],
        cwd=frontend_dir,
    )


def verify_macos_distribution(frontend_dir: Path, target: Path) -> None:
    print(f"Validating stapled notarization ticket: {target.name}")
    run(["xcrun", "stapler", "validate", str(target)], cwd=frontend_dir)
    print(f"Assessing Gatekeeper acceptance: {target.name}")
    if target.suffix.lower() == ".dmg":
        run(
            [
                "spctl",
                "--assess",
                "--type",
                "open",
                "--context",
                "context:primary-signature",
                "-vv",
                str(target),
            ],
            cwd=frontend_dir,
        )
    else:
        run(["spctl", "--assess", "--type", "execute", "-vv", str(target)], cwd=frontend_dir)


def _notarization_auth(frontend_dir: Path) -> list[str]:
    profile = os.environ.get("NOTARY_PROFILE", "").strip()
    if profile:
        # NOTARY_KEYCHAIN selects a keychain outside the search list, e.g. the
        # release workflow's temporary keychain holding the stored profile.
        keychain = os.environ.get("NOTARY_KEYCHAIN", "").strip()
        return ["--keychain-profile", profile, *(["--keychain", keychain] if keychain else [])]
    apple_id = os.environ.get("NOTARY_APPLE_ID", "").strip()
    team_id = os.environ.get("NOTARY_TEAM_ID", "").strip()
    password = os.environ.get("NOTARY_PASSWORD", "").strip()
    if apple_id and team_id and password:
        return ["--apple-id", apple_id, "--team-id", team_id, "--password", password]
    if apple_id or team_id or password:
        raise RuntimeError("Set all of NOTARY_APPLE_ID, NOTARY_TEAM_ID and NOTARY_PASSWORD, or use NOTARY_PROFILE.")
    # Query attributes only, never credential data. Includes the data-protection
    # Keychain used by notarytool as well as legacy file-based keychains.
    result = subprocess.run(["xcrun", "swift", str(_workspace_root(frontend_dir) / "scripts/notary_profiles.swift")],
                            cwd=frontend_dir, capture_output=True, text=True, check=True)
    profiles = sorted(set(json.loads(result.stdout)))
    if len(profiles) == 1:
        print("Using the sole stored notarization profile.")
        return ["--keychain-profile", profiles[0]]
    if profiles:
        raise RuntimeError("Multiple notarization profiles found; select one using NOTARY_PROFILE.")
    raise RuntimeError("No notarization profile found. Store credentials with xcrun notarytool store-credentials, or set NOTARY_PROFILE.")


def _require_android_release_settings(frontend_dir: Path) -> dict[str, str]:
    settings = _android_signing_settings(frontend_dir)
    if not Path(settings["ANDROID_KEYSTORE_PATH"]).is_file():
        raise RuntimeError("--final requires an Android release keystore (ANDROID_KEYSTORE_PATH).")
    missing = [key for key in ("ANDROID_KEY_ALIAS", "ANDROID_KEYSTORE_PASSWORD", "ANDROID_KEY_PASSWORD") if not settings[key]]
    if missing:
        raise RuntimeError("--final requires Android release signing credentials: " + ", ".join(missing))
    return settings


def _finalize_android_release(frontend_dir: Path, package_type: str) -> None:
    settings = _require_android_release_settings(frontend_dir)
    source = dist_dir(frontend_dir) / f"{ANDROID_APP_NAME}.{package_type}"
    if not source.is_file():
        raise FileNotFoundError(f"Android artifact not found: {source}")
    # Passwords are referenced through the child environment, never command text.
    env = {"GS_ANDROID_STORE_PASSWORD": settings["ANDROID_KEYSTORE_PASSWORD"],
           "GS_ANDROID_KEY_PASSWORD": settings["ANDROID_KEY_PASSWORD"], "LC_ALL": "C"}
    with tempfile.TemporaryDirectory(prefix="final-sign-", dir=source.parent) as temp:
        signed = Path(temp) / source.name
        if package_type == "apk":
            sdk = _detect_android_sdk_root()
            candidates = sorted((sdk / "build-tools").glob("*/apksigner")) if sdk else []
            signer = shutil.which("apksigner") or (str(candidates[-1]) if candidates else None)
            if not signer:
                raise RuntimeError("Android SDK apksigner is required for --final APK signing.")
            run([signer, "sign", "--ks", settings["ANDROID_KEYSTORE_PATH"], "--ks-key-alias", settings["ANDROID_KEY_ALIAS"],
                 "--ks-pass", "env:GS_ANDROID_STORE_PASSWORD", "--key-pass", "env:GS_ANDROID_KEY_PASSWORD",
                 "--out", str(signed), str(source)], cwd=frontend_dir, env=env)
            run([signer, "verify", "--verbose", str(signed)], cwd=frontend_dir, env=env)
        else:
            sign = ["jarsigner", "-keystore", settings["ANDROID_KEYSTORE_PATH"], "-storetype", settings["ANDROID_KEYSTORE_TYPE"],
                    "-storepass:env", "GS_ANDROID_STORE_PASSWORD", "-keypass:env", "GS_ANDROID_KEY_PASSWORD",
                    "-signedjar", str(signed), str(source), settings["ANDROID_KEY_ALIAS"]]
            print(f"Running: {_cmd_to_str(sign)} (cwd={frontend_dir})", flush=True)
            # Print jarsigner's report ourselves and end it with a blank line: newer JDKs end
            # their "Warning:" block without one, and this script's own output must not run
            # into it (scripts/ci/frontend.py reads that block up to the blank line).
            signing = subprocess.run(sign, cwd=frontend_dir, env=os.environ | env, stdout=subprocess.PIPE,
                                     stderr=subprocess.STDOUT)
            report = signing.stdout.decode("utf-8", errors="replace").rstrip("\n")
            if report:
                print(report, flush=True)
            print(flush=True)
            if signing.returncode:
                raise subprocess.CalledProcessError(signing.returncode, sign)
            verification = run_capture(["jarsigner", "-verify", str(signed)], cwd=frontend_dir, env=env)
            if "jar verified." not in verification or "unsigned entries" in verification:
                raise RuntimeError("Android bundle signature verification failed.")
        signed.replace(source)


def finalize_release(frontend_dir: Path, platform_name: str, package_type: str, *, prepare: bool) -> None:
    if prepare:
        if platform_name == "macos": _notarization_auth(frontend_dir)
        elif platform_name == "android": _require_android_release_settings(frontend_dir)
        elif platform_name == "ios": ios_distribution_mobileprovision_path(frontend_dir)
        return
    if platform_name == "macos": notarize_macos(frontend_dir)
    elif platform_name == "android": _finalize_android_release(frontend_dir, package_type)
    # Physical iOS builds already package and verify their distribution IPA.


def _notarytool_submission(output: str) -> dict[str, str]:
    """id/status/message from `notarytool submit --output-format json`."""
    for line in reversed(output.splitlines()):
        line = line.strip()
        if line.startswith("{"):
            try:
                data = json.loads(line)
            except ValueError:
                continue
            return {key: str(data[key]) for key in ("id", "status", "message") if data.get(key) is not None}
    return {}


def notarize_macos(frontend_dir: Path) -> None:
    if platform.system() != "Darwin":
        print("Error: macOS notarization requires macOS.", file=sys.stderr)
        sys.exit(1)

    dmg = rebuild_macos_dmg(frontend_dir)
    if not dmg:
        dmg = rename_macos_dmg(frontend_dir)
    target = dmg if dmg and dmg.exists() else app_bundle_path(frontend_dir)
    if not target.exists():
        raise FileNotFoundError(f"Notarization target not found: {target}")

    if target.suffix.lower() == ".dmg":
        identity = _macos_signing_identity(frontend_dir)
        sign_macos_dmg(frontend_dir, target, identity)

    auth_args = _notarization_auth(frontend_dir)

    print(f"Notarizing macOS artifact: {target.name}")
    try:
        output = run_capture(["xcrun", "notarytool", "submit", str(target), "--wait",
                              "--output-format", "json", *auth_args], cwd=frontend_dir)
        failure = None
    except subprocess.CalledProcessError as error:
        output = (error.output or b"").decode("utf-8", errors="replace")
        failure = error.returncode
    print(output, end="" if output.endswith("\n") else "\n")
    submission = _notarytool_submission(output)
    receipt = os.environ.get("SEDS_GS_NOTARY_RECEIPT", "").strip()
    if receipt:
        Path(receipt).write_text(json.dumps({"artifact": target.name, **submission}, indent=2) + "\n", encoding="utf-8")
    print(f"Notarization submission: id={submission.get('id') or '?'} status={submission.get('status') or '?'}")
    if failure is not None or submission.get("status") != "Accepted":
        if submission.get("id"):
            # The developer log names each rejected binary and the reason.
            subprocess.run(["xcrun", "notarytool", "log", submission["id"], *auth_args], cwd=frontend_dir, check=False)
        raise RuntimeError(f"Notarization was not accepted (status {submission.get('status') or 'unknown'}"
                           + (f", exit {failure}" if failure is not None else "") + ").")
    run(["xcrun", "stapler", "staple", str(target)], cwd=frontend_dir)
    verify_macos_distribution(frontend_dir, target)


def _verify_container_wasm_opt(frontend_dir: Path, env: Optional[dict[str, str]]) -> None:
    """Probe the prepared host tool with the same PATH as the actual build."""
    run(["wasm-opt", "--version"], cwd=frontend_dir, env=env)


def _prebuild_frontend_for_container(frontend_dir: Path) -> None:
    # Prime Cargo dependencies without launching a second Dioxus bundle build.
    print("Container detected → priming cargo for frontend before dx bundle")
    run(["cargo", "fetch"], cwd=frontend_dir)


def _bash_login_path(cwd: Path) -> Optional[str]:
    """
    Return PATH as seen by `bash -lc` (login-ish shell), which is usually
    what you mean by “usual bash env” in containers/dev shells.
    """
    try:
        cmd = ["bash", "-lc", "printf '%s' \"$PATH\""]
        out = subprocess.check_output(cmd, cwd=cwd, env=os.environ)
        p = out.decode("utf-8", errors="replace").strip()
        return p or None
    except Exception:
        return None


def _which_in_path(exe: str, path_value: str) -> Optional[Path]:
    exe_str = os.fspath(exe)

    def _is_executable(path: Path) -> bool:
        try:
            return path.exists() and os.access(path, os.X_OK)
        except OSError:
            return False

    exes = [exe_str]
    if os.name == "nt":
        pathext = os.environ.get("PATHEXT", ".COM;.EXE;.BAT;.CMD")
        for ext in pathext.split(";"):
            ext = ext.strip()
            if not ext:
                continue
            if not ext.startswith("."):
                ext = f".{ext}"
            exes.append(f"{exe_str}{ext.lower()}")
            exes.append(f"{exe_str}{ext.upper()}")

    for raw_dir in path_value.split(os.pathsep):
        if not raw_dir:
            continue
        for name in exes:
            candidate = Path(raw_dir) / name
            if _is_executable(candidate):
                return candidate
    return None


def _is_root_user() -> bool:
    return bool(hasattr(os, "geteuid") and os.geteuid() == 0)


def _find_wasm_opt(path_value: str) -> Optional[Path]:
    path_wasm_opt = _which_in_path("wasm-opt", path_value)
    if path_wasm_opt:
        return path_wasm_opt

    # Fall back to explicit common locations if PATH lookup fails.
    candidates = [
        Path("/usr/local/bin/wasm-opt"),
        Path("/usr/bin/wasm-opt"),
        Path("/opt/binaryen/bin/wasm-opt"),
        Path("/usr/local/bin/binaryen/bin/wasm-opt"),
        Path(str(Path.home() / ".cargo" / "bin" / "wasm-opt")),
    ]
    if _is_root_user():
        candidates.append(Path("/root/.cargo/bin/wasm-opt"))
    for cand in candidates:
        try:
            is_executable = cand.exists() and os.access(cand, os.X_OK)
        except OSError:
            is_executable = False
        if is_executable:
            return cand
    return None


def _find_wasm_bindgen(path_value: str) -> Optional[Path]:
    candidates = [
        Path("/usr/local/bin/wasm-bindgen"),
        Path("/usr/bin/wasm-bindgen"),
        Path(str(Path.home() / ".cargo" / "bin" / "wasm-bindgen")),
    ]
    if _is_root_user():
        candidates.append(Path("/root/.cargo/bin/wasm-bindgen"))
    for cand in candidates:
        try:
            is_executable = cand.exists() and os.access(cand, os.X_OK)
        except OSError:
            is_executable = False
        if is_executable:
            return cand
    return _which_in_path("wasm-bindgen", path_value)


def _parse_semver_triplet(version: str) -> Optional[tuple[int, int, int]]:
    m = re.search(r"(\d+)\.(\d+)\.(\d+)", version)
    if not m:
        return None
    return int(m.group(1)), int(m.group(2)), int(m.group(3))


def _wasm_bindgen_cli_version(bin_path: Path, frontend_dir: Path, env: Optional[dict[str, str]]) -> Optional[str]:
    try:
        out = run_capture([str(bin_path), "--version"], cwd=frontend_dir, env=env).strip()
    except Exception:
        return None
    m = re.search(r"(\d+\.\d+\.\d+)", out)
    return m.group(1) if m else None


def _required_wasm_bindgen_cli_version(frontend_dir: Path) -> Optional[str]:
    # Explicit override wins.
    override = os.environ.get("GS_WASM_BINDGEN_CLI_VERSION", "").strip()
    if override:
        return override

    lock_path = _workspace_root(frontend_dir) / "Cargo.lock"
    if not lock_path.exists():
        return None

    raw = lock_path.read_text(encoding="utf-8", errors="replace")
    versions: list[str] = []

    if tomllib is not None:
        try:
            data = tomllib.loads(raw)
            for pkg in data.get("package", []):
                if pkg.get("name") == "wasm-bindgen":
                    v = str(pkg.get("version", "")).strip()
                    if v:
                        versions.append(v)
        except Exception:
            pass

    if not versions:
        # Fallback parser for lockfile text if tomllib is unavailable/failed.
        blocks = raw.split("[[package]]")
        for block in blocks:
            if 'name = "wasm-bindgen"' not in block:
                continue
            m = re.search(r'version\s*=\s*"([^"]+)"', block)
            if m:
                versions.append(m.group(1))

    if not versions:
        return None

    versions = sorted(
        set(versions),
        key=lambda v: (_parse_semver_triplet(v) or (0, 0, 0), v),
    )
    return versions[-1]


def _ensure_wasm_bindgen_cli(frontend_dir: Path, env: Optional[dict[str, str]]) -> Optional[Path]:
    required = _required_wasm_bindgen_cli_version(frontend_dir)
    path_value = (env or {}).get("PATH", os.environ.get("PATH", ""))
    installed_path = _find_wasm_bindgen(path_value)

    if required is None:
        return installed_path

    installed_version = (
        _wasm_bindgen_cli_version(installed_path, frontend_dir, env) if installed_path else None
    )

    if installed_version == required and installed_path is not None:
        return installed_path

    # Pin the tool to the application's wasm-bindgen ABI, but resolve its own
    # transitive dependencies afresh. Published CLI lockfiles can contain yanked
    # crates (for example der 0.8.0); --locked would keep installing those.
    if installed_path is None:
        print(f"wasm-bindgen-cli not found; installing required version {required}")
        run(
            ["cargo", "install", "wasm-bindgen-cli", "--version", f"={required}"],
            cwd=_workspace_root(frontend_dir),
            env=env,
        )
    else:
        print(
            f"wasm-bindgen-cli version mismatch (have {installed_version or 'unknown'}, "
            f"want {required}); reinstalling"
        )
        run(
            ["cargo", "install", "wasm-bindgen-cli", "--version", f"={required}", "--force"],
            cwd=_workspace_root(frontend_dir),
            env=env,
        )

    refreshed_path = _find_wasm_bindgen((env or {}).get("PATH", os.environ.get("PATH", "")))
    if refreshed_path is None:
        raise RuntimeError("wasm-bindgen-cli install completed but `wasm-bindgen` is still not on PATH")
    actual = _wasm_bindgen_cli_version(refreshed_path, frontend_dir, env)
    if actual != required:
        raise RuntimeError(f"wasm-bindgen-cli install produced {actual or 'an unknown version'}; expected {required}")
    return refreshed_path


def _tail_log_text(max_bytes: int = 131072) -> str:
    if LOG_FILE is None or not LOG_FILE.exists():
        return ""
    try:
        size = LOG_FILE.stat().st_size
        with LOG_FILE.open("rb") as f:
            if size > max_bytes:
                f.seek(size - max_bytes)
            data = f.read()
        return data.decode("utf-8", errors="replace")
    except OSError:
        return ""


def _extract_wasm_bindgen_version_hint(text: str) -> Optional[str]:
    patterns = [
        r"wasm-bindgen(?:-cli)?[^\d]*(\d+\.\d+\.\d+)",
        r"update to [`'\"]?wasm-bindgen[`'\"]?\s+v?(\d+\.\d+\.\d+)",
        r"requires wasm-bindgen(?:-cli)?\s+v?(\d+\.\d+\.\d+)",
    ]
    for pat in patterns:
        m = re.search(pat, text, re.IGNORECASE)
        if m:
            return m.group(1)
    return None


def _parse_semver(version: str) -> Optional[tuple[int, int, int, str]]:
    match = re.match(r"^\s*(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.\-]+))?\s*$", version)
    if not match:
        return None
    return (
        int(match.group(1)),
        int(match.group(2)),
        int(match.group(3)),
        match.group(4) or "",
    )


def _pinned_dioxus_cli_version() -> Optional[str]:
    """The pinned Dioxus CLI version (DIOXUS_CLI_VERSION in scripts/ci/frontend.py, the one source of truth)."""
    path = Path(__file__).resolve().parent / "scripts" / "ci" / "frontend.py"
    try:
        match = re.search(r'^DIOXUS_CLI_VERSION = "([^"]+)"$', path.read_text(encoding="utf-8"), flags=re.MULTILINE)
    except OSError:
        return None
    return match.group(1) if match else None


def _dioxus_cli_install_command() -> str:
    pin = _pinned_dioxus_cli_version()
    return f"cargo install dioxus-cli --version {pin}" if pin else "cargo install dioxus-cli"


def _installed_dx_version(frontend_dir: Path, env: Optional[dict[str, str]]) -> Optional[str]:
    path_value = (env or {}).get("PATH", os.environ.get("PATH", ""))
    try:
        dx_path = _find_dx(path_value)
    except NotDioxusCliError:
        return None
    if dx_path is None:
        return None
    try:
        out = run_capture([str(dx_path), "--version"], cwd=frontend_dir, env=env).strip()
    except Exception:
        return None
    match = re.search(r"(\d+\.\d+\.\d+(?:-[0-9A-Za-z.\-]+)?)", out)
    return match.group(1) if match else None


def _workspace_dioxus_versions(frontend_dir: Path) -> list[str]:
    lock_path = _workspace_root(frontend_dir) / "Cargo.lock"
    if not lock_path.exists():
        return []

    raw = lock_path.read_text(encoding="utf-8", errors="replace")
    versions: list[str] = []

    if tomllib is not None:
        try:
            data = tomllib.loads(raw)
            for pkg in data.get("package", []):
                if pkg.get("name") == "dioxus":
                    version = str(pkg.get("version", "")).strip()
                    if version:
                        versions.append(version)
        except Exception:
            pass

    if not versions:
        blocks = raw.split("[[package]]")
        for block in blocks:
            if 'name = "dioxus"' not in block:
                continue
            match = re.search(r'version\s*=\s*"([^"]+)"', block)
            if match:
                versions.append(match.group(1))

    return sorted(set(versions), key=lambda v: (_parse_semver_triplet(v) or (0, 0, 0), v))


def _dx_patch_ahead_but_compatible(dx_version: Optional[str], dioxus_versions: list[str]) -> bool:
    if not dx_version or not dioxus_versions:
        return False

    dx_semver = _parse_semver(dx_version)
    if dx_semver is None:
        return False

    parsed_versions = [_parse_semver(v) for v in dioxus_versions]
    if any(v is None for v in parsed_versions):
        return False

    dx_major, dx_minor, dx_patch, dx_pre = dx_semver
    for parsed in parsed_versions:
        assert parsed is not None
        major, minor, patch, pre = parsed
        if major != dx_major or minor != dx_minor or pre != dx_pre:
            return False
        if patch > dx_patch:
            return False

    return any(parsed[2] < dx_patch for parsed in parsed_versions if parsed is not None)


DX_VERSION_NOTICE = "dx and dioxus versions are incompatible!"
_DX_NOTICE_ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
_DX_NOTICE_DX = re.compile(r"^\s*•\s*dx version:\s*(\S+)\s*$")
_DX_NOTICE_DIOXUS = re.compile(r"^\s*•\s*dioxus versions:\s*\[([^\]]*)\]\s*$")


def _dx_version_line_filter(dx_version: Optional[str], dioxus_versions: list[str]):
    """Line filter for every `dx` run: rewrites dx's version notice as one Info
    line when the only difference is the CLI being patches ahead on the same
    major.minor line (a CLI-only release, e.g. dx 0.7.12 with dioxus 0.7.10).

    dx logs the check as one ERROR event over three lines (dioxus-cli
    src/workspace.rs check_dioxus_version_against_cli; dx carries on, the exit
    status is not affected):
      "  1.19s ERROR \U0001F6ABdx and dioxus versions are incompatible!"
      "                  • dx version: 0.7.12"
      "                  • dioxus versions: [0.7.10]"
    The decision uses the versions dx itself prints there, falling back to
    `dx_version`/`dioxus_versions` (from `dx --version` and Cargo.lock) for a
    part it does not print. Any other skew, or a notice that does not have this
    shape, passes through unchanged."""
    state: dict = {"held": [], "dx": None, "dioxus": None, "emitted": False}

    def _release() -> list[str]:
        held, state["held"] = state["held"], []
        cli = state["dx"] or dx_version
        libs = state["dioxus"] if state["dioxus"] is not None else list(dioxus_versions)
        if not _dx_patch_ahead_but_compatible(cli, libs):
            return held
        if state["emitted"]:
            return []
        state["emitted"] = True
        return [f"Info: allowing Dioxus patch-version skew (dx {cli}, workspace dioxus {', '.join(libs)}) "
                f"because they share the same major/minor release line.\n"]

    def _filter(line: str) -> list[str]:
        if state["held"]:
            plain = _DX_NOTICE_ANSI.sub("", line)
            if state["dx"] is None and (match := _DX_NOTICE_DX.match(plain)):
                state["dx"] = match.group(1)
                state["held"].append(line)
                return []
            if state["dioxus"] is None and (match := _DX_NOTICE_DIOXUS.match(plain)):
                state["dioxus"] = [v.strip() for v in match.group(1).split(",") if v.strip()]
                state["held"].append(line)
                return _release()
            # The notice ended early: decide on what it showed, then go on.
            return _release() + _filter(line)

        if DX_VERSION_NOTICE in line:
            state.update(held=[line], dx=None, dioxus=None)
            return []

        return [line]

    return _filter


def _looks_like_wasm_bindgen_failure(text: str) -> bool:
    low = text.lower()
    if "wasm-bindgen" not in low:
        return False
    signals = [
        "version",
        "mismatch",
        "incompatible",
        "please update",
        "older versions",
        "out of date",
    ]
    return any(s in low for s in signals)


def _find_brotli(path_value: str) -> Optional[Path]:
    candidates = [
        Path("/usr/local/bin/brotli"),
        Path("/usr/bin/brotli"),
        Path(str(Path.home() / ".cargo" / "bin" / "brotli")),
    ]
    for cand in candidates:
        try:
            is_executable = cand.exists() and os.access(cand, os.X_OK)
        except OSError:
            is_executable = False
        if is_executable:
            return cand
    return _which_in_path("brotli", path_value)


class NotDioxusCliError(RuntimeError):
    """Every `dx` found is some other program (e.g. the deno package runner)."""


_DX_CACHE: dict[str, Optional[Path]] = {}


def _dx_version_line(path: Path) -> Optional[str]:
    try:
        out = subprocess.run(
            [str(path), "--version"],
            capture_output=True,
            text=True,
            timeout=20,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    text = (out.stdout or "").strip() or (out.stderr or "").strip()
    return text.splitlines()[0].strip() if text else ""


def _is_dioxus_version_line(line: Optional[str]) -> bool:
    return bool(line) and line.lower().startswith("dioxus")


def _dx_candidates(path_value: str) -> list[Path]:
    """Every `dx` that could run: each PATH entry in order, then the usual install places."""
    names = ["dx"]
    if os.name == "nt":
        names = ["dx.exe", "dx.cmd", "dx.bat", "dx"]
    found: list[Path] = []
    for raw_dir in path_value.split(os.pathsep):
        if not raw_dir:
            continue
        for name in names:
            found.append(Path(raw_dir) / name)
    found.extend(
        [
            Path("/usr/local/bin/dx"),
            Path("/usr/bin/dx"),
            Path(str(Path.home() / ".cargo" / "bin" / "dx")),
        ]
    )
    if _is_root_user():
        found.append(Path("/root/.cargo/bin/dx"))
    if os.name == "nt":
        found.extend(Path(str(Path.home() / ".cargo" / "bin" / n)) for n in ("dx.exe", "dx.cmd", "dx.bat"))
    unique: list[Path] = []
    seen: set[str] = set()
    for cand in found:
        try:
            if not (cand.exists() and os.access(cand, os.X_OK)) or cand.is_dir():
                continue
            key = os.path.realpath(cand)
        except OSError:
            continue
        if key in seen:
            continue
        seen.add(key)
        unique.append(cand)
    return unique


def _find_dx(path_value: str) -> Optional[Path]:
    """The Dioxus CLI to run.

    Other tools also install a `dx` (Homebrew's deno ships its package runner as
    `dx`), so the first `dx` on PATH is not trusted: each candidate is asked for
    `--version` and the first that says "dioxus" wins. `DX` or `DIOXUS_CLI` in
    the environment names the binary directly. Returns None when no `dx` exists
    at all; raises NotDioxusCliError when only other programs called `dx` exist.
    """
    override = os.environ.get("DIOXUS_CLI") or os.environ.get("DX")
    cache_key = f"{override or ''}\0{path_value}"
    if cache_key in _DX_CACHE:
        return _DX_CACHE[cache_key]

    if override:
        chosen = Path(override)
        line = _dx_version_line(chosen)
        if not _is_dioxus_version_line(line):
            raise NotDioxusCliError(
                f"DX/DIOXUS_CLI points at {chosen} ({line or 'no --version output'}), not the Dioxus CLI"
            )
        print(f"Using Dioxus CLI from DX/DIOXUS_CLI: {chosen} ({line})")
        _DX_CACHE[cache_key] = chosen
        return chosen

    others: list[tuple[Path, str]] = []
    for cand in _dx_candidates(path_value):
        line = _dx_version_line(cand)
        if _is_dioxus_version_line(line):
            if others:
                skipped = ", ".join(f"{p} ({l or 'no --version output'})" for p, l in others)
                print(f"Skipping non-Dioxus dx: {skipped}")
            print(f"Using Dioxus CLI: {cand} ({line})")
            _DX_CACHE[cache_key] = cand
            return cand
        others.append((cand, line or ""))

    if others:
        first, first_line = others[0]
        raise NotDioxusCliError(
            f"the `dx` on PATH is {first} ({first_line or 'no --version output'}), not the Dioxus CLI; "
            f"install dioxus-cli ({_dioxus_cli_install_command()}) or put ~/.cargo/bin first on PATH, "
            "or set DX=/path/to/dioxus/dx"
        )
    _DX_CACHE[cache_key] = None
    return None


def _npm_global_bin_dir(cwd: Path) -> Optional[Path]:
    try:
        prefix = subprocess.check_output(
            ["npm", "prefix", "-g"],
            cwd=cwd,
            env=os.environ,
            text=True,
        ).strip()
    except Exception:
        return None
    if not prefix:
        return None
    bin_dir = Path(prefix) / "bin"
    return bin_dir if bin_dir.exists() else None


def _find_newest_wasm_asset(frontend_dir: Path) -> Optional[Path]:
    assets_dir = frontend_dir / "dist" / "public" / "assets"
    if not assets_dir.exists():
        return None
    candidates = sorted(
        assets_dir.glob("groundstation_frontend_bg-*.wasm"),
        key=lambda p: p.stat().st_mtime,
        reverse=True,
    )
    return candidates[0] if candidates else None


def _manual_optimize_web_wasm(frontend_dir: Path, env: Optional[dict[str, str]], max_size: bool) -> None:
    path_value = (env or {}).get("PATH", os.environ.get("PATH", ""))
    wasm_opt = _find_wasm_opt(path_value)
    if not wasm_opt:
        print("Warning: wasm-opt not found; skipping manual -O3 optimization.", file=sys.stderr)
        return

    targets: list[Path] = []
    canonical = frontend_dir / "dist" / "public" / "wasm" / "groundstation_frontend_bg.wasm"
    if canonical.exists():
        targets.append(canonical)

    newest_asset = _find_newest_wasm_asset(frontend_dir)
    if newest_asset and newest_asset not in targets:
        targets.append(newest_asset)

    if not targets:
        print("Warning: no web wasm artifacts found to optimize.", file=sys.stderr)
        return

    for wasm in targets:
        opt_cmd = [
            str(wasm_opt),
            "-O3",
            "--strip-debug",
            "--strip-producers",
        ]
        if max_size:
            opt_cmd.append("--converge")
        opt_cmd.extend([str(wasm), "-o", str(wasm)])
        print(f"Manual wasm-opt {' '.join(opt_cmd[1:])}: {wasm}")
        run(opt_cmd, cwd=frontend_dir, env=env)


def _compress_web_assets(frontend_dir: Path, env: Optional[dict[str, str]]) -> None:
    public_dir = frontend_dir / "dist" / "public"
    if not public_dir.exists():
        print("Warning: dist/public not found; skipping precompression.", file=sys.stderr)
        return

    exts = {".wasm", ".js", ".css", ".html", ".json", ".svg", ".txt", ".xml", ".map"}
    path_value = (env or {}).get("PATH", os.environ.get("PATH", ""))
    brotli_bin = _find_brotli(path_value)

    gz_count = 0
    br_count = 0
    for src in public_dir.rglob("*"):
        if not src.is_file():
            continue
        if src.suffix in {".gz", ".br"}:
            continue
        if src.suffix.lower() not in exts:
            continue

        gz = src.with_name(f"{src.name}.gz")
        if (not gz.exists()) or (gz.stat().st_mtime < src.stat().st_mtime):
            gz.write_bytes(gzip.compress(src.read_bytes(), compresslevel=9, mtime=0))
            gz_count += 1

        if brotli_bin is not None:
            br = src.with_name(f"{src.name}.br")
            if (not br.exists()) or (br.stat().st_mtime < src.stat().st_mtime):
                run(
                    [str(brotli_bin), "-f", "-q", "11", "-o", str(br), str(src)],
                    cwd=frontend_dir,
                    env=env,
                )
                br_count += 1

    if brotli_bin is None:
        print("Info: `brotli` binary not found; generated gzip assets only.")
    print(f"Precompression complete: gzip={gz_count}, brotli={br_count}")


def _clear_dx_web_cache(frontend_dir: Path) -> None:
    """
    Dioxus can reuse cached web/public asset dirs from both crate-local and
    workspace-root target/ paths, which may repopulate stale hashed assets
    into dist/public on rebuild.
    """
    workspace_root = _workspace_root(frontend_dir)
    target_dirs = {
        frontend_dir / "target",
        workspace_root / "target",
    }

    removed = 0
    for target_dir in target_dirs:
        if not target_dir.exists():
            continue
        for p in target_dir.rglob("web/public/assets"):
            if p.is_dir():
                shutil.rmtree(p, ignore_errors=True)
                removed += 1
        for p in target_dir.rglob("web/public/wasm"):
            if p.is_dir():
                shutil.rmtree(p, ignore_errors=True)
                removed += 1

    if removed:
        print(f"Cleared stale Dioxus web cache dirs: {removed}")


def _prune_stale_hashed_assets(frontend_dir: Path) -> None:
    """
    Keep only the newest hash generation per asset family in dist/public/assets.
    Example:
      groundstation_frontend-dxh<hash>.js
      groundstation_frontend_bg-dxh<hash>.wasm
    Old hash generations (and their .gz/.br variants) are removed.
    """
    assets_dir = frontend_dir / "dist" / "public" / "assets"
    if not assets_dir.exists():
        return

    hashed_re = re.compile(r"^(?P<base>.+)-dxh(?P<hash>[0-9a-f]+)(?P<ext>\.[^.]+)(?P<comp>\.gz|\.br)?$")
    # Allow short overlap between deploys/cached HTML by keeping several hash generations.
    keep_generations = int(os.environ.get("GS_ASSET_HASH_KEEP", "3"))
    keep_generations = max(1, min(keep_generations, 20))

    # key: (base, ext, hash) -> newest mtime among compressed/uncompressed siblings
    hash_mtime: dict[tuple[str, str, str], float] = {}
    parsed: list[tuple[Path, str, str, str]] = []

    for p in assets_dir.iterdir():
        if not p.is_file():
            continue
        m = hashed_re.match(p.name)
        if not m:
            continue
        base = m.group("base")
        h = m.group("hash")
        ext = m.group("ext")
        parsed.append((p, base, ext, h))
        mtime = p.stat().st_mtime
        key = (base, ext, h)
        prev = hash_mtime.get(key)
        if prev is None or mtime > prev:
            hash_mtime[key] = mtime

    # Hashes referenced by current HTML entrypoints are always kept.
    referenced_hashes: set[tuple[str, str, str]] = set()
    html_ref_re = re.compile(r"/(?:\./)?assets/([^\"'?#\s]+)")
    for html in (frontend_dir / "dist" / "public").glob("*.html"):
        try:
            txt = html.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for m in html_ref_re.finditer(txt):
            name = m.group(1)
            hm = hashed_re.match(name)
            if not hm:
                continue
            referenced_hashes.add((hm.group("base"), hm.group("ext"), hm.group("hash")))

    # Keep top-N recent hashes per (base, ext), plus any HTML-referenced hash.
    keep_hashes: set[tuple[str, str, str]] = set(referenced_hashes)
    by_family: dict[tuple[str, str], list[tuple[str, float]]] = {}
    for (base, ext, h), mtime in hash_mtime.items():
        by_family.setdefault((base, ext), []).append((h, mtime))
    for (base, ext), arr in by_family.items():
        arr.sort(key=lambda x: x[1], reverse=True)
        for h, _ in arr[:keep_generations]:
            keep_hashes.add((base, ext, h))

    # A current JS loader can refer to an older-mtime WASM from the shared
    # Dioxus cache. Preserve dependencies of every retained loader, including
    # retained older loaders used by already-open browser tabs.
    asset_ref_re = re.compile(r"[A-Za-z0-9_.-]+-dxh[0-9a-f]+\.[A-Za-z0-9]+")
    inspected: set[Path] = set()
    while True:
        pending = [p for p, base, ext, h in parsed
                   if (base, ext, h) in keep_hashes
                   and p.suffix in {".js", ".css"} and p not in inspected]
        if not pending:
            break
        for loader in pending:
            inspected.add(loader)
            for name in asset_ref_re.findall(loader.read_text(encoding="utf-8", errors="replace")):
                match = hashed_re.fullmatch(name)
                if match:
                    keep_hashes.add((match.group("base"), match.group("ext"), match.group("hash")))

    removed = 0
    for p, base, ext, h in parsed:
        if (base, ext, h) not in keep_hashes:
            try:
                p.unlink()
                removed += 1
            except OSError:
                pass

    if removed:
        print(f"Pruned stale hashed assets: {removed} (kept {keep_generations} generations)")


def _validate_web_asset_references(frontend_dir: Path) -> None:
    """Reject a broken current loader before its output can be published."""
    public = frontend_dir / "dist" / "public"
    asset_ref_re = re.compile(r"[A-Za-z0-9_.-]+-dxh[0-9a-f]+\.[A-Za-z0-9]+")
    pending = list(public.glob("*.html"))
    inspected: set[Path] = set()
    while pending:
        source = pending.pop()
        if source in inspected:
            continue
        inspected.add(source)
        for name in asset_ref_re.findall(source.read_text(encoding="utf-8", errors="replace")):
            asset = public / "assets" / name
            if not asset.is_file():
                raise RuntimeError(f"Incomplete frontend bundle: {source.name} references missing assets/{name}")
            if asset.suffix in {".js", ".css"}:
                pending.append(asset)


def _dx_bundle_env(frontend_dir: Path) -> dict[str, str]:
    """
    Construct an environment that:
      - preserves inherited tool paths and appends container login-shell paths
      - forces Dioxus CLI to *not download tools* (NO_DOWNLOADS=1)
      - points dx/wasm toolchains at your already-installed wasm-opt
    """
    base_path = os.environ.get("PATH", "")

    if is_container():
        bash_path = _bash_login_path(frontend_dir)
        if bash_path:
            base_path = os.pathsep.join([base_path, bash_path])

    extra_paths = [
        str(Path(os.environ.get("CARGO_HOME", str(Path.home() / ".cargo"))) / "bin"),
        str(frontend_dir / "node_modules" / ".bin"),
        "/usr/local/sbin",
        "/usr/local/bin",
        "/usr/sbin",
        "/usr/bin",
        "/sbin",
        "/bin",
        "/opt/binaryen/bin",
    ]
    npm_global_bin = _npm_global_bin_dir(frontend_dir)
    if npm_global_bin is not None:
        extra_paths.insert(1, str(npm_global_bin))

    env: dict[str, str] = {}
    env["PATH"] = os.pathsep.join(extra_paths + [base_path])

    # CRITICAL: tell dx to trust the environment and NOT auto-download wasm-opt/wasm-bindgen, etc.
    # (Dioxus CLI supports NO_DOWNLOADS=1 and a runtime no_downloads setting).
    if in_docker_build() or is_container():
        env["NO_DOWNLOADS"] = "1"

    wasm_opt = _find_wasm_opt(env["PATH"])
    if wasm_opt:
        # Cover common env names used by toolchains.
        env["WASM_OPT"] = str(wasm_opt)
        env["WASMOPT"] = str(wasm_opt)
        env["DIOXUS_WASM_OPT"] = str(wasm_opt)
        env["DIOXUS_WASM_OPT_PATH"] = str(wasm_opt)

    wasm_bindgen = _find_wasm_bindgen(env["PATH"])
    if wasm_bindgen:
        env["WASM_BINDGEN"] = str(wasm_bindgen)
        env["DIOXUS_WASM_BINDGEN"] = str(wasm_bindgen)
        env["DIOXUS_WASM_BINDGEN_PATH"] = str(wasm_bindgen)

    # Keep the JS map vendor fetch pinned for both cargo builds and dx bundles.
    env.setdefault("MAPLIBRE_GL_VERSION", os.environ.get("MAPLIBRE_GL_VERSION", "5.24.1"))

    return env


def _append_rustflags(env: dict[str, str], extra_flags: list[str]) -> None:
    current = env.get("RUSTFLAGS", os.environ.get("RUSTFLAGS", "")).strip()
    merged = " ".join(part for part in [current, *extra_flags] if part).strip()
    env["RUSTFLAGS"] = merged


def _ensure_ios_deployment_env(
        frontend_dir: Path,
        env: Optional[dict[str, str]],
        rust_target: Optional[str],
) -> dict[str, str]:
    env = dict(env or os.environ.copy())
    tools = _ios_bundle_tools()
    # App Store Connect refuses a deployment target below iOS 15 (ITMS-90068).
    env.setdefault("IPHONEOS_DEPLOYMENT_TARGET", tools.IOS_DEPLOYMENT_TARGET)

    _cpu, _platform, _sdk, target_triple = tools.target_spec(rust_target or "aarch64-apple-ios")

    _append_rustflags(
        env,
        [
            "-C",
            "link-arg=-target",
            "-C",
            f"link-arg={target_triple}",
        ],
    )
    return env


# -----------------------------
# Signing / packaging helpers
# -----------------------------
SignKind = Literal["development", "distribution"]


def _decode_mobileprovision(profile: Path, frontend_dir: Path) -> dict:
    try:
        raw = subprocess.check_output(
            ["security", "cms", "-D", "-i", str(profile)],
            cwd=frontend_dir,
            stderr=DEVNULL,
        )
    except Exception:
        raw = subprocess.check_output(
            ["openssl", "smime", "-inform", "der", "-verify", "-noverify", "-in", str(profile)],
            cwd=frontend_dir,
            stderr=DEVNULL,
        )
    return plistlib.loads(raw)


def _profile_matches_bundle(profile_info: dict, bundle_id: str) -> bool:
    entitlements = profile_info.get("Entitlements", {})
    app_identifier = str(entitlements.get("application-identifier", ""))
    if "." not in app_identifier:
        return False
    profile_bundle = app_identifier.split(".", 1)[1]
    if profile_bundle == bundle_id:
        return True
    if profile_bundle.endswith("*"):
        return bundle_id.startswith(profile_bundle[:-1])
    return False


def _installed_profile_dirs() -> list[Path]:
    """Where Xcode keeps downloaded and managed provisioning profiles.

    Xcode 16+ uses ~/Library/Developer/Xcode/UserData/Provisioning Profiles;
    older releases use ~/Library/MobileDevice/Provisioning Profiles."""
    home = Path.home()
    return [
        home / "Library" / "Developer" / "Xcode" / "UserData" / "Provisioning Profiles",
        home / "Library" / "MobileDevice" / "Provisioning Profiles",
    ]


def _profile_created_ts(info: dict) -> float:
    created = info.get("CreationDate")
    return created.timestamp() if hasattr(created, "timestamp") else 0.0


def _find_installed_ios_development_profile(frontend_dir: Path, bundle_id: str) -> Optional[Path]:
    """Newest installed development profile for bundle_id (latest CreationDate,
    so a profile regenerated after adding a device wins)."""
    matches: list[tuple[float, float, Path]] = []
    for profiles_dir in _installed_profile_dirs():
        if not profiles_dir.exists():
            continue
        for profile in profiles_dir.glob("*.mobileprovision"):
            try:
                info = _decode_mobileprovision(profile, frontend_dir)
            except Exception:
                continue

            entitlements = info.get("Entitlements", {})
            if entitlements.get("get-task-allow") is not True:
                continue
            if not info.get("ProvisionedDevices"):
                continue
            if not _profile_matches_bundle(info, bundle_id):
                continue

            expiration = info.get("ExpirationDate")
            expiration_ts = expiration.timestamp() if hasattr(expiration, "timestamp") else 0.0
            matches.append((_profile_created_ts(info), expiration_ts, profile))

    if not matches:
        return None
    matches.sort(key=lambda item: (item[0], item[1]), reverse=True)
    return matches[0][2]


def _prefer_newer_installed_profile(frontend_dir: Path, local: Path, bundle_id: Optional[str], label: str) -> Path:
    """Use an installed profile instead of the local copy when Xcode has a newer
    one for the same bundle id (e.g. after Settings > Accounts > Download Manual
    Profiles), so a stale local file never hides a regenerated profile."""
    if not bundle_id:
        return local
    installed = _find_installed_ios_development_profile(frontend_dir, bundle_id)
    if installed is None:
        return local
    try:
        local_ts = _profile_created_ts(_decode_mobileprovision(local, frontend_dir))
        installed_ts = _profile_created_ts(_decode_mobileprovision(installed, frontend_dir))
    except Exception:
        return local
    if installed_ts > local_ts:
        print(f"Using newer installed {label} provisioning profile: {installed} (newer than {local.name})")
        return installed
    return local


def ios_development_mobileprovision_path(
        frontend_dir: Path,
        *,
        bundle_id: Optional[str] = None,
) -> Path:
    override = os.environ.get("IOS_DEVELOPMENT_MOBILEPROVISION", "").strip()
    if override:
        p = Path(override).expanduser()
        if not p.exists():
            raise FileNotFoundError(f"IOS_DEVELOPMENT_MOBILEPROVISION does not exist: {p}")
        return p

    local = frontend_dir / DEVELOPMENT_MOBILEPROVISION_REL
    if local.exists():
        return _prefer_newer_installed_profile(frontend_dir, local, bundle_id, "iOS development")

    if bundle_id:
        installed = _find_installed_ios_development_profile(frontend_dir, bundle_id)
        if installed is not None:
            print(f"Using installed iOS development provisioning profile: {installed}")
            return installed

    raise FileNotFoundError(
        "Missing iOS development provisioning profile for physical-device deploy.\n"
        f"Set IOS_DEVELOPMENT_MOBILEPROVISION=/path/to/profile.mobileprovision, place one at "
        f"{frontend_dir / DEVELOPMENT_MOBILEPROVISION_REL}, or install an Xcode-managed development profile "
        f"for {bundle_id or 'this app'} that includes the target device UDID."
    )


def ios_distribution_mobileprovision_path(frontend_dir: Path) -> Path:
    override = os.environ.get("IOS_DISTRIBUTION_MOBILEPROVISION", "").strip()
    if override:
        p = Path(override).expanduser()
        if not p.exists():
            raise FileNotFoundError(f"IOS_DISTRIBUTION_MOBILEPROVISION does not exist: {p}")
        return p

    local = frontend_dir / DISTRIBUTION_MOBILEPROVISION_REL
    if local.exists():
        return local

    raise FileNotFoundError(
        "Missing iOS distribution provisioning profile.\n"
        f"Set IOS_DISTRIBUTION_MOBILEPROVISION=/path/to/profile.mobileprovision or place one at "
        f"{local}."
    )


def _validate_ios_mobileprovision(
        profile: Path,
        profile_info: dict,
        *,
        bundle_id: str,
) -> None:
    if not _profile_matches_bundle(profile_info, bundle_id):
        raise RuntimeError(
            f"Provisioning profile does not match bundle id {bundle_id}: {profile}"
        )

    entitlements = profile_info.get("Entitlements", {})
    get_task_allow = entitlements.get("get-task-allow")
    provisioned_devices = profile_info.get("ProvisionedDevices") or []

    if get_task_allow is not True:
        raise RuntimeError(
            "Refusing to deploy to a physical iOS device with a non-development provisioning profile: "
            f"{profile}"
        )
    if not provisioned_devices:
        raise RuntimeError(
            "Development provisioning profile has no ProvisionedDevices entries: "
            f"{profile}"
        )


def _validate_ios_distribution_mobileprovision(
        profile: Path,
        profile_info: dict,
        *,
        bundle_id: str,
) -> None:
    if not _profile_matches_bundle(profile_info, bundle_id):
        raise RuntimeError(
            f"Distribution provisioning profile does not match bundle id {bundle_id}: {profile}"
        )

    entitlements = profile_info.get("Entitlements", {})
    if entitlements.get("get-task-allow") is True:
        raise RuntimeError(
            "Refusing to create a distribution IPA with a development provisioning profile: "
            f"{profile}"
        )


def _ios_ipa_output_path(frontend_dir: Path, sign_kind: SignKind) -> Path:
    ipas_dir = frontend_dir / "dist" / "ipas"
    ipas_dir.mkdir(parents=True, exist_ok=True)
    filename = "UBSEDS GS.ipa" if sign_kind == "distribution" else "UBSEDS GS Development.ipa"
    return ipas_dir / filename


def ios_watch_mobileprovision_path(
        sign_kind: SignKind,
        frontend_dir: Optional[Path] = None,
        *,
        bundle_id: Optional[str] = None,
) -> Path:
    """Provisioning profile for the embedded Apple Watch app (bundle id
    <phone id>.watchkitapp), required to sign an iOS app that embeds it.

    Development: IOS_WATCH_DEVELOPMENT_MOBILEPROVISION, then
    Groundstation_watch_dev.mobileprovision next to the iOS development
    profile, then an installed Xcode-managed development profile for the
    watch bundle id (the same order as the iOS development profile).
    Distribution: IOS_WATCH_DISTRIBUTION_MOBILEPROVISION."""
    key = "IOS_WATCH_DEVELOPMENT_MOBILEPROVISION" if sign_kind == "development" else "IOS_WATCH_DISTRIBUTION_MOBILEPROVISION"
    raw = os.environ.get(key, "").strip()
    if raw:
        path = Path(raw).expanduser()
        if not path.is_file():
            raise FileNotFoundError(f"{key} does not exist: {path}")
        return path
    if sign_kind == "development" and frontend_dir is not None:
        local = frontend_dir / WATCH_DEVELOPMENT_MOBILEPROVISION_REL
        if local.is_file():
            return _prefer_newer_installed_profile(frontend_dir, local, bundle_id, "watch development")
        if bundle_id:
            installed = _find_installed_ios_development_profile(frontend_dir, bundle_id)
            if installed is not None:
                print(f"Using installed watch development provisioning profile: {installed}")
                return installed
        raise RuntimeError(
            "Missing Apple Watch development provisioning profile.\n"
            f"Set {key}=/path/to/profile.mobileprovision, place one at "
            f"{local}, or install an Xcode-managed development profile for "
            f"{bundle_id or 'the watch app'} that includes the watch's UDID."
        )
    raise RuntimeError(f"Signing an iOS app with the embedded watch app needs {key} (a profile for the watch app's bundle id)")


def ios_watch_widgets_mobileprovision_path(
        sign_kind: SignKind,
        frontend_dir: Path,
        *,
        bundle_id: str,
        device_udid: Optional[str] = None,
) -> Optional[Path]:
    """Optional provisioning profile for the watch's push-to-talk widget
    extension (<watch id>.widgets). Never raises: without a usable profile
    the watch app is signed without the widget.

    Development: IOS_WATCH_WIDGETS_DEVELOPMENT_MOBILEPROVISION, else
    Groundstation_watch_widgets_dev.mobileprovision in the frontend dir or an
    installed Xcode development profile for the bundle id, the newest of
    those winning (as for the other profiles).
    Distribution: IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION."""
    key = ("IOS_WATCH_WIDGETS_DEVELOPMENT_MOBILEPROVISION" if sign_kind == "development"
           else "IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION")
    raw = os.environ.get(key, "").strip()
    candidate: Optional[Path] = None
    if raw:
        path = Path(raw).expanduser()
        if path.is_file():
            candidate = path
        else:
            print(f"Warning: {key} does not exist: {path}", file=sys.stderr)
    elif sign_kind == "development":
        local = frontend_dir / WATCH_WIDGETS_DEVELOPMENT_MOBILEPROVISION_REL
        if local.is_file():
            candidate = _prefer_newer_installed_profile(frontend_dir, local, bundle_id, "watch widget development")
        else:
            candidate = _find_installed_ios_development_profile(frontend_dir, bundle_id)
    if candidate is None:
        return None
    try:
        info = _decode_mobileprovision(candidate, frontend_dir)
    except Exception as exc:
        print(f"watch widget skipped: cannot read {candidate}: {exc}")
        return None
    if sign_kind == "development":
        from scripts.watch_deploy import development_profile_problem
        problem = development_profile_problem(info, bundle_id, _profile_matches_bundle, device_udid)
        if problem:
            print(f"watch widget skipped: development profile {candidate} {problem}")
            return None
    elif not _profile_matches_bundle(info, bundle_id):
        print(f"watch widget skipped: {candidate} does not match {bundle_id}")
        return None
    elif (info.get("Entitlements") or {}).get("get-task-allow") is True:
        print(f"watch widget skipped: {candidate} is a development profile, not a distribution profile")
        return None
    return candidate


def _apply_watch_widget(frontend_dir: Path, watch_app: Path, sign_kind: SignKind, *,
                        watch_bundle_id: str, device_udid: Optional[str] = None,
                        profile: Optional[Path] = None, looked_up: bool = False) -> Optional[Path]:
    """Keeps the widget extension in a watch app copy that is about to be
    signed when a profile for it exists (returned, for WATCH_WIDGETS_PROVISION);
    otherwise removes it and says why in one line."""
    from scripts import build_targets as bt
    if bt.watch_widget_appex(watch_app) is None:
        return None
    widget_bundle_id = watch_bundle_id + bt.WATCH_WIDGET_BUNDLE_SUFFIX
    if not looked_up:
        profile = ios_watch_widgets_mobileprovision_path(sign_kind, frontend_dir, bundle_id=widget_bundle_id,
                                                         device_udid=device_udid)
    if profile is None:
        bt.drop_watch_widget(watch_app)
        print(bt.watch_widget_skipped_text(widget_bundle_id, sign_kind))
        return None
    print(f"Watch widget profile: {profile}")
    return profile


def ios_live_activity_mobileprovision_path(
        sign_kind: SignKind,
        frontend_dir: Path,
        *,
        bundle_id: str,
) -> Optional[Path]:
    """Optional provisioning profile for the Live Activity widget extension
    (<phone id>.liveactivity, docs/live-activity.md). Never raises: without a
    usable profile the iOS app is built without the Live Activity.

    Development: IOS_LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION, else
    Groundstation_liveactivity_dev.mobileprovision in the frontend dir or an
    installed Xcode development profile for the bundle id, the newest of
    those winning (as for the other profiles).
    Distribution: IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION."""
    key = ("IOS_LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION" if sign_kind == "development"
           else "IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION")
    raw = os.environ.get(key, "").strip()
    candidate: Optional[Path] = None
    if raw:
        path = Path(raw).expanduser()
        if path.is_file():
            candidate = path
        else:
            print(f"Warning: {key} does not exist: {path}", file=sys.stderr)
    elif sign_kind == "development":
        local = frontend_dir / LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION_REL
        if local.is_file():
            candidate = _prefer_newer_installed_profile(frontend_dir, local, bundle_id, "Live Activity development")
        else:
            candidate = _find_installed_ios_development_profile(frontend_dir, bundle_id)
    if candidate is None:
        return None
    try:
        info = _decode_mobileprovision(candidate, frontend_dir)
    except Exception as exc:
        print(f"Live Activity skipped: cannot read {candidate}: {exc}")
        return None
    if sign_kind == "development":
        from scripts.watch_deploy import development_profile_problem
        problem = development_profile_problem(info, bundle_id, _profile_matches_bundle)
        if problem:
            print(f"Live Activity skipped: development profile {candidate} {problem}")
            return None
    elif not _profile_matches_bundle(info, bundle_id):
        print(f"Live Activity skipped: {candidate} does not match {bundle_id}")
        return None
    elif (info.get("Entitlements") or {}).get("get-task-allow") is True:
        print(f"Live Activity skipped: {candidate} is a development profile, not a distribution profile")
        return None
    return candidate


def _apply_live_activity(frontend_dir: Path, app: Path, sign_kind: SignKind, *, debug_mode: bool) -> Optional[Path]:
    """Builds the Live Activity extension and its framework and embeds them
    in the staged (unsigned) iOS app when a profile for the extension exists.
    Returns that profile (LIVE_ACTIVITY_PROVISION for the signer), or None
    with one line saying why the app goes without it. A distribution build
    whose profile is present but whose extension cannot be built fails."""
    from scripts import build_targets as bt
    bundle_id = _bundle_id_from_app(app) + bt.LIVE_ACTIVITY_BUNDLE_SUFFIX
    profile = ios_live_activity_mobileprovision_path(sign_kind, frontend_dir, bundle_id=bundle_id)
    if profile is None:
        print(bt.live_activity_skipped_text(bundle_id, sign_kind))
        return None
    problem = bt.apple_watch_tool_problem(xcodegen=True)
    if problem:
        message = f"Building the Live Activity needs tools that are missing:\n  {problem}"
        if sign_kind == "distribution":
            raise RuntimeError(message)
        print(f"Live Activity skipped: {message}")
        return None
    for command in bt.live_activity_build_commands(frontend_dir, debug_mode):
        run(command, cwd=frontend_dir)
    appex, framework = bt.live_activity_products(frontend_dir, debug_mode)
    if not appex.is_dir() or not framework.is_dir():
        raise RuntimeError(f"The Live Activity build produced no {appex.name} / {framework.name}")
    embedded = bt.embed_live_activity(appex, framework, app)
    print(f"Embedded Live Activity: {embedded} (profile {profile})")
    return profile


def package_ios_ipa_with_script(
        frontend_dir: Path,
        *,
        sign_kind: SignKind,
        debug_mode: bool = False,
        watch_app: Optional[Path] = None,
) -> Path:
    if platform.system() != "Darwin":
        print("Error: iOS packaging/signing requires macOS.", file=sys.stderr)
        sys.exit(1)

    app = _stage_app_bundle_from_dx(
        frontend_dir,
        platform_name="ios",
        preferred_bundle_name=APP_BUNDLE_NAME,
        debug_mode=debug_mode,
        ios_target="aarch64-apple-ios",
    )
    if app is None or not app.exists():
        raise FileNotFoundError(f"App bundle not found: {app}")

    _ios_bundle_tools().validate_app(app, "aarch64-apple-ios")
    patch_plist(frontend_dir, app, ios_target="aarch64-apple-ios")

    bundle_id = _bundle_id_from_app(app)
    live_activity_profile = _apply_live_activity(frontend_dir, app, sign_kind, debug_mode=debug_mode)
    watch_profile: Optional[Path] = None
    watch_widget_profile: Optional[Path] = None
    if watch_app is not None:
        # Embedded after the iOS-only validation above; its own watchOS slices
        # are checked by Xcode. The signer signs it with its own profile first.
        from scripts.build_targets import embed_watch_app
        embedded = embed_watch_app(watch_app, app)
        watch_bundle_id = _bundle_id_from_app(embedded)
        watch_widget_profile = _apply_watch_widget(frontend_dir, embedded, sign_kind, watch_bundle_id=watch_bundle_id)
        watch_profile = ios_watch_mobileprovision_path(sign_kind, frontend_dir, bundle_id=watch_bundle_id)
        watch_info = _decode_mobileprovision(watch_profile, frontend_dir)
        if sign_kind == "development":
            from scripts.watch_deploy import development_profile_problem
            problem = development_profile_problem(watch_info, watch_bundle_id, _profile_matches_bundle)
            if problem:
                raise RuntimeError(f"Watch development provisioning profile {watch_profile} {problem}.")
        else:
            # Same rule as the iOS app's distribution profile: matching bundle
            # id, never a development (get-task-allow) profile.
            _validate_ios_distribution_mobileprovision(watch_profile, watch_info, bundle_id=watch_bundle_id)
    profile_arg = "-"
    if sign_kind == "development":
        profile = ios_development_mobileprovision_path(frontend_dir, bundle_id=bundle_id)
        profile_info = _decode_mobileprovision(profile, frontend_dir)
        _validate_ios_mobileprovision(profile, profile_info, bundle_id=bundle_id)
        profile_arg = str(profile.resolve())
    else:
        profile = ios_distribution_mobileprovision_path(frontend_dir)
        profile_info = _decode_mobileprovision(profile, frontend_dir)
        _validate_ios_distribution_mobileprovision(profile, profile_info, bundle_id=bundle_id)
        profile_arg = str(profile.resolve())

    signer = frontend_dir / "scripts" / "ios_package_sign.sh"
    if not signer.exists():
        raise FileNotFoundError(f"Missing signer script: {signer}")

    dist = frontend_dir / "dist"

    for stale_ipa in sorted(dist.glob("*.ipa")):
        print(f"Removing stale IPA artifact: {stale_ipa}")
        stale_ipa.unlink()

    ipa_out = _ios_ipa_output_path(frontend_dir, sign_kind)

    try:
        ipa_out.unlink()
    except FileNotFoundError:
        pass

    cert_regex = os.environ.get(
        "CERT_REGEX",
        (r"^Apple Development:" if sign_kind == "development" else r"^Apple Distribution:"),
    )
    cert_pick = os.environ.get("CERT_PICK", "newest")

    env = {
        "CERT_REGEX": cert_regex,
        "CERT_PICK": cert_pick,
        "GET_TASK_ALLOW": "true" if sign_kind == "development" else "none",
    }
    if watch_profile is not None:
        env["WATCH_PROVISION"] = str(watch_profile.resolve())
    if watch_widget_profile is not None:
        env["WATCH_WIDGETS_PROVISION"] = str(watch_widget_profile.resolve())
    if live_activity_profile is not None:
        env["LIVE_ACTIVITY_PROVISION"] = str(live_activity_profile.resolve())

    run(
        ["bash", str(signer), str(app.resolve()), profile_arg, str(ipa_out.resolve())],
        cwd=frontend_dir,
        env=env,
    )

    if not ipa_out.exists() or ipa_out.stat().st_size == 0:
        raise RuntimeError(f"IPA not created or empty: {ipa_out}")

    return ipa_out


def _simctl_booted_device_udid(frontend_dir: Path) -> Optional[str]:
    try:
        out = run_capture(["xcrun", "simctl", "list", "devices", "booted", "-j"], cwd=frontend_dir)
        data = json.loads(out)
    except Exception:
        return None

    devices = data.get("devices", {})
    for _runtime, arr in devices.items():
        for dev in arr or []:
            if dev.get("state") == "Booted":
                udid = dev.get("udid")
                if udid:
                    return str(udid)
    return None


def _simctl_first_available_iphone_udid(frontend_dir: Path) -> Optional[str]:
    try:
        out = run_capture(["xcrun", "simctl", "list", "devices", "available", "-j"], cwd=frontend_dir)
        data = json.loads(out)
    except Exception:
        return None

    devices = data.get("devices", {})
    for _runtime, arr in devices.items():
        for dev in arr or []:
            if dev.get("isAvailable") is False:
                continue
            name = str(dev.get("name", "")).lower()
            if "iphone" not in name:
                continue
            udid = dev.get("udid")
            if udid:
                return str(udid)
    return None


def _bundle_id_from_app(app: Path) -> str:
    plist_path = app / "Info.plist"
    if not plist_path.exists():
        raise FileNotFoundError(f"Info.plist not found in app bundle: {plist_path}")
    with plist_path.open("rb") as f:
        info = plistlib.load(f)
    bundle_id = info.get("CFBundleIdentifier")
    if not bundle_id:
        raise RuntimeError(f"CFBundleIdentifier missing in {plist_path}")
    return str(bundle_id)


def _select_ios_device_udids(frontend_dir: Path) -> list[Optional[str]]:
    devices = _list_connected_ios_devices(frontend_dir)
    if not devices:
        print("No specific iPhone/iPad detected by ios-deploy; using ios-deploy's default device selection.")
        return [None]
    if len(devices) == 1:
        udid, label = devices[0]
        print(f"Using connected iOS device: {label or udid}")
        return [udid]

    print("Multiple connected iOS devices found:")
    print("  0. All devices")
    for index, (udid, label) in enumerate(devices, start=1):
        display = label or "iPhone/iPad"
        print(f"  {index}. {display} ({udid})")

    while True:
        choice = input(f"Select iOS device [0-{len(devices)} or all]: ").strip().lower()
        if choice in {"", "0", "a", "all"}:
            return [udid for udid, _label in devices]

        parts = [part.strip() for part in choice.split(",") if part.strip()]
        if not parts:
            print(f"Enter 0, all, or one or more numbers from 1 to {len(devices)}.")
            continue

        selected_indexes: list[int] = []
        valid = True
        for part in parts:
            try:
                selected = int(part)
            except ValueError:
                valid = False
                break
            if selected == 0:
                return [udid for udid, _label in devices]
            if not (1 <= selected <= len(devices)):
                valid = False
                break
            if selected not in selected_indexes:
                selected_indexes.append(selected)

        if valid and selected_indexes:
            return [devices[index - 1][0] for index in selected_indexes]
        print(f"Enter 0, all, or one or more numbers from 1 to {len(devices)}.")


def ios_device_deploy(frontend_dir: Path, debug_mode: bool = False) -> tuple[list[Optional[str]], str]:
    if platform.system() != "Darwin":
        print("Error: iOS device deploy requires macOS.", file=sys.stderr)
        sys.exit(1)

    ipa = package_ios_ipa_with_script(frontend_dir, sign_kind="development", debug_mode=debug_mode)
    print(f"Dev-signed IPA created: {ipa}")

    app = app_bundle_path(frontend_dir)
    if not app.exists():
        raise FileNotFoundError(f"Signed app bundle not found: {app}")

    bundle_id = _bundle_id_from_app(app)
    udids = _select_ios_device_udids(frontend_dir)

    for udid in udids:
        cmd = ["ios-deploy"]
        if udid:
            cmd.extend(["--id", udid])
        cmd.extend(["--bundle", str(app)])

        device_label = udid or "default device"
        print(f"Installing iOS app on {device_label}: {bundle_id}")
        run(cmd, cwd=frontend_dir)
    return udids, bundle_id


def _ios_simulator_rust_target() -> str:
    return "x86_64-apple-ios" if platform.machine().lower() in {"x86_64", "amd64"} else "aarch64-apple-ios-sim"


def embed_sim_watch_app(frontend_dir: Path, app: Path, *, debug_mode: bool = False) -> Optional[Path]:
    """Embeds the simulator watch app already built for this Mac (the
    `watchos_sim_deploy` product, same Debug/Release) under the phone app's
    Watch/ directory, as the device and release builds do, and re-signs both
    ad hoc. Without it WatchConnectivity on the simulator reports
    WCErrorCodeWatchAppNotInstalled. Nothing is built here: with no watch
    product (or one for another phone bundle id) the phone app installs
    without it, as before, and a note says how to build one. Returns the
    embedded watch app, or None."""
    from scripts import build_targets as bt, watch_deploy as wd
    product = bt.watchos_product(frontend_dir, wd.simulator_target_name(platform.machine()), debug_mode)
    if not product.is_dir():
        print(f"Note: no simulator watch app at {product}; installing the phone app without one "
              f"(build it with `build.py watchos_sim_deploy{' debug' if debug_mode else ''}`).")
        return None
    try:
        wd.check_watch_app_bundle(product, _bundle_id_from_app(app))
        embedded = bt.embed_watch_app(product, app)
    except (wd.WatchDeployError, RuntimeError) as error:
        print(f"Note: not embedding the simulator watch app: {error}")
        return None
    for command in bt.simulator_adhoc_sign_commands(app, embedded):
        run(command, cwd=frontend_dir)
    print(f"Embedded simulator watch app: {embedded}")
    return embedded


def ios_sim_deploy(frontend_dir: Path, debug_mode: bool = False) -> tuple[str, str]:
    if platform.system() != "Darwin":
        print("Error: iOS simulator deploy requires macOS.", file=sys.stderr)
        sys.exit(1)

    app = _stage_app_bundle_from_dx(
        frontend_dir,
        platform_name="ios",
        preferred_bundle_name=APP_BUNDLE_NAME,
        debug_mode=debug_mode,
        ios_target=_ios_simulator_rust_target(),
    )
    if app is None or not app.exists():
        raise FileNotFoundError(f"Simulator app bundle not found: {app}")
    _ios_bundle_tools().validate_app(app, _ios_simulator_rust_target())
    patch_plist(frontend_dir, app, ios_target=_ios_simulator_rust_target())
    embed_sim_watch_app(frontend_dir, app, debug_mode=debug_mode)

    udid = _simctl_booted_device_udid(frontend_dir)
    if not udid:
        udid = _simctl_first_available_iphone_udid(frontend_dir)
        if not udid:
            raise RuntimeError("No available iPhone simulator found.")
        print(f"Booting iOS simulator device: {udid}")
        run(["xcrun", "simctl", "boot", udid], cwd=frontend_dir)
    run(["xcrun", "simctl", "bootstatus", udid, "-b"], cwd=frontend_dir)

    print(f"Installing app in simulator ({udid}): {app}")
    run(["xcrun", "simctl", "install", udid, str(app)], cwd=frontend_dir)

    bundle_id = _bundle_id_from_app(app)
    print(f"Launching simulator app: {bundle_id}")
    run(["xcrun", "simctl", "launch", udid, bundle_id], cwd=frontend_dir)
    return udid, bundle_id


# -----------------------------
# Watch companion deploy (watchos_deploy, watchos_sim_deploy, wearos_deploy,
# wearos_sim_deploy). Parsing and selection live in scripts/watch_deploy.py.
# -----------------------------
def _require_macos(what: str) -> None:
    if platform.system() != "Darwin":
        print(f"Error: {what} requires macOS with Xcode.", file=sys.stderr)
        sys.exit(1)


def _require_watch_tools(problem: Optional[str], action: str) -> None:
    """Stop a watch deploy before any build work when a tool is missing."""
    if problem:
        from scripts.watch_deploy import WatchDeployError
        raise WatchDeployError(f"{action} needs tools that are missing:\n  {problem}")


def _devicectl_devices(frontend_dir: Path) -> list:
    from scripts import watch_deploy as wd
    with tempfile.TemporaryDirectory(prefix="gs26-devicectl-") as tmp:
        json_path = Path(tmp) / "devices.json"
        try:
            run_capture(wd.devicectl_list_command(json_path), cwd=frontend_dir)
        except FileNotFoundError as exc:
            raise wd.WatchDeployError("xcrun not found: install Xcode 15 or newer and its command line tools.") from exc
        except subprocess.CalledProcessError as exc:
            raise wd.WatchDeployError(
                "`xcrun devicectl list devices` failed. It needs Xcode 15 or newer selected with\n"
                "  `sudo xcode-select -s /Applications/Xcode.app`. To install through the iPhone instead,\n"
                "  rerun as `watchos_deploy with_ios watch=skip` (installs the phone app too).") from exc
        if not json_path.is_file():
            raise wd.WatchDeployError("`xcrun devicectl list devices` wrote no device list.")
        return wd.parse_devicectl_json(json_path.read_text(encoding="utf-8", errors="replace"))


def _checked_development_profile(frontend_dir: Path, kind: str, bundle_id: str,
                                 device_udid: Optional[str] = None) -> Path:
    from scripts import watch_deploy as wd
    try:
        if kind == "watch":
            profile = ios_watch_mobileprovision_path("development", frontend_dir, bundle_id=bundle_id)
        else:
            profile = ios_development_mobileprovision_path(frontend_dir, bundle_id=bundle_id)
    except (FileNotFoundError, RuntimeError) as exc:
        raise wd.WatchDeployError(str(exc)) from exc
    info = _decode_mobileprovision(profile, frontend_dir)
    problem = wd.development_profile_problem(info, bundle_id, _profile_matches_bundle, device_udid)
    label = "Apple Watch" if kind == "watch" else "iOS"
    if problem:
        raise wd.WatchDeployError(f"{label} development provisioning profile {profile} {problem}.")
    print(f"{label} development profile: {profile}")
    return profile


def sign_watch_app_for_device(frontend_dir: Path, product: Path, profile: Path, *,
                              watch_bundle_id: Optional[str] = None,
                              widget_profile: Optional[Path] = None) -> Path:
    """Dev-sign a copy of the built watch app on its own (no iOS app) with
    the watch development profile, for a direct devicectl install. The
    xcodebuild output stays unsigned so `existing` can sign it again. The
    push-to-talk widget extension stays in the copy only with
    `widget_profile`."""
    from scripts import build_targets as bt
    signer = frontend_dir / "scripts" / "ios_package_sign.sh"
    if not signer.exists():
        raise FileNotFoundError(f"Missing signer script: {signer}")
    staging = frontend_dir / "target" / "watch" / "watchos-signed"
    signed = staging / bt.WATCH_APP_NAME
    if signed.exists():
        shutil.rmtree(signed)
    staging.mkdir(parents=True, exist_ok=True)
    shutil.copytree(product, signed, symlinks=True)
    widget_profile = _apply_watch_widget(frontend_dir, signed, "development",
                                         watch_bundle_id=watch_bundle_id or _bundle_id_from_app(signed),
                                         profile=widget_profile, looked_up=True)
    env = {
        "CERT_REGEX": os.environ.get("CERT_REGEX", r"^Apple Development:"),
        "CERT_PICK": os.environ.get("CERT_PICK", "newest"),
        "GET_TASK_ALLOW": "true",
    }
    if widget_profile is not None:
        env["WATCH_WIDGETS_PROVISION"] = str(widget_profile.resolve())
    # The signer also zips an .ipa; for a watch-only install it is a by-product.
    run(["bash", str(signer), str(signed.resolve()), str(profile.resolve()),
         str((staging / "GS26Watch Development.ipa").resolve())], cwd=frontend_dir, env=env)
    return signed


# with_ios deploys install only the phone app and wait for its companion
# install of the embedded watch app (see scripts/watch_deploy.py).
WATCH_COMPANION_TIMEOUT_SIM_S = 300.0
WATCH_COMPANION_TIMEOUT_DEVICE_S = 900.0
WATCH_COMPANION_POLL_S = 5.0
WATCH_COMPANION_SETTLE_S = 15.0
_companion_sleep = time.sleep
_companion_clock = time.monotonic


def _companion_timeout(default: float) -> float:
    raw = os.environ.get("GS26_WATCH_COMPANION_TIMEOUT", "").strip()
    try:
        return float(raw) if raw and float(raw) > 0 else default
    except ValueError:
        print(f"Ignoring GS26_WATCH_COMPANION_TIMEOUT={raw!r} (not a number of seconds).", file=sys.stderr)
        return default


def _probe_capture(cmd: list[str], cwd: Path) -> Optional[str]:
    """Output of a status probe, or None when it fails. Quiet: polled."""
    try:
        return subprocess.run([str(c) for c in cmd], cwd=cwd, check=True, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL).stdout.decode("utf-8", errors="replace")
    except (subprocess.CalledProcessError, OSError):
        return None


def _simctl_app_version(frontend_dir: Path, udid: str, bundle_id: str, *, with_hash: bool = True):
    """Version of an app installed on a simulator (None when not installed)."""
    from scripts import watch_deploy as wd
    path = (_probe_capture(wd.simctl_app_container_command(udid, bundle_id), frontend_dir) or "").strip()
    return wd.read_bundle_version(Path(path), with_hash=with_hash) if path else None


def _devicectl_app_version(frontend_dir: Path, device_identifier: str, bundle_id: str):
    """Version of an app installed on a physical device (None when not
    installed or the device cannot be asked)."""
    from scripts import watch_deploy as wd
    with tempfile.TemporaryDirectory(prefix="gs26-devicectl-apps-") as tmp:
        json_path = Path(tmp) / "apps.json"
        if _probe_capture(wd.devicectl_apps_command(device_identifier, bundle_id, json_path), frontend_dir) is None:
            return None
        try:
            text = json_path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            return None
    return wd.parse_devicectl_apps(text, bundle_id)


def _appconduitd_errors(frontend_dir: Path, phone_udid: str, last: str = "15m") -> list[str]:
    from scripts import watch_deploy as wd
    return wd.appconduitd_errors(_probe_capture(wd.appconduitd_log_command(phone_udid, last), frontend_dir) or "")


def _wait_for_companion_install(probe, expected, timeout: float):
    """Polls probe() (the watch's installed version) until it matches
    `expected`, then checks it again after a settle delay: a failed
    companion install shows up as appconduitd marking the app not installed.
    Returns (ok, last version seen)."""
    from scripts import watch_deploy as wd
    seen = [None]

    def check():
        seen[0] = probe()
        return expected.matches(seen[0])
    if not wd.wait_for(check, timeout=timeout, interval=WATCH_COMPANION_POLL_S,
                       sleep=_companion_sleep, clock=_companion_clock):
        return False, seen[0]
    _companion_sleep(WATCH_COMPANION_SETTLE_S)
    return check(), seen[0]


def _simctl_registered_version(frontend_dir: Path, udid: str, bundle_id: str):
    """Version of an app as a simulator has it registered (simctl listapps);
    None when it is not installed or listapps cannot be read."""
    from scripts import watch_deploy as wd
    text = _probe_capture(wd.simctl_listapps_command(udid), frontend_dir)
    return wd.listapps_bundle_version(wd.parse_simctl_listapps(text), bundle_id) if text else None


def _wait_for_sim_companion_install(frontend_dir: Path, pair, watch_bundle_id: str, expected,
                                    watch_app: Path) -> bool:
    """Waits for the iPhone simulator's companion install and confirms it
    with simctl listapps. When it has not landed, installs `watch_app`
    directly and checks listapps again after the settle delay. Raises
    WatchDeployError unless the watch ends up with `expected`. Returns True
    when the direct fallback install was used."""
    from scripts import watch_deploy as wd
    timeout = _companion_timeout(WATCH_COMPANION_TIMEOUT_SIM_S)
    started = _companion_clock()
    print(f"Waiting up to {int(timeout)} s for the iPhone simulator's companion install of {watch_bundle_id} "
          f"{expected.label()} on {pair.watch_name} ...")
    ok, found = _wait_for_companion_install(
        lambda: _simctl_app_version(frontend_dir, pair.watch_udid, watch_bundle_id), expected, timeout)
    container = None
    if ok:
        container = found
        found = _simctl_registered_version(frontend_dir, pair.watch_udid, watch_bundle_id)
        if wd.installed_matches(expected, found):
            minutes = int((_companion_clock() - started) // 60) + 2
            errors = _appconduitd_errors(frontend_dir, pair.phone_udid, f"{minutes}m")
            print(f"Companion install done: {pair.watch_name} has {watch_bundle_id} {found.label()} (simctl listapps),"
                  f" still installed after {int(WATCH_COMPANION_SETTLE_S)} s.")
            if errors:
                print(f"Warning: appconduitd logged errors during the deploy (last {minutes} min); its queue may not"
                      " be empty:", file=sys.stderr)
                for line in errors:
                    print(f"  {line}", file=sys.stderr)
            else:
                print(f"appconduitd logged no errors during the deploy (last {minutes} min).")
            return False
    else:
        found = _simctl_registered_version(frontend_dir, pair.watch_udid, watch_bundle_id) or found

    why = wd.sim_companion_not_landed(pair.watch_udid, watch_bundle_id, expected, found, timeout, container=container)
    print(wd.sim_direct_fallback_notice(why, pair.watch_udid, watch_app,
                                        _appconduitd_errors(frontend_dir, pair.phone_udid)), file=sys.stderr)
    try:
        run(["xcrun", "simctl", "install", pair.watch_udid, str(watch_app)], cwd=frontend_dir)
    except subprocess.CalledProcessError as exc:
        found = _simctl_registered_version(frontend_dir, pair.watch_udid, watch_bundle_id)
        raise wd.WatchDeployError(wd.sim_direct_install_failed_help(
            why, pair.phone_udid, pair.watch_udid, watch_bundle_id, expected, found,
            _appconduitd_errors(frontend_dir, pair.phone_udid), exc.returncode)) from exc
    # appconduitd may still be working on its own copy: check after it had time to replace this one.
    _companion_sleep(WATCH_COMPANION_SETTLE_S)
    found = _simctl_registered_version(frontend_dir, pair.watch_udid, watch_bundle_id)
    if not wd.installed_matches(expected, found):
        raise wd.WatchDeployError(wd.sim_install_mismatch_help(
            pair.phone_udid, pair.watch_udid, watch_bundle_id, expected, found,
            _appconduitd_errors(frontend_dir, pair.phone_udid)))
    print(f"Direct install done (fallback; the companion install did not land): {pair.watch_name} has "
          f"{watch_bundle_id} {found.label()} (simctl listapps), still installed after "
          f"{int(WATCH_COMPANION_SETTLE_S)} s.")
    return True


def _wait_for_device_companion_install(frontend_dir: Path, watch, watch_bundle_id: str, expected) -> None:
    from scripts import watch_deploy as wd
    timeout = _companion_timeout(WATCH_COMPANION_TIMEOUT_DEVICE_S)
    print(f"Waiting up to {int(timeout)} s for the iPhone's companion install of {watch_bundle_id} "
          f"{expected.label()} on {watch.name} (keep the watch unlocked and on its charger) ...")
    ok, found = _wait_for_companion_install(
        lambda: _devicectl_app_version(frontend_dir, watch.identifier, watch_bundle_id), expected, timeout)
    if not ok:
        raise wd.WatchDeployError(wd.device_companion_timeout_help(watch, watch_bundle_id, expected, found, timeout))
    print(f"Companion install done: {watch.name} has {watch_bundle_id} {found.label()}, still installed after "
          f"{int(WATCH_COMPANION_SETTLE_S)} s.")


def _check_sim_phone_bundled_watch(frontend_dir: Path, phone_udid: str, phone_bundle_id: str, building) -> None:
    """Watch-only simulator deploy: a phone app that embeds a different
    watch version would give appconduitd a competing install to do."""
    from scripts import build_targets as bt, watch_deploy as wd
    path = (_probe_capture(wd.simctl_app_container_command(phone_udid, phone_bundle_id), frontend_dir) or "").strip()
    if not path:
        return
    bundled = wd.read_bundle_version(wd.embedded_watch_app(path, bt.WATCH_APP_NAME))
    if bundled is not None and not bundled.same_release(building):
        raise wd.sim_bundled_watch_mismatch_error(phone_udid, phone_bundle_id, bundled, building)


def _warn_device_phone_version(frontend_dir: Path, devices: list, phone_bundle_id: str, building) -> None:
    """Watch-only device deploy: warn when a reachable iPhone has the phone
    app at another version (its embedded watch app differs too)."""
    from scripts import watch_deploy as wd
    for phone in devices:
        if phone.kind != "phone" or phone.tunnel_state == "unavailable":
            continue
        version = _devicectl_app_version(frontend_dir, phone.identifier, phone_bundle_id)
        if version is not None and not version.same_release(building):
            print(wd.device_phone_version_warning(phone.name, phone_bundle_id, version, building), file=sys.stderr)


def watchos_device_deploy(
        frontend_dir: Path,
        *,
        debug_mode: bool = False,
        use_existing: bool = False,
        max_size: bool = False,
        watch_wanted: Optional[str] = None,
        phone_wanted: Optional[str] = None,
        with_ios: bool = False,
) -> tuple[list[Optional[str]], Optional[str], str]:
    """Build the watch app, dev-sign it with the watch profile and install it
    directly on the selected Apple Watch (devicectl). The iOS app is not
    built or installed.

    with_ios: also build the iOS app, embed the watch app in it and install
    only the phone app (ios-deploy). The iPhone's companion install delivers
    the embedded watch app; the deploy waits until the watch reports it at
    the same version/build and never installs it directly (that races the
    companion install). Install only, like ios_deploy: nothing is launched.
    Returns (phone udids, watch name or None, phone bundle id)."""
    _require_macos("Apple Watch deploy")
    from scripts import build_targets as bt, watch_deploy as wd
    skip_watch = (watch_wanted or "").strip().lower() == "skip"
    if not with_ios and skip_watch:
        raise wd.WatchDeployError("watch=skip installs the watch app through the iPhone; "
                                  "add with_ios: watchos_deploy with_ios watch=skip")
    if not with_ios and phone_wanted:
        raise wd.WatchDeployError("phone= picks the iPhone for with_ios; add with_ios to install the phone app too.")
    _require_watch_tools(bt.apple_watch_tool_problem(xcodegen=not use_existing, ios_deploy=with_ios), "watchos_deploy")

    phone_bundle_id = _bundle_identifier(frontend_dir)
    watch_bundle_id = phone_bundle_id + wd.WATCH_BUNDLE_SUFFIX
    watch = None
    devices: list = []
    if not skip_watch:
        devices = _devicectl_devices(frontend_dir)
        watch = wd.select_apple_watch(devices, watch_wanted)
        print(f"Using Apple Watch: {watch.label()}")
        note = wd.watch_unreachable_note(watch)
        if note:
            print(f"Warning: {note}", file=sys.stderr)

    # Profiles are checked before the (long) build.
    if with_ios:
        _checked_development_profile(frontend_dir, "phone", phone_bundle_id)
    watch_profile = _checked_development_profile(frontend_dir, "watch", watch_bundle_id, watch.udid if watch else None)
    # Optional: never stops the deploy (the watch app is signed without the widget).
    widget_profile = ios_watch_widgets_mobileprovision_path(
        "development", frontend_dir, bundle_id=watch_bundle_id + bt.WATCH_WIDGET_BUNDLE_SUFFIX,
        device_udid=watch.udid if watch else None)

    if not use_existing:
        if with_ios:
            build_frontend(frontend_dir, platform_name="ios", rust_target="aarch64-apple-ios",
                           debug_mode=debug_mode, max_size=max_size)
        for command in bt.watchos_build_commands(frontend_dir, "watchos", debug_mode):
            run(command, cwd=frontend_dir)
    product = bt.watchos_product(frontend_dir, "watchos", debug_mode)
    if not product.is_dir():
        raise wd.WatchDeployError(f"No built watch app at {product}; rerun without `existing`.")
    wd.check_watch_app_bundle(product, phone_bundle_id)

    if not with_ios:
        _warn_device_phone_version(frontend_dir, devices, phone_bundle_id, wd.read_bundle_version(product))
        signed = sign_watch_app_for_device(frontend_dir, product, watch_profile,
                                           watch_bundle_id=watch_bundle_id, widget_profile=widget_profile)
        print(f"Dev-signed watch app: {signed}")
        print(f"Installing watch app on {watch.name}: {watch_bundle_id}")
        try:
            run(wd.devicectl_install_command(watch.identifier, signed), cwd=frontend_dir)
        except subprocess.CalledProcessError as exc:
            raise wd.WatchDeployError(wd.watch_install_failure_help(watch)) from exc
        print(f"Installed; open GS26 from the app list on {watch.name}.")
        return [], watch.name, phone_bundle_id

    ipa = package_ios_ipa_with_script(frontend_dir, sign_kind="development", debug_mode=debug_mode, watch_app=product)
    print(f"Dev-signed IPA with the watch app: {ipa}")
    app = app_bundle_path(frontend_dir)
    embedded = app / "Watch" / bt.WATCH_APP_NAME
    if not embedded.is_dir():
        raise wd.WatchDeployError(f"Signed iOS app has no embedded watch app: {embedded}")

    expected = wd.read_bundle_version(embedded)
    if expected is None:
        raise wd.WatchDeployError(f"Cannot read the embedded watch app's Info.plist: {embedded}")
    if watch is not None and expected.same_release(
            _devicectl_app_version(frontend_dir, watch.identifier, watch_bundle_id)):
        print(f"Note: {watch.name} already has {watch_bundle_id} {expected.label()}; the version check cannot tell\n"
              "  that copy from the new one. Bump the build number to make the check conclusive.", file=sys.stderr)

    udids: list[Optional[str]] = [phone_wanted] if phone_wanted else _select_ios_device_udids(frontend_dir)
    for udid in udids:
        cmd = ["ios-deploy", *(["--id", udid] if udid else []), "--bundle", str(app)]
        print(f"Installing iOS app on {udid or 'default device'}: {phone_bundle_id}")
        run(cmd, cwd=frontend_dir)

    if watch is None:
        print(f"The iPhone now installs {watch_bundle_id} {expected.label()} on its watch (companion install);"
              " watch=skip does not wait for it.")
        print(wd.watch_manual_install_instructions(phone_bundle_id))
        return udids, None, phone_bundle_id

    _wait_for_device_companion_install(frontend_dir, watch, watch_bundle_id, expected)
    print(f"Installed; open GS26 from the app list on {watch.name}.")
    return udids, watch.name, phone_bundle_id


def _simctl_watch_pair(frontend_dir: Path):
    """An iPhone + Apple Watch simulator pair: the "(active, connected)"
    one, else another existing one (active, then booted first), else a new
    "GS26 iPhone" + "GS26 Apple Watch" pair. Other pairings of the same
    devices are reported, not removed."""
    from scripts import watch_deploy as wd
    pairs = wd.parse_simctl_pairs(run_capture(["xcrun", "simctl", "list", "pairs", "-j"], cwd=frontend_dir))
    pair = wd.choose_sim_pair(pairs)
    if pair is not None:
        print(f"Using simulator pair {pair.pair_id}: {pair.phone_name} + {pair.watch_name} ({pair.state})")
        stale = wd.stale_sim_pairs(pairs, pair)
        if stale:
            print(wd.stale_pair_warning(stale, pair), file=sys.stderr)
        return pair
    print("No iPhone + Apple Watch simulator pair exists; creating one.")
    runtimes = run_capture(["xcrun", "simctl", "list", "runtimes", "-j"], cwd=frontend_dir)
    ios_runtime = wd.choose_runtime(runtimes, "iOS")
    watch_runtime = wd.choose_runtime(runtimes, "watchOS")
    phone_type = wd.choose_device_type(ios_runtime, "iPhone")
    watch_type = wd.choose_device_type(watch_runtime, "Apple Watch")
    phone_cmd, watch_cmd = wd.simctl_create_pair_commands(
        phone_type["identifier"], ios_runtime["identifier"], watch_type["identifier"], watch_runtime["identifier"])
    phone_udid = run_capture(phone_cmd, cwd=frontend_dir).strip()
    watch_udid = run_capture(watch_cmd, cwd=frontend_dir).strip()
    pair_id = run_capture(["xcrun", "simctl", "pair", watch_udid, phone_udid], cwd=frontend_dir).strip()
    return wd.SimPair(pair_id, phone_udid, "GS26 iPhone", "Shutdown",
                      watch_udid, "GS26 Apple Watch", "Shutdown", "(active, disconnected)")


def watchos_simulator_deploy(
        frontend_dir: Path,
        *,
        debug_mode: bool = False,
        use_existing: bool = False,
        max_size: bool = False,
        with_ios: bool = False,
) -> tuple[str, str, str]:
    """Build (or reuse) the simulator watch app, then install and launch it on
    the watch of a paired iPhone + Apple Watch simulator (the iPhone simulator
    is booted for the pairing but gets no app).

    with_ios: also build the simulator iOS app with the watch app embedded and
    install only it; the iPhone simulator's companion install (appconduitd)
    delivers the embedded watch app. The deploy waits until the watch has it
    (same version/build and executable, confirmed by simctl listapps). If it
    has not landed by the timeout, the watch app is installed directly as a
    fallback and checked again; the deploy fails unless the watch then has
    the build just made. Then it launches both.
    Without with_ios the phone app is never installed; if the phone already
    has one embedding a different watch version/build, the deploy stops
    instead of leaving appconduitd a competing install.
    Returns (phone udid, watch udid, phone bundle id)."""
    _require_macos("Apple Watch simulator deploy")
    from scripts import build_targets as bt, watch_deploy as wd
    _require_watch_tools(bt.apple_watch_tool_problem(xcodegen=not use_existing), "watchos_sim_deploy")

    name = wd.simulator_target_name(platform.machine())
    target = bt.TARGETS[name]
    print(f"Apple Watch simulator target: {name} ({target.triple}, watch {' '.join(target.watch_archs)})")
    if not use_existing:
        if with_ios:
            build_frontend(frontend_dir, platform_name="ios", rust_target=target.triple,
                           debug_mode=debug_mode, max_size=max_size)
        for command in bt.watchos_build_commands(frontend_dir, name, debug_mode):
            run(command, cwd=frontend_dir)

    product = bt.watchos_product(frontend_dir, name, debug_mode)
    app = None
    if with_ios:
        app = _stage_app_bundle_from_dx(frontend_dir, platform_name="ios", preferred_bundle_name=APP_BUNDLE_NAME,
                                        debug_mode=debug_mode, ios_target=target.triple)
        if app is None or not app.exists():
            raise wd.WatchDeployError("No simulator iOS app was built; rerun without `existing`.")
        _ios_bundle_tools().validate_app(app, target.triple)
        patch_plist(frontend_dir, app, ios_target=target.triple)
        phone_bundle_id = _bundle_id_from_app(app)
    else:
        phone_bundle_id = _bundle_identifier(frontend_dir)
    if not product.is_dir():
        raise wd.WatchDeployError(f"No built watch simulator app at {product}; rerun without `existing`.")
    watch_bundle_id = wd.check_watch_app_bundle(product, phone_bundle_id)
    if app is not None:
        watch_app = bt.embed_watch_app(product, app)
        for command in bt.simulator_adhoc_sign_commands(app, watch_app):
            run(command, cwd=frontend_dir)
    else:
        watch_app = product
        for command in bt.simulator_watch_adhoc_sign_commands(watch_app):
            run(command, cwd=frontend_dir)

    pair = _simctl_watch_pair(frontend_dir)
    if not pair.active:
        run(["xcrun", "simctl", "pair_activate", pair.pair_id], cwd=frontend_dir)
    # The paired iPhone simulator must be running for the watch simulator to work.
    for udid, state in ((pair.phone_udid, pair.phone_state), (pair.watch_udid, pair.watch_state)):
        if state != "Booted":
            run(["xcrun", "simctl", "boot", udid], cwd=frontend_dir)
        run(["xcrun", "simctl", "bootstatus", udid, "-b"], cwd=frontend_dir)
    try:
        run(["open", "-a", "Simulator"], cwd=frontend_dir)
    except (subprocess.CalledProcessError, FileNotFoundError):
        pass

    if app is not None:
        expected = wd.read_bundle_version(watch_app, with_hash=True)
        if expected is None:
            raise wd.WatchDeployError(f"Cannot read the embedded watch app's Info.plist: {watch_app}")
        run(["xcrun", "simctl", "install", pair.phone_udid, str(app)], cwd=frontend_dir)
        _wait_for_sim_companion_install(frontend_dir, pair, watch_bundle_id, expected, watch_app)
        run(["xcrun", "simctl", "launch", pair.phone_udid, phone_bundle_id], cwd=frontend_dir)
    else:
        building = wd.read_bundle_version(watch_app)
        if building is not None:
            _check_sim_phone_bundled_watch(frontend_dir, pair.phone_udid, phone_bundle_id, building)
        run(["xcrun", "simctl", "install", pair.watch_udid, str(watch_app)], cwd=frontend_dir)
    run(["xcrun", "simctl", "launch", pair.watch_udid, watch_bundle_id], cwd=frontend_dir)
    return pair.phone_udid, pair.watch_udid, phone_bundle_id


def _wear_avd_hint(env: dict[str, str]) -> str:
    from scripts import watch_deploy as wd
    try:
        emulator = _which_in_path("emulator", env.get("PATH", ""))
        names = run_capture([str(emulator), "-list-avds"], cwd=Path.cwd(), env=env).split() if emulator else []
    except (subprocess.CalledProcessError, OSError):
        names = []
    avd_home = Path(env.get("ANDROID_AVD_HOME") or Path.home() / ".android" / "avd")
    wear = wd.wear_avd_names(names, avd_home)
    if wear:
        return "\n  Wear OS AVDs: " + ", ".join(wear) + f"\n  Start one with: emulator -avd {wear[0]}"
    return ("\n  No Wear OS AVD found: create one in Android Studio > Device Manager > Create Virtual Device >"
            " Wear OS (API 30+).")


def wearos_device_deploy(
        frontend_dir: Path,
        *,
        simulator: bool,
        debug_mode: bool = False,
        use_existing: bool = False,
        no_sign: bool = False,
        serial_wanted: Optional[str] = None,
) -> tuple[str, Path]:
    """Build (or reuse) the Wear OS APK and install it on a Wear OS watch
    (simulator=False) or emulator (simulator=True) with the same install
    fallbacks as android_install. Install only, like android_install.
    Returns (serial, apk)."""
    import argparse
    from scripts import build_targets as bt, watch_deploy as wd

    env = _ensure_android_env(frontend_dir, None)
    _require_watch_tools(bt.wear_tool_problem(bt.android_sdk_root(env), adb=True, path=env.get("PATH")),
                         "wearos_sim_deploy" if simulator else "wearos_deploy")
    adb = _resolve_adb(env)
    rows = wd.parse_adb_devices(run_capture([adb, "devices"], cwd=frontend_dir, env=env))
    characteristics: dict[str, str] = {}
    for serial, state in rows:
        if state == "device":
            try:
                characteristics[serial] = _adb_shell_text(frontend_dir, serial, env, "getprop", "ro.build.characteristics")
            except subprocess.CalledProcessError:
                characteristics[serial] = ""
    try:
        serial = wd.select_wear_serial(rows, characteristics, emulator=simulator, wanted=serial_wanted)
    except wd.WatchDeployError as exc:
        if simulator and not serial_wanted:
            raise wd.WatchDeployError(str(exc) + _wear_avd_hint(env)) from exc
        raise
    print(f"Using Wear OS {'emulator' if simulator else 'watch'}: {serial}")

    name = "wearos_sim" if simulator else "wearos"
    if use_existing:
        apk = dist_dir(frontend_dir) / bt.WEAR_APK_NAME
        if not apk.is_file():
            raise wd.WatchDeployError(f"No Wear OS APK at {apk}; rerun without `existing`.")
    else:
        # Gradle finds the SDK through ANDROID_HOME.
        for key in ("ANDROID_HOME", "ANDROID_SDK_ROOT"):
            if env.get(key):
                os.environ[key] = env[key]
        apk = bt.build_watch(frontend_dir, name, argparse.Namespace(debug=debug_mode, dry_run=False, no_sign=no_sign))
        if not debug_mode and bt.wearos_product(frontend_dir, False).name.endswith("-unsigned.apk"):
            raise wd.WatchDeployError(
                "The release Wear OS APK is unsigned and cannot be installed. Set ANDROID_KEYSTORE_PATH,\n"
                "  ANDROID_KEY_ALIAS and ANDROID_KEYSTORE_PASSWORD (the phone app's upload key), or deploy with `debug`.")

    _wait_for_android_package_manager(frontend_dir, serial, env)
    _install_android_apk_with_fallbacks(frontend_dir, serial, apk, env)
    print(f"✅ Installed Wear OS APK on {serial}: {apk}")
    print("Open GS26 from the watch's app list.")
    print("The phone app on the paired phone must be signed with the same key (debug with debug,"
          " release with release), or the Wear Data Layer will not connect them.")
    return serial, apk


def capture_ios_sim_screenshot(
        frontend_dir: Path,
        *,
        debug_mode: bool = False,
        output_dir: Path,
        delay_seconds: float,
        filename_stem: Optional[str] = None,
) -> Path:
    if platform.system() != "Darwin":
        print("Error: iOS simulator screenshot requires macOS.", file=sys.stderr)
        sys.exit(1)

    app = _stage_app_bundle_from_dx(
        frontend_dir,
        platform_name="ios",
        preferred_bundle_name=APP_BUNDLE_NAME,
        debug_mode=debug_mode,
        ios_target=_ios_simulator_rust_target(),
    )
    if app is None or not app.exists():
        raise FileNotFoundError(f"Simulator app bundle not found: {app}")
    _ios_bundle_tools().validate_app(app, _ios_simulator_rust_target())
    patch_plist(frontend_dir, app, ios_target=_ios_simulator_rust_target())

    udid, bundle_id = ios_sim_deploy(frontend_dir, debug_mode=debug_mode)
    if delay_seconds > 0:
        print(f"Waiting {delay_seconds:.1f}s before iOS simulator screenshot capture")
        time.sleep(delay_seconds)

    local_name = f"{_sanitize_screenshot_stem(filename_stem or bundle_id)}.png"
    local_path = output_dir / local_name
    run(["xcrun", "simctl", "io", udid, "screenshot", str(local_path)], cwd=frontend_dir)
    print(f"iOS simulator screenshot saved: {local_path}")
    return local_path


def capture_macos_screenshot(
        frontend_dir: Path,
        *,
        output_dir: Path,
        delay_seconds: float,
        filename_stem: Optional[str] = None,
        window_size: tuple[int, int] = (1440, 900),
) -> Path:
    _app, bundle_id, executable, process_pid = _open_macos_app_for_capture(frontend_dir)
    local_name = f"{_sanitize_screenshot_stem(filename_stem or 'macos')}.png"
    local_path = output_dir / local_name
    preview_size = _fit_preview_window_size(window_size)
    bounds = _resize_macos_capture_window(frontend_dir, process_pid, window_size=preview_size)
    if delay_seconds > 0:
        print(f"Waiting {delay_seconds:.1f}s before macOS screenshot capture")
        time.sleep(delay_seconds)
    _capture_macos_app_content(frontend_dir, local_path, window_region=bounds, target_size=window_size)
    _kill_macos_app(bundle_id, executable, frontend_dir)
    print(f"macOS screenshot saved: {local_path}")
    return local_path


def capture_publisher_screenshots(
        frontend_dir: Path,
        *,
        debug_mode: bool,
        max_size_mode: bool,
        use_existing: bool,
        output_dir: Path,
        delay_seconds: float,
        desktop_window_size: tuple[int, int],
        ios_window_size: tuple[int, int],
        android_window_size: tuple[int, int],
) -> list[Path]:
    if platform.system() != "Darwin":
        raise RuntimeError("publisher_screenshots currently requires macOS because it captures the macOS app window.")

    desktop_dir = output_dir / "desktop"
    ios_dir = output_dir / "ios"
    android_dir = output_dir / "android"
    for path in (desktop_dir, ios_dir, android_dir):
        path.mkdir(parents=True, exist_ok=True)

    if not use_existing:
        build_frontend(
            frontend_dir,
            platform_name="macos",
            rust_target=None,
            debug_mode=debug_mode,
            max_size=max_size_mode,
        )
    _app, bundle_id, executable, process_pid = _open_macos_app_for_capture(frontend_dir)
    captures = [
        ("desktop", desktop_dir / "publisher-desktop.png", desktop_window_size),
        ("ios-phone", ios_dir / "publisher-ios-phone.png", ios_window_size),
        ("ios-tablet", ios_dir / "publisher-ios-tablet.png", (2048, 2732)),
        ("android-phone", android_dir / "publisher-android-phone.png", android_window_size),
        ("android-tablet7", android_dir / "publisher-android-tablet7.png", (1600, 2560)),
        ("android-tablet10", android_dir / "publisher-android-tablet10.png", (1920, 3072)),
    ]
    results: list[Path] = []
    try:
        for label, output_path, target_size in captures:
            preview_size = _fit_preview_window_size(target_size)
            print(f"Capturing {label} publisher screenshot at {target_size[0]}x{target_size[1]}")
            bounds = _resize_macos_capture_window(frontend_dir, process_pid, window_size=preview_size)
            if delay_seconds > 0:
                print(f"Waiting {delay_seconds:.1f}s before {label} screenshot capture")
                time.sleep(delay_seconds)
            _capture_macos_app_content(frontend_dir, output_path, window_region=bounds, target_size=target_size)
            results.append(output_path)
    finally:
        _kill_macos_app(bundle_id, executable, frontend_dir)

    manifest_lines = [
        f"desktop={results[0]}",
        f"ios_phone={results[1]}",
        f"ios_tablet={results[2]}",
        f"android_phone={results[3]}",
        f"android_tablet7={results[4]}",
        f"android_tablet10={results[5]}",
        f"desktop_window={desktop_window_size[0]}x{desktop_window_size[1]}",
        f"ios_window={ios_window_size[0]}x{ios_window_size[1]}",
        f"android_window={android_window_size[0]}x{android_window_size[1]}",
        "ios_tablet_window=2048x2732",
        "android_tablet7_window=1600x2560",
        "android_tablet10_window=1920x3072",
        f"delay_seconds={delay_seconds:.1f}",
    ]
    _write_screenshot_manifest(output_dir, manifest_lines)
    return results


def macos_deploy(frontend_dir: Path) -> Path:
    if platform.system() != "Darwin":
        print("Error: macos_deploy requires macOS.", file=sys.stderr)
        sys.exit(1)

    src_app = app_bundle_path(frontend_dir)
    if not src_app.exists():
        raise FileNotFoundError(f"App bundle not found: {src_app}")

    applications_dir = Path("/Applications")
    dst_app = applications_dir / APP_BUNDLE_NAME

    print(f"Deploying macOS app → {dst_app} (from {src_app.name})")

    if dst_app.exists():
        print(f"Removing existing /Applications copy: {dst_app}")
        shutil.rmtree(dst_app)

    try:
        shutil.copytree(src_app, dst_app, symlinks=True)
    except PermissionError as e:
        print(
            "Error: Permission denied copying into /Applications.\n"
            "Try one of these:\n"
            "  - Run: sudo ./build.py macos_deploy\n"
            "  - Or deploy to ~/Applications (create it) and drag-drop manually.\n"
            f"Original error: {e}",
            file=sys.stderr,
        )
        sys.exit(1)

    print(f"✅ Deployed: {dst_app}")
    return dst_app


def _host_macos_target() -> str:
    override = os.environ.get("GS26_MACOS_TARGET", "").strip()
    if override:
        return override

    m = platform.machine().lower()
    if "arm" in m or "aarch64" in m:
        return "aarch64-apple-darwin"
    return "x86_64-apple-darwin"


def _windows_target_default() -> str:
    return os.environ.get("GS26_WINDOWS_TARGET", "x86_64-pc-windows-msvc").strip()


def _detect_android_sdk_root() -> Optional[Path]:
    candidates = [
        os.environ.get("ANDROID_SDK_ROOT", "").strip(),
        os.environ.get("ANDROID_HOME", "").strip(),
        str(Path.home() / "Library" / "Android" / "sdk"),
        str(Path.home() / "Android" / "Sdk"),
        "/Library/Android/sdk",
    ]
    for candidate in candidates:
        if not candidate:
            continue
        path = Path(candidate).expanduser()
        if path.is_dir():
            return path
    return None


def _detect_android_ndk_root(sdk_root: Optional[Path]) -> Optional[Path]:
    # ANDROID_NDK_HOME first: CI pins it to the NDK it installs, while hosted
    # runner images preset ANDROID_NDK_ROOT to their own default NDK (r27 on
    # GitHub, which links 4 KB pages).
    env_candidates = [
        os.environ.get("ANDROID_NDK_HOME", "").strip(),
        os.environ.get("NDK_HOME", "").strip(),
        os.environ.get("ANDROID_NDK_ROOT", "").strip(),
    ]
    for candidate in env_candidates:
        if not candidate:
            continue
        path = Path(candidate).expanduser()
        if path.is_dir():
            return path

    if sdk_root is None:
        return None

    versioned_ndk = sdk_root / "ndk"
    if versioned_ndk.is_dir():
        versions = sorted((p for p in versioned_ndk.iterdir() if p.is_dir()), key=lambda p: p.name)
        if versions:
            return versions[-1]

    ndk_bundle = sdk_root / "ndk-bundle"
    if ndk_bundle.is_dir():
        return ndk_bundle

    return None


def _android_tool_paths(sdk_root: Path, ndk_root: Optional[Path]) -> list[Path]:
    paths: list[Path] = []
    for rel in [
        Path("platform-tools"),
        Path("emulator"),
        Path("cmdline-tools/latest/bin"),
        Path("cmdline-tools/bin"),
        Path("tools/bin"),
        Path("build-tools"),
    ]:
        base = sdk_root / rel
        if base.is_dir():
            if rel == Path("build-tools"):
                versions = sorted((p for p in base.iterdir() if p.is_dir()), key=lambda p: p.name)
                if versions:
                    paths.append(versions[-1])
            else:
                paths.append(base)

    if ndk_root is not None:
        for rel in [Path("toolchains/llvm/prebuilt/darwin-x86_64/bin"),
                    Path("toolchains/llvm/prebuilt/darwin-arm64/bin")]:
            base = ndk_root / rel
            if base.is_dir():
                paths.append(base)
    return paths


def _ensure_android_env(frontend_dir: Path, env: Optional[dict[str, str]]) -> dict[str, str]:
    merged = dict(env or os.environ.copy())
    # Google Play requires 16 KB page support for apps targeting Android 15+:
    # every LOAD segment of a 64-bit .so aligned to 16 KB. NDK r28+ links that
    # way by default; the flag keeps it independent of the NDK in use.
    # scripts/check_android_alignment.py verifies the packaged result.
    if ANDROID_PAGE_SIZE_LINK_ARG not in merged.get("RUSTFLAGS", ""):
        _append_rustflags(merged, ["-C", ANDROID_PAGE_SIZE_LINK_ARG])
    gradle_user_home = frontend_dir / ".gradle-user-home"
    gradle_user_home.mkdir(parents=True, exist_ok=True)
    merged["GRADLE_USER_HOME"] = str(gradle_user_home)

    sdk_root = _detect_android_sdk_root()
    if sdk_root is None:
        print(
            "Warning: Android SDK not found. Set ANDROID_SDK_ROOT or install it under ~/Library/Android/sdk.",
            file=sys.stderr,
        )
        return merged

    ndk_root = _detect_android_ndk_root(sdk_root)
    merged["ANDROID_SDK_ROOT"] = str(sdk_root)
    merged["ANDROID_HOME"] = str(sdk_root)
    if ndk_root is not None:
        merged["ANDROID_NDK_ROOT"] = str(ndk_root)
        merged["ANDROID_NDK_HOME"] = str(ndk_root)
        merged["NDK_HOME"] = str(ndk_root)
    else:
        print(
            f"Warning: Android NDK not found under {sdk_root}. Native Android builds may fail until it is installed.",
            file=sys.stderr,
        )

    tool_paths = [str(p) for p in _android_tool_paths(sdk_root, ndk_root)]
    if tool_paths:
        merged["PATH"] = os.pathsep.join(tool_paths + [merged.get("PATH", "")]).rstrip(os.pathsep)

    print(f"Using Android SDK: {sdk_root}")
    if ndk_root is not None:
        print(f"Using Android NDK: {ndk_root}")
    return merged


def _reset_android_gradle_home(frontend_dir: Path) -> None:
    gradle_user_home = frontend_dir / ".gradle-user-home"
    if not gradle_user_home.exists():
        return
    shutil.rmtree(gradle_user_home, ignore_errors=True)
    gradle_user_home.mkdir(parents=True, exist_ok=True)
    print("Reset local Android Gradle home to recover from cache corruption.")


def _looks_like_android_gradle_cache_corruption(text: str) -> bool:
    lowered = text.lower()
    return (
            "immutable workspace" in lowered
            or ("aar-metadata.properties" in lowered and ".gradle-user-home/caches" in lowered)
            or ("the contents of the immutable workspace" in lowered)
    )


def _default_rust_target_for_frontend(platform_name: Optional[str]) -> Optional[str]:
    if platform_name is None or platform_name == "web":
        return None
    if platform_name == "macos":
        return _host_macos_target()
    if platform_name == "windows":
        return _windows_target_default()
    if platform_name == "linux":
        machine = platform.machine().lower()
        if machine in {"x86_64", "amd64"}:
            return "x86_64-unknown-linux-gnu"
        if machine in {"aarch64", "arm64"}:
            return "aarch64-unknown-linux-gnu"
        if machine.startswith("armv7"):
            return "armv7-unknown-linux-gnueabihf"
    return None


def _ensure_windows_icon_compat(frontend_dir: Path) -> None:
    """
    Some dx/windows bundle paths resolve to legacy/default icon locations.
    Create compatibility paths so canonicalize does not fail on Windows.
    """
    src_png = frontend_dir / "assets" / "icon.png"
    if not src_png.exists():
        print(f"Warning: Windows icon source not found: {src_png}", file=sys.stderr)
        return

    icons_dir = frontend_dir / "icons"
    icons_dir.mkdir(parents=True, exist_ok=True)
    src_ico = frontend_dir / "assets" / "icon.ico"
    dst_ico = icons_dir / "icon.ico"

    if src_ico.exists():
        if not dst_ico.exists():
            dst_ico.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src_ico, dst_ico)
        return

    if src_ico.exists() or dst_ico.exists():
        return

    try:
        from PIL import Image  # type: ignore

        img = Image.open(src_png)
        # Include common Windows icon sizes.
        sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
        img.save(dst_ico, format="ICO", sizes=sizes)
        generated = True
    except Exception:
        generated = False

    if not generated:
        # Last-resort fallback if PIL is unavailable.
        # This may not produce a valid ICO for all tooling.
        shutil.copy2(src_png, dst_ico)
        print(
            "Warning: Pillow not available; copied PNG bytes to icon.ico. "
            "Install Pillow for a proper Windows icon.",
            file=sys.stderr,
        )


def _ensure_bundle_icon_compat(frontend_dir: Path) -> None:
    src_png = frontend_dir / "assets" / "icon.png"
    if not src_png.exists():
        print(f"Warning: bundle icon source not found: {src_png}", file=sys.stderr)
        return

    icons_dir = frontend_dir / "icons"
    icons_dir.mkdir(parents=True, exist_ok=True)

    src_ico = frontend_dir / "assets" / "icon.ico"
    dst_ico = icons_dir / "icon.ico"
    if src_ico.exists() and not dst_ico.exists():
        shutil.copy2(src_ico, dst_ico)

    try:
        from PIL import Image  # type: ignore
    except Exception:
        print(
            "Warning: Pillow not available; cannot generate desktop bundle icon set.",
            file=sys.stderr,
        )
        fallback_targets = [
            icons_dir / "32x32.png",
            icons_dir / "64x64.png",
            icons_dir / "128x128.png",
            icons_dir / "128x128@2x.png",
            icons_dir / "256x256.png",
            icons_dir / "512x512.png",
            icons_dir / "icon.png",
        ]
        for target in fallback_targets:
            if not target.exists():
                shutil.copy2(src_png, target)
        return

    try:
        img = Image.open(src_png).convert("RGBA")
    except Exception as exc:
        print(f"Warning: failed to open bundle icon source {src_png}: {exc}", file=sys.stderr)
        return

    icon_targets = {
        "32x32.png": 32,
        "64x64.png": 64,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "256x256.png": 256,
        "512x512.png": 512,
        "icon.png": 512,
    }
    for filename, size in icon_targets.items():
        target = icons_dir / filename
        if target.exists():
            continue
        img.resize((size, size), Image.LANCZOS).save(target, format="PNG")

    if not dst_ico.exists():
        try:
            img.save(dst_ico, format="ICO",
                     sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
        except Exception as exc:
            print(f"Warning: failed generating bundle icon ICO {dst_ico}: {exc}", file=sys.stderr)

    dst_icns = icons_dir / "icon.icns"
    if not dst_icns.exists() and platform.system() == "Darwin":
        iconutil = shutil.which("iconutil")
        if iconutil is None:
            print("Warning: iconutil not available; cannot generate macOS .icns icon.", file=sys.stderr)
            return

        with tempfile.TemporaryDirectory(prefix="gs26-iconset-") as tmp:
            iconset_dir = Path(tmp) / "AppIcon.iconset"
            iconset_dir.mkdir(parents=True, exist_ok=True)
            macos_icon_targets = {
                "icon_16x16.png": 16,
                "icon_16x16@2x.png": 32,
                "icon_32x32.png": 32,
                "icon_32x32@2x.png": 64,
                "icon_128x128.png": 128,
                "icon_128x128@2x.png": 256,
                "icon_256x256.png": 256,
                "icon_256x256@2x.png": 512,
                "icon_512x512.png": 512,
                "icon_512x512@2x.png": 1024,
            }
            for filename, size in macos_icon_targets.items():
                img.resize((size, size), Image.LANCZOS).save(iconset_dir / filename, format="PNG")
            try:
                run([iconutil, "-c", "icns", str(iconset_dir), "-o", str(dst_icns)], cwd=frontend_dir)
            except subprocess.CalledProcessError as exc:
                print(f"Warning: failed generating macOS icon {dst_icns}: {exc}", file=sys.stderr)


def _patch_macos_bundle_icon(frontend_dir: Path) -> None:
    app = rename_macos_app_bundle(frontend_dir) or app_bundle_path(frontend_dir)
    if not app.exists():
        return

    icon_src = frontend_dir / "icons" / "icon.icns"
    if not icon_src.exists():
        return

    resources_dir = app / "Contents" / "Resources"
    resources_dir.mkdir(parents=True, exist_ok=True)
    icon_dst = resources_dir / "icon.icns"
    if not icon_dst.exists() or icon_src.read_bytes() != icon_dst.read_bytes():
        shutil.copy2(icon_src, icon_dst)
    run([sys.executable, str(frontend_dir / "scripts/apple_app_icons.py"), "macos",
         str(frontend_dir), str(app)], cwd=frontend_dir)

    plist_path = app / "Contents" / "Info.plist"
    if not plist_path.exists():
        return

    with plist_path.open("rb") as f:
        info = plistlib.load(f)

    executable_name = str(info.get("CFBundleExecutable") or "").strip()
    macos_dir = app / "Contents" / "MacOS"
    if executable_name and macos_dir.exists() and executable_name != APP_NAME:
        src_executable = macos_dir / executable_name
        dst_executable = macos_dir / APP_NAME
        if src_executable.exists() and not dst_executable.exists():
            src_executable.rename(dst_executable)

    if info.get("CFBundleDisplayName") != APP_NAME:
        info["CFBundleDisplayName"] = APP_NAME
    if info.get("CFBundleName") != APP_NAME:
        info["CFBundleName"] = APP_NAME
    if info.get("CFBundleExecutable") != APP_NAME:
        info["CFBundleExecutable"] = APP_NAME
    if info.get("CFBundleIconFile") != "icon.icns":
        info["CFBundleIconFile"] = "icon.icns"
    with plist_path.open("wb") as f:
        plistlib.dump(info, f, sort_keys=False)


def _copy_web_favicon(frontend_dir: Path) -> None:
    """The station answers /favicon.ico with dist/public/icon.png."""
    shutil.copy2(frontend_dir / "icons" / "favicon.png", frontend_dir / "dist" / "public" / "icon.png")


def build_frontend(
        frontend_dir: Path,
        platform_name: Optional[str] = None,
        *,
        rust_target: Optional[str] = None,
        debug_mode: bool = False,
        max_size: bool = False,
        android_package_type: Optional[str] = None,
        macos_include_dmg: bool = True,
        sign_macos: bool = True,
        linux_packaging: "linux_packages.LinuxPackaging | str | None" = None,
) -> None:
    # Linux packaging steps: a resolved selection, a `linux=` LIST, or None for
    # GS26_LINUX_PACKAGES / every step. Checked before anything is built.
    linux_selection = linux_packages.DEFAULT
    if platform_name == "linux":
        if isinstance(linux_packaging, linux_packages.LinuxPackaging):
            linux_selection = linux_packaging
        else:
            linux_selection = linux_packages.resolve(linux_packaging)
    try:
        linux_bundle_partial = False
        public_dir = frontend_dir / "dist" / "public"
        is_web_build = platform_name in {None, "web"}

        if is_web_build and public_dir.exists():
            print(f"Removing existing public artifacts: {public_dir}")
            shutil.rmtree(public_dir)
        if is_web_build:
            _clear_dx_web_cache(frontend_dir)
        elif platform_name == "android":
            clear_generated_android_project(frontend_dir, debug_mode)
            clear_android_staging_artifacts(frontend_dir)
        elif platform_name == "ios":
            clear_ios_staging_bundle(frontend_dir)
            clear_ios_dx_bundle_cache(frontend_dir, debug_mode)
        else:
            _ensure_bundle_icon_compat(frontend_dir)

        if platform_name == "macos":
            clear_app_bundle(frontend_dir)

        env = _dx_bundle_env(frontend_dir) if (is_container() or in_docker_build()) else None
        # CLI tools execute on the build host. Preserve this environment before
        # adding application target flags (in particular the iOS linker target).
        host_tool_env = os.environ.copy()
        host_tool_env.update(env or {})
        if platform_name == "android":
            env = _ensure_android_env(frontend_dir, env)
        elif platform_name == "ios":
            env = _ensure_ios_deployment_env(frontend_dir, env, rust_target)
        elif platform_name == "windows":
            if env is None:
                env = os.environ.copy()
            env["DIOXUS_PRODUCT_NAME"] = WINDOWS_APP_NAME
            env["DIOXUS_APP_TITLE"] = WINDOWS_APP_NAME
        elif platform_name == "macos":
            if env is None:
                env = os.environ.copy()
            env["DIOXUS_PRODUCT_NAME"] = APP_NAME
            env["DIOXUS_APP_TITLE"] = APP_NAME
            # Dioxus.toml minimum_system_version; Xcode 27 builds for macOS 12+
            # only, below Rust's own defaults (10.12 Intel, 11.0 Apple silicon).
            env.setdefault("MACOSX_DEPLOYMENT_TARGET", MACOS_DEPLOYMENT_TARGET)
        elif platform_name == "linux":
            if env is None:
                env = os.environ.copy()
            env["DIOXUS_PRODUCT_NAME"] = LINUX_PACKAGE_NAME
            env["DIOXUS_APP_TITLE"] = WINDOWS_APP_NAME
            env.setdefault("APPIMAGE_EXTRACT_AND_RUN", "1")
            # AppStream validation fetches the homepage URL and fails offline
            # (e.g. a Pi build with no internet). The metadata still ships.
            env.setdefault("LDAI_NO_APPSTREAM", "1")

        ensured_wasm_bindgen = _ensure_wasm_bindgen_cli(frontend_dir, host_tool_env)
        if env is not None and ensured_wasm_bindgen is not None:
            env["WASM_BINDGEN"] = str(ensured_wasm_bindgen)
            env["DIOXUS_WASM_BINDGEN"] = str(ensured_wasm_bindgen)
            env["DIOXUS_WASM_BINDGEN_PATH"] = str(ensured_wasm_bindgen)

        if is_container():
            _prebuild_frontend_for_container(frontend_dir)

            # quick sanity prints (won't install anything)
            try:
                _verify_container_wasm_opt(frontend_dir, env)
            except Exception:
                print("Warning: could not verify wasm-opt using the inherited PATH", file=sys.stderr)

        # Find dx using the same PATH we will run with (important in containers)
        dx_path = None
        try:
            if env is not None:
                dx_path = _find_dx(env["PATH"])
            else:
                dx_path = _find_dx(os.environ.get("PATH", ""))
        except NotDioxusCliError as exc:
            print(f"\nError: {exc}", file=sys.stderr)
            sys.exit(1)

        if dx_path:
            cmd = [str(dx_path), "bundle"]
        else:
            cmd = ["dx", "bundle"]
        dx_version = _installed_dx_version(frontend_dir, env)
        pinned_dx = _pinned_dioxus_cli_version()
        if dx_version and pinned_dx and dx_version != pinned_dx:
            print(f"Warning: dx {dx_version} is not the pinned Dioxus CLI {pinned_dx}; install it with "
                  f"`{_dioxus_cli_install_command()}`.", file=sys.stderr)
        dioxus_versions = _workspace_dioxus_versions(frontend_dir)
        dx_line_filter = _dx_version_line_filter(dx_version, dioxus_versions)

        if not debug_mode:
            cmd.append("--release")

        if platform_name:
            cmd.extend(["--platform", platform_name])
            if platform_name == "ios":
                # Build an app bundle only. Final IPA signing/packaging is handled by our
                # repo-local scripts so dx should not attempt automatic Apple signing here.
                cmd.extend(["--package-types", "ios"])
            elif platform_name == "macos":
                # Keep the real debug/release .app; package its DMG below using
                # an explicit allocation instead of hdiutil's implicit estimate.
                cmd.extend(["--package-types", "macos"])
            elif platform_name == "windows":
                _ensure_windows_icon_compat(frontend_dir)
                cmd.extend(["--windows-subsystem", "WINDOWS"])
        else:
            cmd.extend(["--platform", "web"])

        if not rust_target:
            rust_target = _default_rust_target_for_frontend(platform_name)

        if platform_name in {"windows", "linux", "macos"}:
            _clear_dioxus_bundle_identity_cache(frontend_dir, rust_target, debug_mode, platform_name)
        if platform_name == "windows":
            prepare_windows_dist_for_bundle(frontend_dir)
        elif platform_name == "linux":
            cleanup_linux_package_artifacts(frontend_dir)
            cleanup_linux_loose_binary_artifacts(frontend_dir)

        if rust_target:
            cmd.extend(["--target", rust_target])

        try:
            android_bundle_partial = False
            # Android needs this command's failure context even without a line
            # filter or LOG_FILE; old logs cannot authorize stale packaging.
            # _dx_version_line_filter always returns a filter, so every dx run
            # (retries below included) streams through run_filtered and dx's
            # version notice is rewritten when only the CLI patch is ahead.
            if platform_name == "android" or dx_line_filter is not None:
                run_filtered(cmd, cwd=frontend_dir, env=env, line_filter=dx_line_filter)
            else:
                run(cmd, cwd=frontend_dir, env=env, capture_failure=True)
        except subprocess.CalledProcessError as failure:
            err_text = failure.output if isinstance(failure.output, str) else ""
            if not err_text.strip() or getattr(failure, "rust_compile_failed", False) or _looks_like_rust_compile_failure(err_text):
                raise

            if platform_name == "android" and _looks_like_android_gradle_cache_corruption(err_text):
                _reset_android_gradle_home(frontend_dir)
                env = _ensure_android_env(frontend_dir, env)
                print("Retrying Android build after resetting local Gradle cache state")
                if dx_line_filter is not None:
                    run_filtered(cmd, cwd=frontend_dir, env=env, line_filter=dx_line_filter)
                else:
                    run(cmd, cwd=frontend_dir, env=env)
            elif _looks_like_wasm_bindgen_failure(err_text):
                hinted = _extract_wasm_bindgen_version_hint(err_text)
                prior_override = os.environ.get("GS_WASM_BINDGEN_CLI_VERSION")
                if hinted:
                    os.environ["GS_WASM_BINDGEN_CLI_VERSION"] = hinted
                try:
                    ensured = _ensure_wasm_bindgen_cli(frontend_dir, host_tool_env)
                    if env is not None and ensured is not None:
                        env["WASM_BINDGEN"] = str(ensured)
                        env["DIOXUS_WASM_BINDGEN"] = str(ensured)
                        env["DIOXUS_WASM_BINDGEN_PATH"] = str(ensured)
                    print("Retrying frontend build after wasm-bindgen-cli fix")
                    if dx_line_filter is not None:
                        run_filtered(cmd, cwd=frontend_dir, env=env, line_filter=dx_line_filter)
                    else:
                        run(cmd, cwd=frontend_dir, env=env)
                finally:
                    if hinted:
                        if prior_override is None:
                            os.environ.pop("GS_WASM_BINDGEN_CLI_VERSION", None)
                        else:
                            os.environ["GS_WASM_BINDGEN_CLI_VERSION"] = prior_override
            elif (
                    platform_name == "android"
                    and _android_gradle_fallback_allowed(
                        failure, _generated_android_app_dir(frontend_dir, debug_mode))
            ):
                print(
                    "Warning: dx android bundler failed after staging the Gradle project; falling back to repo-managed "
                    "Android rebuild.",
                    file=sys.stderr,
                )
                android_bundle_partial = True
            elif (
                    platform_name == "linux"
                    and (_dx_out_root(frontend_dir) / _frontend_package_name(frontend_dir) / (
                    "debug" if debug_mode else "release"
            ) / "linux" / "app").exists()
            ):
                print(
                    "Warning: dx linux bundler failed after staging the app payload; falling back to manual AppImage "
                    "packaging.",
                    file=sys.stderr,
                )
                linux_bundle_partial = True
            else:
                raise

        if platform_name in {None, "web"}:
            _manual_optimize_web_wasm(frontend_dir, env, max_size=max_size)
            _prune_stale_hashed_assets(frontend_dir)
            _validate_web_asset_references(frontend_dir)
            _copy_web_favicon(frontend_dir)
            _compress_web_assets(frontend_dir, env)
        elif platform_name == "android":
            rebuild_patched_android_bundle(frontend_dir, debug_mode, env)

        if platform_name == "macos":
            rename_macos_app_bundle(frontend_dir, debug_mode=debug_mode)
            remove_legacy_app_bundle(frontend_dir)
            remove_legacy_dmgs(frontend_dir)
            _patch_macos_bundle_icon(frontend_dir)
            if sign_macos:
                sign_macos_app_and_dmg(frontend_dir, include_dmg=macos_include_dmg)
            elif macos_include_dmg:
                rebuild_macos_dmg(frontend_dir)
        elif platform_name in {"windows", "linux"}:
            if not (platform_name == "linux" and linux_bundle_partial):
                rename_windows_linux_artifacts(frontend_dir, platform_name)
            if platform_name == "windows":
                build_manual_windows_installer(frontend_dir, rust_target, debug_mode)
            else:
                cleanup_linux_generated_package_artifacts(frontend_dir)
                if not linux_bundle_partial:
                    patch_linux_bundle_metadata(frontend_dir)
                package_linux_bundle(frontend_dir, rust_target, debug_mode, linux_selection)
                cleanup_linux_generated_package_artifacts(frontend_dir)
                cleanup_linux_loose_binary_artifacts(frontend_dir)
        elif platform_name == "android":
            rename_android_artifacts(frontend_dir)
            if android_package_type != "aab":
                build_android_universal_apk(frontend_dir)

        if platform_name == "ios":
            staged_app = _stage_app_bundle_from_dx(
                frontend_dir,
                platform_name="ios",
                preferred_bundle_name=APP_BUNDLE_NAME,
                debug_mode=debug_mode,
                ios_target=rust_target or "aarch64-apple-ios",
            )
            if staged_app is None:
                raise FileNotFoundError("No iOS bundle in the requested profile; rebuild without existing artifacts")
            _ios_bundle_tools().validate_app(staged_app, rust_target or "aarch64-apple-ios")
            patch_plist(frontend_dir, staged_app, ios_target=rust_target or "aarch64-apple-ios")
            # dx also copies its own bundle (GroundstationFrontend.app) into
            # dist/; the watch embedding step needs exactly one staged app.
            remove_legacy_app_bundle(frontend_dir)

    except FileNotFoundError as e:
        _print_missing_tool("Frontend build", e, frontend_dir)
        sys.exit(127)
    except subprocess.CalledProcessError as e:
        _print_command_failure("Frontend build", e, frontend_dir)
        sys.exit(e.returncode)


def _configure_log_file(repo_root: Path, log_file_arg: Optional[str]) -> None:
    global LOG_FILE
    if not log_file_arg:
        return
    log_path = Path(log_file_arg)
    if not log_path.is_absolute():
        log_path = repo_root / log_path
    log_path.parent.mkdir(parents=True, exist_ok=True)
    log_path.write_text("", encoding="utf-8")
    LOG_FILE = log_path
    print(f"Logging command output to: {LOG_FILE}")


def _display_build_script_path() -> str:
    frontend_dir = _resolve_frontend_dir()
    script_dir = _frontend_script_dir()
    if script_dir == frontend_dir:
        return "./build.py"
    return "./frontend/build.py"


def _host_frontend_platform() -> tuple[str, Optional[str]]:
    system = platform.system()
    if system == "Darwin":
        return "macos", None
    if system == "Windows":
        return "windows", None
    if system == "Linux":
        return "linux", None
    return "web", None


def print_usage(exit_code: int = 1) -> None:
    build_script = _display_build_script_path()
    print("Frontend build script")
    print("")
    print("Usage:")
    print(f"  {build_script}                         # default: clean Android build")
    print(f"  {build_script} frontend_web|web [debug] [max_size] [existing] [log=<path>]")
    print(f"  {build_script} --target list|<name>|all|all,sims [--docker] [--release|--debug] [--final|--no-sign] [--dry-run]")
    print(f"  {build_script} --target watchos|watchos_sim|watchos_sim_intel|wearos|wearos_sim [--debug] [--no-sign] [--dry-run]")
    print(f"  {build_script} ios|ios_sim|macos|windows|android|candroid|linux [debug] [existing] [no_sign] [log=<path>]")
    print(f"  {build_script} android [apk|aab] [debug] [existing] [no_sign] [log=<path>]")
    print(f"  {build_script} linux [debug] [linux=appimage,deb,rpm,arch,flatpak|all|none] [log=<path>]")
    print(f"  {build_script} --target linux|linux-arm64 [--docker] [--linux LIST]")
    print("")
    print("Frontend packaging and deploy actions:")
    print(f"  {build_script} ios_deploy [debug] [existing]   # dev-sign/install on connected iPhone/iPad")
    print(f"  {build_script} ios_sim_deploy [debug] [existing]"
          "   # embeds the built simulator watch app (watchos_sim_deploy) when there is one")
    print(f"  {build_script} watchos_deploy [debug] [existing] [watch=<name|udid>]"
          "   # dev-sign/install ONLY the Apple Watch app, directly on the watch")
    print(f"  {build_script} watchos_deploy with_ios [debug] [existing] [watch=<name|udid|skip>] [phone=<udid>]"
          "   # install the iPhone app; wait for its companion install of the embedded watch app")
    print(f"  {build_script} watchos_sim_deploy [debug] [existing] [with_ios]"
          "   # watch app on the active watch simulator pair (with_ios: via the phone's companion install)")
    print(f"  {build_script} wearos_deploy [debug] [existing] [no_sign] [serial=<adb serial>]   # Wear OS watch (adb)")
    print(f"  {build_script} wearos_sim_deploy [debug] [existing] [serial=<adb serial>]   # running Wear OS emulator")
    print(
        f"  {build_script} ios_sim_screenshot [debug] [existing] [screenshot_delay=<seconds>] ["
        "screenshot_out=<path>] [screenshot_name=<name>]")
    print(f"  {build_script} ios_sign [debug] [existing]")
    print(f"  {build_script} ios_dist_sign [debug] [existing]")
    print(
        f"  {build_script} android_install [debug] [existing]   # build/install APK to a connected emulator/device")
    print(
        f"  {build_script} android_screenshot [debug] [existing] [screenshot_delay=<seconds>] ["
        "screenshot_out=<path>] [screenshot_name=<name>]")
    print(
        f"  {build_script} publisher_screenshots [debug] [existing] [screenshot_delay=<seconds>] ["
        "screenshot_out=<path>] [desktop_window=<width>x<height>] [ios_window=<width>x<height>] ["
        "android_window=<width>x<height>]")
    print(f"  {build_script} macos_deploy [debug] [existing] [no_sign]")
    print(f"  {build_script} macos_sign [debug] [existing] [no_sign]")
    print(f"  {build_script} macos_notarize [debug] [existing]")
    print("")
    print("What this script owns:")
    print("  - Dioxus frontend builds for web/desktop/mobile")
    print("  - wasm optimization and compression for web")
    print("  - iOS packaging/signing (`ios` signs a distribution IPA; `ios_deploy` uses development signing)")
    print("  - Android bundle/APK generation and install")
    print("  - macOS signing/notarization/deploy")
    print("  - Windows/Linux packaging helpers (AppImage, deb, rpm, Arch, Flatpak)")
    print("  - frontend icon compatibility and asset generation")
    print("")
    print("Options:")
    print("  debug                             # skip --release")
    print("  max_size                          # extra wasm size optimization for web")
    print("  existing                          # reuse existing build artifacts when action allows it")
    print("  no_sign                           # skip macOS bundle signing/dmg signing")
    print("  apk|aab                           # Android package type")
    print("  log=<path>                        # tee command output into a log file")
    print("  screenshot_delay=<seconds>        # wait before capturing screenshot")
    print("  screenshot_out=<path>             # output directory for screenshot actions")
    print("  screenshot_name=<name>            # screenshot filename stem")
    print("  desktop_window=<width>x<height>   # desktop output size for publisher screenshot")
    print("  ios_window=<width>x<height>       # iPhone output size for publisher screenshot set")
    print("  android_window=<width>x<height>   # Android phone output size for publisher screenshot set")
    print("  with_ios                          # watchos_deploy/watchos_sim_deploy: also build and install the phone app")
    print("  watch=<name|udid|identifier|skip> # Apple Watch for watchos_deploy (skip, with_ios only: install via the iPhone)")
    print("  phone=<udid>                      # iPhone for watchos_deploy with_ios (default: ios-deploy selection)")
    print("  serial=<adb serial>               # Wear OS device/emulator for wearos_deploy/wearos_sim_deploy")
    print("  linux=<list>                      # linux: packaging steps, comma-separated from appimage, deb, rpm,")
    print("                                    #   arch, flatpak; all (default; missing tools skipped) or none")
    print("                                    #   (binary only). A named step whose tool is missing fails.")
    print("")
    print("Environment:")
    print("  CERT_REGEX=...                    # override cert regex for signer script")
    print("  CERT_PICK=newest|first            # override cert selection for signer script")
    print("  IOS_DEVELOPMENT_MOBILEPROVISION=...   # physical-device deploy provisioning profile")
    print("  IOS_DISTRIBUTION_MOBILEPROVISION=...  # distribution IPA provisioning profile")
    print("  IOS_WATCH_DEVELOPMENT_MOBILEPROVISION=...   # Apple Watch app profile for watchos_deploy")
    print("  GS26_WATCH_COMPANION_TIMEOUT=<seconds>      # with_ios watch deploys: wait for the companion install"
          " (default 300 simulator, 900 device)")
    print("  IOS_WATCH_DISTRIBUTION_MOBILEPROVISION=...  # profile for the embedded Apple Watch app (signed watchos)")
    print("  IOS_LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION=...   # optional Live Activity extension profile (dev builds)")
    print("  IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION=...  # optional Live Activity extension profile (store builds)")
    print("  MACOS_SIGNING_IDENTITY=...        # exact Developer ID identity (overrides CERT_REGEX/CERT_PICK)")
    print("  MACOS_ENTITLEMENTS=...            # entitlements for macOS codesign (default platform/macos/entitlements.plist)")
    print("  NOTARY_PROFILE=...                # optional if exactly one stored profile exists")
    print("  NOTARY_KEYCHAIN=...               # keychain holding NOTARY_PROFILE, if not in the search list")
    print("  NOTARY_APPLE_ID=...               # notarytool Apple ID")
    print("  NOTARY_TEAM_ID=...                # notarytool team ID")
    print("  NOTARY_PASSWORD=...               # notarytool app-specific password")
    print("  python3 build.py --prepare-browser-assets  # verify/fetch browser dependencies without compiling UI")
    print("  GS_WASM_BINDGEN_CLI_VERSION=...   # force wasm-bindgen-cli version")
    print("  GS26_WINDOWS_TARGET=...           # override windows Rust target")
    print("  GS26_MACOS_TARGET=...             # override macOS Rust target")
    print(f"  {linux_packages.ENV}=<list>        # same as linux=<list> (and --target ... --linux); the argument wins")
    print("  ANDROID_KEYSTORE_PATH=...         # defaults to ~/keys/groundstation-upload.jks")
    print("  ANDROID_KEY_ALIAS=...             # defaults to upload")
    print("  ANDROID_KEYSTORE_PASSWORD=...     # defaults from macOS Keychain service gs26-android-keystore-pass")
    print("  ANDROID_KEY_PASSWORD=...          # defaults from macOS Keychain service gs26-android-key-pass")
    print("  ANDROID_KEYSTORE_TYPE=...         # defaults to JKS")
    print("  ANDROID_MIN_SDK=...               # defaults to 24")
    print(f"  ANDROID_TARGET_SDK=...            # defaults to {ANDROID_MIN_TARGET_SDK}; lower values are refused")
    print("  ANDROID_COMPILE_SDK=...           # defaults to ANDROID_TARGET_SDK; below it is refused")
    print("")
    print("Development provisioning profile path:")
    print(f"  {DEVELOPMENT_MOBILEPROVISION_REL} or installed Xcode-managed profile")
    print(f"  {WATCH_DEVELOPMENT_MOBILEPROVISION_REL} (watch app) or installed Xcode-managed profile")
    sys.exit(exit_code)


def main() -> None:
    raw_args = [a.strip() for a in sys.argv[1:]]
    if "--prepare-browser-assets" in raw_args:
        from scripts.browser_assets import main as prepare_browser_assets
        raise SystemExit(prepare_browser_assets([arg for arg in raw_args if arg != "--prepare-browser-assets"]))
    from scripts.build_targets import handle_target_args
    if handle_target_args(raw_args, _resolve_frontend_dir(), build_frontend, package_ios_ipa_with_script, finalize_release):
        return
    if not raw_args:
        raw_args = ["candroid"]
    elif any(a in {"-h", "--help", "help"} for a in raw_args):
        print_usage(0)

    debug_mode = False
    max_size_mode = False
    use_existing = False
    no_sign_mode = False
    log_file_arg: Optional[str] = None
    android_package_type: Optional[str] = None
    screenshot_delay_arg: Optional[str] = None
    screenshot_out_arg: Optional[str] = None
    screenshot_name_arg: Optional[str] = None
    desktop_window_arg: Optional[str] = None
    ios_window_arg: Optional[str] = None
    android_window_arg: Optional[str] = None
    watch_arg: Optional[str] = None
    phone_arg: Optional[str] = None
    with_ios_mode = False
    serial_arg: Optional[str] = None
    linux_arg: Optional[str] = None
    frontend_only_platform: Optional[str] = None
    frontend_rust_target: Optional[str] = None
    action: Optional[str] = None

    frontend_platform_map = {
        "ios": ("ios", "aarch64-apple-ios"),
        "ios_sim": ("ios", "aarch64-apple-ios-sim"),
        "macos": ("macos", None),
        "windows": ("windows", None),
        "android": ("android", None),
        "candroid": ("android", None),
        "linux": ("linux", None),
        "web": ("web", None),
        "frontend_web": ("web", None),
    }
    actions = {
        "android_install",
        "android_screenshot",
        "publisher_screenshots",
        "ios_deploy",
        "ios_sim_deploy",
        "watchos_deploy",
        "watchos_sim_deploy",
        "wearos_deploy",
        "wearos_sim_deploy",
        "ios_sim_screenshot",
        "ios_sign",
        "ios_dist_sign",
        "macos_deploy",
        "macos_sign",
        "macos_notarize",
    }

    for raw_arg in raw_args:
        arg = raw_arg.lower()
        if arg == "debug":
            debug_mode = True
        elif arg == "max_size":
            max_size_mode = True
        elif arg == "existing":
            use_existing = True
        elif arg == "no_sign":
            no_sign_mode = True
        elif arg == "with_ios":
            with_ios_mode = True
        elif arg in {"apk", "aab"}:
            android_package_type = arg
        elif arg.startswith("log="):
            value = raw_arg.split("=", 1)[1].strip()
            if not value:
                print("Error: log= requires a filepath.", file=sys.stderr)
                print_usage()
            log_file_arg = value
        elif arg.startswith("screenshot_delay="):
            value = raw_arg.split("=", 1)[1].strip()
            if not value:
                print("Error: screenshot_delay= requires a number of seconds.", file=sys.stderr)
                print_usage()
            screenshot_delay_arg = value
        elif arg.startswith("screenshot_out="):
            value = raw_arg.split("=", 1)[1].strip()
            if not value:
                print("Error: screenshot_out= requires a directory path.", file=sys.stderr)
                print_usage()
            screenshot_out_arg = value
        elif arg.startswith("screenshot_name="):
            value = raw_arg.split("=", 1)[1].strip()
            if not value:
                print("Error: screenshot_name= requires a filename stem.", file=sys.stderr)
                print_usage()
            screenshot_name_arg = value
        elif arg.startswith("desktop_window="):
            value = raw_arg.split("=", 1)[1].strip()
            if not value:
                print("Error: desktop_window= requires WIDTHxHEIGHT.", file=sys.stderr)
                print_usage()
            desktop_window_arg = value
        elif arg.startswith("ios_window="):
            value = raw_arg.split("=", 1)[1].strip()
            if not value:
                print("Error: ios_window= requires WIDTHxHEIGHT.", file=sys.stderr)
                print_usage()
            ios_window_arg = value
        elif arg.startswith("android_window=") or arg.startswith("android_screen="):
            value = raw_arg.split("=", 1)[1].strip()
            if not value:
                print("Error: android_window= requires WIDTHxHEIGHT.", file=sys.stderr)
                print_usage()
            android_window_arg = value
        elif arg.startswith("linux="):
            linux_arg = raw_arg.split("=", 1)[1].strip()
        elif arg.startswith(("watch=", "phone=", "serial=")):
            key, value = raw_arg.split("=", 1)
            value = value.strip()
            if not value:
                print(f"Error: {key.lower()}= requires a value.", file=sys.stderr)
                print_usage()
            if key.lower() == "watch":
                watch_arg = value
            elif key.lower() == "phone":
                phone_arg = value
            else:
                serial_arg = value
        elif arg in actions:
            if action or frontend_only_platform:
                print("Error: Only one frontend action/build may be specified.", file=sys.stderr)
                print_usage()
            action = arg
        elif arg in frontend_platform_map:
            if action or frontend_only_platform:
                print("Error: Only one frontend action/build may be specified.", file=sys.stderr)
                print_usage()
            frontend_only_platform, frontend_rust_target = frontend_platform_map[arg]
        else:
            print(f"Error: Invalid argument '{arg}'.", file=sys.stderr)
            print_usage()

    linux_selection: Optional[linux_packages.LinuxPackaging] = None
    if linux_arg is not None and frontend_only_platform != "linux":
        print("Error: linux= applies only to the linux build (or --target linux/linux-arm64 --linux LIST).",
              file=sys.stderr)
        print_usage()
    if frontend_only_platform == "linux":
        try:
            linux_selection = linux_packages.resolve(linux_arg)
        except ValueError as error:
            print(f"Error: {error}", file=sys.stderr)
            print_usage()
        if use_existing and linux_selection.source != "default":
            # `existing` builds and packages nothing; it must not look like the
            # requested packages were produced from the existing build.
            print(f"Error: existing does not run Linux packaging; drop existing to build the packages chosen by "
                  f"{linux_selection.source}.", file=sys.stderr)
            print_usage()
    frontend_dir = _resolve_frontend_dir()
    repo_root = _workspace_root(frontend_dir)
    _configure_log_file(repo_root, log_file_arg)
    screenshot_delay = _parse_screenshot_delay(screenshot_delay_arg)
    screenshot_out_dir = _resolve_screenshot_output_dir(repo_root, screenshot_out_arg)
    desktop_window_size = _parse_size_arg(
        desktop_window_arg,
        default=(1440, 900),
        label="desktop_window",
    )
    ios_window_size = _parse_size_arg(
        ios_window_arg,
        default=(1290, 2796),
        label="ios_window",
    )
    android_window_size = _parse_size_arg(
        android_window_arg,
        default=(1080, 1920),
        label="android_window",
    )

    if with_ios_mode and action not in {"watchos_deploy", "watchos_sim_deploy"}:
        print("Error: with_ios applies only to watchos_deploy and watchos_sim_deploy.", file=sys.stderr)
        print_usage()

    if action in {"watchos_deploy", "watchos_sim_deploy", "wearos_deploy", "wearos_sim_deploy"}:
        from scripts.watch_deploy import WatchDeployError
        try:
            if action == "watchos_deploy":
                udids, watch_name, bundle_id = watchos_device_deploy(
                    frontend_dir, debug_mode=debug_mode, use_existing=use_existing, max_size=max_size_mode,
                    watch_wanted=watch_arg, phone_wanted=phone_arg, with_ios=with_ios_mode)
                watch_part = (f"watch app on {watch_name}" if watch_name else "watch app via the iPhone's Watch app")
                if with_ios_mode:
                    phones = ", ".join(udid or "default device" for udid in udids)
                    print(f"Apple Watch deploy complete: phone app on {phones}; {watch_part} ({bundle_id})")
                else:
                    print(f"Apple Watch deploy complete: {watch_part}; phone app not touched ({bundle_id}.watchkitapp)")
            elif action == "watchos_sim_deploy":
                phone_udid, watch_udid, bundle_id = watchos_simulator_deploy(
                    frontend_dir, debug_mode=debug_mode, use_existing=use_existing, max_size=max_size_mode,
                    with_ios=with_ios_mode)
                if with_ios_mode:
                    print(f"Apple Watch simulator deploy complete (iPhone {phone_udid}, watch {watch_udid}) for {bundle_id}")
                else:
                    print(f"Apple Watch simulator deploy complete: watch app on {watch_udid} "
                          f"(paired iPhone simulator {phone_udid} has no app) for {bundle_id}")
            else:
                serial, apk = wearos_device_deploy(
                    frontend_dir, simulator=action == "wearos_sim_deploy", debug_mode=debug_mode,
                    use_existing=use_existing, no_sign=no_sign_mode, serial_wanted=serial_arg)
                print(f"Wear OS deploy complete ({serial}) for {apk.name}")
        except WatchDeployError as exc:
            print(f"Error: {exc}", file=sys.stderr)
            sys.exit(1)
        return

    if action:
        if action == "ios_deploy":
            if not use_existing:
                build_frontend(
                    frontend_dir,
                    platform_name="ios",
                    rust_target="aarch64-apple-ios",
                    debug_mode=debug_mode,
                    max_size=max_size_mode,
                )
            udids, bundle_id = ios_device_deploy(frontend_dir, debug_mode=debug_mode)
            device_labels = ", ".join(udid or "default device" for udid in udids)
            print(f"iOS device install complete ({device_labels}) for {bundle_id}")
            return

        if action == "android_install":
            apk_path: Optional[Path] = None
            if not use_existing:
                build_frontend(
                    frontend_dir,
                    platform_name="android",
                    rust_target=None,
                    debug_mode=debug_mode,
                    max_size=max_size_mode,
                    android_package_type="apk",
                )
                apk_candidates = sorted(dist_dir(frontend_dir).glob("*.apk"))
                apk_path = apk_candidates[-1] if apk_candidates else None
            serial, installed_apk = install_android_apk(frontend_dir, apk_path=apk_path)
            print(f"Android install complete ({serial}) for {installed_apk.name}")
            return

        if action == "android_screenshot":
            apk_path: Optional[Path] = None
            if not use_existing:
                build_frontend(
                    frontend_dir,
                    platform_name="android",
                    rust_target=None,
                    debug_mode=debug_mode,
                    max_size=max_size_mode,
                    android_package_type="apk",
                )
                apk_candidates = sorted(dist_dir(frontend_dir).glob("*.apk"))
                apk_path = apk_candidates[-1] if apk_candidates else None
            serial, installed_apk = install_android_apk(frontend_dir, apk_path=apk_path)
            screenshot_path = capture_android_screenshot(
                frontend_dir,
                output_dir=screenshot_out_dir,
                delay_seconds=screenshot_delay,
                filename_stem=screenshot_name_arg,
            )
            print(f"Android screenshot complete ({serial}) for {installed_apk.name}: {screenshot_path}")
            return

        if action == "publisher_screenshots":
            results = capture_publisher_screenshots(
                frontend_dir,
                debug_mode=debug_mode,
                max_size_mode=max_size_mode,
                use_existing=use_existing,
                output_dir=screenshot_out_dir,
                delay_seconds=screenshot_delay,
                desktop_window_size=desktop_window_size,
                ios_window_size=ios_window_size,
                android_window_size=android_window_size,
            )
            print("Publisher screenshots complete:")
            for path in results:
                print(f"  {path}")
            return

        if action == "ios_sim_deploy":
            if not use_existing:
                build_frontend(
                    frontend_dir,
                    platform_name="ios",
                    rust_target=_ios_simulator_rust_target(),
                    debug_mode=debug_mode,
                    max_size=max_size_mode,
                )
            udid, bundle_id = ios_sim_deploy(frontend_dir, debug_mode=debug_mode)
            print(f"Simulator deploy complete ({udid}) for {bundle_id}")
            return

        if action == "ios_sim_screenshot":
            if not use_existing:
                build_frontend(
                    frontend_dir,
                    platform_name="ios",
                    rust_target=_ios_simulator_rust_target(),
                    debug_mode=debug_mode,
                    max_size=max_size_mode,
                )
            screenshot_path = capture_ios_sim_screenshot(
                frontend_dir,
                debug_mode=debug_mode,
                output_dir=screenshot_out_dir,
                delay_seconds=screenshot_delay,
                filename_stem=screenshot_name_arg,
            )
            print(f"iOS simulator screenshot complete: {screenshot_path}")
            return

        if action == "ios_sign":
            if not use_existing:
                build_frontend(
                    frontend_dir,
                    platform_name="ios",
                    rust_target="aarch64-apple-ios",
                    debug_mode=debug_mode,
                    max_size=max_size_mode,
                )
            ipa = package_ios_ipa_with_script(frontend_dir, sign_kind="development", debug_mode=debug_mode)
            print(f"Dev IPA created: {ipa}")
            return

        if action == "ios_dist_sign":
            if not use_existing:
                build_frontend(
                    frontend_dir,
                    platform_name="ios",
                    rust_target="aarch64-apple-ios",
                    debug_mode=debug_mode,
                    max_size=max_size_mode,
                )
            ipa = package_ios_ipa_with_script(frontend_dir, sign_kind="distribution", debug_mode=debug_mode)
            print(f"Distribution IPA created: {ipa}")
            return

        if action == "macos_deploy":
            if not use_existing:
                build_frontend(
                    frontend_dir,
                    platform_name="macos",
                    rust_target=None,
                    debug_mode=debug_mode,
                    max_size=max_size_mode,
                    macos_include_dmg=False,
                    sign_macos=not no_sign_mode,
                )
            deployed = macos_deploy(frontend_dir)
            print(f"Installed into /Applications: {deployed}")
            return

        if action == "macos_sign":
            if not use_existing:
                build_frontend(
                    frontend_dir,
                    platform_name="macos",
                    rust_target=None,
                    debug_mode=debug_mode,
                    max_size=max_size_mode,
                    sign_macos=not no_sign_mode,
                )
            if no_sign_mode:
                print("Skipped macOS signing.")
            else:
                sign_macos_app_and_dmg(frontend_dir)
            print("Signed macOS app and dmg")
            return

        if action == "macos_notarize":
            if not use_existing:
                build_frontend(
                    frontend_dir,
                    platform_name="macos",
                    rust_target=None,
                    debug_mode=debug_mode,
                    max_size=max_size_mode,
                )
            notarize_macos(frontend_dir)
            print("Notarized macOS artifact")
            return

        print("Error: unknown action", file=sys.stderr)
        sys.exit(1)

    if frontend_only_platform is None:
        if use_existing and android_package_type is None:
            frontend_only_platform, frontend_rust_target = _host_frontend_platform()
        else:
            frontend_only_platform, frontend_rust_target = frontend_platform_map["candroid"]

    if use_existing:
        print(f"Skipping {frontend_only_platform} frontend build (existing requested).")
        if frontend_only_platform == "ios":
            ipa = package_ios_ipa_with_script(frontend_dir, sign_kind="distribution", debug_mode=debug_mode)
            print(f"Distribution IPA created: {ipa}")
        return

    build_frontend(
        frontend_dir,
        platform_name=frontend_only_platform,
        rust_target=frontend_rust_target,
        debug_mode=debug_mode,
        max_size=max_size_mode,
        android_package_type=android_package_type,
        sign_macos=not no_sign_mode,
        linux_packaging=linux_selection,
    )

    if frontend_only_platform == "ios":
        ipa = package_ios_ipa_with_script(frontend_dir, sign_kind="distribution", debug_mode=debug_mode)
        print(f"Distribution IPA created: {ipa}")


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        print("\nFrontend build interrupted.", file=sys.stderr)
        sys.exit(INTERRUPTED_EXIT_CODE)
    except FileNotFoundError as e:
        _print_missing_tool("Frontend build", e, Path.cwd())
        sys.exit(127)
    except subprocess.CalledProcessError as e:
        _print_command_failure("Frontend build", e, Path.cwd())
        sys.exit(e.returncode)
