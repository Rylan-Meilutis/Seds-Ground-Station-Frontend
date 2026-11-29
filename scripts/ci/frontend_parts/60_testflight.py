# Part of scripts/ci/frontend.py: App Store Connect: TestFlight upload, processing and beta-group distribution.
# Executed into that module's namespace in file-name order; names used here
# come from frontend.py and the earlier parts.


def upload_testflight(info):
    require_secrets(NOTARY_API_SECRETS, "TestFlight upload")
    key_id = os.environ["APPLE_NOTARY_KEY_ID"].strip()
    issuer = os.environ["APPLE_NOTARY_ISSUER_ID"].strip()
    if not re.fullmatch(r"[A-Z0-9]{6,20}", key_id):
        raise RuntimeError("APPLE_NOTARY_KEY_ID does not look like an App Store Connect key ID")
    print(f"::add-mask::{issuer}", flush=True)
    home, keys = appstore_key_dir()
    keys.mkdir(mode=0o700, parents=True)
    for directory in (home, home / ".appstoreconnect", keys):
        directory.chmod(0o700)
    key = keys / f"AuthKey_{key_id}.p8"
    private_write(key, decode_secret("APPLE_NOTARY_KEY_P8_B64"))
    env = dict(os.environ, HOME=str(home), API_PRIVATE_KEYS_DIR=str(keys))
    for name in [*IOS_STORE_SECRETS, *NOTARY_API_SECRETS]:
        env.pop(name, None)
    ipa = ROOT / STORE_OUTPUTS["ios"]
    try:
        result = subprocess.run(["xcrun", "altool", "--upload-app", "--type", "ios", "--file", str(ipa),
                                 "--apiKey", key_id, "--apiIssuer", issuer, "--output-format", "json"],
                                cwd=home, env=env, capture_output=True, text=True)
    finally:
        key.unlink(missing_ok=True)
    output = (result.stdout + result.stderr).replace(issuer, "***")
    print(output)
    if result.returncode:
        if re.search(r"Redundant Binary Upload|already (?:been )?uploaded a build", output, re.IGNORECASE):
            job_summary([f"### TestFlight", f"Build {info['build']} of {info['version']} was already uploaded; nothing to do."])
            return "already-uploaded"
        raise RuntimeError(f"altool upload failed (exit {result.returncode})")
    job_summary([f"### TestFlight", f"Uploaded {info['name']} to App Store Connect. After processing it is "
                 "available to TestFlight testers; it is not submitted for App Store review."])
    return "uploaded"


# App Store Connect API: TestFlight beta groups. Uses the same API key as the
# altool upload (APPLE_NOTARY_KEY_*), as an ES256 JWT signed by openssl.
ASC_API = "https://api.appstoreconnect.apple.com"
ASC_AUDIENCE = "appstoreconnect-v1"
ASC_TOKEN_LIFETIME = 20 * 60          # Apple's maximum
ASC_TOKEN_REFRESH = 15 * 60
ASC_PROCESSING_TIMEOUT = 60 * 60
ASC_POLL_INTERVAL = 60
TESTFLIGHT_NOTES_LIMIT = 4000
NOTES_LOCALE = "en-US"
# Every App Store Connect call this driver can make. Nothing that submits for
# App Store review (appStoreVersionSubmissions, reviewSubmissions) or touches
# an App Store version is reachable; betaAppReviewSubmissions is TestFlight's
# beta review for external groups.
ASC_ALLOWED = (
    ("GET", r"/v1/apps"),
    ("GET", r"/v1/builds"),
    ("GET", r"/v1/betaGroups"),
    ("POST", r"/v1/builds/[A-Za-z0-9-]+/relationships/betaGroups"),
    ("GET", r"/v1/betaBuildLocalizations"),
    ("POST", r"/v1/betaBuildLocalizations"),
    ("PATCH", r"/v1/betaBuildLocalizations/[A-Za-z0-9-]+"),
    ("GET", r"/v1/betaAppReviewSubmissions"),
    ("POST", r"/v1/betaAppReviewSubmissions"),
)


def asc_allowed(method, path):
    if not any(method == m and re.fullmatch(pattern, path) for m, pattern in ASC_ALLOWED):
        raise RuntimeError(f"Refusing App Store Connect call {method} {path}: not a TestFlight beta-group call")


def ensure_release_signing_dir():
    directory = release_signing_dir()
    return directory if directory.is_dir() else release_signing_dir(create=True)


def release_notes(tag, limit):
    """docs/release-notes/<tag>.md as plain text for a store, cut to limit."""
    if not RELEASE_TAG.fullmatch(tag or ""):
        return None
    path = ROOT / "docs" / "release-notes" / f"{tag}.md"
    if not path.is_file():
        return None
    text = path.read_text(encoding="utf-8").strip()
    if len(text) > limit:
        text = text[:limit - 1].rstrip() + "…"
    return text or None


def der_ecdsa_to_raw(der, size=32):
    """openssl writes an ECDSA signature as DER SEQUENCE{r, s}; a JWS ES256
    signature is r || s, each 32 bytes big-endian."""
    def length(i):
        first = der[i]
        if first < 0x80:
            return first, i + 1
        count = first & 0x7F
        return int.from_bytes(der[i + 1:i + 1 + count], "big"), i + 1 + count
    try:
        if der[0] != 0x30:
            raise ValueError
        _total, i = length(1)
        raw = b""
        for _ in range(2):
            if der[i] != 0x02:
                raise ValueError
            count, i = length(i + 1)
            raw += int.from_bytes(der[i:i + count], "big").to_bytes(size, "big")
            i += count
        return raw
    except (IndexError, ValueError, OverflowError):
        raise RuntimeError("openssl returned a malformed ECDSA signature") from None


def asc_credentials():
    require_secrets(NOTARY_API_SECRETS, "App Store Connect API")
    key_id = os.environ["APPLE_NOTARY_KEY_ID"].strip()
    issuer = os.environ["APPLE_NOTARY_ISSUER_ID"].strip()
    if not re.fullmatch(r"[A-Z0-9]{6,20}", key_id):
        raise RuntimeError("APPLE_NOTARY_KEY_ID does not look like an App Store Connect key ID")
    print(f"::add-mask::{issuer}", flush=True)
    return key_id, issuer


def asc_token(key_id, issuer, now=None):
    """ES256 App Store Connect JWT. The .p8 exists on disk only while openssl
    signs; the token is masked in the log."""
    now = int(time.time() if now is None else now)
    header = b64url(json.dumps({"alg": "ES256", "kid": key_id, "typ": "JWT"}).encode())
    claims = b64url(json.dumps({"iss": issuer, "iat": now, "exp": now + ASC_TOKEN_LIFETIME,
                                "aud": ASC_AUDIENCE}).encode())
    unsigned = f"{header}.{claims}".encode()
    key_path = ensure_release_signing_dir() / f"asc-{secrets.token_hex(8)}.p8"
    private_write(key_path, decode_secret("APPLE_NOTARY_KEY_P8_B64"))
    try:
        signature = subprocess.run(["openssl", "dgst", "-sha256", "-sign", str(key_path)], input=unsigned,
                                   capture_output=True)
    finally:
        key_path.unlink(missing_ok=True)
    if signature.returncode or not signature.stdout:
        raise RuntimeError("Could not sign the App Store Connect token with APPLE_NOTARY_KEY_P8_B64")
    token = unsigned.decode() + "." + b64url(der_ecdsa_to_raw(signature.stdout))
    print(f"::add-mask::{token}", flush=True)
    return token


class AscError(RuntimeError):
    def __init__(self, status, message):
        super().__init__(f"App Store Connect API HTTP {status}: {message}")
        self.status, self.message = status, message


def asc_error_message(raw):
    try:
        errors = json.loads(raw).get("errors") or []
        return "; ".join(f"{e.get('code')}: {e.get('detail') or e.get('title')}" for e in errors) or "no detail"
    except (ValueError, AttributeError):
        return raw[:500].decode("utf-8", errors="replace") if isinstance(raw, bytes) else str(raw)[:500]


class AppStoreConnect:
    """call(method, path, body=None, query=None) against the App Store Connect
    API; only ASC_ALLOWED calls; a fresh token before each one expires."""

    def __init__(self, key_id, issuer, clock=time.time):
        self.key_id, self.issuer, self.clock = key_id, issuer, clock
        self.token, self.issued = None, 0

    def __call__(self, method, path, body=None, query=None):
        asc_allowed(method, path)
        now = self.clock()
        if self.token is None or now - self.issued > ASC_TOKEN_REFRESH:
            self.token, self.issued = asc_token(self.key_id, self.issuer, now), now
        url = ASC_API + path + ("?" + urllib.parse.urlencode(query) if query else "")
        headers = {"Authorization": f"Bearer {self.token}"}
        data = None
        if body is not None:
            data = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        request = urllib.request.Request(url, data=data, method=method, headers=headers)
        try:
            with urllib.request.urlopen(request, timeout=120) as response:
                raw = response.read()
        except urllib.error.HTTPError as error:
            raise AscError(error.code, asc_error_message(error.read())) from None
        return json.loads(raw) if raw.strip() else {}


def asc_wait_for_build(info, app_id, call, *, timeout, interval, sleep, clock):
    """The App Store Connect build for this version and build number once it
    has processed (VALID), or None when timeout passes first."""
    query = {"filter[app]": app_id, "filter[version]": info["build"],
             "filter[preReleaseVersion.version]": info["version"],
             "filter[preReleaseVersion.platform]": "IOS", "limit": "10"}
    deadline = clock() + timeout
    while True:
        builds = call("GET", "/v1/builds", query=query).get("data") or []
        if len(builds) > 1:
            raise RuntimeError(f"App Store Connect lists {len(builds)} builds for {info['version']} "
                               f"({info['build']})")
        if builds:
            state = (builds[0].get("attributes") or {}).get("processingState")
            if state == "VALID":
                return builds[0]
            if state in {"FAILED", "INVALID"}:
                raise RuntimeError(f"App Store Connect processing of {info['version']} ({info['build']}) "
                                   f"ended {state}; see the email from App Store Connect")
        remaining = deadline - clock()
        if remaining <= 0:
            return None
        sleep(min(interval, remaining))


def set_what_to_test(build_id, text, call, locale=NOTES_LOCALE):
    found = call("GET", "/v1/betaBuildLocalizations", query={"filter[build]": build_id, "limit": "50"})
    existing = [d for d in found.get("data") or [] if (d.get("attributes") or {}).get("locale") == locale]
    if existing:
        call("PATCH", f"/v1/betaBuildLocalizations/{existing[0]['id']}",
             body={"data": {"type": "betaBuildLocalizations", "id": existing[0]["id"],
                            "attributes": {"whatsNew": text}}})
    else:
        call("POST", "/v1/betaBuildLocalizations",
             body={"data": {"type": "betaBuildLocalizations", "attributes": {"locale": locale, "whatsNew": text},
                            "relationships": {"build": {"data": {"type": "builds", "id": build_id}}}}})


def testflight_distribute(info, groups, call, *, timeout=ASC_PROCESSING_TIMEOUT, interval=ASC_POLL_INTERVAL,
                          sleep=time.sleep, clock=time.monotonic):
    """Add this release's TestFlight build to the named beta groups. Waits for
    processing (a timeout only warns). If a group is external, sets What to
    Test from the release notes and submits the build for *beta* app review.
    Never submits anything for App Store review."""
    if not groups:
        return "no-groups"
    apps = call("GET", "/v1/apps", query={"filter[bundleId]": IOS_BUNDLE_ID}).get("data") or []
    app = next((a["id"] for a in apps if (a.get("attributes") or {}).get("bundleId") == IOS_BUNDLE_ID), None)
    if not app:
        raise RuntimeError(f"App Store Connect has no app with bundle id {IOS_BUNDLE_ID} for this API key")
    build = asc_wait_for_build(info, app, call, timeout=timeout, interval=interval, sleep=sleep, clock=clock)
    if build is None:
        message = (f"{info['version']} ({info['build']}) was still processing after {timeout // 60} min, so it "
                   f"was not added to {', '.join(groups)}. Run promote.yml with this tag and the groups once "
                   "it has processed.")
        print(f"::warning title=TestFlight processing::{message}", flush=True)
        job_summary(["### TestFlight groups", message])
        return "processing-timeout"
    build_id = build["id"]
    listed = call("GET", "/v1/betaGroups", query={"filter[app]": app, "limit": "200"}).get("data") or []
    by_name = {(g.get("attributes") or {}).get("name"): g for g in listed}
    missing = [name for name in groups if name not in by_name]
    if missing:
        raise RuntimeError(f"No TestFlight beta group named {', '.join(missing)}; the app has "
                           f"{', '.join(sorted(n for n in by_name if n)) or 'no groups'}")
    chosen = [by_name[name] for name in groups]
    external = [name for name, group in zip(groups, chosen) if not group["attributes"].get("isInternalGroup")]
    notes = release_notes(info["tag"], TESTFLIGHT_NOTES_LIMIT)
    if notes:
        set_what_to_test(build_id, notes, call)
    elif external:
        print("::warning title=TestFlight What to Test::No docs/release-notes/"
              f"{info['tag']}.md, so What to Test is not set; beta app review for external groups needs it",
              flush=True)
    if external and (build.get("attributes") or {}).get("usesNonExemptEncryption") is None:
        print("::warning title=TestFlight export compliance::The build has no encryption answer "
              "(ITSAppUsesNonExemptEncryption); answer it in App Store Connect or beta review cannot start",
              flush=True)
    call("POST", f"/v1/builds/{build_id}/relationships/betaGroups",
         body={"data": [{"type": "betaGroups", "id": group["id"]} for group in chosen]})
    review = ""
    if external:
        submitted = call("GET", "/v1/betaAppReviewSubmissions", query={"filter[build]": build_id}).get("data") or []
        if submitted:
            state = (submitted[0].get("attributes") or {}).get("betaReviewState") or "submitted"
            review = f" Beta app review was already requested ({state})."
        else:
            call("POST", "/v1/betaAppReviewSubmissions",
                 body={"data": {"type": "betaAppReviewSubmissions",
                                "relationships": {"build": {"data": {"type": "builds", "id": build_id}}}}})
            review = " Submitted for beta app review (external groups); testers get it once Apple approves."
    job_summary(["### TestFlight groups",
                 f"Added {info['version']} ({info['build']}) to {', '.join(groups)}"
                 + (f" (external: {', '.join(external)})." if external else " (internal only).")
                 + review + (" What to Test set from the release notes." if notes else "")
                 + " Not submitted for App Store review."])
    return "distributed"
