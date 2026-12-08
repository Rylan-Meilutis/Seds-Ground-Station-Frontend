"""The watch's direct link to a station with a self-signed certificate
(docs/watch-companion.md "Direct link"): the provisioning carries the pinned
leaf SHA-256 the phone read (`tls_sha256`), the watch accepts exactly that
certificate for the provisioned host whatever names it carries (the jupiter
test station's certificate does not name `jupiter`), provisionings are
ordered (`seq`), and a refusal by the station goes back to the phone
(`direct_rejected`). The decisions are unit-tested in both watch cores
(`provision_trust`, `provision_supersedes`, `direct_rejection` vectors) and
in Rust (`direct.rs`); these checks pin that the apps use them.
"""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APPLE = ROOT / "watch/apple/GS26Watch"
CORE = ROOT / "watch/apple/WatchCore/Sources/WatchCore"
WEAR = ROOT / "watch/wear/app/src/main/kotlin/com/ubseds/gs26/wear"
WEAR_CORE = ROOT / "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core"
COMPANION = ROOT / "src/telemetry_dashboard/watch_companion"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def between(text: str, start: str, end: str) -> str:
    return text[text.index(start):text.index(end, text.index(start))]


class ApplePinnedDirectLink(unittest.TestCase):
    def test_the_direct_link_uses_the_provisioned_pin(self):
        direct = read(APPLE / "DirectLink.swift")
        voice = read(APPLE / "VoiceSession.swift")
        # Never a rule built without the provisioning's pin.
        for source in (direct, voice):
            self.assertNotIn("sha256: nil", source)
        self.assertIn("trust.provisionRule = stored.trust", direct)
        self.assertIn("trust.provisionRule = next.configured ? next.trust : nil", direct)
        self.assertIn("trust.provisionRule = provision.trust", voice)
        model = read(CORE / "Direct.swift")
        self.assertIn('tlsSHA256 = "tls_sha256"', model)
        self.assertIn(
            "public var trust: StationTrust? { StationTrust.of(base: base, sha256: tlsSHA256, skipTLS: skipTLS) }",
            model,
        )
        tiles = read(CORE / "TileSources.swift")
        self.assertIn("tlsSHA256: provision.tlsSHA256)", tiles)

    def test_a_pin_match_is_accepted_whatever_the_name(self):
        # The rule compares the presented leaf hash only: no hostname, no
        # anchor; a pinned host never falls through to the system.
        tiles = read(CORE / "TileSources.swift")
        decide = between(tiles, "public func decide(host: String, port: Int, presentedSHA256: String?)", "/// The first rule")
        self.assertIn("if let sha256 {\n            return presentedSHA256?.lowercased() == sha256 ? .accept : .reject\n        }", decide)
        direct = read(APPLE / "DirectLink.swift")
        delegate = between(direct, "final class TrustDelegate", "enum Keychain")
        # The delegate decides from the pin alone: no SecTrust evaluation
        # whose hostname or anchor failure could override a pin match, and
        # an accepted certificate is used as is.
        self.assertNotRegex(delegate, r"SecTrustEvaluate")
        self.assertNotIn("SecPolicyCreateSSL", delegate)
        self.assertIn("case .accept:\n            completionHandler(.useCredential, URLCredential(trust: serverTrust))", delegate)
        accept = between(delegate, "case .accept:", "case .reject:")
        self.assertNotIn("performDefaultHandling", accept)

    def test_provisionings_are_ordered_and_refusals_reported(self):
        direct = read(APPLE / "DirectLink.swift")
        apply = between(direct, "func apply(provisionJSON json: String)", "// MARK: Polling")
        self.assertIn("guard next.supersedes(heldSeq: appliedSeq, heldRefused: heldRefused) else", apply)
        poll = between(direct, "private func poll(_ url: URL)", "// MARK: Map tiles")
        self.assertIn("directRejection(status: status, certificateRefused: false)", poll)
        self.assertIn("(error as? URLError)?.code == .cancelled", poll)
        self.assertIn("self.noteRefused(reason)", poll)
        link = read(APPLE / "PhoneLink.swift")
        self.assertIn("self?.send(.directRejected(reason: reason, seq: seq))\n", link)
        self.assertIn('case .directRejected: queued = "direct_rejected"', link)


class WearPinnedDirectLink(unittest.TestCase):
    def test_the_direct_link_uses_the_provisioned_pin(self):
        direct = read(WEAR / "DirectLink.kt")
        self.assertNotIn("StationTrust.of(p.base, null", direct)
        self.assertIn("applyStationTrust(this, p.trust)", direct)
        # The pinned (or skipped) host only: a self-signed certificate need not name it.
        apply = between(direct, "private fun applyStationTrust(", "private fun isPinRefusal(")
        self.assertIn("conn.hostnameVerifier = StationTls.hostnameVerifier(host)", apply)
        # The JVM core decides (StationTlsTest: the jupiter station's real
        # certificate is accepted for "jupiter" by its pin, refused without it).
        tls = read(WEAR_CORE / "StationTls.kt")
        self.assertIn("HostnameVerifier { name, _ -> name.equals(host, ignoreCase = true) }", tls)
        model = read(WEAR_CORE / "Direct.kt")
        self.assertIn('@SerialName("tls_sha256") val tlsSha256: String? = null', model)
        self.assertIn("val trust: StationTrust? get() = StationTrust.of(base, tlsSha256, skipTls)", model)
        voice = read(WEAR / "voice/VoiceEngine.kt")
        opener = between(voice, "private fun opener(p: DirectProvision)", "// --- Phone relay")
        self.assertIn("val rule = p.trust ?: return VoiceSocket.DefaultOpener", opener)
        self.assertIn("StationTls.trustManager(rule, host, port, StationTls.systemTrustManager())", opener)

    def test_provisionings_are_ordered_and_refusals_reported(self):
        direct = read(WEAR / "DirectLink.kt")
        self.assertIn("if (!next.supersedes(appliedSeq, heldRefused))", direct)
        self.assertIn("Direct.rejection(result.status, result.certificateRefused)?.let { noteRefused(it, p.seq) }", direct)
        link = read(WEAR / "PhoneLink.kt")
        self.assertIn("link.onRejected = { reason, seq -> send(Protocol.directRejectedMessage(reason, seq)) }", link)


class PhoneProvisioning(unittest.TestCase):
    def test_provisioning_carries_the_pin_and_a_seq(self):
        direct = read(COMPANION / "direct.rs")
        provision = between(direct, "pub struct Provision {", "\n}\n")
        self.assertIn("pub seq: u64,", provision)
        self.assertIn("pub tls_sha256: Option<String>,", provision)
        for secret in ("password", "cookie"):
            self.assertNotIn(secret, re.sub(r"///.*", "", provision).lower(), secret)
        companion = read(COMPANION / "mod.rs")
        send = between(companion, "fn send_provision(", "/// The watch reports")
        self.assertIn("direct::provision(held, pin.as_deref())", send)
        self.assertIn("direct::next_seq(state.sent_seq, super::current_wallclock_ms())", send)
        self.assertIn("station_trust::station_trust(base).tls_sha256", companion)

    def test_a_refusal_resends_or_reissues(self):
        publisher = read(COMPANION / "publisher.rs")
        self.assertIn("Some(WatchMessage::DirectRejected { reason, seq }) => {\n                    super::direct_rejected(&reason, seq);", publisher)
        companion = read(COMPANION / "mod.rs")
        rejected = between(companion, "pub(crate) fn direct_rejected(", "/// Issues, refreshes or drops")
        self.assertIn("direct::on_rejected(", rejected)
        self.assertIn("station_trust::read_again(&held.want.base);", rejected)
        # A refused token is dropped without a revoke (the station no longer knows it).
        reissue = between(rejected, "direct::Rejection::Reissue =>", "direct::Rejection::Ignore")
        self.assertNotIn("REVOKE_ENDPOINT", reissue)
        self.assertIn("state.held = None;", reissue)


if __name__ == "__main__":
    unittest.main()
