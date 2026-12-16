"""Explicit frontend targets and isolated Docker builds. No flashing or deployment."""
import argparse
from dataclasses import dataclass
import os
from pathlib import Path
import platform
import plistlib
import shlex
import shutil
import subprocess
import sys

@dataclass(frozen=True)
class Target:
    platform: str
    # Rust triple of the phone/desktop app, or None for a target without Rust
    # (the Wear OS companion is Kotlin only).
    triple: str | None
    simulator: bool = False
    docker: str | None = None
    container_arch: str = "amd64"
    # Watch companion built by this target: "watchos" (Swift app from
    # watch/apple, embedded in the iOS app) or "wearos" (watch/wear APK).
    watch: str | None = None
    # Apple ARCHS for the watchOS app, or the Wear OS ABIs the target is for.
    # The Wear app has no native code, so its APK runs on every listed ABI.
    watch_archs: tuple[str, ...] = ()

TARGETS = {
    "web": Target("web", "wasm32-unknown-unknown", docker="base"),
    "linux": Target("linux", "x86_64-unknown-linux-gnu", docker="base"),
    "linux-arm64": Target("linux", "aarch64-unknown-linux-gnu", docker="base", container_arch="arm64"),
    "windows": Target("windows", "x86_64-pc-windows-msvc"),
    "macos": Target("macos", "aarch64-apple-darwin"),
    "macos-intel": Target("macos", "x86_64-apple-darwin"),
    "ios": Target("ios", "aarch64-apple-ios"),
    "android": Target("android", "aarch64-linux-android", docker="android"),
    "android-armv7": Target("android", "armv7-linux-androideabi", docker="android"),
    # iOS app (aarch64-apple-ios) with the Apple Watch app embedded at
    # GS26.app/Watch/GS26Watch.app; arm64_32 (Series 4-8, SE, Ultra 1) and
    # arm64 (Series 9+, Ultra 2+) watch slices.
    "watchos": Target("ios", "aarch64-apple-ios", watch="watchos", watch_archs=("arm64_32", "arm64")),
    "wearos": Target("wearos", None, docker="android", watch="wearos", watch_archs=("arm64-v8a", "armeabi-v7a")),
    "ios_sim": Target("ios", "aarch64-apple-ios-sim", simulator=True),
    "ios_sim_intel": Target("ios", "x86_64-apple-ios", simulator=True),
    "android_sim": Target("android", "x86_64-linux-android", simulator=True, docker="android"),
    "watchos_sim": Target("ios", "aarch64-apple-ios-sim", simulator=True, watch="watchos", watch_archs=("arm64",)),
    "watchos_sim_intel": Target("ios", "x86_64-apple-ios", simulator=True, watch="watchos", watch_archs=("x86_64",)),
    "wearos_sim": Target("wearos", None, simulator=True, docker="android", watch="wearos", watch_archs=("x86_64",)),
}

WATCH_APPLE = Path("watch") / "apple"
WATCH_WEAR = Path("watch") / "wear"
WATCH_APP_NAME = "GS26Watch.app"
# Optional push-to-talk widget/complication extension inside the watch app
# (watch/apple/project.yml). Device builds keep it only when a provisioning
# profile for <watch id>.widgets exists; simulators always keep it.
WATCH_WIDGET_APPEX = "GS26WatchWidgets.appex"
WATCH_WIDGET_BUNDLE_SUFFIX = ".widgets"


def watch_widget_appex(watch_app):
    """The widget extension inside a built watch app, or None."""
    appex = Path(watch_app) / "PlugIns" / WATCH_WIDGET_APPEX
    return appex if appex.is_dir() else None


def drop_watch_widget(watch_app):
    """Removes the widget extension from a (copied) watch app; True if it was there."""
    appex = watch_widget_appex(watch_app)
    if appex is None:
        return False
    shutil.rmtree(appex)
    plugins = appex.parent
    if plugins.is_dir() and not any(plugins.iterdir()):
        plugins.rmdir()
    return True


def watch_widget_skipped_text(widget_bundle_id, sign_kind="development"):
    return (f"watch widget skipped: no {sign_kind} profile for {widget_bundle_id}; "
            "create that App ID + profile to get the PTT complication")
WEAR_APK_NAME = "GS26-WearOS.apk"
# The Play bundle of the Wear OS app (`--package-type aab`), uploaded to the
# phone's Play listing on a Wear OS form-factor track (docs/releasing.md).
WEAR_AAB_NAME = "GS26-WearOS.aab"
# Play needs a versionCode unique across every bundle of the listing. The Wear
# bundle uses the phone's code (major*10M + minor*100k + patch*1000 + build)
# plus this offset, so it is distinct from every phone code and still grows
# with each release (e.g. phone 400041 -> Wear 1000400041).
WEAR_VERSION_CODE_OFFSET = 1_000_000_000

# Lock-screen Live Activity (liveactivity/apple/project.yml,
# docs/live-activity.md): a WidgetKit extension embedded at
# GS26.app/PlugIns/GS26LiveActivity.appex and the framework the app loads to
# drive ActivityKit at GS26.app/Frameworks/GS26LiveActivityKit.framework.
# Device builds embed them only when a provisioning profile for
# <phone id>.liveactivity exists; without one the app ships without them.
LIVE_ACTIVITY_APPLE = Path("liveactivity") / "apple"
LIVE_ACTIVITY_APPEX = "GS26LiveActivity.appex"
LIVE_ACTIVITY_FRAMEWORK = "GS26LiveActivityKit.framework"
LIVE_ACTIVITY_BUNDLE_SUFFIX = ".liveactivity"
LIVE_ACTIVITY_DISTRIBUTION_PROFILE_ENV = "IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION"


def live_activity_build_commands(root, debug, simulator=False):
    """Generate the Live Activity project and build the widget extension and
    its framework unsigned (signed later with the iOS app, inner first)."""
    apple = root / LIVE_ACTIVITY_APPLE
    sdk = "iphonesimulator" if simulator else "iphoneos"
    destination = "generic/platform=iOS Simulator" if simulator else "generic/platform=iOS"
    return [
        ["xcodegen", "generate", "--spec", str(apple / "project.yml"), "--project", str(apple)],
        ["xcodebuild", "-project", str(apple / "GS26LiveActivity.xcodeproj"), "-scheme", "GS26LiveActivity",
         "-configuration", "Debug" if debug else "Release", "-sdk", sdk, "-destination", destination,
         "-derivedDataPath", str(root / "target" / "liveactivity" / sdk),
         "ONLY_ACTIVE_ARCH=NO", "CODE_SIGNING_ALLOWED=NO", "build"],
    ]


def live_activity_products(root, debug, simulator=False):
    """(appex, framework) built by live_activity_build_commands."""
    sdk = "iphonesimulator" if simulator else "iphoneos"
    config = "Debug" if debug else "Release"
    products = root / "target" / "liveactivity" / sdk / "Build" / "Products" / f"{config}-{sdk}"
    return products / LIVE_ACTIVITY_APPEX, products / LIVE_ACTIVITY_FRAMEWORK


def live_activity_skipped_text(bundle_id, sign_kind="development"):
    return (f"Live Activity skipped: no {sign_kind} profile for {bundle_id}; "
            "create that App ID + profile to get the lock-screen live status")


def _write_plist(path, info, raw):
    fmt = plistlib.FMT_BINARY if raw.startswith(b"bplist") else plistlib.FMT_XML
    path.write_bytes(plistlib.dumps(info, fmt=fmt))


def embed_live_activity(appex, framework, ios_app):
    """Copy the widget extension into PlugIns/ and its framework into
    Frameworks/ of the (unsigned) iOS app, give both the app's version and
    build (App Store Connect rejects a mismatch), and declare
    NSSupportsLiveActivities in the app. Returns the embedded appex."""
    appex, framework, ios_app = Path(appex), Path(framework), Path(ios_app)
    with (ios_app / "Info.plist").open("rb") as f: ios_info = plistlib.load(f)
    phone_id = ios_info.get("CFBundleIdentifier")
    with (appex / "Info.plist").open("rb") as f: appex_info = plistlib.load(f)
    if appex_info.get("CFBundleIdentifier") != f"{phone_id}{LIVE_ACTIVITY_BUNDLE_SUFFIX}":
        raise RuntimeError(f"Live Activity extension id {appex_info.get('CFBundleIdentifier')!r} is not "
                           f"{phone_id}{LIVE_ACTIVITY_BUNDLE_SUFFIX}")
    if (appex_info.get("NSExtension") or {}).get("NSExtensionPointIdentifier") != "com.apple.widgetkit-extension":
        raise RuntimeError("The Live Activity extension is not a WidgetKit extension")
    placed = []
    for source, folder in ((appex, "PlugIns"), (framework, "Frameworks")):
        destination = ios_app / folder / source.name
        if destination.exists(): shutil.rmtree(destination)
        destination.parent.mkdir(exist_ok=True)
        shutil.copytree(source, destination, symlinks=True)
        placed.append(destination)
    values = {key: ios_info[key] for key in WATCH_VERSION_KEYS if ios_info.get(key)}
    for bundle in placed:
        path = bundle / "Info.plist"
        raw = path.read_bytes()
        info = plistlib.loads(raw)
        if values and any(info.get(key) != value for key, value in values.items()):
            info.update(values)
            _write_plist(path, info, raw)
    raw = (ios_app / "Info.plist").read_bytes()
    if ios_info.get("NSSupportsLiveActivities") is not True:
        ios_info["NSSupportsLiveActivities"] = True
        _write_plist(ios_app / "Info.plist", ios_info, raw)
    return placed[0]


XCODE_INSTALL_HINT = ("install Xcode from the App Store, open it once, then run\n"
                      "    sudo xcode-select -s /Applications/Xcode.app/Contents/Developer")
ANDROID_SDK_HINT = ("install Android Studio (`brew install --cask android-studio`) or the SDK command-line\n"
                    "    tools, then set ANDROID_HOME to the SDK (usually ~/Library/Android/sdk or ~/Android/Sdk)")
ADB_HINT = "install the SDK platform-tools (`sdkmanager platform-tools`, or `brew install --cask android-platform-tools`)"


def xcode_selected():
    """True when xcodebuild runs, i.e. the full Xcode is selected and not only
    the Command Line Tools (whose /usr/bin/xcodebuild shim exits with an error)."""
    try:
        subprocess.run(["xcodebuild", "-version"], capture_output=True, check=True, timeout=120)
        return True
    except (OSError, subprocess.SubprocessError):
        return False


def apple_watch_tool_problem(*, xcodegen=True, ios_deploy=False, which=shutil.which, xcode_ok=xcode_selected):
    """Missing tools for the Apple Watch build/deploy, with the install
    command, or None. Checked before any build work."""
    brew = [tool for tool, needed in (("xcodegen", xcodegen), ("ios-deploy", ios_deploy))
            if needed and not which(tool)]
    problems = []
    if brew:
        problems.append(f"{' and '.join(brew)} not found: brew install {' '.join(brew)}")
    absent = [tool for tool in ("xcrun", "xcodebuild") if not which(tool)]
    if absent:
        problems.append(f"{' and '.join(absent)} not found: {XCODE_INSTALL_HINT}")
    elif not xcode_ok():
        problems.append(f"`xcodebuild -version` failed (only the Command Line Tools are selected?): {XCODE_INSTALL_HINT}")
    return "\n  ".join(problems) or None


def android_sdk_root(environ):
    for key in ("ANDROID_HOME", "ANDROID_SDK_ROOT"):
        value = (environ.get(key) or "").strip()
        if value:
            return Path(value).expanduser()
    return None


def wear_tool_problem(sdk_root, *, adb=False, path=None, which=shutil.which):
    """Missing Android SDK (and, for deploys, adb) with how to install it, or None."""
    if sdk_root is None or not Path(sdk_root).is_dir():
        where = f" ({sdk_root} does not exist)" if sdk_root else ""
        return f"Android SDK not found{where}: {ANDROID_SDK_HINT}"
    if adb and not (which("adb", path=path) or (Path(sdk_root) / "platform-tools" / "adb").is_file()):
        return f"adb not found: {ADB_HINT}"
    return None


def watch_tool_problem(name, environ=None):
    """Preflight for the watch build targets (no deploy tools)."""
    target = TARGETS[name]
    if target.watch == "watchos":
        return apple_watch_tool_problem()
    if target.watch == "wearos":
        return wear_tool_problem(android_sdk_root(os.environ if environ is None else environ))
    return None


def watchos_build_commands(root, name, debug):
    """Generate the Xcode project and build the watch app unsigned.

    Device builds are signed later together with the iOS app (inner app
    first, see scripts/ios_package_sign.sh); simulator builds need no
    identity."""
    target = TARGETS[name]
    apple = root / WATCH_APPLE
    sdk = "watchsimulator" if target.simulator else "watchos"
    destination = "generic/platform=watchOS Simulator" if target.simulator else "generic/platform=watchOS"
    return [
        ["xcodegen", "generate", "--spec", str(apple / "project.yml"), "--project", str(apple)],
        ["xcodebuild", "-project", str(apple / "GS26Watch.xcodeproj"), "-scheme", "GS26Watch",
         "-configuration", "Debug" if debug else "Release", "-sdk", sdk, "-destination", destination,
         "-derivedDataPath", str(root / "target" / "watch" / name),
         "ARCHS=" + " ".join(target.watch_archs), "ONLY_ACTIVE_ARCH=NO",
         "CODE_SIGNING_ALLOWED=NO", "build"],
    ]


def watchos_product(root, name, debug):
    target = TARGETS[name]
    sdk = "watchsimulator" if target.simulator else "watchos"
    config = "Debug" if debug else "Release"
    return root / "target" / "watch" / name / "Build" / "Products" / f"{config}-{sdk}" / WATCH_APP_NAME


def staged_ios_app(root):
    apps = sorted((root / "dist").glob("*.app"))
    if len(apps) != 1:
        raise RuntimeError(f"Expected exactly one staged iOS app in dist/, found {len(apps)}")
    return apps[0]


def embed_watch_app(watch_app, ios_app):
    """Copy the watch app into the iOS app as Watch/<name>.app after checking
    that it names this iOS app as its companion."""
    watch_app, ios_app = Path(watch_app), Path(ios_app)
    with (watch_app / "Info.plist").open("rb") as f: watch_info = plistlib.load(f)
    with (ios_app / "Info.plist").open("rb") as f: ios_info = plistlib.load(f)
    phone_id = ios_info.get("CFBundleIdentifier")
    if watch_info.get("WKCompanionAppBundleIdentifier") != phone_id:
        raise RuntimeError(f"Watch app companion id {watch_info.get('WKCompanionAppBundleIdentifier')!r} does not match iOS app {phone_id!r}")
    if not str(watch_info.get("CFBundleIdentifier", "")).startswith(f"{phone_id}."):
        raise RuntimeError(f"Watch app bundle id must be prefixed by {phone_id!r}")
    destination = ios_app / "Watch" / watch_app.name
    if destination.exists(): shutil.rmtree(destination)
    destination.parent.mkdir(exist_ok=True)
    shutil.copytree(watch_app, destination, symlinks=True)
    stamp_watch_versions(destination, ios_info)
    return destination


WATCH_VERSION_KEYS = ("CFBundleShortVersionString", "CFBundleVersion")


def stamp_watch_versions(watch_app, ios_info):
    """Give the (unsigned, copied) watch app and its widget extension the iOS
    app's version and build: App Store Connect rejects an IPA whose embedded
    watch app or extension has a different CFBundleShortVersionString or
    CFBundleVersion. The watch project's own MARKETING_VERSION stays 1.0."""
    values = {key: ios_info[key] for key in WATCH_VERSION_KEYS if ios_info.get(key)}
    if not values:
        return
    appex = watch_widget_appex(watch_app)
    for bundle in [Path(watch_app)] + ([appex] if appex else []):
        path = bundle / "Info.plist"
        raw = path.read_bytes()
        info = plistlib.loads(raw)
        if all(info.get(key) == value for key, value in values.items()):
            continue
        info.update(values)
        fmt = plistlib.FMT_BINARY if raw.startswith(b"bplist") else plistlib.FMT_XML
        path.write_bytes(plistlib.dumps(info, fmt=fmt))


def simulator_watch_adhoc_sign_commands(watch_app):
    """Ad hoc seal of a simulator watch app, its widget extension first."""
    appex = watch_widget_appex(watch_app)
    return [["codesign", "--force", "--sign", "-", "--timestamp=none", str(path)]
            for path in ([appex] if appex else []) + [watch_app]]


def simulator_adhoc_sign_commands(ios_app, embedded):
    # Embedding changed the iOS app's contents; re-seal both ad hoc (inner first).
    return simulator_watch_adhoc_sign_commands(embedded) + [
        ["codesign", "--force", "--sign", "-", "--timestamp=none", str(ios_app)]]


def wear_application_id(root):
    import tomllib
    try: bundle = tomllib.loads((root / "Dioxus.toml").read_text(encoding="utf-8")).get("bundle", {})
    except (OSError, ValueError): bundle = {}
    return bundle.get("identifier") or "com.UBSEDS.GS26"


# Gradle project properties of the Wear app's release signingConfig
# (watch/wear/app/build.gradle.kts): gs26SigningStoreFile, ...StorePassword,
# ...KeyAlias, ...KeyPassword and optional ...StoreType.
WEAR_SIGNING_PROPERTY_PREFIX = "gs26Signing"


def wearos_signing_properties(environ):
    """Release signing for the Wear APK. The Data Layer pairs only apps with
    the phone's signing key: CI uses its job-local development key, local
    builds the same ANDROID_* upload key settings as the phone app."""
    store = environ.get("SEDS_GS_CI_ANDROID_KEYSTORE", "")
    if store:
        password_file = environ.get("SEDS_GS_CI_ANDROID_KEYSTORE_PASSWORD_FILE", "")
        password = Path(password_file).read_text(encoding="utf-8").strip() if password_file else ""
        alias = "androiddebugkey"
        key_password = password
    else:
        store = environ.get("ANDROID_KEYSTORE_PATH", "")
        alias = environ.get("ANDROID_KEY_ALIAS", "")
        password = environ.get("ANDROID_KEYSTORE_PASSWORD", "")
        key_password = environ.get("ANDROID_KEY_PASSWORD", "") or password
    if not (store and alias and password):
        return {}
    # Passed as ORG_GRADLE_PROJECT_* environment, so no password is on argv.
    # They feed the app's release signingConfig, which signs both the APK and
    # the Play bundle. Every name must be a shell identifier: gradlew runs
    # under /bin/sh, and dash (Ubuntu's /bin/sh, the CI runners') silently
    # drops environment variables with other names (dots), which left the
    # CI Wear OS bundle unsigned.
    store_file = str(Path(store).expanduser())
    values = {"StoreFile": store_file, "StorePassword": password, "KeyAlias": alias, "KeyPassword": key_password}
    store_type = environ.get("ANDROID_KEYSTORE_TYPE", "").strip()
    if store_type and not environ.get("SEDS_GS_CI_ANDROID_KEYSTORE", ""):
        values["StoreType"] = store_type
    properties = {f"ORG_GRADLE_PROJECT_{WEAR_SIGNING_PROPERTY_PREFIX}{key}": value for key, value in values.items()}
    return properties


def jar_signed(path):
    """A bundle signed by Gradle's signingConfig carries a JAR signature
    (META-INF/*.SF plus a .RSA/.EC/.DSA block); an unsigned one has none."""
    import zipfile
    with zipfile.ZipFile(path) as archive:
        names = [name.upper() for name in archive.namelist() if name.upper().startswith("META-INF/")]
    return any(n.endswith(".SF") for n in names) and any(n.endswith((".RSA", ".EC", ".DSA")) for n in names)


def wear_version(root):
    """(versionCode, versionName) for the Wear OS store bundle: the phone's
    versionName (Cargo.toml) and WEAR_VERSION_CODE_OFFSET + the phone's
    versionCode (the formula of build.py _android_version_code)."""
    import tomllib
    name = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    build = int(str(tomllib.loads((root / "Dioxus.toml").read_text(encoding="utf-8"))["application"]["build"]))
    parts = [int(part) for part in name.split(".")]
    if len(parts) != 3 or any(not 0 <= part <= 99 for part in parts) or not 0 <= build <= 999:
        raise ValueError(f"Cannot derive a Wear OS versionCode from version {name!r} build {build}")
    major, minor, patch = parts
    return WEAR_VERSION_CODE_OFFSET + major * 10_000_000 + minor * 100_000 + patch * 1_000 + build, name


def wearos_build_command(root, name, debug, package_type="apk"):
    """Gradle build of the Wear OS companion: core unit tests, then the APK,
    or (package_type "aab") the Play bundle stamped with wear_version.
    Release signing comes from wearos_signing_properties (environment); local
    APK builds keep the Gradle defaults (versionCode 1)."""
    wear = root / WATCH_WEAR
    gradlew = wear / ("gradlew.bat" if platform.system() == "Windows" else "gradlew")
    bundle = package_type == "aab"
    variant = "Debug" if debug else "Release"
    task = f":app:{'bundle' if bundle else 'assemble'}{variant}"
    version = []
    if bundle:
        code, version_name = wear_version(root)
        version = [f"-Pgs26.versionCode={code}", f"-Pgs26.versionName={version_name}"]
    return [str(gradlew), "-p", str(wear), "--no-daemon", "--console=plain",
            f"-Pgs26.applicationId={wear_application_id(root)}", *version, ":core:test", task]


def wearos_product(root, debug, package_type="apk"):
    if package_type == "aab":
        variant = "debug" if debug else "release"
        return root / WATCH_WEAR / "app" / "build" / "outputs" / "bundle" / variant / f"app-{variant}.aab"
    outputs = root / WATCH_WEAR / "app" / "build" / "outputs" / "apk"
    if debug: return outputs / "debug" / "app-debug.apk"
    signed = outputs / "release" / "app-release.apk"
    return signed if signed.exists() else outputs / "release" / "app-release-unsigned.apk"


def build_watch(root, name, args, *, package_ios=None):
    """Build the watch companion for a watch target after its phone app (if
    any) was built into dist/. Returns the watch artifact path."""
    target = TARGETS[name]
    run = subprocess.run
    if target.watch == "wearos":
        package_type = getattr(args, "package_type", "apk")
        command = wearos_build_command(root, name, args.debug, package_type)
        # Like the phone APK: the CI development key always signs; --no-sign
        # only skips the local upload key.
        environ = {k: v for k, v in os.environ.items() if k.startswith("SEDS_GS_CI_ANDROID_") or not args.no_sign}
        signing = {} if args.debug else wearos_signing_properties(environ)
        print(shlex.join(command) + (" (release signing from ANDROID_* / CI key)" if signing else ""), flush=True)
        if args.dry_run: return None
        if signing: run(command, cwd=root, check=True, env={**os.environ, **signing})
        else: run(command, cwd=root, check=True)
        product = wearos_product(root, args.debug, package_type)
        kind = "AAB" if package_type == "aab" else "APK"
        if not product.is_file(): raise RuntimeError(f"Wear OS build produced no {kind}: {product}")
        if signing and package_type == "aab" and not jar_signed(product):
            # Never hand an unsigned bundle to the store steps: the signing
            # properties did not reach Gradle's signingConfig.
            raise RuntimeError(f"Wear OS release AAB is unsigned although signing was configured: {product}")
        output = root / "dist" / (WEAR_AAB_NAME if package_type == "aab" else WEAR_APK_NAME)
        output.parent.mkdir(exist_ok=True)
        shutil.copy2(product, output)
        if product.name.endswith("-unsigned.apk") or (package_type == "aab" and not args.debug and not signing):
            print(f"Wear OS release {kind} is unsigned: set ANDROID_KEYSTORE_PATH/ANDROID_KEY_ALIAS/ANDROID_KEYSTORE_PASSWORD (the phone app's key) to sign it.", file=sys.stderr)
        print(f"Wear OS {kind}: {output}")
        return output
    for command in watchos_build_commands(root, name, args.debug):
        print(shlex.join(command), flush=True)
        if not args.dry_run: run(command, cwd=root, check=True)
    if args.dry_run:
        print(f"embed {WATCH_APP_NAME} into dist/<app>.app/Watch/")
        return None
    product = watchos_product(root, name, args.debug)
    if not product.is_dir(): raise RuntimeError(f"watchOS build produced no app: {product}")
    if target.simulator:
        embedded = embed_watch_app(product, staged_ios_app(root))
        for command in simulator_adhoc_sign_commands(staged_ios_app(root), embedded):
            run(command, cwd=root, check=True)
    elif args.no_sign:
        embedded = embed_watch_app(product, staged_ios_app(root))
    else:
        # The signer re-stages the iOS app, embeds the watch app and signs
        # the inner app with its own profile before the outer one.
        package_ios(root, sign_kind="distribution", debug_mode=args.debug, watch_app=product)
        return product
    print(f"Embedded watch app: {embedded}")
    return embedded

def expand_targets(value):
    names = [name.strip() for name in value.split(",") if name.strip()]
    if not names:
        raise ValueError("--target requires a target name")
    result = []
    for name in names:
        if name == "all": selected = [n for n, t in TARGETS.items() if not t.simulator]
        elif name == "sims": selected = [n for n, t in TARGETS.items() if t.simulator]
        elif name in TARGETS: selected = [name]
        else: raise ValueError(f"Unknown target {name!r}; use --target list")
        result.extend(n for n in selected if n not in result)
    return result

def parse_args(argv):
    p = argparse.ArgumentParser(description="Build frontend targets. Apple targets need macOS/Xcode; Windows needs a Windows worker.")
    p.add_argument("--target", default="web", help="Target or comma-separated list; list, all (no simulators), all,sims. Aggregate groups skip unavailable workers; explicit targets must build.")
    p.add_argument("--list-targets", action="store_true", help="List all targets and Docker availability without building.")
    p.add_argument("--docker", action="store_true", help="Use Docker for web/Linux/Android; Apple/Windows use native workers.")
    p.add_argument("--docker-image", help="Use an existing compatible builder image instead of building the supplied Dockerfile.")
    p.add_argument("--release", action="store_true", help="Optimized build (the default).")
    p.add_argument("--debug", action="store_true", help="Build debug artifacts.")
    p.add_argument("--final", action="store_true", help="Finalize release artifacts: macOS notarization, iOS distribution IPA, Android release-key signing. No store uploads.")
    p.add_argument("--no-sign", action="store_true", help="Skip Apple signing; iOS produces an unsigned app bundle.")
    p.add_argument("--max-size", action="store_true", help="Use maximum-size optimization from the existing builder.")
    p.add_argument("--package-type", choices=("apk", "aab"), default="apk", help="Android package format (default: apk).")
    p.add_argument("--linux", metavar="LIST", help="Linux packaging steps, comma-separated from appimage, deb, rpm, arch, flatpak; all (default) or none (binary only). Same as build.py linux=LIST; overrides GS26_LINUX_PACKAGES.")
    p.add_argument("--dry-run", action="store_true", help="Print build plans without modifying files or starting containers.")
    args = p.parse_args(argv)
    if args.final and (args.debug or args.no_sign): p.error("--final cannot be combined with --debug or --no-sign")
    if args.debug and args.release: p.error("choose --debug or --release")
    if args.docker_image and not args.docker: p.error("--docker-image requires --docker")
    if args.linux is not None:
        try: _linux_packages().parse(args.linux, "--linux")
        except ValueError as error: p.error(str(error))
    return args

def _linux_packages():
    root = str(Path(__file__).resolve().parents[1])
    if root not in sys.path: sys.path.insert(0, root)
    from scripts import linux_packages
    return linux_packages

def linux_selection(args, environ=None):
    """The Linux packaging steps for this run: --linux, else GS26_LINUX_PACKAGES, else all."""
    try: return _linux_packages().resolve(args.linux, environ, "--linux")
    except ValueError as error: raise SystemExit(f"Error: {error}") from error

def linux_forward_args(args, environ=None):
    """Arguments carrying the Linux packaging choice into a builder container (which does not inherit the environment)."""
    if args.linux is not None: return ["--linux", args.linux]
    environ = os.environ if environ is None else environ
    raw = (environ.get(_linux_packages().ENV) or "").strip()
    return ["--env", f"{_linux_packages().ENV}={raw}"] if raw else []

def docker_commands(root, name, args):
    target = TARGETS[name]
    # Wasm output is architecture independent; avoid emulating the build tools.
    arch = ("arm64" if platform.machine().lower() in {"arm64", "aarch64"} else "amd64") if target.platform == "web" else target.container_arch
    image = args.docker_image or f"seds-gs-ui-builder:{target.docker}-{arch}"
    commands = []
    if not args.docker_image:
        commands.append(["docker", "buildx", "build", "--load", "--platform", f"linux/{arch}", "--target", target.docker, "-f", str(root / "Dockerfile.builder"), "-t", image, str(root)])
    linux = linux_forward_args(args) if target.platform == "linux" else []
    env_forward = linux if linux[:1] == ["--env"] else []
    linux_arg = linux if linux[:1] == ["--linux"] else []
    commands.append(["docker", "run", "--rm", "--platform", f"linux/{arch}",
        *env_forward,
        "--user", f"{getattr(os, 'getuid', lambda: 1000)()}:{getattr(os, 'getgid', lambda: 1000)()}",
        "--mount", f"type=bind,source={root},target=/work", "--workdir", "/work",
        "--env", "HOME=/tmp/ui-home", "--env", "CARGO_HOME=/opt/cargo",
        "--env", "CARGO_TARGET_DIR=/work/target/docker/" + name,
        "--env", "GRADLE_USER_HOME=/work/target/docker/gradle",
        image, "python3", "build.py", "--target", name,
        "--debug" if args.debug else "--release", "--no-sign", "--package-type", args.package_type,
        *(["--max-size"] if args.max_size else []), *linux_arg])
    return commands

def native_requirement(target):
    system = platform.system()
    if target.platform in {"macos", "ios"} and system != "Darwin": return "requires a macOS worker with Xcode"
    if target.platform == "windows" and system != "Windows": return "requires a Windows worker with MSVC and WebView2 tooling"
    if target.platform == "wearos" and not (os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT")):
        return "requires the Android SDK (set ANDROID_HOME) and JDK 17/21; or add --docker"
    if target.platform == "linux" and system != "Linux": return "requires Linux; add --docker"
    if target.platform == "linux":
        host = "aarch64" if platform.machine().lower() in {"aarch64", "arm64"} else "x86_64"
        if not target.triple.startswith(host): return "requires the matching Linux architecture; add --docker (with Docker emulation enabled)"
    return None

# App Store profile for the embedded watch app; read by build.py's
# ios_watch_mobileprovision_path("distribution").
WATCH_DISTRIBUTION_PROFILE_ENV = "IOS_WATCH_DISTRIBUTION_MOBILEPROVISION"


def final_watch_target_problem(name, environ=None):
    """Why `--final` cannot build this watch target, or None.

    Only the device `watchos` target can be final: the iOS app with the watch
    app embedded, both signed with distribution profiles (the watch app with
    IOS_WATCH_DISTRIBUTION_MOBILEPROVISION). Simulator watch targets are ad hoc
    signed and the Wear OS APK is not a store artifact, so they stay refused."""
    target = TARGETS[name]
    if target.watch != "watchos" or target.simulator:
        return (f"--final is not supported for {name}; only the watchos target (iOS app with the Apple Watch "
                "app embedded, distribution signed) can be final")
    environ = os.environ if environ is None else environ
    raw = (environ.get(WATCH_DISTRIBUTION_PROFILE_ENV) or "").strip()
    if not raw:
        return (f"--final --target {name} needs {WATCH_DISTRIBUTION_PROFILE_ENV} (an App Store profile for the "
                "watch app); without it build --target ios --final, which ships the iOS app without the watch app")
    if not Path(raw).expanduser().is_file():
        return f"{WATCH_DISTRIBUTION_PROFILE_ENV} does not exist: {raw}"
    return None


def handle_target_args(argv, root, build_frontend, package_ios, finalize_release=None):
    if "--final" in argv and argv and argv[0] in TARGETS:
        argv = ["--target", argv[0], *argv[1:]]
    if not any(a in {"--docker", "--list-targets", "--target", "--final"} or a.startswith("--target=") for a in argv): return False
    if argv and argv[0] == "build": argv = argv[1:]
    args = parse_args(argv)
    if args.list_targets or args.target == "list":
        print("Target             Rust target                      Builder")
        for name, target in TARGETS.items():
            runner = "Docker/native" if target.docker else "macOS/Xcode" if target.platform in {"macos", "ios"} else "Windows/MSVC"
            rust = target.triple or "(none: Kotlin only)"
            watch = f" + {target.watch} app [{' '.join(target.watch_archs)}]" if target.watch else ""
            print(f"{name:18} {rust:32} {runner}" + (" (simulator)" if target.simulator else "") + watch)
        return True
    try: names = expand_targets(args.target)
    except ValueError as error: raise SystemExit(str(error)) from error
    linux = linux_selection(args) if any(TARGETS[n].platform == "linux" for n in names) else None
    if args.linux is not None and linux is None:
        raise SystemExit("Error: --linux applies only to the linux and linux-arm64 targets")
    # Explicit names remain mandatory, even when also selected through all/sims.
    explicit = {name.strip() for name in args.target.split(",") if name.strip() in TARGETS}
    failures = []
    skipped = []
    for name in names:
        target = TARGETS[name]
        container = args.docker and target.docker is not None
        problem = None if container else native_requirement(target)
        if problem is None and not container and not args.dry_run and target.watch:
            problem = watch_tool_problem(name)
        print(f"\nTarget {name}: {'Docker' if container else 'native'} · {target.triple or target.watch}", flush=True)
        if problem:
            if name in explicit:
                print(f"Unavailable: {problem}", file=sys.stderr)
                failures.append(name)
            else:
                print(f"Skipped unavailable aggregate target: {problem}", file=sys.stderr)
                skipped.append(name)
            continue
        try:
            final = args.final and not target.simulator and target.platform in {"macos", "ios", "android"}
            if args.final and target.watch:
                final_watch_problem = final_watch_target_problem(name)
                if final_watch_problem: raise RuntimeError(final_watch_problem)
            if final and not args.dry_run:
                if finalize_release is None: raise RuntimeError("Release finalizer is unavailable")
                finalize_release(root, target.platform, args.package_type, prepare=True)
            if container:
                for command in docker_commands(root, name, args):
                    print(shlex.join(command), flush=True)
                    if not args.dry_run: subprocess.run(command, cwd=root, check=True)
            elif args.dry_run:
                if target.triple:
                    extra = f", linux_packages={','.join(linux.steps) or 'none'}" if target.platform == "linux" else ""
                    print(f"build_frontend(platform={target.platform}, target={target.triple}, release={not args.debug}, sign={not args.no_sign}{extra})")
                if target.watch: build_watch(root, name, args)
            else:
                if target.triple:
                    subprocess.run(["rustup", "target", "add", target.triple], cwd=root, check=True)
                    linux_kwargs = {"linux_packaging": linux} if target.platform == "linux" else {}
                    build_frontend(root, platform_name=target.platform, rust_target=target.triple,
                        debug_mode=args.debug, max_size=args.max_size, android_package_type=args.package_type,
                        sign_macos=not args.no_sign, **linux_kwargs)
                if target.watch:
                    build_watch(root, name, args, package_ios=package_ios)
                elif target.platform == "ios" and not target.simulator and not args.no_sign:
                    package_ios(root, sign_kind="distribution", debug_mode=args.debug)
            if final:
                if args.dry_run: print(f"Finalize {target.platform}: distribution signing/verification" + (" + notarization/stapling/Gatekeeper" if target.platform == "macos" else ""))
                else: finalize_release(root, target.platform, args.package_type, prepare=False)
            if not args.dry_run:
                artifact = root / "artifacts" / name
                artifact.mkdir(parents=True, exist_ok=True)
                if (root / "dist").exists(): shutil.copytree(root / "dist", artifact / "dist", dirs_exist_ok=True)
                print(f"Artifacts: {artifact}")
        except (OSError, RuntimeError, subprocess.CalledProcessError, SystemExit) as error:
            print(f"FAILED {name}: {error}", file=sys.stderr)
            failures.append(name)
    if skipped: print("Skipped unavailable targets: " + ", ".join(skipped))
    if failures: raise SystemExit("Targets failed/unavailable: " + ", ".join(failures))
    return True
