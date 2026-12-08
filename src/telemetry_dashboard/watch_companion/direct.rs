//! Direct watch link provisioning. iOS suspends the phone app in the
//! background, so the watch also reads the station itself. The phone gives
//! it what it needs over the watch transport's queued channels
//! (WatchConnectivity user info + application context; a Wear Data Layer
//! item), which arrive even while the phone app is suspended later:
//!
//! * the station address the phone uses;
//! * a scoped, revocable watch token issued by the GS for the signed-in
//!   account (`POST /api/auth/watch-token`). It reads `/api/watch/status`
//!   and sends only the actions configured on watch pages; the password is
//!   never copied.
//!
//! Signing out on the phone revokes the token on the GS (logout cascades)
//! and the watch is told to forget it; turning off "Direct link" revokes it
//! explicitly.
use serde::{Deserialize, Serialize};

pub const TOKEN_ENDPOINT: &str = "/api/auth/watch-token";
pub const REVOKE_ENDPOINT: &str = "/api/auth/watch-token/revoke";
/// Random id of this phone install, so a new token replaces this phone's
/// previous one on the GS without touching other phones' watches.
pub const DEVICE_ID_KEY: &str = "watch_direct_device_id_v1";
/// Reissue this long before the token expires.
pub const REFRESH_BEFORE_EXPIRY_MS: i64 = 3 * 24 * 3600 * 1000;
/// Wait between failed issue attempts.
pub const RETRY_MS: i64 = 60_000;

/// `POST /api/auth/watch-token` reply.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Grant {
    pub token: String,
    pub device_id: String,
    pub expires_at_ms: i64,
    #[serde(default)]
    pub commands: Vec<String>,
    /// The station granted voice chat (only with the voice transmit
    /// permission; older stations omit it).
    #[serde(default)]
    pub voice: bool,
}

#[derive(Serialize)]
pub struct IssueRequest<'a> {
    pub device_id: &'a str,
    pub commands: &'a [String],
    /// Ask for voice chat (watch voice page on).
    pub voice: bool,
}

#[derive(Serialize)]
pub struct RevokeRequest<'a> {
    pub device_id: &'a str,
}

/// What a token is wanted for. A change of station, account or the set of
/// page actions needs a new token.
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    /// `base|username`.
    pub account: String,
    pub base: String,
    pub username: String,
    pub station: String,
    pub skip_tls: bool,
    pub commands: Vec<String>,
    /// Voice chat wanted on the watch.
    pub voice: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub want: Want,
    pub grant: Grant,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Ask the GS for a (new) token.
    Issue,
    /// Nothing to do.
    Keep,
    /// No longer wanted: revoke on the GS when the session still allows it
    /// and tell the watch to forget the token.
    Drop,
}

/// Decides what to do about the watch token.
pub fn plan(
    held: Option<&Held>,
    want: Option<&Want>,
    now_ms: i64,
    last_failure_ms: Option<i64>,
) -> Step {
    let retry_ok = last_failure_ms.is_none_or(|t| now_ms.saturating_sub(t) >= RETRY_MS);
    match (held, want) {
        (None, None) => Step::Keep,
        (Some(_), None) => Step::Drop,
        (None, Some(_)) => {
            if retry_ok {
                Step::Issue
            } else {
                Step::Keep
            }
        }
        (Some(held), Some(want)) => {
            let stale = held.want != *want
                || held.grant.expires_at_ms.saturating_sub(now_ms) < REFRESH_BEFORE_EXPIRY_MS;
            if stale && retry_ok {
                Step::Issue
            } else {
                Step::Keep
            }
        }
    }
}

/// The phone → watch provisioning message (`type: direct`). Without a token
/// the watch deletes any it holds and stops polling the station.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Provision {
    pub v: u32,
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// Orders provisionings (wall-clock ms when sent, strictly increasing):
    /// the same provisioning travels live and queued, so an older copy can
    /// arrive after a newer one; the watch ignores one older than what it
    /// holds. 0 only before it is stamped ([`stamp`]).
    pub seq: u64,
    pub enabled: bool,
    /// Base URLs the watch may use, best first.
    pub addresses: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<i64>,
    pub username: String,
    pub station: String,
    /// The phone accepts this station's certificate without verification
    /// (its "skip TLS verification" setting); the watch does the same for
    /// these addresses only.
    pub skip_tls: bool,
    /// Lower-case hex SHA-256 of the station's leaf certificate, read by the
    /// phone when it skips verification for the station
    /// (`station_trust`): the watch then accepts exactly that certificate
    /// for these addresses, whatever names it carries (a self-signed
    /// station certificate rarely names the host the phone uses), instead
    /// of skipping verification. Absent while the phone has not read it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tls_sha256: Option<String>,
    /// Commands the token may send.
    pub commands: Vec<String>,
    /// The token may join voice chat (`/api/voice/ws`).
    pub voice: bool,
}

/// The provisioning for `held`, with the station certificate's fingerprint
/// `pin` when the phone knows it (only with a token). Not yet stamped.
pub fn provision(held: Option<&Held>, pin: Option<&str>) -> Provision {
    match held {
        Some(held) => Provision {
            v: super::protocol::PROTOCOL_VERSION,
            kind: "direct",
            seq: 0,
            enabled: true,
            addresses: vec![held.want.base.trim_end_matches('/').to_string()],
            token: Some(held.grant.token.clone()),
            expires_at_ms: Some(held.grant.expires_at_ms),
            username: held.want.username.clone(),
            station: held.want.station.clone(),
            skip_tls: held.want.skip_tls,
            tls_sha256: pin
                .filter(|p| super::station_trust::is_sha256_hex(p))
                .map(str::to_ascii_lowercase),
            commands: held.grant.commands.clone(),
            voice: held.grant.voice,
        },
        None => Provision {
            v: super::protocol::PROTOCOL_VERSION,
            kind: "direct",
            seq: 0,
            enabled: false,
            addresses: Vec::new(),
            token: None,
            expires_at_ms: None,
            username: String::new(),
            station: String::new(),
            skip_tls: false,
            tls_sha256: None,
            commands: Vec::new(),
            voice: false,
        },
    }
}

/// The next provisioning `seq`: the wall clock, but always above the last
/// one sent (a clock step back never makes a newer provisioning look older).
pub fn next_seq(last: u64, now_ms: i64) -> u64 {
    (now_ms.max(0) as u64).max(last.saturating_add(1))
}

/// What the phone does when the watch reports that the station refused its
/// direct link (`direct_rejected`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejection {
    /// The watch holds an older provisioning than the last one sent (a
    /// queued copy overtook a live one, or the newer one never arrived):
    /// send the current one again.
    Resend,
    /// The token the phone holds is refused: drop it (no revoke: the
    /// station no longer knows it) and issue a new one, which replaces it.
    Reissue,
    /// Nothing to do (no token, or a reissue just happened).
    Ignore,
}

/// Decides [`Rejection`]. `watch_seq`: the provisioning the watch holds
/// (None from a watch that does not send it); `sent_seq`: the last one
/// sent; `reissued_at_ms`: when a rejection last caused a reissue (at most
/// one per [`RETRY_MS`], so a station that refuses every token is not
/// asked for one every few seconds).
pub fn on_rejected(
    reason: &str,
    watch_seq: Option<u64>,
    sent_seq: Option<u64>,
    holds_token: bool,
    now_ms: i64,
    reissued_at_ms: Option<i64>,
) -> Rejection {
    if let (Some(watch), Some(sent)) = (watch_seq, sent_seq)
        && watch < sent
    {
        return Rejection::Resend;
    }
    if !holds_token {
        return Rejection::Ignore;
    }
    match reason {
        // The phone reads the certificate again; a new fingerprint changes
        // the provisioning, which then goes out by itself.
        "certificate" => Rejection::Resend,
        "token" if reissued_at_ms.is_none_or(|t| now_ms.saturating_sub(t) >= RETRY_MS) => {
            Rejection::Reissue
        }
        _ => Rejection::Ignore,
    }
}

/// A random id for this phone install (stable once stored).
pub fn new_device_id(random: u128) -> String {
    format!("phone-{random:032x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want(commands: &[&str]) -> Want {
        Want {
            account: "https://gs.local:3000|ada".into(),
            base: "https://gs.local:3000/".into(),
            username: "ada".into(),
            station: "GroundStation".into(),
            skip_tls: false,
            commands: commands.iter().map(|c| c.to_string()).collect(),
            voice: false,
        }
    }

    fn held(w: Want, expires_at_ms: i64) -> Held {
        Held {
            grant: Grant {
                token: "gsw1.abc".into(),
                device_id: "phone-1".into(),
                expires_at_ms,
                commands: w.commands.clone(),
                voice: w.voice,
            },
            want: w,
        }
    }

    const DAY: i64 = 24 * 3600 * 1000;

    #[test]
    fn issue_refresh_and_drop() {
        let now = 100 * DAY;
        assert_eq!(plan(None, None, now, None), Step::Keep);
        assert_eq!(plan(None, Some(&want(&[])), now, None), Step::Issue);
        // Failed recently: wait before retrying.
        assert_eq!(
            plan(None, Some(&want(&[])), now, Some(now - 1_000)),
            Step::Keep
        );
        assert_eq!(
            plan(None, Some(&want(&[])), now, Some(now - RETRY_MS)),
            Step::Issue
        );
        let h = held(want(&["Abort"]), now + 10 * DAY);
        assert_eq!(
            plan(Some(&h), Some(&want(&["Abort"])), now, None),
            Step::Keep
        );
        // Page actions changed: the token must carry the new set.
        assert_eq!(
            plan(Some(&h), Some(&want(&["Abort", "Dump"])), now, None),
            Step::Issue
        );
        // Another station or account.
        let mut other = want(&["Abort"]);
        other.account = "https://rrls.local:3000|ada".into();
        assert_eq!(plan(Some(&h), Some(&other), now, None), Step::Issue);
        // Voice switched on: the token must carry the voice grant.
        let mut voice = want(&["Abort"]);
        voice.voice = true;
        assert_eq!(plan(Some(&h), Some(&voice), now, None), Step::Issue);
        // Close to expiry.
        let expiring = held(want(&["Abort"]), now + 2 * DAY);
        assert_eq!(
            plan(Some(&expiring), Some(&want(&["Abort"])), now, None),
            Step::Issue
        );
        // Signed out, not eligible or direct link off.
        assert_eq!(plan(Some(&h), None, now, None), Step::Drop);
    }

    #[test]
    fn provisioning_carries_address_and_token_but_never_a_password() {
        let h = held(want(&["Abort"]), 5);
        let p = provision(Some(&h), None);
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["type"], "direct");
        assert_eq!(json["enabled"], true);
        assert_eq!(
            json["addresses"],
            serde_json::json!(["https://gs.local:3000"])
        );
        assert_eq!(json["token"], "gsw1.abc");
        assert_eq!(json["commands"], serde_json::json!(["Abort"]));
        assert_eq!(json["voice"], false);
        let mut w = want(&[]);
        w.voice = true;
        assert_eq!(
            serde_json::to_value(provision(Some(&held(w, 5)), None)).unwrap()["voice"],
            true
        );
        // An older station's grant has no voice field.
        let old: Grant =
            serde_json::from_str(r#"{"token":"gsw1.x","device_id":"p","expires_at_ms":1}"#)
                .unwrap();
        assert!(!old.voice);
        let text = json.to_string();
        assert!(!text.contains("password") && !text.contains("proof"));
        let off = serde_json::to_value(provision(None, Some(PIN))).unwrap();
        assert_eq!(off["enabled"], false);
        assert!(off.get("token").is_none());
        assert!(off.get("tls_sha256").is_none());
        assert_eq!(new_device_id(255), "phone-000000000000000000000000000000ff");
    }

    const PIN: &str = "3f0c5e2a9b7d41c8e6f1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6a1";

    #[test]
    fn provisioning_pins_the_station_certificate_when_known() {
        let mut w = want(&["Abort"]);
        w.skip_tls = true;
        let h = held(w, 5);
        let pinned =
            serde_json::to_value(provision(Some(&h), Some(&PIN.to_ascii_uppercase()))).unwrap();
        assert_eq!(pinned["tls_sha256"], PIN);
        assert_eq!(pinned["skip_tls"], true);
        // Not read yet, or not a SHA-256: no pin (the watch keeps the skip).
        for pin in [None, Some("abc")] {
            let p = serde_json::to_value(provision(Some(&h), pin)).unwrap();
            assert!(p.get("tls_sha256").is_none(), "{pin:?}");
        }
    }

    #[test]
    fn provisioning_seq_only_grows() {
        assert_eq!(next_seq(0, 1_000), 1_000);
        assert_eq!(next_seq(1_000, 1_000), 1_001);
        // The clock stepped back: still newer than the last one.
        assert_eq!(next_seq(5_000, 1_000), 5_001);
        assert_eq!(next_seq(0, -5), 1);
    }

    #[test]
    fn a_refused_watch_gets_the_current_provisioning_or_a_new_token() {
        let now = 10 * RETRY_MS;
        // The watch holds an older provisioning: resend, never a new token.
        assert_eq!(
            on_rejected("token", Some(4), Some(9), true, now, None),
            Rejection::Resend
        );
        // It holds the current one and the station refuses it: a new token.
        assert_eq!(
            on_rejected("token", Some(9), Some(9), true, now, None),
            Rejection::Reissue
        );
        // A watch that does not send its seq is treated as current.
        assert_eq!(
            on_rejected("token", None, Some(9), true, now, None),
            Rejection::Reissue
        );
        // At most one reissue per RETRY_MS.
        assert_eq!(
            on_rejected("token", Some(9), Some(9), true, now, Some(now - 1_000)),
            Rejection::Ignore
        );
        assert_eq!(
            on_rejected("token", Some(9), Some(9), true, now, Some(now - RETRY_MS)),
            Rejection::Reissue
        );
        // A pin mismatch: send it again once the certificate is read again.
        assert_eq!(
            on_rejected("certificate", Some(9), Some(9), true, now, None),
            Rejection::Resend
        );
        // No token on the phone (signed out, link off): nothing to fix.
        assert_eq!(
            on_rejected("token", Some(9), Some(9), false, now, None),
            Rejection::Ignore
        );
        assert_eq!(
            on_rejected("other", Some(9), Some(9), true, now, None),
            Rejection::Ignore
        );
    }
}
