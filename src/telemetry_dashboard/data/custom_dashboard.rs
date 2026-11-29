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
    let mut aggregate = use_signal(|| false);
    // Settings → Layout edits the profiles; reload when it saves.
    let profiles = use_memo(move || {
        let _ = *PROFILE_REVISION.read();
        load_profiles()
    });
    let mut preview_phase = use_signal(|| None::<super::mission_phase::Phase>);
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
    let shown_phase = (*preview_phase.read()).or(if profiles_snapshot.auto_switch {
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
    let phase_caption = match (*preview_phase.read(), live_phase) {
        (Some(phase), _) => format!("Previewing the {} dashboard", phase.label()),
        (None, Some(phase)) if profiles_snapshot.auto_switch => {
            format!("{} dashboard · switches with the state", phase.label())
        }
        (None, Some(phase)) => format!(
            "Base dashboard · state {} (automatic switching off)",
            phase.label()
        ),
        (None, None) => "Base dashboard · waiting for the station state".to_string(),
    };
    rsx! {section {class:"gs26-custom-dashboard","data-phase-profile":phase_key,style:"color:{theme.text_primary};--card-button-bg:{theme.button_background};--card-button-border:{theme.button_border};--card-button-text:{theme.button_text};",
        style { {r#"
            .gs26-custom-dashboard { container-type:inline-size; }
            .gs26-card-grid { display:grid;grid-template-columns:repeat(12,minmax(0,1fr));gap:12px; }
            .gs26-dashboard-card { grid-column:span 4; }
            .gs26-dashboard-card[data-width=wide] { grid-column:span 8; }
            .gs26-dashboard-card[data-width=full] { grid-column:1 / -1; }
            @container(max-width:800px) { .gs26-dashboard-card { grid-column:span 6; } .gs26-dashboard-card[data-width=wide] { grid-column:1 / -1; } }
            @container(max-width:480px) { .gs26-dashboard-card { grid-column:1 / -1; } }
            .gs26-custom-dashboard button, .gs26-custom-dashboard input, .gs26-custom-dashboard select {
                font:inherit; font-size:13px; color:var(--card-button-text); background:var(--card-button-bg);
                border:1px solid var(--card-button-border); border-radius:7px; padding:7px 10px; max-width:100%; box-sizing:border-box;
            }
            .gs26-custom-dashboard button { cursor:pointer; margin:4px 4px 0 0; }
            .gs26-custom-dashboard button:disabled { opacity:.5; cursor:default; }
            .gs26-custom-dashboard input:not([type=checkbox]), .gs26-custom-dashboard select { width:100%; }
            .gs26-custom-dashboard button:focus-visible, .gs26-custom-dashboard input:focus-visible, .gs26-custom-dashboard select:focus-visible { outline:2px solid #38bdf8; outline-offset:2px; }
        "#} }
        div {style:"display:flex;gap:10px;align-items:center;flex-wrap:wrap;",
            button {disabled:super::dashboard_launch_window().is_none(),onclick:move |_| {let next=!*aggregate.read();aggregate.set(next);},
                if *aggregate.read() {"Show live 60s"}else{"Show launch aggregate"}
            }
            small {if super::dashboard_launch_window().is_none() {"Launch aggregate unavailable · admitted action time unknown"}else if *aggregate.read() {
                if super::dashboard_launch_window().is_some_and(|(start,end)|end-start==30_000) {"30s after Launch admission · retained for this launch session"}
                else {"10min after Launch admission · retained for this launch session"}
            }else{"Live · last 60 seconds"}}
            span {style:"display:contents;",
                label {style:"display:flex;gap:6px;align-items:center;",
                    "Show "
                    select {aria_label:"Dashboard phase profile",style:"width:auto;",
                        onchange:move |e:Event<FormData>| preview_phase.set(super::mission_phase::Phase::from_key(&e.value())),
                        option {value:"auto",selected:preview_phase.read().is_none(),"Automatic"}
                        for phase in super::mission_phase::Phase::ALL {
                            option {value:phase.key(),selected:*preview_phase.read()==Some(phase),"{phase.label()}"}
                        }
                    }
                }
                small {class:"gs26-phase-profile-caption","{phase_caption}"}
            }
        }
        for section in sections {
            h3 {"{section}"}
            div {class:"gs26-card-grid",
                for (index,card,shown) in view.iter().map(|(index,shown)|(*index,&snapshot[*index],*shown)).filter(|(_,c,shown)|c.section==section && *shown) {
                    div {key:"card-{index}",class:"gs26-dashboard-card","data-card-id":card.id.clone(),"data-width":card.width.clone(),"data-display":card.display.clone(),style:"min-width:0;border:1px solid #475569;border-radius:8px;padding:12px;background:{theme.panel_background_alt};",
                        if shown {
                            if card.display == "camera" { CameraCard {card:card.clone(),config:cameras.read().clone(),error:camera_error.read().clone()} }
                            else if card.display == "maxima" { MaximaCard {card:card.clone()} }
                            else if card.display == "map" { MiniMapCard {card:card.clone(),dom_id:format!("gs26-mini-map-{}",card.id)} }
                            else { TelemetryCard {card:display_card(card.clone(),test_fire_mode), aggregate:*aggregate.read(), thrust:test_fire_mode && card.data_type=="LOADCELL_WEIGHT_KG", show_min_max:extrema_policies.read().get(index).copied().unwrap_or(card.display=="trend")} }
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
