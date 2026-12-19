//! Recorded bursts in a detached file. The workspace owns the only clock.
use super::{Clip, Kind, Media};
use crate::telemetry_dashboard::list_keys;
use crate::telemetry_dashboard::replay::workspace::clock_label;
use dioxus::prelude::*;
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

fn included(clip: &Clip) -> bool {
    clip.kind == Kind::Voice
        && clip.end_ms > clip.start_ms
        && !clip.body.is_empty()
        && clip.media_type == "audio/wav"
        && clip.path.strip_prefix("media/voice/").is_some_and(|path| {
            path.split_once('/') == Some((clip.stream.as_str(), clip.file.as_str()))
        })
}

pub(in crate::telemetry_dashboard::replay) fn has_file_voice(media: &Media) -> bool {
    media.clips.iter().any(included)
}

#[derive(Clone, Props)]
pub(in crate::telemetry_dashboard::replay) struct FileVoiceProps {
    pub(in crate::telemetry_dashboard::replay) media: Rc<Media>,
    pub(in crate::telemetry_dashboard::replay) at_ms: i64,
    pub(in crate::telemetry_dashboard::replay) playing: bool,
    pub(in crate::telemetry_dashboard::replay) speed: f64,
}

impl PartialEq for FileVoiceProps {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.media, &other.media)
            && self.at_ms == other.at_ms
            && self.playing == other.playing
            && self.speed == other.speed
    }
}

#[allow(non_snake_case)]
pub(in crate::telemetry_dashboard::replay) fn FileVoice(props: FileVoiceProps) -> Element {
    let at = props.at_ms;
    let active: Vec<_> = props
        .media
        .playing(Kind::Voice, at)
        .into_iter()
        .filter(|clip| included(clip))
        .collect();
    let next = if active.is_empty() {
        props
            .media
            .clips
            .iter()
            .filter(|clip| clip.start_ms > at && included(clip))
            .min_by_key(|clip| clip.start_ms)
    } else {
        None
    };
    rsx! {
        section { "data-replay-voice":"", aria_label:"Recorded voice",
            h3 { "Recorded voice" }
            if active.is_empty() {
                if let Some(next) = next {
                    p { class:"gs-empty", "Next voice at {clock_label(next.start_ms)}" }
                    span { "{next.label()}" }
                } else {
                    p { class:"gs-empty", "No recorded voice at this time." }
                }
            } else {
                ul {
                    for (burst_key, clip) in list_keys::keyed(active, |c| format!("{:p}", Arc::as_ptr(&c.body))) {
                        Burst { key:"{burst_key}", bytes:Bytes(clip.body.clone()), label:clip.label(),
                            offset_s:at.saturating_sub(clip.start_ms) as f64 / 1000.0,
                            speed:props.speed, playing:props.playing }
                    }
                }
            }
        }
    }
}

#[derive(Clone)]
struct Bytes(Arc<Vec<u8>>);

impl PartialEq for Bytes {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

const BIND_AUDIO: &str = include_str!("file_voice.js");

fn release(id: &str) {
    document::eval(&format!(
        "window.__gsRecordedVoices?.get('{id}')?.release()"
    ));
}

// The element owns its Blob URL. Native webviews receive bounded chunks for
// that same attachment, without requiring an installed local station.
async fn bind_audio(id: String, bytes: Bytes) -> bool {
    let start = document::eval(&format!("const id='{id}';\n{BIND_AUDIO}"));
    if !matches!(start.join::<bool>().await, Ok(true)) {
        return false;
    }
    attach_bytes(id, bytes).await
}

#[cfg(target_arch = "wasm32")]
async fn attach_bytes(id: String, bytes: Bytes) -> bool {
    let Some(element) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(&id))
        .filter(|el| el.has_attribute("data-voice-bound"))
    else {
        return false;
    };
    let Some(url) = super::media_object_url(&bytes.0, "audio/wav") else {
        return false;
    };
    if element.set_attribute("src", &url).is_err() {
        super::release_url(&url);
        return false;
    }
    true
}

#[cfg(not(target_arch = "wasm32"))]
async fn attach_bytes(id: String, bytes: Bytes) -> bool {
    use base64::Engine;

    let append = format!(
        "const data=await dioxus.recv();return window.__gsRecordedVoices?.get('{id}')?.append(data) ?? false;"
    );
    for part in bytes.0.chunks(96 * 1024) {
        let transfer = document::eval(&append);
        if transfer
            .send(base64::engine::general_purpose::STANDARD.encode(part))
            .is_err()
            || !matches!(transfer.join::<bool>().await, Ok(true))
        {
            return false;
        }
    }
    let finish = document::eval(&format!(
        "return window.__gsRecordedVoices?.get('{id}')?.finish() ?? false"
    ));
    matches!(finish.join::<bool>().await, Ok(true))
}

#[component]
fn Burst(bytes: Bytes, label: String, offset_s: f64, speed: f64, playing: bool) -> Element {
    let id = use_hook(|| {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        format!("gs-file-voice-{}", NEXT.fetch_add(1, Ordering::Relaxed))
    });
    let retiring = id.clone();
    use_drop(move || release(&retiring));
    let mounted_id = id.clone();
    let failed_id = id.clone();
    let mut failed = use_signal(|| false);
    rsx! {
        li {
            span { "{label}" }
            if failed() {
                p { class:"gs-empty", "This voice clip could not be played." }
            } else {
                audio { id, aria_label:label, muted:true, preload:"auto",
                    "data-offset":"{offset_s}", "data-rate":"{speed}", "data-play":"{playing}",
                    onmounted:move |_| {
                        let id = mounted_id.clone();
                        let bytes = bytes.clone();
                        spawn(async move {
                            if !bind_audio(id.clone(), bytes).await {
                                release(&id);
                                failed.set(true);
                            }
                        });
                    },
                    onerror:move |_| { release(&failed_id); failed.set(true); }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workspace_only_offers_included_voice_bytes_with_a_time_interval() {
        let voice = Clip {
            kind: Kind::Voice,
            stream: "crew".into(),
            file: "1000-7.wav".into(),
            path: "media/voice/crew/1000-7.wav".into(),
            start_ms: 1000,
            end_ms: 1200,
            media_type: "audio/wav".into(),
            timing: "name_unix_ms_and_length".into(),
            body: Arc::new(vec![0; 48]),
        };
        let mut media = Media {
            voice: serde_json::json!({"requested":true,"included":1}),
            ..Media::default()
        };
        assert!(!has_file_voice(&media));
        media.clips.push(voice.clone());
        assert!(has_file_voice(&media));
        for unusable in [
            Clip {
                body: Arc::default(),
                ..voice.clone()
            },
            Clip {
                kind: Kind::Video,
                ..voice.clone()
            },
            Clip {
                end_ms: 1000,
                ..voice.clone()
            },
            Clip {
                media_type: "text/plain".into(),
                ..voice.clone()
            },
            Clip {
                path: "other-entry".into(),
                ..voice
            },
        ] {
            media.clips[0] = unusable;
            assert!(!has_file_voice(&media));
        }
    }
}
