//! DAQ signal generator / ADC validation. Drives the DAQ's DAC1 outputs on
//! P10 through the GS (`/api/daq/dac*`), plots expected against measured for
//! a looped-back input and runs the DC sweep. The GS owns gating, clamping
//! and the keepalive lease; this view only requests and reports.
use super::daq_dac_model::{
    ConfigDraft, CustomKind, DacChannel, DacInput, DacStatus, DacUpload, Polarity, SweepPreset,
    SweepReport, SweepStatus, Validation, ValidationAnalysis, Waveform, accepted_reply,
    channel_label, clamped_text, config_body, daq_state_text, disable_block_reason, disable_body,
    disable_reason_text, enable_block_reason, fmt_opt, operator_error, plot_geometry, range_hint,
    result_text, status_age_text, sweep_body, sweep_progress_text, validation_body,
};
use super::daq_dac_preview::{
    Preview, STOP_AUDIO_SCRIPT, WAV_MAX_BYTES, achieved_text, audio_note, audio_preview,
    play_script, preview_plot, wav_to_base64,
};
use super::data_chart::{SeriesSwatch, series_color};
use super::layout::ThemeConfig;
use crate::telemetry_dashboard::sleep_ms;
use dioxus::prelude::*;
use serde_json::Value;

mod channel;
use channel::*;
mod validation;
use validation::*;
mod custom;
use custom::*;

const COMMAND: &str = "DaqDacControl";
const PLOT_W: f64 = 640.0;
const PLOT_H: f64 = 220.0;
const PLOT_PAD: f64 = 12.0;

/// Posts with this view's ordinary owner; a response for a retired view is dropped.
fn post_json(
    path: &'static str,
    body: Value,
    mut done: impl FnMut(Result<Value, String>) + 'static,
) {
    let owner = match super::recording_download::ExportOwner::capture_ordinary_selected(|| true) {
        Ok(owner) => owner,
        Err(error) => {
            done(Err(error));
            return;
        }
    };
    let request =
        super::station_settings_request::post_captured::<_, Value>(path, &body, Ok(owner.clone()));
    spawn(async move {
        let result = request.await;
        if !owner.is_current() {
            return;
        }
        done(accepted_reply(result));
    });
}

fn rrls() -> bool {
    crate::auth::current_status().station_role.as_deref() == Some("rrls")
}

fn button_style(theme: &ThemeConfig) -> String {
    format!(
        "min-height:44px; padding:8px 14px; border-radius:8px; border:1px solid {}; background:{}; color:{}; font:inherit; cursor:pointer;",
        theme.border, theme.button_background, theme.text_primary
    )
}

fn danger_button_style(theme: &ThemeConfig) -> String {
    format!(
        "min-height:44px; padding:8px 14px; border-radius:8px; border:2px solid {}; background:{}; color:{}; font:inherit; font-weight:700; cursor:pointer;",
        theme.error_border, theme.error_background, theme.error_text
    )
}

fn field_style(theme: &ThemeConfig) -> String {
    format!(
        "padding:8px; border-radius:6px; background:{}; color:{}; border:1px solid {}; font:inherit; max-width:100%; box-sizing:border-box; min-width:0;",
        theme.button_background, theme.text_primary, theme.border
    )
}

const DAQ_DAC_SECTION: &str = "boards.daq_dac_panel";

#[component]
pub(in crate::telemetry_dashboard) fn DaqDacPanel(theme: ThemeConfig) -> Element {
    // Shown or hidden as the operator last left it (remembered section).
    let expanded = use_signal(|| super::remembered_details::load(DAQ_DAC_SECTION).unwrap_or(false));
    let mut status = use_signal(|| None::<DacStatus>);
    let mut status_error = use_signal(|| None::<String>);
    let mut validation = use_signal(|| None::<Validation>);
    let mut validation_error = use_signal(|| None::<String>);
    let mut sweep = use_signal(|| None::<SweepStatus>);
    let mut drafts = use_signal(|| [ConfigDraft::default(), ConfigDraft::default()]);
    let mut drafts_loaded = use_signal(|| [false, false]);
    let mut target = use_signal(String::new);
    let mut val_channel = use_signal(|| 0_u8);
    let mut attenuation = use_signal(|| "1.0".to_string());
    let mut polarity = use_signal(|| Polarity::SMinus);
    let mut target_loaded = use_signal(|| false);

    // Status drives the active banner even while collapsed; validation and
    // sweep are read only while the panel is open.
    use_future(move || async move {
        loop {
            let open = *expanded.peek();
            match super::http_get_json::<DacStatus>("/api/daq/dac").await {
                Ok(next) => {
                    let mut loaded = *drafts_loaded.peek();
                    let mut next_drafts = drafts.peek().clone();
                    for channel in &next.channels {
                        let i = channel.channel as usize;
                        if i < 2 && !loaded[i] {
                            next_drafts[i] = ConfigDraft::from_channel(channel);
                            loaded[i] = true;
                        }
                    }
                    if loaded != *drafts_loaded.peek() {
                        drafts.set(next_drafts);
                        drafts_loaded.set(loaded);
                    }
                    status.set(Some(next));
                    status_error.set(None);
                }
                Err(error) => status_error.set(Some(operator_error(&error))),
            }
            if open {
                match super::http_get_json::<Validation>("/api/daq/dac/validation").await {
                    Ok(next) => {
                        if !*target_loaded.peek() {
                            target.set(next.target.clone().unwrap_or_default());
                            if let Some(channel) = next.channel.filter(|c| *c < 2) {
                                val_channel.set(channel);
                            }
                            if let Some(k) = next.attenuation.filter(|k| k.is_finite() && *k > 0.0)
                            {
                                attenuation.set(format!("{k}"));
                            }
                            if let Some(p) = next.load_cell_polarity.as_deref() {
                                polarity.set(Polarity::from_wire(p));
                            }
                            target_loaded.set(true);
                        }
                        validation.set(Some(next));
                        validation_error.set(None);
                    }
                    Err(error) => validation_error.set(Some(operator_error(&error))),
                }
                if let Ok(next) = super::http_get_json::<SweepStatus>("/api/daq/dac/sweep").await {
                    sweep.set(Some(next));
                }
            }
            sleep_ms(if open { 500 } else { 2000 }).await;
        }
    });

    let state = status.read().clone();
    let permitted = crate::auth::can_send_command(COMMAND);
    let rrls = rrls();
    let enable_block = enable_block_reason(state.as_ref(), permitted, rrls);
    let disable_block = disable_block_reason(permitted, rrls);
    let any_active = state.as_ref().is_some_and(|s| s.any_active);
    let banner_message = use_signal(String::new);
    let is_open = expanded();
    let border = if any_active {
        theme.error_border.clone()
    } else {
        theme.border_soft.clone()
    };

    rsx! {
        section { class: "gs26-daq-dac-panel", "aria-label": "DAQ signal generator and ADC validation",
            style: "padding:12px; border:1px solid {border}; border-radius:10px; background:{theme.panel_background}; color:{theme.text_primary}; display:flex; flex-direction:column; gap:10px; min-width:0; overflow-wrap:anywhere;",
            if any_active {
                ActiveBanner {
                    theme: theme.clone(),
                    channels: state.as_ref().map(|s| s.channels.clone()).unwrap_or_default(),
                    disable_block: disable_block.clone(),
                    message: banner_message,
                }
            }
            div { style: "display:flex; align-items:center; justify-content:space-between; gap:8px; flex-wrap:wrap;",
                h3 { style: "margin:0; font-size:16px;", "Signal generator / ADC validation" }
                button { r#type: "button", style: "{button_style(&theme)}",
                    "aria-expanded": if is_open { "true" } else { "false" },
                    onclick: move |_| { let mut expanded = expanded; let next = !expanded(); expanded.set(next); super::remembered_details::save(DAQ_DAC_SECTION, next); },
                    if is_open { "Hide" } else { "Show" }
                }
            }
            if let Some(error) = status_error() {
                p { role: "alert", style: "margin:0; color:{theme.error_text};", "DAQ DAC status unavailable: {error}" }
            }
            if is_open {
                if let Some(state) = state.clone() {
                    StatusSummary { theme: theme.clone(), state: state.clone(), enable_block: enable_block.clone() }
                    div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 320px), 1fr)); gap:10px;",
                        for index in 0..2_usize {
                            ChannelCard {
                                key: "{index}",
                                theme: theme.clone(),
                                index,
                                channel: state.channels.iter().find(|c| c.channel as usize == index).cloned(),
                                connector_range: state.connector_range_v,
                                upload: state.upload.clone().filter(|u| u.channel == Some(index as u8)),
                                drafts,
                                enable_block: enable_block.clone(),
                                disable_block: disable_block.clone(),
                            }
                        }
                    }
                    super::dac_sim_patch::DacSimPatch { theme: theme.clone() }
                    ValidationSection {
                        theme: theme.clone(),
                        inputs: state.inputs.clone(),
                        validation: validation(),
                        validation_error: validation_error(),
                        sweep: sweep(),
                        channel_labels: (0..2).map(|i| channel_label(&state.channels, i)).collect::<Vec<_>>(),
                        target, val_channel, attenuation, polarity,
                        enable_block: enable_block.clone(),
                        disable_block: disable_block.clone(),
                    }
                } else if status_error().is_none() {
                    p { role: "status", style: "margin:0; color:{theme.text_secondary};", "Loading DAQ DAC status…" }
                }
            }
        }
    }
}

#[component]
fn ActiveBanner(
    theme: ThemeConfig,
    channels: Vec<DacChannel>,
    disable_block: Option<String>,
    message: Signal<String>,
) -> Element {
    let mut message = message;
    let active: Vec<String> = channels
        .iter()
        .filter(|c| c.active)
        .map(|c| {
            let label = channel_label(&channels, c.channel as usize);
            format!(
                "{label}: {}",
                Waveform::from_wire(&c.waveform)
                    .map(Waveform::label)
                    .unwrap_or(c.waveform.as_str())
            )
        })
        .collect();
    rsx! {
        div { role: "alert", class: "gs26-daq-dac-active",
            style: "padding:12px; border-radius:8px; border:2px solid {theme.error_border}; background:{theme.error_background}; color:{theme.error_text}; display:flex; flex-direction:column; gap:6px;",
            strong { style: "font-size:18px; letter-spacing:0.06em;", "DAC OUTPUT ACTIVE" }
            for line in active {
                span { "{line}" }
            }
            div { style: "display:flex; gap:8px; flex-wrap:wrap; align-items:center;",
                button { r#type: "button", style: "{danger_button_style(&theme)}",
                    disabled: disable_block.is_some(),
                    onclick: move |_| {
                        message.set("Disabling all DAC outputs…".into());
                        post_json("/api/daq/dac/disable", disable_body(None), move |result| {
                            message.set(match result {
                                Ok(_) => "Disable sent for all DAC outputs.".into(),
                                Err(error) => format!("Disable failed: {error}"),
                            });
                        });
                    },
                    "Disable all outputs"
                }
                if let Some(reason) = &disable_block {
                    span { style: "font-size:12px;", "Disable unavailable: {reason}" }
                }
            }
            if !message().is_empty() {
                span { role: "status", "{message}" }
            }
        }
    }
}

#[component]
fn StatusSummary(theme: ThemeConfig, state: DacStatus, enable_block: Option<String>) -> Element {
    let age_color = if state.status_fresh {
        theme.text_secondary.clone()
    } else {
        theme.warning_text.clone()
    };
    let gs_state = state
        .flight_state
        .clone()
        .unwrap_or_else(|| "unknown".into());
    let range = state.connector_range_v.map(|[lo, hi]| {
        let pin = state
            .dac_pin_range_v
            .map(|[a, b]| format!(" (DAC pin {a:.2} to {b:.2} V × buffer gain {})", fmt_opt(state.buffer_gain, 1)))
            .unwrap_or_default();
        format!("Reachable at P10: {lo:.2} to {hi:.2} V{pin}. Values are P10 connector volts, before any external attenuator.")
    });
    rsx! {
        div { style: "display:flex; flex-direction:column; gap:4px; font-size:13px;",
            span { "GS flight state: {gs_state} · DAQ sees: {daq_state_text(state.daq_flight_state)}" }
            span { role: if state.status_fresh { "status" } else { "alert" }, style: "color:{age_color};", "{status_age_text(&state)}" }
            if let Some(range) = range {
                span { style: "color:{theme.text_secondary};", "{range}" }
            }
            if let Some(reason) = enable_block {
                p { role: "status",
                    style: "margin:4px 0 0; padding:8px; border-radius:6px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text};",
                    "Output changes unavailable: {reason} Disable stays available."
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
