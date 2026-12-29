# Part of scripts/ci/frontend.py: The CI environment, downloads and the pinned build tools (bootstrap).
# Executed into that module's namespace in file-name order; names used here
# come from frontend.py and the earlier parts.


def ci_env():
    env = os.environ.copy()
    env.update(PYTHONUTF8="1", PYTHONIOENCODING="utf-8")
    overrides = [name for name in env
                 if name in {"CARGO_ENCODED_RUSTFLAGS", "CARGO_ENCODED_RUSTDOCFLAGS"}
                 or (name.startswith("CARGO_TARGET_") and name.endswith("_RUSTFLAGS"))]
    if overrides:
        raise RuntimeError(f"CI warning flags require a clean runner environment; remove {sorted(overrides)}")
    # Two by default (the GitLab Docker runners are shared); CI_CARGO_JOBS=cores
    # lets a dedicated hosted runner use every core it has.
    jobs = str(os.cpu_count() or 2) if env.get("CI_CARGO_JOBS") == "cores" else "2"
    env.update({"RUSTUP_TOOLCHAIN": RUST, "CARGO_BUILD_JOBS": jobs, "CARGO_INCREMENTAL": "0",
                "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_PROFILE_TEST_DEBUG": "0", "RUSTFLAGS": "-D warnings",
                "RUSTDOCFLAGS": "-D warnings", "CARGO_TERM_COLOR": "never", "NO_COLOR": "1"})
    # Never forward local deployment credentials into build-only jobs.
    for key in list(env):
        if key.startswith(("NOTARY_", "IOS_DISTRIBUTION_", "IOS_DEVELOPMENT_", "ANDROID_KEY", "ANDROID_UPLOAD_",
                           "SEDS_GS_CI_ANDROID_", "SEDS_GS_RELEASE_", "SEDS_GS_NOTARY_", "MACOS_SIGNING_",
                           "MACOS_DEVELOPER_ID_", "APPLE_NOTARY_", "APPLE_APP_SPECIFIC_", "IOS_APPSTORE_",
                           "IOS_WATCH_", "IOS_LIVE_ACTIVITY_", "PLAY_SERVICE_ACCOUNT_")) or key in {"APPLE_ID", "APPLE_TEAM_ID"}:
            env.pop(key)
    bins = [ROOT / ".ci-tools/dx/bin", ROOT / ".ci-tools/wasm-bindgen", ROOT / ".ci-tools/binaryen/bin", ROOT / ".ci-tools/linuxdeploy/bin", ROOT / ".ci-tools/node/node_modules/.bin"]
    env["PATH"] = os.pathsep.join(map(str, bins)) + os.pathsep + env.get("PATH", "")
    # build.py's repo-managed AAB -> universal APK stage consumes this value;
    # dx itself builds the AAB through Gradle and need not read this variable.
    env["BUNDLETOOL_JAR"] = str(ROOT / ".ci-tools/bundletool/bundletool.jar")
    return env


def wasm_bindgen_asset(host, version):
    try:
        return WASM_BINDGEN[version][host]
    except KeyError:
        raise RuntimeError(f"No pinned official wasm-bindgen {version} binary for {host}; update release checksums") from None


def download(url, archive, *, limit=64 * 1024 * 1024, seconds=120, attempts=3):
    """Bounded retries for transient transport failures; pins are checked by callers.

    A body cut short of its Content-Length (http.client.IncompleteRead) is a
    transient failure too, never a short file."""
    if archive.exists() or archive.is_symlink():
        raise RuntimeError("Refusing stale download path")
    for attempt in range(attempts):
        started = time.monotonic()
        try:
            with urllib.request.urlopen(url, timeout=120) as response, archive.open("xb") as out:
                total = 0
                headers = getattr(response, "headers", None)
                expected = headers.get("Content-Length") if headers is not None else None
                while chunk := response.read(1024 * 1024):
                    total += len(chunk)
                    if total > limit or time.monotonic() - started > seconds:
                        raise RuntimeError(f"Tool download exceeds its size bound or {seconds} seconds")
                    out.write(chunk)
                if expected is not None and expected.isdigit() and total != int(expected):
                    raise http.client.IncompleteRead(b"", int(expected) - total)
            return
        except (urllib.error.URLError, TimeoutError, ConnectionError, http.client.HTTPException) as error:
            archive.unlink(missing_ok=True)
            transient = not isinstance(error, urllib.error.HTTPError) or error.code in {408, 429, 500, 502, 503, 504}
            if isinstance(error, urllib.error.HTTPError):
                error.close()
            if not transient or attempt == attempts - 1:
                raise
            time.sleep(1 << attempt)


# dx (0.7.10 through 0.7.12; its bundler did not change) embeds the WebView2
# offline installer in the NSIS installer (its default install mode) and
# downloads it once, with no retry; a dropped
# connection failed hosted run 46037245689. dx skips the download when the
# file is already in its tools directory (~/.dx/tools, or DX_HOME/tools).
WEBVIEW2_OFFLINE_URL = "https://go.microsoft.com/fwlink/?linkid=2099617"
WEBVIEW2_OFFLINE_NAME = "MicrosoftEdgeWebView2RuntimeInstaller_x64.exe"


def dx_tools_dir():
    home = os.environ.get("DX_HOME")
    return (Path(home) if home else Path.home() / ".dx") / "tools"


def install_webview2_offline_installer(env):
    """Prefetch the installer with retries; Microsoft's signature must verify.

    The link always serves Microsoft's current build, so there is no fixed
    checksum to pin; the Authenticode signature stands in for one."""
    tools = dx_tools_dir()
    tools.mkdir(parents=True, exist_ok=True)
    destination = tools / WEBVIEW2_OFFLINE_NAME
    if destination.exists() or destination.is_symlink():
        raise RuntimeError(f"Refusing a WebView2 installer already at {destination}; use a fresh runner")
    with tempfile.TemporaryDirectory(prefix="webview2-", dir=tools) as temporary:
        staged = Path(temporary) / WEBVIEW2_OFFLINE_NAME
        download(WEBVIEW2_OFFLINE_URL, staged, limit=512 * 1024 * 1024, seconds=900, attempts=5)
        script = ("$s = Get-AuthenticodeSignature -LiteralPath $env:WEBVIEW2_INSTALLER; "
                  "if ($s.Status -ne 'Valid' -or $s.SignerCertificate.Subject -notmatch "
                  "'^CN=Microsoft Corporation, ') { Write-Output \"$($s.Status) $($s.SignerCertificate.Subject)\"; exit 1 }; "
                  "Write-Output $s.SignerCertificate.Subject")
        result = subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-Command", script],
                                env={**env, "WEBVIEW2_INSTALLER": str(staged)},
                                capture_output=True, text=True, timeout=300)
        if result.returncode != 0:
            raise RuntimeError("WebView2 offline installer is not validly signed by Microsoft: "
                               + (result.stdout + result.stderr).strip()[:500])
        size = staged.stat().st_size
        staged.rename(destination)
    (ROOT / "ci-results/webview2-offline-installer.json").write_text(json.dumps({
        "url": WEBVIEW2_OFFLINE_URL, "path": str(destination), "bytes": size,
        "sha256": file_sha256(destination), "signer": result.stdout.strip(),
    }, indent=2) + "\n")


def install_wasm_bindgen(host, version, env):
    suffix, expected = wasm_bindgen_asset(host, version)
    stem = f"wasm-bindgen-{version}-{suffix}"
    url = f"https://github.com/wasm-bindgen/wasm-bindgen/releases/download/{version}/{stem}.tar.gz"
    tools = ROOT / ".ci-tools"
    tools.mkdir(exist_ok=True)
    if tools.is_symlink():
        raise RuntimeError("Refusing linked CI tools directory")
    dest = tools / "wasm-bindgen"
    if dest.exists() or dest.is_symlink():
        raise RuntimeError("Refusing stale wasm-bindgen tool directory; use a fresh CI checkout")
    executable = "wasm-bindgen.exe" if host[0] == "Windows" else "wasm-bindgen"
    with tempfile.TemporaryDirectory(prefix="wasm-bindgen-", dir=tools) as temporary:
        stage = Path(temporary)
        archive = stage / "download.tar.gz"
        download(url, archive)
        actual = file_sha256(archive)
        if actual != expected:
            raise RuntimeError("wasm-bindgen archive checksum mismatch")
        selected = None
        with tarfile.open(archive) as bundle:
            total = 0
            for count, member in enumerate(bundle, 1):
                pieces = member.name.rstrip("/").split("/")
                if (count > 128 or not pieces or pieces[0] != stem
                        or any(p in {"", ".", ".."} for p in pieces)
                        or "\\" in member.name or ":" in member.name
                        or PurePosixPath(member.name).is_absolute()
                        or not (member.isdir() or member.isfile())):
                    raise RuntimeError("Unsafe wasm-bindgen archive member")
                total += member.size
                if member.size < 0 or total > 256 * 1024 * 1024:
                    raise RuntimeError("wasm-bindgen archive exceeds 256 MiB")
                if pieces == [stem, executable]:
                    if selected is not None or not member.isfile():
                        raise RuntimeError("Duplicate or invalid wasm-bindgen executable")
                    selected = member
            if selected is None:
                raise RuntimeError("Missing wasm-bindgen executable")
            # No archive path is used as an output path; only this verified file
            # is created in our private staging directory. Never extract links.
            binary = stage / executable
            with bundle.extractfile(selected) as source, binary.open("xb") as out:
                shutil.copyfileobj(source, out)
            binary.chmod(0o755)
        checked([str(binary), "--version"], env, "wasm-bindgen-version")
        reported = (ROOT / "ci-results/wasm-bindgen-version.log").read_text().strip()
        if reported != f"wasm-bindgen {version}":
            raise RuntimeError(f"wasm-bindgen version mismatch: {reported!r}")
        receipt = {"version": version, "host": host, "url": url,
                   "archive_sha256": actual, "binary_sha256": file_sha256(binary),
                   "archive_bytes": archive.stat().st_size, "reported": reported}
        archive.unlink()
        stage.rename(dest)
    (ROOT / "ci-results/wasm-bindgen-release.json").write_text(json.dumps(receipt, indent=2) + "\n")


def install_binaryen(host):
    suffix, expected = BINARYEN[host]
    tools = ROOT / ".ci-tools"
    tools.mkdir(exist_ok=True)
    archive = tools / "binaryen.tar.gz"
    url = f"https://github.com/WebAssembly/binaryen/releases/download/version_133/binaryen-version_133-{suffix}.tar.gz"
    # Official version133 Linux/Windows archives are 105-112 MB compressed.
    # Keep other tools' 64-MiB default; this bound still rejects oversized data.
    download(url, archive, limit=128 * 1024 * 1024)
    if file_sha256(archive) != expected:
        raise RuntimeError("Binaryen archive checksum mismatch")
    dest = tools / "binaryen"
    dest.mkdir(exist_ok=False)
    with tarfile.open(archive) as bundle:
        # Pinned upstream archive, still reject traversal/special/link entries.
        for member in bundle.getmembers():
            pieces = Path(member.name).parts
            if not pieces or Path(member.name).is_absolute() or ".." in pieces:
                raise RuntimeError("Unsafe Binaryen archive path")
            if not (member.isdir() or member.isfile()):
                raise RuntimeError("Unsafe Binaryen archive member")
            relative = Path(*pieces[1:])
            if not relative.parts:
                continue
            path = dest / relative
            if member.isdir():
                path.mkdir(parents=True, exist_ok=True)
            else:
                path.parent.mkdir(parents=True, exist_ok=True)
                with bundle.extractfile(member) as inp, path.open("wb") as out:
                    shutil.copyfileobj(inp, out)
                path.chmod(member.mode & 0o777)
    archive.unlink()


def install_linuxdeploy(host):
    name, expected = LINUXDEPLOY[host[1]]
    tools = ROOT / ".ci-tools"
    destination = tools / "linuxdeploy"
    if destination.exists() or destination.is_symlink():
        raise RuntimeError("Refusing stale linuxdeploy directory")
    with tempfile.TemporaryDirectory(prefix="linuxdeploy-", dir=tools) as temporary:
        binary = Path(temporary) / "linuxdeploy"
        url = f"https://github.com/linuxdeploy/linuxdeploy/releases/download/{LINUXDEPLOY_TAG}/{name}"
        download(url, binary)
        if file_sha256(binary) != expected:
            raise RuntimeError("linuxdeploy checksum mismatch")
        binary.chmod(0o755)
        (destination / "bin").mkdir(parents=True)
        binary.rename(destination / "bin/linuxdeploy")
    (ROOT / "ci-results/linuxdeploy-release.json").write_text(json.dumps({
        "url": url, "host": host, "binary_sha256": expected,
        "upstream_release_id": LINUXDEPLOY_RELEASE_ID, "tag": LINUXDEPLOY_TAG,
    }, indent=2) + "\n")


def install_bundletool(env):
    tools = ROOT / ".ci-tools"
    tools.mkdir(exist_ok=True)
    if tools.is_symlink():
        raise RuntimeError("Refusing linked CI tools directory")
    destination = tools / "bundletool"
    if destination.exists() or destination.is_symlink():
        raise RuntimeError("Refusing stale bundletool directory; use a fresh CI checkout")
    if not shutil.which("java", path=env["PATH"]):
        raise RuntimeError("Missing Android prerequisite: Java 17; see CI-RUNNERS.md")
    with tempfile.TemporaryDirectory(prefix="bundletool-", dir=tools) as temporary:
        stage = Path(temporary)
        jar = stage / "bundletool.jar"
        download(BUNDLETOOL["url"], jar)
        if jar.stat().st_size != BUNDLETOOL["bytes"] or file_sha256(jar) != BUNDLETOOL["sha256"]:
            raise RuntimeError("bundletool release size/checksum mismatch")
        checked(["java", "-jar", str(jar), "version"], env, "bundletool-version")
        reported = (ROOT / "ci-results/bundletool-version.log").read_text().strip()
        if reported != BUNDLETOOL["version"]:
            raise RuntimeError(f"bundletool version mismatch: {reported!r}")
        stage.rename(destination)
    (ROOT / "ci-results/bundletool-release.json").write_text(json.dumps({
        **BUNDLETOOL, "reported": reported, "upstream_release_id": 270526371,
        "upstream_asset_id": 329035725,
    }, indent=2) + "\n")


def verify_bundletool(env):
    jar = ROOT / ".ci-tools/bundletool/bundletool.jar"
    if (env.get("BUNDLETOOL_JAR") != str(jar) or not jar.is_file()
            or jar.is_symlink() or jar.parent.is_symlink() or jar.parent.parent.is_symlink()
            or jar.stat().st_size != BUNDLETOOL["bytes"] or file_sha256(jar) != BUNDLETOOL["sha256"]):
        raise RuntimeError("Missing or changed prepared bundletool release")


def resolved_tool_versions():
    """Match host CLI ABIs to the repository's actual resolved application crates.
    `dioxus` is the resolved library version; the dx CLI follows DIOXUS_CLI_VERSION."""
    lock = ROOT / "Cargo.lock"
    packages = tomllib.loads(lock.read_text(encoding="utf-8"))["package"]
    versions = {}
    for name in ["dioxus", "wasm-bindgen"]:
        found = {row["version"] for row in packages if row["name"] == name}
        if len(found) != 1 or not re.fullmatch(r"\d+\.\d+\.\d+", next(iter(found), "")):
            raise RuntimeError(f"Expected one resolved {name} version, found {sorted(found)}")
        versions[name] = found.pop()
    return versions


def check_dioxus_cli_pin(library_version, cli_version=None):
    """dx must stay on the dioxus library's major.minor line and not behind it;
    it may be patches ahead (CLI-only releases). build.py tolerates exactly that
    skew in dx's "versions are incompatible" check."""
    cli_version = cli_version or DIOXUS_CLI_VERSION
    cli, lib = (tuple(int(part) for part in v.split(".")) for v in (cli_version, library_version))
    if cli[:2] != lib[:2] or cli[2] < lib[2]:
        raise RuntimeError(f"DIOXUS_CLI_VERSION {cli_version} does not match the locked dioxus {library_version}: "
                           "the CLI must share its major.minor and be the same patch or newer")


def install_dioxus_cli(host, version, env):
    """dx into .ci-tools/dx. Compiling it takes 20-35 minutes, so build-only CI
    restores a previous copy from the Actions cache; it is used only if it
    reports exactly the pinned CLI version (DIOXUS_CLI_VERSION), otherwise it
    is rebuilt. Platform CI saves it; release.yml only restores it."""
    root = ROOT / ".ci-tools/dx"
    if (ROOT / ".ci-tools").is_symlink() or root.is_symlink():
        raise RuntimeError("Refusing linked CI tools directory")
    dx = root / "bin" / ("dx.exe" if host[0] == "Windows" else "dx")
    reported = ""
    if dx.is_file():
        result = subprocess.run([str(dx), "--version"], capture_output=True, text=True, env=env)
        reported = result.stdout.strip() if result.returncode == 0 else ""
    reused = re.fullmatch(rf"dioxus {re.escape(version)}(\s.*)?", reported) is not None
    if not reused:
        if root.exists():
            shutil.rmtree(root)
        # Exact CLI version; it resolves its own dependencies afresh, matching
        # the app bootstrap policy for published CLI locks with yanked crates.
        # Explicit selection avoids Cargo's implicit-toolchain warning.
        checked(["cargo", "+" + RUST, "install", "dioxus-cli", "--version", "=" + version, "--root", str(root)],
                env, "dioxus-cli")
    receipt = {"version": version, "reused_from_cache": reused, "reported": reported or None,
               "binary_sha256": file_sha256(dx) if dx.is_file() else None}
    (ROOT / "ci-results/dioxus-cli.json").write_text(json.dumps(receipt, indent=2) + "\n")
    github_file("GITHUB_OUTPUT", {"dx-built": "false" if reused else "true", "dx-version": f"{RUST}-{version}"})


def bootstrap(name):
    host = validate_host(name)
    env = ci_env()
    if is_wear(name):
        # Gradle wrapper (pinned in watch/wear/gradle/wrapper) plus the runner's
        # JDK and Android SDK; no Rust or web tooling is involved.
        if not shutil.which("java", path=env["PATH"]):
            raise RuntimeError("Missing Wear OS prerequisite: Java 17 or 21; see CI-RUNNERS.md")
        if not (env.get("ANDROID_HOME") or env.get("ANDROID_SDK_ROOT")):
            raise RuntimeError("Missing Wear OS prerequisite: Android SDK (ANDROID_HOME); see CI-RUNNERS.md")
        (ROOT / "ci-results").mkdir(exist_ok=True)
        (ROOT / ".ci-tools").mkdir(exist_ok=True)
        return
    if name.startswith("watchos") and not shutil.which("xcodegen", path=env["PATH"]):
        raise RuntimeError("Missing watchOS prerequisite: xcodegen (brew install xcodegen); see CI-RUNNERS.md")
    for tool in ["rustup", "cargo", "npm", "node"]:
        if not shutil.which(tool):
            raise RuntimeError(f"Missing runner prerequisite: {tool}; see CI-RUNNERS.md")
    checked(["rustup", "toolchain", "install", RUST, "--profile", "minimal", "--component", "clippy"], env, "rust-toolchain")
    # The committed Cargo.lock is the only source of crate versions: every job
    # of a run builds the same lock, and host CLI versions follow its crate
    # ABIs. Never resolve a fresh lock here: one job that resolved minutes after
    # wasm-bindgen 0.2.131 was published (hosted run 51666504836) wanted a CLI
    # with no reviewed pins while the jobs before it used 0.2.130.
    if not (ROOT / "Cargo.lock").is_file():
        raise RuntimeError("Missing committed Cargo.lock; CI builds only the locked dependency versions")
    # GitLab's Docker jobs run as root, and pip warns about that on every install.
    checked([sys.executable, "-m", "pip", "install", "--root-user-action=ignore", "--disable-pip-version-check",
             "Pillow==13.0.0"], env, "pillow")
    versions = resolved_tool_versions()
    check_dioxus_cli_pin(versions["dioxus"])
    # Resolve/download the exact application lock before dx's timer-based
    # metadata spinner; subsequent application Cargo work is offline/locked.
    fetch_application(env)
    wasm_bindgen_asset(host, versions["wasm-bindgen"])
    receipt = ROOT / "ci-results/resolved-tools.json"
    receipt.parent.mkdir(exist_ok=True)
    receipt.write_text(json.dumps({"versions": versions,
                                  "lock_sha256": file_sha256(ROOT / "Cargo.lock")}, indent=2) + "\n")
    install_dioxus_cli(host, DIOXUS_CLI_VERSION, env)
    install_wasm_bindgen(host, versions["wasm-bindgen"], env)
    npm = shutil.which("npm")
    checked([npm, "install", "--prefix", str(ROOT / ".ci-tools/node"), "esbuild@0.28.2"], env, "esbuild")
    install_binaryen(host)
    if name.startswith("android"):
        install_bundletool(env)
    if name == "windows":
        install_webview2_offline_installer(env)
    if name in {"linux", "linux-arm64"}:
        for tool in ["makepkg", "bsdtar", "pacman", "fakeroot", "flatpak", "rpmbuild", "desktop-file-validate", "appstreamcli", "gpg"]:
            if not shutil.which(tool, path=env["PATH"]):
                raise RuntimeError(f"Missing Linux packaging prerequisite: {tool}; see CI-RUNNERS.md")
        install_linuxdeploy(host)
    checked(["wasm-opt", "--version"], env, "binaryen")
    # Needed by both the actual web target and common browser/tool bootstrap.
    checked(["rustup", "target", "add", "wasm32-unknown-unknown"], env, "wasm-target")
