# Part of scripts/ci/frontend.py: Build output classification, checked commands, Gradle retries and the dependency fetch.
# Executed into that module's namespace in file-name order; names used here
# come from frontend.py and the earlier parts.


def transient_dependency_failures(text):
    """Root causes when a failed build is only a transient dependency download.

    Empty means "not recognised": the failure is final."""
    lines = [ANSI.sub("", line).rstrip() for line in text.splitlines()]
    if any(COMPILER_ERROR.search(line.strip()) for line in lines):
        return []
    wrapper = [line.strip() for line in lines if GRADLE_WRAPPER_TRANSIENT.fullmatch(line.strip())]
    if any(line.strip().startswith("Exception in thread ") and line.strip() not in wrapper for line in lines):
        return []
    headers = sum(bool(GRADLE_FAILURE.fullmatch(line.strip())) for line in lines)
    blocks = [index for index, line in enumerate(lines) if line.strip() == "* What went wrong:"]
    if bool(headers) != bool(blocks) or len(blocks) < headers:
        return []
    found = list(wrapper)
    for start in blocks:
        tree = []
        for line in lines[start + 1:]:
            if line.strip().startswith("* ") or GRADLE_FAILURE.fullmatch(line.strip()):
                break
            cause = re.match(r"^( *)> (.*)$", line)
            if cause:
                tree.append((len(cause.group(1)), cause.group(2).strip()))
        if not tree:
            return []
        transient = []
        path = []
        for index, (depth, text_line) in enumerate(tree):
            path = [row for row in path if row[0] < depth]
            leaf = index + 1 == len(tree) or tree[index + 1][0] <= depth
            if leaf:
                requested = any(GRADLE_REQUEST.match(parent) for _, parent in path)
                if (GRADLE_TRANSIENT_STATUS.fullmatch(text_line)
                        or (requested and GRADLE_TRANSIENT_TIMEOUT.fullmatch(text_line))):
                    transient.append(text_line)
                elif not GRADLE_REPEATED_CAUSE.fullmatch(text_line):
                    return []
            path.append((depth, text_line))
        if not transient:
            return []
        found += transient
    return found


class CommandFailure(RuntimeError):
    def __init__(self, label, result, warnings):
        super().__init__(f"{label}: exit={result}, warning_lines={len(warnings)}; inspect preserved log")
        self.result = result
        self.warnings = tuple(warnings)


def file_sha256(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def normalized_arch(value):
    return {"arm64": "aarch64", "amd64": "x86_64"}.get(value.lower(), value.lower())


def target_spec(name):
    return next(row for row in PLATFORMS if row["target"] == name)


def is_wear(name):
    """Wear OS companion targets: a Kotlin/Gradle build with no Rust."""
    return name.startswith("wearos")


def android_signed(name):
    return name.startswith("android") or is_wear(name)


def validate_host(name):
    spec = target_spec(name)
    actual = platform.system(), normalized_arch(platform.machine())
    if actual != (spec["host"], spec["arch"]):
        raise RuntimeError(f"{name} requires {spec['host']}/{spec['arch']}; actual {actual}")
    return actual


def build_command(name, profile):
    target_spec(name)
    if profile not in {"debug", "release"}:
        raise ValueError("profile must be debug or release")
    return [sys.executable, "build.py", "--target", name, "--" + profile, "--no-sign"]


def configure_utf8_console():
    """Keep UTF-8 child diagnostics printable on Windows redirected consoles."""
    for stream in (sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if callable(reconfigure):
            reconfigure(encoding="utf-8", errors="strict")


def checked(argv, env, label, *, dioxus_progress=False, android_upstream_r8=False, android_final_signing=False,
            android_store_signing=False, receipt_extra=None):
    """Preserve full output and fail warnings as well as nonzero exits.

    Only the exact upstream notices named above are reported separately, and
    only for the build step which opts in.
    """
    configure_utf8_console()
    logs = ROOT / "ci-results"
    logs.mkdir(exist_ok=True)
    warnings = []
    progress_lines = []
    upstream_r8_lines = []
    unsigned_intermediate_lines = []
    self_signed_lines = []
    xcode_tool_lines = []
    block = None  # lines of an open jarsigner notice

    def close_block():
        nonlocal block
        if block is not None:
            (self_signed_lines if JARSIGNER_SELF_SIGNED in block else warnings).extend(block)
            block = None

    resolved = list(argv)
    if not Path(resolved[0]).is_absolute():
        executable = shutil.which(resolved[0], path=env.get("PATH", ""))
        if not executable:
            raise RuntimeError(f"Missing prepared executable: {resolved[0]}")
        resolved[0] = executable
    with (logs / (label + ".log")).open("w", encoding="utf-8") as log:
        child = subprocess.Popen(resolved, cwd=ROOT, env=env, stdout=subprocess.PIPE,
                                 stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
        assert child.stdout is not None
        with child.stdout:
            for line in child.stdout:
                print(line, end="", flush=True)
                log.write(line)
                plain = ANSI.sub("", line).strip()
                if android_store_signing and plain == JARSIGNER_HEADER:
                    close_block()
                    block = [plain]
                    continue
                if block is not None and plain in (JARSIGNER_SELF_SIGNED, JARSIGNER_POSIX):
                    block.append(plain)
                    continue
                if block is not None and plain:
                    block = [entry for entry in block if entry != JARSIGNER_SELF_SIGNED] + [plain]
                close_block()
                if dioxus_progress and DIOXUS_METADATA_PROGRESS.fullmatch(plain):
                    progress_lines.append(plain)
                elif android_upstream_r8 and ANDROID_R8_UPSTREAM_RULE_NOTICE.fullmatch(plain):
                    upstream_r8_lines.append(plain)
                elif android_final_signing and BUNDLETOOL_UNSIGNED_INTERMEDIATE.fullmatch(plain):
                    unsigned_intermediate_lines.append(plain)
                elif (XCODE_APPINTENTS_SKIPPED.fullmatch(plain) or XCODE_SIMULATOR_ASSERTION.fullmatch(plain)
                      or (plain == XCODE_ASSERTION_FOOTER and any(XCODE_SIMULATOR_ASSERTION.fullmatch(seen)
                                                                   for seen in xcode_tool_lines))):
                    xcode_tool_lines.append(plain)
                else:
                    if WARNING.search(plain) or DX_VERSION_NOTICE in plain:
                        warnings.append(plain)
        close_block()
        result = child.wait()
    (logs / (label + ".json")).write_text(json.dumps({"argv": argv, "resolved_argv": resolved, "exit": result, "warning_lines": len(warnings), "external_metadata_progress_warnings": progress_lines, "external_android_r8_rule_notices": upstream_r8_lines, "bundletool_unsigned_intermediate_notices": unsigned_intermediate_lines, "jarsigner_self_signed_notices": self_signed_lines, "external_xcode_tool_notices": xcode_tool_lines, **(receipt_extra or {})}, indent=2) + "\n")
    if result or warnings:
        raise CommandFailure(label, result, warnings)


def install_maven_central_mirror():
    """Route the CI Gradle home's Maven Central requests to Google's mirror.

    Maven Central has refused a hosted runner (HTTP 429) through every
    dependency retry, about 30 minutes in all; the mirror serves the same files.
    build.py always builds with ROOT/.gradle-user-home, and Gradle reads every
    init script in its init.d before evaluating any build."""
    init_d = ROOT / ".gradle-user-home" / "init.d"
    init_d.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(MAVEN_CENTRAL_MIRROR_SCRIPT, init_d / MAVEN_CENTRAL_MIRROR_SCRIPT.name)


def checked_gradle_build(argv, env, label, **options):
    """`checked`, repeated (bounded) only after a transient dependency download.

    A warning in any attempt, or a failure with any other root cause, is final
    at once. Each attempt keeps its own log and receipt; a retry's receipt and
    `<label>-dependency-retries.json` name the failures it follows."""
    install_maven_central_mirror()
    retries = []
    for attempt in range(1, len(DEPENDENCY_RETRY_DELAYS) + 2):
        current = label if attempt == 1 else f"{label}-dependency-retry-{attempt - 1}"
        extra = {"receipt_extra": {"dependency_retry_attempt": attempt - 1, "after_transient_dependency_failures": retries}} if retries else {}
        try:
            checked(argv, env, current, **options, **extra)
            return
        except CommandFailure as failure:
            causes = []
            if failure.result and not failure.warnings:
                log = ROOT / "ci-results" / (current + ".log")
                causes = transient_dependency_failures(log.read_text(encoding="utf-8", errors="replace"))
            if not causes or attempt > len(DEPENDENCY_RETRY_DELAYS):
                raise
            delay = DEPENDENCY_RETRY_DELAYS[attempt - 1]
            retries.append({"attempt": current, "exit": failure.result, "transient_causes": len(causes),
                            "first_causes": causes[:10], "retry_after_s": delay})
            (ROOT / "ci-results" / (label + "-dependency-retries.json")).write_text(json.dumps(retries, indent=2) + "\n")
            job_summary([f"### {label}: dependency download retry {attempt}",
                         f"- {len(causes)} transient download failure(s), retrying the build in {delay} s",
                         f"- First: `{causes[0]}`"])
            time.sleep(delay)


def fetch_application(env, label="application-fetch"):
    """Require a clean fetch, or verify an SSL-recovered fetch fully offline."""
    try:
        checked(["cargo", "fetch", "--locked"], env, label)
    except CommandFailure as failure:
        if (failure.result != 0 or not failure.warnings
                or not all(CARGO_FETCH_TRANSIENT.fullmatch(line) for line in failure.warnings)):
            raise
        # Keep the initial log/receipt unchanged. No second network attempt and
        # no warning exemption in the verification or subsequent build steps.
        checked(["cargo", "fetch", "--locked", "--offline"], env,
                label + "-offline-verification")
