//! The transport owns one monotonic clock. Panes only receive its current position.
use super::{
    super::{
        recorded_media_view,
        saved_replay::{Frame, RecordedDetails, ReplayContext},
    },
    Choice, View,
    archive::{self, Archive, Loaded},
    cameras, observations, panes, samples, terrain, timeline,
};
use crate::telemetry_dashboard::{
    dashboard_messages::{format_timestamp_ms_local_datetime, monotonic_now_ms},
    list_keys,
    recording_download::ExportOwner,
    sleep_ms,
};
use dioxus::{html::FileData, prelude::*};
use std::rc::Rc;

#[component]
pub(super) fn StationPage(
    id: String,
    title: String,
    binding: super::Binding,
    on_choose: EventHandler<()>,
    on_close: EventHandler<()>,
) -> Element {
    let mut state = use_signal(|| None::<Result<Loaded, String>>);
    let mut revision = use_signal(|| 0u64);
    let mut last = use_signal(|| None::<i64>);
    // Retire all readers for the refused open, including pending media.
    // A retry creates a new owner and reveals the title only after approval.
    let mut denied = use_signal(|| None::<u64>);
    let heading = if title.trim().is_empty() {
        id.clone()
    } else {
        title
    };
    let request = id.clone();
    let selected = binding.clone();
    use_effect(move || {
        let current = revision();
        let id = request.clone();
        state.set(None);
        let guard = selected.clone();
        // Only a new open revision starts an archive read. Check the captured
        // selection inside that task so incidental signal writes cannot start a
        // second load. The owner watcher below still reauthorizes on a real change.
        spawn(async move {
            if !revision.try_peek().is_ok_and(|r| *r == current) {
                return;
            }
            let owner = ExportOwner::capture_selected(move || {
                guard.valid()
                    && revision.try_peek().is_ok_and(|r| *r == current)
                    && denied.try_peek().is_ok_and(|d| *d != Some(current))
            });
            let result = match owner {
                Ok(owner) if owner.is_current() => archive::open(id, owner).await,
                _ => Err("Recording access changed. Choose a recording again.".to_string()),
            };
            if revision.try_peek().is_ok_and(|r| *r == current) {
                denied.set(result.is_err().then_some(current));
                state.set(Some(result));
            }
        });
    });
    // Retire the old owner even when paused. Reopening after a connection
    // change reauthorizes every read and retains just the selected instant.
    use_future(move || async move {
        loop {
            sleep_ms(250).await;
            let stale = state
                .peek()
                .as_ref()
                .is_some_and(|r| r.as_ref().is_ok_and(|v| !v.0.current()));
            if stale {
                state.set(None);
                revision.with_mut(|r| *r += 1);
            }
        }
    });
    let valid = binding.valid();
    let message = match state() {
        _ if !valid => "Recording access changed. Choose a recording again.".to_string(),
        Some(Ok(data)) if data.0.current() => {
            let attempt = *revision.peek();
            let refused = move |status: u16| {
                if revision.try_peek().is_ok_and(|r| *r == attempt) {
                    denied.set(Some(attempt));
                    last.set(None);
                    state.set(Some(Err(archive::read_reason(status, ""))));
                }
            };
            return rsx! {
                Player{data,title:heading,on_choose,on_close,resume:last,on_refused:refused}
            };
        }
        Some(Err(error)) => error,
        _ => "Opening recording…".into(),
    };
    let failed = state.read().as_ref().is_some_and(Result::is_err);
    let (heading, id) = if valid && !failed && denied.peek().is_none() {
        (heading, id)
    } else {
        ("Saved recording".to_string(), String::new())
    };
    rsx! {
        section {class:"gs26-r1-workspace", "data-replay-workspace":"", "data-recording":"{id}","data-playing":"false",
            Banner {title:heading,on_choose,on_close}
            div {class:"gs26-r1-playback",
                p {role:"status",class:"gs-card","{message}"}
                if failed && valid {
                    button {r#type:"button",class:"gs-btn",onclick:move |_|revision.with_mut(|n|*n+=1),"Try again"}
                }
            }
        }
    }
}

#[component]
fn Banner(
    title: String,
    on_close: EventHandler<()>,
    on_choose: Option<EventHandler<()>>,
    on_file: Option<EventHandler<FileData>>,
    start: Option<i64>,
    #[props(default)] simulated: bool,
) -> Element {
    rsx! {
        header {class:"gs26-r1-banner gs-card", "data-replay-banner":"",
            span {class:"gs26-r1-tag","Replay · Read only"}
            div {class:"gs26-r1-heading",
                div {class:"gs26-r1-title",
                    strong {"{title}"}
                    if let Some(ms)=start { small {"{format_timestamp_ms_local_datetime(ms)}"} }
                    if simulated { strong {class:"gs26-r1-sim","Simulated data"} }
                }
                div {class:"gs-btn-row gs26-r1-buttons",
                    if let Some(choose)=on_choose {
                        button {class:"gs-btn",r#type:"button","data-replay-choose":"",onclick:move |_|choose.call(()),"Choose recording"}
                    }
                    if let Some(open)=on_file {super::OpenFile {on_open:open}}
                    button {class:"gs-btn gs-btn--ghost",r#type:"button","data-replay-close":"",onclick:move |_|on_close.call(()),"Close replay"}
                }
            }
        }
    }
}

fn has_simulated_data(ctx: &ReplayContext, overlay: &serde_json::Value) -> bool {
    let simulated_source = |source: &str| {
        matches!(
            source,
            "simulated" | "firmware_sim" | "internal_flight_sim" | "predicted"
        )
    };
    ctx.simulated
        || ctx.firmware_sim
        || ctx.hitl_replay
        || ctx.sim_sample_rows > 0
        || simulated_source(&ctx.provenance)
        || ctx.mode_timeline.iter().any(|span| {
            span.hitl_replay || span.provenance.as_deref().is_some_and(simulated_source)
        })
        || overlay["thrust"]["simulated"] == true
        || overlay["series"]
            .as_array()
            .is_some_and(|series| series.iter().any(|s| s["simulated"] == true))
}

fn views(data: &Archive) -> Vec<Choice> {
    let c = &data.context;
    let mut choices = Vec::new();
    let cameras = data
        .cameras
        .choices()
        .into_iter()
        .map(|(id, label)| Choice {
            view: View::Camera(id),
            label,
            unavailable: None,
        })
        .collect::<Vec<_>>();
    let has_track = data.track.as_ref().is_some_and(|t| !t.points.is_empty());
    let available = |view: View, label: &str, ok: bool, reason: &str| Choice {
        view,
        label: label.into(),
        unavailable: (!ok).then(|| reason.to_owned()),
    };
    let has_report = observations::has_recorded_graphs(&data.overlay, data.start, data.end);
    let has_diagram = observations::has_drawings(c);
    if !has_track && has_report {
        choices.extend(cameras.iter().cloned());
    }
    choices.extend([
        available(
            View::Flight,
            "3D flight",
            has_track,
            "This recording has no saved flight path.",
        ),
        available(
            View::Overview,
            "System overview",
            has_diagram || observations::supports_alternate_drawing(c),
            "No system drawing is available for this recording.",
        ),
        available(
            View::Sensors,
            "Sensors",
            !c.series.is_empty(),
            "No sensor data was saved.",
        ),
        available(
            View::Valves,
            "Valves",
            has_diagram && !c.series.is_empty(),
            "No valve observations were saved.",
        ),
        available(
            View::Graphs,
            "Report graphs",
            has_report,
            "No report graph was saved.",
        ),
    ]);
    if has_track || !has_report {
        choices.extend(cameras);
    }
    choices
}

#[derive(Clone)]
struct Cursor {
    data: Loaded,
    profile: String,
    frame: Rc<Frame>,
    playing: bool,
    speed: f64,
}

impl Cursor {
    fn render(&self, id: u64, view: View) -> Element {
        let data = &self.data.0;
        let at_ms = self.frame.at_ms;
        let graphs = view == View::Graphs;
        match view {
            View::Flight => {
                let Some(track) = &data.track else {
                    return rsx! {p {class:"gs-empty","No saved flight path."}};
                };
                let cache = data
                    .owner
                    .as_ref()
                    .map(|o| terrain::ReplayTerrainCache::station(o.base().to_owned()));
                let bundle = data.file.as_ref().and_then(|f| f.terrain_extras.clone());
                rsx! {
                    terrain::RecordedTerrainPane {
                        pane_id:id.to_string(),recording_id:data.context.recording.clone(),track:track.clone(),cursor_ms:at_ms,cache,bundle
                    }
                }
            }
            View::Camera(role) => rsx! {
                cameras::CameraPane {catalog:data.cameras.clone(),track_id:Some(role),at_ms,playing:self.playing,speed:self.speed}
            },
            other => rsx! {
                observations::Observations {
                    view:other, context:data.context.clone(), profile:self.profile.clone(),
                    frame:(*self.frame).clone(),labels:data.labels.clone(),
                    overlay:if graphs {data.overlay.as_ref().clone()} else {serde_json::Value::Null},
                }
            },
        }
    }
}

// Keep fractional milliseconds between ticks. Pausing, scrubbing or setting
// a rate starts the next elapsed interval at the user's action.
#[derive(Clone, Copy)]
struct Clock {
    at: i64,
    changed: f64,
    speed: f64,
    playing: bool,
}

impl Clock {
    fn at(self, now: f64, end: i64) -> i64 {
        if !self.playing {
            return self.at;
        }
        let dt = ((now - self.changed).max(0.0) * self.speed).floor() as i64;
        self.at.saturating_add(dt).min(end)
    }
    fn seek(&mut self, now: f64, ms: i64, end: i64) {
        self.at = ms.min(end);
        self.changed = now;
        self.playing &= self.at < end;
    }
}

#[component]
pub(super) fn Player(
    data: Loaded,
    title: String,
    on_close: EventHandler<()>,
    on_choose: Option<EventHandler<()>>,
    on_file: Option<EventHandler<FileData>>,
    on_refused: Option<EventHandler<u16>>,
    resume: Option<Signal<Option<i64>>>,
) -> Element {
    let doc = &data.0;
    let start = doc.start;
    let end = doc.end;
    let mut position = use_signal(|| {
        resume
            .and_then(|s| *s.peek())
            .unwrap_or(start)
            .clamp(start, end)
    });
    let mut clock = use_signal(|| Clock {
        at: *position.peek(),
        speed: 1.0,
        playing: false,
        changed: monotonic_now_ms(),
    });
    // Only an explicit choice pins a drawing across recorded mode changes.
    let mut profile = use_signal(String::new);
    let show_metadata =
        crate::telemetry_dashboard::remembered_details::is_open("replay.recorded_details", false);
    let availability = data.clone();
    let choices = use_memo(move || views(&availability.0));
    let coarse_revision = use_hook(|| Rc::new(std::cell::Cell::new(0u64)));
    use_effect(move || {
        let at = position();
        if let Some(mut resume) = resume {
            resume.set(Some(at));
        }
    });
    let source = data.clone();
    use_effect(move || {
        let started = clock();
        if !started.playing {
            return;
        }
        let source = source.clone();
        spawn(async move {
            loop {
                sleep_ms(50).await;
                let now = monotonic_now_ms();
                let current = *clock.peek();
                if !current.playing || current.changed != started.changed {
                    return;
                }
                if !source.0.current()
                    || !crate::telemetry_dashboard::live_diagrams::pace::page_visible()
                {
                    let last = *position.peek();
                    let mut stopped = clock.write();
                    stopped.seek(now, last, end);
                    stopped.playing = false;
                    return;
                }
                let at = current.at(now, end);
                position.set(at);
                if at == end {
                    clock.write().seek(now, end, end);
                    return;
                }
            }
        });
    });
    let at = position();
    let playing = clock().playing;
    let speed = clock().speed;
    let (frame, status) = samples::use_samples(data.clone(), position, on_refused);
    let selected_drawing = profile();
    let profile_id = observations::drawing_choice(&doc.context, at, &selected_drawing)
        .unwrap_or_default()
        .to_owned();
    let cursor = Cursor {
        data: data.clone(),
        profile: selected_drawing,
        frame: frame.clone(),
        playing,
        speed,
    };
    let draw = use_callback(move |(id, view): (u64, View)| cursor.render(id, view));
    let revision = coarse_revision.get().wrapping_add(1);
    coarse_revision.set(revision);
    let ctx = &doc.context;
    let source = if doc.file.is_some() {
        "file"
    } else {
        "station"
    };
    let views = ctx.view_ids();
    let simulated = has_simulated_data(ctx, &doc.overlay);
    rsx! {
        section {class:"gs26-r1-workspace", "data-replay-workspace":"", "data-recording":ctx.recording.clone(),
            "data-replay-source":source,"data-at-ms":"{at}","data-playing":"{playing}",
            Banner{title,start:Some(start),simulated,on_choose,on_file,on_close}
            div {class:"gs26-r1-playback",
                if ctx.hitl && views.len()>1 {
                    div {class:"gs-btn-row gs26-r1-drawing",role:"group",aria_label:"Recorded diagram",
                        if views.len()<=3 {
                            span {class:"gs-form-label","Recorded diagram"}
                            for index in [0usize,1,2] {
                                if let Some(id)=views.get(index) {
                                    button { r#type:"button",class:"gs-btn gs-btn--ghost",
                                        aria_pressed:*id==profile_id,
                                        onclick:{let id=id.clone();move |_|profile.set(id.clone())},
                                        "{ctx.view_label(id)}"
                                    }
                                }
                            }
                        } else {
                            label {class:"gs26-r1-drawing","Recorded diagram"
                                select {class:"gs-input",value:"{profile_id}",onchange:move |event|profile.set(event.value()),
                                    for (view_key, id) in list_keys::keyed(views.iter(),|id|(*id).clone()) {
                                        option {key:"{view_key}",value:id.clone(),selected:*id==profile_id,"{ctx.view_label(id)}"}
                                    }
                                }
                            }
                        }
                    }
                }
                div {class:"gs26-r1-content",
                    if let Some(note)=doc.event_note {small {class:"gs-lead","{note}"}}
                    if let Some(reason)=status {small {role:"status",class:"gs-lead","{reason}"}}
                    panes::Panes{choices:choices(),render:draw,revision,camera_ranges:doc.cameras.ranges(),camera_reason:doc.cameras.unavailable_reason()}
                    if let Some(media) = doc.file.as_ref().and_then(|file| file.media.as_ref()).filter(|m|recorded_media_view::has_file_voice(m)) {
                        recorded_media_view::FileVoice { media:media.clone(), at_ms:at, playing, speed }
                    }
                    crate::telemetry_dashboard::RememberedDetails {
                        section_id:"replay.recorded_details", class:"gs-card gs26-r1-details", summary:rsx!{"Recorded details"},
                        if show_metadata {
                            RecordedDetails {ctx:ctx.clone(),view:observations::recorded_mode_at(ctx,at).0.unwrap_or_default().to_owned(),frame:(*frame).clone(),labels:doc.labels.clone(),overlay:doc.overlay.as_ref().clone(),
                            alerts:doc.events.iter().filter(|e|matches!(e.kind.as_str(),"alert"|"warning"|"error"))
                               .map(|e|serde_json::json!({"timestamp_ms":e.timestamp_ms,"message":e.label,"severity":e.kind})).collect::<Vec<_>>()}
                        }
                    }
                }
                div {class:"gs26-r1-transport",
                    timeline::Timeline {
                        start_ms:start,end_ms:end,at_ms:at,playing,speed,events:doc.events.clone(),
                        on_seek:move |ms:i64| {
                            let at=ms.clamp(start,end);
                            clock.write().seek(monotonic_now_ms(),at,end);
                            position.set(at);
                        },
                        on_play:move |enabled:bool|{
                            let now=monotonic_now_ms();
                            let current=clock.peek().at(now,end);
                            let at=if enabled && current>=end {start}else{current};
                            clock.set(Clock{at,changed:now,speed,playing:enabled && at<end});
                            position.set(at);
                        },
                        on_speed:move |value:f64|{
                            let now=monotonic_now_ms();
                            let at=clock.peek().at(now,end);
                            clock.set(Clock{at,changed:now,speed:value,playing:playing && at<end});
                            position.set(at);
                        },
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn banner_recognizes_archive_provenance_without_other_simulation_flags() {
        use serde_json::json;
        let mut ctx = ReplayContext::default();
        for source in [
            "simulated",
            "internal_flight_sim",
            "firmware_sim",
            "predicted",
        ] {
            ctx.provenance = source.into();
            assert!(has_simulated_data(&ctx, &json!({})));
        }
        for source in ["", "unknown", "hardware", "unrecognized"] {
            ctx.provenance = source.into();
            assert!(!has_simulated_data(
                &ctx,
                &json!({"series":[{"simulated":false}]})
            ));
        }
        assert!(has_simulated_data(
            &ctx,
            &json!({"series":[{},{"simulated":true}]})
        ));
        ctx.mode_timeline =
            serde_json::from_value(json!([{"from_ms":20,"provenance":"simulated"}])).unwrap();
        assert!(has_simulated_data(&ctx, &json!({})));
    }

    #[test]
    fn elapsed_time_is_monotonic_rate_scaled_and_clamped() {
        let mut clock = Clock {
            at: 100,
            changed: 300.0,
            speed: 0.25,
            playing: true,
        };
        assert_eq!(clock.at(299.0, 200), 100);
        assert_eq!(clock.at(304.0, 200), 101);
        assert_eq!(clock.at(700.0, 200), 200);
        clock.seek(701.0, 200, 200);
        assert!(!clock.playing);
        clock.seek(702.0, 110, 200);
        assert_eq!(clock.at(900.0, 200), 110);
    }
}
