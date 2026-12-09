//! The 3D replay page: the Map page's map (2D/3D, its layers, markers, stations and floating
//! controls; `MapTab` itself) with a replay clock, a timeline and compact readouts
//! (docs/recorded-vehicle-replay.md).
//!
//! - A recording: `GET /api/recordings/{id}/replay` (its frozen time span) and
//!   `GET /api/recordings/{id}/replay/trajectory?upper_id=N` (the rocket's fixes with the
//!   station's flight phases and events). The live flight ("Go live", offered while the station
//!   has one): `GET /api/flight_phases`, the same document, followed at its newest point.
//! - The track goes to the map through `map_3d::REPLAY_TRACK` (the map then fetches the ground
//!   around it); the clock, the timeline, the readouts and the cursor the maps draw at are
//!   `replay_map.js` (`GS26ReplayMap.mount`), drawn at the display rate.
//! - Names come from the station: phases and event kinds as sent (a `label` when the station
//!   gives one). Nothing here names a vehicle, derives a phase or sends a command.
use super::layout::ThemeConfig;
use super::map_3d::{FlightTrack, REPLAY_TRACK};
use super::*;
use serde_json::json;

/// The player (installed once per page): window.GS26ReplayMap.
const REPLAY_MAP_JS: &str = include_str!("replay_map.js");
/// The one T-clock format (station_ui/rendering/three/tclock.js, made to be inlined: its
/// `export` keywords dropped), so the player needs no module for it.
const TCLOCK_JS: &str = include_str!("../../../station_ui/rendering/three/tclock.js");

/// The install script: the T-clock functions, then the player, once per page.
pub(crate) fn install_js() -> String {
    format!(
        "if(!window.GS26ReplayMap){{(()=>{{{}\n{}}})();}}",
        TCLOCK_JS.replace("export ", ""),
        REPLAY_MAP_JS
    )
}
const REPLAY_CSS: &str = include_str!("replay_view.css");
/// The element the player is mounted on (the page: chips and bar are inside it).
pub(crate) const ROOT_ID: &str = "gs26-replay";
const LIVE_POLL_MS: u32 = 2_000;
/// A track the page accepts (the station caps its trajectory at 8192 points).
const MAX_POINTS: usize = 8_192;
const SPEEDS: [(&str, &str); 7] = [
    ("0.25", "0.25×"),
    ("0.5", "0.5×"),
    ("1", "1×"),
    ("2", "2×"),
    ("4", "4×"),
    ("8", "8×"),
    ("16", "16×"),
];

/// The page's explanation, behind the tools sheet's (i).
const REPLAY_INFO: &str = "The replay draws on the Map page's map: the same imagery, terrain, buildings, stations and controls (layers, 2D/3D, zoom, recenter, compass). The path is drawn up to the replay time and the rocket stands where it was then.\n\nThe timeline spans the whole recording. Its colours are the station's flight phases; the marks are its events (T-0 is the liftoff unless the station names one). Drag it to scrub; arrow keys step 1 s (Shift: 10 s) when it has focus.\n\nAltitude is above the first fix (the pad); speed is the recorded GPS velocity, else the distance between fixes over time. A readout shows only when the recording has a fix at that time.\n\nGo live follows the station's current flight; scrub to look back.";

/// What the page replays.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Source {
    None,
    Live,
    Recording(String),
}

impl Source {
    /// The select's value for this source.
    pub(crate) fn value(&self) -> String {
        match self {
            Source::None => String::new(),
            Source::Live => "live".into(),
            Source::Recording(id) => format!("rec:{id}"),
        }
    }
    pub(crate) fn from_value(value: &str) -> Self {
        match value {
            "live" => Source::Live,
            v => v
                .strip_prefix("rec:")
                .map(|id| Source::Recording(id.to_string()))
                .unwrap_or(Source::None),
        }
    }
}

/// Whether the station has a live flight to follow: its current track has a fix.
pub(crate) fn live_available(doc: Option<&FlightTrack>) -> bool {
    doc.is_some_and(|d| !d.points.is_empty())
}

/// A trajectory reply as the page takes it (too many points: refused).
pub(crate) fn checked_track(track: FlightTrack) -> Result<FlightTrack, String> {
    if track.points.len() > MAX_POINTS {
        return Err("The saved trajectory is too large to replay".into());
    }
    Ok(track)
}

/// The player's options: the recording's time span, live or not, the units and the modules it uses.
pub(crate) fn mount_options(
    range: (Option<i64>, Option<i64>),
    live: bool,
    metric: bool,
) -> serde_json::Value {
    json!({
        "range": {"start_ms": range.0, "end_ms": range.1},
        "live": live,
        "metric": metric,
        "sceneUrl": super::map_3d::three_module_url("replay-scene.js"),
    })
}

/// The script that mounts the player on the page (or hands the same source a newer document:
/// the cursor stays, or keeps following the live end).
pub(crate) fn mount_js(key: &str, doc: &FlightTrack, options: &serde_json::Value) -> String {
    let key = serde_json::to_string(key).unwrap_or_default();
    let doc = serde_json::to_string(doc).unwrap_or_else(|_| "null".into());
    let root = serde_json::to_string(ROOT_ID).unwrap_or_default();
    format!(
        "(async()=>{{try{{const root=document.getElementById({root});if(!root||!window.GS26ReplayMap)return;const doc={doc},opts={options};const c=window.__gs26Replay;\
if(c&&c.root===root&&c.key==={key}){{c.setDoc(doc,{{range:opts.range,live:opts.live}});c.setMetric(opts.metric);return;}}\
root.dataset.replayKey={key};const api=await window.GS26ReplayMap.mount(root,doc,opts);if(root.dataset.replayKey==={key})api.key={key};else api.dispose();}}catch(e){{console.warn('replay',e);}}}})();"
    )
}

const DISPOSE_JS: &str = "(()=>{try{window.__gs26Replay?.dispose();}catch(e){}})();";

/// The replay's T-clock and flight state now (for the signal-loss tools).
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
struct Cursor {
    t: f64,
    #[serde(default)]
    phase: Option<String>,
}

fn icon(path: &'static str) -> Element {
    rsx! {
        svg { view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2.2", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": "true",
            path { d: "{path}" }
        }
    }
}
const ICON_PLAY: &str = "M7 5v14l12-7z";
const ICON_PAUSE: &str = "M8 5v14M16 5v14";
const ICON_BACK: &str = "M11 17 6 12l5-5M18 17l-5-5 5-5";
const ICON_FWD: &str = "M13 17l5-5-5-5M6 17l5-5-5-5";
const ICON_MORE: &str = "M5 12h.01M12 12h.01M19 12h.01";
const ICON_CAMERA: &str = "M4 8h3l2-3h6l2 3h3v11H4zM12 17a4 4 0 1 0 0-8 4 4 0 0 0 0 8z";
const ICON_EVENTS: &str = "M5 21V4M5 4h11l-2 4 2 4H5";

#[component]
pub(in crate::telemetry_dashboard) fn ReplayView(
    theme: ThemeConfig,
    user_gps: Signal<Option<(f64, f64)>>,
    #[props(default = false)] user_location_manual: bool,
    #[props(default = false)] user_heading_manual: bool,
    #[props(default)] user_altitude_m: Option<Signal<Option<f64>>>,
    #[props(default = false)] distance_units_metric: bool,
    #[props(default)] title: Option<String>,
) -> Element {
    // The map draws the replay's rocket, never the live one.
    let rocket_gps = use_signal(|| None::<(f64, f64)>);
    let mut station = use_signal(UrlConfig::base_http);
    let mut selected = use_signal(|| Source::None);
    let mut tools_open = use_signal(|| false);
    let mut cursor = use_signal(Cursor::default);
    let mut recordings = use_resource(move || {
        let _origin = station.read().clone();
        async move { http_get_json::<Vec<vehicle_replay::Recording>>("/api/recordings").await }
    });
    // The live flight, while the page shows (the station pushes or it is polled).
    let mut live_doc = use_signal(|| None::<FlightTrack>);
    use_future(move || async move {
        loop {
            if super::dashboard_page_visible()
                && let Ok(next) = http_get_json::<FlightTrack>("/api/flight_phases").await
                && live_doc.peek().as_ref() != Some(&next)
            {
                live_doc.set(Some(next));
            }
            super::status_push::wait("/api/flight_phases", LIVE_POLL_MS).await;
        }
    });
    // Another station: start again.
    use_future(move || async move {
        loop {
            super::clock::sleep_ms(1_000).await;
            let origin = UrlConfig::base_http();
            if origin != *station.peek() {
                selected.set(Source::None);
                live_doc.set(None);
                station.set(origin);
            }
        }
    });
    let live = live_available(live_doc.read().as_ref());
    // Opening with nothing chosen: the live flight when there is one.
    use_effect(move || {
        if *selected.peek() == Source::None && live_available(live_doc.read().as_ref()) {
            selected.set(Source::Live);
        }
    });
    // A recording: its span and its track (station phases and events).
    let recording = use_resource(move || {
        let source = selected.read().clone();
        let origin = station.read().clone();
        async move {
            let Source::Recording(id) = source else {
                return Ok(None);
            };
            let base = format!(
                "/api/recordings/{}",
                super::vehicle_tab::percent_component(&id)
            );
            let snapshot =
                http_get_json::<vehicle_replay::Snapshot>(&format!("{base}/replay")).await?;
            let track = checked_track(
                http_get_json::<FlightTrack>(&format!(
                    "{base}/replay/trajectory?upper_id={}",
                    snapshot.upper_id
                ))
                .await?,
            )?;
            if UrlConfig::base_http() != origin {
                return Err("Station changed; choose the recording again".to_string());
            }
            Ok::<_, String>(Some((id, snapshot, track)))
        }
    });
    // What plays now: (key, document, span, live).
    let current = use_memo(move || match selected.read().clone() {
        Source::Live => live_doc
            .read()
            .clone()
            .map(|doc| ("live".to_string(), doc, (None, None), true)),
        Source::Recording(id) => recording
            .read()
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .and_then(|r| r.clone())
            .filter(|(rid, _, _)| *rid == id)
            .map(|(rid, snap, doc)| {
                (
                    format!("rec:{rid}"),
                    doc,
                    (snap.start_ms, snap.end_ms),
                    false,
                )
            }),
        Source::None => None,
    });
    use_hook(|| js_eval(&install_js()));
    use_effect(move || {
        let playing = current.read().clone();
        let metric = distance_units_metric;
        match playing {
            Some((key, doc, range, live)) => {
                if REPLAY_TRACK.peek().as_ref() != Some(&doc) {
                    *REPLAY_TRACK.write() = Some(doc.clone());
                }
                js_eval(&mount_js(&key, &doc, &mount_options(range, live, metric)));
            }
            None => {
                js_eval(DISPOSE_JS);
            }
        }
    });
    use_drop(|| {
        js_eval(DISPOSE_JS);
        *REPLAY_TRACK.write() = None;
        *super::floating_notice::REPLAY_BAR.write() = false;
    });
    use_hook(|| *super::floating_notice::REPLAY_BAR.write() = true);

    let error = recordings
        .read()
        .as_ref()
        .and_then(|r| r.as_ref().err().cloned())
        .or_else(|| {
            recording
                .read()
                .as_ref()
                .and_then(|r| r.as_ref().err().cloned())
        });
    let source = selected.read().clone();
    let loading =
        matches!(source, Source::Recording(_)) && current.read().is_none() && error.is_none();
    let has_doc = current.read().is_some();
    let selected_recording = match &source {
        Source::Recording(id) => id.clone(),
        _ => String::new(),
    };
    let items = recordings
        .read()
        .as_ref()
        .and_then(|r| r.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let status_text = if let Some(e) = error.as_ref() {
        format!("Replay unavailable: {e}")
    } else if loading {
        "Loading the recording…".to_string()
    } else if !has_doc {
        if items.is_empty() {
            "No recordings on this station yet.".to_string()
        } else {
            "Choose a recording to replay.".to_string()
        }
    } else {
        String::new()
    };
    let source_value = source.value();
    let chips = rsx! {
        select { class: "gs26-map-chip gs26-replay-source", "aria-label": "Recording to replay", value: "{source_value}",
            onchange: move |e| selected.set(Source::from_value(&e.value())),
            option { value: "", disabled: true, selected: source == Source::None, "Choose a recording" }
            if live || source == Source::Live { option { value: "live", selected: source == Source::Live, "Live flight" } }
            for item in items.iter() {
                option { value: "rec:{item.id}", selected: source == Source::Recording(item.id.clone()),
                    "{item.id}" if item.active { " (recording now)" }
                }
            }
        }
        if has_doc {
            details { class: "gs26-replay-readouts", "data-replay-readouts": "", open: true,
                summary { class: "gs26-map-chip gs26-replay-readouts-chip", "aria-label": "Replay readouts",
                    span { class: "gs26-replay-dot", "data-replay-state-dot": "", hidden: true }
                    span { class: "gs26-replay-chip-text", "data-replay-chip-text": "" }
                }
                div { class: "gs26-replay-card", role: "status", "aria-live": "off",
                    div { class: "gs26-replay-card-head",
                        span { class: "gs26-replay-card-clock", "data-replay-clock": "" }
                        span { class: "gs26-replay-card-state", "data-replay-state": "" }
                    }
                    dl { class: "gs26-replay-rows", "data-replay-rows": "" }
                }
            }
            details { class: "gs26-replay-camera", "data-replay-camera": "",
                summary { class: "gs26-map-chip gs26-replay-camera-chip", "aria-label": "Camera",
                    {icon(ICON_CAMERA)}
                    span { "data-replay-camera-text": "", "Free camera" }
                }
                div { class: "gs26-replay-menu", role: "menu", "aria-label": "Camera",
                    button { r#type: "button", role: "menuitemradio", "data-replay-action": "camera", "data-camera": "follow", "Follow rocket" }
                    button { r#type: "button", role: "menuitemradio", "data-replay-action": "camera", "data-camera": "free", "Free camera" }
                    button { r#type: "button", role: "menuitem", "data-replay-action": "camera", "data-camera": "fit", "Show the whole flight" }
                }
            }
        }
    };
    let footer = rsx! {
        div { class: "gs26-replay-bar", role: "group", "aria-label": "Replay controls", "data-replay-bar": "",
            if has_doc {
                div { class: "gs26-replay-time",
                    span { class: "gs26-replay-clock", "data-replay-clock": "" }
                    span { class: "gs26-replay-state", span { class: "gs26-replay-dot", "data-replay-state-dot": "", hidden: true } span { "data-replay-state": "" } }
                    span { class: "gs26-replay-elapsed", "data-replay-elapsed": "" }
                }
                div { class: "gs26-replay-track", "data-replay-track": "", "data-replay-slider": "", role: "slider", tabindex: "0",
                    "aria-label": "Replay position (seconds from the start)", "aria-valuemin": "0", "aria-valuemax": "0", "aria-valuenow": "0" }
                div { class: "gs26-replay-controls",
                    button { r#type: "button", class: "gs26-replay-btn", "data-replay-action": "step", "data-ms": "-10000", "aria-label": "Back 10 seconds", title: "Back 10 s",
                        {icon(ICON_BACK)} span { class: "gs26-replay-btn-n", "10" } }
                    button { r#type: "button", class: "gs26-replay-btn", "data-replay-action": "step", "data-ms": "-1000", "aria-label": "Back 1 second", title: "Back 1 s",
                        {icon(ICON_BACK)} span { class: "gs26-replay-btn-n", "1" } }
                    button { r#type: "button", class: "gs26-replay-btn gs26-replay-play", "data-replay-action": "toggle", "aria-label": "Play or pause", title: "Play / pause",
                        span { class: "gs26-replay-icon-play", {icon(ICON_PLAY)} }
                        span { class: "gs26-replay-icon-pause", {icon(ICON_PAUSE)} } }
                    button { r#type: "button", class: "gs26-replay-btn", "data-replay-action": "step", "data-ms": "1000", "aria-label": "Forward 1 second", title: "Forward 1 s",
                        span { class: "gs26-replay-btn-n", "1" } {icon(ICON_FWD)} }
                    button { r#type: "button", class: "gs26-replay-btn", "data-replay-action": "step", "data-ms": "10000", "aria-label": "Forward 10 seconds", title: "Forward 10 s",
                        span { class: "gs26-replay-btn-n", "10" } {icon(ICON_FWD)} }
                    select { class: "gs26-replay-speed", "data-replay-speed": "", "aria-label": "Playback speed", title: "Playback speed",
                        for (value, label) in SPEEDS { option { value: "{value}", selected: value == "1", "{label}" } }
                    }
                    details { class: "gs26-replay-events",
                        summary { class: "gs26-replay-btn", "aria-label": "Jump to an event", title: "Events", {icon(ICON_EVENTS)} }
                        div { class: "gs26-replay-menu gs26-replay-menu-up", role: "menu", "aria-label": "Events", "data-replay-events-list": "" }
                    }
                    if live {
                        button { r#type: "button", class: "gs26-replay-live", "data-replay-live": "", "data-replay-action": "live",
                            "aria-label": "Go live: follow the current flight", onclick: move |_| { if *selected.peek() != Source::Live { selected.set(Source::Live); } },
                            span { class: "gs26-replay-live-dot" } "Live"
                        }
                    }
                    button { r#type: "button", class: "gs26-replay-btn", "aria-label": "Replay tools", title: "Replay tools",
                        onclick: move |_| {
                            tools_open.set(true);
                            spawn(async move {
                                if let Ok(c) = document::eval("const r=window.__gs26Replay;dioxus.send(r?{t:r.t,phase:r.state().phase||null}:{t:0});").recv::<Cursor>().await {
                                    cursor.set(c);
                                }
                            });
                        },
                        {icon(ICON_MORE)} }
                }
            } else {
                div { class: "gs26-replay-empty", role: "status",
                    span { "{status_text}" }
                    button { r#type: "button", class: "gs26-replay-btn", "aria-label": "Replay tools", title: "Replay tools", onclick: move |_| tools_open.set(true), {icon(ICON_MORE)} }
                }
            }
            if has_doc && error.is_some() {
                p { class: "gs26-replay-error", role: "status", "{status_text}" }
            }
        }
    };
    let track_points: Vec<super::los_prediction::TrackPoint> = current
        .read()
        .as_ref()
        .map(|(_, doc, _, _)| {
            doc.points
                .iter()
                .map(|p| (p.timestamp_ms, p.latitude, p.longitude, p.altitude_m))
                .collect()
        })
        .unwrap_or_default();
    let now = cursor.read().clone();
    rsx! {
        style { {REPLAY_CSS} }
        div { id: ROOT_ID, class: "gs26-replay-page",
            super::MapTab {
                rocket_gps,
                user_gps,
                user_location_manual,
                user_heading_manual,
                rocket_altitude_m: None,
                user_altitude_m,
                show_header_distance: false,
                show_header_altitude: false,
                distance_units_metric,
                theme: Some(theme.clone()),
                title,
                replay: true,
                chips: Some(chips),
                footer: Some(footer),
            }
        }
        if tools_open() {
            div { class: "gs26-replay-sheet-backdrop", onclick: move |_| tools_open.set(false),
                div { class: "gs26-replay-sheet gs26-modal", role: "dialog", "aria-modal": "true", "aria-label": "Replay tools",
                    style: "background:{theme.panel_background};color:{theme.text_primary};border-color:{theme.border_soft};",
                    onclick: move |e| e.stop_propagation(),
                    div { class: "gs26-replay-sheet-head",
                        super::info_modal::InfoHeading { level: 2, title: "Replay tools".to_string(), info: REPLAY_INFO.to_string() }
                        button { r#type: "button", class: "gs26-replay-btn", "aria-label": "Close", onclick: move |_| tools_open.set(false), "✕" }
                    }
                    div { class: "gs-btn-row",
                        button { r#type: "button", onclick: move |_| { recordings.restart(); live_doc.set(None); }, "Reload recordings" }
                        label { class: "gs26-replay-open-file",
                            input { r#type: "file", "aria-label": "Open a replay file",
                                onchange: move |e| { if let Some(file) = e.files().into_iter().next() { open_replay_file(file); } } }
                            "Open a replay file"
                        }
                    }
                    if !selected_recording.is_empty() {
                        super::vehicle_tab::ReplayFileExport { recording: selected_recording.clone() }
                        super::los_prediction::ReplayPredictionTools {
                            theme: theme.clone(),
                            viewer_element: String::new(),
                            track: track_points,
                            at_ms: now.t as i64,
                            flight_state: now.phase.clone().unwrap_or_default(),
                        }
                    }
                }
            }
        }
    }
}

/// A picked replay file (`.gsreplay` or `.seds-replay.json`) opens in the app's replay view
/// (a local station; its 3D replay page is this one), as a file opened from another app does.
fn open_replay_file(file: dioxus::html::FileData) {
    spawn(async move {
        if file.size() as usize > crate::opened_file::MAX_BYTES {
            return;
        }
        if let Ok(bytes) = file.read_bytes().await {
            let path = super::offline_preview::picked_path(&file);
            crate::opened_file::offer_from(file.name(), bytes.to_vec(), path);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_round_trip_through_the_select() {
        for s in [
            Source::None,
            Source::Live,
            Source::Recording("flight 1.db".into()),
        ] {
            assert_eq!(Source::from_value(&s.value()), s);
        }
        assert_eq!(Source::from_value("rec:"), Source::Recording(String::new()));
    }

    #[test]
    fn go_live_needs_a_live_fix() {
        assert!(!live_available(None));
        assert!(!live_available(Some(&FlightTrack::default())));
        let doc: FlightTrack = serde_json::from_value(json!({"points": [{"timestamp_ms": 1, "latitude": 31.0, "longitude": -102.0, "altitude_m": 900.0}]})).unwrap();
        assert!(live_available(Some(&doc)));
    }

    #[test]
    fn a_trajectory_keeps_the_fields_the_replay_shows() {
        let doc: FlightTrack = serde_json::from_value(json!({
            "upper_id": 9, "truncated": false, "t0_ms": 10,
            "points": [{"timestamp_ms": 1, "latitude": 31.0, "longitude": -102.0, "altitude_m": 900.0, "phase": "boost", "velocity_ned": [1.0, 2.0, -3.0]}],
            "phases": [{"phase": "boost", "start_ms": 0, "end_ms": null}],
            "events": [{"kind": "abort", "t_ms": 5, "label": "Abort (pad)"}]
        }))
        .unwrap();
        let back = serde_json::to_value(checked_track(doc).unwrap()).unwrap();
        assert_eq!(back["points"][0]["velocity_ned"], json!([1.0, 2.0, -3.0]));
        assert_eq!(back["events"][0]["label"], "Abort (pad)");
        assert_eq!(back["t0_ms"], 10);
        let big = FlightTrack {
            points: vec![
                serde_json::from_value(
                    json!({"timestamp_ms": 1, "latitude": 1.0, "longitude": 1.0, "altitude_m": 1.0})
                )
                .unwrap();
                MAX_POINTS + 1
            ],
            ..FlightTrack::default()
        };
        assert!(checked_track(big).is_err());
    }

    #[test]
    fn the_mount_script_reuses_the_player_for_the_same_source() {
        let js = mount_js(
            "rec:a",
            &FlightTrack::default(),
            &mount_options((Some(1), Some(2)), false, true),
        );
        assert!(js.contains("c.key===\"rec:a\"") && js.contains("c.setDoc(doc"));
        assert!(js.contains("GS26ReplayMap.mount(root,doc,opts)"));
        assert!(js.contains("\"start_ms\":1") && js.contains("replay-scene.js"));
    }

    #[test]
    fn the_player_draws_through_the_display_rate_pacer() {
        // replay-scene.js framePacer (the 3D map's): no timers of its own.
        assert!(REPLAY_MAP_JS.contains("framePacer(draw)"));
        assert!(!REPLAY_MAP_JS.contains("setInterval") && !REPLAY_MAP_JS.contains("setTimeout"));
        // The T-clock is inlined (no module import for it).
        let js = install_js();
        assert!(js.contains("function formatTClock(") && !js.contains("export "));
    }
}
