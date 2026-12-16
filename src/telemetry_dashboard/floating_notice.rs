//! Floating connection notices stay in view without pushing the page
//! down. Each notice minimizes to a small chip that stays visible and
//! expands again on a tap; the choice holds only for the problem it was made
//! for, so a new problem (a new disconnect) always
//! shows expanded. The stack sits at the bottom of the screen in the toast
//! dock (under the toasts, never under each other), clear of the header
//! (Abort) and, on the map, of the map's control column (docs/ui-text.md
//! "Floating notices").
use super::layout::ThemeConfig;
use super::*;

pub(crate) const FLOATING_NOTICE_CSS: &str = include_str!("floating_notice.css");

/// The bottom dock uses the map mount and fullscreen state to avoid its controls.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MapOverlay {
    pub mounted: bool,
    pub fullscreen: bool,
}

pub(crate) static MAP_OVERLAY: GlobalSignal<MapOverlay> = Signal::global(MapOverlay::default);

/// The 3D replay page shows its bar at the bottom: the dock floats above it
/// (`--gs26-replay-bar-h`, set by the replay player), never over the timeline.
pub(crate) static REPLAY_BAR: GlobalSignal<bool> = Signal::global(|| false);

/// When the next station reconnect attempt starts (monotonic ms), while the
/// link waits between attempts; `None` while connected or attempting.
pub(crate) static WS_RETRY_AT_MS: GlobalSignal<Option<f64>> = Signal::global(|| None);

/// Sets the retry time only when it changed (no redraw for the same value).
pub(crate) fn set_retry_at(at_ms: Option<f64>) {
    if *WS_RETRY_AT_MS.peek() != at_ms {
        *WS_RETRY_AT_MS.write() = at_ms;
    }
}

/// A notice is minimized only for the problem (episode) it was minimized for.
pub(crate) fn is_minimized(minimized_for: Option<&str>, episode: &str) -> bool {
    minimized_for == Some(episode)
}

/// Whole seconds until the next attempt, rounded up; `None` when no wait is
/// scheduled or it is due.
pub(crate) fn retry_in_s(retry_at_ms: Option<f64>, now_ms: f64) -> Option<u64> {
    let left = retry_at_ms? - now_ms;
    (left.is_finite() && left > 0.0).then(|| (left / 1000.0).ceil() as u64)
}

/// The station chip's words: the state, and the countdown while waiting.
pub(crate) fn station_chip_label(
    cached: bool,
    has_connected: bool,
    retry_s: Option<u64>,
) -> String {
    if cached {
        return "Saved dashboard".into();
    }
    if !has_connected {
        return "Connecting…".into();
    }
    match retry_s {
        Some(s) => format!("Disconnected · retry {s} s"),
        None => "Disconnected · retrying".into(),
    }
}

/// The problem a station notice is about: a minimize holds until it changes.
/// Every disconnect after a connection is a new one (the established-link
/// count moves on each connection).
pub(crate) fn station_episode(cached: Option<&str>, has_connected: bool, links: u64) -> String {
    match cached {
        Some(msg) => format!("cached:{msg}"),
        None if has_connected => format!("lost:{links}"),
        None => "connecting".into(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ChipIcon {
    Station,
    /// A simulation in progress (a rocket path over a dashed baseline).
    Simulation,
}

impl ChipIcon {
    fn path(self) -> &'static str {
        match self {
            // A signal with a slash: the link is down.
            ChipIcon::Station => {
                "M2 8.5a15 15 0 0 1 20 0M5.5 12a10 10 0 0 1 13 0M9 15.5a5 5 0 0 1 6 0M12 19h.01M3 3l18 18"
            }
            ChipIcon::Simulation => "M4 20c4-1 9-6 12-14M16 6l3-2-1 4M3 21h18",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NoticeColors {
    pub border: String,
    pub background: String,
    pub text: String,
}

impl NoticeColors {
    pub(crate) fn error(theme: &ThemeConfig) -> Self {
        Self {
            border: theme.error_border.clone(),
            background: theme.error_background.clone(),
            text: theme.error_text.clone(),
        }
    }
    pub(crate) fn warning(theme: &ThemeConfig) -> Self {
        Self {
            border: theme.warning_border.clone(),
            background: theme.warning_background.clone(),
            text: theme.warning_text.clone(),
        }
    }
}

/// The station link notice is about this device's own connection: losing the
/// station (or still connecting) is a warning for this viewer, never an error
/// and never shared. A saved dashboard in place of the station's layout stays
/// in the error colours.
pub(crate) fn station_notice_colors(theme: &ThemeConfig, cached_layout: bool) -> NoticeColors {
    if cached_layout {
        NoticeColors::error(theme)
    } else {
        NoticeColors::warning(theme)
    }
}

/// The bottom-right dock the floating notices share with the toasts
/// (`.gs26-toast-dock`, fixed; no layout space). It keeps clear of the map's
/// control column while the map shows and floats over the full-screen map.
#[component]
pub(crate) fn NoticeDock(children: Element) -> Element {
    let map = MAP_OVERLAY.read().clone();
    let replay = *REPLAY_BAR.read();
    rsx! {
        style { {FLOATING_NOTICE_CSS} }
        div {
            class: "gs26-toast-dock",
            "data-floating-map": if map.mounted { "true" } else { "false" },
            "data-floating-over": if map.mounted && map.fullscreen { "fullscreen" } else { "page" },
            "data-floating-replay": if replay { "true" } else { "false" },
            style: "position:fixed; bottom:16px; right:16px; z-index:2200; width:min(420px, calc(100vw - 32px)); display:flex; flex-direction:column-reverse; gap:8px; pointer-events:none;",
            {children}
        }
    }
}

/// The floating notices, lowest in the dock (under the toasts): at most half
/// the screen; two expanded notices share it, each scrolling inside itself.
#[component]
pub(crate) fn FloatingStack(children: Element) -> Element {
    rsx! {
        div { class: "gs26-floating-stack", {children} }
    }
}

/// One floating notice: expanded (title, minimize, the caller's body) or its
/// chip. `episode` names the problem; a minimize holds only for it.
#[component]
pub(crate) fn FloatingNotice(
    /// `data-floating-notice`: "station", "location" or "simulation".
    kind: &'static str,
    /// Extra classes on both forms (e.g. "gs26-connection-notice").
    #[props(default)]
    class: String,
    title: String,
    chip: String,
    icon: ChipIcon,
    episode: String,
    colors: NoticeColors,
    /// "alert" for the station link; "status" for warn-only notices.
    #[props(default = "alert")]
    role: &'static str,
    children: Element,
) -> Element {
    let mut minimized_for = use_signal(|| None::<String>);
    let minimized = is_minimized(minimized_for.read().as_deref(), &episode);
    let color_style = format!(
        "border-color:{};background:{};color:{};",
        colors.border, colors.background, colors.text
    );
    let icon_svg = rsx! {
        svg { class: "gs26-floating-chip-icon", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": "true",
            path { d: "{icon.path()}" }
        }
    };
    if minimized {
        return rsx! {
            button {
                r#type: "button",
                class: "gs26-floating-chip {class}",
                "data-floating-notice": kind,
                "data-floating-state": "minimized",
                "aria-expanded": "false",
                "aria-label": "{title}: {chip}. Show details",
                title: "{title}",
                style: "{color_style}",
                onclick: move |_| minimized_for.set(None),
                {icon_svg}
                span { class: "gs26-floating-chip-text", "{chip}" }
            }
        };
    }
    rsx! {
        aside {
            role: role,
            class: "gs26-floating-notice gs26-layout-notice {class}",
            "data-floating-notice": kind,
            "data-floating-state": "expanded",
            style: "{color_style}",
            div { class: "gs26-floating-notice-head",
                {icon_svg}
                strong { "{title}" }
                button {
                    r#type: "button",
                    class: "gs26-floating-minimize",
                    "aria-expanded": "true",
                    "aria-label": "Minimize {title}",
                    title: "Minimize",
                    onclick: {
                        let episode = episode.clone();
                        move |_| minimized_for.set(Some(episode.clone()))
                    },
                    svg { view_box: "0 0 16 16", "aria-hidden": "true",
                        path { d: "M3 8h10", stroke: "currentColor", "stroke-width": "2", "stroke-linecap": "round", fill: "none" }
                    }
                }
            }
            {children}
        }
    }
}

/// The station link notice: connecting, disconnected (with the countdown to
/// the next attempt and the last reason) or a saved dashboard in use.
#[component]
pub(crate) fn StationNotice(
    cached_error: Option<String>,
    reload_button: Element,
    connect_button: Element,
    on_dismiss_cached: EventHandler<String>,
    colors: NoticeColors,
) -> Element {
    // A redraw every half second while shown, for the countdown.
    let mut tick = use_signal(|| 0u64);
    use_future(move || async move {
        loop {
            super::clock::sleep_ms(500).await;
            let next = tick.peek().wrapping_add(1);
            tick.set(next);
        }
    });
    let _ = *tick.read();
    let connected = *WS_CONNECTED_SIGNAL.read();
    let has_connected = DASHBOARD_HAS_CONNECTED.load(Ordering::Relaxed);
    let retry_s = if connected {
        None
    } else {
        retry_in_s(*WS_RETRY_AT_MS.read(), monotonic_now_ms())
    };
    let cached = cached_error.is_some();
    let chip = station_chip_label(cached, has_connected, retry_s);
    let episode = station_episode(
        cached_error.as_deref(),
        has_connected,
        super::link_resilience::links_established(),
    );
    let reason = (!connected && !cached)
        .then(|| frontend_network_metrics_snapshot().last_disconnect_reason)
        .flatten()
        .filter(|reason| !reason.trim().is_empty());
    let station = auth::station_name();
    rsx! {
        FloatingNotice {
            kind: "station",
            class: "gs26-connection-notice",
            title: "Station connection",
            chip,
            icon: ChipIcon::Station,
            episode,
            colors,
            div { class: "gs26-layout-notice-body",
                if let Some(msg) = cached_error.clone() {
                    p {"Using a saved dashboard. The station layout could not be refreshed."}
                    crate::telemetry_dashboard::RememberedDetails { section_id: "dashboard.saved_layout.connection_details", summary: rsx! {"Connection details"}, pre {"{msg}"}}
                } else {
                    p {
                        if has_connected {
                            {format!("{station} disconnected. Reconnecting automatically; displayed data may be stale.")}
                        } else { {format!("Connecting to {station}…")} }
                    }
                    if !connected {
                        p { class: "gs26-floating-retry", "data-retry-s": retry_s.map(|s| s.to_string()).unwrap_or_default(),
                            match retry_s { Some(s) => format!("Next attempt in {s} s."), None => "Trying now…".to_string() }
                        }
                    }
                    if let Some(reason) = reason {
                        crate::telemetry_dashboard::RememberedDetails { section_id: "dashboard.disconnect.connection_details", summary: rsx! {"Connection details"}, pre {"{reason}"}}
                    }
                }
            }
            div { class: "gs26-layout-notice-actions",
                if cached { {reload_button} }
                else { button { r#type: "button", onclick: move |_| reconnect_and_reload_ui(), "Reconnect now" } }
                {connect_button}
                if let Some(msg) = cached_error {
                    super::dismiss::DismissButton { onclick: move |_| on_dismiss_cached.call(msg.clone()) }
                }
            }
        }
    }
}

/// Location and orientation stay with the map status group, including in full screen.
#[component]
pub(crate) fn LocationNotice(
    label: String,
    #[props(default)] message: Option<String>,
    #[props(default)] on_request: Option<EventHandler<MouseEvent>>,
    #[props(default)] pending: bool,
) -> Element {
    rsx! {
        div { class: "gs26-map-chip gs26-map-location", "data-floating-notice": "location",
            span { role: "status",
                "{label}"
                if let Some(message) = message { " · {message}" }
            }
            if let Some(request) = on_request {
                button { r#type:"button", class:"gs-btn gs-btn--ghost", disabled:pending,
                    onclick:move |event| request.call(event),
                    {translate_text("Allow location")}
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "floating_notice_tests.rs"]
mod tests;
