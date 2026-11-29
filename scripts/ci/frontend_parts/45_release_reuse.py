# Part of scripts/ci/frontend.py: Releasing main's builds: the candidates platform CI keeps on main, finding them for a release, and signing them in the release jobs.
# Executed into that module's namespace in file-name order; names used here
# come from frontend.py and the earlier parts.


# ---------------------------------------------------------------------------
# Build once, release that build.
#
# A push to main runs platforms.yml, which builds every release target with
# exactly the release command (build.py --release; release_command and
# build_command are the same for the unsigned targets) and no secrets. Its
# release rows keep a *candidate*: the files a release publishes or signs,
# plus candidate.json naming the commit, version and build and every file's
# SHA-256. The tag on that commit then finds that successful run
# (release-source), downloads the candidates and only signs them:
#
#   linux, linux-arm64, windows  published as built (they are never signed)
#   android, android-armv7       APK re-signed with the upload key (apksigner),
#                                as build.py --final signs bundletool's APK
#   macos, macos-intel           the unsigned .app signed with Developer ID,
#                                packed into the DMG and notarized
#                                (build.py macos_sign / macos_notarize existing),
#                                the steps build.py --final runs after compiling
#   Play phone AAB               main's unsigned AAB signed with jarsigner, as
#                                build.py --final --package-type aab does
#   Play Wear OS AAB, TestFlight still built in the release (see release.yml)
#
# Without a usable candidate (no successful main run for the commit, expired
# artifacts, a tag on a dev-only commit, an API failure, or `rebuild`), the
# release builds everything itself, as before.

CANDIDATE_WORKFLOW = ".github/workflows/platforms.yml"
CANDIDATE_BRANCH = "main"
CANDIDATE_ARTIFACT = "candidate-{}"
CANDIDATE_DIR = Path("candidate")
CANDIDATE_MANIFEST = "candidate.json"
# platforms.yml keeps main's candidates this long; a release follows main's CI.
CANDIDATE_RETENTION_DAYS = 30
MACOS_APP = "UBSEDS GS.app"
MACOS_DMG = "UBSEDS GS.dmg"
MACOS_APP_ARCHIVE = MACOS_APP + ".tar"
ANDROID_APK = "SEDS GS.apk"
ANDROID_AAB = "SEDS GS.aab"
CANDIDATE_FILES = {
    "linux": tuple(RELEASE_ASSETS["linux"]),
    "linux-arm64": tuple(RELEASE_ASSETS["linux-arm64"]),
    "windows": tuple(RELEASE_ASSETS["windows"]),
    # The APK carries the CI development signature (replaced in the release);
    # the AAB beside it is Gradle's unsigned bundle, the Play upload's input.
    "android": (ANDROID_APK, ANDROID_AAB),
    "android-armv7": (ANDROID_APK,),
    # dist/ keeps the .app's symlinks; the artifacts/ copy does not.
    "macos": (MACOS_APP_ARCHIVE,),
    "macos-intel": (MACOS_APP_ARCHIVE,),
}
# JAR (v1) signature files. The release re-signs only packages without them,
# so nothing of the development signature can survive into a release.
JAR_SIGNATURE_ENTRY = re.compile(r"^META-INF/[^/]+\.(?:SF|RSA|DSA|EC)$", re.IGNORECASE)


def jar_signature_entries(package):
    with zipfile.ZipFile(package) as archive:
        return [name for name in archive.namelist() if JAR_SIGNATURE_ENTRY.fullmatch(name)]


def archive_macos_app(app, archive):
    """The .app as a tar that keeps its symlinks and modes (no owners, no
    extended attributes: codesign refuses Finder metadata)."""
    if app.is_symlink() or not app.is_dir():
        raise RuntimeError(f"macOS app bundle missing: {app}")

    def anonymous(member):
        member.uid = member.gid = 0
        member.uname = member.gname = ""
        return member

    with tarfile.open(archive, "x", format=tarfile.PAX_FORMAT) as tar:
        tar.add(app, arcname=app.name, recursive=True, filter=anonymous)


def extract_macos_app(archive, dist):
    """Restore dist/UBSEDS GS.app from its candidate archive: only that bundle,
    only files, directories and symlinks that stay inside it."""
    if not hasattr(tarfile, "data_filter"):
        raise RuntimeError("Extracting the macOS app needs Python's tarfile extraction filters (3.11.4 or later)")
    target = dist / MACOS_APP
    if target.exists() or target.is_symlink():
        raise RuntimeError(f"Refusing stale {target}")
    with tarfile.open(archive, "r:") as tar:
        members = tar.getmembers()
        for member in members:
            parts = PurePosixPath(member.name).parts
            if (not parts or parts[0] != MACOS_APP or ".." in parts or member.name.startswith("/")
                    or not (member.isfile() or member.isdir() or member.issym())):
                raise RuntimeError(f"Unexpected entry in the macOS app archive: {member.name!r}")
        if not any(member.name == MACOS_APP and member.isdir() for member in members):
            raise RuntimeError("The macOS app archive has no app bundle directory")
        dist.mkdir(exist_ok=True)
        tar.extractall(dist, filter="data")
    return target


def stage_candidate(name):
    """platforms.yml, push to main, release profile: keep what a release of
    this commit needs, under candidate/<target>/."""
    if name not in CANDIDATE_FILES:
        raise RuntimeError(f"{name} is not a release target")
    out = ROOT / CANDIDATE_DIR / name
    if out.exists():
        raise RuntimeError("Refusing stale candidate directory")
    dist = ROOT / "artifacts" / name / "dist"
    out.mkdir(parents=True)
    for file in CANDIDATE_FILES[name]:
        if file == MACOS_APP_ARCHIVE:
            archive_macos_app(ROOT / "dist" / MACOS_APP, out / file)
            continue
        source = dist / file
        if source.is_symlink() or not source.is_file():
            raise RuntimeError(f"{name}: expected build output missing: {source}")
        shutil.copyfile(source, out / file)
    for file in CANDIDATE_FILES[name]:
        if file in (ANDROID_APK, ANDROID_AAB) and jar_signature_entries(out / file):
            raise RuntimeError(f"{name}: {file} carries JAR signature files; a release could not replace them")
    version, build = repository_version()
    files = {file: {"bytes": (out / file).stat().st_size, "sha256": file_sha256(out / file)}
             for file in CANDIDATE_FILES[name]}
    manifest = {"target": name, "version": version, "build": build, "commit": git_capture("rev-parse", "HEAD"),
                "files": files}
    (out / CANDIDATE_MANIFEST).write_text(json.dumps(manifest, indent=2) + "\n")
    job_summary([f"### {name} release candidate", f"Version {version} build {build}, commit `{manifest['commit']}`."]
                + [f"- `{file}` {entry['sha256']}" for file, entry in files.items()])
    return manifest


# ---------------------------------------------------------------------------
# Finding main's run for the release commit (release.yml version job).

def github_api(path):
    """GET a GitHub REST path with the job's read-only token."""
    base = os.environ.get("GITHUB_API_URL", "").strip() or "https://api.github.com"
    token = os.environ.get("GH_TOKEN", "").strip()
    headers = {"Accept": "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    request = urllib.request.Request(base.rstrip("/") + path, headers=headers)
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.loads(response.read().decode("utf-8"))


def candidate_run_problem(run, repo, commit):
    """Why a workflow run cannot supply a release of `commit`, or None."""
    if run.get("path") != CANDIDATE_WORKFLOW:
        return f"it is {run.get('path')!r}, not {CANDIDATE_WORKFLOW}"
    if run.get("event") != "push" or run.get("head_branch") != CANDIDATE_BRANCH:
        return f"it ran for {run.get('event')} on {run.get('head_branch')!r}, not a push to {CANDIDATE_BRANCH}"
    if run.get("head_sha") != commit:
        return f"it built {run.get('head_sha')}"
    if (run.get("repository") or {}).get("full_name") != repo \
            or (run.get("head_repository") or {}).get("full_name") != repo:
        return "it ran for another repository"
    if run.get("status") != "completed" or run.get("conclusion") != "success":
        return f"it is {run.get('status')}/{run.get('conclusion')}, not a success"
    return None


def find_candidate_run(repo, commit):
    """(run, reason): main's newest successful platforms run for `commit`
    holding every unexpired candidate, else None and why not."""
    workflow = PurePosixPath(CANDIDATE_WORKFLOW).name
    query = urllib.parse.urlencode({"branch": CANDIDATE_BRANCH, "event": "push", "head_sha": commit, "per_page": 100})
    runs = github_api(f"/repos/{repo}/actions/workflows/{workflow}/runs?{query}").get("workflow_runs") or []
    runs = sorted(runs, key=lambda run: int(run.get("run_number") or 0), reverse=True)
    reasons = []
    for run in runs:
        problem = candidate_run_problem(run, repo, commit)
        if problem:
            reasons.append(f"run #{run.get('run_number')}: {problem}")
            continue
        listing = github_api(f"/repos/{repo}/actions/runs/{int(run['id'])}/artifacts?per_page=100")
        live = {artifact.get("name") for artifact in listing.get("artifacts") or [] if not artifact.get("expired")}
        missing = [CANDIDATE_ARTIFACT.format(t) for t in RELEASE_TARGETS if CANDIDATE_ARTIFACT.format(t) not in live]
        if missing:
            reasons.append(f"run #{run.get('run_number')}: no (or expired) {', '.join(missing)}")
            continue
        return run, None
    if not runs:
        reasons.append(f"no push run of {workflow} on {CANDIDATE_BRANCH} built this commit")
    return None, "; ".join(reasons)


def release_source(commit):
    """Reuse main's build of `commit`, or build in the release run. Never
    fails: anything unusable means the release builds as before."""
    repo = os.environ.get("GITHUB_REPOSITORY", "").strip()
    run, reason = None, None
    if os.environ.get("RELEASE_REBUILD", "").strip().lower() == "true":
        reason = "a rebuild was requested (workflow_dispatch input rebuild)"
    elif not repo or not re.fullmatch(r"[0-9a-f]{40}", commit or ""):
        reason = "the repository or the release commit is unknown"
    else:
        try:
            run, reason = find_candidate_run(repo, commit)
        except (OSError, ValueError, KeyError, TypeError) as error:
            reason = f"the GitHub API could not be read ({type(error).__name__}: {error})"
    if run:
        outputs = {"reuse": "true", "reuse_run": str(int(run["id"]))}
        job_summary(["### Release source: main's CI build",
                     f"Reusing the release builds of [{PurePosixPath(CANDIDATE_WORKFLOW).name} run "
                     f"#{run.get('run_number')}]({run.get('html_url')}) on `{CANDIDATE_BRANCH}` for commit `{commit}`. "
                     "Linux and Windows are published as built; the APKs, DMGs and the Play phone AAB are signed "
                     "here. TestFlight and the Wear OS AAB are built here."])
    else:
        outputs = {"reuse": "false", "reuse_run": ""}
        print(f"::notice title=Release builds everything::{reason}", flush=True)
        job_summary(["### Release source: built in this run", f"Not reusing main's CI build: {reason}."])
    github_file("GITHUB_OUTPUT", outputs)
    return outputs


# ---------------------------------------------------------------------------
# Using a downloaded candidate (release.yml signing jobs).

def load_candidate(name, tag):
    """candidate/<target>/ as downloaded: exactly the expected files, matching
    their manifest, for this tag's version and build and the release commit."""
    info = release_version(tag)
    commit = os.environ.get("RELEASE_COMMIT", "").strip()
    directory = ROOT / CANDIDATE_DIR / name
    try:
        manifest = json.loads((directory / CANDIDATE_MANIFEST).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        raise RuntimeError(f"{name}: main's candidate has no readable {CANDIDATE_MANIFEST}") from None
    expected = {"target": name, "version": info["version"], "build": info["build"], "commit": commit}
    found = {key: manifest.get(key) for key in expected}
    if not commit or found != expected:
        raise RuntimeError(f"{name}: main's candidate is {found}, the release needs {expected}")
    files = manifest.get("files") or {}
    if sorted(files) != sorted(CANDIDATE_FILES[name]):
        raise RuntimeError(f"{name}: main's candidate lists {sorted(files)}, expected {sorted(CANDIDATE_FILES[name])}")
    present = sorted(p.name for p in directory.iterdir())
    if present != sorted([*CANDIDATE_FILES[name], CANDIDATE_MANIFEST]):
        raise RuntimeError(f"{name}: main's candidate holds {present}")
    for file, entry in files.items():
        path = directory / file
        if path.is_symlink() or not path.is_file():
            raise RuntimeError(f"{name}: {file} is not a regular file")
        if path.stat().st_size != entry.get("bytes") or file_sha256(path) != entry.get("sha256"):
            raise RuntimeError(f"{name}: {file} does not match main's candidate manifest")
    return directory, manifest


def android_signing_args(env):
    """The upload key, passwords through the child environment only (as
    build.py _finalize_android_release)."""
    store = env["ANDROID_KEYSTORE_PASSWORD"]
    child = dict(env, GS_ANDROID_STORE_PASSWORD=store,
                 GS_ANDROID_KEY_PASSWORD=env.get("ANDROID_KEY_PASSWORD") or store, LC_ALL="C")
    return child, env.get("ANDROID_KEY_ALIAS") or "upload"


def resign_android_apk(source, destination, env, label):
    if jar_signature_entries(source):
        raise RuntimeError(f"{source.name} carries JAR signature files; rebuild this release instead")
    child, alias = android_signing_args(env)
    checked([find_apksigner(), "sign", "--ks", env["ANDROID_KEYSTORE_PATH"], "--ks-key-alias", alias,
             "--ks-pass", "env:GS_ANDROID_STORE_PASSWORD", "--key-pass", "env:GS_ANDROID_KEY_PASSWORD",
             "--out", str(destination), str(source)], child, label)
    if not destination.is_file():
        raise RuntimeError(f"apksigner wrote no {destination}")


def sign_android_aab(source, destination, env, label):
    if jar_signature_entries(source):
        raise RuntimeError(f"{source.name} is already signed; rebuild this release instead")
    child, alias = android_signing_args(env)
    checked(["jarsigner", "-keystore", env["ANDROID_KEYSTORE_PATH"],
             "-storetype", env.get("ANDROID_KEYSTORE_TYPE") or "JKS",
             "-storepass:env", "GS_ANDROID_STORE_PASSWORD", "-keypass:env", "GS_ANDROID_KEY_PASSWORD",
             "-signedjar", str(destination), str(source), alias], child, label, android_store_signing=True)
    if not destination.is_file():
        raise RuntimeError(f"jarsigner wrote no {destination}")


def candidate_summary(name, manifest, what):
    run = os.environ.get("RELEASE_SOURCE_RUN", "").strip()
    job_summary([f"### {name}: main's build, {what}",
                 f"Commit `{manifest['commit']}`, version {manifest['version']} build {manifest['build']}"
                 + (f", platform run {run}." if run else ".")]
                + [f"- `{file}` {entry['sha256']}" for file, entry in manifest["files"].items()])


def release_reuse(name, tag):
    """In place of release-build: main's build of this commit into
    artifacts/<target>/dist/, signed where the release signs, so
    release-verify and release-stage run unchanged."""
    directory, manifest = load_candidate(name, tag)
    if (ROOT / "artifacts" / name).exists():
        raise RuntimeError("Refusing stale platform artifact directory; use a fresh checkout")
    output = ROOT / "artifacts" / name / "dist"
    output.mkdir(parents=True)
    (ROOT / "ci-results").mkdir(exist_ok=True)
    kind = SIGNED_RELEASE_TARGETS.get(name)
    if kind is None:
        for file in CANDIDATE_FILES[name]:
            shutil.copyfile(directory / file, output / file)
        candidate_summary(name, manifest, "published as built")
    elif kind == "android":
        resign_android_apk(directory / ANDROID_APK, output / ANDROID_APK, release_env(name),
                           f"release-reuse-{name}-apksigner")
        candidate_summary(name, manifest, "APK signed with the upload key")
    else:
        validate_host(name)
        env = release_env(name)
        extract_macos_app(directory / MACOS_APP_ARCHIVE, ROOT / "dist")
        checked([sys.executable, "build.py", "macos_sign", "existing"], env, f"release-reuse-{name}-sign")
        checked([sys.executable, "build.py", "macos_notarize", "existing"], env, f"release-reuse-{name}-notarize")
        dmg = ROOT / "dist" / MACOS_DMG
        if dmg.is_symlink() or not dmg.is_file():
            raise RuntimeError(f"Signing main's macOS app produced no {dmg}")
        shutil.copyfile(dmg, output / MACOS_DMG)
        candidate_summary(name, manifest, "signed with Developer ID and notarized")


def release_store_reuse(name, tag):
    """In place of release-store-build for Play: main's unsigned phone AAB
    signed with the upload key, and the Wear OS AAB built here (platform CI
    builds the Wear OS APK, not the stamped Play bundle)."""
    if name != "android":
        raise RuntimeError(f"{name}: only the Play build reuses main's build")
    directory, manifest = load_candidate(name, tag)
    env = release_env(name)
    aab = ROOT / STORE_OUTPUTS[name]
    for stale in (aab, ROOT / WEAR_STORE_OUTPUT):
        if stale.exists() or stale.is_symlink():
            raise RuntimeError(f"Refusing stale {stale.relative_to(ROOT)}; use a fresh checkout")
    (ROOT / "ci-results").mkdir(exist_ok=True)
    # release-store-verify reads the bundles with the pinned bundletool, which
    # the skipped bootstrap would otherwise have installed.
    install_bundletool(env)
    aab.parent.mkdir(exist_ok=True)
    sign_android_aab(directory / ANDROID_AAB, aab, env, "release-store-reuse-jarsigner")
    store_build_wear(env)
    candidate_summary(name, manifest, "Play AAB signed with the upload key")
