//! Opens a saved file in the read-only Replay workspace or starts the demo dashboard.
use super::{
    TelemetryDashboard,
    layout::ThemeConfig,
    local_station::{self, LocalStation, demo, replay_file},
    station_link,
    workspace::{FilePage, PortableReplay},
};
use crate::telemetry_dashboard::sleep_ms;
use dioxus::html::HasFileData;
use dioxus::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    static PENDING_BUNDLE: std::cell::RefCell<Option<(String, Vec<u8>)>> = const { std::cell::RefCell::new(None) };
}

/// A bundle to open when this route mounts (a flight plan's predicted
/// replay, handed over from the dashboard).
pub(crate) fn queue_bundle(name: String, bytes: Vec<u8>) {
    PENDING_BUNDLE.with(|slot| *slot.borrow_mut() = Some((name, bytes)));
}

pub(crate) fn take_pending_bundle() -> Option<(String, Vec<u8>)> {
    PENDING_BUNDLE.with(|slot| slot.borrow_mut().take())
}

/// Playback speeds offered by the demo dashboard.
const SPEEDS: [u32; 5] = [1, 2, 5, 10, 50];

/// A replay bundle (ZIP) or a portable JSON replay file.
pub(crate) fn open_bytes(name: &str, bytes: &[u8]) -> Result<local_station::Session, String> {
    if local_station::bundle::is_bundle(bytes) {
        local_station::bundle::open(name, bytes)
    } else {
        if bytes.len() > replay_file::MAX_BYTES {
            return Err("Replay exceeds 64 MiB.".into());
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| "The file is neither a .gsreplay bundle nor UTF-8 JSON.".to_string())?;
        replay_file::open(name, text)
    }
}

/// Time into the session as the bar shows it beside the T clock (`mm:ss.s`).
fn position_text(position: i64, start: i64) -> String {
    let d = (position - start).max(0);
    let secs = d / 1000;
    format!("{:02}:{:02}.{}", secs / 60, secs % 60, (d % 1000) / 100)
}

fn new_station(session: local_station::Session) -> Rc<LocalStation> {
    Rc::new(LocalStation::new(session, super::current_wallclock_ms()))
}

/// What the route opens on: the file it was handed or, with none, the demo.
/// A file that does not open is reported and nothing is opened in its place:
/// opening a replay never falls back to demo mode.
pub(crate) fn starting_session(
    replay: Option<&(String, String)>,
    bundle: Option<&(String, Vec<u8>)>,
    opened: Option<Result<(String, Vec<u8>), String>>,
) -> Result<local_station::Session, String> {
    if let Some((name, text)) = replay {
        return replay_file::open(name, text)
            .map_err(|error| format!("Could not open {name}: {error}"));
    }
    if let Some((name, bytes)) = bundle {
        return local_station::bundle::open(name, bytes)
            .map_err(|error| format!("Could not open {name}: {error}"));
    }
    match opened {
        Some(Ok((name, bytes))) => {
            open_bytes(&name, &bytes).map_err(|error| format!("Could not open {name}: {error}"))
        }
        Some(Err(message)) => Err(message),
        None => Ok(demo::session(0)),
    }
}

/// The waiting opened file (another app, or the connection page's **Open
/// replay file**), or why it could not be read. The location of a desktop
/// file is remembered once it opens.
fn take_opened() -> Option<(
    Result<(String, Vec<u8>), String>,
    Option<std::path::PathBuf>,
)> {
    if let Some(message) = crate::opened_file::take_rejection() {
        return Some((Err(message), None));
    }
    crate::opened_file::take_opened().map(|opened| (Ok((opened.name, opened.bytes)), opened.path))
}

/// Adds a replay that opened from a desktop path to the connection page's
/// recent list.
#[cfg_attr(
    any(target_arch = "wasm32", target_os = "android", target_os = "ios"),
    allow(unused_variables)
)]
pub(super) fn remember(name: &str, path: Option<&std::path::Path>) {
    #[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
    if let Some(path) = path {
        crate::recent_replays::record(name, path);
    }
}

/// The banner's headline for a session.
pub(crate) fn banner_title(session: &local_station::Session) -> String {
    match (&session.source, &session.predicted) {
        (local_station::Source::Demo, _) => "Demo mode — no station connected".to_string(),
        (local_station::Source::Replay { .. }, Some(label)) => {
            format!("Predicted replay — {label}")
        }
        (local_station::Source::Replay { file_name }, None) => format!("Replay: {file_name}"),
    }
}

#[derive(Clone)]
struct DemoStation(Rc<LocalStation>);

impl PartialEq for DemoStation {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone)]
enum Preview {
    Demo(DemoStation),
    File(Rc<PortableReplay>),
    Opening(String),
    Error(String),
}

impl Preview {
    fn opened(
        session: Result<local_station::Session, String>,
        path: Option<&std::path::Path>,
    ) -> Self {
        match session {
            Ok(session) if session.is_demo() => Self::Demo(DemoStation(new_station(session))),
            Ok(session) => match PortableReplay::from_session(&session) {
                Ok(file) => {
                    if let local_station::Source::Replay { file_name } = &session.source {
                        remember(file_name, path);
                    }
                    Self::File(Rc::new(file))
                }
                Err(message) => Self::Error(message),
            },
            Err(message) => Self::Error(message),
        }
    }
}

#[component]
pub fn OfflinePreview(
    on_exit: EventHandler<()>,
    theme: ThemeConfig,
    /// Dashboard tab to open on (a main tab id such as "replay").
    #[props(default)]
    page: Option<String>,
    /// A replay file to open instead of the demo: (file name, contents).
    #[props(default)]
    replay: Option<(String, String)>,
    /// A replay bundle (`.gsreplay`) to open instead of the demo.
    #[props(default)]
    bundle: Option<(String, Vec<u8>)>,
    /// The leave button's label (where it goes).
    #[props(default = "Exit".to_string())]
    exit_label: String,
) -> Element {
    let mut preview = use_signal(|| {
        let (opened, path) = match (&replay, &bundle) {
            (None, None) => {
                take_opened().map_or((None, None), |(opened, path)| (Some(opened), path))
            }
            _ => (None, None),
        };
        Preview::opened(
            starting_session(replay.as_ref(), bundle.as_ref(), opened),
            path.as_deref(),
        )
    });
    let entered_demo = use_hook(|| matches!(&*preview.peek(), Preview::Demo(_)));
    let mut revision = use_signal(|| 1u64);

    let on_open = use_callback(move |file: dioxus::html::FileData| {
        let owner = revision.with_mut(|value| {
            *value += 1;
            *value
        });
        let name = file.name();
        preview.set(Preview::Opening(name.clone()));
        spawn(async move {
            let bytes = if file.size() as usize > crate::opened_file::MAX_BYTES {
                Err("The file is larger than 192 MiB.".to_owned())
            } else {
                file.read_bytes().await.map_err(|e| e.to_string())
            };
            if *revision.peek() != owner {
                return;
            }
            let parsed = bytes
                .and_then(|body| open_bytes(&name, &body))
                .map_err(|e| format!("Could not open {name}: {e}"));
            preview.set(Preview::opened(parsed, picked_path(&file).as_deref()));
        });
    });
    // A platform open or a drop supersedes an older, unfinished picker read.
    use_effect(move || {
        let _revision = crate::opened_file::OPENED_FILE_REVISION();
        if let Some((opened, path)) = take_opened() {
            revision.with_mut(|v| *v += 1);
            let parsed = opened.and_then(|(name, bytes)| {
                open_bytes(&name, &bytes).map_err(|e| format!("Could not open {name}: {e}"))
            });
            preview.set(Preview::opened(parsed, path.as_deref()));
        }
    });

    let shell_style = format!(
        "--gs26-local-bar-bg:{};--gs26-local-bar-border:{};--gs26-local-bar-text:{};",
        theme.panel_background, theme.border, theme.text_primary
    );
    let active = preview.read().clone();
    let ticket = revision();
    let mut close = move |_: ()| {
        if *revision.peek() != ticket {
            return;
        }
        revision.with_mut(|v| *v += 1);
        if entered_demo {
            preview.set(Preview::opened(Ok(demo::session(0)), None));
        } else {
            on_exit.call(());
        }
    };
    let body = match active {
        Preview::File(document) => rsx! {
            for (file_key, _) in super::list_keys::keyed([ticket], u64::to_string) {
                FilePage {key:"{file_key}", document:document.clone(), on_close:close, on_replace:on_open}
            }
        },
        Preview::Demo(station) => {
            rsx! { DemoDashboard { station, shell_style, page, on_open, on_exit, exit_label } }
        }
        pending => {
            let (title, message) = match pending {
                Preview::Opening(name) => ("Opening replay", format!("Opening {name}…")),
                Preview::Error(message) => ("No replay open", message),
                _ => unreachable!(),
            };
            rsx! {
                div { class: "gs26-local-station", style: shell_style, "data-source":"none",
                    header { class:"gs26-local-bar", role:"banner", "aria-label":"Replay file",
                        div {class:"gs26-local-bar-title", strong {"{title}"}}
                        div {class:"gs26-local-bar-actions",
                            OpenPreviewFile {on_open}
                            if entered_demo {button {r#type:"button",onclick:move |_|close(()),"Back to demo"}}
                            button {r#type:"button",onclick:move |_|on_exit.call(()),"{exit_label}"}
                        }
                    }
                    p {class:"gs-notice gs26-local-file-status",role:"status","{message}"}
                }
            }
        }
    };
    rsx! {
        style {{include_str!("offline_preview.css")}}
        div { class:"gs26-preview-entry", style:"height:var(--gs26-app-height,100dvh);min-width:0;",
            ondragover:move |e|e.prevent_default(),
            ondrop:move |e| {e.prevent_default(); if let Some(file)=e.files().into_iter().next() {on_open.call(file);}},
            {body}
        }
    }
}

#[component]
fn OpenPreviewFile(on_open: EventHandler<dioxus::html::FileData>) -> Element {
    rsx! {
        label { class:"gs26-local-file-button",
            // The system picker on phones may not recognize the bundle extension.
            input {r#type:"file","aria-label":"Open replay file",onchange:move |e| {
                if let Some(file)=e.files().into_iter().next(){on_open.call(file);}
            }}
            "Open replay file"
        }
    }
}

/// Only the demo mounts the local station, its dashboard and its ticking clock.
#[component]
fn DemoDashboard(
    station: DemoStation,
    shell_style: String,
    page: Option<String>,
    on_open: EventHandler<dioxus::html::FileData>,
    on_exit: EventHandler<()>,
    exit_label: String,
) -> Element {
    let current = station.0;
    let selected = use_hook(|| Rc::new(RefCell::new(None)));
    {
        let selected = selected.clone();
        use_drop(move || {
            let Some(selection) = selected.borrow_mut().take() else {
                return;
            };
            // The final reset logs a seed change. Keep it in the demo's scratch storage.
            super::reset_dashboard_for_new_station();
            drop(selection);
        });
    }
    let mut ready = use_signal(|| 0u64);
    let mut generation = use_signal(|| 1u64);
    let active = current.clone();
    use_effect(move || {
        let epoch = generation();
        if !station_link::local().is_some_and(|s| Rc::ptr_eq(&s, &active)) {
            let mut holder = selected.borrow_mut();
            holder.take();
            *holder = Some(station_link::LocalSelection::install(active.clone()));
        }
        super::reset_dashboard_for_new_station();
        if let Some(page) = page.as_deref() {
            super::persist::set_string(&super::scoped_main_tab_key(), page);
        }
        let owner = active.clone();
        spawn(async move {
            let _ = crate::auth::fetch_session_status(station_link::LOCAL_BASE, false).await;
            if *generation.peek() == epoch
                && station_link::local().is_some_and(|s| Rc::ptr_eq(&s, &owner))
            {
                ready.set(epoch);
            }
        });
    });
    let mut playback = use_signal(|| current.playback(super::current_wallclock_ms()));
    let ticking = current.clone();
    use_future(move || {
        let ticking = ticking.clone();
        async move {
            loop {
                super::live_diagrams::pace::until_visible().await;
                sleep_ms(100).await;
                if super::dashboard_page_visible() {
                    let next = ticking.playback(super::current_wallclock_ms());
                    if *playback.peek() != next {
                        playback.set(next);
                    }
                }
            }
        }
    });
    let p = playback();
    let title = banner_title(&current.session);
    let span = (p.end - p.start).max(1);
    let station_for_play = current.clone();
    let station_for_speed = current.clone();
    let station_for_seek = current.clone();
    let key = format!("local-{}", generation());

    rsx! {

        div { class: "gs26-local-station", style: shell_style, "data-source": "demo",

            header { class: "gs26-local-bar", role: "banner", "aria-label": "Local station",
                div { class: "gs26-local-bar-title",
                    strong { "{title}" }
                    span { "Example data. Controls answer here; nothing is sent." }
                }
                div { class: "gs26-local-bar-transport", role: "toolbar", "aria-label": "Playback",
                    button { r#type: "button", "aria-label": if p.paused { "Play" } else { "Pause" },
                        onclick: move |_| {
                            let now = super::current_wallclock_ms();
                            let at = station_for_play.playback(now);
                            station_for_play.set_speed(at.speed, !at.paused, now);
                        },
                        if p.paused { "▶" } else { "❚❚" }
                    }
                    // The station's own T clock (the header shows the same), then the position.
                    span { class: "gs26-local-bar-clock", "data-testid": "local-clock", "{current.tclock_text(p.position)}" }
                    span { class: "gs26-local-bar-position", "data-testid": "local-position", "{position_text(p.position, p.start)}" }
                    span { class: "gs-badge gs-badge--info", "data-testid": "preview-state", "{super::types::display_flight_state(&p.state)}" }
                    input { r#type: "range", "aria-label": "Position", min: "0", max: "{span}", step: "250", value: "{p.position - p.start}",
                        onchange: move |e| {
                            if let Ok(v) = e.value().parse::<i64>() {
                                let now = super::current_wallclock_ms();
                                station_for_seek.seek(station_for_seek.playback(now).start + v, now);
                                generation.with_mut(|g| *g += 1);
                            }
                        }
                    }
                    select { "aria-label": "Speed", value: "{p.speed as u32}",
                        onchange: move |e| {
                            let now = super::current_wallclock_ms();
                            let paused = station_for_speed.playback(now).paused;
                            station_for_speed.set_speed(e.value().parse().unwrap_or(1.0), paused, now);
                        },
                        for x in SPEEDS { option { value: "{x}", "{x}×" } }
                    }
                }
                div { class: "gs26-local-bar-actions",
                    OpenPreviewFile { on_open }
                    button { r#type: "button", onclick: move |_| on_exit.call(()), "{exit_label}" }
                }
            }
            div { class: "gs26-local-dashboard",
                if ready() == generation() {
                    TelemetryDashboard { key: "{key}" }
                }
            }
        }
    }
}

/// Where a picked or dropped file lives, on a desktop (the recent list).
pub(crate) fn picked_path(_file: &dioxus::html::FileData) -> Option<std::path::PathBuf> {
    #[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
    {
        let path = _file.path();
        if path.is_absolute() && path.is_file() {
            return std::fs::canonicalize(path).ok();
        }
    }
    None
}

#[cfg(test)]
mod tests;
