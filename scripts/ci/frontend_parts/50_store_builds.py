# Part of scripts/ci/frontend.py: Store builds (TestFlight, Google Play, Wear OS): tracks, profiles, signing and verification of the built bundles.
# Executed into that module's namespace in file-name order; names used here
# come from frontend.py and the earlier parts.


def play_track(value=None):
    """The Play testing track to use: PLAY_TRACK (a workflow_dispatch input or
    the repository variable), default internal. Only internal, alpha (closed
    testing) and beta (open testing); production and anything else is refused."""
    raw = os.environ.get("PLAY_TRACK", "") if value is None else value
    track = (raw or "").strip().lower() or PLAY_TRACK
    if track == "production":
        raise RuntimeError("PLAY_TRACK=production is refused: the release workflow only uploads to testing tracks "
                           f"({', '.join(PLAY_TRACKS)}). Promote to production by hand in Play Console.")
    if track not in PLAY_TRACKS:
        raise RuntimeError(f"PLAY_TRACK must be one of {', '.join(PLAY_TRACKS)}, got {raw!r}")
    return track


TESTFLIGHT_GROUP_NAME = re.compile(r"[^\x00-\x1f\x7f,]{1,100}")


def testflight_groups(value=None):
    """TESTFLIGHT_GROUPS: comma-separated App Store Connect beta group names
    (input, else repository variable). Empty or "none" means no groups: the
    build reaches only the internal testers, as before."""
    raw = os.environ.get("TESTFLIGHT_GROUPS", "") if value is None else value
    raw = (raw or "").strip()
    if raw.lower() in {"", "none"}:
        return []
    groups = []
    for name in (part.strip() for part in raw.split(",")):
        if not name:
            continue
        if not TESTFLIGHT_GROUP_NAME.fullmatch(name):
            raise RuntimeError(f"TESTFLIGHT_GROUPS has an invalid group name {name!r}")
        if name not in groups:
            groups.append(name)
    if len(groups) > 20:
        raise RuntimeError("TESTFLIGHT_GROUPS names more than 20 groups")
    return groups


def play_wear_track(value=None):
    """The Wear OS form-factor track (PLAY_WEAR_TRACK repository variable), or
    None when unset (the Wear OS upload is then skipped). Only testing tracks:
    wear:internal, wear:beta, or a closed track wear:<name>. wear:production and any other id are refused."""
    raw = os.environ.get("PLAY_WEAR_TRACK", "") if value is None else value
    raw = (raw or "").strip()
    if not raw:
        return None
    if not raw.lower().startswith(PLAY_WEAR_PREFIX):
        raise RuntimeError(f"PLAY_WEAR_TRACK must be a Wear OS form-factor track id such as {PLAY_WEAR_INTERNAL}, "
                           f"got {raw!r}")
    name = raw[len(PLAY_WEAR_PREFIX):]
    if name.lower() == "production":
        raise RuntimeError("PLAY_WEAR_TRACK=wear:production is refused: the release workflow only uploads to testing "
                           "tracks. Promote to production by hand in Play Console.")
    if name.lower() in {"internal", "beta"}:
        return PLAY_WEAR_PREFIX + name.lower()
    if not PLAY_WEAR_TRACK_NAME.fullmatch(name) or name != name.strip():
        raise RuntimeError(f"PLAY_WEAR_TRACK has an invalid track name {raw!r}")
    return PLAY_WEAR_PREFIX + name


def play_track_path(track):
    """A track id as one URL path segment ("wear:internal" -> "wear%3Ainternal")."""
    return urllib.parse.quote(track, safe="")


def store_options(store):
    if store == "play":
        return {"track": play_track(), "wear_track": play_wear_track() or ""}
    if store.startswith("play"):
        return {"track": play_track()}
    return {"groups": ",".join(testflight_groups())}


def store_check(store):
    _target, enabling, required = STORES[store]
    options = store_options(store)
    if not any(os.environ.get(name, "").strip() for name in enabling):
        title = STORE_TITLES[store] + " skipped"
        message = (f"None of {', '.join(enabling)} is set, so this release is not sent to "
                   f"{'TestFlight' if store.startswith('testflight') else 'Google Play'}. "
                   "See docs/releasing.md to enable it.")
        print(f"::notice title={title}::{message}", flush=True)
        job_summary([f"### {title}", message])
        github_file("GITHUB_OUTPUT", {"enabled": "false"})
        return False
    require_secrets(required, STORE_TITLES[store])
    github_file("GITHUB_OUTPUT", {"enabled": "true", **options})
    return True


def mobileprovision_info(path):
    out = quiet_run(["security", "cms", "-D", "-i", str(path)], "Decoding the App Store provisioning profile",
                    capture=True)
    return plistlib.loads(out)


def check_appstore_profile(info, bundle_id=IOS_BUNDLE_ID, now=None, secret="IOS_APPSTORE_PROFILE_B64"):
    """An App Store distribution profile for exactly this bundle id: no device
    list (development/ad hoc), not enterprise, no get-task-allow, unexpired."""
    entitlements = info.get("Entitlements") or {}
    teams = info.get("TeamIdentifier") or []
    team = teams[0] if teams else ""
    if not team or entitlements.get("application-identifier") != f"{team}.{bundle_id}":
        raise RuntimeError(f"{secret} is not a profile for {bundle_id} "
                           f"(application-identifier {entitlements.get('application-identifier')!r})")
    if info.get("ProvisionedDevices") or info.get("ProvisionsAllDevices"):
        raise RuntimeError(f"{secret} is a development, ad hoc or enterprise profile; "
                           "TestFlight needs an App Store distribution profile")
    if entitlements.get("get-task-allow") is True:
        raise RuntimeError(f"{secret} allows get-task-allow; it is not an App Store profile")
    expires = info.get("ExpirationDate")
    now = now or utc_now()
    if not isinstance(expires, datetime.datetime) or expires <= now:
        raise RuntimeError(f"{secret} has expired ({expires})")
    return team


def profile_certificate_sha1s(info):
    """Upper-case SHA-1 of every certificate a provisioning profile lists."""
    return {hashlib.sha1(bytes(cert)).hexdigest().upper() for cert in info.get("DeveloperCertificates") or []}


def watch_store_profile(directory, secret, filename, bundle_id, team, certificate_sha1, now=None):
    """Decode one watch App Store profile secret into the job's signing
    directory and validate it against the iPhone app's signing: an App Store
    profile for exactly `bundle_id`, the same team, listing the Apple
    Distribution certificate from IOS_DISTRIBUTION_P12_B64, not expired."""
    path = directory / filename
    private_write(path, decode_secret(secret))
    info = mobileprovision_info(path)
    found = check_appstore_profile(info, bundle_id, now=now, secret=secret)
    if found != team:
        raise RuntimeError(f"{secret} belongs to team {found}, but the iPhone App Store profile is team {team}; "
                           "make both profiles in the same developer account")
    if certificate_sha1 not in profile_certificate_sha1s(info):
        raise RuntimeError(f"{secret} does not include the IOS_DISTRIBUTION_P12_B64 certificate; regenerate it "
                           "with the Apple Distribution certificate that signs the iPhone app")
    return path, info


def prepare_watch_release_signing(directory, team, certificate_sha1, now=None):
    """The optional watch app / widget App Store profiles. Returns the job
    summary lines; exports IOS_WATCH_*_DISTRIBUTION_MOBILEPROVISION for
    build.py and the step outputs `watch` / `watch_widget`.

    No watch profile secret: the release goes ahead with the iPhone app only,
    as before. A watch profile secret that is set but wrong fails the job."""
    watch_set = bool(os.environ.get(IOS_WATCH_PROFILE_SECRET, "").strip())
    widget_set = bool(os.environ.get(IOS_WATCH_WIDGETS_PROFILE_SECRET, "").strip())
    if not watch_set:
        lines = [f"- Apple Watch app: **not embedded**. {IOS_WATCH_PROFILE_SECRET} is not set, so the IPA has the "
                 "iPhone app only (see docs/releasing.md)."]
        if widget_set:
            lines.append(f"- {IOS_WATCH_WIDGETS_PROFILE_SECRET} is ignored: the widget ships only inside the watch app.")
            print(f"::warning title=Apple Watch app not embedded::{IOS_WATCH_WIDGETS_PROFILE_SECRET} is set but "
                  f"{IOS_WATCH_PROFILE_SECRET} is not; the IPA has the iPhone app only.", flush=True)
        github_file("GITHUB_OUTPUT", {"watch": "false", "watch_widget": "false"})
        return lines
    exported = {}
    path, info = watch_store_profile(directory, IOS_WATCH_PROFILE_SECRET, "watch-appstore.mobileprovision",
                                     IOS_WATCH_BUNDLE_ID, team, certificate_sha1, now)
    exported[IOS_WATCH_PROFILE_ENV] = str(path)
    expires = info.get("ExpirationDate")
    report_expiry("Apple Watch app App Store profile", expires if isinstance(expires, datetime.datetime) else None, now)
    widget = False
    if widget_set:
        widget_path, widget_info = watch_store_profile(
            directory, IOS_WATCH_WIDGETS_PROFILE_SECRET, "watch-widgets-appstore.mobileprovision",
            IOS_WATCH_WIDGETS_BUNDLE_ID, team, certificate_sha1, now)
        exported[IOS_WATCH_WIDGETS_PROFILE_ENV] = str(widget_path)
        expires = widget_info.get("ExpirationDate")
        report_expiry("Apple Watch widget App Store profile",
                      expires if isinstance(expires, datetime.datetime) else None, now)
        widget = True
    github_file("GITHUB_ENV", exported)
    github_file("GITHUB_OUTPUT", {"watch": "true", "watch_widget": "true" if widget else "false"})
    if widget:
        return [f"- Apple Watch app: **embedded** (`{IOS_WATCH_BUNDLE_ID}`, profile `{info.get('Name')}`), with its "
                f"push-to-talk widget (`{IOS_WATCH_WIDGETS_BUNDLE_ID}`, profile `{widget_info.get('Name')}`)."]
    print(f"::notice title=Watch widget not included::{IOS_WATCH_WIDGETS_PROFILE_SECRET} is not set; the watch "
          "app ships without its push-to-talk complication.", flush=True)
    return [f"- Apple Watch app: **embedded** (`{IOS_WATCH_BUNDLE_ID}`, profile `{info.get('Name')}`), "
            f"**without** its push-to-talk widget: {IOS_WATCH_WIDGETS_PROFILE_SECRET} is not set."]


def prepare_live_activity_release_signing(directory, team, certificate_sha1, now=None):
    """The optional Live Activity extension App Store profile. Returns the job
    summary lines; exports IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION for
    build.py and the step output `live_activity`.

    No secret: the release goes ahead without the Live Activity, as before.
    A secret that is set but wrong fails the job."""
    if not os.environ.get(IOS_LIVE_ACTIVITY_PROFILE_SECRET, "").strip():
        github_file("GITHUB_OUTPUT", {"live_activity": "false"})
        return [f"- Live Activity: **not embedded**. {IOS_LIVE_ACTIVITY_PROFILE_SECRET} is not set, so the IPA has "
                "no lock-screen Live Activity (see docs/releasing.md)."]
    path, info = watch_store_profile(directory, IOS_LIVE_ACTIVITY_PROFILE_SECRET,
                                     "liveactivity-appstore.mobileprovision", IOS_LIVE_ACTIVITY_BUNDLE_ID, team,
                                     certificate_sha1, now)
    expires = info.get("ExpirationDate")
    report_expiry("Live Activity App Store profile", expires if isinstance(expires, datetime.datetime) else None, now)
    github_file("GITHUB_ENV", {IOS_LIVE_ACTIVITY_PROFILE_ENV: str(path)})
    github_file("GITHUB_OUTPUT", {"live_activity": "true"})
    return [f"- Live Activity: **embedded** (`{IOS_LIVE_ACTIVITY_BUNDLE_ID}`, profile `{info.get('Name')}`)."]


def prepare_ios_release_signing():
    require_secrets(IOS_STORE_SECRETS, "App Store signing")
    directory = release_signing_dir(create=True)
    profile = directory / "appstore.mobileprovision"
    private_write(profile, decode_secret("IOS_APPSTORE_PROFILE_B64"))
    info = mobileprovision_info(profile)
    team = check_appstore_profile(info)
    keychain = create_release_keychain(directory, "IOS_DISTRIBUTION_P12_B64", "IOS_DISTRIBUTION_P12_PASSWORD",
                                       "ios-distribution.p12", "Apple Distribution")
    distribution = [(sha1, name) for sha1, name in codesigning_identity_hashes(keychain)
                    if name.startswith(("Apple Distribution:", "iPhone Distribution:"))]
    if len(distribution) != 1:
        raise RuntimeError("Expected exactly one Apple Distribution identity in IOS_DISTRIBUTION_P12_B64; found "
                           + str(len(distribution)))
    if distribution[0][0] not in profile_certificate_sha1s(info):
        raise RuntimeError("The App Store profile does not include the IOS_DISTRIBUTION_P12_B64 certificate; "
                           "regenerate the profile with that certificate")
    github_file("GITHUB_ENV", {"IOS_DISTRIBUTION_MOBILEPROVISION": str(profile)})
    report_expiry("Apple Distribution certificate", keychain_cert_not_after(keychain, distribution[0][1]))
    expires = info.get("ExpirationDate")
    report_expiry("App Store provisioning profile", expires if isinstance(expires, datetime.datetime) else None)
    watch = prepare_watch_release_signing(directory, team, distribution[0][0])
    live_activity = prepare_live_activity_release_signing(directory, team, distribution[0][0])
    job_summary([f"App Store signing: `{distribution[0][1]}`, profile `{info.get('Name')}` "
                 f"(team {team}, expires {info.get('ExpirationDate')}).", *watch, *live_activity])


def store_command(name, watch=False):
    """The store build. iOS with the watch App Store profile prepared builds
    the `watchos` target: the same iPhone app with the watch app embedded."""
    if name == "ios":
        return [sys.executable, "build.py", "--target", "watchos" if watch else "ios", "--release", "--final"]
    if name == "android":
        return [sys.executable, "build.py", "--target", "android", "--release", "--final", "--package-type", "aab"]
    raise ValueError(f"{name} is not a store target")


def wear_store_command():
    """The Wear OS Play bundle: build.py's wearos target as an AAB, signed by
    Gradle with the ANDROID_* upload key (build_targets.wearos_signing_properties)
    and stamped with the phone's versionName and the Wear versionCode."""
    return [sys.executable, "build.py", "--target", "wearos", "--release", "--package-type", "aab"]


def store_build_wear(env):
    wear_env = dict(env)
    wear_env["ANDROID_KEY_ALIAS"] = wear_env.get("ANDROID_KEY_ALIAS") or "upload"
    # Gradle downloads: the cached home and the Maven Central mirror.
    wear_env["GRADLE_USER_HOME"] = str(ROOT / ".gradle-user-home")
    checked_gradle_build(wear_store_command(), wear_env, "store-wearos")
    output = ROOT / WEAR_STORE_OUTPUT
    if output.is_symlink() or not output.is_file():
        raise RuntimeError(f"Wear OS store build produced no {WEAR_STORE_OUTPUT}")


def store_build(name):
    validate_host(name)
    env = release_env(name)
    env["CARGO_NET_OFFLINE"] = "true"
    if name == "android":
        verify_bundletool(env)
    for tool in ["dx", "wasm-bindgen", "wasm-opt", "esbuild"]:
        if not shutil.which(tool, path=env["PATH"]):
            raise RuntimeError(f"Missing prepared tool: {tool}")
    if name == "ios":
        env.update(IOS_STORE_SYMBOLS_ENV)
    watch = name == "ios" and bool(env.get(IOS_WATCH_PROFILE_ENV))
    if watch and not shutil.which("xcodegen", path=env["PATH"]):
        raise RuntimeError("Embedding the Apple Watch app needs xcodegen (brew install xcodegen); see CI-RUNNERS.md")
    live_activity = name == "ios" and bool(env.get(IOS_LIVE_ACTIVITY_PROFILE_ENV))
    if live_activity and not shutil.which("xcodegen", path=env["PATH"]):
        raise RuntimeError("Embedding the Live Activity needs xcodegen (brew install xcodegen); see CI-RUNNERS.md")
    if (ROOT / "artifacts" / name).exists() or (watch and (ROOT / "artifacts" / "watchos").exists()):
        raise RuntimeError("Refusing stale platform artifact directory; use a fresh checkout")
    if name == "android" and (ROOT / WEAR_STORE_OUTPUT).exists():
        raise RuntimeError(f"Refusing stale {WEAR_STORE_OUTPUT}; use a fresh checkout")
    (ROOT / "ci-results").mkdir(exist_ok=True)
    build = checked_gradle_build if name.startswith("android") else checked
    build(store_command(name, watch=watch), env, "store-" + name, dioxus_progress=True,
            android_upstream_r8=name == "android", android_store_signing=name == "android")
    output = ROOT / STORE_OUTPUTS[name]
    if output.is_symlink() or not output.is_file():
        raise RuntimeError(f"Store build produced no {output.relative_to(ROOT)}")
    if name == "android":
        store_build_wear(env)


def macho_uuids(path):
    """{(arch, UUID)} of a Mach-O file or dSYM bundle, from `dwarfdump --uuid`."""
    result = subprocess.run(["xcrun", "dwarfdump", "--uuid", str(path)], capture_output=True, text=True)
    if result.returncode:
        raise RuntimeError(f"dwarfdump --uuid {path} failed:\n{result.stdout}{result.stderr}")
    return parse_dwarfdump_uuids(result.stdout)


def parse_dwarfdump_uuids(text):
    return {(arch, uuid.upper()) for uuid, arch in
            re.findall(r"^UUID: ([0-9A-Fa-f]{8}-(?:[0-9A-Fa-f]{4}-){3}[0-9A-Fa-f]{12}) \(([^)]+)\)", text, re.MULTILINE)}


def dsym_bundles(root):
    """Every *.dSYM bundle under `root` (not descending into the bundles)."""
    found = []
    for directory, subdirectories, _ in os.walk(root):
        found += [Path(directory) / d for d in subdirectories if d.endswith(".dSYM")]
        subdirectories[:] = sorted(d for d in subdirectories if not d.endswith(".dSYM"))
    # Cargo's uplifted copy (outside deps/) first; both copies are identical.
    return sorted(found, key=lambda bundle: ("deps" in bundle.relative_to(root).parts, str(bundle)))


def rust_executables(root, name):
    """Cargo's linked `name` under every profile directory of `root`
    (uplifted copy first, then deps/name-<hash>)."""
    if not root.is_dir():
        return []
    profiles = sorted(p for p in root.iterdir() if p.is_dir())
    found = [p / name for p in profiles if (p / name).is_file()]
    found += sorted(f for p in profiles for f in (p / "deps").glob(f"{name}-*")
                    if f.is_file() and not f.suffix)
    return found


def dsymutil_fallback(executable, candidates, out, uuids=None, run=None):
    """When rustc wrote no matching dSYM, link one from the cargo executable
    with the same UUID (its debug map still points at the objects)."""
    uuids = uuids or macho_uuids
    run = run or subprocess.run
    wanted = uuids(executable)
    for candidate in candidates:
        if uuids(candidate) != wanted:
            continue
        result = run(["xcrun", "dsymutil", str(candidate), "-o", str(out)], capture_output=True, text=True)
        output = (result.stdout or "") + (result.stderr or "")
        if result.returncode or "no debug symbols" in output:
            raise RuntimeError(f"dsymutil could not write {out.name} from {candidate}:\n{output}")
        if uuids(out) != wanted:
            raise RuntimeError(f"dsymutil wrote {out.name} for another UUID")
        return out
    return None


def matching_dsym(executable, bundles, uuids=None):
    """The dSYM whose UUIDs are exactly the executable's: only those symbols
    describe the binary that crashed."""
    uuids = uuids or macho_uuids
    wanted = uuids(executable)
    if not wanted:
        raise RuntimeError(f"{executable.name} has no LC_UUID; its crash reports cannot be symbolicated")
    for bundle in bundles:
        if uuids(bundle) == wanted:
            return bundle, wanted
    listed = ", ".join(f"{uuid} ({arch})" for arch, uuid in sorted(wanted))
    raise RuntimeError(f"No dSYM under {IOS_STORE_RUST_OUTPUT} matches {executable.name} {listed}; "
                       f"the store build must run with {sorted(IOS_STORE_SYMBOLS_ENV)}")


def add_ipa_symbols(ipa, symbols):
    """Append App Store symbol files as Symbols/ beside Payload/ (as an Xcode
    export with symbols does), so TestFlight crash reports symbolicate. The
    signed app under Payload/ is not touched."""
    files = sorted(p for p in symbols.rglob("*") if p.is_file())
    if not files:
        raise RuntimeError("`symbols` produced no App Store symbol files")
    with zipfile.ZipFile(ipa, "a", compression=zipfile.ZIP_DEFLATED) as archive:
        if any(name.startswith("Symbols/") for name in archive.namelist()):
            raise RuntimeError(f"{ipa.name} already has Symbols/")
        for path in files:
            archive.write(path, "Symbols/" + path.relative_to(symbols).as_posix())
    return [path.name for path in files]


def store_symbols(name):
    """Keep the TestFlight build's dSYM (dist/symbols, uploaded as a workflow
    artifact) and add its App Store symbols to the IPA before upload."""
    if name != "ios":
        raise RuntimeError(f"{name} has no store symbols step")
    ipa = ROOT / STORE_OUTPUTS["ios"]
    kept = ROOT / IOS_STORE_SYMBOLS
    if kept.exists() or kept.is_symlink():
        raise RuntimeError(f"Refusing stale {IOS_STORE_SYMBOLS}; use a fresh checkout")
    with tempfile.TemporaryDirectory(prefix="ipa-symbols-") as temp:
        temp = Path(temp)
        quiet_run(["ditto", "-x", "-k", str(ipa), str(temp / "ipa")], "Unpacking the IPA")
        apps = sorted((temp / "ipa" / "Payload").glob("*.app"))
        if len(apps) != 1:
            raise RuntimeError(f"Expected one app in the IPA Payload, found {len(apps)}")
        executable = apps[0] / plistlib.loads((apps[0] / "Info.plist").read_bytes())["CFBundleExecutable"]
        output = ROOT / IOS_STORE_RUST_OUTPUT
        try:
            bundle, uuids = matching_dsym(executable, dsym_bundles(output))
        except RuntimeError as missing:
            bundle = dsymutil_fallback(executable, rust_executables(output, executable.name),
                                       temp / f"{executable.name}.dSYM")
            if bundle is None:
                raise missing
            uuids = macho_uuids(bundle)
        dsym = kept / f"{apps[0].name}.dSYM"
        shutil.copytree(bundle, dsym, symlinks=True)
        dwarf = sorted((dsym / "Contents/Resources/DWARF").glob("*"))
        if len(dwarf) != 1:
            raise RuntimeError(f"Expected one DWARF file in {dsym.name}, found {len(dwarf)}")
        # `symbols` needs its package directory to exist already.
        (temp / "Symbols").mkdir(parents=True, exist_ok=True)
        quiet_run(["xcrun", "symbols", "-noTextInSOD", "-noDaemon", "-arch", "all",
                   "-symbolsPackageDir", str(temp / "Symbols"), str(dwarf[0])], "Generating App Store symbols")
        added = add_ipa_symbols(ipa, temp / "Symbols")
    job_summary(["### iOS debug symbols",
                 *[f"- `{executable.name}` {uuid} ({arch}): `{IOS_STORE_SYMBOLS / dsym.name}`" for arch, uuid in sorted(uuids)],
                 f"- App Store symbols in the IPA: {', '.join(f'`{n}`' for n in added)}"])


def bundletool_value(aab, xpath):
    jar = ROOT / ".ci-tools/bundletool/bundletool.jar"
    out = subprocess.run(["java", "-jar", str(jar), "dump", "manifest", "--bundle", str(aab), "--xpath", xpath],
                         capture_output=True, text=True)
    if out.returncode:
        raise RuntimeError(f"bundletool dump manifest {xpath} failed:\n{out.stdout}{out.stderr}")
    return out.stdout.strip()


def jar_signer_sha256(output):
    """SHA-256 fingerprints of the signer certificates in `keytool -printcert -jarfile` output."""
    return [normalized_digest(d) for d in re.findall(r"^\s*SHA256:\s*([0-9A-Fa-f:]{95})\s*$", output, re.MULTILINE)]


def verify_aab_upload_signer(aab, what="The AAB"):
    """jarsigner-verified, signed by exactly the job's upload certificate
    (and the ANDROID_EXPECTED_CERT_SHA256 pin, when set). Returns its SHA-256."""
    if aab.is_symlink() or not aab.is_file():
        raise RuntimeError(f"{what} is missing: {aab}")
    jar = subprocess.run(["jarsigner", "-verify", str(aab)], capture_output=True, text=True)
    if jar.returncode or "jar verified." not in jar.stdout or "unsigned entries" in jar.stdout:
        raise RuntimeError(f"{what} is not completely signed:\n" + jar.stdout + jar.stderr)
    certs = subprocess.run(["keytool", "-printcert", "-jarfile", str(aab)], capture_output=True, text=True)
    signers = set(jar_signer_sha256(certs.stdout))
    expected = normalized_digest(os.environ.get("SEDS_GS_RELEASE_ANDROID_CERT_SHA256"))
    if certs.returncode or not expected or signers != {expected}:
        raise RuntimeError(f"{what} is not signed by exactly the upload keystore certificate")
    pinned = normalized_digest(os.environ.get("ANDROID_EXPECTED_CERT_SHA256"))
    if pinned and pinned != expected:
        raise RuntimeError("The upload certificate does not match ANDROID_EXPECTED_CERT_SHA256")
    return expected


def verify_store_android(info):
    aab = ROOT / STORE_OUTPUTS["android"]
    env = ci_env()
    verify_bundletool(env)
    expected = verify_aab_upload_signer(aab)
    android_page_alignment([aab], require_native=True, release=True)
    package = bundletool_value(aab, "/manifest/@package")
    version_code = bundletool_value(aab, "/manifest/@android:versionCode")
    if package != IOS_BUNDLE_ID:
        raise RuntimeError(f"AAB package is {package!r}, expected {IOS_BUNDLE_ID}")
    if version_code != str(info["version_code"]):
        raise RuntimeError(f"AAB versionCode is {version_code!r}, expected {info['version_code']} for {info['tag']}")
    job_summary([f"### Play AAB", f"- Package `{package}`, versionCode {version_code}",
                 f"- Upload certificate SHA-256: `{colon_hex(expected)}`"])
    verify_store_wear(info)


def verify_store_wear(info):
    """The Wear OS bundle: same upload signer, same package as the phone, the
    phone's versionName, the Wear versionCode, and a required watch feature."""
    aab = ROOT / WEAR_STORE_OUTPUT
    expected = verify_aab_upload_signer(aab, "The Wear OS AAB")
    # Kotlin only: no native code is expected, but any must be 16 KB aligned.
    android_page_alignment([aab], require_native=False)
    package = bundletool_value(aab, "/manifest/@package")
    version_code = bundletool_value(aab, "/manifest/@android:versionCode")
    version_name = bundletool_value(aab, "/manifest/@android:versionName")
    features = bundletool_value(aab, "/manifest/uses-feature/@android:name").split()
    required = bundletool_value(aab, f"/manifest/uses-feature[@android:name='{WEAR_FEATURE}']/@android:required")
    if package != IOS_BUNDLE_ID:
        raise RuntimeError(f"Wear OS AAB package is {package!r}, expected {IOS_BUNDLE_ID} (the phone's, so the "
                           "Wear Data Layer pairs them and Play lists both)")
    if version_code != str(info["wear_version_code"]):
        raise RuntimeError(f"Wear OS AAB versionCode is {version_code!r}, expected {info['wear_version_code']} "
                           f"({WEAR_VERSION_CODE_OFFSET} + {info['version_code']}) for {info['tag']}")
    if version_name != info["version"]:
        raise RuntimeError(f"Wear OS AAB versionName is {version_name!r}, expected {info['version']}")
    if WEAR_FEATURE not in features or required.lower() == "false":
        raise RuntimeError(f"Wear OS AAB does not require <uses-feature android:name=\"{WEAR_FEATURE}\">; Play "
                           "would not treat it as a Wear OS app")
    track = play_wear_track()
    job_summary(["### Wear OS AAB", f"- Package `{package}`, versionName {version_name}, versionCode {version_code}",
                 f"- Upload certificate SHA-256: `{colon_hex(expected)}`, requires `{WEAR_FEATURE}`",
                 f"- Upload target: the **{track}** Wear OS track" if track else
                 "- Upload target: none, the upload will skip it (PLAY_WEAR_TRACK unset)"])


# The oldest iOS SDK App Store Connect takes: 27 (ITMS-90725; a hard error from
# April 2027, a warning before). The TestFlight job builds with Xcode 27.
IOS_STORE_MINIMUM_SDK = 27
# The lowest deployment target App Store Connect takes (ITMS-90068).
IOS_STORE_MINIMUM_OS = (15, 0)


def ios_sdk(output):
    """The SDK major version in `vtool -show-build` output."""
    versions = [int(v) for v in re.findall(r"^\s*sdk (\d+)(?:\.\d+)*\s*$", output, re.MULTILINE)]
    return min(versions, default=None)


def ios_minos(output):
    """The lowest deployment target (major, minor) in `vtool -show-build` output."""
    versions = [(int(major), int(minor or 0))
                for major, minor in re.findall(r"^\s*minos (\d+)(?:\.(\d+))?(?:\.\d+)?\s*$", output, re.MULTILINE)]
    return min(versions, default=None)


def codesign_details(bundle):
    """`codesign -dvv` output (it prints to stderr) and its exit status."""
    result = subprocess.run(["codesign", "-dvv", str(bundle)], capture_output=True, text=True)
    return result.returncode, result.stdout + result.stderr


def distribution_authority(details):
    match = re.search(r"^Authority=((?:Apple|iPhone) Distribution: .+)$", details, re.MULTILINE)
    return match.group(1) if match else None


def signed_team(details):
    match = re.search(r"^TeamIdentifier=(\S+)$", details, re.MULTILINE)
    return match.group(1) if match else None


def signed_entitlements(bundle):
    """The entitlements a bundle is signed with, as a dict."""
    result = subprocess.run(["codesign", "-d", "--entitlements", "-", "--xml", str(bundle)], capture_output=True)
    if result.returncode:
        raise RuntimeError(f"codesign could not read the entitlements of {bundle.name}")
    raw = result.stdout.strip()
    try:
        return plistlib.loads(raw) if raw else {}
    except Exception:
        raise RuntimeError(f"codesign printed unreadable entitlements for {bundle.name}") from None


def verify_embedded_bundle(bundle, *, label, bundle_id, secret, team, authority, version, build):
    """An embedded watch app / extension inside the IPA: its bundle id, the
    iPhone app's version and build (App Store Connect rejects a mismatch), an
    App Store profile of the same team, the same Apple Distribution signer as
    the iPhone app, and entitlements that are its profile's, for its own id."""
    plist = plistlib.loads((bundle / "Info.plist").read_bytes())
    if plist.get("CFBundleIdentifier") != bundle_id:
        raise RuntimeError(f"The embedded {label} is {plist.get('CFBundleIdentifier')!r}, expected {bundle_id}")
    found = (plist.get("CFBundleShortVersionString"), plist.get("CFBundleVersion"))
    if found != (version, build):
        raise RuntimeError(f"The embedded {label} has version/build {found}, but the iPhone app has "
                           f"{(version, build)}; App Store Connect rejects the IPA")
    profile_path = bundle / "embedded.mobileprovision"
    if not profile_path.is_file():
        raise RuntimeError(f"The embedded {label} has no embedded.mobileprovision")
    profile = mobileprovision_info(profile_path)
    if check_appstore_profile(profile, bundle_id, secret=secret) != team:
        raise RuntimeError(f"The embedded {label}'s profile is not for team {team}")
    status, details = codesign_details(bundle)
    if status or distribution_authority(details) != authority:
        raise RuntimeError(f"The embedded {label} is not signed by {authority}")
    if signed_team(details) != team:
        raise RuntimeError(f"The embedded {label} is signed for team {signed_team(details)!r}, expected {team}")
    entitlements = signed_entitlements(bundle)
    allowed = profile.get("Entitlements") or {}
    if entitlements.get("application-identifier") != f"{team}.{bundle_id}":
        raise RuntimeError(f"The embedded {label} is signed with application-identifier "
                           f"{entitlements.get('application-identifier')!r}, expected {team}.{bundle_id}")
    if entitlements.get("com.apple.developer.team-identifier") != team:
        raise RuntimeError(f"The embedded {label} is signed with team-identifier "
                           f"{entitlements.get('com.apple.developer.team-identifier')!r}, expected {team}")
    if entitlements.get("get-task-allow") is True:
        raise RuntimeError(f"The embedded {label} is signed with get-task-allow")
    extra = sorted(set(entitlements) - set(allowed))
    if extra:
        raise RuntimeError(f"The embedded {label} has entitlements its profile does not grant: {', '.join(extra)}")
    return plist


def verify_store_watch(app, phone_plist, *, team, authority, expect_watch, expect_widget):
    """The Apple Watch app in Payload/<app>.app/Watch, when it is expected (the
    watch profile was prepared) or present. Returns the summary lines."""
    watch_dir = app / "Watch"
    watch_apps = sorted(watch_dir.glob("*.app")) if watch_dir.is_dir() else []
    if not expect_watch and not watch_apps:
        return ["- Apple Watch app: **not embedded** (no watch App Store profile)"]
    if not expect_watch:
        raise RuntimeError("The IPA embeds a watch app although no watch App Store profile was prepared")
    if [w.name for w in watch_apps] != [WATCH_APP_NAME]:
        raise RuntimeError(f"Expected Watch/{WATCH_APP_NAME} in the IPA, found {[w.name for w in watch_apps]}")
    watch = watch_apps[0]
    version, build = phone_plist.get("CFBundleShortVersionString"), phone_plist.get("CFBundleVersion")
    common = {"team": team, "authority": authority, "version": version, "build": build}
    watch_plist = verify_embedded_bundle(watch, label="watch app", bundle_id=IOS_WATCH_BUNDLE_ID,
                                         secret=IOS_WATCH_PROFILE_SECRET, **common)
    if watch_plist.get("WKCompanionAppBundleIdentifier") != IOS_BUNDLE_ID:
        raise RuntimeError(f"The embedded watch app's WKCompanionAppBundleIdentifier is "
                           f"{watch_plist.get('WKCompanionAppBundleIdentifier')!r}, expected {IOS_BUNDLE_ID}")
    appexes = sorted((watch / "PlugIns").glob("*.appex")) if (watch / "PlugIns").is_dir() else []
    names = [a.name for a in appexes]
    if expect_widget and names != [WATCH_WIDGET_APPEX]:
        raise RuntimeError(f"Expected the watch widget {WATCH_WIDGET_APPEX} in the watch app, found {names}")
    if not expect_widget and names:
        raise RuntimeError(f"The watch app carries {names} although no widget App Store profile was prepared")
    if expect_widget:
        verify_embedded_bundle(appexes[0], label="watch widget", bundle_id=IOS_WATCH_WIDGETS_BUNDLE_ID,
                               secret=IOS_WATCH_WIDGETS_PROFILE_SECRET, **common)
        widget = f", with its widget `{IOS_WATCH_WIDGETS_BUNDLE_ID}`"
    else:
        widget = ", without its push-to-talk widget (no widget App Store profile)"
    return [f"- Apple Watch app: **embedded** at `Watch/{WATCH_APP_NAME}` (`{IOS_WATCH_BUNDLE_ID}` {version} "
            f"({build}), companion `{IOS_BUNDLE_ID}`){widget}; same signer and team"]


def verify_store_live_activity(app, phone_plist, *, team, authority, expect):
    """The Live Activity in Payload/<app>.app: the widget extension in PlugIns
    (verified like the watch widget) and its framework in Frameworks, plus
    NSSupportsLiveActivities, when expected (its profile was prepared).
    Returns the summary lines."""
    plugins = app / "PlugIns"
    appexes = sorted(plugins.glob("*.appex")) if plugins.is_dir() else []
    framework = app / "Frameworks" / LIVE_ACTIVITY_FRAMEWORK
    names = [a.name for a in appexes]
    if not expect:
        if LIVE_ACTIVITY_APPEX in names or framework.exists():
            raise RuntimeError("The IPA embeds the Live Activity although no Live Activity App Store profile was "
                               "prepared")
        return ["- Live Activity: **not embedded** (no Live Activity App Store profile)"]
    if names != [LIVE_ACTIVITY_APPEX]:
        raise RuntimeError(f"Expected PlugIns/{LIVE_ACTIVITY_APPEX} in the IPA, found {names}")
    if not framework.is_dir():
        raise RuntimeError(f"The IPA has the Live Activity extension but no Frameworks/{LIVE_ACTIVITY_FRAMEWORK}")
    version, build = phone_plist.get("CFBundleShortVersionString"), phone_plist.get("CFBundleVersion")
    appex_plist = verify_embedded_bundle(appexes[0], label="Live Activity extension",
                                         bundle_id=IOS_LIVE_ACTIVITY_BUNDLE_ID, secret=IOS_LIVE_ACTIVITY_PROFILE_SECRET,
                                         team=team, authority=authority, version=version, build=build)
    if (appex_plist.get("NSExtension") or {}).get("NSExtensionPointIdentifier") != "com.apple.widgetkit-extension":
        raise RuntimeError("The embedded Live Activity extension is not a WidgetKit extension")
    status, details = codesign_details(framework)
    if status or distribution_authority(details) != authority or signed_team(details) != team:
        raise RuntimeError(f"Frameworks/{LIVE_ACTIVITY_FRAMEWORK} is not signed by {authority} for team {team}")
    if phone_plist.get("NSSupportsLiveActivities") is not True:
        raise RuntimeError("The IPA embeds the Live Activity but its Info.plist lacks NSSupportsLiveActivities")
    return [f"- Live Activity: **embedded** at `PlugIns/{LIVE_ACTIVITY_APPEX}` (`{IOS_LIVE_ACTIVITY_BUNDLE_ID}` "
            f"{version} ({build})) with `Frameworks/{LIVE_ACTIVITY_FRAMEWORK}`; same signer and team"]


def verify_store_ios(info):
    ipa = ROOT / STORE_OUTPUTS["ios"]
    expect_live_activity = bool(os.environ.get(IOS_LIVE_ACTIVITY_PROFILE_ENV, "").strip())
    expect_watch = bool(os.environ.get(IOS_WATCH_PROFILE_ENV, "").strip())
    expect_widget = expect_watch and bool(os.environ.get(IOS_WATCH_WIDGETS_PROFILE_ENV, "").strip())
    with tempfile.TemporaryDirectory(prefix="ipa-verify-") as temp:
        quiet_run(["ditto", "-x", "-k", str(ipa), temp], "Unpacking the IPA")
        apps = sorted((Path(temp) / "Payload").glob("*.app"))
        if len(apps) != 1:
            raise RuntimeError(f"Expected one app in the IPA Payload, found {len(apps)}")
        app = apps[0]
        plist = plistlib.loads((app / "Info.plist").read_bytes())
        found = (plist.get("CFBundleIdentifier"), plist.get("CFBundleShortVersionString"), plist.get("CFBundleVersion"))
        if found != (IOS_BUNDLE_ID, info["version"], info["build"]):
            raise RuntimeError(f"IPA identity/version {found} != ({IOS_BUNDLE_ID}, {info['version']}, {info['build']})")
        team = check_appstore_profile(mobileprovision_info(app / "embedded.mobileprovision"))
        verify = subprocess.run(["codesign", "--verify", "--deep", "--strict", "--verbose=2", str(app)],
                                capture_output=True, text=True)
        print(verify.stdout + verify.stderr)
        if verify.returncode:
            raise RuntimeError("codesign could not verify the IPA's app")
        executable = app / plistlib.loads((app / "Info.plist").read_bytes())["CFBundleExecutable"]
        build = subprocess.run(["xcrun", "vtool", "-show-build", str(executable)], capture_output=True, text=True).stdout
        sdk = ios_sdk(build)
        if sdk is None or sdk < IOS_STORE_MINIMUM_SDK:
            raise RuntimeError(f"The IPA is built with iOS SDK {sdk}; App Store Connect takes {IOS_STORE_MINIMUM_SDK} or later")
        minimum = ".".join(map(str, IOS_STORE_MINIMUM_OS))
        minos = ios_minos(build)
        if minos is None or minos < IOS_STORE_MINIMUM_OS:
            raise RuntimeError(f"The IPA's executable targets iOS {minos}; App Store Connect takes {minimum} or later")
        declared = str(plist.get("MinimumOSVersion", ""))
        if not re.fullmatch(r"\d+(?:\.\d+){0,2}", declared) or tuple(map(int, declared.split(".")))[:2] < IOS_STORE_MINIMUM_OS:
            raise RuntimeError(f"The IPA declares MinimumOSVersion {declared!r}; App Store Connect takes {minimum} or later")
        status, details = codesign_details(app)
        authority = distribution_authority(details)
        if status or not authority:
            raise RuntimeError("The IPA's app is not signed with an Apple Distribution identity")
        watch = verify_store_watch(app, plist, team=team, authority=authority,
                                   expect_watch=expect_watch, expect_widget=expect_widget)
        live_activity = verify_store_live_activity(app, plist, team=team, authority=authority,
                                                   expect=expect_live_activity)
    job_summary([f"### TestFlight IPA", f"- `{IOS_BUNDLE_ID}` {info['version']} ({info['build']})",
                 f"- Signed by `{authority}`, App Store profile embedded", *watch, *live_activity])


def store_verify(name, tag):
    info = release_version(tag)
    if name == "android":
        verify_store_android(info)
    elif name == "ios":
        verify_store_ios(info)
    else:
        raise RuntimeError(f"{name} is not a store target")


def appstore_key_dir():
    """altool looks for AuthKey_<id>.p8 under ~/.appstoreconnect/private_keys
    (or API_PRIVATE_KEYS_DIR); keep that home inside the signing directory."""
    home = release_signing_dir() / "appstoreconnect-home"
    return home, home / ".appstoreconnect" / "private_keys"
