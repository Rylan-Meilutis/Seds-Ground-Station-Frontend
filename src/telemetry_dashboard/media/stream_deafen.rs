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

#[component]
pub(super) fn StreamDeafen() -> Element {
    let authority = neutral_request_owner::use_factory();
    let mut cut = use_signal(|| None::<StreamCut>);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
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
        if current.can_change {
            button {disabled:busy()||!current.readable,"aria-pressed":deafened.to_string(),onclick:move|_|{
                if !authority.current(){return;}busy.set(true);
                let body=serde_json::json!({"deafened":!deafened});
                authority.spawn(async move{
                    match authority.post::<serde_json::Value,serde_json::Value>("/api/voice/stream-deafen",&body).await{
                        Ok(_)=>message.set(if deafened {"Crew audio is back in the stream.".into()}else{"Stream deafened: crew audio is off for every viewer.".into()}),
                        Err(e)=>message.set(e),
                    }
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
        assert!(plain.readable && !plain.can_change);
    }
}
