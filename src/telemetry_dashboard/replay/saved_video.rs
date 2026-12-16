//! Saved camera segments on the active replay cursor. This panel has no live source.
use super::local_station::media::Kind;
use super::recording_download::{ExportOwner, saved_bytes, saved_json};
use super::recording_store_view::utc_label;
use dioxus::prelude::*;
use std::{
    collections::BTreeSet,
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
};
mod blob;
mod clip;
use clip::{Clip, Index};

const MAX_CLIP_BYTES: usize = 64 * 1024 * 1024;
type Track = (String, String);

#[component]
pub(super) fn VideoPanel(recording: String, at_ms: i64, playing: bool, speed: f64) -> Element {
    let mut open = use_signal(|| false);
    rsx! {
        button {r#type:"button",class:"gs-btn gs-btn--ghost","aria-expanded":open(),onclick:move |_|open.toggle(),"Recorded video"}
        if open() { VideoIndex {recording,at_ms,playing,speed} }
    }
}

#[component]
fn VideoIndex(recording: String, at_ms: i64, playing: bool, speed: f64) -> Element {
    let mut selected = use_signal(|| None::<BTreeSet<Track>>);
    let local = use_hook(super::station_link::local);
    let archive = use_hook(|| recording.clone());
    let read = use_hook(|| ExportOwner::capture_selected(|| true));
    let mut valid = use_signal(|| true);
    let watched = read.clone();
    let is_local = local.is_some();
    use_future(move || {
        let owner = watched.clone();
        async move {
            if is_local {
                return;
            }
            while let Ok(owner) = &owner {
                if !owner.is_current() {
                    valid.set(false);
                    break;
                }
                crate::telemetry_dashboard::sleep_ms(250).await;
            }
        }
    });
    let index = use_resource(move || {
        let local = local.clone();
        let read = read.clone();
        let archive = archive.clone();
        async move {
            if let Some(s) = local {
                if s.recording_id().as_deref() != Some(&archive) {
                    return Err("This file contains a different recording.".into());
                }
                let media = s
                    .session
                    .media
                    .as_ref()
                    .ok_or("No video was included in this file.")?;
                let clips: Vec<_> = media
                    .clips
                    .iter()
                    .filter(|c| c.kind == Kind::Video)
                    .map(|c| {
                        let is_program = media.video["recorded_program_files"]
                            .as_array()
                            .is_some_and(|entries| {
                                entries
                                    .iter()
                                    .any(|e| e["stream"] == c.stream && e["file"] == c.file)
                            });
                        Clip {
                            stream: c.stream.clone(),
                            file: c.file.clone(),
                            role: if is_program { "program" } else { "camera" }.into(),
                            start_ms: c.start_ms,
                            end_ms: c.end_ms,
                            bytes: c.body.len() as u64,
                            timing: String::new(),
                        }
                    })
                    .collect();
                let playback = s.playback(super::current_wallclock_ms());
                return Index {
                    recording: archive.clone(),
                    start_ms: playback.start,
                    end_ms: playback.end,
                    clips,
                }
                .checked(&archive);
            }
            let owner = read?;
            let path = format!(
                "/api/recordings/{}/replay/video",
                super::saved_replay::encoded(&archive)
            );
            saved_json::<Index>(&path, owner).await?.checked(&archive)
        }
    });
    let value = index.read();
    let content = if !valid() {
        rsx! {p {role:"status","Recording access changed. Reopen the video."}}
    } else {
        match value.as_ref() {
            None => rsx! {p{role:"status","Loading recorded video…"}},
            Some(Err(e)) => {
                rsx! {p{class:"gs-empty",role:"status","Recorded video unavailable. {e}"}}
            }
            Some(Ok(index)) => {
                let tracks: BTreeSet<_> = index.clips.iter().map(Clip::track).collect();
                let chosen = selected().unwrap_or_else(|| tracks.iter().take(1).cloned().collect());
                rsx! {
                    if tracks.is_empty() {p{class:"gs-empty","No saved video from {utc_label(index.start_ms)} to {utc_label(index.end_ms)}."}}
                    if !tracks.is_empty() {
                        div {class:"gs-btn-row",role:"group","aria-label":"Video sources",
                            for (track_key, track) in super::list_keys::keyed(tracks.clone(), |(role, stream)| format!("{role}/{stream}")) {
                                label {key:"{track_key}", class:"gs-form-label",
                                    input {r#type:"checkbox",checked:chosen.contains(&track),
                                        onchange:{let track=track.clone();let mut next=chosen.clone();move |e|{
                                            if e.checked(){next.insert(track.clone());}else{next.remove(&track);}
                                            selected.set(Some(next.clone()));
                                        }} }
                                    if track.0=="program" {"Program"}else{"{track.1}"}
                                }
                            }
                        }
                        div {class:"gs-replay-video-grid",
                            for (track_key, track) in super::list_keys::keyed(chosen.iter(), |(role, stream)| format!("{role}/{stream}")) {
                                {
                                    let clips:Vec<_>=index.clips.iter().filter(|c|c.track()==*track).collect();
                                    let current=clips.iter().rev().find(|c|c.covers(at_ms)).copied();
                                    let label=if track.0=="program"{"Program"}else{&track.1};
                                    let previous=clips.iter().filter(|c|c.end_ms<=at_ms).map(|c|c.end_ms).max().unwrap_or(index.start_ms);
                                    let next=clips.iter().filter(|c|c.start_ms>at_ms).map(|c|c.start_ms).min().unwrap_or(index.end_ms);
                                    rsx!{article {key:"{track_key}",class:"gs-card",
                                        h4 {"{label}"}
                                        if let Some(c)=current {
                                            for (segment_key, clip) in super::list_keys::keyed([c], |clip| format!("{track_key}/{}", clip.file)) {
                                                Segment { key: "{segment_key}", clip: clip.clone(), at_ms, playing, speed }
                                            }
                                            p {class:"gs-section-label","{utc_label(c.start_ms)} – {utc_label(c.end_ms)}"}
                                            if c.timing=="name_as_utc" {p{class:"gs-empty","Times estimated from the filename."}}
                                        } else {
                                            p {class:"gs-empty","No video at this time."}
                                            p {class:"gs-section-label","{utc_label(previous)} – {utc_label(next)}"}
                                        }
                                    }}
                                }
                            }
                        }
                        if !tracks.iter().any(|(role,_)|role=="program"){p{class:"gs-empty","No recorded Program is identified."}}
                    }
                }
            }
        }
    };
    rsx! {section {class:"gs-card", "aria-label":"Recorded video",
        style {{include_str!("saved_video/player.css")}}
        {content}
    }}
}

#[component]
fn Segment(clip: Clip, at_ms: i64, playing: bool, speed: f64) -> Element {
    let element = use_hook(|| {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        format!("gs-recorded-video-{}", NEXT.fetch_add(1, Ordering::Relaxed))
    });
    let mut failed = use_signal(|| false);
    let c = clip.clone();
    let url = use_resource(move || {
        let c = c.clone();
        async move {
            if c.bytes > MAX_CLIP_BYTES as u64 {
                return Err("This segment exceeds the 64 MiB playback limit.".into());
            }
            let bytes = if let Some(station) = super::station_link::local() {
                station
                    .session
                    .media
                    .as_ref()
                    .and_then(|m| {
                        m.clips.iter().find(|entry| {
                            entry.kind == Kind::Video
                                && entry.stream == c.stream
                                && entry.file == c.file
                                && entry.start_ms == c.start_ms
                        })
                    })
                    .ok_or("The segment is missing from this file.")?
                    .body
                    .as_ref()
                    .clone()
            } else {
                let owner = ExportOwner::capture()?;
                saved_bytes(&c.asset(), owner, MAX_CLIP_BYTES).await?
            };
            if bytes.len() as u64 != c.bytes {
                return Err("The saved video changed. Reopen the recording.".into());
            }
            blob::video_url(bytes).await.map(Rc::new)
        }
    });
    let id = element.clone();
    let sync = super::local_station::media::Sync {
        offset_s: (at_ms.saturating_sub(clip.start_ms) as f64) / 1000.0,
        rate: speed,
        play: playing,
        tolerance_s: if playing { 0.3 * speed.max(1.0) } else { 0.02 },
        muted: true,
    };
    let script = super::recorded_media_view::sync_script(&[(id, sync)]);
    let mounted = script.clone();
    use_effect(use_reactive!(|script| {
        document::eval(&script);
    }));
    if failed() {
        return rsx! {p{role:"status","This video segment could not be played."}};
    }
    match url.read().as_ref() {
        None => rsx! {p{role:"status","Loading segment…"}},
        Some(Err(e)) => rsx! {p{role:"status","Video unavailable. {e}"}},
        Some(Ok(url)) => {
            rsx! {video {id:"{element}",src:"{url.0}",muted:true,playsinline:true,preload:"auto","aria-label":"Recorded video {clip.stream}",
            onerror:move |_|failed.set(true), onloadedmetadata:move |_|{document::eval(&mounted);}}}
        }
    }
}
