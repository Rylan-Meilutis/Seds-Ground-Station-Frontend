//! A selected saved camera follows the workspace cursor. The parent shares one index across panes.
use super::timeline::clock_label;
use crate::telemetry_dashboard::{replay::saved_video::Segment, sleep_ms};
use dioxus::prelude::*;

mod catalog;
use catalog::Coverage;
pub(crate) use catalog::{CameraCatalog, file_cameras, load_station_cameras};

#[component]
pub(crate) fn CameraPane(
    catalog: CameraCatalog,
    track_id: Option<String>,
    at_ms: i64,
    playing: bool,
    speed: f64,
) -> Element {
    match &catalog {
        CameraCatalog::Unavailable(reason) => rsx! {p {class:"gs-empty",role:"status","{reason}"}},
        CameraCatalog::Ready(index) => {
            // A new index retires its predecessor even if a second file repeats every label.
            let generation = index.generation;
            rsx! {
                for (index_key, _) in crate::telemetry_dashboard::list_keys::keyed([generation], |n|n.to_string()) {
                    SelectedCamera { key:"{index_key}", catalog:catalog.clone(), track_id:track_id.clone(), at_ms, playing, speed }
                }
            }
        }
    }
}

#[component]
fn SelectedCamera(
    catalog: CameraCatalog,
    track_id: Option<String>,
    at_ms: i64,
    playing: bool,
    speed: f64,
) -> Element {
    let CameraCatalog::Ready(index) = catalog else {
        return rsx! {};
    };
    let fallback = use_hook(|| index.default_track(at_ms));
    let mut expired = use_signal(|| false);
    let authority = index.authority.clone();
    use_future(move || {
        let authority = authority.clone();
        async move {
            let Some(authority) = authority else {
                return;
            };
            while authority.current() {
                sleep_ms(250).await;
            }
            expired.set(true);
        }
    });
    if expired() || !index.current() {
        let reason = index
            .authority
            .as_ref()
            .and_then(|a| a.refusal())
            .unwrap_or_else(|| "Access to saved cameras changed.".into());
        return rsx! {p {class:"gs-empty",role:"status","{reason}"}};
    }
    let Some(id) = track_id.or(fallback) else {
        return rsx! {p {class:"gs-empty","No synchronized video is available for this recording."}};
    };
    let Some(track) = index.tracks.get(&id) else {
        return rsx! {p {class:"gs-empty","This saved video source is unavailable."}};
    };
    let content = if at_ms < index.start_ms || at_ms > index.end_ms {
        rsx! {p {class:"gs-empty","No saved video at this time."}}
    } else {
        match track.coverage(at_ms) {
            Coverage::Playing(clip, source) => {
                let key = format!("{id}/{}/{}", clip.file, clip.start_ms);
                rsx! {
                    for (clip_key, _) in crate::telemetry_dashboard::list_keys::keyed([key], Clone::clone) {
                        Segment {key:"{clip_key}",clip:clip.clone(),source:source.clone(),at_ms,playing,speed}
                    }
                }
            }
            missing => {
                let message = if matches!(missing, Coverage::Ambiguous) {
                    "Video times overlap here."
                } else {
                    "No saved video at this time."
                };
                let next = track.next_available(at_ms, index.end_ms).map(clock_label);
                rsx! {p {class:"gs-empty", "data-camera-gap":"", "{message}"
                    if let Some(time) = next { " Next video at {time}." }
                }}
            }
        }
    };
    rsx! {
        style { {include_str!("../saved_video/player.css")} }
        section {class:"gs-replay-camera","aria-label":"{track.label}","data-replay-camera":"{id}", {content} }
    }
}
