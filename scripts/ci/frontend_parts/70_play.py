# Part of scripts/ci/frontend.py: Google Play: service-account tokens, edits, tracks, upload and promotion.
# Executed into that module's namespace in file-name order; names used here
# come from frontend.py and the earlier parts.


def b64url(data):
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


def google_access_token(account, key_path):
    """OAuth2 service-account JWT bearer grant, signed by openssl (no extra
    Python packages). The token is masked in the log."""
    token_uri = account.get("token_uri") or GOOGLE_TOKEN_URI
    if token_uri != GOOGLE_TOKEN_URI:
        raise RuntimeError("PLAY_SERVICE_ACCOUNT_JSON_B64 names an unexpected token_uri")
    now = int(time.time())
    header = b64url(json.dumps({"alg": "RS256", "typ": "JWT"}).encode())
    claims = b64url(json.dumps({"iss": account["client_email"], "scope": PLAY_SCOPE, "aud": token_uri,
                                "iat": now, "exp": now + 3600}).encode())
    unsigned = f"{header}.{claims}".encode()
    signature = subprocess.run(["openssl", "dgst", "-sha256", "-sign", str(key_path)], input=unsigned,
                               capture_output=True)
    if signature.returncode or not signature.stdout:
        raise RuntimeError("Could not sign the Google service-account assertion with its private key")
    body = urllib.parse.urlencode({"grant_type": "urn:ietf:params:oauth:grant-type:jwt-bearer",
                                   "assertion": unsigned.decode() + "." + b64url(signature.stdout)}).encode()
    request = urllib.request.Request(token_uri, data=body, method="POST",
                                     headers={"Content-Type": "application/x-www-form-urlencoded"})
    try:
        with urllib.request.urlopen(request, timeout=60) as response:
            token = json.loads(response.read())["access_token"]
    except urllib.error.HTTPError as error:
        raise RuntimeError(f"Google OAuth token request failed: HTTP {error.code} "
                           f"{play_error_message(error.read())}") from None
    print(f"::add-mask::{token}", flush=True)
    return token


def play_error_message(raw):
    try:
        error = json.loads(raw).get("error")
    except (ValueError, AttributeError):
        return raw[:500].decode("utf-8", errors="replace") if isinstance(raw, bytes) else str(raw)[:500]
    if isinstance(error, dict):
        return str(error.get("message") or error.get("status") or error)
    return str(error)


class PlayError(RuntimeError):
    def __init__(self, status, message):
        super().__init__(f"Google Play API HTTP {status}: {message}")
        self.status, self.message = status, message


def play_call(token, method, url, *, body=None, data=None, content_type="application/json", timeout=120):
    headers = {"Authorization": f"Bearer {token}"}
    if body is not None:
        data = json.dumps(body).encode()
    if data is not None:
        headers["Content-Type"] = content_type
    request = urllib.request.Request(url, data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            raw = response.read()
    except urllib.error.HTTPError as error:
        raise PlayError(error.code, play_error_message(error.read())) from None
    return json.loads(raw) if raw.strip() else {}


def play_testing_track(track):
    if track in PLAY_TRACKS:
        return True
    try:
        return track.startswith(PLAY_WEAR_PREFIX) and play_wear_track(track) == track
    except RuntimeError:
        return False


def play_release(version_code, name, status, track=PLAY_TRACK, notes=None):
    if not play_testing_track(track):
        raise RuntimeError(f"Refusing Play track {track!r}")
    release = {"name": name, "versionCodes": [str(version_code)], "status": status}
    if notes:
        release["releaseNotes"] = [{"language": NOTES_LOCALE, "text": notes}]
    return {"track": track, "releases": [release]}


def play_service_token():
    try:
        account = json.loads(decode_secret("PLAY_SERVICE_ACCOUNT_JSON_B64"))
        private_key = account["private_key"].encode()
        account["client_email"]
    except (ValueError, KeyError, TypeError, AttributeError):
        raise RuntimeError("PLAY_SERVICE_ACCOUNT_JSON_B64 is not a base64 service-account JSON key") from None
    key_path = ensure_release_signing_dir() / "play-service-account.pem"
    private_write(key_path, private_key)
    try:
        return google_access_token(account, key_path)
    finally:
        key_path.unlink(missing_ok=True)


def play_codes(track_body):
    return {str(code) for release in track_body.get("releases", []) for code in release.get("versionCodes", [])}


def play_set_track(call, token, edit_url, track, info, notes):
    """PUT exactly this versionCode on track and commit the edit. Status is
    completed, or draft while Play still treats the app as a draft app."""
    status = "completed"
    for attempt in range(2):
        call(token, "PUT", f"{edit_url}/tracks/{play_track_path(track)}",
             body=play_release(info["version_code"], info["name"], status, track, notes))
        try:
            call(token, "POST", f"{edit_url}:commit")
            return status
        except PlayError as error:
            # An app that has never been published accepts only draft releases.
            if attempt or "draft" not in error.message.lower():
                raise
            status = "draft"


def upload_play(info, call=play_call, track=None):
    """One edit: upload the AAB, put exactly its versionCode on the selected
    testing track (PLAY_TRACK, default internal), commit. A versionCode Play
    has already seen is not re-uploaded."""
    track = play_track(track)
    require_secrets(PLAY_STORE_SECRETS, "Google Play testing-track upload")
    token = play_service_token()
    package = IOS_BUNDLE_ID
    aab = ROOT / STORE_OUTPUTS["android"]
    base = f"{PLAY_API}/{package}/edits"
    notes = release_notes(info["tag"], PLAY_NOTES_LIMIT)
    edit = call(token, "POST", base, body={})["id"]
    committed = False
    try:
        try:
            uploaded = call(token, "POST", f"{PLAY_UPLOAD_API}/{package}/edits/{edit}/bundles?uploadType=media",
                            data=aab.read_bytes(), content_type="application/octet-stream", timeout=1800)
        except PlayError as error:
            if not PLAY_VERSION_USED.search(error.message):
                raise
            if str(info["version_code"]) not in play_codes(call(token, "GET", f"{base}/{edit}/tracks/{track}")):
                raise RuntimeError(f"versionCode {info['version_code']} was already used on Play but is not on the "
                                   f"{track} track; promote it with promote.yml, or bump Dioxus.toml build") from None
            job_summary(["### Google Play", f"versionCode {info['version_code']} is already on the {track} track."])
            return "already-uploaded"
        if str(uploaded.get("versionCode")) != str(info["version_code"]):
            raise RuntimeError(f"Play reports versionCode {uploaded.get('versionCode')}, expected {info['version_code']}")
        status = play_set_track(call, token, f"{base}/{edit}", track, info, notes)
        committed = True
    finally:
        if not committed:
            try:
                call(token, "DELETE", f"{base}/{edit}")
            except PlayError:
                pass
    job_summary(["### Google Play", f"Uploaded versionCode {info['version_code']} ({info['name']}) to the "
                 f"**{track}** testing track as a {status} release"
                 + (" with release notes." if notes else ".")
                 + (" Roll it out from Play Console (the app has never been published)." if status == "draft" else "")])
    return "uploaded"


PLAY_VERSION_USED = re.compile(r"version code .*already been used|apkUpgradeVersionConflict", re.IGNORECASE)


def play_wear_refusal(track, error):
    """A clear error when Play refuses the Wear OS bundle or track because the
    form factor (or the named track) is not set up in Play Console."""
    if error.status == 404 or re.search(r"form.?factor|wear|track", error.message, re.IGNORECASE):
        return RuntimeError(f"Google Play refused the Wear OS release on {track} (HTTP {error.status}: "
                            f"{error.message}). {PLAY_WEAR_HELP}")
    return error


def upload_play_wear(info, call=play_call, track=None):
    """The Wear OS bundle, in its own edit after the phone's: upload it, put
    exactly its versionCode on the PLAY_WEAR_TRACK form-factor track (creating
    the track's first release when it has none), commit. Unset: skipped with a
    warning. A versionCode Play has already seen on that track is a no-op."""
    track = play_wear_track(track)
    code = str(info["wear_version_code"])
    if track is None:
        message = ("PLAY_WEAR_TRACK is unset, so the Wear OS app was built and verified but NOT uploaded to Google "
                   "Play. " + PLAY_WEAR_HELP)
        print(f"::warning title=Wear OS app not uploaded::{message}", flush=True)
        job_summary(["### Wear OS app", "**Wear OS app: skipped (PLAY_WEAR_TRACK unset).**", message])
        return "skipped"
    require_secrets(PLAY_STORE_SECRETS, "Google Play Wear OS upload")
    aab = ROOT / WEAR_STORE_OUTPUT
    if aab.is_symlink() or not aab.is_file():
        raise RuntimeError(f"Wear OS AAB missing: {WEAR_STORE_OUTPUT}; run release-store-build first")
    token = play_service_token()
    package = IOS_BUNDLE_ID
    base = f"{PLAY_API}/{package}/edits"
    wear = {**info, "version_code": int(code)}
    edit = call(token, "POST", base, body={})["id"]
    committed = False
    try:
        try:
            uploaded = call(token, "POST", f"{PLAY_UPLOAD_API}/{package}/edits/{edit}/bundles?uploadType=media",
                            data=aab.read_bytes(), content_type="application/octet-stream", timeout=1800)
        except PlayError as error:
            if not PLAY_VERSION_USED.search(error.message):
                raise play_wear_refusal(track, error) from None
            try:
                current = call(token, "GET", f"{base}/{edit}/tracks/{play_track_path(track)}")
            except PlayError as lookup:
                if lookup.status != 404:
                    raise play_wear_refusal(track, lookup) from None
                current = {}
            if code not in play_codes(current):
                raise RuntimeError(f"Wear OS versionCode {code} was already used on Play but is not on the {track} "
                                   "track; move it in Play Console, or bump Dioxus.toml build") from None
            job_summary(["### Wear OS app", f"Wear OS app: already on {track} (versionCode {code})."])
            return "already-uploaded"
        if str(uploaded.get("versionCode")) != code:
            raise RuntimeError(f"Play reports Wear OS versionCode {uploaded.get('versionCode')}, expected {code}")
        try:
            status = play_set_track(call, token, f"{base}/{edit}", track, wear,
                                    release_notes(info["tag"], PLAY_NOTES_LIMIT))
        except PlayError as error:
            raise play_wear_refusal(track, error) from None
        committed = True
    finally:
        if not committed:
            try:
                call(token, "DELETE", f"{base}/{edit}")
            except PlayError:
                pass
    job_summary(["### Wear OS app", f"**Wear OS app: uploaded to {track} (versionCode {code})** as a {status} release"
                 + (". Roll it out from Play Console." if status == "draft" else ".")])
    return "uploaded"


def promote_play(info, from_track, to_track, call=play_call):
    """Put the versionCode already on from_track on a later testing track
    (internal -> alpha -> beta). Never production; the source track is kept."""
    source, target = play_track(from_track), play_track(to_track)
    if PLAY_TRACKS.index(source) >= PLAY_TRACKS.index(target):
        raise RuntimeError(f"Promotion goes {' -> '.join(PLAY_TRACKS)}; {source} -> {target} is not a promotion")
    require_secrets(PLAY_STORE_SECRETS, "Google Play track promotion")
    token = play_service_token()
    base = f"{PLAY_API}/{IOS_BUNDLE_ID}/edits"
    code = str(info["version_code"])
    edit = call(token, "POST", base, body={})["id"]
    committed = False
    try:
        if code not in play_codes(call(token, "GET", f"{base}/{edit}/tracks/{source}")):
            raise RuntimeError(f"versionCode {code} ({info['tag']}) is not on the {source} track")
        if code in play_codes(call(token, "GET", f"{base}/{edit}/tracks/{target}")):
            job_summary(["### Google Play", f"versionCode {code} is already on the {target} track."])
            return "already-promoted"
        status = play_set_track(call, token, f"{base}/{edit}", target, info,
                                release_notes(info["tag"], PLAY_NOTES_LIMIT))
        committed = True
    finally:
        if not committed:
            try:
                call(token, "DELETE", f"{base}/{edit}")
            except PlayError:
                pass
    job_summary(["### Google Play", f"Promoted versionCode {code} ({info['name']}) from {source} to "
                 f"**{target}** as a {status} release. Production is never touched."])
    return "promoted"


def store_upload(name, tag):
    info = release_version(tag)
    if name == "ios":
        groups = testflight_groups()
        outcome = upload_testflight(info)
        if groups:
            testflight_distribute(info, groups, AppStoreConnect(*asc_credentials()))
        return outcome
    if name == "android":
        outcome = upload_play(info)
        try:
            upload_play_wear(info)
        except RuntimeError as error:
            raise RuntimeError(f"The phone app is on Google Play ({outcome}), but the Wear OS upload failed: "
                               f"{error}") from None
        return outcome
    raise RuntimeError(f"{name} is not a store target")


def store_promote(name, tag):
    """promote.yml: move an existing release between testing tracks/groups."""
    info = release_version(tag)
    if name == "ios":
        groups = testflight_groups()
        if not groups:
            raise RuntimeError("TESTFLIGHT_GROUPS names no beta group to add the build to")
        return testflight_distribute(info, groups, AppStoreConnect(*asc_credentials()), timeout=10 * 60)
    if name == "android":
        return promote_play(info, os.environ.get("PLAY_PROMOTE_FROM", ""), os.environ.get("PLAY_TRACK", ""))
    raise RuntimeError(f"{name} is not a store target")
