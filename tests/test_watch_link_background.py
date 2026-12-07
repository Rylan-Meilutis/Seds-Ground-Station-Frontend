"""Apple Watch link and voice keep-alive wiring (docs/watch-companion.md
"Rates" and "Voice").

Build 41 field report: the watch "randomly disconnects fairly frequently".
The watch told the phone it was in the background as soon as the wrist went
down (scene phase inactive), the phone dropped to its 30 s background rate,
and the 15 s link timeout flagged the link as lost. Voice could hang on a
half-open socket or a stopped audio engine with no error. No Swift toolchain
runs here, so these check the source wiring.
"""
from pathlib import Path
import plistlib
import unittest

ROOT = Path(__file__).resolve().parents[1]
WATCH = ROOT / "watch/apple/GS26Watch"


def read(name):
    return (WATCH / name).read_text(encoding="utf-8")


class WatchLinkKeepAlive(unittest.TestCase):
    def test_wrist_down_and_background_work_keep_the_link(self):
        root = read("RootView.swift")
        self.assertNotIn("setForeground(", root)
        self.assertIn("case .inactive: presence = .inactive", root)
        self.assertIn("link.setPresence(presence, backgroundWork: voice.joined || search.recording(link))", root)
        self.assertIn(".onChange(of: voice.joined) { syncPresence() }", root)
        link = read("PhoneLink.swift")
        self.assertIn("var linkAlive: Bool { presence != .background || backgroundWork }", link)
        self.assertIn("send(.activity(foreground: linkAlive, page: currentPage, app: Self.appInfo))", link)
        self.assertIn("direct.setActive(linkAlive, intervalMs: interval)", link)
        self.assertNotIn("private var foreground", link)

    def test_resume_shows_updating_not_lost(self):
        link = read("PhoneLink.swift")
        self.assertIn('StatusLine("Updating · last data', link)
        self.assertIn("resumeGraceMs", link)

    def test_watch_connectivity_background_deliveries_are_taken(self):
        app = read("GS26WatchApp.swift")
        self.assertIn(".backgroundTask(.watchConnectivity)", app)
        self.assertIn("finishBackgroundDelivery()", app)
        self.assertIn("hasContentPending", read("PhoneLink.swift"))

    def test_background_modes_for_voice(self):
        with (WATCH / "Info.plist").open("rb") as f:
            info = plistlib.load(f)
        for mode in ["audio", "voip"]:
            self.assertIn(mode, info["UIBackgroundModes"])


class WatchVoiceLiveness(unittest.TestCase):
    def setUp(self):
        self.voice = read("VoiceSession.swift")

    def test_a_silent_station_is_redialled(self):
        v = self.voice
        self.assertIn("private let silenceMs: Int64 = 12_000", v)
        self.assertIn("self?.checkSilence()", v)
        for fn in ["private func serverText(_ json: String) {", "private func serverFrame(_ data: Data) {"]:
            body = v[v.index(fn):]
            self.assertIn("lastHeardMs = currentTimeMs()", body.split("\n")[1], fn)
        lost = v[v.index("private func connectionLost() {"):]
        lost = lost[:lost.index("private func fail(")]
        self.assertIn("watchdogTimer?.invalidate()", lost[:lost.index("guard !userLeft")])
        # Cleared only on the redial path, so a refusal still closes the relay.
        self.assertLess(lost.index("transport = .none"), lost.index("attempts += 1"))
        self.assertGreater(lost.index("transport = .none"), lost.index("guard retryable("))

    def test_relay_failures_redial(self):
        v = self.voice
        self.assertEqual(v.count("!= true { relayUnavailable() }"), 2)
        self.assertIn("if !sent { relayUnavailable() }", v)

    def test_one_socket_and_audio_restarts(self):
        v = self.voice
        connect = v[v.index("private func connect() {"):]
        self.assertLess(connect.index("closeSocket()"), connect.index("let chosen = voiceTransport"))
        self.assertIn(".AVAudioEngineConfigurationChange", v)
        self.assertIn("AVAudioSession.interruptionNotification", v)
        activate = v[v.index("didActivate audioSession: AVAudioSession)"):]
        activate = activate[:activate.index("didDeactivate")]
        self.assertIn("if self.transport == .none, self.reconnectTimer == nil { self.connect() }", activate)



class WatchMapTileDelivery(unittest.TestCase):
    """Build 44: a reinstalled watch never got tiles again, and the phone
    logged "the watch app is not installed" next to bits that said it was
    (docs/watch-companion.md "Map background")."""

    def test_ios_resends_an_identical_manifest(self):
        bridge = (ROOT / "assets/WatchBridge.m").read_text(encoding="utf-8")
        start = bridge.index("- (void)setMapJSON:")
        body = bridge[start:bridge.index("\n}\n", start)]
        self.assertNotIn("isEqualToString", body)

    def test_the_phone_runs_a_round_on_a_report_or_a_link_change(self):
        publisher = (ROOT / "src/telemetry_dashboard/watch_companion/publisher.rs").read_text(encoding="utf-8")
        self.assertIn("super::map_sync::take_round_request()", publisher)
        self.assertIn("last_map_bits != Some(link.bits)", publisher)
        sync = (ROOT / "src/telemetry_dashboard/watch_companion/map_sync.rs").read_text(encoding="utf-8")
        self.assertIn("link_idle_reason(super::super::bridge::link_state())", sync)

    def test_both_watches_store_and_load_tiles_under_one_name(self):
        store = read("TileStore.swift")
        self.assertIn("MapTiles.fileName(for: key)", store)
        self.assertIn("MapTiles.key(forFileName: name)", store)
        cache = (ROOT / "watch/wear/app/src/main/kotlin/com/ubseds/gs26/wear/TileCache.kt").read_text(encoding="utf-8")
        self.assertIn("MapTiles.fileName(key)", cache)
        self.assertIn("MapTiles.keyOfFileName(name)", cache)


class DirectLinkProvisioningDelivery(unittest.TestCase):
    """Test station report: the phone held a watch token (the station logged
    it issued) but the watch said "Direct link not set up on the phone". The
    provisioning went out only with transferUserInfo, which can wait a long
    time and in the simulators may never arrive (docs/watch-companion.md
    "Direct link")."""

    def test_ios_sends_the_provisioning_live_while_reachable(self):
        bridge = (ROOT / "assets/WatchBridge.m").read_text(encoding="utf-8")
        start = bridge.index("- (void)flushProvision:")
        body = bridge[start:bridge.index("\n}\n", start)]
        self.assertIn("if (session.isReachable)", body)
        self.assertIn('sendMessage:@{@"gs26_direct" : provision}', body)
        # The queued copy stays, sent after the live one.
        self.assertLess(body.index("sendMessage:"), body.index('transferUserInfo:@{@"gs26_direct"'))

    def test_the_watch_applies_live_and_queued_provisioning_alike(self):
        link = read("PhoneLink.swift")
        live = link[link.index("didReceiveMessage message"):link.index("didReceiveUserInfo")]
        self.assertIn("message[directKey] as? String", live)
        self.assertIn('applyProvision(json, via: "live")', live)
        queued = link[link.index("didReceiveUserInfo"):]
        self.assertIn('applyProvision(json, via: "user info")', queued[:queued.index("didReceive file")])
        self.assertEqual(link.count("self.direct.apply(provisionJSON: json)"), 1)


if __name__ == "__main__":
    unittest.main()


class InstallStateIsNotTrustedAlone(unittest.TestCase):
    """A failed or late companion install makes iOS report the watch app as
    not installed while it runs: the phone keeps the link (bridge.rs
    InstallHold) and the iOS bridge keeps delivering."""

    def test_ios_bridge_publishes_and_provisions_without_the_installed_flag(self):
        bridge = (ROOT / "assets/WatchBridge.m").read_text(encoding="utf-8")
        publish = bridge[bridge.index("- (void)publish:"):bridge.index("- (void)setProvisionJSON:")]
        self.assertNotIn("!session.isWatchAppInstalled", publish)
        self.assertIn("if (!session.isPaired)", publish)
        provision = bridge[bridge.index("- (void)setProvisionJSON:"):bridge.index("#pragma mark Map background")]
        self.assertNotIn("isEqualToString", provision)
        self.assertNotIn("isWatchAppInstalled) {", provision)
        # A message from the watch delivers what waited.
        received = bridge[bridge.index("didReceiveUserInfo:"):]
        self.assertIn("flushWaiting:", received[:400])

    def test_ios_bridge_sends_map_tiles_without_the_installed_flag(self):
        """Gating the manifest and tile transfers on isWatchAppInstalled kept
        them on the phone whenever iOS misreported it (always in the
        simulators): the watch map stayed black (watch-feedback-7)."""
        bridge = (ROOT / "assets/WatchBridge.m").read_text(encoding="utf-8")
        can = bridge[bridge.index("- (BOOL)canTransfer:"):bridge.index("- (void)setMapJSON:")]
        self.assertNotIn("isWatchAppInstalled", can)
        self.assertIn("session.isPaired", can)
        # Anything from the watch delivers the manifest and tiles that waited.
        waiting = bridge[bridge.index("- (void)flushWaiting:"):]
        waiting = waiting[:waiting.index("@end")]
        for flush in ["flushPending", "flushProvision:", "flushMap:", "flushTiles:"]:
            self.assertIn(flush, waiting)
        self.assertGreaterEqual(bridge.count("[self flushWaiting:session]"), 3)

    def test_rust_holds_the_install_state_and_resends_provisioning(self):
        rust = (ROOT / "src/telemetry_dashboard/watch_companion/bridge.rs").read_text(encoding="utf-8")
        self.assertIn("pub struct InstallHold", rust)
        self.assertIn("Watch link lost, retrying", rust)
        self.assertIn("note_watch_heard()", rust[rust.index("pub fn take_incoming("):])
        publisher = (ROOT / "src/telemetry_dashboard/watch_companion/publisher.rs").read_text(encoding="utf-8")
        self.assertIn("super::provision_needed()", publisher)
