"""The watch reaches a station with a self-signed certificate only with the
phone's own trust for that station (docs/watch-companion.md "Station
trust"): a pinned leaf SHA-256 (`station.tls_sha256`) or, without one, the
phone's skip-TLS setting (`station.skip_tls`), each for that host only. The
decision itself is unit-tested in both watch cores against the
`tile_sources.trust` vectors and in Rust (`station_trust.rs`); these checks
pin that the apps use it and never turn validation off globally.
"""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APPLE = ROOT / "watch/apple/GS26Watch"
WEAR = ROOT / "watch/wear/app/src/main/kotlin/com/ubseds/gs26/wear"
COMPANION = ROOT / "src/telemetry_dashboard/watch_companion"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


class AppleTrust(unittest.TestCase):
    def test_challenges_go_through_the_station_rules(self):
        direct = read(APPLE / "DirectLink.swift")
        delegate = direct[direct.index("final class TrustDelegate"):direct.index("enum Keychain")]
        self.assertIn("StationTrust.decide(rules, host: space.host, port: space.port, presentedSHA256: presented)", delegate)
        self.assertIn("SHA256.hash(data: der)", delegate)
        self.assertIn("SecTrustCopyCertificateChain(trust)", delegate)
        # Exactly one place accepts a certificate, under `.accept`; a pinned
        # mismatch cancels; everything else is the system's default.
        self.assertEqual(delegate.count(".useCredential"), 1)
        self.assertIn("case .accept:\n            completionHandler(.useCredential", delegate)
        self.assertIn("case .reject:", delegate)
        self.assertIn(".cancelAuthenticationChallenge", delegate)
        self.assertIn("case .systemDefault:\n            completionHandler(.performDefaultHandling, nil)", delegate)
        self.assertNotIn("insecureHost", direct)
        self.assertNotIn("insecureHost", read(APPLE / "VoiceSession.swift"))
        # The tile request uses the tile source's rule and reports a
        # certificate failure as its own reason.
        tile = direct[direct.index("func fetchTile("):direct.index("// MARK: Actions")]
        self.assertIn("trust.tileRule = source.trust", tile)
        self.assertIn("untrusted: error.map { Self.isCertificateFailure($0) } ?? false", tile)


class WearTrust(unittest.TestCase):
    def test_pinning_trust_manager_scoped_to_the_host(self):
        direct = read(WEAR / "DirectLink.kt")
        self.assertNotIn("trustThisStation", direct)
        apply = direct[direct.index("private fun applyStationTrust("):direct.index("private fun isPinRefusal(")]
        self.assertIn("if (host != rule.host || port != rule.port) return", apply)
        self.assertIn("StationTls.trustManager(rule, host, port, StationTls.systemTrustManager())", apply)
        tls = read(ROOT / "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core/StationTls.kt")
        self.assertIn("rule.decide(host, port, presented)", tls)
        self.assertIn("TrustDecision.REJECT -> throw CertificateException(", tls)
        self.assertIn("TrustDecision.SYSTEM_DEFAULT -> system.checkServerTrusted(chain, authType)", tls)
        # Only the connection gets the factory; nothing global.
        self.assertNotIn("HttpsURLConnection.setDefault", direct)
        self.assertIn("applyStationTrust(this, source.trust)", direct)
        self.assertIn("untrusted = true", direct)


class PhoneSnapshot(unittest.TestCase):
    def test_snapshot_carries_only_the_fingerprint_or_the_skip(self):
        protocol = read(COMPANION / "protocol.rs")
        station = protocol[protocol.index("pub struct Station {"):]
        station = station[:station.index("\n}\n")]
        self.assertIn("pub tls_sha256: String,", station)
        self.assertIn("pub skip_tls: bool,", station)
        for secret in ("token", "password", "cookie"):
            self.assertNotIn(secret, re.sub(r"///.*", "", station).lower(), secret)
        trust = read(COMPANION / "station_trust.rs")
        self.assertIn("persisted_skip_tls_for_base_for_native_io(base)", trust)
        self.assertIn("fetch_station_certificate(&station)", trust)

    def test_saved_positions_are_not_in_the_name(self):
        snapshot = read(COMPANION / "snapshot.rs")
        self.assertNotIn('format!("{label} (saved)")', snapshot)
        self.assertNotIn("(saved)", snapshot)


if __name__ == "__main__":
    unittest.main()
