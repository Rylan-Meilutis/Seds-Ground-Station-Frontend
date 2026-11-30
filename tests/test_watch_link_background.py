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


if __name__ == "__main__":
    unittest.main()
