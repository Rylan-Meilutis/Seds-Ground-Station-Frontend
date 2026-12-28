use super::neutral_request_owner;
use super::{UrlConfig, layout::ThemeConfig};
use crate::telemetry_dashboard::vehicle_tab::VehicleTelemetryBinding;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub(crate) struct LiveStreamConfig {
    #[serde(default)]
    pub program_url: String,
    #[serde(default)]
    pub can_manage_stream: bool,
    #[serde(default)]
    pub can_preview_live: bool,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub default_stream_id: String,
    #[serde(default)]
    pub streams: Vec<LiveStreamSpec>,
    #[serde(default)]
    pub stats: Vec<BroadcastStatSpec>,
    #[serde(default)]
    pub broadcast: BroadcastState,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub(crate) struct BroadcastState {
    #[serde(default)]
    pub comms_audio_enabled: bool,
    #[serde(default = "default_delay")]
    pub delay_seconds: u32,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub featured_stream_id: String,
    #[serde(default)]
    pub hidden_stream_ids: Vec<String>,
    #[serde(default)]
    pub layout: String,
    #[serde(default)]
    pub tiles: Vec<CameraTile>,
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub replay: Option<ReplayPlan>,
    #[serde(default)]
    pub commentary_audio_enabled: bool,
    /// The voice chat and commentary levels in the stream mix, in dB (the
    /// station bounds them, GroundStation26 `voice/stream_gain.rs`).
    #[serde(default)]
    pub comms_audio_gain_db: f32,
    #[serde(default)]
    pub commentary_audio_gain_db: f32,
    #[serde(default)]
    pub interview: InterviewScene,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rundown: Option<super::stream_rundown::Rundown>,
    #[serde(default)]
    pub recorded_replay: Option<RecordedReplayPlan>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct CameraTile {
    pub stream_id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct RecordedReplayPlan {
    pub recording_id: String,
    pub upper_id: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub position_ms: u64,
    pub anchor_server_ms: u64,
    pub speed: f64,
    pub paused: bool,
    pub loop_playback: bool,
    #[serde(default)]
    pub follow_saved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct InterviewScene {
    pub main_stream_id: String,
    pub pip_stream_id: String,
    pub main_audio: bool,
    pub pip_audio: bool,
}
impl Default for InterviewScene {
    fn default() -> Self {
        Self {
            main_stream_id: String::new(),
            pip_stream_id: String::new(),
            main_audio: true,
            pip_audio: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct ReplayCamera {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct ReplayPlan {
    pub id: String,
    pub duration_seconds: u32,
    pub speed: f32,
    pub cameras: Vec<ReplayCamera>,
    pub started_at_ms: u64,
    pub source_end_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub(crate) struct LiveStreamSpec {
    pub id: String,
    pub label: String,
    pub url: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub poster_url: String,
    #[serde(default = "default_true")]
    pub online: bool,
    /// Started by an operator. Cameras are opt-in: an off camera sends
    /// nothing, and viewing it never starts it.
    #[serde(default = "default_true")]
    pub running: bool,
}

/// What a camera view shows for a feed: never a player for a camera that is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CameraState {
    /// The station does not know this camera right now.
    Missing,
    /// No operator started it; it sends nothing.
    Off,
    /// Started; waiting for the camera to connect.
    Starting,
    Live,
}

pub(crate) fn camera_state(feed: Option<&LiveStreamSpec>) -> CameraState {
    match feed {
        None => CameraState::Missing,
        Some(feed) if !feed.running => CameraState::Off,
        Some(feed) if !feed.online => CameraState::Starting,
        Some(_) => CameraState::Live,
    }
}

/// `POST /api/video/streams/{id}/start|stop` reply.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct CameraRunning {
    pub id: String,
    pub running: bool,
}

pub(crate) fn camera_control_path(id: &str, start: bool) -> String {
    let id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    format!(
        "/api/video/streams/{id}/{}",
        if start { "start" } else { "stop" }
    )
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub(crate) struct BroadcastStatSpec {
    pub label: String,
    pub binding: VehicleTelemetryBinding,
    #[serde(default)]
    pub unit: String,
    #[serde(default = "default_precision")]
    pub precision: usize,
}

fn default_delay() -> u32 {
    10
}
fn default_true() -> bool {
    true
}

fn default_precision() -> usize {
    1
}

pub(in crate::telemetry_dashboard) fn media_url(path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        return path.to_string();
    }
    let base = UrlConfig::base_http();
    if base.is_empty() {
        path.to_string()
    } else if path.starts_with('/') {
        format!("{base}{path}")
    } else {
        format!("{base}/{path}")
    }
}

async fn stream_poll_delay() {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(2_000).await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
}

#[component]
pub(crate) fn LiveStreamTab(
    theme: ThemeConfig,
    on_open_voice: EventHandler,
    on_open_media: EventHandler,
    /// Opens the saved-data review (recordings, captures, board SD files).
    #[props(default)]
    on_open_saved_data: Option<EventHandler>,
    /// Opens the 3D flight replay of saved data.
    #[props(default)]
    on_open_flight_replay: Option<EventHandler>,
    #[props(default = false)] manager_mode: bool,
    #[props(default = false)] program_only: bool,
    #[props(default = false)] dedicated: bool,
    /// Mission Live in the dashboard: the System overview covers the
    /// programme's video area while no camera plays (`program_overview`).
    #[props(default)]
    system_overview: Option<super::live_diagrams::OverviewSources>,
) -> Element {
    let authority = neutral_request_owner::use_factory();
    let mut config = use_signal(|| None::<LiveStreamConfig>);
    let mut status = use_signal(|| "Loading broadcast…".to_string());
    let mut edit_mode = use_signal(|| manager_mode);
    // Its programme frames (and the stream manager's) stop when this view goes.
    let frames = super::program_frames::use_owner();
    use_drop(move || super::program_frames::stop_owned(frames));
    use_future(move || {
        authority.run(async move {
            // A local station (demo, replay) has no live broadcast to poll.
            if super::station_link::is_local() {
                return;
            }
            loop {
                match authority.get::<LiveStreamConfig>("/api/live_streams").await {
                    Ok(next) => {
                        status.set(String::new());
                        if config.read().as_ref() != Some(&next) {
                            config.set(Some(next));
                        }
                    }
                    Err(error) => status.set(format!("Camera service unavailable: {error}")),
                }
                stream_poll_delay().await;
            }
        })
    });
    let cfg = config.read().clone().unwrap_or_default();
    let url = media_url(&cfg.program_url);
    if super::station_link::is_local() {
        // Live camera and voice are a station's; a replay shows what was recorded.
        return rsx! {
            div { class:"gs26-program-shell gs26-page", "data-local-station":"true", style:"height:100%;min-height:0;overflow:auto;box-sizing:border-box;color:{theme.text_primary};background:{theme.tab_shell_background};",
                p { class:"gs-notice gs-notice--info", role:"status", "data-testid":"live-camera-needs-station", "Live cameras need a Ground Station." }
                p { class:"gs-notice gs-notice--info", role:"status", "data-testid":"live-voice-needs-station", "Live voice needs a Ground Station." }
                super::recorded_media_view::RecordedMedia {}
            }
        };
    }
    if !authority.current() {
        return neutral_request_owner::retired_notice();
    }
    rsx! {
        style { {r#"
            .gs26-program-shell { height:100%; min-height:0; min-width:0; display:flex; flex-direction:column; overflow:auto; box-sizing:border-box; }
            .gs26-program-header { display:flex; align-items:center; gap:10px; flex-wrap:wrap; padding:4px 0 10px; }
            .gs26-program-header a { color:inherit; }
            .gs26-program-shell button:not(:where([data-main-stream] button)),.gs26-program-shell input,.gs26-program-shell select {font:inherit;min-height:44px;max-width:100%;box-sizing:border-box;border:1px solid #526579;border-radius:10px;padding:8px 12px;background:#172b3a;color:inherit;}
            .gs26-program-shell label {display:flex;flex-direction:column;gap:6px;min-width:0;font-size:14px;}
            .gs26-program-shell input:not([type=checkbox]),.gs26-program-shell select {width:min(100%,16rem);}
            .gs26-program-shell [data-main-stream] { display:block; }
            .gs26-program-shell [data-main-stream] :is(p,h3) {margin:0 0 var(--gs-space-2); overflow-wrap:anywhere;}
            .gs26-program-shell [data-main-stream] button.gs-btn {height:auto !important; min-height:44px; line-height:1.25 !important; white-space:normal; margin:var(--gs-space-1) 0;}
            .gs26-program-shell input[type=range] {width:140px;}
            .gs26-program-shell button:disabled {opacity:.5;}
            .gs26-program-shell input[type=checkbox] {min-height:18px;width:18px;height:18px;padding:0;flex:0 0 auto;}
            .gs26-program-shell label:has(> input[type=checkbox]) {flex-direction:row;align-items:center;min-height:44px;}
            .gs26-program-shell fieldset {border:1px solid #344454;border-radius:10px;margin:0;padding:12px;min-width:0;}
            .gs26-program-workspace > p {align-self:center;justify-self:center;padding:20px;color:#a9b7c4;font-size:14px;}

            .gs26-program-shell[data-program-only=true] {padding:0;overflow:hidden;}
            .gs26-program-shell[data-program-only=true] .gs26-program-stage {min-height:0;flex:1;}

            .gs26-program-stage { position:relative; display:flex; flex-direction:column; width:100%; flex:1 0 420px; min-height:420px; }
            .gs26-program-player { width:100%; flex:1 1 auto; min-height:0; border:0; background:#080d15; }
            .gs26-program-editor { padding:10px 0; }
            .gs26-program-workspace {display:flex;flex-direction:column;flex:1;min-height:0;min-width:0;}
            .gs26-program-workspace[data-manager=true] {gap:12px;}
            .gs26-program-workspace[data-manager=true] > .gs26-program-editor {display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,420px),1fr));gap:12px;align-items:start;padding:0;}

            @media(max-width:500px) { .gs26-program-stage { flex-basis:560px; min-height:560px; } }
            /* The phone's fixed Cut/Fade bar (stream_switcher.css): the last
               controls scroll clear of it. A spacer, not padding: the
               workspace's content overflows its box into the shell's scroll. */
            @media(max-width:640px) { .gs26-program-workspace[data-manager=true]::after { content:""; flex:none; height:calc(72px + env(safe-area-inset-bottom)); } }
        "#} }
        // The broadcast program alone (program_only) is full bleed; otherwise a page with the shared gutter.
        div { class: if program_only { "gs26-program-shell" } else { "gs26-program-shell gs26-page" }, "data-program-only":program_only.to_string(), style:"color:{theme.text_primary};background:{theme.tab_shell_background};",
            if manager_mode && !program_only {
                div { class:"gs26-program-header",
                    strong { if manager_mode { "Stream Manager" } else { "Mission broadcast" } }
                    if !dedicated && crate::auth::can_join_voice() {button { onclick:move |_| on_open_voice.call(()), "Voice Chat" }}
                    if cfg.can_preview_live {
                        button { onclick:move |_| on_open_media.call(()), "Camera recordings" }
                    }
                    // Reviewing saved data reads only; the station decides who may.
                    if crate::auth::can_view_data() {
                        if let Some(open) = on_open_saved_data {
                            button { "data-testid":"stream-open-saved-data", onclick:move |_| open.call(()), "Saved data" }
                        }
                        if let Some(open) = on_open_flight_replay {
                            button { "data-testid":"stream-open-flight-replay", onclick:move |_| open.call(()), "3D flight replay" }
                        }
                    }
                    if cfg.can_manage_stream {
                        button { onclick:move |_| { let next=!*edit_mode.read();edit_mode.set(next); },
                            if *edit_mode.read() { "Hide broadcast settings" } else { "Broadcast settings" }
                        }
                    }
                }
            }
            if manager_mode && config.read().is_some() && !cfg.can_manage_stream { p { "Stream-management permission is required to use these controls." } }
            if !status.read().is_empty() { p { role:"status", "{status}" } }
            div {class:"gs26-program-workspace","data-manager":(manager_mode && cfg.can_manage_stream && !program_only).to_string(),
            if manager_mode && cfg.can_manage_stream && !program_only {
                super::main_stream_control::MainStreamControl {}
                // The visual stream manager carries its own Program monitor.
                super::stream_switcher::StreamSwitcher { broadcast:cfg.broadcast.clone() }
            }
            else if cfg.program_url.is_empty() {p {"Waiting for the delayed broadcast program…"}}
            else {
                div {class:"gs26-program-stage",
                    iframe {id:super::program_overview::PROGRAM_FRAME_ID,class:"gs26-program-player","data-gs26-program":"{frames.0}",src:url,title:"Mission broadcast — delayed video, audio and telemetry",allow:"autoplay; fullscreen; screen-wake-lock"}
                    if let Some(sources) = system_overview.clone() {
                        super::program_overview::ProgramOverview { theme: theme.clone(), sources }
                    }
                }
            }
            // Mission Live for an operator: the motor prediction (a test fire
            // against the live channels, a flight's burn and impulse).
            if system_overview.is_some() && !manager_mode {
                super::motor_prediction_view::MissionMotorPanel { theme: theme.clone() }
                // In flight: the live predicted apogee with its band and age.
                super::live_apogee_view::LiveApogeeCard { theme: theme.clone(), place: "mission".to_string() }
            }
            // Broadcast settings, audio, rundown, instant replay and roles.
            if manager_mode && cfg.can_manage_stream && *edit_mode.read() && !program_only {
                div {class:"gs26-program-editor",
                    super::stream_studio::StreamStudio { broadcast:cfg.broadcast.clone(), program_url:cfg.program_url.clone(), streams:cfg.streams.clone() }
                    super::stream_studio::ReplayControls {broadcast:cfg.broadcast.clone(),streams:cfg.streams.clone()}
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
    fn parses_documented_multi_camera_configuration() {
        let config: LiveStreamConfig =
            serde_json::from_str(include_str!("../../../docs/api-examples/live-streams.json"))
                .expect("live-stream example should remain valid");

        assert_eq!(config.streams.len(), 3);
        assert!(
            config.streams.iter().all(|feed| feed.running),
            "an older station's feeds count as started"
        );
        assert_eq!(config.broadcast.featured_stream_id, "pad-wide");
        assert_eq!(config.stats.len(), 2);
    }

    #[test]
    fn station_camera_listing_decodes_with_running_state() {
        let config: LiveStreamConfig = crate::backend_contract::decode("cameras/live-streams");
        let states: Vec<_> = config
            .streams
            .iter()
            .map(|feed| (feed.id.as_str(), camera_state(Some(feed))))
            .collect();
        assert_eq!(
            states,
            [
                ("pad-wide", CameraState::Live),
                ("infield", CameraState::Off),
                ("tower", CameraState::Starting)
            ]
        );
        assert_eq!(
            config.default_stream_id, "pad-wide",
            "only a live camera is the default"
        );
        assert_eq!(camera_state(None), CameraState::Missing);
        let started: CameraRunning = crate::backend_contract::decode("cameras/start");
        assert!(started.running);
        let stopped: CameraRunning = crate::backend_contract::decode("cameras/stop");
        assert_eq!((stopped.id.as_str(), stopped.running), ("tower", false));
        // The media page reads id, name, live and running from the listing.
        let streams = crate::backend_contract::fixture("cameras/streams");
        for stream in streams.as_array().unwrap() {
            assert!(stream["id"].is_string() && stream["name"].is_string());
            assert!(stream["live"].is_boolean() && stream["running"].is_boolean());
        }
    }

    #[test]
    fn camera_controls_address_one_camera() {
        assert_eq!(
            camera_control_path("pad-wide", true),
            "/api/video/streams/pad-wide/start"
        );
        assert_eq!(
            camera_control_path("pad_wide", false),
            "/api/video/streams/pad_wide/stop"
        );
        assert_eq!(
            camera_control_path("../x?y", true),
            "/api/video/streams/xy/start"
        );
    }
}
