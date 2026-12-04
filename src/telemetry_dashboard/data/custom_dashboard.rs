use super::{latest_telemetry_row, layout::ThemeConfig, persist};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "alloc_budget_tests.rs"]
mod alloc_budget_tests;
#[path = "dashboard_card_values.rs"]
mod card_values;

mod cards;
pub(in crate::telemetry_dashboard) use cards::*;
mod layout_defaults;
pub(in crate::telemetry_dashboard) use layout_defaults::*;
mod storage;
pub(in crate::telemetry_dashboard) use storage::*;
mod choices;
use choices::*;
mod editor;
pub(in crate::telemetry_dashboard) use editor::*;
mod special_cards;
use special_cards::*;
mod telemetry_card;
pub(in crate::telemetry_dashboard) use telemetry_card::*;

/// Cards show the launch aggregate instead of the live 60 s (Settings →
/// Layout → Dashboard; this session only).
pub(in crate::telemetry_dashboard) static DASHBOARD_AGGREGATE: GlobalSignal<bool> =
    Signal::global(|| false);
/// A state dashboard shown regardless of the station state (Settings →
/// Layout → Dashboard; this session only). None: automatic.
pub(in crate::telemetry_dashboard) static DASHBOARD_PREVIEW_PHASE: GlobalSignal<
    Option<super::mission_phase::Phase>,
> = Signal::global(|| None);

fn aggregate_caption() -> &'static str {
    window_caption(super::dashboard_launch_window())
}

fn window_caption(window: Option<(i64, i64)>) -> &'static str {
    match window {
        None => "Launch aggregate unavailable · admitted action time unknown",
        Some((start, end)) if end - start == 30_000 => {
            "30s after Launch admission · retained for this launch session"
        }
        Some(_) => "10min after Launch admission · retained for this launch session",
    }
}

/// The dashboard's view settings, shown in Settings → Layout → Dashboard:
/// launch aggregate or live 60 s, and which state's dashboard to show.
#[component]
pub(in crate::telemetry_dashboard) fn DashboardViewSettings() -> Element {
    // Memos: Settings re-renders only when what it shows changes, not on
    // every clock tick or mission update.
    let window = use_memo(|| {
        let _ = *super::HEADER_CLOCK_TICK.read();
        super::dashboard_launch_window()
    });
    let live_phase = use_memo(|| {
        super::mission_phase::MISSION_PHASE
            .read()
            .as_ref()
            .map(|view| view.phase)
    });
    let window = *window.read();
    let live_phase = *live_phase.read();
    let aggregate = *DASHBOARD_AGGREGATE.read();
    let preview = *DASHBOARD_PREVIEW_PHASE.read();
    let profiles = use_memo(move || {
        let _ = *PROFILE_REVISION.read();
        load_profiles()
    });
    let auto_switch = profiles.read().auto_switch;
    let unavailable = window.is_none();
    rsx! {
        div { class: "gs26-dashboard-view-settings", style: "display:grid;gap:8px;margin:8px 0;",
            div { style: "display:flex;gap:8px;align-items:center;flex-wrap:wrap;",
                button { r#type: "button", disabled: unavailable, onclick: move |_| { *DASHBOARD_AGGREGATE.write() = !aggregate; },
                    if aggregate { "Show live 60s" } else { "Show launch aggregate" }
                }
                small { if unavailable || aggregate { "{window_caption(window)}" } else { "Live · last 60 seconds" } }
            }
            // A drop-down (more than three choices). Settings re-renders this
            // only when what it shows changes (the memos above), so the select
            // is not restyled on every timer tick.
            crate::telemetry_dashboard::settings::form_controls::SettingSelect {
                label: "Show".to_string(),
                aria_label: "Dashboard phase profile".to_string(),
                test_id: "dashboard-phase-profile".to_string(),
                value: preview.map_or("auto", |phase| phase.key()).to_string(),
                options: std::iter::once(crate::telemetry_dashboard::settings::form_controls::SelectOption::new("auto", "Automatic"))
                    .chain(super::mission_phase::Phase::ALL.iter().map(|phase| {
                        crate::telemetry_dashboard::settings::form_controls::SelectOption::new(phase.key(), phase.label())
                    }))
                    .collect::<Vec<_>>(),
                onchange: move |value: String| {
                    *DASHBOARD_PREVIEW_PHASE.write() = super::mission_phase::Phase::from_key(&value);
                },
            }
            small { class: "gs26-phase-profile-caption", "{phase_caption(preview, live_phase, auto_switch)}" }
        }
    }
}

fn phase_caption(
    preview: Option<super::mission_phase::Phase>,
    live_phase: Option<super::mission_phase::Phase>,
    auto_switch: bool,
) -> String {
    match (preview, live_phase) {
        (Some(phase), _) => format!("Previewing the {} dashboard", phase.label()),
        (None, Some(phase)) if auto_switch => {
            format!("{} dashboard · switches with the state", phase.label())
        }
        (None, Some(phase)) => format!(
            "Base dashboard · state {} (automatic switching off)",
            phase.label()
        ),
        (None, None) => "Base dashboard · waiting for the station state".to_string(),
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn CustomDashboard(
    theme: ThemeConfig,
    data_layout: super::layout::DataTabLayout,
    #[props(default)] battery: super::layout::BatteryLayoutConfig,
    #[props(default)] valve_labels: Vec<(usize, String)>,
    #[props(default)] test_fire_mode: bool,
) -> Element {
    // Launch metadata is installed by the parent's effect into the history
    // store. Refresh availability even when no telemetry or editor is active.
    let _ = *super::HEADER_CLOCK_TICK.read();
    // Layout and defaults are edited in Settings → Layout.
    let _ = (&battery, &valve_labels);
    let cards = use_context::<Signal<Vec<Card>>>();
    let extrema_policies = use_memo(use_reactive((&data_layout,), move |(layout,)| {
        cards
            .read()
            .iter()
            .map(|card| card_minmax_policy(&layout, card))
            .collect::<Vec<_>>()
    }));
    let aggregate = *DASHBOARD_AGGREGATE.read();
    // Settings → Layout edits the profiles; reload when it saves.
    let profiles = use_memo(move || {
        let _ = *PROFILE_REVISION.read();
        load_profiles()
    });
    let preview_phase = *DASHBOARD_PREVIEW_PHASE.read();
    let mut cameras = use_signal(super::live_stream_tab::LiveStreamConfig::default);
    let mut camera_error = use_signal(|| "Loading cameras…".to_string());
    use_future(move || async move {
        loop {
            if cards
                .peek()
                .iter()
                .any(|card| card.display == "camera" && card.visible)
            {
                match super::http_get_json::<super::live_stream_tab::LiveStreamConfig>(
                    "/api/live_streams",
                )
                .await
                {
                    Ok(next) => {
                        if *cameras.peek() != next {
                            cameras.set(next);
                        }
                        camera_error.set(String::new());
                    }
                    Err(error) => {
                        cameras.set(Default::default());
                        camera_error.set(format!("Camera service unavailable: {error}"));
                    }
                }
            }
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(2000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
    let snapshot = cards.read().clone();
    let live_phase = super::mission_phase::MISSION_PHASE
        .read()
        .as_ref()
        .map(|view| view.phase);
    let profiles_snapshot = profiles.read().clone();
    let shown_phase = preview_phase.or(if profiles_snapshot.auto_switch {
        live_phase
    } else {
        None
    });
    let view: Vec<(usize, bool)> = phase_view(&snapshot, &profiles_snapshot, shown_phase);
    let mut sections = Vec::new();
    for (index, visible) in &view {
        let card = &snapshot[*index];
        if *visible && !sections.contains(&card.section) {
            sections.push(card.section.clone());
        }
    }
    let phase_key = shown_phase.map(|phase| phase.key()).unwrap_or("base");
    // A section's live telemetry cards (data type, sender), for its one
    // "Waiting for telemetry"; a launch aggregate has its own captions.
    let section_sources = |section: &str| -> Vec<(String, String)> {
        if aggregate {
            return Vec::new();
        }
        view.iter()
            .map(|(index, shown)| (&snapshot[*index], *shown))
            .filter(|(card, shown)| {
                *shown
                    && card.section == section
                    && !matches!(card.display.as_str(), "camera" | "maxima" | "map")
            })
            .map(|(card, _)| (card.data_type.clone(), card.sender.clone()))
            .collect()
    };
    rsx! {section {class:"gs26-custom-dashboard","data-phase-profile":phase_key,style:"color:{theme.text_primary};--card-button-bg:{theme.button_background};--card-button-border:{theme.button_border};--card-button-text:{theme.button_text};",
        style { {r#"
            .gs26-custom-dashboard { container-type:inline-size; }
            .gs26-card-grid { display:grid;grid-template-columns:repeat(12,minmax(0,1fr));gap:12px; }
            .gs26-dashboard-card { grid-column:span 4; }
            .gs26-dashboard-card[data-width=wide] { grid-column:span 8; }
            .gs26-dashboard-card[data-width=full] { grid-column:1 / -1; }
            /* One grid for every section and card kind: three columns, two on
               tablets and phones, one only where two would not fit. */
            @container(max-width:800px) { .gs26-dashboard-card { grid-column:span 6; } .gs26-dashboard-card[data-width=wide] { grid-column:1 / -1; } }
            @container(max-width:480px) { .gs26-dashboard-card .gs26-card-value { font-size:22px !important; } }
            @container(max-width:340px) { .gs26-dashboard-card { grid-column:1 / -1; } }
            .gs26-section-waiting { margin:-4px 0 8px; }
            .gs26-custom-dashboard button, .gs26-custom-dashboard input, .gs26-custom-dashboard select {
                font:inherit; font-size:13px; color:var(--card-button-text); background:var(--card-button-bg);
                border:1px solid var(--card-button-border); border-radius:7px; padding:7px 10px; max-width:100%; box-sizing:border-box;
            }
            .gs26-custom-dashboard button { cursor:pointer; margin:4px 4px 0 0; }
            .gs26-custom-dashboard button:disabled { opacity:.5; cursor:default; }
            .gs26-custom-dashboard input:not([type=checkbox]), .gs26-custom-dashboard select { width:100%; }
            .gs26-custom-dashboard button:focus-visible, .gs26-custom-dashboard input:focus-visible, .gs26-custom-dashboard select:focus-visible { outline:2px solid #38bdf8; outline-offset:2px; }
        "#} }
        // The view settings live in Settings → Layout → Dashboard; a view
        // other than live and automatic says so, with a way back.
        if aggregate || preview_phase.is_some() {
            div {class:"gs26-dashboard-view-note",role:"status",style:"display:flex;gap:8px;align-items:center;flex-wrap:wrap;font-size:12px;",
                if aggregate {
                    small {"Launch aggregate · {aggregate_caption()}"}
                    button {r#type:"button",onclick:move |_| { *DASHBOARD_AGGREGATE.write() = false; },"Show live 60s"}
                }
                if let Some(phase) = preview_phase {
                    small {class:"gs26-phase-profile-caption","Previewing the {phase.label()} dashboard"}
                    button {r#type:"button",onclick:move |_| { *DASHBOARD_PREVIEW_PHASE.write() = None; },"Back to automatic"}
                }
            }
        }
        for section in sections {
            h3 {"{section}"}
            {
                // Live telemetry cards only: a launch aggregate has its own captions.
                let sources = section_sources(&section);
                rsx! { SectionWaiting { sources } }
            }
            div {class:"gs26-card-grid",
                for (index,card,shown) in view.iter().map(|(index,shown)|(*index,&snapshot[*index],*shown)).filter(|(_,c,shown)|c.section==section && *shown) {
                    div {key:"card-{index}",class:"gs26-dashboard-card","data-card-id":card.id.clone(),"data-width":card.width.clone(),"data-display":card.display.clone(),style:"min-width:0;border:1px solid #475569;border-radius:8px;padding:12px;background:{theme.panel_background_alt};",
                        if shown {
                            if card.display == "camera" { CameraCard {card:card.clone(),config:cameras.read().clone(),error:camera_error.read().clone()} }
                            else if card.display == "maxima" { MaximaCard {card:card.clone()} }
                            else if card.display == "map" { MiniMapCard {card:card.clone(),dom_id:format!("gs26-mini-map-{}",card.id)} }
                            else { TelemetryCard {card:display_card(card.clone(),test_fire_mode), aggregate, section_sources:section_sources(&card.section), thrust:test_fire_mode && card.data_type=="LOADCELL_WEIGHT_KG", show_min_max:extrema_policies.read().get(index).copied().unwrap_or(card.display=="trend")} }
                        }
                    }
                }
            }
        }
    }}
}

/// Draw actual timestamps, breaking across telemetry outages. The launch view
/// uses the full requested window, so absent portions remain visibly empty.
#[cfg(test)]
fn trend_path(samples: &[super::dashboard_history::Sample], window: Option<(i64, i64)>) -> String {
    card_values::trend_geometry(samples, window).path
}

#[cfg(test)]
mod trend_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod phase_tests;
