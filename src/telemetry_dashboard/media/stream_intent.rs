//! What the operator last chose on the station's media pages, kept in this
//! app process's memory only, per station and signed-in account.
//!
//! The voice page (`station_ui/scripts/voice.js`) posts
//! `{"type":"gs26-intent","kind":"voice","intent":{...}|null}` whenever its
//! remembered intent changes: joined (with transmit mode, mute, microphone
//! and noise suppression) or left (`null`). The dashboard sends the station's
//! intents back in every `gs26-session` message (`intent`), so a voice frame
//! that reloads while the app runs rejoins exactly as it was.
//!
//! An intent belongs to the account that made it and to that sign-in
//! (`crate::auth::account_epoch`). Signing out, an expired session or
//! signing in as another account drops it, even if the first account signs
//! in again later (`session_value` for any other owner, or none, clears the
//! station's entry); a renewed session of the same account keeps it.
//!
//! Nothing here is ever written to storage: a relaunched app starts with no
//! intent and joins or starts nothing. The camera page keeps its restart
//! state in its own document (foreground only, with the preview open), so
//! only `voice` is accepted.

use std::collections::BTreeMap;
use std::sync::Mutex;

/// Kinds a page may remember here.
const KINDS: &[&str] = &["voice"];
/// Largest intent object accepted (a handful of short fields).
const MAX_INTENT_BYTES: usize = 512;

/// Who a station's intents belong to: the account and its sign-in epoch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Owner {
    pub(crate) account: String,
    pub(crate) epoch: u64,
}

/// One station's intents and the owner they belong to.
struct Owned {
    owner: Owner,
    kinds: BTreeMap<String, serde_json::Value>,
}

static INTENTS: Mutex<BTreeMap<String, Owned>> = Mutex::new(BTreeMap::new());

fn station_key(base: &str) -> String {
    base.trim_end_matches('/').to_ascii_lowercase()
}

fn account_key(account: &str) -> String {
    account.trim().to_ascii_lowercase()
}

/// The signed-in account of this app, as the pages' intents are keyed.
pub(crate) fn current_owner() -> Option<Owner> {
    let epoch = crate::auth::account_epoch();
    crate::auth::current_session()
        .filter(|session| !session.token.is_empty())
        .and_then(|session| session.session.username)
        .map(|name| account_key(&name))
        .filter(|name| !name.is_empty())
        .map(|account| Owner { account, epoch })
}

/// Applies one page message for `station` from `owner`'s page; anything
/// malformed, or sent while signed out, is ignored.
pub(crate) fn page_message(station: &str, owner: Option<&Owner>, message: &serde_json::Value) {
    if message["type"] != "gs26-intent" {
        return;
    }
    let Some(kind) = message["kind"].as_str().filter(|k| KINDS.contains(k)) else {
        return;
    };
    let mut intents = INTENTS.lock().unwrap_or_else(|e| e.into_inner());
    let key = station_key(station);
    let Some(owner) = owner else {
        intents.remove(&key);
        return;
    };
    let entry = intents.entry(key).or_insert_with(|| Owned {
        owner: owner.clone(),
        kinds: BTreeMap::new(),
    });
    if entry.owner != *owner {
        entry.owner = owner.clone();
        entry.kinds.clear();
    }
    let intent = &message["intent"];
    if intent.is_object() && intent.to_string().len() <= MAX_INTENT_BYTES {
        entry.kinds.insert(kind.to_owned(), intent.clone());
    } else if intent.is_null() {
        entry.kinds.remove(kind);
    }
}

/// The `intent` object of the `gs26-session` message for `station` and the
/// signed-in `owner`. Another owner, or none, finds nothing and drops what
/// the previous one left.
pub(crate) fn session_value(station: &str, owner: Option<&Owner>) -> serde_json::Value {
    let mut intents = INTENTS.lock().unwrap_or_else(|e| e.into_inner());
    let key = station_key(station);
    match intents.get(&key) {
        Some(owned) if owner == Some(&owned.owner) => {
            serde_json::json!(owned.kinds)
        }
        Some(_) => {
            intents.remove(&key);
            serde_json::json!({})
        }
        None => serde_json::json!({}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner(account: &str, epoch: u64) -> Owner {
        Owner {
            account: account.into(),
            epoch,
        }
    }

    #[test]
    fn intents_are_kept_per_station_and_cleared_by_leaving() {
        let ada = owner("ada", 1);
        let joined = serde_json::json!({"type":"gs26-intent","kind":"voice",
            "intent":{"mode":"open","muted":true,"device":"mic-2","noise":false}});
        page_message("https://station-a.test/", Some(&ada), &joined);
        assert_eq!(
            session_value("https://STATION-A.test", Some(&ada))["voice"]["muted"],
            true
        );
        assert_eq!(
            session_value("https://station-b.test", Some(&ada)),
            serde_json::json!({})
        );
        page_message(
            "https://station-a.test",
            Some(&ada),
            &serde_json::json!({"type":"gs26-intent","kind":"voice","intent":null}),
        );
        assert_eq!(
            session_value("https://station-a.test", Some(&ada)),
            serde_json::json!({})
        );
    }

    #[test]
    fn only_known_kinds_and_small_objects_are_kept() {
        let ada = owner("ada", 1);
        let station = "https://station-c.test";
        for message in [
            serde_json::json!({"type":"gs26-intent","kind":"camera","intent":{"name":"x"}}),
            serde_json::json!({"type":"gs26-audio-output","kind":"voice","intent":{"mode":"ptt"}}),
            serde_json::json!({"type":"gs26-intent","kind":"voice","intent":"open"}),
            serde_json::json!({"type":"gs26-intent","kind":"voice","intent":{"pad":"x".repeat(600)}}),
        ] {
            page_message(station, Some(&ada), &message);
        }
        assert_eq!(session_value(station, Some(&ada)), serde_json::json!({}));
    }

    /// Account A's call is never rejoined for account B: signing in as B, or
    /// signing out, drops it. A renewed session of A (same account) keeps it.
    #[test]
    fn an_intent_belongs_to_the_account_that_made_it() {
        let ada = owner("ada", 1);
        let bob = owner("bob", 2);
        let station = "https://station-d.test";
        let joined = serde_json::json!({"type":"gs26-intent","kind":"voice",
            "intent":{"mode":"ptt","muted":false,"device":"","noise":true}});
        page_message(station, Some(&ada), &joined);
        // Token renewal: same account, the intent stays.
        assert_eq!(session_value(station, Some(&ada))["voice"]["mode"], "ptt");
        assert_eq!(session_value(station, Some(&ada))["voice"]["mode"], "ptt");
        // Bob signs in to the same app: nothing for him, and Ada's is gone.
        assert_eq!(session_value(station, Some(&bob)), serde_json::json!({}));
        assert_eq!(session_value(station, Some(&ada)), serde_json::json!({}));
        // Signing out drops it too, even if Ada signs in again (new epoch).
        page_message(station, Some(&ada), &joined);
        assert_eq!(session_value(station, None), serde_json::json!({}));
        assert_eq!(session_value(station, Some(&ada)), serde_json::json!({}));
        page_message(station, Some(&ada), &joined);
        assert_eq!(
            session_value(station, Some(&owner("ada", 3))),
            serde_json::json!({})
        );
        // A message from another account's page replaces, never merges.
        page_message(station, Some(&ada), &joined);
        page_message(
            station,
            Some(&bob),
            &serde_json::json!({"type":"gs26-intent","kind":"voice","intent":null}),
        );
        assert_eq!(session_value(station, Some(&ada)), serde_json::json!({}));
        // Signed out, a page message records nothing.
        page_message(station, None, &joined);
        assert_eq!(session_value(station, Some(&ada)), serde_json::json!({}));
    }

    /// A relaunch joins nothing: the intent lives in a process static and this
    /// module has no storage path at all.
    #[test]
    fn the_intent_is_never_persisted() {
        let source = include_str!("stream_intent.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        for forbidden in [
            "native_storage",
            "localStorage",
            "sessionStorage",
            "std::fs",
            "write(",
        ] {
            assert!(!code.contains(forbidden), "{forbidden} in stream_intent.rs");
        }
    }
}
