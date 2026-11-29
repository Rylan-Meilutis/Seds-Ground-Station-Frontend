# Part of scripts/ci/frontend.py: Tag-triggered releases: signing material, release builds, verification, staging and the protected-ref guard.
# Executed into that module's namespace in file-name order; names used here
# come from frontend.py and the earlier parts.


# ---------------------------------------------------------------------------
# Tag-triggered releases (.github/workflows/release.yml only).
#
# Same bootstrap and build.py code paths as build-only CI, but `--final` for
# Android/macOS: build.py signs with the production identity exactly as it does
# locally (_configure_android_signing / _finalize_android_release, and
# sign_macos_app_and_dmg / notarize_macos). The signing material comes from
# GitHub secrets, is written only under $RUNNER_TEMP, and is deleted by
# `release-cleanup` in an always() step. Nothing here falls back to a
# development key or an unsigned artifact.

RELEASE_TARGETS = ("linux", "linux-arm64", "windows", "android", "android-armv7", "macos", "macos-intel")
SIGNED_RELEASE_TARGETS = {"android": "android", "android-armv7": "android", "macos": "macos", "macos-intel": "macos"}
# Signing kind per store build target (release_env); not GitHub Release assets.
STORE_SIGNING = {"ios": "ios", "android": "android"}
RELEASE_TAG = re.compile(r"^v(\d+\.\d+\.\d+)b(\d+)$")
# Published names match the earlier GitHub releases (GitHub turns spaces in
# uploaded file names into dots), so existing links keep the same shape.
RELEASE_ASSETS = {
    "windows": {"UBSEDS GroundStation Installer.exe": "UBSEDS.GroundStation.Installer.exe"},
    "linux": {
        "UBSEDS GS_x86_64.AppImage": "UBSEDS.GS_x86_64.AppImage",
        "UBSEDS GS_x86_64.flatpak": "UBSEDS.GS_x86_64.flatpak",
        "UBSEDS GS_x86_64.pkg.tar.gz": "UBSEDS.GS_x86_64.pkg.tar.gz",
        "UBSEDS GS_amd64.deb": "UBSEDS.GS_amd64.deb",
        "UBSEDS GS_x86_64.rpm": "UBSEDS.GS_x86_64.rpm",
    },
    "linux-arm64": {
        "UBSEDS GS_aarch64.AppImage": "UBSEDS.GS_aarch64.AppImage",
        "UBSEDS GS_aarch64.flatpak": "UBSEDS.GS_aarch64.flatpak",
        "UBSEDS GS_aarch64.pkg.tar.gz": "UBSEDS.GS_aarch64.pkg.tar.gz",
        "UBSEDS GS_arm64.deb": "UBSEDS.GS_arm64.deb",
        "UBSEDS GS_aarch64.rpm": "UBSEDS.GS_aarch64.rpm",
    },
    "android": {"SEDS GS.apk": "SEDS.GS.apk"},
    "android-armv7": {"SEDS GS.apk": "SEDS.GS_armv7.apk"},
    "macos": {"UBSEDS GS.dmg": "UBSEDS.GS.dmg"},
    "macos-intel": {"UBSEDS GS.dmg": "UBSEDS.GS_x86_64.dmg"},
}
SIGNING_MATERIAL_SUFFIXES = (".jks", ".keystore", ".p12", ".pfx", ".p8", ".pem", ".key",
                             ".keychain", ".keychain-db", ".mobileprovision", ".provisionprofile")
# Signing variables release_env() passes into build.py, per signed platform.
RELEASE_SIGNING_ENV = {
    "android": ("ANDROID_KEYSTORE_PATH", "ANDROID_KEYSTORE_PASSWORD", "ANDROID_KEY_PASSWORD",
                "ANDROID_KEY_ALIAS", "ANDROID_KEYSTORE_TYPE"),
    "macos": ("MACOS_SIGNING_IDENTITY", "NOTARY_PROFILE", "NOTARY_KEYCHAIN"),
    "ios": ("IOS_DISTRIBUTION_MOBILEPROVISION", "IOS_WATCH_DISTRIBUTION_MOBILEPROVISION",
            "IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION", "IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION"),
}
ANDROID_RELEASE_SECRETS = ("ANDROID_UPLOAD_KEYSTORE_B64", "ANDROID_KEYSTORE_PASSWORD")
MACOS_CERT_SECRETS = ("MACOS_DEVELOPER_ID_P12_B64", "MACOS_DEVELOPER_ID_P12_PASSWORD")
NOTARY_API_SECRETS = ("APPLE_NOTARY_KEY_P8_B64", "APPLE_NOTARY_KEY_ID", "APPLE_NOTARY_ISSUER_ID")
NOTARY_APPLE_ID_SECRETS = ("APPLE_ID", "APPLE_APP_SPECIFIC_PASSWORD", "APPLE_TEAM_ID")
NOTARY_PROFILE_NAME = "seds-gs-release"
KEYCHAIN_NAME = "release.keychain-db"
# The release workflow refuses a tag whose commit is not on one of these
# branches (after fetching them), and any run whose ref GitHub does not report
# as protected (rulesets in docs/releasing.md).
RELEASE_BRANCHES = ("main", "dev")
# Store uploads. They go ONLY to TestFlight (an App Store Connect build, never
# submitted for App Store review; optionally added to named beta groups, which
# for external groups means a *beta* app review) and to a Play testing track:
# internal, alpha (closed) or beta (open). Nothing here can create a public App
# Store or Play production release.
IOS_BUNDLE_ID = "com.UBSEDS.GS26"
PLAY_TRACK = "internal"                       # default testing track
PLAY_TRACKS = ("internal", "alpha", "beta")   # promotion order; never "production"
PLAY_NOTES_LIMIT = 500
PLAY_API = "https://androidpublisher.googleapis.com/androidpublisher/v3/applications"
PLAY_UPLOAD_API = "https://androidpublisher.googleapis.com/upload/androidpublisher/v3/applications"
PLAY_SCOPE = "https://www.googleapis.com/auth/androidpublisher"
GOOGLE_TOKEN_URI = "https://oauth2.googleapis.com/token"
IOS_STORE_SECRETS = ("IOS_DISTRIBUTION_P12_B64", "IOS_DISTRIBUTION_P12_PASSWORD", "IOS_APPSTORE_PROFILE_B64")
# Optional: App Store profiles for the Apple Watch app embedded in the IPA and
# for its widget extension (the same IDs as build_targets / watch_deploy).
# Without the watch profile the IPA ships the iPhone app only; without the
# widget profile the watch app ships without its push-to-talk complication.
IOS_WATCH_BUNDLE_ID = IOS_BUNDLE_ID + ".watchkitapp"
IOS_WATCH_WIDGETS_BUNDLE_ID = IOS_WATCH_BUNDLE_ID + ".widgets"
IOS_WATCH_PROFILE_SECRET = "IOS_WATCH_DISTRIBUTION_MOBILEPROVISION_B64"
IOS_WATCH_WIDGETS_PROFILE_SECRET = "IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION_B64"
IOS_WATCH_PROFILE_ENV = "IOS_WATCH_DISTRIBUTION_MOBILEPROVISION"
IOS_WATCH_WIDGETS_PROFILE_ENV = "IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION"
WATCH_APP_NAME = "GS26Watch.app"
WATCH_WIDGET_APPEX = "GS26WatchWidgets.appex"
# Optional: App Store profile for the Live Activity widget extension
# (docs/live-activity.md; the same ids as build_targets). Without it the IPA
# ships without the lock-screen Live Activity.
IOS_LIVE_ACTIVITY_BUNDLE_ID = IOS_BUNDLE_ID + ".liveactivity"
IOS_LIVE_ACTIVITY_PROFILE_SECRET = "IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION_B64"
IOS_LIVE_ACTIVITY_PROFILE_ENV = "IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION"
LIVE_ACTIVITY_APPEX = "GS26LiveActivity.appex"
LIVE_ACTIVITY_FRAMEWORK = "GS26LiveActivityKit.framework"
PLAY_STORE_SECRETS = ("PLAY_SERVICE_ACCOUNT_JSON_B64",)
# store -> (build target, secrets whose presence enables the store, every secret it then needs)
STORES = {
    "testflight": ("ios", IOS_STORE_SECRETS, IOS_STORE_SECRETS + NOTARY_API_SECRETS),
    "play": ("android", PLAY_STORE_SECRETS, PLAY_STORE_SECRETS + ANDROID_RELEASE_SECRETS),
    # promote.yml: no build, so no signing material beyond the store API keys.
    "testflight-promote": ("ios", NOTARY_API_SECRETS, NOTARY_API_SECRETS),
    "play-promote": ("android", PLAY_STORE_SECRETS, PLAY_STORE_SECRETS),
}
STORE_OUTPUTS = {"ios": Path("dist/ipas/UBSEDS GS.ipa"), "android": Path("dist/SEDS GS.aab")}
# The TestFlight build keeps the debug symbols its crash reports need: line
# tables, packed by rustc into a dSYM (dsymutil). `dx bundle --release` builds
# with its own profile `ios-release` (inherits `release`) into
# target/aarch64-apple-ios/ios-release and forces `strip=false` on it, so the
# shipped executable keeps its symbol table; both profile names are set.
IOS_STORE_SYMBOLS_ENV = {f"CARGO_PROFILE_{profile}_{key}": value
                         for profile in ("RELEASE", "IOS_RELEASE")
                         for key, value in (("DEBUG", "line-tables-only"), ("SPLIT_DEBUGINFO", "packed"))}
IOS_STORE_RUST_OUTPUT = Path("target/aarch64-apple-ios")
IOS_STORE_SYMBOLS = Path("dist/symbols")
# The Wear OS app (watch/wear) is part of the Play release: the store build
# also builds its bundle, signed by Gradle with the same job-local upload key;
# the store verify checks it; the store upload sends it to a Wear OS
# form-factor track of the same Play listing, named by the PLAY_WEAR_TRACK
# repository variable (unset: skipped with a warning). docs/releasing.md.
WEAR_STORE_OUTPUT = Path("dist/GS26-WearOS.aab")   # build_targets.WEAR_AAB_NAME
# Wear versionCode = this + the phone's versionCode (build_targets.wear_version):
# unique across the listing and still increasing with every release.
WEAR_VERSION_CODE_OFFSET = 1_000_000_000
WEAR_FEATURE = "android.hardware.type.watch"
# Play Developer API form-factor track ids are "<prefix>:<track name>", prefix
# "wear" for Wear OS (https://developers.google.com/android-publisher/tracks).
# The app's Wear OS tracks, as the API lists them: wear:internal (internal
# testing), wear:beta (open testing), wear:production; closed testing tracks
# keep their custom names. (The page's example "wear:qa" does not exist.)
PLAY_WEAR_PREFIX = "wear:"
PLAY_WEAR_INTERNAL = "wear:internal"
PLAY_WEAR_TRACK_NAME = re.compile(r"[^\x00-\x1f\x7f/]{1,100}")
PLAY_WEAR_HELP = ("Enable Wear OS for this app in Play Console: Test and release > Advanced settings > Form factors > "
                  "Add form factor > Wear OS (add the Wear OS screenshots, opt in and accept the Wear OS review "
                  "policy). Then set the PLAY_WEAR_TRACK repository variable to an existing Wear OS track: "
                  f"{PLAY_WEAR_INTERNAL} (internal testing), wear:beta (open testing) or wear:<closed track name>. "
                  "See docs/releasing.md.")


def repository_version():
    """(Cargo.toml's version, Dioxus.toml's build) of the checkout."""
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    build = str(tomllib.loads((ROOT / "Dioxus.toml").read_text(encoding="utf-8"))["application"]["build"])
    return version, build


def release_version(tag):
    """The tag must name exactly Cargo.toml's version and Dioxus.toml's build."""
    match = RELEASE_TAG.fullmatch(tag or "")
    if not match:
        raise RuntimeError(f"Release tag must look like v<major>.<minor>.<patch>b<build> (e.g. v0.3.1b36), got {tag!r}")
    version, build = repository_version()
    if (match.group(1), match.group(2)) != (version, build):
        raise RuntimeError(f"Tag {tag} does not match Cargo.toml version {version} and Dioxus.toml build {build}; "
                           f"expected v{version}b{build}")
    major, minor, patch = map(int, version.split("."))
    code = major * 10_000_000 + minor * 100_000 + patch * 1_000 + int(build)
    return {"tag": tag, "version": version, "build": build, "name": f"Version {version} Build {build}",
            "version_code": code, "wear_version_code": WEAR_VERSION_CODE_OFFSET + code}


def release_command(name):
    if name not in RELEASE_TARGETS:
        raise ValueError(f"{name} is not a release target")
    signing = ["--final"] if name in SIGNED_RELEASE_TARGETS else ["--no-sign"]
    return [sys.executable, "build.py", "--target", name, "--release", *signing]


def release_signing_dir(create=False):
    """Job-local signing directory under $RUNNER_TEMP, never inside the checkout."""
    temp = os.environ.get("RUNNER_TEMP", "").strip()
    if not temp:
        raise RuntimeError("Release signing needs RUNNER_TEMP (the GitHub Actions job temp directory)")
    directory = Path(temp).resolve() / "seds-release-signing"
    if directory == ROOT or ROOT in directory.parents:
        raise RuntimeError("Release signing directory must be outside the checkout")
    if create:
        directory.mkdir(mode=0o700)
        directory.chmod(0o700)
    return directory


def private_write(path, data):
    descriptor = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(descriptor, "wb") as stream:
        stream.write(data)


def decode_secret(name):
    raw = "".join(os.environ.get(name, "").split())
    try:
        data = base64.b64decode(raw, validate=True)
    except ValueError:
        raise RuntimeError(f"Secret {name} is not valid base64") from None
    if not data:
        raise RuntimeError(f"Secret {name} is empty")
    return data


def require_secrets(names, what):
    missing = [name for name in names if not os.environ.get(name, "").strip()]
    if missing:
        raise RuntimeError(f"{what}: missing GitHub secret(s) {', '.join(missing)}. Add them as described in "
                           "docs/releasing.md. A release is never signed with a development key or shipped unsigned.")


def github_file(variable, values):
    """Append name=value lines to $GITHUB_ENV / $GITHUB_OUTPUT (when set)."""
    path = os.environ.get(variable, "").strip()
    for key, value in values.items():
        if "\n" in str(value) or "\r" in str(value):
            raise RuntimeError(f"Refusing multi-line {variable} value for {key}")
    if path:
        with open(path, "a", encoding="utf-8") as stream:
            for key, value in values.items():
                stream.write(f"{key}={value}\n")


def job_summary(lines):
    text = "\n".join(lines) + "\n"
    print(text, end="")
    path = os.environ.get("GITHUB_STEP_SUMMARY", "").strip()
    if path:
        with open(path, "a", encoding="utf-8") as stream:
            stream.write(text)


def quiet_run(argv, label, *, env=None, capture=False):
    """Run a signing command without echoing or recording its argv (it may
    carry a secret). Output is printed only on failure, or returned."""
    result = subprocess.run(argv, env=env, capture_output=True)
    if result.returncode:
        detail = (result.stdout + result.stderr).decode("utf-8", errors="replace")
        raise RuntimeError(f"{label} failed (exit {result.returncode}):\n{detail}")
    return result.stdout if capture else None


EXPIRY_WARNING_DAYS = 30


def utc_now():
    return datetime.datetime.now(datetime.timezone.utc).replace(tzinfo=None)


def cert_not_after(data, inform="DER"):
    """notAfter (naive UTC) of a DER or PEM certificate, or None if unreadable."""
    result = subprocess.run(["openssl", "x509", "-inform", inform, "-noout", "-enddate"], input=data,
                            capture_output=True)
    match = re.fullmatch(rb"notAfter=(.+?) GMT\s*", result.stdout) if not result.returncode else None
    if not match:
        return None
    try:
        return datetime.datetime.strptime(match.group(1).decode(), "%b %d %H:%M:%S %Y")
    except ValueError:
        return None


def report_expiry(label, expires, now=None):
    """Job-summary line for a signing credential's expiry; a ::warning:: (never
    a failure) when it is unknown or under EXPIRY_WARNING_DAYS away."""
    if expires is None:
        print(f"::warning title=Signing expiry::Could not read the expiry of the {label}", flush=True)
        job_summary([f"- {label}: expiry unknown"])
        return None
    days = (expires - (now or utc_now())).days
    if days < EXPIRY_WARNING_DAYS:
        state = "EXPIRED" if expires <= (now or utc_now()) else f"expires in {days} days"
        print(f"::warning title=Signing expiry::The {label} {state} ({expires:%Y-%m-%d}). Renew it and update "
              "the secret; see docs/releasing.md.", flush=True)
    job_summary([f"- {label}: valid until {expires:%Y-%m-%d} ({days} days)"])
    return days


def keychain_cert_not_after(keychain, identity):
    try:
        pem = quiet_run(["security", "find-certificate", "-c", identity, "-p", str(keychain)],
                        "Reading the signing certificate", capture=True)
    except RuntimeError:
        return None
    return cert_not_after(pem, "PEM")


def prepare_android_release_signing():
    require_secrets(ANDROID_RELEASE_SECRETS, "Production Android signing")
    alias = os.environ.get("ANDROID_KEY_ALIAS", "").strip() or "upload"
    directory = release_signing_dir(create=True)
    keystore = directory / "upload.jks"
    private_write(keystore, decode_secret("ANDROID_UPLOAD_KEYSTORE_B64"))
    # Passwords reach keytool through its environment, never its argv.
    env = dict(os.environ, SEDS_GS_STOREPASS=os.environ["ANDROID_KEYSTORE_PASSWORD"].strip())
    der = quiet_run(["keytool", "-exportcert", "-keystore", str(keystore), "-alias", alias,
                     "-storepass:env", "SEDS_GS_STOREPASS"], f"Reading alias {alias!r} from the production keystore",
                    env=env, capture=True)
    if not der:
        raise RuntimeError(f"Production keystore has no certificate for alias {alias!r}")
    fingerprint = hashlib.sha256(der).hexdigest()
    github_file("GITHUB_ENV", {"ANDROID_KEYSTORE_PATH": str(keystore),
                               "SEDS_GS_RELEASE_ANDROID_CERT_SHA256": fingerprint})
    job_summary([f"Android production keystore loaded (alias `{alias}`), certificate SHA-256 `{colon_hex(fingerprint)}`."])
    report_expiry("Android upload certificate", cert_not_after(der))


def colon_hex(digest):
    digest = digest.upper()
    return ":".join(digest[i:i + 2] for i in range(0, len(digest), 2))


def normalized_digest(value):
    return re.sub(r"[^0-9a-f]", "", (value or "").lower())


def security_keychains():
    out = quiet_run(["security", "list-keychains", "-d", "user"], "Listing keychains", capture=True)
    return [line.strip().strip('"') for line in out.decode("utf-8", errors="replace").splitlines() if line.strip()]


def codesigning_identity_hashes(keychain):
    """[(SHA-1 of the certificate, identity name)] valid for code signing."""
    out = quiet_run(["security", "find-identity", "-v", "-p", "codesigning", str(keychain)],
                    "Listing code signing identities", capture=True).decode("utf-8", errors="replace")
    return re.findall(r'^\s*\d+\)\s+([0-9A-F]{40})\s+"([^"]+)"\s*$', out, re.MULTILINE)


def codesigning_identities(keychain):
    return [name for _sha1, name in codesigning_identity_hashes(keychain)]


def notary_mode():
    api = [name for name in NOTARY_API_SECRETS if os.environ.get(name, "").strip()]
    apple_id = [name for name in NOTARY_APPLE_ID_SECRETS if os.environ.get(name, "").strip()]
    if len(api) == len(NOTARY_API_SECRETS):
        return "api-key"
    if api:
        require_secrets(NOTARY_API_SECRETS, "Notarization with an App Store Connect API key")
    if len(apple_id) == len(NOTARY_APPLE_ID_SECRETS):
        return "apple-id"
    # Name the preferred App Store Connect API key set first, whatever subset
    # of the Apple ID fallback happens to exist (e.g. only APPLE_TEAM_ID).
    fallback = [name for name in NOTARY_APPLE_ID_SECRETS if name not in apple_id]
    raise RuntimeError("Apple notarization: missing GitHub secrets APPLE_NOTARY_KEY_P8_B64, APPLE_NOTARY_KEY_ID "
                       "and APPLE_NOTARY_ISSUER_ID (the preferred App Store Connect API key). Fallback only: "
                       "an Apple ID, which also needs " + ", ".join(fallback) + ". See docs/releasing.md. "
                       "A DMG is never released without notarization.")


def create_release_keychain(directory, p12_secret, password_secret, p12_name, what):
    """A temporary keychain (random password) in the job-local signing
    directory holding one imported .p12, first in the user search list.
    `release-cleanup` deletes it, which also drops it from the search list."""
    keychain = directory / KEYCHAIN_NAME
    password = secrets.token_urlsafe(32)
    print(f"::add-mask::{password}", flush=True)
    quiet_run(["security", "create-keychain", "-p", password, str(keychain)], "Creating the temporary keychain")
    quiet_run(["security", "set-keychain-settings", "-lut", "21600", str(keychain)], "Setting the keychain timeout")
    quiet_run(["security", "unlock-keychain", "-p", password, str(keychain)], "Unlocking the temporary keychain")
    p12 = directory / p12_name
    private_write(p12, decode_secret(p12_secret))
    try:
        quiet_run(["security", "import", str(p12), "-k", str(keychain), "-f", "pkcs12",
                   "-P", os.environ[password_secret],
                   "-T", "/usr/bin/codesign", "-T", "/usr/bin/security"], f"Importing the {what} certificate")
    finally:
        p12.unlink(missing_ok=True)
    quiet_run(["security", "set-key-partition-list", "-S", "apple-tool:,apple:,codesign:", "-s",
               "-k", password, str(keychain)], "Allowing codesign to use the key")
    others = [path for path in security_keychains() if Path(path) != keychain]
    quiet_run(["security", "list-keychains", "-d", "user", "-s", str(keychain), *others],
              "Adding the temporary keychain to the search list")
    return keychain


def prepare_macos_release_signing():
    require_secrets(MACOS_CERT_SECRETS, "Developer ID signing")
    mode = notary_mode()
    directory = release_signing_dir(create=True)
    keychain = create_release_keychain(directory, "MACOS_DEVELOPER_ID_P12_B64", "MACOS_DEVELOPER_ID_P12_PASSWORD",
                                       "developer-id.p12", "Developer ID")
    identities = codesigning_identities(keychain)
    wanted = os.environ.get("MACOS_SIGNING_IDENTITY", "").strip()
    if wanted:
        if wanted not in identities:
            raise RuntimeError("MACOS_SIGNING_IDENTITY is not a valid identity in the imported certificate; found: "
                               + (", ".join(identities) or "none"))
        identity = wanted
    else:
        developer_id = [name for name in identities if name.startswith("Developer ID Application:")]
        if len(developer_id) != 1:
            raise RuntimeError("Expected exactly one Developer ID Application identity in the imported .p12; found: "
                               + (", ".join(identities) or "none") + ". Set MACOS_SIGNING_IDENTITY.")
        identity = developer_id[0]
    # Both notarization modes end as a notarytool profile inside the temporary
    # keychain, so build.py's notarize_macos runs unchanged (NOTARY_PROFILE +
    # NOTARY_KEYCHAIN) and no credential is on a command line during the build.
    store = ["xcrun", "notarytool", "store-credentials", NOTARY_PROFILE_NAME, "--keychain", str(keychain)]
    if mode == "api-key":
        key = directory / "notary-api-key.p8"
        private_write(key, decode_secret("APPLE_NOTARY_KEY_P8_B64"))
        try:
            quiet_run(store + ["--key", str(key), "--key-id", os.environ["APPLE_NOTARY_KEY_ID"].strip(),
                               "--issuer", os.environ["APPLE_NOTARY_ISSUER_ID"].strip()],
                      "Storing the notarization API key profile")
        finally:
            key.unlink(missing_ok=True)
    else:
        quiet_run(store + ["--apple-id", os.environ["APPLE_ID"].strip(), "--team-id", os.environ["APPLE_TEAM_ID"].strip(),
                           "--password", os.environ["APPLE_APP_SPECIFIC_PASSWORD"].strip()],
                  "Storing the notarization Apple ID profile")
    github_file("GITHUB_ENV", {"MACOS_SIGNING_IDENTITY": identity, "NOTARY_PROFILE": NOTARY_PROFILE_NAME,
                               "NOTARY_KEYCHAIN": str(keychain)})
    report_expiry("Developer ID Application certificate", keychain_cert_not_after(keychain, identity))
    job_summary([f"macOS signing identity: `{identity}`",
                 f"Notarization credentials: {'App Store Connect API key' if mode == 'api-key' else 'Apple ID (app-specific password)'}"])


def release_env(name):
    """ci_env() (which drops every signing variable), plus exactly the signing
    variables build.py needs for this target's platform, and nothing else."""
    kind = SIGNED_RELEASE_TARGETS.get(name) or STORE_SIGNING.get(name)
    env = ci_env()
    for key in RELEASE_SIGNING_ENV.get(kind, ()):
        value = os.environ.get(key, "").strip()
        if value:
            env[key] = value
    if kind == "android":
        missing = [key for key in ("ANDROID_KEYSTORE_PATH", "ANDROID_KEYSTORE_PASSWORD") if not env.get(key)]
        if missing:
            raise RuntimeError("Production Android signing is not prepared (missing " + ", ".join(missing)
                               + "); run release-android-signing with the GitHub secrets first")
        if Path(env["ANDROID_KEYSTORE_PATH"]).resolve().parent != release_signing_dir():
            raise RuntimeError("The release keystore must be the job-local file written by release-android-signing")
    elif kind == "macos":
        missing = [key for key in RELEASE_SIGNING_ENV["macos"] if not env.get(key)]
        if missing:
            raise RuntimeError("Developer ID signing/notarization is not prepared (missing " + ", ".join(missing)
                               + "); run release-macos-signing with the GitHub secrets first")
        env["SEDS_GS_NOTARY_RECEIPT"] = str(ROOT / "ci-results/notarization.json")
    elif kind == "ios":
        profile = env.get("IOS_DISTRIBUTION_MOBILEPROVISION")
        if not profile:
            raise RuntimeError("App Store signing is not prepared (missing IOS_DISTRIBUTION_MOBILEPROVISION); "
                               "run release-ios-signing with the GitHub secrets first")
        if Path(profile).resolve().parent != release_signing_dir():
            raise RuntimeError("The App Store profile must be the job-local file written by release-ios-signing")
        for key in (IOS_WATCH_PROFILE_ENV, IOS_WATCH_WIDGETS_PROFILE_ENV, IOS_LIVE_ACTIVITY_PROFILE_ENV):
            if env.get(key) and Path(env[key]).resolve().parent != release_signing_dir():
                raise RuntimeError(f"{key} must be the job-local file written by release-ios-signing")
        if env.get(IOS_WATCH_WIDGETS_PROFILE_ENV) and not env.get(IOS_WATCH_PROFILE_ENV):
            # build.py would never use it; keep the inputs unambiguous.
            env.pop(IOS_WATCH_WIDGETS_PROFILE_ENV)
    return env


def release_build(name):
    validate_host(name)
    env = release_env(name)
    env["CARGO_NET_OFFLINE"] = "true"
    if name.startswith("android"):
        verify_bundletool(env)
    for tool in ["dx", "wasm-bindgen", "wasm-opt", "esbuild"]:
        if not shutil.which(tool, path=env["PATH"]):
            raise RuntimeError(f"Missing prepared tool: {tool}")
    if (ROOT / "artifacts" / name).exists():
        raise RuntimeError("Refusing stale platform artifact directory; use a fresh checkout")
    (ROOT / "ci-results").mkdir(exist_ok=True)
    android = name.startswith("android")
    build = checked_gradle_build if android else checked
    build(release_command(name), env, "release-" + name, dioxus_progress=True, android_upstream_r8=android,
          android_final_signing=android and "--final" in release_command(name))


def find_apksigner():
    sdk = os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT") or ""
    def version(path):
        return tuple(int(p) if p.isdigit() else 0 for p in re.split(r"[.-]", path.parent.name))
    candidates = sorted(Path(sdk).glob("build-tools/*/apksigner"), key=version) if sdk else []
    found = str(candidates[-1]) if candidates else shutil.which("apksigner")
    if not found:
        raise RuntimeError("apksigner not found in the Android SDK build-tools")
    return found


def apk_signers(output):
    """(DN, SHA-256) for each distinct signer in `apksigner verify --print-certs` output.

    Older build-tools label signers `Signer #N`; newer ones label them by scheme,
    e.g. `V3.0 Signer:` or `V3.1 Signer #N:`, and may list one signer under
    several schemes. Each label's DN pairs with its own digest, and signers are
    de-duplicated; the distinct set must equal `Number of signers`."""
    count = re.search(r"^Number of signers: (\d+)$", output, re.MULTILINE)
    label = r"((?:V\d+(?:\.\d+)? )?Signer(?: #\d+)?):?"
    digests = dict(re.findall(rf"^{label} certificate SHA-256 digest: ([0-9a-f]{{64}})$", output, re.MULTILINE))
    names = dict(re.findall(rf"^{label} certificate DN: (.+)$", output, re.MULTILINE))
    if not count or not digests or set(digests) != set(names):
        raise RuntimeError("Could not read the APK signer certificates from apksigner output")
    signers = []
    for key in digests:
        pair = (names[key], digests[key])
        if pair not in signers:
            signers.append(pair)
    if int(count.group(1)) != len(signers):
        raise RuntimeError("Could not read the APK signer certificates from apksigner output")
    return signers


def verify_android_release(name):
    apk = ROOT / "artifacts" / name / "dist" / "SEDS GS.apk"
    if not apk.is_file():
        raise RuntimeError(f"Release APK missing: {apk}")
    result = subprocess.run([find_apksigner(), "verify", "--print-certs", "--verbose", str(apk)],
                            capture_output=True, text=True)
    print(result.stdout + result.stderr)
    if result.returncode:
        raise RuntimeError(f"apksigner verify failed (exit {result.returncode})")
    if not re.search(r"^Verified using v2 scheme \(APK Signature Scheme v2\): true$", result.stdout, re.MULTILINE):
        raise RuntimeError("Release APK is not signed with APK Signature Scheme v2")
    android_page_alignment([apk], require_native=True, release=True)
    signers = apk_signers(result.stdout)
    expected = normalized_digest(os.environ.get("SEDS_GS_RELEASE_ANDROID_CERT_SHA256"))
    if len(signers) != 1 or not expected or signers[0][1] != expected:
        raise RuntimeError("Release APK is not signed by exactly the production keystore certificate")
    pinned = normalized_digest(os.environ.get("ANDROID_EXPECTED_CERT_SHA256"))
    if pinned and pinned != expected:
        raise RuntimeError("Production keystore certificate does not match the ANDROID_EXPECTED_CERT_SHA256 "
                           "repository variable; refusing to publish an APK that cannot update installed releases")
    dn, digest = signers[0]
    job_summary([f"### {name} APK signature",
                 f"- Signer: `{dn}`",
                 f"- Certificate SHA-256: `{colon_hex(digest)}`",
                 f"- Matches pinned ANDROID_EXPECTED_CERT_SHA256: {'yes' if pinned else 'no pin set'}"])


def verify_macos_release(name):
    # The original dist/ bundle: build_targets copies dist/ into artifacts/
    # without preserving symlinks, so that copy of the .app is not verifiable.
    dist = ROOT / "dist"
    app, dmg = dist / "UBSEDS GS.app", dist / "UBSEDS GS.dmg"
    staged = ROOT / "artifacts" / name / "dist" / "UBSEDS GS.dmg"
    for path in (app, dmg, staged):
        if not path.exists():
            raise RuntimeError(f"Release macOS output missing: {path}")
    if file_sha256(staged) != file_sha256(dmg):
        raise RuntimeError("The staged DMG is not the verified dist/ DMG")
    checks = [
        ["codesign", "--verify", "--deep", "--strict", "--verbose=2", str(app)],
        ["codesign", "--verify", "--strict", "--verbose=2", str(dmg)],
        ["xcrun", "stapler", "validate", str(dmg)],
        ["spctl", "-a", "-vvv", "-t", "install", str(dmg)],
    ]
    outputs = []
    for argv in checks:
        result = subprocess.run(argv, capture_output=True, text=True)
        print("$ " + " ".join(argv) + "\n" + result.stdout + result.stderr)
        if result.returncode:
            raise RuntimeError(f"{argv[0]} {argv[1]} failed (exit {result.returncode})")
        outputs.append(result.stdout + result.stderr)
    if "source=Notarized Developer ID" not in outputs[-1]:
        raise RuntimeError("Gatekeeper did not accept the DMG as Notarized Developer ID")
    details = subprocess.run(["codesign", "-dvv", str(app)], capture_output=True, text=True)
    text = details.stdout + details.stderr
    if details.returncode or not re.search(r"flags=0x[0-9a-f]*\(.*runtime.*\)", text) \
            or "Timestamp=" not in text:
        raise RuntimeError("App signature lacks the hardened runtime or a secure timestamp")
    authority = re.search(r"^Authority=(Developer ID Application: .+)$", text, re.MULTILINE)
    if not authority or authority.group(1) != os.environ.get("MACOS_SIGNING_IDENTITY", "").strip():
        raise RuntimeError("App is not signed by the imported Developer ID identity")
    try:
        receipt = json.loads((ROOT / "ci-results/notarization.json").read_text())
    except (OSError, ValueError):
        raise RuntimeError("Notarization receipt missing") from None
    if receipt.get("status") != "Accepted":
        raise RuntimeError(f"Notarization status is {receipt.get('status')!r}, not Accepted")
    job_summary([f"### {name} DMG",
                 f"- Identity: `{authority.group(1)}`",
                 f"- Notarization submission: `{receipt.get('id')}` ({receipt['status']})",
                 "- Stapled, Gatekeeper: accepted (Notarized Developer ID); hardened runtime + timestamp"])


def release_verify(name):
    kind = SIGNED_RELEASE_TARGETS.get(name)
    if kind == "android":
        verify_android_release(name)
    elif kind == "macos":
        verify_macos_release(name)
    else:
        raise RuntimeError(f"{name} has no release signature to verify")


def check_release_assets(directory, expected):
    """Exactly the expected public files; never signing material."""
    found = sorted(p.name for p in directory.iterdir())
    for path in directory.iterdir():
        if path.is_symlink() or not path.is_file():
            raise RuntimeError(f"Release assets must be regular files: {path.name}")
        if path.name.lower().endswith(SIGNING_MATERIAL_SUFFIXES):
            raise RuntimeError(f"Refusing signing material in release assets: {path.name}")
    if found != sorted(expected):
        raise RuntimeError(f"Release assets {found} differ from the expected {sorted(expected)}")


def release_stage(name):
    dist = ROOT / "artifacts" / name / "dist"
    out = ROOT / "release-assets" / name
    if out.exists():
        raise RuntimeError("Refusing stale release-assets directory")
    out.mkdir(parents=True)
    for source, asset in RELEASE_ASSETS[name].items():
        path = dist / source
        if path.is_symlink() or not path.is_file():
            raise RuntimeError(f"{name}: expected release output missing: {path}")
        shutil.copyfile(path, out / asset)
    check_release_assets(out, RELEASE_ASSETS[name].values())
    job_summary([f"### {name} assets"] + [f"- `{asset}` {file_sha256(out / asset)}"
                                         for asset in sorted(RELEASE_ASSETS[name].values())])


def release_checksums(directory, targets):
    """Validate the merged asset set and write SHA256SUMS (sha256sum format)."""
    directory = Path(directory)
    expected = [asset for target in targets for asset in RELEASE_ASSETS[target].values()]
    sums = directory / "SHA256SUMS"
    if sums.exists():
        raise RuntimeError("Refusing stale SHA256SUMS")
    check_release_assets(directory, expected)
    sums.write_text("".join(f"{file_sha256(directory / asset)}  {asset}\n" for asset in sorted(expected)))
    return sums


def release_cleanup():
    """always(): delete every piece of signing material this job could hold."""
    removed = []
    try:
        directory = release_signing_dir()
    except RuntimeError:
        directory = None
    if directory is not None:
        keychain = directory / KEYCHAIN_NAME
        if platform.system() == "Darwin" and keychain.exists():
            subprocess.run(["security", "delete-keychain", str(keychain)], check=False)
            removed.append("temporary keychain")
        if directory.exists():
            shutil.rmtree(directory)
            removed.append(str(directory))
    # build.py writes the store/key passwords into the generated Gradle signing
    # config; the generated project is never uploaded, but remove it anyway.
    dx = ROOT / "target" / "dx"
    if dx.is_dir():
        for gradle in dx.glob("*/*/android/app/app/build.gradle.kts"):
            if "storePassword" in gradle.read_text(encoding="utf-8", errors="replace"):
                gradle.unlink()
                removed.append(str(gradle.relative_to(ROOT)))
    print("Release signing cleanup: " + (", ".join(removed) if removed else "nothing to remove"))


# ---------------------------------------------------------------------------
# Protected-ref guard: every signing/publishing job depends on it.

def git_capture(*args):
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()


def release_guard(tag, branches=RELEASE_BRANCHES):
    """Refuse a release unless it was started from a protected ref (the pushed
    tag, or a workflow_dispatch from a release branch) and the tag's commit is
    on one of the release branches. Returns the first branch containing it."""
    release_version_tag = RELEASE_TAG.fullmatch(tag or "")
    if not release_version_tag:
        raise RuntimeError(f"Not a release tag: {tag!r}")
    event = os.environ.get("GITHUB_EVENT_NAME", "")
    ref = os.environ.get("GITHUB_REF", "")
    if event == "push":
        if ref != f"refs/tags/{tag}":
            raise RuntimeError(f"Tag push for {tag} arrived with ref {ref!r}")
    elif event == "workflow_dispatch":
        if ref not in {f"refs/heads/{branch}" for branch in branches}:
            raise RuntimeError(f"Run the release workflow from {' or '.join(branches)}, not {ref!r}")
    else:
        raise RuntimeError(f"Releases run only from a tag push or workflow_dispatch, not {event!r}")
    if os.environ.get("GITHUB_REF_PROTECTED", "").strip().lower() != "true":
        raise RuntimeError(f"{ref} is not a protected ref (GITHUB_REF_PROTECTED is not true). Add the release tag "
                           "and branch rulesets from docs/releasing.md before releasing.")
    dry_run = event == "workflow_dispatch" and os.environ.get("RELEASE_DRY_RUN", "").strip().lower() == "true"
    if dry_run:
        # A no-publish dry run builds the dispatched protected branch head; the tag
        # need not exist yet (pushing it would publish). It still names the version.
        commit = os.environ.get("GITHUB_SHA", "").strip() or git_capture("rev-parse", "HEAD")
        checkout_ref = commit
    else:
        commit = git_capture("rev-parse", "--verify", "--quiet", f"refs/tags/{tag}^{{commit}}")
        checkout_ref = f"refs/tags/{tag}"
    found = []
    for branch in branches:
        fetched = subprocess.run(["git", "fetch", "--quiet", "--no-tags", "origin",
                                  f"+refs/heads/{branch}:refs/remotes/origin/{branch}"],
                                 cwd=ROOT, capture_output=True, text=True)
        if fetched.returncode:
            print(f"origin/{branch} could not be fetched; it does not count as containing {tag}", flush=True)
            continue
        if subprocess.run(["git", "merge-base", "--is-ancestor", commit, f"refs/remotes/origin/{branch}"],
                          cwd=ROOT).returncode == 0:
            found.append(branch)
    if not found:
        raise RuntimeError(f"Tag {tag} ({commit}) is not on {' or '.join('origin/' + b for b in branches)}; "
                           "a release must be tagged on a protected release branch")
    return {"guarded": "true", "release_branch": found[0], "commit": commit, "ref": checkout_ref}


# ---------------------------------------------------------------------------
# Store uploads (TestFlight and a Play testing track). Each store job first
# runs `release-store-check`; with none of its store secrets set it skips with
# a notice and the GitHub Release is unaffected. The check also validates the
# selected Play track / TestFlight groups, so a bad value fails before any build.

STORE_TITLES = {"testflight": "TestFlight upload", "play": "Google Play testing-track upload",
                "testflight-promote": "TestFlight beta-group distribution",
                "play-promote": "Google Play track promotion"}
