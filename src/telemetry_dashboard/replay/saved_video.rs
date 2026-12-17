//! One authenticated or file-backed archive segment, driven by the shared replay clock.
use super::recording_download::ExportOwner;
use dioxus::prelude::*;
use std::{
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
};
mod blob;
mod clip;
mod refusal;
mod source;
pub(super) use clip::{Clip, Index};
pub(super) use refusal::read_index;
pub(super) use source::SegmentSource;

const MAX_CLIP_BYTES: usize = 64 * 1024 * 1024;
const CLIP_LIMIT_NOTICE: &str = "Clip exceeds the 64 MiB limit.";

#[component]
pub(super) fn Segment(
    clip: Clip,
    at_ms: i64,
    playing: bool,
    speed: f64,
    source: SegmentSource,
) -> Element {
    let failed = use_signal(|| false);
    let duration = use_signal(|| None::<f64>);
    let c = clip.clone();
    let url = use_resource(move || {
        let c = c.clone();
        let source = source.clone();
        async move {
            if c.bytes > MAX_CLIP_BYTES as u64 {
                return Err(CLIP_LIMIT_NOTICE.into());
            }
            if !source.current() {
                return Err("Access to saved cameras changed.".into());
            }
            let bytes = source.bytes(&c, MAX_CLIP_BYTES).await?;
            if bytes.len() as u64 != c.bytes {
                return Err("The saved video changed. Reopen the recording.".into());
            }
            let url = blob::video_url(bytes).await?;
            if !source.current() {
                return Err("Access to saved cameras changed.".into());
            }
            Ok::<_, String>(Rc::new(url))
        }
    });
    if failed() {
        return rsx! {p{role:"status","This video segment could not be played."}};
    }
    let offset_s = (at_ms.saturating_sub(clip.start_ms) as f64) / 1000.0;
    if duration().is_some_and(|end| offset_s >= end) {
        return rsx! {p {class:"gs-empty","data-camera-gap":"","No saved frames at this time."}};
    }
    match url.read().as_ref() {
        None => rsx! {p{role:"status","Loading segment…"}},
        Some(Err(e)) => rsx! {p{role:"status","{e}"}},
        Some(Ok(url)) => rsx! {BoundVideo { src:url.0.clone(), label:clip.stream.clone(),
        offset_s, playing, speed, duration, failed }},
    }
}

#[component]
fn BoundVideo(
    src: String,
    label: String,
    offset_s: f64,
    playing: bool,
    speed: f64,
    mut duration: Signal<Option<f64>>,
    mut failed: Signal<bool>,
) -> Element {
    let element = use_hook(|| {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        format!("gs-recorded-video-{}", NEXT.fetch_add(1, Ordering::Relaxed))
    });
    let mounted_id = element.clone();
    let retiring_id = element.clone();
    use_drop(move || {
        document::eval(&format!(
            "const videos=window.__gsReplayVideoElements; const el=videos?.get('{retiring_id}') || document.getElementById('{retiring_id}'); if(el){{el.pause();el.removeAttribute('src');el.load();}} videos?.delete('{retiring_id}');"
        ));
    });
    let id = element.clone();
    let sync = super::local_station::media::Sync {
        offset_s,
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
    let metadata_id = element.clone();
    rsx! {video {id:"{element}",src,muted:true,playsinline:true,preload:"auto","aria-label":"Recorded video {label}",
        onmounted:move |_|{
            document::eval(&format!("const el=document.getElementById('{mounted_id}'); if(el){{(window.__gsReplayVideoElements ??= new Map()).set('{mounted_id}',el);}}"));
        },
        onerror:move |_|failed.set(true),
        onloadedmetadata:move |_|{
            document::eval(&mounted);
            let js = document::eval(&format!("const d=document.getElementById('{metadata_id}')?.duration;return Number.isFinite(d)?d:null;"));
            spawn(async move { if let Ok(Some(seconds))=js.join::<Option<f64>>().await && seconds>=0.0 {
                duration.set(Some(seconds));
            }});
        }
    }}
}
