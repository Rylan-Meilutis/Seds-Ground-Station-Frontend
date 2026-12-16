//! Presentation of the workspace's recorded network-time cursor.
use crate::telemetry_dashboard::dashboard_messages::{
    format_timestamp_ms_clock, format_timestamp_ms_local_datetime,
};
use crate::telemetry_dashboard::{PREFERRED_CLOCK_24H, js_eval, list_keys};
use dioxus::prelude::*;
use serde::Deserialize;
use std::sync::atomic::{AtomicUsize, Ordering};

const SPEEDS: [f64; 6] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0];
static NEXT_TIMELINE: AtomicUsize = AtomicUsize::new(1);

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(super) struct Event {
    pub id: String,
    pub timestamp_ms: i64,
    #[serde(default)]
    pub kind: String,
    pub label: String,
    #[serde(default, alias = "provenance")]
    pub source: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Interval {
    start: i64,
    end: i64,
}

impl Interval {
    fn new(start: i64, end: i64) -> Option<Self> {
        (start <= end).then_some(Self { start, end })
    }

    fn fraction(self, stamp: i64) -> f64 {
        if self.start == self.end {
            return 0.0;
        }
        let span = i128::from(self.end) - i128::from(self.start);
        let offset = i128::from(stamp.clamp(self.start, self.end)) - i128::from(self.start);
        offset as f64 / span as f64
    }

    fn keyboard(self, key: &Key, at: i64) -> Option<i64> {
        let next = match key {
            Key::Home => self.start,
            Key::End => self.end,
            Key::ArrowLeft | Key::ArrowDown => at.saturating_sub(1000),
            Key::ArrowRight | Key::ArrowUp => at.saturating_add(1000),
            _ => return None,
        };
        Some(next.clamp(self.start, self.end))
    }
}

fn listed_events(mut events: Vec<Event>, start: i64, end: i64) -> Vec<Event> {
    events.retain(|row| (start..=end).contains(&row.timestamp_ms));
    events.sort_by_key(|row| row.timestamp_ms);
    events
}

fn with_millis(clock: &str, timestamp_ms: i64) -> String {
    if clock == "--:--:--" {
        return clock.to_owned();
    }
    let (time, period) = clock.split_once(' ').unwrap_or((clock, ""));
    let fraction = timestamp_ms.rem_euclid(1000);
    if period.is_empty() {
        format!("{time}.{fraction:03}")
    } else {
        format!("{time}.{fraction:03} {period}")
    }
}

pub(in crate::telemetry_dashboard::replay) fn clock_label(timestamp_ms: i64) -> String {
    with_millis(&format_timestamp_ms_clock(timestamp_ms), timestamp_ms)
}

fn date_label(timestamp_ms: i64) -> String {
    let datetime = format_timestamp_ms_local_datetime(timestamp_ms);
    datetime.split(' ').next().unwrap_or(&datetime).to_owned()
}

fn elapsed_label(ms: i64) -> String {
    let seconds = ms / 1000;
    let minutes = seconds / 60;
    let mut value = if minutes == 0 {
        seconds.to_string()
    } else if minutes < 60 {
        format!("{minutes}:{:02}", seconds % 60)
    } else {
        format!("{}:{:02}:{:02}", minutes / 60, minutes % 60, seconds % 60)
    };
    let fraction = ms % 1000;
    if fraction != 0 {
        value.push_str(format!(".{fraction:03}").trim_end_matches('0'));
    }
    if minutes == 0 {
        value.push_str(" s");
    }
    value
}

#[component]
pub(super) fn Timeline(
    start_ms: i64,
    end_ms: i64,
    at_ms: i64,
    playing: bool,
    speed: f64,
    events: Vec<Event>,
    on_seek: EventHandler<i64>,
    on_play: EventHandler<bool>,
    on_speed: EventHandler<f64>,
) -> Element {
    let id = use_hook(|| NEXT_TIMELINE.fetch_add(1, Ordering::Relaxed));
    let mut open = use_signal(|| false);
    let rows = use_memo(use_reactive(
        (&events, &start_ms, &end_ms),
        |(events, start, end)| listed_events(events, start, end),
    ));
    let close = use_callback(move |_: ()| {
        open.set(false);
        super::restore_focus(&format!("#r1-events-{id}"), None);
    });
    let Some(bounds) = Interval::new(start_ms, end_ms) else {
        return rsx! { p { "No recorded time interval is available." } };
    };
    let at = at_ms.clamp(start_ms, end_ms);
    let clock = clock_label(at);
    let date = date_label(at);
    let elapsed = elapsed_label(at.saturating_sub(start_ms));
    let duration = elapsed_label(end_ms.saturating_sub(start_ms));
    let crosses_date = date_label(start_ms) != date_label(end_ms);
    let count = rows.read().len();
    let instant = start_ms == end_ms;
    let button = if playing { "Pause" } else { "Play" };
    rsx! {
        section { class:"gs26-r1-timeline", "data-r1-timeline":"", aria_label:"Replay timeline",
            TickRail { id, bounds, rows, progress:bounds.fraction(at),
                input {
                    class:"gs26-r1-range", r#type:"range", min:"{start_ms}", max:"{end_ms}", step:"1",
                    value:"{at}", disabled:instant, aria_label:"Recording time", aria_valuetext:"{date} {clock}",
                    aria_describedby:"r1-keys-{id}", "data-r1-scrubber":"",
                    oninput:move |event| {
                        if let Ok(time) = event.value().parse::<i64>() {
                            on_seek.call(time.clamp(start_ms, end_ms));
                        }
                    },
                    onkeydown:move |event| {
                        if let Some(time) = bounds.keyboard(&event.key(), at) {
                            event.prevent_default();
                            event.stop_propagation();
                            on_seek.call(time);
                        }
                    }
                }
            }
            span { id:"r1-keys-{id}", class:"gs26-r1-sr",
                "Arrow keys move one second. Home and End move to the first and last recorded times."
            }
            div { class:"gs26-r1-timeline-bar",
                div { class:"gs26-r1-readout",
                    span { class:"gs26-r1-clock-label", title:"{date}", "Network time"
                        if crosses_date { " · {date}" }
                    }
                    strong { "data-r1-at-ms":"{at}", title:"{date} {clock}", "{clock}" }
                    span { class:"gs26-r1-elapsed",
                        span { class:"gs26-r1-sr", "Elapsed " }
                        "{elapsed} of {duration}"
                    }
                }
                div { class:"gs26-r1-timeline-actions",
                    button { r#type:"button", class:"gs-btn gs-btn--primary", disabled:instant,
                        "data-r1-play":"", onclick:move |_|on_play.call(!playing), "{button}" }
                    span { class:"gs26-r1-speed",
                        select { aria_label:"Playback speed", "data-r1-speed":"", value:"{speed}", disabled:instant,
                            onchange:move |event| {
                                if let Ok(rate) = event.value().parse::<f64>()
                                    && SPEEDS.contains(&rate) {
                                    on_speed.call(rate);
                                }
                            },
                            for rate in SPEEDS {
                                option { value:"{rate}", selected:rate==speed, "{rate}×" }
                            }
                        }
                    }
                    button { r#type:"button", id:"r1-events-{id}", class:"gs-btn gs-btn--ghost",
                        "data-r1-events":"", aria_haspopup:"dialog", onclick:move |_|open.set(true),
                        "Events ({count})" }
                }
            }
            if open() {
                EventList { id, bounds, rows, onclose: close, on_seek }
            }
        }
    }
}

#[component]
fn TickRail(
    id: usize,
    bounds: Interval,
    rows: Memo<Vec<Event>>,
    progress: f64,
    children: Element,
) -> Element {
    let clock24 = *PREFERRED_CLOCK_24H.read();
    use_drop(move || js_eval(&format!("window.gs26ReplayTicks?.dispose({id});")));
    rsx! {
        div {
            id:"r1-rail-{id}", class:"gs26-r1-rail",
            "data-start-ms":"{bounds.start}", "data-end-ms":"{bounds.end}", "data-clock24":"{clock24}",
            onmounted:move |_| {
                let scripts = concat!(include_str!("../../../../assets/browser/time_axis.js"), "\n",
                    include_str!("timeline/axis.js"));
                js_eval(&format!("{scripts}\nwindow.gs26ReplayTicks.mount({id});"));
            },
            EventMarkers { bounds, rows }
            div { class:"gs26-r1-scrub-line",
                div { class:"gs26-r1-progress", aria_hidden:"true",
                    span { style:"width:{100.0 * progress}%;" }
                }
                {children}
            }
            div { class:"gs26-r1-ticks", "data-r1-ticks":"", aria_hidden:"true" }
        }
    }
}

#[component]
fn EventMarkers(bounds: Interval, rows: Memo<Vec<Event>>) -> Element {
    rsx! {
        div { class:"gs26-r1-markers", aria_hidden:"true",
            for (marker_key, event) in list_keys::keyed(rows.read().iter(), |event| format!("{}-{}", event.timestamp_ms, event.id)) {
                span { key:"{marker_key}", class:"gs26-r1-mark",
                    "data-r1-marker-ms":"{event.timestamp_ms}",
                    "data-r1-at-end":"{bounds.start < bounds.end && event.timestamp_ms == bounds.end}",
                    style:"left:{100.0 * bounds.fraction(event.timestamp_ms)}%;",
                    span { "{event.label}" }
                }
            }
        }
    }
}

#[component]
fn EventList(
    id: usize,
    bounds: Interval,
    rows: Memo<Vec<Event>>,
    onclose: EventHandler<()>,
    on_seek: EventHandler<i64>,
) -> Element {
    let date = date_label(bounds.start);
    let crosses_date = date != date_label(bounds.end);
    rsx! {
        dialog {
            class:"gs26-r1-event-dialog", id:"r1-event-list-{id}", "data-r1-event-dialog":"",
            aria_labelledby:"r1-event-heading-{id}",
            onmounted:move |_|js_eval(&format!("(()=>{{const d=document.getElementById('r1-event-list-{id}');if(d&&!d.open){{d.showModal();d.querySelector('button')?.focus()}}}})()")),
            oncancel:move |event| { event.prevent_default(); onclose.call(()); },
            onkeydown:move |event| if event.key()==Key::Escape {
                event.prevent_default(); event.stop_propagation(); onclose.call(());
            },
            header { h2 { id:"r1-event-heading-{id}", "Recorded events" }
                button { r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_|onclose.call(()), "Close" }
            }
            if crosses_date { p { "Network time" } } else {
                p { "Network time · " span { class:"gs26-r1-event-date", "{date}" } }
            }
            if rows.read().is_empty() {
                p { "No recorded events." }
            } else {
                ol {
                    for (event_key, row) in list_keys::keyed(rows.read().iter(), |row| format!("{}-{}", row.timestamp_ms, row.id)) {
                        {
                            let stamp = row.timestamp_ms;
                            let clock = clock_label(stamp);
                            let label = if row.label.is_empty() { row.kind.as_str() } else { row.label.as_str() };
                            rsx! {
                                li { key:"{event_key}", "data-r1-event-id":"{row.id}", "data-r1-event-ms":"{stamp}",
                                    div {
                                        span { class:"gs26-r1-event-time",
                                            if crosses_date { "{date_label(stamp)} " }
                                            "{clock}"
                                        }
                                        strong { "{label}" }
                                        if !row.source.is_empty() { span { class:"gs26-r1-source", "{row.source}" } }
                                    }
                                    button { r#type:"button", class:"gs-btn gs-btn--ghost",
                                        aria_label:"Jump to {label} at {clock}", "data-r1-jump":"",
                                        onclick:move |_| { on_seek.call(stamp); onclose.call(()); }, "Jump" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "timeline/tests.rs"]
mod tests;
