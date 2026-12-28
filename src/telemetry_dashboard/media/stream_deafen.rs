//! "Deafen the stream" in the broadcast studio (GroundStation26
//! `docs/backend/crew-voice.md`, "Deafen the stream"): every stream manager
//! sees whether crew audio is cut from the public programme; only an
//! administrator (the station's `can_change`) gets the control. The station
//! enforces it; this only shows and asks.
use super::neutral_request_owner;
use crate::telemetry_dashboard::sleep_ms;
use dioxus::prelude::*;
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
struct StreamCut {
    deafened: bool,
    #[serde(default = "readable")]
    readable: bool,
    #[serde(default)]
    by: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    can_change: bool,
    /// The station's warning when its last change was not saved (it would
    /// not survive a station restart).
    #[serde(default)]
    unsaved: String,
}
fn readable() -> bool {
    true
}

/// What the studio says about the cut (`None`: crew audio is in the stream).
fn notice(cut: &StreamCut) -> Option<String> {
    if !cut.readable {
        return Some(
            "Crew audio is off in the stream: the station cannot read the deafen setting now"
                .into(),
        );
    }
    cut.deafened.then(|| {
        let text = if cut.message.is_empty() {
            "Crew audio is off in the stream".to_owned()
        } else {
            cut.message.clone()
        };
        if cut.by.is_empty() {
            text
        } else {
            format!("{text} ({})", cut.by)
        }
    })
}

/// What the studio says after a toggle: `(status, alert)`. Any refusal,
/// including a change the station could not save (503), is an alert, never
/// a success.
fn after_toggle(
    result: &Result<serde_json::Value, String>,
    was_deafened: bool,
) -> (String, String) {
    match result {
        Ok(_) if was_deafened => ("Crew audio is back in the stream.".into(), String::new()),
        Ok(_) => (
            "Stream deafened: crew audio is off for every viewer.".into(),
            String::new(),
        ),
        Err(error) => (String::new(), error.clone()),
    }
}

#[component]
pub(super) fn StreamDeafen() -> Element {
    let authority = neutral_request_owner::use_factory();
    let mut cut = use_signal(|| None::<StreamCut>);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    // A refusal or an unsaved change: shown as an alert, never as success.
    let mut alert = use_signal(String::new);
    use_future(move || {
        authority.run(async move {
            loop {
                if let Ok(value) = authority.get::<StreamCut>("/api/voice/stream-deafen").await {
                    cut.set(Some(value));
                }
                sleep_ms(3000).await;
            }
        })
    });
    if !authority.current() {
        return neutral_request_owner::retired_notice();
    }
    let Some(current) = cut() else {
        return rsx! {};
    };
    let deafened = current.deafened;
    rsx! {div {class:"gs26-stream-deafen",
        if let Some(text) = notice(&current) {p {role:"status",class:"gs26-stream-deafened","{text}"}}
        if !current.unsaved.is_empty() {p {role:"alert",class:"gs26-stream-unsaved","{current.unsaved}"}}
        if !alert().is_empty() && alert() != current.unsaved {p {role:"alert",class:"gs26-stream-unsaved","{alert}"}}
        if current.can_change {
            button {disabled:busy()||!current.readable,"aria-pressed":deafened.to_string(),onclick:move|_|{
                if !authority.current(){return;}busy.set(true);
                let body=serde_json::json!({"deafened":!deafened});
                authority.spawn(async move{
                    let result=authority.post::<serde_json::Value,serde_json::Value>("/api/voice/stream-deafen",&body).await;
                    let (status,warning)=after_toggle(&result,deafened);message.set(status);alert.set(warning);
                    if let Ok(value)=authority.get::<StreamCut>("/api/voice/stream-deafen").await{cut.set(Some(value));}
                    busy.set(false);
                });
            }, if deafened {"Restore crew audio to the stream"} else {"Deafen the stream"}}
            p {class:"gs26-studio-help","Cuts voice chat and radio from the public programme for every viewer, the OBS source and replay bundles, for a private conversation. Commentary stays. The crew's own call is unchanged."}
        }
        if !message().is_empty() {p {role:"status","{message}"}}
    }}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unsaved_or_refused_toggle_is_an_alert_not_a_success() {
        let unsaved =
            Err("The stream is deafened now, but the station could not save it".to_owned());
        let (status, alert) = after_toggle(&unsaved, false);
        assert!(status.is_empty());
        assert!(alert.contains("could not save"));
        let (status, alert) = after_toggle(&Ok(serde_json::json!({"ok":true})), false);
        assert_eq!(
            status,
            "Stream deafened: crew audio is off for every viewer."
        );
        assert!(alert.is_empty());
        assert_eq!(
            after_toggle(&Ok(serde_json::json!({})), true).0,
            "Crew audio is back in the stream."
        );
    }

    #[test]
    fn the_notice_names_the_cut_and_fails_closed() {
        let off = StreamCut {
            deafened: false,
            readable: true,
            ..Default::default()
        };
        assert_eq!(notice(&off), None);
        let on = StreamCut {
            deafened: true,
            readable: true,
            by: "ada".into(),
            message: "Crew audio is off in the stream: an admin deafened the stream".into(),
            ..Default::default()
        };
        assert_eq!(
            notice(&on).unwrap(),
            "Crew audio is off in the stream: an admin deafened the stream (ada)"
        );
        let unknown: StreamCut =
            serde_json::from_value(serde_json::json!({"deafened":true,"readable":false})).unwrap();
        assert!(notice(&unknown).unwrap().contains("cannot read"));
        let plain: StreamCut =
            serde_json::from_value(serde_json::json!({"deafened":false})).unwrap();
        assert!(plain.readable && !plain.can_change && plain.unsaved.is_empty());
        let unsaved: StreamCut = serde_json::from_value(
            serde_json::json!({"deafened":true,"saved":false,"unsaved":"not saved"}),
        )
        .unwrap();
        assert_eq!(unsaved.unsaved, "not saved");
    }
}
