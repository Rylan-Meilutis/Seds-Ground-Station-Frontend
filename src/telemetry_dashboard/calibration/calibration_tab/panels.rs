//! Live metrics, thermal compensation, long zero and manual linear calibration.
use super::*;

#[component]
pub(super) fn CalibrationLiveMetrics(
    theme: ThemeConfig,
    selected_sensor: Option<CalibrationSensorSpec>,
    calibration: Option<CalibrationFile>,
    channel_key: String,
) -> Element {
    let _ = *TELEMETRY_RENDER_EPOCH.read();
    let reading = selected_sensor
        .as_ref()
        .map(|sensor| latest_raw_reading(&sensor.data_type, sensor.reading_sender()));
    let sender = selected_sensor
        .as_ref()
        .and_then(|sensor| sensor.reading_sender());
    let over = reading.and_then(|r| r.over_range());
    let raw = reading.and_then(|r| r.value());
    let unit = selected_sensor
        .as_ref()
        .map(|sensor| {
            let kg50_input = calibration
                .as_ref()
                .map(|c| c.kg50_input.clone())
                .unwrap_or_else(default_kg50_input);
            calibration_capture::sensor_reading_unit(
                &sensor.data_type,
                &sensor.raw_label,
                &kg50_input,
            )
        })
        .unwrap_or(calibration_capture::ReadingUnit::Raw);
    let raw_precision = sensor_raw_precision(selected_sensor.as_ref(), 6);
    let live_label = if unit.is_voltage() {
        format!("Live reading ({})", unit.label())
    } else {
        "Live Raw".to_string()
    };
    let live_value = if unit.is_voltage() {
        raw.map(|v| unit.entry_text(v, raw_precision))
            .unwrap_or_else(|| "-".into())
    } else {
        fmt_fixed(raw, 12, raw_precision)
    };
    let live_value = ovr_or(over, live_value);
    let value = calibration.as_ref().and_then(|cfg| {
        raw.and_then(|raw| thermal_raw(cfg, &channel_key, raw, fresh_temperature(sender)))
            .and_then(|raw| eval_fit_key(cfg, &channel_key, raw))
    });
    rsx! {
        {metric_card(&theme, &live_label, live_value)}
        {metric_card(&theme, "Calibrated Value", ovr_or(over, fmt_fixed(value, 12, 4)))}
    }
}

#[component]
pub(super) fn ThermalCompensationMetrics(
    theme: ThemeConfig,
    selected_sensor: Option<CalibrationSensorSpec>,
    calibration: Option<CalibrationFile>,
    channel_key: String,
    dirty: bool,
) -> Element {
    let _ = *TELEMETRY_RENDER_EPOCH.read();
    let reading = selected_sensor
        .as_ref()
        .map(|sensor| latest_raw_reading(sensor.data_type.as_str(), sensor.reading_sender()));
    let over = reading.and_then(|r| r.over_range());
    let raw_live = reading.and_then(|r| r.value());
    let temperature = fresh_temperature(
        selected_sensor
            .as_ref()
            .and_then(|sensor| sensor.reading_sender()),
    );
    let cfg = calibration.as_ref();
    let corrected_raw = cfg
        .and_then(|cfg| raw_live.and_then(|raw| thermal_raw(cfg, &channel_key, raw, temperature)));
    let calibrated_live =
        cfg.and_then(|cfg| corrected_raw.and_then(|raw| eval_fit_key(cfg, &channel_key, raw)));
    let is_loadcell = selected_sensor
        .as_ref()
        .is_some_and(|s| matches!(s.data_type.as_str(), "KG1000" | "KG50"));
    let thermal = cfg.and_then(|cfg| cfg.thermal.get(thermal_sensor(&channel_key)));
    let enabled = thermal.is_some_and(|t| t.raw_per_c != 0.0);
    let state = if cfg.is_none() {
        "Loading calibration"
    } else if !enabled {
        "Off — no temperature correction"
    } else if temperature.is_none() {
        "Waiting for fresh ADC temperature"
    } else {
        "Temperature correction enabled"
    };
    let raw_change = corrected_raw
        .zip(raw_live)
        .map(|(corrected, raw)| corrected - raw);
    let before_thermal =
        cfg.and_then(|cfg| raw_live.and_then(|raw| eval_fit_key(cfg, &channel_key, raw)));
    let weight_change = calibrated_live
        .zip(before_thermal)
        .map(|(after, before)| after - before);

    rsx! {
        if is_loadcell {
            div { class: "gs26-cal-metrics", style: "grid-column:1 / -1; display:grid; gap:10px; grid-template-columns:repeat(auto-fit,minmax(min(100%,190px),1fr));",
                div { style: "grid-column:1 / -1; color:{theme.text_primary};",
                    div { style: "display:flex; gap:8px; align-items:center; flex-wrap:wrap;",
                        span { style: "padding:5px 10px; border-radius:999px; background:{theme.info_background}; color:{theme.info_text}; font-size:12px; font-weight:700;", "{state}" }
                        span { style: "font-size:12px; color:{theme.text_muted};", if dirty { "Unsaved preview · Save to apply" } else { "Saved settings · before smoothing" } }
                        super::super::info_modal::InfoButton { title: "Temperature correction".to_string(), body: "ADC die temperature is a proxy, not the loadcell temperature.\n\nCorrected V = V − slope × (temperature − reference).".to_string() }
                    }
                }
                {metric_card(&theme, "ADC die temperature (°C)", fmt_fixed(temperature, 0, 2))}
                {metric_card(&theme, "Reference temperature (°C)", fmt_fixed(thermal.map(|t| t.reference_c), 0, 2))}
                {metric_card(&theme, "Thermal slope (V/°C)", thermal.map(|t| format!("{:+.6e}", t.raw_per_c)).unwrap_or_else(|| "—".into()))}
                {metric_card(&theme, "Applied change (V)", raw_change.map(|v| format!("{:+.6e}", v)).unwrap_or_else(|| "—".into()))}
                {metric_card(&theme, "Temperature-corrected reading (V)", ovr_or(over, fmt_fixed(corrected_raw, 0, 9)))}
                {metric_card(&theme, "Without temperature correction (kg)", ovr_or(over, fmt_fixed(before_thermal, 0, 4)))}
                {metric_card(&theme, "With temperature correction (kg)", ovr_or(over, fmt_fixed(calibrated_live, 0, 4)))}
                {metric_card(&theme, "Temperature effect (kg)", weight_change.map(|v| format!("{:+.4}", v)).unwrap_or_else(|| "—".into()))}
            }
        }
    }
}

pub(super) fn metric_card(theme: &ThemeConfig, label: &str, value: String) -> Element {
    rsx! {
        div { class: "gs26-cal-metric", style: "padding:10px 12px; border:1px solid {theme.border_soft}; border-radius:12px; background:{theme.panel_background_alt};",
            div { style: "font-size:11px; color:{theme.text_muted}; margin-bottom:4px; text-transform:uppercase; letter-spacing:0.04em;", "{label}" }
            div {
                class: "gs26-cal-metric-value",
                style: "font-size:14px; color:{theme.text_primary}; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; display:inline-block; min-width:14ch; text-align:right; font-family:var(--gs-font-mono); font-variant-numeric:tabular-nums; font-weight:700;",
                super::super::over_range::ValueText { text: value }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub(super) struct ThermalCalibration {
    pub(super) reference_c: f32,
    pub(super) raw_per_c: f32,
    #[serde(default)]
    pub(super) points: Vec<[f32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct TemperatureCapture {
    pub(super) expected: f32,
    pub(super) raw: f32,
    pub(super) temperature_c: Option<f32>,
}

pub(super) fn thermal_sensor(channel: &str) -> &str {
    match channel {
        "ch1" => "KG1000",
        "kg50" => "KG50",
        _ => channel,
    }
}

/// The ADC die temperature of the board a load cell is read from.
pub(super) fn fresh_temperature(sender: Option<&str>) -> Option<f32> {
    super::super::fresh_calibration_value(
        "DAQ_ADC_TEMPERATURE",
        sender.unwrap_or(LOAD_CELL_SENDER),
        now_ms() as i64,
    )
    .filter(|t| (-40.0..=125.0).contains(t))
}

pub(super) fn thermal_correction_enabled(cfg: &CalibrationFile, channel: &str) -> bool {
    cfg.thermal
        .get(thermal_sensor(channel))
        .is_some_and(|t| t.raw_per_c != 0.0)
}

pub(super) fn thermal_raw(
    cfg: &CalibrationFile,
    channel: &str,
    raw: f32,
    temperature: Option<f32>,
) -> Option<f32> {
    let Some(t) = cfg.thermal.get(thermal_sensor(channel)) else {
        return Some(raw);
    };
    if t.raw_per_c == 0.0 {
        return Some(raw);
    }
    let corrected = raw - t.raw_per_c * (temperature? - t.reference_c);
    corrected.is_finite().then_some(corrected)
}

pub(super) fn record_temperature_capture(
    cfg: &mut CalibrationFile,
    sensor: &str,
    expected: f32,
    corrected_raw: f32,
    temperature_c: Option<f32>,
) {
    if !matches!(sensor, "KG1000" | "KG50") {
        return;
    }
    let drift = cfg
        .thermal
        .get(sensor)
        .and_then(|t| temperature_c.map(|v| t.raw_per_c * (v - t.reference_c)))
        .unwrap_or(0.0);
    let captures = cfg.temperature_captures.entry(sensor.into()).or_default();
    captures.retain(|p| (p.expected - expected).abs() >= 1e-6);
    captures.push(TemperatureCapture {
        expected,
        raw: corrected_raw + drift,
        temperature_c,
    });
}

pub(super) fn thermal_control_style(theme: &ThemeConfig) -> String {
    format!(
        "padding:9px 12px; border:1px solid {}; border-radius:10px; background:{}; color:{}; font:inherit;",
        theme.border_soft, theme.panel_background_alt, theme.text_primary
    )
}

#[component]
pub(super) fn ThermalPointCapture(
    theme: ThemeConfig,
    sensor: String,
    dirty: bool,
    on_applied: EventHandler<CalibrationFile>,
) -> Element {
    let settings_owner = super::super::station_settings_request::use_factory();
    let mut status = use_signal(|| serde_json::Value::Null);
    let mut message = use_signal(String::new);
    let mut confirmed = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let polling_sensor = sensor.clone();
    use_future(move || {
        let sensor = polling_sensor.clone();
        async move {
            loop {
                match settings_owner
                    .get::<serde_json::Value>(&format!(
                        "/api/calibration/thermal_settling?sensor_id={sensor}"
                    ))
                    .await
                {
                    Ok(value) => status.set(value),
                    Err(_) if !settings_owner.current() => return,
                    Err(e) => {
                        status.set(serde_json::Value::Null);
                        message.set(format!("Settling status unavailable: {e}"));
                    }
                }
                sleep_ms(2000).await;
            }
        }
    });
    let snapshot = status.read().clone();
    let ready = snapshot["ready"].as_bool().unwrap_or(false);
    let reason = snapshot["message"]
        .as_str()
        .unwrap_or("Checking load and temperature stability…");
    let progress = snapshot["observed_s"].as_u64().unwrap_or(0).min(120);
    let button = thermal_control_style(&theme);
    rsx! {
        div { style: "padding:16px; border:1px solid {theme.border_soft}; border-radius:12px; display:grid; gap:10px;",
            div { style:"display:flex; justify-content:space-between; gap:4px 12px; align-items:center; flex-wrap:wrap;",
                span { class: "gs26-cal-heading",
                    strong { "Settled temperature point" }
                    super::super::info_modal::InfoButton { title: "Settled temperature point".to_string(), body: "Requires two minutes of stable 10-second means: load range ≤0.05 kg for KG1000 or ≤0.005 kg for KG50, and ADC range ≤0.2 °C. This checks readings; it does not prove thermal equilibrium.\n\nCollect at least six settled points across ≥0.25 °C, including intermediate temperatures. The slope updates only when the fit is consistent. Repeat during cooling.".to_string() }
                }
                span { style:"font-size:12px; color:{theme.text_muted};", if ready { "Ready" } else { "Waiting for settling" } }
            }
            p { style:"margin:0; font-size:13px; color:{theme.text_secondary};", "{reason}" }
            progress { max:"120", value:"{progress}", style:"width:100%; height:6px; accent-color:{theme.info_accent};" }
            p { style:"margin:0; font-size:12px; color:{theme.text_muted};", "Needs two minutes of stable load and ADC temperature." }
            label { style:"display:flex; align-items:center; gap:8px; font-size:13px;",
                input { r#type:"checkbox", checked:*confirmed.read(), onchange:move|e|confirmed.set(e.checked()) }
                "Loadcell is physically unloaded (taring a load does not count)"
            }
            button { style:"{button}", disabled:dirty || *busy.read() || !ready || !*confirmed.read(),
                onclick:move |_| {
                    busy.set(true);let sensor=sensor.clone();
                    spawn(async move {
                        let body=serde_json::json!({"sensor_id":sensor});
                        match settings_owner.post::<serde_json::Value,CalibrationFile>("/api/calibration/capture_thermal_zero",&body).await {
                            Ok(saved)=>{on_applied.call(saved);message.set("Settled point saved. A consistent fit needs six points across ≥0.25 °C including intermediate temperatures; until then the previous correction is retained. Verify zero and a known mass after fitting.".into());},
                            Err(_) if !settings_owner.current() => return,
                            Err(e) =>message.set(e),
                        }
                        busy.set(false);
                    });
                },
                if *busy.read() { "Saving…" } else { "Capture settled point" }
            }
            if dirty { p { style:"margin:0; font-size:12px; color:{theme.warning_text};", "Save local calibration edits first." } }
            if !message.read().is_empty() { p { role:"status", style:"margin:0; font-size:13px;", "{message}" } }
        }
    }
}

#[component]
pub(super) fn LongZeroPanel(
    theme: ThemeConfig,
    sensor: String,
    dirty: bool,
    on_applied: EventHandler<CalibrationFile>,
) -> Element {
    let settings_owner = super::super::station_settings_request::use_factory();
    let mut status = use_signal(|| serde_json::Value::Null);
    let mut message = use_signal(String::new);
    let mut duration = use_signal(|| "1800".to_string());
    let mut tau = use_signal(|| "100".to_string());
    let mut known_zero = use_signal(|| false);
    let mut thermal = use_signal(|| true);
    // Checked as typed: the buttons wait for usable values (the fields say why).
    let duration_s = {
        use crate::telemetry_dashboard::settings::numeric_draft::{NumberRule, validate};
        validate(
            &duration.read(),
            &NumberRule::from_attributes(Some("60"), Some("86400"), true, false),
        )
        .map(|v| v.unwrap_or_default() as u64)
    };
    let tau_ms = {
        use crate::telemetry_dashboard::settings::numeric_draft::{NumberRule, validate};
        validate(
            &tau.read(),
            &NumberRule::from_attributes(Some("0"), Some("2000"), false, false),
        )
        .map(|v| v.unwrap_or_default() as f32)
    };
    use_future(move || async move {
        loop {
            if let Ok(value) = settings_owner
                .get::<serde_json::Value>("/api/calibration/long_zero")
                .await
            {
                status.set(value);
            }
            sleep_ms(1000).await;
        }
    });
    let snapshot = status.read().clone();
    let running = snapshot["running"].as_bool().unwrap_or(false);
    let id = snapshot["session_id"].as_str().unwrap_or("").to_string();
    let report = &snapshot["report"];
    let same_sensor = snapshot["sensor_id"].as_str() == Some(sensor.as_str());
    let ready = report["noise_ready"].as_bool().unwrap_or(false)
        && !running
        && snapshot["error"].is_null()
        && same_sensor;
    let thermal_ready = report["thermal_ready"].as_bool().unwrap_or(false);
    let quality = &report["thermal_quality"];
    let settled_count = report["settled_points"].as_array().map_or(0, Vec::len);
    let temperature = match (
        report["temperature_min_c"].as_f64(),
        report["temperature_max_c"].as_f64(),
    ) {
        (Some(lo), Some(hi)) => format!("{lo:.2}–{hi:.2} °C"),
        _ => "—".into(),
    };
    let samples = report["samples"].as_u64().unwrap_or(0).to_string();
    let elapsed = format!("{} s", snapshot["elapsed_s"].as_u64().unwrap_or(0));
    let slope = if thermal_ready {
        report["raw_per_c"]
            .as_f64()
            .map(|v| format!("{v:+.4e}"))
            .unwrap_or_else(|| "—".into())
    } else {
        "Not ready".into()
    };
    let disabled_reason = if dirty {
        "Save local calibration edits before applying."
    } else if running {
        "Capture is running. Stop and analyze before applying."
    } else if !ready {
        "Select the captured sensor and finish an error-free capture with ≥1,000 samples over ≥60 seconds."
    } else if *thermal.read() && !thermal_ready {
        "Temperature fit is not ready; see fit quality below. Uncheck temperature drift to apply zero and smoothing only."
    } else {
        "Ready to apply. Verify zero and a known mass afterward."
    };
    let control = thermal_control_style(&theme);
    rsx! {
            crate::telemetry_dashboard::RememberedDetails { section_id: "calibration.long_zero_capture", style:"padding:16px; border:1px solid {theme.border_soft}; border-radius:12px;", summary_style: "font-weight:700; cursor:pointer;", summary: rsx! { "Long zero capture & noise filter" },
                div { style:"display:grid; gap:14px; margin-top:14px;",
                    p { style:"margin:0; color:{theme.text_secondary}; font-size:13px;", "Keep physically unloaded throughout. Readings (V) are retained during warming and cooling; thermal fitting uses only settled two-minute periods. Hold at each temperature until the loadcell has settled." }
                    label { style:"display:flex; align-items:center; gap:8px; font-size:13px;",
                        input { r#type:"checkbox", checked:*known_zero.read(), onchange:move|e|known_zero.set(e.checked()) }
                        "I confirm the loadcell will remain physically unloaded"
                    }
                    div { class: "gs26-cal-row", style:"display:flex; gap:10px; align-items:end; flex-wrap:wrap;",
                        label { style:"display:grid; gap:5px; font-size:12px; color:{theme.text_secondary};", "Duration (seconds)"
                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { input_style: "{control}; width:140px;", min: "60", max: "86400", integer: true, value: "{duration}", oninput: move |raw: String| duration.set(raw) }
                        }
                        button { style:"{control}", disabled:running || !*known_zero.read() || dirty || duration_s.is_err(),
                            onclick:move |_| {
                                let Ok(duration_s)=duration_s.clone() else { return };
                                let body=serde_json::json!({"sensor_id":sensor,"duration_s":duration_s,"known_zero":*known_zero.read()});
                                spawn(async move {match settings_owner.post::<serde_json::Value,serde_json::Value>("/api/calibration/long_zero",&body).await {
                                    Ok(v)=>{status.set(v);message.set("Recording readings. Keep unloaded and hold each temperature until settled.".into());},Err(_) if !settings_owner.current() => (),
    Err(e) =>message.set(e),
                                }});
                            }, "Start capture"
                        }
                        button { style:"{control}", disabled:!running,
                            onclick:{let id=id.clone();move |_| {
                                let body=serde_json::json!({"session_id":id});
                                spawn(async move {match settings_owner.post::<serde_json::Value,serde_json::Value>("/api/calibration/long_zero/stop",&body).await {
                                    Ok(v)=>{status.set(v);message.set("Finishing capture and saving analysis…".into());},Err(_) if !settings_owner.current() => (),
    Err(e) =>message.set(e),
                                }});
                            }}, "Stop & analyze"
                        }
                    }
                    div { class: "gs26-cal-metrics", style:"display:grid; gap:10px; grid-template-columns:repeat(auto-fit,minmax(min(100%,190px),1fr));",
                        {metric_card(&theme,"Capture sensor",snapshot["sensor_id"].as_str().unwrap_or("—").into())}
                        {metric_card(&theme,"Elapsed",elapsed)}
                        {metric_card(&theme,"Accepted samples",samples)}
                        {metric_card(&theme,"ADC temperature range",temperature)}
                        {metric_card(&theme,"Settled periods",settled_count.to_string())}
                        {metric_card(&theme,"Fitted slope (V/°C)",slope)}
                        {metric_card(&theme,"Settled temperature span",quality["span_c"].as_f64().map(|v|format!("{v:.3} °C")).unwrap_or_else(||"—".into()))}
                        {metric_card(&theme,"Slope repeatability margin",quality["slope_margin"].as_f64().map(|v|format!("±{v:.3e} V/°C")).unwrap_or_else(||"—".into()))}
                    }
                    p { role:"status", style:"margin:0; font-size:13px; color:{theme.text_secondary};", {report["settling_message"].as_str().unwrap_or("No settling analysis yet").to_string()} }
                    p { role:"status", style:"margin:0; font-size:13px; color:{theme.text_secondary};", {quality["message"].as_str().unwrap_or("Collect six settled periods across at least 0.25 °C, including intermediate temperatures.").to_string()} }
                    div { class: "gs26-cal-heading", style:"font-size:12px; color:{theme.text_muted};",
                        span { "About the fit quality" }
                        super::super::info_modal::InfoButton { title: "Thermal fit quality".to_string(), body: "Repeatability margin estimates scatter between settled periods; it does not include systematic errors.\n\nLonger captures can qualify with a smaller temperature change, but elapsed time alone does not qualify a fit.".to_string() }
                    }
                    if report["temperature_time_correlation"].as_f64().is_some_and(|v| v.abs()>0.9) {
                        p { style:"margin:0; font-size:13px; color:{theme.warning_text};", "Temperature closely follows elapsed time. Creep or another time-dependent change could look like temperature drift. Repeat during cooling before relying on this correction." }
                    }
                    crate::telemetry_dashboard::RememberedDetails {
                        section_id: "calibration.long_zero_capture.quality",
                        summary_style: "font-size:13px; cursor:pointer;",
                        summary: rsx! { "Capture quality & saved data" },
                        p { style:"font-size:12px;", {format!("Rejected: {} · Dropped: {}",snapshot["rejected_samples"],snapshot["dropped_samples"])} }
                        p { style:"font-size:12px; overflow-wrap:anywhere;", "CSV: " {snapshot["csv_path"].as_str().unwrap_or("—").to_string()} }
                        p { style:"font-size:12px;", "Error: " {snapshot["error"].as_str().unwrap_or("none").to_string()} }
                        p { style:"font-size:12px;", "Residual noise σ: " {report["residual_sigma_raw"].as_f64().map(|v|format!("{:.5} mV", v * 1000.0)).unwrap_or_else(||"—".into())} }
                        p { style:"font-size:12px;", "Adjacent noise σ: " {report["adjacent_noise_sigma_raw"].as_f64().map(|v|format!("{:.5} mV", v * 1000.0)).unwrap_or_else(||"—".into())} }
                    }
                    div { style:"border-top:1px solid {theme.border_soft}; padding-top:14px; display:grid; gap:10px;",
                        label { style:"display:flex; gap:8px; align-items:center; font-size:13px;",
                            input {r#type:"checkbox",checked:*thermal.read(),onchange:move|e|thermal.set(e.checked())}
                            "Apply fitted temperature drift"
                        }
                        div { class: "gs26-cal-row", style:"display:flex; align-items:end; gap:10px; flex-wrap:wrap;",
                            label { style:"display:grid; gap:5px; font-size:12px; color:{theme.text_secondary};", "Smoothing time constant (ms)"
                                crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { input_style: "{control}; width:140px;", min: "0", max: "2000", value: "{tau}", oninput: move |raw: String| tau.set(raw) }
                            }
                            button { style:"{control}", disabled:!ready || dirty || (*thermal.read() && !thermal_ready) || tau_ms.is_err(),
                                onclick:move |_| {
                                    let Ok(tau_ms)=tau_ms.clone() else { return };
                                    let body=serde_json::json!({"session_id":id,"apply_thermal":*thermal.read(),"tau_ms":tau_ms});
                                    spawn(async move {match settings_owner.post::<serde_json::Value,CalibrationFile>("/api/calibration/long_zero/apply",&body).await {
                                        Ok(v)=>{on_applied.call(v);message.set("Calibration saved and sent to DAQ. Verify zero and a known mass.".into());},Err(_) if !settings_owner.current() => (),
    Err(e) =>message.set(e),
                                    }});
                                }, if *thermal.read() { "Apply temperature, zero & filter" } else { "Apply zero & filter" }
                            }
                        }
                        p { style:"margin:0; font-size:13px; color:{theme.text_secondary};", "{disabled_reason}" }
                        div { class: "gs26-cal-heading", style:"font-size:12px; color:{theme.text_muted};",
                            span { "0 ms disables smoothing." }
                            super::super::info_modal::InfoButton { title: "Smoothing time constant".to_string(), body: "0 ms disables smoothing. At 100 ms, steps take about 300 ms to reach 95%.\n\nRaw recordings remain unfiltered.".to_string() }
                        }
                    }
                    if !message.read().is_empty() { p { role:"status", style:"margin:0; font-size:13px;", "{message}" } }
                }
            }
        }
}

// Lumped, uniform-temperature steel envelope; an illustrative boundary-condition
// model, not a source of live cell temperature or signed zero-drift coefficients.
pub(super) fn steel_lag_preview(v: [f64; 8]) -> Option<(f64, f64, f64)> {
    let [
        diameter_mm,
        height_mm,
        mass_kg,
        heat_capacity,
        h,
        initial,
        ambient,
        minutes,
    ] = v;
    if v.iter().any(|x| !x.is_finite())
        || diameter_mm <= 0.
        || height_mm <= 0.
        || mass_kg <= 0.
        || heat_capacity <= 0.
        || h <= 0.
        || minutes < 0.
        || !(-40.0..=125.0).contains(&initial)
        || !(-40.0..=125.0).contains(&ambient)
    {
        return None;
    }
    let radius = diameter_mm / 2000.;
    let area = 2. * std::f64::consts::PI * radius * (radius + height_mm / 1000.);
    let tau = mass_kg * heat_capacity / (h * area);
    let temperature = ambient + (initial - ambient) * (-minutes * 60. / tau).exp();
    (tau.is_finite() && temperature.is_finite()).then_some((
        tau / 60.,
        -0.05_f64.ln() * tau / 60.,
        temperature,
    ))
}

#[component]
pub(super) fn ThermalGeometryPreview(theme: ThemeConfig) -> Element {
    let mut values =
        use_signal(|| ["74", "34", "1.15", "470", "10", "23", "25", "30"].map(str::to_owned));
    let parsed: Option<Vec<f64>> = values.read().iter().map(|v| v.parse().ok()).collect();
    let result = parsed
        .and_then(|v| v.try_into().ok())
        .and_then(steel_lag_preview);
    let control = thermal_control_style(&theme);
    let labels = [
        "Diameter (mm)",
        "Height (mm)",
        "Estimated mass (kg)",
        "Steel heat capacity (J/kg·K)",
        "Surface heat transfer (W/m²·K)",
        "Initial body temperature (°C)",
        "Ambient temperature (°C)",
        "Time after change (min)",
    ];
    rsx! {
        crate::telemetry_dashboard::RememberedDetails { section_id: "calibration.thermal_geometry", style:"padding:16px; border:1px solid {theme.border_soft}; border-radius:12px;", summary_style: "font-weight:700; cursor:pointer;", summary: rsx! { "Steel geometry · thermal lag preview" },
            div { style:"display:grid; gap:12px; margin-top:14px;",
                div { class: "gs26-cal-heading", style:"font-size:13px; color:{theme.text_secondary};",
                    span { "Illustration only · edits stay in this preview." }
                    super::super::info_modal::InfoButton { title: "Thermal lag preview".to_string(), body: "Explore how slowly a steel body might follow an ambient temperature change. Defaults approximate a DYLF-102-sized solid cylinder (74 × 34 mm); mass and material properties are assumptions. Adjust them to match your cell.\n\nAssumes a uniform body temperature and a sudden, constant ambient change. Mount conduction, sunlight, internal cutouts and changing airflow are omitted.\n\nThis does not change telemetry or calibration, determine kg/°C, or prove settling. ADC die temperature is not the ambient input. Use a body-mounted temperature probe to validate the estimate.".to_string() }
                }
                div { style:"display:grid; gap:10px; grid-template-columns:repeat(auto-fit,minmax(min(100%,190px),1fr));",
                    for (i, label) in labels.iter().enumerate() {
                        label { style:"display:grid; gap:5px; font-size:12px; color:{theme.text_secondary};", "{label}"
                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                                input_style: "{control}; width:100%; box-sizing:border-box;",
                                step: "any",
                                value: "{values.read()[i]}",
                                oninput: move |raw: String| values.write()[i] = raw,
                            }
                        }
                    }
                }
                if let Some((tau, settled, temperature)) = result {
                    div { class: "gs26-cal-metrics", style:"display:grid; gap:10px; grid-template-columns:repeat(auto-fit,minmax(min(100%,190px),1fr));",
                        {metric_card(&theme, "63% response time", format!("{tau:.1} min"))}
                        {metric_card(&theme, "95% response time", format!("{settled:.1} min"))}
                        {metric_card(&theme, "Predicted body temperature", format!("{temperature:.2} °C"))}
                    }
                } else {
                    p { role:"status", "Enter positive dimensions, mass, heat capacity and heat transfer, a nonnegative time, and temperatures from −40 to 125 °C." }
                }
            }
        }
    }
}

#[cfg(test)]
mod steel_preview_tests {
    use super::steel_lag_preview;
    #[test]
    fn thermal_response_has_correct_limits_and_mass_scaling() {
        let v = [74., 34., 1.15, 470., 10., 23., 25., 0.];
        let (tau, t95, initial) = steel_lag_preview(v).unwrap();
        assert_eq!(initial, 23.);
        assert!((t95 / tau - 2.995732).abs() < 1e-5);
        let mut end = v;
        end[7] = t95;
        assert!((steel_lag_preview(end).unwrap().2 - 24.9).abs() < 1e-10);
        end[5] = 25.;
        end[6] = 23.;
        assert!((steel_lag_preview(end).unwrap().2 - 23.1).abs() < 1e-10);
        let mut doubled = v;
        doubled[2] *= 2.;
        assert_eq!(steel_lag_preview(doubled).unwrap().0, 2. * tau);
        for (i, value) in [(0, 0.), (2, -1.), (4, 0.), (5, f64::NAN), (7, -1.)] {
            let mut invalid = v;
            invalid[i] = value;
            assert!(steel_lag_preview(invalid).is_none());
        }
    }
}

#[component]
pub(super) fn ManualLinearCalibration(
    theme: ThemeConfig,
    channel: String,
    mut cfg: Signal<Option<CalibrationFile>>,
    mut dirty: Signal<bool>,
    mut status: Signal<String>,
    mut fit_mode: Signal<String>,
) -> Element {
    let mut slope = use_signal(String::new);
    let mut offset = use_signal(|| "0".to_string());
    // Load-cell channels are fitted as kg = slope × volts + offset.
    let load_cell = matches!(channel.as_str(), "ch1" | "kg50");
    let help = if load_cell {
        "kg = slope (kg/V) × temperature-corrected reading (V) + offset (kg). Applying replaces this sensor's fit and clears its separate tare; captured points are retained. Save to publish."
    } else {
        "Output = slope × temperature-corrected raw + offset. Applying replaces this sensor's fit and clears its separate tare; captured points are retained. Save to publish."
    };
    let (slope_placeholder, offset_placeholder) = if load_cell {
        ("Slope (kg/V)", "Offset (kg)")
    } else {
        ("Slope", "Offset")
    };
    let (slope_unit, offset_unit) = if load_cell { ("kg/V", "kg") } else { ("", "") };
    rsx! {
        crate::telemetry_dashboard::RememberedDetails { section_id: "calibration.manual_slope_offset", style: "padding:12px; border:1px solid {theme.border_soft}; border-radius:10px;", summary_style: "font-weight:700; cursor:pointer;", summary: rsx! { "Manual slope and offset" },
            div { class: "gs26-cal-heading", style: "margin:8px 0; font-size:12px; color:{theme.text_muted};",
                span { "Replaces this sensor's fit; points are kept." }
                super::super::info_modal::InfoButton { title: "Manual slope and offset".to_string(), body: help.to_string() }
            }
            div { class: "gs26-cal-row", style: "display:flex; gap:8px; flex-wrap:wrap; align-items:end;",
                label { class: "gs26-cal-field",
                    span { "Slope" }
                    span { class: "gs26-cal-unit",
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { step: "any", aria_label: "Calibration slope", placeholder: "{slope_placeholder}", value: "{slope}", oninput: move |raw: String| slope.set(raw) }
                        if !slope_unit.is_empty() { span { "{slope_unit}" } }
                    }
                }
                label { class: "gs26-cal-field",
                    span { "Offset" }
                    span { class: "gs26-cal-unit",
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { step: "any", aria_label: "Calibration offset", placeholder: "{offset_placeholder}", value: "{offset}", oninput: move |raw: String| offset.set(raw) }
                        if !offset_unit.is_empty() { span { "{offset_unit}" } }
                    }
                }
                button { r#type: "button", disabled: cfg.read().is_none(),
                    onclick: move |_| {
                        let (Ok(m), Ok(b)) = (slope.read().parse::<f32>(), offset.read().parse::<f32>()) else {
                            status.set("Enter numeric slope and offset".into()); return;
                        };
                        let Some(mut next) = cfg.read().clone() else { return; };
                        match apply_manual_linear(&mut next, &channel, m, b) {
                            Ok(()) => { cfg.set(Some(next)); dirty.set(true); fit_mode.set("linear".into()); status.set("Manual coefficients applied locally to this sensor. Save to publish.".into()); }
                            Err(error) => status.set(error),
                        }
                    }, "Apply to selected sensor"
                }
            }
        }
    }
}

#[cfg(test)]
mod manual_linear_tests {
    use super::*;
    #[test]
    fn manual_fit_changes_only_selected_sensor_and_clears_its_old_tare() {
        let mut cfg = CalibrationFile::default();
        apply_manual_linear(&mut cfg, "ch1", 100.0, 2.0).unwrap();
        let other = cfg.channels["ch1"].clone();
        apply_manual_linear(&mut cfg, "kg50", 200.0, -3.0).unwrap();
        cfg.channels.get_mut("kg50").unwrap().zero_raw = Some(7.0);
        apply_manual_linear(&mut cfg, "kg50", 300.0, -4.0).unwrap();
        assert_eq!(cfg.channels["ch1"], other);
        assert_eq!(cfg.channels["kg50"].zero_raw, None);
        assert_eq!(eval_fit_key(&cfg, "kg50", 0.01), Some(-1.0));
        let before = cfg.clone();
        assert!(apply_manual_linear(&mut cfg, "kg50", f32::NAN, 0.0).is_err());
        assert_eq!(cfg, before);
    }
}
