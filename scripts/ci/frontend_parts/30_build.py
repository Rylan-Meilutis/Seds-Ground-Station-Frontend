# Part of scripts/ci/frontend.py: Development signing, Android page alignment and the build-only CI run.
# Executed into that module's namespace in file-name order; names used here
# come from frontend.py and the earlier parts.


def prepare_android_development_signing(env):
    """Create a fresh job-local key. It is not a distribution identity or an update key."""
    directory = ROOT / ".ci-tools/android-development-signing"
    directory.mkdir(mode=0o700)
    key = directory / "development.p12"
    env["SEDS_GS_CI_ANDROID_KEYSTORE"] = str(key)
    password_file = directory / "password.txt"
    descriptor = os.open(password_file, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(descriptor, "w") as stream:
        stream.write(secrets.token_urlsafe(24) + "\n")
    env["SEDS_GS_CI_ANDROID_KEYSTORE_PASSWORD_FILE"] = str(password_file)
    checked(["keytool", "-genkeypair", "-noprompt", "-storetype", "PKCS12",
             "-keystore", str(key), "-alias", "androiddebugkey", "-keyalg", "RSA",
             "-keysize", "2048", "-validity", "3650",
             "-dname", "CN=Android Debug,O=Android,C=US",
             "-storepass:file", str(password_file),
             "-keypass:file", str(password_file)],
            env, "android-development-key")
    if not key.is_file() or key.is_symlink():
        raise RuntimeError("Development key generation produced no regular keystore")
    key.chmod(0o600)
    (ROOT / "ci-results/android-development-signing.json").write_text(json.dumps({
        "mode": "ephemeral-ci-development-only", "production_credentials_used": False,
        "alias": "androiddebugkey", "keystore_uploaded": False, "password_file_uploaded": False,
        "distribution_or_update_identity": False}, indent=2) + "\n")


def android_page_alignment(packages, *, require_native, release=False):
    """Google Play: 16 KB page support for every 64-bit native library
    (scripts/check_android_alignment.py). `release` also requires stripped
    libraries and, in an AAB, their native debug symbols. Fails the step on
    any problem."""
    import importlib.util
    spec = importlib.util.spec_from_file_location("check_android_alignment",
                                                  Path(__file__).resolve().parents[1] / "check_android_alignment.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    packages = [Path(p) for p in packages]
    if not packages:
        raise RuntimeError("No Android package to check for 16 KB page alignment")
    argv = (["--require-native"] if require_native else []) + (["--release"] if release else []) + [str(p) for p in packages]
    if module.main(argv):
        raise RuntimeError("Android package failed the Google Play native-code checks (16 KB page alignment"
                           + (", stripped libraries, native debug symbols" if release else "") + "): "
                           + ", ".join(p.name for p in packages))


def run(name, profile):
    validate_host(name)
    env = ci_env()
    env["CARGO_NET_OFFLINE"] = "true"
    if name.startswith("android"):
        verify_bundletool(env)
    for tool in [] if is_wear(name) else ["dx", "wasm-bindgen", "wasm-opt", "esbuild"]:
        if not shutil.which(tool, path=env["PATH"]):
            raise RuntimeError(f"Missing prepared tool: {tool}")
    if (ROOT / "artifacts" / name).exists():
        raise RuntimeError("Refusing stale platform artifact directory; use a fresh CI checkout")
    if android_signed(name):
        prepare_android_development_signing(env)
    build = checked
    if android_signed(name):
        # Gradle downloads: dependency retry, and the cached home (platforms.yml).
        env["GRADLE_USER_HOME"] = str(ROOT / ".gradle-user-home")
        build = checked_gradle_build
    build(build_command(name, profile), env, "build-" + name + "-" + profile, dioxus_progress=True,
          android_upstream_r8=name.startswith("android") and profile == "release")
    output = ROOT / "artifacts" / name
    files = sorted(p for p in output.rglob("*") if p.is_file())
    if not files:
        raise RuntimeError("Build produced no staged artifacts; not a successful platform build")
    if android_signed(name):
        # Wear OS is Kotlin only; the phone app must carry its Rust library.
        # Debug builds keep their symbols on purpose (the template's keepDebugSymbols).
        android_page_alignment([p for p in files if p.suffix in {".apk", ".aab"}], require_native=not is_wear(name),
                               release=name.startswith("android") and profile == "release")
        (output / "CI-DEVELOPMENT-SIGNED-NOT-FOR-DISTRIBUTION.txt").write_text(
            "APK signed with a fresh CI-only development certificate.\n"
            "Not a production release or an identity for updating installed releases.\n"
            "The private keystore is not included in this artifact.\n")
        files = sorted(p for p in output.rglob("*") if p.is_file())
    manifest = {str(p.relative_to(ROOT)): {"bytes": p.stat().st_size,
                "sha256": file_sha256(p)} for p in files}
    (ROOT / "ci-results/artifacts.json").write_text(json.dumps(manifest, indent=2) + "\n")
