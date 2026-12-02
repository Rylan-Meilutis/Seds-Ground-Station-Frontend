"""Device discovery, selection and command lines for the watch deploy actions
(watchos_deploy, watchos_sim_deploy, wearos_deploy, wearos_sim_deploy).

Pure helpers: nothing here runs a process. build.py runs the commands and
feeds the tool output back in, so the parsing and the error messages are
testable on any host."""
from dataclasses import dataclass
import json
from pathlib import Path
import plistlib
import re
import shlex

WATCH_BUNDLE_SUFFIX = ".watchkitapp"


class WatchDeployError(RuntimeError):
    """A deploy precondition failed; the message says what to do."""


# ---------------------------------------------------------------------------
# Apple Watch (physical): xcrun devicectl
# ---------------------------------------------------------------------------

@dataclass(frozen=True)
class AppleDevice:
    identifier: str          # CoreDevice identifier, what --device takes
    name: str
    kind: str                # "watch", "phone", "pad" or "other"
    udid: str = ""           # hardware UDID (what provisioning profiles list)
    model: str = ""
    os_version: str = ""
    developer_mode: str = ""  # "enabled", "disabled" or "" (unknown)
    tunnel_state: str = ""    # "connected", "disconnected", "unavailable", ...
    pairing_state: str = ""

    def label(self):
        extra = ", ".join(x for x in (self.model, self.os_version and f"OS {self.os_version}") if x)
        ids = self.identifier + (f"; UDID {self.udid}" if self.udid and self.udid != self.identifier else "")
        return f"{self.name} ({extra}; {ids})" if extra else f"{self.name} ({ids})"


def devicectl_list_command(json_path):
    return ["xcrun", "devicectl", "list", "devices", "--json-output", str(json_path)]


def _apple_kind(*values):
    text = " ".join(str(v) for v in values if v).lower()
    if "watch" in text: return "watch"
    if "ipad" in text: return "pad"
    if "iphone" in text or re.search(r"\bios\b", text): return "phone"
    return "other"


def parse_devicectl_json(text):
    """Devices from `xcrun devicectl list devices --json-output <file>`."""
    try:
        data = json.loads(text)
    except ValueError as error:
        raise WatchDeployError(f"Could not read the devicectl device list: {error}") from error
    devices = []
    for raw in ((data.get("result") or {}).get("devices") or []):
        hardware = raw.get("hardwareProperties") or {}
        props = raw.get("deviceProperties") or {}
        connection = raw.get("connectionProperties") or {}
        if hardware.get("reality") == "virtual":
            continue
        devices.append(AppleDevice(
            identifier=str(raw.get("identifier", "")),
            name=str(props.get("name") or hardware.get("marketingName") or "Apple device"),
            kind=_apple_kind(hardware.get("deviceType"), hardware.get("platform"), hardware.get("productType")),
            udid=str(hardware.get("udid", "")),
            model=str(hardware.get("marketingName") or hardware.get("productType") or ""),
            os_version=str(props.get("osVersionNumber", "")),
            developer_mode=str(props.get("developerModeStatus", "")),
            tunnel_state=str(connection.get("tunnelState", "")),
            pairing_state=str(connection.get("pairingState", "")),
        ))
    return devices


def parse_devicectl_table(text):
    """Fallback for the plain `xcrun devicectl list devices` table
    (Name, Hostname, Identifier, State, Model)."""
    devices = []
    uuid = re.compile(r"\s([0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12})\s+(.*)$")
    for line in text.splitlines():
        match = uuid.search(line)
        if not match or line.lstrip().startswith(("Name", "-")):
            continue
        head = line[:match.start()].rstrip()
        # Name and hostname are separated by two or more spaces.
        name = re.split(r"\s{2,}", head.strip())[0]
        rest = re.split(r"\s{2,}", match.group(2).strip())
        state = rest[0] if rest else ""
        model = rest[1] if len(rest) > 1 else ""
        devices.append(AppleDevice(identifier=match.group(1), name=name, kind=_apple_kind(model, name),
                                   model=model, tunnel_state=state.lower()))
    return devices


def _matches(device, wanted):
    wanted = wanted.strip().lower()
    return wanted in {device.identifier.lower(), device.udid.lower(), device.name.lower()}


def select_apple_watch(devices, wanted=None):
    """The Apple Watch to install on. `wanted` is a name, UDID or CoreDevice
    identifier (the watch=... option)."""
    watches = [d for d in devices if d.kind == "watch"]
    if wanted:
        chosen = [d for d in watches if _matches(d, wanted)]
        if not chosen:
            other = [d for d in devices if _matches(d, wanted)]
            if other:
                raise WatchDeployError(f"watch={wanted} is {other[0].label()}, not an Apple Watch.")
            raise WatchDeployError(f"No Apple Watch matches watch={wanted}. " + _watch_list_hint(watches))
        watch = chosen[0]
    elif not watches:
        raise WatchDeployError(
            "No paired Apple Watch is visible to Xcode (xcrun devicectl list devices).\n"
            "  - Pair the watch with the iPhone in the iPhone's Watch app.\n"
            "  - Connect the iPhone to this Mac (USB or same Wi-Fi) and trust the Mac on it.\n"
            "  - Unlock the watch, put it on its charger near the iPhone, and open Xcode >\n"
            "    Window > Devices and Simulators once so Xcode prepares the watch for development.\n"
            "  - To install through the iPhone instead (Watch app > Available Apps), rerun as\n"
            "    `watchos_deploy with_ios watch=skip` (installs the phone app too).")
    elif len(watches) > 1:
        raise WatchDeployError("Several Apple Watches are visible; choose one with watch=<name|udid|identifier>.\n"
                               + _watch_list_hint(watches))
    else:
        watch = watches[0]
    if watch.developer_mode == "disabled":
        raise WatchDeployError(
            f"Developer Mode is off on {watch.name}. On the watch: Settings > Privacy & Security >\n"
            "  Developer Mode > On, restart it and confirm. (If the switch is missing, open Xcode >\n"
            "  Window > Devices and Simulators with the watch unlocked and on its charger first.)")
    return watch


def _watch_list_hint(watches):
    if not watches:
        return "devicectl lists no Apple Watch."
    return "Visible watches:\n" + "\n".join(f"  {w.label()}" for w in watches)


def devicectl_install_command(device_identifier, app):
    return ["xcrun", "devicectl", "device", "install", "app", "--device", device_identifier, str(app)]


def watch_unreachable_note(watch):
    # "disconnected" is normal for an idle watch: devicectl connects on demand.
    if watch.tunnel_state != "unavailable":
        return None
    return (f"{watch.name} is unavailable to Xcode; the direct install may fail. Unlock the watch,\n"
            "  keep it on its charger next to the iPhone, and keep the Mac, iPhone and watch on the same Wi-Fi.")


def watch_install_failure_help(watch):
    """Why a direct (watch-only) devicectl install may have failed and what to
    try next, including the install-through-the-iPhone fallback."""
    note = watch_unreachable_note(watch)
    return (
        f"Installing the watch app directly on {watch.name} failed (xcrun devicectl device install app).\n"
        + (f"  {note}\n" if note else "")
        + "  - Keep the watch unlocked and on its charger, next to the iPhone, until the install finishes.\n"
        "  - Check Developer Mode is on: on the watch, Settings > Privacy & Security > Developer Mode.\n"
        "  - Check the watch shows up (and is not still \"preparing\") in Xcode > Window > Devices and\n"
        "    Simulators; `xcrun devicectl list devices` should list it as available.\n"
        "  - Keep the Mac, iPhone and watch on the same Wi-Fi, then rerun.\n"
        "  Fallback: `watchos_deploy with_ios` installs the phone app instead and lets the iPhone\n"
        "  deliver the watch app embedded in it (the companion install), then waits for it.")


def watch_manual_install_instructions(phone_bundle_id):
    return (
        "Install the watch app from the iPhone:\n"
        "  1. Open the Watch app on the iPhone > My Watch.\n"
        f"  2. Scroll to Available Apps and tap Install next to GS26 ({phone_bundle_id}).\n"
        "     (With My Watch > General > Automatic App Install on, it installs by itself\n"
        "     a minute or two after the phone app.)\n"
        "  3. Keep the watch unlocked and on its charger until the install finishes.")


def check_watch_app_bundle(watch_app, phone_bundle_id):
    """The embedded watch app must be <phone id>.watchkitapp and name the
    phone app as its companion, or iOS refuses to pair them."""
    info_path = Path(watch_app) / "Info.plist"
    if not info_path.is_file():
        raise WatchDeployError(f"Watch app has no Info.plist: {info_path}")
    with info_path.open("rb") as f:
        info = plistlib.load(f)
    expected = phone_bundle_id + WATCH_BUNDLE_SUFFIX
    actual = info.get("CFBundleIdentifier")
    if actual != expected:
        raise WatchDeployError(
            f"Watch app bundle id is {actual!r}, expected {expected!r} (the phone app's id + {WATCH_BUNDLE_SUFFIX}).\n"
            "  Fix PRODUCT_BUNDLE_IDENTIFIER in watch/apple/project.yml or bundle.identifier in Dioxus.toml.")
    companion = info.get("WKCompanionAppBundleIdentifier")
    if companion != phone_bundle_id:
        raise WatchDeployError(
            f"Watch app WKCompanionAppBundleIdentifier is {companion!r}, expected {phone_bundle_id!r}\n"
            "  (watch/apple/GS26Watch/Info.plist).")
    return expected


def development_profile_problem(profile_info, bundle_id, matches_bundle, device_udid=None):
    """Why a decoded profile cannot dev-sign `bundle_id` (None when it can).
    `matches_bundle` is build.py's _profile_matches_bundle."""
    if not matches_bundle(profile_info, bundle_id):
        app_id = (profile_info.get("Entitlements") or {}).get("application-identifier", "?")
        return f"is for {app_id}, not {bundle_id}"
    if (profile_info.get("Entitlements") or {}).get("get-task-allow") is not True:
        return "is not a development profile (get-task-allow is not true); refusing to deploy with it"
    devices = profile_info.get("ProvisionedDevices") or []
    if not devices:
        return "has no ProvisionedDevices"
    if device_udid and device_udid.lower() not in {str(d).lower() for d in devices}:
        return (f"does not list device {device_udid}; add the device in the Apple Developer portal\n"
                "  (Certificates, Identifiers & Profiles > Devices), regenerate the profile and download it again")
    return None


# ---------------------------------------------------------------------------
# Apple Watch simulator: xcrun simctl
# ---------------------------------------------------------------------------

def simulator_target_name(machine):
    """build_targets target for the host: watchos_sim on Apple silicon,
    watchos_sim_intel on Intel Macs."""
    return "watchos_sim_intel" if machine.lower() in {"x86_64", "amd64", "i386"} else "watchos_sim"


@dataclass(frozen=True)
class SimPair:
    pair_id: str
    phone_udid: str
    phone_name: str
    phone_state: str
    watch_udid: str
    watch_name: str
    watch_state: str
    state: str

    @property
    def active(self):
        return "active" in self.state and "inactive" not in self.state

    @property
    def connected(self):
        return "connected" in self.state and "disconnected" not in self.state


def parse_simctl_pairs(text):
    """Pairs from `xcrun simctl list pairs -j`."""
    try:
        data = json.loads(text)
    except ValueError as error:
        raise WatchDeployError(f"Could not read `simctl list pairs`: {error}") from error
    pairs = []
    for pair_id, raw in (data.get("pairs") or {}).items():
        phone, watch = raw.get("phone") or {}, raw.get("watch") or {}
        if not phone.get("udid") or not watch.get("udid"):
            continue
        pairs.append(SimPair(pair_id, str(phone["udid"]), str(phone.get("name", "")), str(phone.get("state", "")),
                             str(watch["udid"]), str(watch.get("name", "")), str(watch.get("state", "")),
                             str(raw.get("state", ""))))
    return pairs


def choose_sim_pair(pairs):
    """The pair to deploy to: the "(active, connected)" pair, else another
    active one, else the one with the most booted devices, else the first.
    Explicit, because simctl can list a second, disconnected pairing of the
    same two devices next to the live one."""
    def score(p):
        return (p.active and p.connected, p.active, (p.phone_state == "Booted") + (p.watch_state == "Booted"))
    return max(pairs, key=score) if pairs else None


def stale_sim_pairs(pairs, chosen):
    """Other pairs that reuse the chosen pair's iPhone or watch simulator:
    leftovers that can confuse which pairing appconduitd syncs. Reported,
    never removed automatically."""
    if chosen is None:
        return []
    return [p for p in pairs if p.pair_id != chosen.pair_id
            and (p.phone_udid in (chosen.phone_udid, chosen.watch_udid)
                 or p.watch_udid in (chosen.phone_udid, chosen.watch_udid))]


def stale_pair_warning(stale, chosen):
    lines = [f"Warning: {len(stale)} other simulator pairing(s) reuse {chosen.phone_name} / {chosen.watch_name}"
             f" (using {chosen.pair_id}, {chosen.state or 'state unknown'}):"]
    lines += [f"  {p.pair_id} {p.state}" for p in stale]
    lines.append("  Not removed automatically. If unused, remove with:")
    lines += [f"    xcrun simctl unpair {p.pair_id}" for p in stale]
    return "\n".join(lines)


def _version_key(text):
    return tuple(int(x) for x in re.findall(r"\d+", str(text)))


def choose_runtime(runtimes_json, platform_name):
    """Newest available runtime for "iOS" or "watchOS" from
    `xcrun simctl list runtimes -j`."""
    data = json.loads(runtimes_json)
    candidates = []
    for runtime in data.get("runtimes") or []:
        if runtime.get("isAvailable") is False:
            continue
        platform_value = runtime.get("platform") or str(runtime.get("name", "")).split(" ")[0]
        if platform_value != platform_name:
            continue
        candidates.append(runtime)
    if not candidates:
        raise WatchDeployError(
            f"No {platform_name} simulator runtime is installed. Install it in Xcode > Settings > Platforms\n"
            f"  (or: xcodebuild -downloadPlatform {platform_name}).")
    return max(candidates, key=lambda r: _version_key(r.get("version", "")))


def choose_device_type(runtime, family):
    """Newest device type of `family` ("iPhone" or "Apple Watch") the runtime
    supports."""
    types = [t for t in runtime.get("supportedDeviceTypes") or []
             if t.get("productFamily") == family or str(t.get("name", "")).startswith(family)]
    if not types:
        raise WatchDeployError(f"Runtime {runtime.get('name')} supports no {family} simulator.")
    return types[-1]


def simctl_create_pair_commands(phone_type, phone_runtime, watch_type, watch_runtime):
    return (["xcrun", "simctl", "create", "GS26 iPhone", phone_type, phone_runtime],
            ["xcrun", "simctl", "create", "GS26 Apple Watch", watch_type, watch_runtime])


# ---------------------------------------------------------------------------
# Companion install (with_ios): the iPhone delivers the embedded watch app
# ---------------------------------------------------------------------------
# with_ios installs only the phone app. Its appconduitd then installs the
# Watch/GS26Watch.app it embeds on the paired watch. A direct watch install at
# the same time races that companion install: appconduitd later fails its own
# copy (ACXErrorDomain 12), marks the watch app not installed and
# WatchConnectivity reports appInstalled = NO. So the deploy first only waits
# for and verifies the companion install. On the simulator, a companion install
# that has not landed by the timeout (or that simctl listapps does not confirm)
# falls back to a direct `simctl install`, and the deploy succeeds only once
# listapps reports the build just made; on a device a timeout stops the deploy.

@dataclass(frozen=True)
class BundleVersion:
    short: str          # CFBundleShortVersionString, e.g. "0.4.0"
    build: str          # CFBundleVersion, e.g. "44"
    executable_sha256: str = ""  # when the bundle is readable (simulator)

    def same_release(self, other):
        return other is not None and (self.short, self.build) == (other.short, other.build)

    def matches(self, other):
        """Same version and build and, when both sides know it, the same
        main executable (dev builds keep one version/build across rebuilds)."""
        if not self.same_release(other):
            return False
        if self.executable_sha256 and other.executable_sha256:
            return self.executable_sha256 == other.executable_sha256
        return True

    def label(self):
        return f"{self.short or '?'} ({self.build or '?'})"


def read_bundle_version(app, *, with_hash=False):
    """Version of an .app bundle on disk; None without a readable Info.plist."""
    import hashlib
    info_path = Path(app) / "Info.plist"
    try:
        with info_path.open("rb") as f:
            info = plistlib.load(f)
    except (OSError, plistlib.InvalidFileException, ValueError):
        return None
    digest = ""
    executable = info.get("CFBundleExecutable")
    if with_hash and executable:
        try:
            digest = hashlib.sha256((Path(app) / str(executable)).read_bytes()).hexdigest()
        except OSError:
            digest = ""
    return BundleVersion(str(info.get("CFBundleShortVersionString", "")), str(info.get("CFBundleVersion", "")),
                         digest)


def embedded_watch_app(phone_app, watch_app_name):
    return Path(phone_app) / "Watch" / watch_app_name


def simctl_app_container_command(udid, bundle_id):
    return ["xcrun", "simctl", "get_app_container", udid, bundle_id, "app"]


def devicectl_apps_command(device_identifier, bundle_id, json_path):
    return ["xcrun", "devicectl", "device", "info", "apps", "--device", device_identifier,
            "--bundle-id", bundle_id, "--json-output", str(json_path)]


def parse_devicectl_apps(text, bundle_id):
    """Version of `bundle_id` from `xcrun devicectl device info apps
    --json-output`; None when it is not installed."""
    try:
        data = json.loads(text)
    except ValueError:
        return None
    for app in (data.get("result") or {}).get("apps") or []:
        if app.get("bundleIdentifier") != bundle_id:
            continue
        short = app.get("version") or app.get("bundleShortVersion") or app.get("CFBundleShortVersionString") or ""
        build = app.get("bundleVersion") or app.get("CFBundleVersion") or ""
        return BundleVersion(str(short), str(build))
    return None


def appconduitd_log_command(phone_udid, last="15m"):
    return ["xcrun", "simctl", "spawn", phone_udid, "log", "show", "--predicate", 'process == "appconduitd"',
            "--last", last, "--style", "compact"]


_LOG_ERROR = re.compile(r"\b(error|fault|fail(ed|ure)?)\b|ACXErrorDomain|^\S+\s+\S+\s+(E|Er|Fa|Ft)\s", re.IGNORECASE)


def appconduitd_errors(log_text, limit=20):
    """The last `limit` error lines of an appconduitd `log show`."""
    lines = [line.rstrip() for line in log_text.splitlines() if line.strip() and _LOG_ERROR.search(line)]
    return lines[-limit:]


def acx_error(errors):
    """The last ACXErrorDomain error among appconduitd error lines, from its
    "Error Domain=" (or "ACXErrorDomain") on; else the last error line; None
    when there is none."""
    for line in reversed(errors):
        for marker in ("Error Domain=ACXErrorDomain", "ACXErrorDomain"):
            at = line.find(marker)
            if at >= 0:
                return line[at:]
    return errors[-1] if errors else None


def simctl_listapps_command(udid):
    return ["xcrun", "simctl", "listapps", udid]


class _OpenStepParser:
    """`xcrun simctl listapps` prints an old-style (OpenStep) property list:
    { key = value; }, ( a, b ), quoted or bare strings."""
    _BARE = re.compile(r"[A-Za-z0-9_$+/:.\-]+")

    def __init__(self, text):
        self.text, self.at = text, 0

    def _skip(self):
        while self.at < len(self.text):
            if self.text[self.at].isspace():
                self.at += 1
            elif self.text.startswith("//", self.at):
                end = self.text.find("\n", self.at)
                self.at = len(self.text) if end < 0 else end
            elif self.text.startswith("/*", self.at):
                end = self.text.find("*/", self.at + 2)
                self.at = len(self.text) if end < 0 else end + 2
            else:
                return

    def _expect(self, char):
        self._skip()
        if self.text[self.at:self.at + 1] != char:
            raise ValueError(f"expected {char!r} at {self.at}")
        self.at += 1

    def value(self):
        self._skip()
        char = self.text[self.at:self.at + 1]
        if char == "{":
            self.at += 1
            out = {}
            while True:
                self._skip()
                if self.text[self.at:self.at + 1] == "}":
                    self.at += 1
                    return out
                key = self.value()
                self._expect("=")
                out[key] = self.value()
                self._expect(";")
        if char == "(":
            self.at += 1
            out = []
            while True:
                self._skip()
                if self.text[self.at:self.at + 1] == ")":
                    self.at += 1
                    return out
                out.append(self.value())
                self._skip()
                if self.text[self.at:self.at + 1] == ",":
                    self.at += 1
        if char == '"':
            self.at += 1
            out = []
            while self.at < len(self.text) and self.text[self.at] != '"':
                if self.text[self.at] == "\\" and self.at + 1 < len(self.text):
                    self.at += 1
                    out.append({"n": "\n", "t": "\t"}.get(self.text[self.at], self.text[self.at]))
                else:
                    out.append(self.text[self.at])
                self.at += 1
            self._expect('"')
            return "".join(out)
        if char == "<":
            end = self.text.find(">", self.at)
            if end < 0:
                raise ValueError("unterminated data")
            out, self.at = self.text[self.at:end + 1], end + 1
            return out
        match = self._BARE.match(self.text, self.at)
        if not match:
            raise ValueError(f"unexpected {char!r} at {self.at}")
        self.at = match.end()
        return match.group(0)


def parse_simctl_listapps(text):
    """{bundle id: entry} from `xcrun simctl listapps <udid>`; None when the
    output cannot be parsed."""
    try:
        data = _OpenStepParser(text).value()
    except (ValueError, IndexError):
        return None
    return data if isinstance(data, dict) else None


def listapps_bundle_version(apps, bundle_id):
    """Version of `bundle_id` as the simulator has it registered: its
    `simctl listapps` entry's CFBundleShortVersionString/CFBundleVersion,
    and the version and executable hash of the bundle at its Path. None when
    it is not registered. A registered build that differs from the bundle on
    disk wins: the registered one is what runs."""
    entry = (apps or {}).get(bundle_id)
    if not isinstance(entry, dict):
        return None
    short = str(entry.get("CFBundleShortVersionString") or "")
    build = str(entry.get("CFBundleVersion") or "")
    path = str(entry.get("Path") or "")
    if not path and str(entry.get("Bundle") or "").startswith("file://"):
        from urllib.parse import unquote, urlparse
        path = unquote(urlparse(str(entry["Bundle"])).path)
    disk = read_bundle_version(Path(path), with_hash=True) if path else None
    if disk is None:
        return BundleVersion(short, build)
    if (build and build != disk.build) or (short and short != disk.short):
        return BundleVersion(short or disk.short, build or disk.build)
    return disk


def installed_matches(expected, found):
    """The registered app is the one just built: same build, same version
    when listapps names one, same executable when both hashes are known."""
    if found is None or not found.build or found.build != expected.build:
        return False
    if found.short and found.short != expected.short:
        return False
    if expected.executable_sha256 and found.executable_sha256:
        return expected.executable_sha256 == found.executable_sha256
    return True


def wait_for(probe, *, timeout, interval, sleep, clock):
    """Calls probe() until it returns a truthy value or `timeout` seconds
    pass; returns the last result (None/False on timeout)."""
    deadline = clock() + timeout
    while True:
        result = probe()
        if result or clock() >= deadline:
            return result
        sleep(max(0.0, min(interval, deadline - clock())))


def _version_text(found):
    return found.label() if found else "not installed"


def _appconduitd_lines(errors):
    if not errors:
        return ["  appconduitd logged no errors in the last 15 min."]
    lines = []
    acx = acx_error(errors)
    if acx:
        lines.append(f"  appconduitd error: {acx}")
    lines.append("  appconduitd error lines (last 15 min):")
    lines += [f"    {line}" for line in errors]
    return lines


def _sim_inspect_lines(phone_udid, watch_udid, watch_bundle_id):
    return [
        "  Inspect:",
        f"    xcrun simctl spawn {phone_udid} log show --predicate 'process == \"appconduitd\"' --last 15m --style compact",
        f"    xcrun simctl listapps {watch_udid} | grep -A12 {watch_bundle_id}",
    ]


def sim_companion_not_landed(watch_udid, watch_bundle_id, expected, found, timeout, *, container=None):
    """Why the companion install counts as not landed. `container`: the
    version the app container showed when the wait itself matched (then
    listapps disagreed); None after a timeout."""
    if container is not None:
        return (f"The iPhone simulator's companion install of {watch_bundle_id} {expected.label()} did not land on\n"
                f"  the watch simulator {watch_udid}: its app container has {container.label()}, but simctl listapps\n"
                f"  reports {_version_text(found)}.")
    state = f"has {found.label()}" if found else "does not have it"
    return (f"The iPhone simulator's companion install did not deliver {watch_bundle_id} {expected.label()} to the watch\n"
            f"  simulator {watch_udid} within {int(timeout)} s (the watch {state}).")


def sim_direct_fallback_notice(why, watch_udid, watch_app, errors):
    return "\n".join([f"Warning: {why}", *_appconduitd_lines(errors),
                      "Falling back to a direct install of the watch app (the companion install did not land):",
                      f"  xcrun simctl install {watch_udid} {shlex.quote(str(watch_app))}"])


def sim_direct_install_failed_help(why, phone_udid, watch_udid, watch_bundle_id, expected, found, errors, returncode):
    return "\n".join([
        why,
        f"  The direct fallback install `xcrun simctl install {watch_udid} ...` failed too (exit {returncode}).",
        f"  Expected {watch_bundle_id} {expected.label()} on the watch; simctl listapps reports {_version_text(found)}.",
        *_appconduitd_lines(errors),
        *_sim_inspect_lines(phone_udid, watch_udid, watch_bundle_id),
        "  Then rerun `watchos_sim_deploy with_ios existing` (GS26_WATCH_COMPANION_TIMEOUT=<s> waits longer).",
    ])


def sim_install_mismatch_help(phone_udid, watch_udid, watch_bundle_id, expected, found, errors):
    return "\n".join([
        f"The watch simulator {watch_udid} does not have the watch app just built after the direct fallback install:",
        f"  expected {watch_bundle_id} {expected.label()}, simctl listapps reports {_version_text(found)}"
        + (" (same version and build, different executable)."
           if found and found.build == expected.build and found.short in ("", expected.short) else "."),
        *_appconduitd_lines(errors),
        *_sim_inspect_lines(phone_udid, watch_udid, watch_bundle_id),
        "  Then rerun `watchos_sim_deploy with_ios existing`.",
    ])


def device_companion_timeout_help(watch, watch_bundle_id, expected, found, timeout):
    state = f"reports {found.label()}" if found else "does not report it installed"
    return (
        f"The iPhone's companion install did not deliver {watch_bundle_id} {expected.label()} to {watch.name}\n"
        f"  within {int(timeout)} s ({watch.name} {state}). The watch app was NOT installed directly: that would\n"
        "  race appconduitd's own install.\n"
        "  - Keep the watch unlocked, on its charger and next to the iPhone; the install can take minutes.\n"
        "  - iPhone Watch app > My Watch > GS26 shows the install progress (or Available Apps > Install\n"
        "    when General > Automatic App Install is off).\n"
        "  - appconduitd errors: Console.app on the Mac > select the iPhone > Start streaming, search\n"
        "    `process:appconduitd`, filter Errors and Faults (ACXErrorDomain lines say why).\n"
        f"  - Check: xcrun devicectl device info apps --device {watch.identifier} --bundle-id {watch_bundle_id}\n"
        "  Then rerun `watchos_deploy with_ios existing` (GS26_WATCH_COMPANION_TIMEOUT=<s> waits longer).")


def sim_bundled_watch_mismatch_error(phone_udid, phone_bundle_id, bundled, building):
    return WatchDeployError(
        f"The iPhone simulator's {phone_bundle_id} embeds watch app {bundled.label()}, but this build is\n"
        f"  {building.label()}. Installing it directly would leave appconduitd a different embedded copy to\n"
        "  install, which competes with the direct install. Either:\n"
        "  - deploy both through the phone: python3 build.py watchos_sim_deploy with_ios, or\n"
        f"  - remove the phone app first: xcrun simctl uninstall {phone_udid} {phone_bundle_id}")


def device_phone_version_warning(phone_name, phone_bundle_id, phone_version, building):
    return (
        f"Warning: {phone_name} has {phone_bundle_id} {phone_version.label()}, this watch build is "
        f"{building.label()}.\n"
        "  The phone app's embedded watch app may be pushed back over the direct install by the iPhone's\n"
        "  companion install. Prefer `watchos_deploy with_ios` so both come from the same build.")


# ---------------------------------------------------------------------------
# Wear OS: adb
# ---------------------------------------------------------------------------

def parse_adb_devices(text):
    """(serial, state) for every line of `adb devices`."""
    rows = []
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith(("List of devices attached", "*")):
            continue
        parts = line.split()
        if len(parts) >= 2:
            rows.append((parts[0], parts[1]))
    return rows


def is_emulator_serial(serial):
    return serial.startswith("emulator-")


def is_watch_characteristics(value):
    return "watch" in {part.strip() for part in value.lower().split(",")}


def select_wear_serial(rows, characteristics, *, emulator, wanted=None):
    """The Wear OS device to install on.

    rows: parse_adb_devices output. characteristics: serial ->
    ro.build.characteristics for the rows in state "device". emulator: True
    for wearos_sim_deploy (emulators only), False for wearos_deploy (physical
    watches only)."""
    kind = "Wear OS emulator" if emulator else "Wear OS watch"
    if wanted:
        states = dict(rows)
        if wanted not in states:
            raise WatchDeployError(f"adb does not list serial={wanted}. Connected: "
                                   + (", ".join(f"{s} ({st})" for s, st in rows) or "none"))
        if states[wanted] != "device":
            raise WatchDeployError(_adb_state_hint(wanted, states[wanted]))
        if not is_watch_characteristics(characteristics.get(wanted, "")):
            raise WatchDeployError(f"serial={wanted} is not a Wear OS device "
                                   f"(ro.build.characteristics={characteristics.get(wanted, '')!r}).")
        return wanted
    watches = [s for s, st in rows if st == "device" and is_emulator_serial(s) == emulator
               and is_watch_characteristics(characteristics.get(s, ""))]
    if len(watches) == 1:
        return watches[0]
    if len(watches) > 1:
        raise WatchDeployError(f"Several {kind}s are connected ({', '.join(watches)}); choose one with serial=<serial>.")
    blocked = [(s, st) for s, st in rows if st != "device" and is_emulator_serial(s) == emulator]
    if blocked:
        raise WatchDeployError(_adb_state_hint(*blocked[0]))
    raise WatchDeployError(f"No {kind} found in `adb devices`.\n" + (
        "  Start a Wear OS AVD first (Android Studio > Device Manager, or `emulator -avd <name>`)."
        if emulator else adb_wifi_instructions()))


def _adb_state_hint(serial, state):
    if state == "unauthorized":
        return f"{serial} is unauthorized: accept the debugging prompt on the watch, then rerun."
    if state == "offline":
        return f"{serial} is offline: run `adb disconnect {serial}` and `adb connect <ip>:<port>` again."
    return f"{serial} is in adb state {state!r}, not ready for install."


def adb_wifi_instructions():
    return (
        "Connect the watch over Wi-Fi debugging:\n"
        "  1. On the watch: Settings > System > About > Versions, tap Build number 7 times.\n"
        "  2. Settings > Developer options: turn on ADB debugging and Wireless debugging\n"
        "     (watch and computer on the same Wi-Fi network).\n"
        "  3. Wireless debugging > Pair new device shows a pairing code and IP:port:\n"
        "       adb pair <ip>:<pairing-port>      # enter the pairing code\n"
        "  4. The Wireless debugging screen shows the connect IP:port:\n"
        "       adb connect <ip>:<port>\n"
        "  5. `adb devices` lists the watch; rerun this command (add serial=<ip>:<port> if several devices).")


def wear_avd_names(avd_names, avd_home):
    """The AVDs (from `emulator -list-avds`) whose config is a Wear OS image."""
    wear = []
    for name in avd_names:
        config = Path(avd_home) / f"{name}.avd" / "config.ini"
        try:
            text = config.read_text(encoding="utf-8", errors="replace").lower()
        except OSError:
            continue
        if "android-wear" in text or "wear" in re.findall(r"tag\.id\s*=\s*(\S+)", text):
            wear.append(name)
    return wear
