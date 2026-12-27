//! Re-zero of the selected sensor (`/api/calibration_config`
//! `sensors[].rezero`): the station measures a new zero from the live stream
//! (`POST {store endpoint}/rezero`, action `preview`), the operator confirms
//! the old and new zero, the station saves only the zero (`apply`), and Undo
//! puts the previous zero back (`undo`). The fit, points and span are kept.
use super::super::station_settings_request::Factory;
use super::calibration_capture::ReadingUnit;
use super::*;

/// `POST {store endpoint}/rezero` body.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(super) enum RezeroRequest {
    Preview {
        sensor_id: String,
    },
    Apply {
        sensor_id: String,
        preview_id: String,
    },
    Undo {
        sensor_id: String,
        revision: u64,
        from_zero_raw: Option<f32>,
        to_zero_raw: Option<f32>,
    },
}

/// The station's measurement, awaiting confirmation.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub(super) struct RezeroPreview {
    pub(super) preview_id: String,
    pub(super) sensor_id: String,
    #[serde(default)]
    pub(super) revision: u64,
    #[serde(default)]
    pub(super) previous_zero_raw: Option<f32>,
    pub(super) zero_raw: f32,
    /// What the sensor reads at the new zero now (it reads 0 after).
    #[serde(default)]
    pub(super) reading_before: Option<f32>,
    /// What the old zero reads after.
    #[serde(default)]
    pub(super) previous_zero_reading_after: Option<f32>,
    #[serde(default)]
    pub(super) unit: String,
    #[serde(default)]
    pub(super) samples: usize,
    #[serde(default)]
    pub(super) window_ms: i64,
}

/// A saved zero change (re-zero or undo).
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub(super) struct RezeroChange {
    #[serde(default)]
    pub(super) kind: String,
    #[serde(default)]
    pub(super) action: String,
    pub(super) sensor_id: String,
    #[serde(default)]
    pub(super) previous_zero_raw: Option<f32>,
    #[serde(default)]
    pub(super) zero_raw: Option<f32>,
    #[serde(default)]
    pub(super) revision: u64,
    #[serde(default)]
    pub(super) warning: Option<String>,
}

/// The re-zero flow of the tab.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct RezeroUi {
    pub(super) busy: bool,
    /// Measured, awaiting confirmation.
    pub(super) pending: Option<RezeroPreview>,
    /// The last re-zero, undoable while the station still has its zero.
    pub(super) last: Option<RezeroChange>,
    pub(super) confirm_undo: bool,
    pub(super) message: Option<String>,
}

/// Where a sensor's re-zero goes: its store's endpoint + `/rezero`.
pub(super) fn rezero_endpoint(sensor: &CalibrationSensorSpec) -> String {
    format!("{}/rezero", sensor.store_endpoint().trim_end_matches('/'))
}

/// The request that undoes `change`.
pub(super) fn undo_request(change: &RezeroChange) -> RezeroRequest {
    RezeroRequest::Undo {
        sensor_id: change.sensor_id.clone(),
        revision: change.revision,
        from_zero_raw: change.zero_raw,
        to_zero_raw: change.previous_zero_raw,
    }
}

/// A zero in the sensor's display unit ("none" without one).
pub(super) fn zero_text(zero: Option<f32>, unit: ReadingUnit, precision: usize) -> String {
    zero.map_or_else(|| "none".into(), |z| unit.format(z, precision))
}

/// A calibrated reading with its unit ("-" when the station could not
/// evaluate it).
pub(super) fn reading_text(value: Option<f32>, unit: &str) -> String {
    value.map_or_else(
        || "-".into(),
        |v| format!("{v:.3} {unit}").trim().to_string(),
    )
}

/// The confirmation's rows: (label, raw, reading now, reading after).
pub(super) fn preview_rows(
    preview: &RezeroPreview,
    unit: ReadingUnit,
    precision: usize,
) -> [(&'static str, String, String, String); 2] {
    let zero = reading_text(Some(0.0), &preview.unit);
    [
        (
            "Old zero",
            zero_text(preview.previous_zero_raw, unit, precision),
            if preview.previous_zero_raw.is_some() {
                zero.clone()
            } else {
                "-".into()
            },
            reading_text(preview.previous_zero_reading_after, &preview.unit),
        ),
        (
            "New zero",
            zero_text(Some(preview.zero_raw), unit, precision),
            reading_text(preview.reading_before, &preview.unit),
            zero,
        ),
    ]
}

/// Whether the station's document still has `change`'s zero, so Undo applies.
pub(super) fn undo_available(
    change: &RezeroChange,
    cfg: Option<&CalibrationFile>,
    channel: &str,
) -> bool {
    change.action == "rezero"
        && cfg.is_some_and(|cfg| {
            cfg.revision == change.revision
                && cfg.channels.get(channel).map(|c| c.zero_raw) == Some(change.zero_raw)
        })
}

/// Why Re-zero cannot start now (shown as the button's tooltip).
pub(super) fn rezero_blocked(dirty: bool, busy: bool, loaded: bool) -> Option<&'static str> {
    if dirty {
        Some("Save or discard the unsaved changes first")
    } else if busy {
        Some("Wait for the capture or save to finish")
    } else if !loaded {
        Some("This sensor's calibration is still loading")
    } else {
        None
    }
}

/// Everything the flow reads and writes in the tab.
#[derive(Clone, Copy)]
pub(super) struct RezeroCtx {
    pub(super) owner: Factory,
    pub(super) ui: Signal<RezeroUi>,
    pub(super) cfg: Signal<Option<CalibrationFile>>,
    pub(super) cfg_store: Signal<String>,
    pub(super) status: Signal<String>,
    /// The re-zero confirm button's pointer press (setting_confirm::PointerConfirm).
    pub(super) armed: Signal<bool>,
}

impl RezeroCtx {
    fn send(self, sensor: CalibrationSensorSpec, request: RezeroRequest) {
        let mut ui = self.ui;
        let mut status = self.status;
        let endpoint = rezero_endpoint(&sensor);
        let undo = matches!(request, RezeroRequest::Undo { .. });
        ui.with_mut(|u| {
            u.busy = true;
            u.message = None;
            u.confirm_undo = false;
        });
        match &request {
            RezeroRequest::Preview { .. } => {
                status.set(format!("Measuring {} zero…", sensor.label))
            }
            _ => status.set(format!("Saving {} zero…", sensor.label)),
        }
        let preview = matches!(request, RezeroRequest::Preview { .. });
        let call = self
            .owner
            .post::<RezeroRequest, serde_json::Value>(&endpoint, &request);
        spawn(async move {
            let result = call.await;
            if !self.owner.current() {
                return;
            }
            match result {
                Ok(body) if preview => match serde_json::from_value::<RezeroPreview>(body) {
                    Ok(p) => {
                        status.set(format!(
                            "{} zero measured; confirm to save it",
                            sensor.label
                        ));
                        ui.with_mut(|u| u.pending = Some(p));
                    }
                    Err(e) => ui.with_mut(|u| u.message = Some(format!("Unexpected reply: {e}"))),
                },
                Ok(body) => match serde_json::from_value::<RezeroChange>(body) {
                    Ok(change) => {
                        let text = if undo {
                            format!(
                                "{} zero restored (revision {})",
                                sensor.label, change.revision
                            )
                        } else {
                            format!("{} re-zeroed (revision {})", sensor.label, change.revision)
                        };
                        status.set(text);
                        ui.with_mut(|u| {
                            u.message = change.warning.clone();
                            u.last = (!undo).then_some(change);
                        });
                        self.reload().await;
                    }
                    Err(e) => ui.with_mut(|u| u.message = Some(format!("Unexpected reply: {e}"))),
                },
                Err(error) => {
                    let reason = http_error(&error)
                        .map(|(_, body)| body.to_string())
                        .filter(|b| !b.is_empty())
                        .unwrap_or(error);
                    status.set(format!("{} zero not changed", sensor.label));
                    ui.with_mut(|u| u.message = Some(reason));
                }
            }
            ui.with_mut(|u| u.busy = false);
        });
    }

    /// The station's document after a change (one revision bump).
    async fn reload(self) {
        let mut cfg = self.cfg;
        let endpoint = self.cfg_store.peek().clone();
        if let Ok(mut current) = self.owner.get::<CalibrationFile>(&endpoint).await
            && *self.cfg_store.peek() == endpoint
        {
            sanitize_calibration_file(&mut current);
            save_cached_calibration_file(&endpoint, &current);
            cfg.set(Some(current));
        }
    }
}

/// Re-zero button, confirmation dialog, last change with Undo, and the
/// station's reason when it refused. `blocked`: why it cannot start now.
pub(super) fn rezero_section(
    ctx: RezeroCtx,
    theme: &ThemeConfig,
    sensor: &CalibrationSensorSpec,
    unit: ReadingUnit,
    precision: usize,
    blocked: Option<&'static str>,
) -> Element {
    let ui = ctx.ui.read().clone();
    let cfg = ctx.cfg.read().clone();
    let button = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
        theme.button_border, theme.button_background, theme.button_text
    );
    let danger = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
        theme.warning_border, theme.warning_background, theme.warning_text
    );
    let last = ui
        .last
        .clone()
        .filter(|c| c.sensor_id == sensor.id && undo_available(c, cfg.as_ref(), &sensor.channel));
    let pending = ui.pending.clone().filter(|p| p.sensor_id == sensor.id);
    let title = blocked
        .unwrap_or("Set a new zero from the live reading; the fit, points and span are kept, and a refit moves the points to the new zero");
    let measure = {
        let sensor = sensor.clone();
        move |_| {
            ctx.send(
                sensor.clone(),
                RezeroRequest::Preview {
                    sensor_id: sensor.id.clone(),
                },
            )
        }
    };
    rsx! {
        div { class: "gs26-cal-rezero", style: "display:grid; gap:6px;",
            button { r#type: "button", style: "{button}", "data-testid": "calibration-rezero",
                title: "{title}",
                disabled: ui.busy || blocked.is_some(),
                onclick: measure,
                "Re-zero…"
            }
            if let Some(message) = ui.message.clone() {
                div { role: "alert", "data-testid": "calibration-rezero-message",
                    style: "max-width:420px; font-size:12px; color:{theme.warning_text};", "{message}" }
            }
            if let Some(change) = last {
                div { "data-testid": "calibration-rezero-last",
                    style: "display:flex; gap:8px; align-items:center; flex-wrap:wrap; font-size:12px; color:{theme.text_secondary};",
                    span { "Zero changed {zero_text(change.previous_zero_raw, unit, precision)} → {zero_text(change.zero_raw, unit, precision)}" }
                    if ui.confirm_undo {
                        span { "Put back {zero_text(change.previous_zero_raw, unit, precision)}?" }
                        button { r#type: "button", style: "{button}",
                            onmounted: move |event| async move { let _ = event.data().set_focus(true).await; }, onclick: move |_| ctx.ui.clone().with_mut(|u| u.confirm_undo = false), "Keep" }
                        crate::telemetry_dashboard::setting_confirm::PointerConfirm { style: danger.clone(), test_id: "calibration-rezero-undo-confirm".to_string(),
                            disabled: ui.busy, armed: ctx.armed,
                            on_confirm: {
                                let sensor = sensor.clone();
                                let change = change.clone();
                                let (from, to) = (
                                    format!("{} zero {}", sensor.label, zero_text(change.zero_raw, unit, precision)),
                                    format!("{} zero {}", sensor.label, zero_text(change.previous_zero_raw, unit, precision)),
                                );
                                move |_| {
                                    crate::telemetry_dashboard::setting_confirm::confirmed_elsewhere("sensor_calibration", from.clone(), to.clone()).record();
                                    ctx.send(sensor.clone(), undo_request(&change))
                                }
                            },
                            "Undo re-zero" }
                    } else {
                        button { r#type: "button", style: "{button}", "data-testid": "calibration-rezero-undo",
                            disabled: ui.busy,
                            onclick: move |_| ctx.ui.clone().with_mut(|u| u.confirm_undo = true), "Undo" }
                    }
                }
            }
            if let Some(preview) = pending {
                div { role: "alertdialog", aria_label: "Confirm re-zero", aria_modal: true,
                    style: "position:fixed;inset:0;z-index:4300;display:flex;align-items:center;justify-content:center;padding:20px;background:rgba(0,0,0,.45);",
                    section { class: "gs26-modal", "data-testid": "calibration-rezero-dialog",
                        style: "width:min(480px,100%);max-height:calc(var(--gs26-app-height,100dvh) - 40px);overflow:auto;box-sizing:border-box;padding:18px;border-radius:14px;background:{theme.panel_background};color:{theme.text_primary};display:grid;gap:10px;",
                        h3 { style: "margin:0;", "Re-zero {sensor.label}?" }
                        p { style: "margin:0; font-size:13px;",
                            "Averaged {preview.samples} live samples over the last {preview.window_ms as f64 / 1000.0} s. Only the zero changes: the fit, points and span are kept, so the curve shifts without changing shape." }
                        table { style: "border-collapse:collapse; font-size:13px;",
                            thead { tr {
                                th { style: "text-align:left; padding:4px 8px;", "" }
                                th { style: "text-align:left; padding:4px 8px;", "Raw" }
                                th { style: "text-align:left; padding:4px 8px;", "Reads now" }
                                th { style: "text-align:left; padding:4px 8px;", "Reads after" }
                            } }
                            tbody {
                                for (label, raw, now, after) in preview_rows(&preview, unit, precision) {
                                    tr { key: "{label}",
                                        th { style: "text-align:left; padding:4px 8px;", "{label}" }
                                        td { style: "padding:4px 8px;", "{raw}" }
                                        td { style: "padding:4px 8px;", "{now}" }
                                        td { style: "padding:4px 8px;", "{after}" }
                                    }
                                }
                            }
                        }
                        div { style: "display:flex; gap:8px; justify-content:flex-end; flex-wrap:wrap;",
                            // Cancel is the default; Re-zero answers only a pointer
                            // (setting_confirm::PointerConfirm), never Enter or Space.
                            button { r#type: "button", style: "{button}", autofocus: true,
                                onmounted: move |event| async move { let _ = event.data().set_focus(true).await; },
                                onclick: move |_| ctx.ui.clone().with_mut(|u| u.pending = None), "Cancel" }
                            crate::telemetry_dashboard::setting_confirm::PointerConfirm { style: danger.clone(), test_id: "calibration-rezero-apply".to_string(),
                                disabled: ui.busy, armed: ctx.armed,
                                on_confirm: {
                                    let sensor = sensor.clone();
                                    let id = preview.preview_id.clone();
                                    let (from, to) = (
                                        format!("{} zero {}", sensor.label, zero_text(preview.previous_zero_raw, unit, precision)),
                                        format!("{} zero {}", sensor.label, zero_text(Some(preview.zero_raw), unit, precision)),
                                    );
                                    move |_| {
                                        ctx.ui.clone().with_mut(|u| u.pending = None);
                                        crate::telemetry_dashboard::setting_confirm::confirmed_elsewhere("sensor_calibration", from.clone(), to.clone()).record();
                                        ctx.send(sensor.clone(), RezeroRequest::Apply {
                                            sensor_id: sensor.id.clone(),
                                            preview_id: id.clone(),
                                        })
                                    }
                                },
                                "Re-zero" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "rezero_tests.rs"]
mod tests;
