//! What the operator last chose on the station's media pages, kept in this
//! app process's memory only, per station.
//!
//! The voice page (`station_ui/scripts/voice.js`) posts
//! `{"type":"gs26-intent","kind":"voice","intent":{...}|null}` whenever its
//! remembered intent changes: joined (with transmit mode, mute, microphone
//! and noise suppression) or left (`null`). The dashboard sends the station's
//! intents back in every `gs26-session` message (`intent`), so a voice frame
//! that reloads while the app runs rejoins exactly as it was.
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

static INTENTS: Mutex<BTreeMap<String, BTreeMap<String, serde_json::Value>>> =
    Mutex::new(BTreeMap::new());

fn station_key(base: &str) -> String {
    base.trim_end_matches('/').to_ascii_lowercase()
}

/// Applies one page message for `station`; anything malformed is ignored.
pub(crate) fn page_message(station: &str, message: &serde_json::Value) {
    if message["type"] != "gs26-intent" {
        return;
    }
    let Some(kind) = message["kind"].as_str().filter(|k| KINDS.contains(k)) else {
        return;
    };
    let intent = &message["intent"];
    let mut intents = INTENTS.lock().unwrap_or_else(|e| e.into_inner());
    let station = intents.entry(station_key(station)).or_default();
    if intent.is_object() && intent.to_string().len() <= MAX_INTENT_BYTES {
        station.insert(kind.to_owned(), intent.clone());
    } else if intent.is_null() {
        station.remove(kind);
    }
}

/// The `intent` object of the `gs26-session` message for `station`.
pub(crate) fn session_value(station: &str) -> serde_json::Value {
    let intents = INTENTS.lock().unwrap_or_else(|e| e.into_inner());
    intents
        .get(&station_key(station))
        .map(|kinds| serde_json::json!(kinds))
        .unwrap_or_else(|| serde_json::json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intents_are_kept_per_station_and_cleared_by_leaving() {
        let joined = serde_json::json!({"type":"gs26-intent","kind":"voice",
            "intent":{"mode":"open","muted":true,"device":"mic-2","noise":false}});
        page_message("https://station-a.test/", &joined);
        assert_eq!(
            session_value("https://STATION-A.test")["voice"]["muted"],
            true
        );
        assert_eq!(
            session_value("https://station-b.test"),
            serde_json::json!({})
        );
        page_message(
            "https://station-a.test",
            &serde_json::json!({"type":"gs26-intent","kind":"voice","intent":null}),
        );
        assert_eq!(
            session_value("https://station-a.test"),
            serde_json::json!({})
        );
    }

    #[test]
    fn only_known_kinds_and_small_objects_are_kept() {
        let station = "https://station-c.test";
        for message in [
            serde_json::json!({"type":"gs26-intent","kind":"camera","intent":{"name":"x"}}),
            serde_json::json!({"type":"gs26-audio-output","kind":"voice","intent":{"mode":"ptt"}}),
            serde_json::json!({"type":"gs26-intent","kind":"voice","intent":"open"}),
            serde_json::json!({"type":"gs26-intent","kind":"voice","intent":{"pad":"x".repeat(600)}}),
        ] {
            page_message(station, &message);
        }
        assert_eq!(session_value(station), serde_json::json!({}));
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
