#![allow(clippy::redundant_locals)]

use super::{
    TELEMETRY_RENDER_EPOCH, UrlConfig,
    layout::{ThemeConfig, ValueFormatter},
    persist, translate_text,
};
use crate::telemetry_dashboard::graph_readout::{
    GraphReadout, PlotBox, ReadoutPoint, ReadoutSeries, ReadoutSource, StaticReadout, XFormat,
    plot_rect,
};
use crate::telemetry_dashboard::sleep_ms;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[path = "calibration_capture.rs"]
mod calibration_capture;

mod file;
use file::*;
mod drafts;
pub(crate) use drafts::*;
mod points;
use points::*;
mod point_ref;
use point_ref::*;
mod fit;
use fit::*;
mod fit_view;
use fit_view::*;
mod panels;
use panels::*;
mod rezero;
use rezero::*;

#[cfg(test)]
#[path = "calibration_sequence_tests.rs"]
mod calibration_sequence_tests;

#[cfg(test)]
mod calibration_eval_tests;
#[cfg(test)]
mod fit_view_tests;
#[cfg(test)]
mod point_ref_tests;

#[component]
pub fn CalibrationTab(
    theme: ThemeConfig,
    can_edit: bool,
    capture_sample_count: usize,
    #[props(default)] context_epoch: Option<Signal<u64>>,
    #[props(default)] on_context_locked: EventHandler<bool>,
    #[props(default)] view_owner: Option<(u64, u64)>,
    #[props(default)] on_context_retired: EventHandler<(u64, u64)>,
) -> Element {
    let original_epoch = context_epoch.map(|epoch| *epoch.peek());
    let settings_owner = super::station_settings_request::use_factory_selected(move || {
        context_epoch
            .zip(original_epoch)
            .is_none_or(|(epoch, original)| original != u64::MAX && *epoch.peek() == original)
    });
    // Immutable scope token: a late old GET/callback cannot retire a new editor.
    let original_view_owner = use_hook(|| view_owner);
    let fit_zoom = crate::telemetry_dashboard::graph_zoom::use_zoom_view();
    use_future(move || async move {
        let Some(original) = original_view_owner else {
            return;
        };
        loop {
            if !settings_owner.current() {
                on_context_retired.call(original);
                return;
            }
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(250).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    });
    let layout_cfg = use_signal(|| None::<CalibrationTabLayout>);
    let sensors = layout_cfg
        .read()
        .as_ref()
        .map(sensors_from_layout)
        .unwrap_or_default();
    let layout_capture_target = layout_cfg
        .read()
        .as_ref()
        .map(|v| v.capture_target_samples)
        .unwrap_or_else(default_capture_target_samples)
        .max(10);
    let effective_capture_sample_count = if capture_sample_count > 0 {
        capture_sample_count
    } else {
        layout_capture_target
    };

    let cfg = use_signal(|| None::<CalibrationFile>);
    // The document `cfg` is (the selected sensor's `store`; load cells and
    // PTs: /api/calibration).
    let cfg_store = use_signal(default_calibration_endpoint);
    let mut context_loaded = use_signal(|| false);
    let mut confirm_discard = use_signal(|| false);
    let can_edit = can_edit && (context_epoch.is_none() || context_loaded());
    let selected_sensor_id = use_signal(|| {
        persist::get_string(CALIBRATION_SELECTED_SENSOR_STORAGE_KEY).unwrap_or_default()
    });
    let fit_mode = use_signal(String::new);
    let known_kg = use_signal(|| "1.0".to_string());
    let manual_kg = use_signal(|| "1.0".to_string());
    let manual_raw = use_signal(String::new);
    let mut manual_temperature = use_signal(|| None::<f32>);
    let selected_point = use_signal(|| None::<SelectedCalibrationPoint>);
    let inspected_point_idx = use_signal(|| None::<SelectedCalibrationPoint>);
    let status = use_signal(|| "Loading calibration...".to_string());
    let dirty = use_signal(|| false);
    let preserve_regression_on_zero_change =
        use_signal(|| persist::get_or(CALIBRATION_PRESERVE_REGRESSION_STORAGE_KEY, "on") != "off");
    let mut manual_capture_busy = use_signal(|| false);
    let manual_capture_progress = use_signal(String::new);
    let manual_capture_progress_epoch = use_signal(|| 0u64);
    let last_sync_poll_ms = use_signal(now_ms);
    let sequence_dialog_open = use_signal(|| false);
    let sequence_dialog_mode = use_signal(|| CaptureMode::SequencePoint);
    let sequence_dialog_weight = use_signal(|| "1.0".to_string());
    let sequence_dialog_captured_raw = use_signal(String::new);
    let sequence_dialog_status = use_signal(String::new);
    let sequence_dialog_replace_existing = use_signal(|| false);
    let sequence_dialog_confirm_reset = use_signal(|| false);
    let sequence_direction = use_signal(|| CaptureDirection::Increasing);
    let sequence_capture_busy = use_signal(|| false);
    let calibration_save_busy = use_signal(|| false);
    let rezero_ui = use_signal(RezeroUi::default);
    let rezero_ctx = RezeroCtx {
        owner: settings_owner,
        ui: rezero_ui,
        cfg,
        cfg_store,
        status,
        armed: use_signal(|| false),
    };
    // Set when the station refused a save because its calibration moved on.
    let mut stale_save = use_signal(|| None::<String>);
    use_effect(move || {
        on_context_locked.call(
            !context_loaded()
                || *dirty.read()
                || manual_capture_busy()
                || *sequence_capture_busy.read()
                || *calibration_save_busy.read(),
        )
    });

    {
        let mut layout_cfg = layout_cfg;
        let mut status = status;
        use_future(move || async move {
            if let Some(cached_layout) = load_cached_calibration_layout() {
                layout_cfg.set(Some(cached_layout));
            }
            match settings_owner
                .get::<CalibrationTabLayout>("/api/calibration_config")
                .await
            {
                Ok(v) => {
                    save_cached_calibration_layout(&v);
                    layout_cfg.set(Some(v));
                }
                Err(_) if !settings_owner.current() => {
                    if let Some(original) = original_view_owner {
                        on_context_retired.call(original);
                    }
                }
                Err(e) => {
                    if layout_cfg.read().is_some() {
                        status.set(format!(
                            "Backend disconnected. Showing cached calibration layout: {e}"
                        ));
                    } else {
                        status.set(format!(
                                "Failed to load calibration config and no cached layout is available: {e}"
                            ));
                    }
                }
            }
        });
    }

    {
        let sensors = sensors.clone();
        let layout_cfg = layout_cfg;
        let mut selected_sensor_id = selected_sensor_id;
        use_effect(move || {
            if layout_cfg.read().is_none() {
                return;
            }
            let cur = selected_sensor_id.read().clone();
            if sensors.iter().any(|s| s.id == cur) {
                return;
            }
            if let Some(first) = sensors.first() {
                selected_sensor_id.set(first.id.clone());
            } else if !cur.is_empty() {
                selected_sensor_id.set(String::new());
                persist::_remove(CALIBRATION_SELECTED_SENSOR_STORAGE_KEY);
            }
        });
    }
    {
        let selected_sensor_id = selected_sensor_id;
        use_effect(move || {
            let sensor_id = selected_sensor_id.read().clone();
            if sensor_id.trim().is_empty() {
                return;
            }
            persist::set_string(CALIBRATION_SELECTED_SENSOR_STORAGE_KEY, &sensor_id);
        });
    }

    {
        let mut cfg = cfg;
        let mut status = status;
        let mut dirty = dirty;
        let mut fit_mode = fit_mode;
        let mut preserve_regression_on_zero_change = preserve_regression_on_zero_change;
        let mut cfg_store = cfg_store;
        let mut selected_sensor_id = selected_sensor_id;
        use_future(move || async move {
            if let Some(cached_cfg) = load_cached_calibration_file(DEFAULT_CALIBRATION_ENDPOINT) {
                cfg.set(Some(cached_cfg));
                if status.read().starts_with("Loading calibration") {
                    status.set("Showing cached calibration data".to_string());
                }
            }
            if let Some(draft) = load_calibration_draft() {
                cfg.set(Some(draft.calibration));
                cfg_store.set(draft.store_endpoint);
                if !draft.sensor_id.is_empty() {
                    selected_sensor_id.set(draft.sensor_id);
                }
                fit_mode.set(draft.fit_mode);
                preserve_regression_on_zero_change.set(draft.preserve_regression_on_zero_change);
                dirty.set(true);
                status.set("Restored unsaved calibration changes from this device".to_string());
            }
            let endpoint = cfg_store.peek().clone();
            match settings_owner.get::<CalibrationFile>(&endpoint).await {
                // The selected sensor's document changed meanwhile.
                Ok(_) if *cfg_store.peek() != endpoint => {}
                Ok(mut v) => {
                    let input_mismatch = context_epoch.is_some()
                        && *dirty.peek()
                        && cfg.peek().as_ref().is_some_and(|draft| {
                            draft.kg50_input != v.kg50_input || draft.kg1000_input != v.kg1000_input
                        });
                    context_loaded.set(!input_mismatch);
                    if input_mismatch {
                        status.set("The saved draft belongs to a different DAQ input. It was kept on this client. Discard and reload before capturing or saving this input.".into());
                        return;
                    }
                    sanitize_calibration_file(&mut v);
                    save_cached_calibration_file(&endpoint, &v);
                    if *dirty.read() {
                        if cfg.read().is_none() {
                            cfg.set(Some(v));
                        }
                        if status.read().starts_with("Loading calibration") {
                            status.set(
                                "Unsaved local calibration changes restored from this device"
                                    .to_string(),
                            );
                        }
                    } else {
                        cfg.set(Some(v));
                        status.set("Calibration loaded".to_string());
                    }
                }
                Err(_) if !settings_owner.current() => {
                    if let Some(original) = original_view_owner {
                        on_context_retired.call(original);
                    }
                }
                Err(e) => {
                    if cfg.read().is_some() {
                        if !*dirty.read() {
                            status.set(format!(
                                "Backend disconnected. Showing cached calibration data: {e}"
                            ));
                        }
                    } else {
                        status.set(format!("Failed to load: {e}"));
                    }
                }
            }
        });
    }

    {
        let mut manual_capture_progress = manual_capture_progress;
        let manual_capture_progress_epoch = manual_capture_progress_epoch;
        use_effect(move || {
            let message = manual_capture_progress.read().clone();
            // Never clear the live sample counter while a capture runs: only
            // the final result (or error) fades, 5 s after it last changed.
            if message.trim().is_empty() || manual_capture_busy() {
                return;
            }
            let epoch = *manual_capture_progress_epoch.read();
            spawn(async move {
                sleep_ms(5_000).await;
                if *manual_capture_progress_epoch.peek() == epoch
                    && !*manual_capture_busy.peek()
                    && *manual_capture_progress.peek() == message
                {
                    manual_capture_progress.set(String::new());
                }
            });
        });
    }

    {
        let preserve_regression_on_zero_change = preserve_regression_on_zero_change;
        use_effect(move || {
            persist::set_string(
                CALIBRATION_PRESERVE_REGRESSION_STORAGE_KEY,
                if *preserve_regression_on_zero_change.read() {
                    "on"
                } else {
                    "off"
                },
            );
        });
    }

    {
        let cfg = cfg;
        let dirty = dirty;
        let fit_mode = fit_mode;
        let preserve_regression_on_zero_change = preserve_regression_on_zero_change;
        use_effect(move || {
            if !settings_owner.current() {
                return;
            }
            if *dirty.read() {
                if let Some(calibration) = cfg.read().clone() {
                    save_calibration_draft(&CalibrationDraft {
                        calibration,
                        fit_mode: fit_mode.read().clone(),
                        preserve_regression_on_zero_change: *preserve_regression_on_zero_change
                            .read(),
                        store_endpoint: cfg_store.read().clone(),
                        sensor_id: selected_sensor_id.read().clone(),
                    });
                }
            } else {
                clear_calibration_draft();
            }
        });
    }

    {
        let mut cfg = cfg;
        let mut status = status;
        let mut last_sync_poll_ms = last_sync_poll_ms;
        let sequence_dialog_open = sequence_dialog_open;
        let dirty = dirty;
        use_effect(move || {
            if *sequence_dialog_open.read() || *dirty.read() {
                return;
            }
            let now = now_ms();
            let last = *last_sync_poll_ms.read();
            if now.saturating_sub(last) < 1_500 {
                return;
            }
            last_sync_poll_ms.set(now);
            let current_cfg = cfg.read().clone();
            let endpoint = cfg_store.read().clone();
            spawn(async move {
                match settings_owner.get::<CalibrationFile>(&endpoint).await {
                    Ok(mut remote_cfg) => {
                        if *dirty.read()
                            || *sequence_dialog_open.read()
                            || cfg.read().as_ref() != current_cfg.as_ref()
                            || *cfg_store.peek() != endpoint
                        {
                            return;
                        }
                        context_loaded.set(true);
                        sanitize_calibration_file(&mut remote_cfg);
                        if current_cfg.as_ref() != Some(&remote_cfg) {
                            save_cached_calibration_file(&endpoint, &remote_cfg);
                            cfg.set(Some(remote_cfg));
                            status.set("Calibration synced from backend".to_string());
                        }
                    }
                    Err(_) if !settings_owner.current() => (),
                    Err(err) => {
                        if current_cfg.is_none() {
                            status.set(format!("Failed to load: {err}"));
                        }
                    }
                }
            });
        });
    }

    {
        // The selected sensor's calibration lives in another document: load
        // it (never while editing: sensors are locked with unsaved changes).
        let mut cfg = cfg;
        let mut cfg_store = cfg_store;
        let mut status = status;
        use_effect(move || {
            let target = layout_cfg.read().as_ref().and_then(|layout| {
                let id = selected_sensor_id.read().clone();
                let sensors = sensors_from_layout(layout);
                sensors
                    .iter()
                    .find(|s| s.id == id)
                    .or(sensors.first())
                    .map(|s| s.store_endpoint().to_string())
            });
            let Some(target) = target else { return };
            if *dirty.read() || *sequence_dialog_open.read() || *cfg_store.read() == target {
                return;
            }
            cfg_store.set(target.clone());
            cfg.set(load_cached_calibration_file(&target));
            status.set("Loading calibration...".to_string());
            spawn(async move {
                match settings_owner.get::<CalibrationFile>(&target).await {
                    Ok(mut loaded) => {
                        if *cfg_store.peek() == target && !*dirty.peek() {
                            sanitize_calibration_file(&mut loaded);
                            save_cached_calibration_file(&target, &loaded);
                            cfg.set(Some(loaded));
                            context_loaded.set(true);
                            status.set("Calibration loaded".to_string());
                        }
                    }
                    Err(_) if !settings_owner.current() => (),
                    Err(error) => {
                        if *cfg_store.peek() == target {
                            status.set(format!("Failed to load: {error}"));
                        }
                    }
                }
            });
        });
    }

    let selected_id = selected_sensor_id.read().clone();
    let selected_sensor = sensors
        .iter()
        .find(|s| s.id == selected_id)
        .cloned()
        .or_else(|| sensors.first().cloned());
    let raw_precision = sensor_raw_precision(selected_sensor.as_ref(), 6);
    // Unit of the known value: the sensor's, else kg (load cells).
    let expected_unit = selected_sensor
        .as_ref()
        .map(|sensor| sensor.expected_label.trim())
        .filter(|unit| !unit.is_empty())
        .unwrap_or("kg")
        .to_string();
    // Load cells are stored in volts; this only chooses V or mV for display/entry.
    let reading_unit = selected_sensor
        .as_ref()
        .map(|sensor| calibration_capture::sensor_reading_unit(&sensor.raw_label))
        .unwrap_or(calibration_capture::ReadingUnit::Raw);
    let channel_key = selected_sensor
        .as_ref()
        .map(|s| s.channel.clone())
        .unwrap_or_default();
    let effective_selected_sensor_id = selected_sensor
        .as_ref()
        .map(|s| s.id.clone())
        .unwrap_or_default();
    let repeat_points = selected_sensor.as_ref().is_some_and(|s| s.repeat_points);
    let reuse_note = if repeat_points {
        "Every capture is kept, also at a mass used before: go up, then down through the same weights."
    } else {
        "Reusing a mass replaces that point."
    };
    let fit_modes = selected_sensor
        .as_ref()
        .map(|s| {
            if s.fit_modes.is_empty() {
                layout_cfg
                    .read()
                    .as_ref()
                    .map(|layout| layout.fit_modes.clone())
                    .filter(|modes| !modes.is_empty())
                    .unwrap_or_default()
            } else {
                s.fit_modes.clone()
            }
        })
        .unwrap_or_default();
    {
        let fit_modes = fit_modes.clone();
        let cfg = cfg;
        let channel_key = channel_key.clone();
        let mut fit_mode = fit_mode;
        let endpoint = selected_sensor
            .as_ref()
            .map(|s| s.store_endpoint().to_string());
        use_effect(move || {
            let current = fit_mode.read().clone();
            if fit_modes.iter().any(|m| m == &current) {
                return;
            }
            // Seed from the sensor's own document, not the one being replaced.
            if cfg.read().is_none() || endpoint.as_deref() != Some(cfg_store.read().as_str()) {
                return;
            }
            let seeded = cfg
                .read()
                .as_ref()
                .and_then(|cfg| resolved_fit_mode_for_channel_key(cfg, &channel_key, &fit_modes));
            if let Some(seeded_mode) =
                seeded.filter(|mode| fit_modes.iter().any(|candidate| candidate == mode))
            {
                fit_mode.set(seeded_mode);
                return;
            }
            if let Some(first) = fit_modes.first() {
                fit_mode.set(first.clone());
            }
        });
    }
    let points = cfg
        .read()
        .as_ref()
        .map(|c| channel_points_by_key(c, &channel_key))
        .unwrap_or_default();
    {
        let points = points.clone();
        let mut selected_point = selected_point;
        let manual_kg = manual_kg;
        let zero_raw = cfg
            .read()
            .as_ref()
            .and_then(|c| zero_raw_for_channel_key(c, &channel_key));
        use_effect(move || {
            let Some(selection) = *selected_point.read() else {
                return;
            };
            let expected = match selection {
                SelectedCalibrationPoint::Zero => {
                    if zero_raw.is_none() {
                        selected_point.set(None);
                        return;
                    }
                    0.0
                }
                SelectedCalibrationPoint::Weighted(idx) => {
                    let Some((_, expected)) = points.get(idx).copied() else {
                        selected_point.set(None);
                        return;
                    };
                    expected
                }
            };
            let kg_matches = manual_kg
                .read()
                .parse::<f32>()
                .ok()
                .is_some_and(|value| (value - expected).abs() <= 0.0001);
            if !kg_matches {
                selected_point.set(None);
            }
        });
    }
    {
        let points = points.clone();
        let manual_kg = manual_kg;
        let mut selected_point = selected_point;
        let zero_raw = cfg
            .read()
            .as_ref()
            .and_then(|c| zero_raw_for_channel_key(c, &channel_key));
        use_effect(move || {
            let Ok(kg) = manual_kg.read().parse::<f32>() else {
                return;
            };
            let next_selection = if kg.abs() <= 0.0001 && zero_raw.is_some() {
                Some(SelectedCalibrationPoint::Zero)
            } else if repeat_points {
                // Several points share a load: only a click in the list
                // selects one; typing a load starts a new point.
                return;
            } else {
                matching_point_idx(&points, kg).map(SelectedCalibrationPoint::Weighted)
            };
            if *selected_point.read() != next_selection {
                selected_point.set(next_selection);
            }
        });
    }
    let sequence_has_zero = cfg.read().as_ref().is_some_and(|c| {
        c.channels
            .get(&channel_key)
            .and_then(|channel| channel.zero_raw)
            .is_some()
    });
    let sequence_has_weighted_points = !points.is_empty();
    let fit_type_s = cfg
        .read()
        .as_ref()
        .and_then(|c| fit_for_channel_key(c, &channel_key))
        .and_then(|f| f.fit_type.clone())
        .unwrap_or_else(|| "linear".to_string());
    let fit_meta_text = cfg.read().as_ref().and_then(|c| {
        if reading_unit.is_voltage() {
            fit_details_text_voltage(c, &channel_key, reading_unit)
        } else {
            fit_details_text_key(c, &channel_key)
        }
    });
    let fit_equation_text = fit_meta_text
        .clone()
        .unwrap_or_else(|| format!("{}={}", translate_text("type"), translate_text(&fit_type_s)));
    let fit_color = selected_sensor
        .as_ref()
        .map(|sensor| sensor.fit_color.as_str())
        .filter(|color| !color.trim().is_empty())
        .unwrap_or("#22d3ee");
    let zero_raw = cfg
        .read()
        .as_ref()
        .and_then(|c| zero_raw_for_channel_key(c, &channel_key));
    let mut display_points = Vec::with_capacity(points.len() + usize::from(zero_raw.is_some()));
    if let Some(raw) = zero_raw {
        display_points.push((raw, 0.0, SelectedCalibrationPoint::Zero));
    }
    for (idx, (raw, expected)) in points.iter().copied().enumerate() {
        display_points.push((raw, expected, SelectedCalibrationPoint::Weighted(idx)));
    }

    let plot_w = 900.0_f32;
    let plot_h = 260.0_f32;
    let pad_l = 56.0_f32;
    let pad_r = 14.0_f32;
    let pad_t = 14.0_f32;
    let pad_b = 28.0_f32;
    // One reference: the current zero's curve the station reads, with each
    // point at its reading moved to the current zero (fit_view.rs).
    let plot_xy: Vec<(f32, f32)> = display_points
        .iter()
        .map(
            |(raw, expected, selection)| match (selection, cfg.read().as_ref()) {
                (SelectedCalibrationPoint::Weighted(_), Some(c)) => {
                    plotted_point(c, &channel_key, *selection, *raw, *expected)
                }
                _ => (*raw, *expected),
            },
        )
        .collect();
    let mut x_min = plot_xy
        .iter()
        .map(|(x, _)| *x)
        .min_by(f32::total_cmp)
        .unwrap_or(0.0);
    let mut x_max = plot_xy
        .iter()
        .map(|(x, _)| *x)
        .max_by(f32::total_cmp)
        .unwrap_or(1.0);
    if (x_max - x_min).abs() < 1e-6 {
        x_min -= 1.0;
        x_max += 1.0;
    }
    let x_pad = (x_max - x_min) * 0.1;
    x_min -= x_pad;
    x_max += x_pad;
    let fit_xy = cfg
        .read()
        .as_ref()
        .map(|c| fit_samples(c, &channel_key, x_min, x_max, 80))
        .unwrap_or_default();
    // The y range holds the points and the whole line: nothing is clamped.
    let mut y_min = plot_xy
        .iter()
        .chain(fit_xy.iter())
        .map(|(_, y)| *y)
        .min_by(f32::total_cmp)
        .unwrap_or(0.0);
    let mut y_max = plot_xy
        .iter()
        .chain(fit_xy.iter())
        .map(|(_, y)| *y)
        .max_by(f32::total_cmp)
        .unwrap_or(1.0);
    if (y_max - y_min).abs() < 1e-6 {
        y_min -= 1.0;
        y_max += 1.0;
    }
    let y_pad = (y_max - y_min) * 0.08;
    y_min -= y_pad;
    y_max += y_pad;
    // Zoomed, the plot shows part of the readings (the value range stays) and the line is
    // sampled again across that part.
    let (domain_min, domain_max) = (x_min, x_max);
    let (shown_min, shown_max) = fit_zoom.visible((f64::from(x_min), f64::from(x_max)));
    let (x_min, x_max) = (shown_min as f32, shown_max as f32);
    let fit_xy = if (x_min, x_max) == (domain_min, domain_max) {
        fit_xy
    } else {
        cfg.read()
            .as_ref()
            .map(|c| fit_samples(c, &channel_key, x_min, x_max, 80))
            .unwrap_or_default()
    };
    let sx = |x: f32| pad_l + ((x - x_min) / (x_max - x_min)) * (plot_w - pad_l - pad_r);
    let sy = |y: f32| pad_t + (1.0 - ((y - y_min) / (y_max - y_min))) * (plot_h - pad_t - pad_b);
    let scatter_xy: Vec<(f32, f32)> = plot_xy.iter().map(|(x, y)| (sx(*x), sy(*y))).collect();
    let fit_path = fit_xy
        .iter()
        .enumerate()
        .map(|(i, (x, y))| {
            format!(
                "{}{:.2},{:.2} ",
                if i == 0 { "M" } else { "L" },
                sx(*x),
                sy(*y)
            )
        })
        .collect::<String>();
    // The 0 line, when the range crosses it.
    let zero_line_y = (y_min < 0.0 && y_max > 0.0).then(|| sy(0.0));
    let readout_source = calibration_readout(
        &fit_xy,
        &plot_xy,
        PlotBox::new(
            f64::from(pad_l),
            f64::from(pad_t),
            f64::from(plot_w - pad_l - pad_r),
            f64::from(plot_h - pad_t - pad_b),
        ),
        &|x, y| (f64::from(sx(x)), f64::from(sy(y))),
        reading_unit,
        (&expected_unit, fit_color, &theme.warning_text),
    );
    let drift_now = cfg
        .read()
        .as_ref()
        .and_then(|c| points_zero(c, &channel_key))
        .map_or(0.0, |p| p.drift);
    let rezero_note = cfg.read().as_ref().and_then(|c| {
        rezero_shift_label(
            c,
            &channel_key,
            reading_unit,
            raw_precision,
            &expected_unit,
            crate::telemetry_dashboard::format_timestamp_ms_local_datetime,
        )
    });
    let recalibration_note = recalibration_suggestion(
        drift_now,
        selected_sensor.as_ref().and_then(|s| s.recalibrate_offset),
        &expected_unit,
    );
    let highlighted_plot_point_idx = (*inspected_point_idx.read()).or(*selected_point.read());
    let inspected_plot_point_idx = *inspected_point_idx.read();
    let active_plot_point = inspected_plot_point_idx.and_then(|selection| {
        display_points
            .iter()
            .find(|(_, _, point)| *point == selection)
            .map(|(raw, expected, _)| (*raw, *expected))
    });
    let active_plot_point_coords = inspected_plot_point_idx.and_then(|selection| {
        display_points
            .iter()
            .position(|(_, _, point)| *point == selection)
            .and_then(|idx| scatter_xy.get(idx).copied())
    });

    let sensor_button_style = |active: bool| {
        if active {
            format!(
                "padding:6px 10px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
                theme.info_accent, theme.info_background, theme.info_text
            )
        } else {
            format!(
                "padding:6px 10px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
                theme.button_border, theme.button_background, theme.button_text
            )
        }
    };
    let neutral_button_style = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
        theme.button_border, theme.button_background, theme.button_text
    );
    let success_button_style = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
        theme.notification_border, theme.notification_background, theme.notification_text
    );
    let warning_button_style = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
        theme.warning_border, theme.warning_background, theme.warning_text
    );
    let error_button_style = format!(
        "padding:6px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
        theme.error_border, theme.error_background, theme.error_text
    );
    let input_style = format!(
        "padding:8px 10px; border-radius:10px; border:1px solid {}; background:{}; color:{};",
        theme.border, theme.panel_background_alt, theme.text_primary
    );
    let select_style = input_style.clone();
    let shell_style = format!(
        "display:flex; flex-direction:column; gap:12px; min-height:100%; overflow:visible; color:{}; background:{};",
        theme.text_primary, theme.tab_shell_background
    );
    let section_style = format!(
        "display:flex; flex-direction:column; gap:10px; padding:14px; border:1px solid {}; border-radius:16px; background:{}; box-shadow:0 10px 24px rgba(0,0,0,0.18);",
        theme.tab_shell_border, theme.panel_background
    );
    let toolbar_style = format!(
        "display:flex; gap:8px; flex-wrap:wrap; align-items:center; padding:10px 12px; border:1px solid {}; border-radius:14px; background:{};",
        theme.border_soft, theme.panel_background_alt
    );
    let sequence_points_summary = if display_points.is_empty() {
        "No saved points yet.".to_string()
    } else {
        display_points
            .iter()
            .map(|(raw, expected, selection)| {
                let note = match (selection, cfg.read().as_ref()) {
                    (SelectedCalibrationPoint::Weighted(idx), Some(c)) => point_note(
                        c,
                        &channel_key,
                        *idx,
                        &expected_unit,
                        crate::telemetry_dashboard::format_timestamp_ms_local_datetime,
                    ),
                    _ => String::new(),
                };
                let residual = cfg
                    .read()
                    .as_ref()
                    .map(|c| {
                        point_fit_text(
                            c,
                            &channel_key,
                            *selection,
                            *raw,
                            *expected,
                            "  ",
                            &expected_unit,
                        )
                    })
                    .unwrap_or_default();
                format!(
                    "{expected:.3} kg <- {}{residual}{note}",
                    reading_unit.format(*raw, raw_precision)
                )
            })
            .chain(
                calibration_capture::step_consistency_warnings(
                    &display_points
                        .iter()
                        .map(|(raw, expected, _)| (*raw, *expected))
                        .collect::<Vec<_>>(),
                )
                .into_iter()
                .map(|warning| format!("Warning: {warning}")),
            )
            .collect::<Vec<_>>()
            .join("\n")
    };
    let active_plot_point_cx = active_plot_point_coords.map(|(cx, _)| cx);
    let active_plot_point_cy = active_plot_point_coords.map(|(_, cy)| cy);
    const GRAPH_POINT_RADIUS_IDLE: f32 = 5.0;
    const GRAPH_POINT_RADIUS_ACTIVE: f32 = 7.0;
    const GRAPH_POINT_TOUCH_RADIUS: f32 = 16.0;
    let point_overlay_height = 86.0_f32;
    let point_overlay_gap_x = 42.0_f32;
    let point_overlay_gap_y = 26.0_f32;
    let point_overlay_width_css = "172px";
    let point_overlay_horizontal_style = active_plot_point_cx.map(|cx| {
        let x_pct = ((cx / plot_w) * 100.0).clamp(0.0, 100.0);
        if x_pct <= 58.0 {
            format!("left:calc({x_pct:.4}% + {point_overlay_gap_x:.1}px);")
        } else {
            let right_pct = (((plot_w - cx) / plot_w) * 100.0).clamp(0.0, 100.0);
            format!("right:calc({right_pct:.4}% + {point_overlay_gap_x:.1}px);")
        }
    });
    let point_overlay_top = active_plot_point_cy.map(|cy| {
        let bottom_space = plot_h - cy;
        let top = if bottom_space > point_overlay_height + point_overlay_gap_y + 10.0 {
            cy + point_overlay_gap_y
        } else {
            cy - point_overlay_height - point_overlay_gap_y
        }
        .clamp(10.0, plot_h - point_overlay_height - 10.0);
        format!("{top:.1}px")
    });
    let point_rows: Vec<(f32, f32, SelectedCalibrationPoint, String, String)> = display_points
        .iter()
        .map(|(raw, expected, selection)| {
            let label = if expected.abs() <= 0.0001 {
                "0.0000 kg (zero)".to_string()
            } else {
                format!("{expected:.4} kg")
            };
            let residual = cfg
                .read()
                .as_ref()
                .map(|c| {
                    point_fit_text(
                        c,
                        &channel_key,
                        *selection,
                        *raw,
                        *expected,
                        " · ",
                        &expected_unit,
                    )
                })
                .unwrap_or_default();
            let raw_label = if reading_unit.is_voltage() {
                format!("{}{residual}", reading_unit.format(*raw, raw_precision))
            } else {
                format!(
                    "raw {}{residual}",
                    format_raw_with_precision(*raw, raw_precision)
                )
            };
            let label = match (selection, cfg.read().as_ref()) {
                (SelectedCalibrationPoint::Weighted(idx), Some(c)) => {
                    label
                        + &point_note(
                            c,
                            &channel_key,
                            *idx,
                            &expected_unit,
                            crate::telemetry_dashboard::format_timestamp_ms_local_datetime,
                        )
                }
                _ => label,
            };
            (*raw, *expected, *selection, label, raw_label)
        })
        .collect();
    let plotted_points: Vec<(f32, f32, SelectedCalibrationPoint)> = scatter_xy
        .iter()
        .copied()
        .zip(display_points.iter().map(|(_, _, selection)| *selection))
        .map(|((cx, cy), selection)| (cx, cy, selection))
        // A zoomed plot leaves out the points beside it.
        .filter(|(cx, _, _)| (pad_l - 0.5..=plot_w - pad_r + 0.5).contains(cx))
        .collect();

    // Re-zero of the selected sensor, when the station offers it.
    let rezero_block = match selected_sensor.as_ref().filter(|s| can_edit && s.rezero) {
        Some(sensor) => rezero_section(
            rezero_ctx,
            &theme,
            sensor,
            reading_unit,
            raw_precision,
            rezero_blocked(
                *dirty.read(),
                manual_capture_busy()
                    || *sequence_capture_busy.read()
                    || *calibration_save_busy.read(),
                sensor.store_endpoint() == cfg_store.read().as_str(),
            ),
        ),
        None => rsx! {},
    };
    if sensors.is_empty() {
        let shell_style = format!(
            "display:flex; flex-direction:column; gap:12px; min-height:100%; overflow:visible; color:{}; background:{};",
            theme.text_primary, theme.tab_shell_background
        );
        let section_style = format!(
            "display:flex; flex-direction:column; gap:10px; padding:14px; border:1px solid {}; border-radius:16px; background:{}; box-shadow:0 10px 24px rgba(0,0,0,0.18);",
            theme.tab_shell_border, theme.panel_background
        );
        return rsx! {
            div { class: "gs26-calibration-workspace gs26-page", style: "{shell_style}",
                style { {include_str!("calibration.css")} }
                div { class: "gs26-cal-section", style: "{section_style}",
                    h2 { style: "margin:0; color:{theme.text_primary}; font-size:20px;", "Calibration" }
                    div { style: "color:{theme.text_muted}; font-size:13px;", "{status.read()}" }
                    if cfg.read().is_some() {
                        div {
                            style: "padding:12px; border:1px solid {theme.border}; border-radius:12px; background:{theme.panel_background_alt}; color:{theme.text_secondary}; font-size:13px;",
                            "Showing the last calibration data seen on this device. The backend is disconnected and the sensor layout mapping is currently unavailable."
                        }
                    } else {
                        div {
                            style: "padding:12px; border:1px solid {theme.border}; border-radius:12px; background:{theme.panel_background_alt}; color:{theme.text_secondary}; font-size:13px;",
                            "No cached calibration layout is available yet for this backend."
                        }
                    }
                }
            }
        };
    }

    rsx! {
        div { class: "gs26-calibration-workspace gs26-page", style: "{shell_style}",
            if confirm_discard() {
                div {role:"alertdialog",aria_label:"Discard calibration changes",aria_modal:true,style:"position:fixed;inset:0;z-index:4300;display:flex;align-items:center;justify-content:center;padding:20px;background:rgba(0,0,0,.45);",
                    section {class:"gs26-modal",style:"width:min(460px,100%);max-height:calc(var(--gs26-app-height,100dvh) - 40px);overflow:auto;box-sizing:border-box;padding:18px;border-radius:14px;background:{theme.panel_background};color:{theme.text_primary};display:grid;gap:12px;",
                        h3 {style:"margin:0;","Discard unsaved calibration changes?"}
                        p {"This removes this client’s draft only after the current station calibration has loaded. No station calibration is changed."}
                        button {r#type:"button",onmounted:move|event|async move{let _=event.data().set_focus(true).await;},onclick:move |_|confirm_discard.set(false),"Keep editing"}
                        button {class:"gs26-modal-danger",r#type:"button",onclick:move |_|{
                            confirm_discard.set(false);
                            let mut cfg=cfg;let mut dirty=dirty;let mut status=status;
                            let endpoint=cfg_store.peek().clone();
                            spawn(async move {
                                match settings_owner.get::<CalibrationFile>(&endpoint).await {
                                    Ok(mut current)=>{sanitize_calibration_file(&mut current);save_cached_calibration_file(&endpoint,&current);cfg.set(Some(current));dirty.set(false);clear_calibration_draft();context_loaded.set(true);stale_save.set(None);status.set("Draft discarded; current station calibration loaded".into());},
                                    Err(_) if !settings_owner.current()=>(),
                                    Err(error)=>status.set(format!("Draft kept: station calibration could not be loaded: {error}")),
                                }
                            });
                        },"Discard and reload"}
                    }
                }
            }

            style { {r#"
                @media (max-width: 1100px) {
                    .gs26-calibration-plot-overlay-desktop { display: none !important; }
                    .gs26-calibration-plot-overlay-mobile { display: block !important; }
                }
                @media (min-width: 1101px) {
                    .gs26-calibration-plot-overlay-mobile { display: none !important; }
                }
            "#} }
            style { {include_str!("calibration.css")} }
            div { class: "gs26-cal-section", style: "{section_style}",
                div { style: "display:flex; align-items:flex-start; justify-content:space-between; gap:12px; flex-wrap:wrap;",
                    div { style: "min-width:0; flex:1 1 16rem;",
                        div { class: "gs26-cal-heading",
                            h2 { style: "margin:0; color:{theme.text_primary}; font-size:20px;", "Calibration" }
                            super::info_modal::InfoButton {
                                title: "Calibration".to_string(),
                                body: if can_edit {
                                    "Select a sensor, capture known loads, review the fit, then save.\n\nSave applies only to the selected sensor. DAQ inputs and station configuration are in Settings → Ground Station.".to_string()
                                } else {
                                    "Current calibration data, active regression, and captured points are shown here.".to_string()
                                },
                            }
                        }
                        div { role:"status", style:"margin-top:6px;color:{theme.text_secondary};font-size:13px;", "{status.read()}" }
                        if let Some(message) = stale_save.read().clone() {
                            div { class: "gs26-calibration-stale", role: "alert",
                                style: "margin-top:8px; padding:10px 12px; border-radius:12px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text}; font-size:13px; display:grid; gap:8px; max-width:640px;",
                                span { "{message}" }
                                div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                                    button { r#type: "button", style: "{neutral_button_style}",
                                        disabled: *sequence_capture_busy.read() || manual_capture_busy() || *calibration_save_busy.read(),
                                        onclick: move |_| confirm_discard.set(true),
                                        "Reload station calibration…"
                                    }
                                }
                            }
                        }
                    }
                    div { class: "gs26-cal-header-actions", style: "display:flex; align-items:center; gap:8px; flex-wrap:wrap;",
                        if *dirty.read() {
                            div { style: "padding:8px 10px; border-radius:12px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text}; font-size:12px; font-weight:700; text-transform:uppercase; letter-spacing:0.04em;", "Unsaved" }
                        } else if context_epoch.is_some() && !context_loaded() {
                            div {role:"status","Loading station calibration"}
                        } else {
                            div { style: "padding:8px 10px; border-radius:12px; border:1px solid {theme.info_accent}; background:{theme.info_background}; color:{theme.info_text}; font-size:12px; font-weight:700; text-transform:uppercase; letter-spacing:0.04em;", "Saved" }
                        }
                        if *dirty.read() {
                            button {r#type:"button",style:"{neutral_button_style}",disabled:*sequence_capture_busy.read()||manual_capture_busy()||*calibration_save_busy.read(),
                                onclick:move |_|confirm_discard.set(true),"Discard unsaved changes"}
                        }
                        // Save appears with unsaved changes; a clean calibration
                        // shows only the Saved chip (no disabled Save beside it).
                        if can_edit && *dirty.read() {
                            button {
                                r#type: "button",
                                style: "{success_button_style}",
                                disabled: cfg.read().is_none() || *sequence_capture_busy.read() || *calibration_save_busy.read(),
                                onclick: {
                                    let mut cfg = cfg;
                                    let mut status = status;
                                    let mut dirty = dirty;
                                    let mut calibration_save_busy = calibration_save_busy;
                                    let selected_sensor = selected_sensor.clone();
                                    move |_| {
                                        if *calibration_save_busy.read() { return; }
                                        let Some(next) = cfg.read().clone() else {
                                            status.set("No calibration data loaded".to_string());
                                            return;
                                        };
                                        let Some(sensor) = selected_sensor.clone() else { return; };
                                        let endpoint = cfg_store.peek().clone();
                                        if sensor.store_endpoint() != endpoint {
                                            status.set("Not saved: this sensor's calibration is not loaded. Reload the calibration.".to_string());
                                            return;
                                        }
                                        let (from, to) = match load_cached_calibration_file(&endpoint) {
                                            Some(saved) => crate::telemetry_dashboard::setting_confirm::json_diff(&saved, &next),
                                            None => ("the station's saved calibration".to_string(), "the edited calibration".to_string()),
                                        };
                                        let (from, to) = (format!("{}: {from}", sensor.label), format!("{}: {to}", sensor.label));
                                        let request = CalibrationSaveRequest::new(sensor.channel, next.clone());
                                        calibration_save_busy.set(true);
                                        spawn(async move {
                                            let Some(asked) = crate::telemetry_dashboard::setting_confirm::ask("sensor_calibration", from, to).await else {
                                                calibration_save_busy.set(false);
                                                return;
                                            };
                                            status.set(format!("Saving {} calibration…", sensor.label));
                                            match settings_owner.post::<CalibrationSaveRequest, CalibrationFile>(&endpoint, &request).await {
                                                Ok(mut saved_cfg) => {
                                                    asked.record();
                                                    sanitize_calibration_file(&mut saved_cfg);
                                                    save_cached_calibration_file(&endpoint, &saved_cfg);
                                                    let mut current = cfg.read().clone().unwrap_or_default();
                                                    stale_save.set(None);
                                                    if accept_calibration_save(&mut current, &next, saved_cfg) {
                                                        cfg.set(Some(current));
                                                        dirty.set(false);
                                                        clear_calibration_draft();
                                                        status.set("Selected sensor saved; other calibrations preserved".to_string());
                                                    } else {
                                                        cfg.set(Some(current));
                                                        status.set("Earlier calibration saved; newer local edits are preserved. Save again to publish them.".to_string());
                                                    }
                                                }
                                                Err(_) if !settings_owner.current() => return,
                                                Err(e) => {
                                                    // Never overwrite: find out whether the station's calibration
                                                    // moved on, and if so offer a reload instead of a retry.
                                                    let station = if save_refusal_needs_station(&e) {
                                                        settings_owner.get::<CalibrationFile>(&endpoint).await.ok()
                                                    } else {
                                                        None
                                                    };
                                                    if !settings_owner.current() { return; }
                                                    match save_refusal(&e, &next, station.as_ref()) {
                                                        SaveRefusal::Stale(reason) => {
                                                            let message = stale_save_message(&reason);
                                                            status.set(message.clone());
                                                            stale_save.set(Some(message));
                                                        }
                                                        SaveRefusal::Failed(error) => status.set(format!("Save failed: {error}")),
                                                    }
                                                }
                                            }
                                            calibration_save_busy.set(false);
                                        });
                                    }
                                },
                                "Save"
                            }
                        }
                        {rezero_block}
                    }
                }

            div { class: "gs26-cal-row gs26-cal-chips", style: "{toolbar_style}",
                span { style: "color:{theme.text_secondary};", "Sensors" }
                for sensor in sensors.iter().cloned() {
                    button {
                        style: "{sensor_button_style(sensor.id == effective_selected_sensor_id)}",
                        disabled: *dirty.read() || *sequence_capture_busy.read() || *calibration_save_busy.read(),
                        onclick: {
                            let mut selected_sensor_id = selected_sensor_id;
                            let mut selected_point = selected_point;
                            let mut fit_mode = fit_mode;
                            let sensor_id = sensor.id.clone();
                            move |_| {
                                if *selected_sensor_id.peek() != sensor_id {
                                    // Each sensor starts with its own saved (else default)
                                    // fit, never the one chosen for another sensor.
                                    fit_mode.set(String::new());
                                    clear_manual_entry(ManualEntrySignals {
                                        raw: manual_raw,
                                        kg: manual_kg,
                                        temperature: manual_temperature,
                                        progress: manual_capture_progress,
                                        progress_epoch: manual_capture_progress_epoch,
                                    });
                                }
                                selected_sensor_id.set(sensor_id.clone());
                                selected_point.set(None);
                            }
                        },
                        "{sensor.label}"
                    }
                }
            }
            if let Some(input) = selected_sensor.as_ref().and_then(|sensor| sensor.input.clone()) {
                p { class: "gs-lead", "{sensor_input_text(&input)}" }
                if input.needs_calibration {
                    div { class: "gs-notice--warn", "This input has no calibration yet. Capture a zero and at least one known load, then save." }
                }
            }

            div { class: "gs26-cal-metrics", style: "display:grid; gap:10px; grid-template-columns:repeat(auto-fit,minmax(min(100%,190px),1fr));",
                CalibrationLiveMetrics {
                    theme: theme.clone(),
                    selected_sensor: selected_sensor.clone(),
                    calibration: cfg.read().clone(),
                    channel_key: channel_key.clone(),
                }
                {metric_card(&theme, "Active Fit", fit_type_s.clone())}
                if let Some(source) = cfg.read().as_ref().and_then(|c| c.channel_sources.get(&channel_key)).cloned() {
                    {metric_card(&theme, "Calibration source", source.text(crate::telemetry_dashboard::format_timestamp_ms_local_datetime))}
                }
            }
            }

            div { class: "gs26-cal-section", style: "{section_style}",
            div {
                div { class: "gs26-cal-heading",
                    div { style: "font-size:16px; font-weight:800; color:{theme.text_primary};", "Guided calibration" }
                    super::info_modal::InfoButton {
                        title: "Guided calibration".to_string(),
                        body: "Choose the direction that matches the physical setup. Capture at least two known loads, let each reading settle, and save only after reviewing the plotted fit.\n\nLow to high: start unloaded at zero, then add known weights in increasing order.\n\nHigh to low: start with the highest known weight, remove weight between points, and finish unloaded at zero.\n\nNew sequence replaces this sensor's points with the first capture. Continue existing adds points to the current sequence. ".to_string() + reuse_note,
                    }
                }
            }

            if can_edit {
            div { style: "display:grid; grid-template-columns:repeat(auto-fit,minmax(min(100%,250px),1fr)); gap:10px;",
                button {
                    r#type: "button",
                    key: "calibration-direction-increasing",
                    class: "gs26-cal-direction",
                    disabled: *sequence_capture_busy.read(),
                    style: if *sequence_direction.read() == CaptureDirection::Increasing { "padding:14px; text-align:left; border-radius:14px; border:2px solid var(--cal-accent, #22d3ee); background:rgba(34,211,238,0.10); color:inherit; cursor:pointer;" } else { "padding:14px; text-align:left; border-radius:14px; border:1px solid currentColor; background:transparent; color:inherit; cursor:pointer; opacity:0.78;" },
                    onclick: {
                        let sequence_direction = sequence_direction;
                        move |event| {
                            choose_capture_direction(event, sequence_direction, CaptureDirection::Increasing);
                        }
                    },
                    div { style: "font-weight:800;", "Low to high" }
                    div { style: "color:{theme.text_muted}; font-size:12px; font-weight:500; line-height:1.4;", "Zero first, then add weight" }
                }
                button {
                    r#type: "button",
                    key: "calibration-direction-decreasing",
                    class: "gs26-cal-direction",
                    disabled: *sequence_capture_busy.read(),
                    style: if *sequence_direction.read() == CaptureDirection::Decreasing { "padding:14px; text-align:left; border-radius:14px; border:2px solid var(--cal-accent, #22d3ee); background:rgba(34,211,238,0.10); color:inherit; cursor:pointer;" } else { "padding:14px; text-align:left; border-radius:14px; border:1px solid currentColor; background:transparent; color:inherit; cursor:pointer; opacity:0.78;" },
                    onclick: {
                        let sequence_direction = sequence_direction;
                        move |event| {
                            choose_capture_direction(event, sequence_direction, CaptureDirection::Decreasing);
                        }
                    },
                    div { style: "font-weight:800;", "High to low" }
                    div { style: "color:{theme.text_muted}; font-size:12px; font-weight:500; line-height:1.4;", "Heaviest first, end at zero" }
                }
            }
            }

            div { style: "display:flex; gap:8px; flex-wrap:wrap; color:{theme.text_secondary}; font-size:12px;",
                span { style: "padding:6px 9px; border:1px solid {theme.border_soft}; border-radius:999px;", "1  Select sensor" }
                span { style: "padding:6px 9px; border:1px solid {theme.border_soft}; border-radius:999px;", "2  Stabilize load" }
                span { style: "padding:6px 9px; border:1px solid {theme.border_soft}; border-radius:999px;", "3  Capture point" }
                span { style: "padding:6px 9px; border:1px solid {theme.border_soft}; border-radius:999px;", "4  Review & save" }
            }

            if can_edit {
            div { class: "gs26-cal-row", style: "{toolbar_style}",
                label { class: "gs26-cal-field",
                    span { if *sequence_direction.read() == CaptureDirection::Decreasing { "Current mass (start high)" } else { "Next known mass" } }
                    span { class: "gs26-cal-unit",
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            input_style: "{input_style}",
                            step: "0.01",
                            placeholder: if *sequence_direction.read() == CaptureDirection::Decreasing { "Current mass — start high (kg)" } else { "Next known mass (kg)" },
                            value: "{known_kg.read()}",
                            disabled: !can_edit,
                            oninput: {
                                let mut known_kg = known_kg;
                                move |raw: String| known_kg.set(raw)
                            },
                        }
                        span { "{expected_unit}" }
                    }
                }
                button {
                    style: "{warning_button_style}",
                    disabled: selected_sensor.is_none() || !can_edit || manual_capture_busy(),
                    onclick: {
                        let mut sequence_dialog_open = sequence_dialog_open;
                        let mut sequence_dialog_mode = sequence_dialog_mode;
                        let mut sequence_dialog_weight = sequence_dialog_weight;
                        let mut sequence_dialog_captured_raw = sequence_dialog_captured_raw;
                        let mut sequence_dialog_status = sequence_dialog_status;
                        let mut sequence_dialog_replace_existing = sequence_dialog_replace_existing;
                        let mut sequence_dialog_confirm_reset = sequence_dialog_confirm_reset;
                        let known_kg = known_kg;
                        let sequence_direction = sequence_direction;
                        move |_| {
                            let descending = *sequence_direction.read() == CaptureDirection::Decreasing;
                            sequence_dialog_mode.set(if descending { CaptureMode::SequencePoint } else { CaptureMode::SequenceZero });
                            sequence_dialog_weight.set(if descending { known_kg.read().clone() } else { "0".to_string() });
                            sequence_dialog_captured_raw.set(String::new());
                            sequence_dialog_status.set(if descending {
                                "Keep the highest known load applied and capture it first. Then remove weight and capture progressively lower points."
                                    .to_string()
                            } else {
                                "Remove all load, allow the reading to settle, and capture zero first."
                                    .to_string()
                            });
                            sequence_dialog_replace_existing.set(true);
                            sequence_dialog_confirm_reset.set(false);
                            sequence_dialog_open.set(true);
                        }
                    },
                    "New sequence…"
                }
                if (*sequence_direction.read() == CaptureDirection::Increasing && sequence_has_zero)
                    || (*sequence_direction.read() == CaptureDirection::Decreasing && sequence_has_weighted_points) {
                    button {
                        style: "{neutral_button_style}",
                        disabled: selected_sensor.is_none() || !can_edit,
                        onclick: {
                            let mut sequence_dialog_open = sequence_dialog_open;
                            let mut sequence_dialog_mode = sequence_dialog_mode;
                            let mut sequence_dialog_weight = sequence_dialog_weight;
                            let mut sequence_dialog_captured_raw = sequence_dialog_captured_raw;
                            let mut sequence_dialog_status = sequence_dialog_status;
                            let mut sequence_dialog_replace_existing = sequence_dialog_replace_existing;
                            let mut sequence_dialog_confirm_reset = sequence_dialog_confirm_reset;
                            let known_kg = known_kg;
                            move |_| {
                                sequence_dialog_mode.set(CaptureMode::SequencePoint);
                                sequence_dialog_weight.set(known_kg.read().clone());
                                sequence_dialog_captured_raw.set(String::new());
                                sequence_dialog_status.set(
                                    if *sequence_direction.read() == CaptureDirection::Decreasing {
                                        format!("Remove weight, let the reading settle, enter the lower remaining mass, and capture. {reuse_note}")
                                    } else {
                                        format!("Add weight, let the reading settle, enter the total known mass, and capture. {reuse_note}")
                                    },
                                );
                                sequence_dialog_replace_existing.set(false);
                                sequence_dialog_confirm_reset.set(false);
                                sequence_dialog_open.set(true);
                            }
                        },
                        "Continue existing…"
                    }
                }
                if *sequence_direction.read() == CaptureDirection::Decreasing && sequence_has_weighted_points && !sequence_has_zero {
                    button {
                        style: "{success_button_style}",
                        disabled: selected_sensor.is_none() || !can_edit,
                        onclick: {
                            let mut sequence_dialog_open = sequence_dialog_open;
                            let mut sequence_dialog_mode = sequence_dialog_mode;
                            let mut sequence_dialog_weight = sequence_dialog_weight;
                            let mut sequence_dialog_captured_raw = sequence_dialog_captured_raw;
                            let mut sequence_dialog_status = sequence_dialog_status;
                            let mut sequence_dialog_replace_existing = sequence_dialog_replace_existing;
                            let mut sequence_dialog_confirm_reset = sequence_dialog_confirm_reset;
                            move |_| {
                                sequence_dialog_mode.set(CaptureMode::SequenceZero);
                                sequence_dialog_weight.set("0".to_string());
                                sequence_dialog_captured_raw.set(String::new());
                                sequence_dialog_status.set(
                                    "Remove all load, wait for a stable reading, then capture the final zero point. Existing weighted points will be kept."
                                        .to_string(),
                                );
                                sequence_dialog_replace_existing.set(false);
                                sequence_dialog_confirm_reset.set(false);
                                sequence_dialog_open.set(true);
                            }
                        },
                        "Finish at Zero..."
                    }
                }
            }
            }

            crate::telemetry_dashboard::RememberedDetails { section_id: "calibration.advanced_fit_tools", style: "border:1px solid {theme.border_soft}; border-radius:14px; background:{theme.panel_background_alt};", summary_style: "padding:11px 12px; cursor:pointer; color:{theme.text_secondary}; font-size:13px; font-weight:700;", summary: rsx! { "Advanced fit and manual point tools" },
            div { style: "display:flex; flex-direction:column; gap:10px; padding:0 10px 10px;",
            div { class: "gs26-cal-row", style: "{toolbar_style}",
                span { style: "color:{theme.text_secondary};", "Regression" }
                if can_edit {
                    select {
                        style: "{select_style}",
                        value: "{fit_mode.read()}",
                        onchange: {
                            let mut fit_mode = fit_mode;
                            move |e| fit_mode.set(e.value())
                        },
                        for mode in fit_modes.iter() {
                            option { value: "{mode}", "{mode}" }
                        }
                    }
                } else {
                    div { style: "padding:8px 12px; border-radius:999px; border:1px solid {theme.info_accent}; background:{theme.info_background}; color:{theme.info_text}; font-weight:700;", "{fit_mode.read()}" }
                }
                if can_edit {
                    button {
                        style: "{neutral_button_style}",
                        disabled: cfg.read().is_none(),
                        onclick: {
                            let mut cfg = cfg;
                            let selected_sensor = selected_sensor.clone();
                            let fit_mode = fit_mode;
                            let mut status = status;
                            let mut dirty = dirty;
                            move |_| {
                                let Some(mut current_cfg) = cfg.read().clone() else {
                                    status.set("No calibration data loaded".to_string());
                                    return;
                                };
                                let Some(sensor) = selected_sensor.clone() else {
                                    status.set("No sensor selected".to_string());
                                    return;
                                };
                                match local_refit_channel(
                                    &mut current_cfg,
                                    &sensor.channel,
                                    fit_mode.read().as_str(),
                                ) {
                                    Ok(()) => {
                                        cfg.set(Some(current_cfg));
                                        dirty.set(true);
                                        status.set("Refit preview updated locally".to_string());
                                    }
                                    Err(_) if !settings_owner.current() => (),
                                    Err(e) => status.set(format!("Refit failed: {e}")),
                                }
                            }
                        },
                        "Refit"
                    }
                }
            }

            if can_edit {
            div { class: "gs26-cal-row", style: "{toolbar_style}",
                label {
                    style: "display:flex; align-items:center; gap:8px; color:{theme.text_secondary}; font-size:13px;",
                    input {
                        r#type: "checkbox",
                        checked: *preserve_regression_on_zero_change.read(),
                        onchange: {
                            let mut preserve_regression_on_zero_change = preserve_regression_on_zero_change;
                            move |_| {
                                let next = !*preserve_regression_on_zero_change.read();
                                preserve_regression_on_zero_change.set(next);
                            }
                        }
                    }
                    span { "Preserve regression when changing zero point" }
                }
            }
            }
            }
            }

            if can_edit {
            div { class: "gs26-cal-heading", style: "margin-top:8px;",
                h3 { style: "margin:0; font-size:15px;", "Manual calibration point" }
                super::info_modal::InfoButton { title: "Manual calibration point".to_string(), body: manual_entry_help(reading_unit) }
            }
            div { class: "gs26-cal-row", style: "{toolbar_style}",
                label { class: "gs26-cal-field",
                    span { "Known value" }
                    span { class: "gs26-cal-unit",
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            input_style: "{input_style}",
                            aria_label: "Known weight or reference value",
                            step: "any",
                            placeholder: "Known mass (kg)",
                            value: "{manual_kg.read()}",
                            disabled: !can_edit,
                            oninput: {
                                let mut manual_kg = manual_kg;
                                move |raw: String| manual_kg.set(raw)
                            },
                        }
                        span { "{expected_unit}" }
                    }
                }
                label { class: "gs26-cal-field",
                    span { "Sensor reading" }
                    span { class: "gs26-cal-unit",
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            input_style: "{input_style}",
                            step: "any",
                            placeholder: "{manual_reading_placeholder(reading_unit)}",
                            aria_label: "Manual sensor reading ({reading_unit.label()})",
                            value: "{manual_raw.read()}",
                            disabled: !can_edit,
                            oninput: {
                                let mut manual_raw = manual_raw;
                                move |raw: String| { manual_temperature.set(None); manual_raw.set(raw); }
                            },
                        }
                        span { "{reading_unit.label()}" }
                    }
                }
                button {
                    style: "{success_button_style}",
                    disabled: cfg.read().is_none() || !can_edit,
                    onclick: {
                        let mut cfg = cfg;
                        let selected_sensor = selected_sensor.clone();
                        let manual_kg = manual_kg;
                        let manual_raw = manual_raw;
                        let fit_mode = fit_mode;
                        let preserve_regression_on_zero_change =
                            preserve_regression_on_zero_change;
                        let mut status = status;
                        let mut dirty = dirty;
                        move |_| {
                            let kg = match crate::telemetry_dashboard::settings::numeric_draft::validate(
                                &manual_kg.read(),
                                &Default::default(),
                            ) {
                                Ok(Some(kg)) => kg as f32,
                                Ok(None) => return,
                                Err(problem) => {
                                    status.set(format!("Known value: {problem}"));
                                    return;
                                }
                            };
                            // Entered in display units (V or mV); stored in volts.
                            let Some(raw) = reading_unit.parse_entry(&manual_raw.read()) else {
                                status.set(format!("Invalid manual reading ({})", reading_unit.label()));
                                return;
                            };
                            if !kg.is_finite() || !raw.is_finite() {
                                status.set("Weight and reading must be finite numbers".into());
                                return;
                            }
                            let Some(sensor) = selected_sensor.clone() else {
                                status.set("No sensor selected".to_string());
                                return;
                            };
                            let selected_channel = sensor.channel.clone();
                            let mut next = cfg.read().clone().unwrap_or_default();
                            if sensor.repeat_points && kg.abs() > 1e-6 {
                                edit_repeat_point(
                                    &mut next,
                                    &selected_channel,
                                    *selected_point.peek(),
                                    kg,
                                    raw,
                                    *sequence_direction.peek(),
                                    now_ms() as i64,
                                );
                            } else {
                                upsert_point_by_key(
                                    &mut next,
                                    &selected_channel,
                                    kg,
                                    raw,
                                    *preserve_regression_on_zero_change.read(),
                                );
                            }
                            record_temperature_capture(&mut next, &sensor.data_type, kg, raw, *manual_temperature.read());
                            let refit_err = refresh_local_fit_preview(
                                &mut next,
                                &selected_channel,
                                fit_mode.read().as_str(),
                            )
                            .err();
                            cfg.set(Some(next.clone()));
                            dirty.set(true);
                            if let Some(err) = refit_err {
                                status.set(format!(
                                    "Point updated locally, but preview refit failed: {err}. Keeping the existing backend regression until a valid refit succeeds."
                                ));
                            } else {
                                status.set("Point updated locally and refit preview refreshed. Save to push changes to the backend.".to_string());
                            }
                        }
                    },
                    "Add/Update Point"
                }
                button {
                    style: "{neutral_button_style}",
                    disabled: selected_sensor.is_none() || !can_edit,
                    onclick: {
                        let selected_sensor = selected_sensor.clone();
                        let mut manual_raw = manual_raw;
                        let mut status = status;
                        let mut manual_capture_progress = manual_capture_progress;
                        let mut manual_capture_progress_epoch = manual_capture_progress_epoch;
                        let is_edit_capture = selected_point.read().is_some();
                        move |_| {
                            let Some(sensor) = selected_sensor.clone() else {
                                status.set("No sensor selected".to_string());
                                return;
                            };
                            let capture_kind = if is_edit_capture { "edit" } else { "point" };
                            let initial_message = format!(
                                "Capturing {} samples for {} {}...",
                                effective_capture_sample_count, sensor.label, capture_kind
                            );
                            manual_capture_progress_epoch += 1;
                            manual_capture_progress.set(initial_message.clone());
                            status.set(initial_message);
                            let sensor_label = sensor.label.clone();
                            let capture_selection = selected_sensor_id.peek().clone();
                            manual_capture_busy.set(true);
                            spawn(async move {
                                let sensor = match current_sensor_spec(settings_owner, layout_cfg, sensor).await {
                                    Ok(sensor) => sensor,
                                    Err(err) => {
                                        manual_capture_progress.set(err.clone());
                                        status.set(err);
                                        manual_capture_busy.set(false);
                                        return;
                                    }
                                };
                                let reading_unit = calibration_capture::sensor_reading_unit(&sensor.raw_label);
                                let capture_calibration = cfg.read().clone().unwrap_or_default();
                                match capture_average_raw_sample(
                                    sensor.data_type.clone(),
                                    sensor.reading_sender().map(str::to_owned),
                                    effective_capture_sample_count,
                                    capture_calibration,
                                    sensor.capture_limits,
                                    reading_unit,
                                    |completed, target| {
                                        // A sensor switch clears this capture's progress;
                                        // never write it back for the old sensor.
                                        if *selected_sensor_id.peek() != capture_selection {
                                            return;
                                        }
                                        let progress = format!(
                                            "Capturing samples for {}: {}/{}",
                                            sensor_label, completed, target
                                        );
                                        manual_capture_progress.set(progress.clone());
                                        status.set(progress);
                                    },
                                )
                                .await
                                {
                                    _ if !settings_owner.current() => return,
                                    _ if *selected_sensor_id.peek() != capture_selection => {}
                                    Ok((summary, temperature)) => {
                                        let raw = summary.mean;
                                        manual_temperature.set(temperature);
                                        manual_raw.set(reading_unit.entry_text(raw, sensor_raw_precision(Some(&sensor), 6)));
                                        let warning = sensor.capture_limits.and_then(|l| l.warning(&summary, reading_unit)).map(|w| format!(" {w}")).unwrap_or_default();
                                        let done = format!(
                                            "Captured averaged reading {} from {} samples on {} ({}).{warning}",
                                            format_reading(reading_unit, raw, Some(&sensor)),
                                            summary.used, sensor.label, summary.stats_text(reading_unit)
                                        );
                                        manual_capture_progress.set(done.clone());
                                        status.set(done);
                                    }
                                    Err(err) => {
                                        manual_capture_progress.set(err.clone());
                                        status.set(err);
                                    }
                                }
                                manual_capture_busy.set(false);
                            });
                        }
                    },
                    if selected_point.read().is_some() { "Capture for Edit" } else { "Capture for Point" }
                }
                // Keep the box while a capture runs so the layout never jumps.
                if manual_capture_busy() || !manual_capture_progress.read().is_empty() {
                    div { role: "status", "aria-live": "polite",
                        style: "padding:6px 10px; min-height:20px; display:flex; align-items:center; font-size:12px; color:{theme.info_text}; border:1px solid {theme.info_accent}; border-radius:12px; background:{theme.info_background}; font-variant-numeric:tabular-nums;",
                        "{manual_capture_progress.read()}"
                    }
                }
            }
            }

            if can_edit {
                if let Some(sensor) = selected_sensor.as_ref() {
                    ManualLinearCalibration {
                        key: "manual-linear-{sensor.channel}",
                        theme: theme.clone(), channel: sensor.channel.clone(),
                        cfg, dirty, status, fit_mode,
                    }
                }
            }
            if can_edit {
            div { class: "gs26-cal-row gs26-cal-chips", style: "{toolbar_style}",
                button {
                    style: "{error_button_style}",
                    disabled: cfg.read().is_none() || selected_point.read().is_none() || !can_edit,
                    onclick: {
                        let mut cfg = cfg;
                        let selected_sensor = selected_sensor.clone();
                        let mut selected_point = selected_point;
                        let fit_mode = fit_mode;
                        let mut status = status;
                        let mut dirty = dirty;
                        move |_| {
                            let Some(selection) = *selected_point.read() else {
                                status.set("Select a point first".to_string());
                                return;
                            };
                            let Some(sensor) = selected_sensor.clone() else {
                                status.set("No sensor selected".to_string());
                                return;
                            };
                            let mut next = cfg.read().clone().unwrap_or_default();
                            let removed = match selection {
                                SelectedCalibrationPoint::Zero => {
                                    remove_zero_by_key(&mut next, &sensor.channel)
                                }
                                SelectedCalibrationPoint::Weighted(idx) => {
                                    remove_point_by_key(&mut next, &sensor.channel, idx)
                                }
                            };
                            if !removed {
                                status.set("Invalid selected point".to_string());
                                return;
                            }
                            let refit_err = refresh_local_fit_preview(
                                &mut next,
                                &sensor.channel,
                                fit_mode.read().as_str(),
                            )
                            .err();
                            cfg.set(Some(next.clone()));
                            selected_point.set(None);
                            dirty.set(true);
                            if let Some(err) = refit_err {
                                status.set(format!(
                                    "Point removed locally, but preview refit failed: {err}. Keeping the existing backend regression until a valid refit succeeds."
                                ));
                            } else {
                                status.set("Point removed locally and refit preview refreshed. Save to push changes to the backend.".to_string());
                            }
                        }
                    },
                    "Remove Selected"
                }
                button {
                    style: "{error_button_style}",
                    disabled: cfg.read().is_none() || !can_edit,
                    onclick: {
                        let mut cfg = cfg;
                        let selected_sensor = selected_sensor.clone();
                        let mut selected_point = selected_point;
                        let mut status = status;
                        let mut dirty = dirty;
                        move |_| {
                            let Some(sensor) = selected_sensor.clone() else {
                                status.set("No sensor selected".to_string());
                                return;
                            };
                            let mut next = cfg.read().clone().unwrap_or_default();
                            reset_channel_by_key(&mut next, &sensor.channel);
                            cfg.set(Some(next.clone()));
                            selected_point.set(None);
                            dirty.set(true);
                            status.set("Channel reset locally. Save to push changes to the backend.".to_string());
                        }
                    },
                    "Reset Channel"
                }
            }
            }
            }

            div { class: "gs26-cal-section", style: "{section_style}",
            div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 320px), 1fr)); gap:12px; align-items:start;",
                div { style: "display:flex; flex-direction:column; gap:8px;",
                    div { style: "font-size:13px; font-weight:700; color:{theme.text_secondary}; text-transform:uppercase; letter-spacing:0.04em;", "Points" }
                    div { style: "display:grid; grid-template-columns:1fr; gap:6px; border:1px solid {theme.border}; border-radius:12px; padding:10px; background:{theme.panel_background_alt}; max-height:420px; overflow:auto;",
                for (raw, expected, selection, point_label, raw_label) in point_rows.clone().into_iter() {
                    button {
                        class: "gs26-cal-point",
                        style: if *selected_point.read() == Some(selection) {
                            format!(
                                "text-align:left; padding:8px; border-radius:8px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
                                theme.info_accent, theme.info_background, theme.info_text
                            )
                        } else {
                            format!(
                                "text-align:left; padding:8px; border-radius:8px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
                                theme.border_soft, theme.panel_background_alt, theme.text_primary
                            )
                        },
                        onclick: {
                            let mut selected_point = selected_point;
                            let mut manual_kg = manual_kg;
                            let mut manual_raw = manual_raw;
                            move |_| {
                                selected_point.set(Some(selection));
                                manual_kg.set(format!("{expected}"));
                                manual_raw.set(reading_unit.entry_text(raw, raw_precision));
                            }
                        },
                        div { style: "font-weight:700;", "{point_label}" }
                        div { style: "font-size:12px; opacity:0.82;", "{raw_label}" }
                    }
                }
                if display_points.is_empty() {
                    div { style: "color:{theme.text_muted};", "(no points for this channel)" }
                }
            }
                }
                div { style: "display:flex; flex-direction:column; gap:10px;",
            div { style: "border:1px solid {theme.border}; border-radius:12px; padding:10px; background:{theme.panel_background_alt}; overflow:visible;",
                div {
                    style: "display:flex; align-items:center; gap:10px; flex-wrap:wrap; padding:6px 8px 10px 8px;",
                    svg { width: "30", height: "10", view_box: "0 0 30 10", style: "display:block; flex:0 0 auto;",
                        line { x1:"2", y1:"5", x2:"28", y2:"5", stroke:"{fit_color}", "stroke-width":"2.5", "stroke-linecap":"round" }
                    }
                    div {
                        style: "color:{fit_color}; font-size:12px; font-weight:700; letter-spacing:0.03em; text-transform:uppercase;",
                        "Calibration Fit"
                    }
                    div {
                        class: "gs26-cal-fit-equation",
                        style: "min-width:0; color:{fit_color}; font-family:var(--gs-font-mono); font-variant-numeric:tabular-nums; white-space:pre-wrap; word-break:break-word; line-height:1.45; min-height:20px;",
                        "{fit_equation_text}"
                    }
                }
                if let Some(note) = rezero_note.clone() {
                    div { class: "gs26-cal-rezero-shift", style: "padding:0 8px 6px 8px; color:{theme.text_secondary}; font-size:12px;", "{note}" }
                }
                if let Some(note) = recalibration_note.clone() {
                    div { class: "gs26-cal-recalibrate", style: "margin:0 8px 8px 8px; padding:6px 10px; border-radius:10px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text}; font-size:12px;", "{note}" }
                }
                div {
                    class: "gs26-cal-plot",
                    style: "position:relative; width:100%; height:260px; overflow:visible;",
                    onclick: {
                        let mut inspected_point_idx = inspected_point_idx;
                        move |_| inspected_point_idx.set(None)
                    },
                svg { view_box: "0 0 {plot_w} {plot_h}", style: "width:100%; height:260px; display:block; overflow:visible;",
                    rect { x:"0", y:"0", width:"{plot_w}", height:"{plot_h}", fill:"{theme.panel_background_alt}" }
                    line { x1:"{pad_l}", y1:"{pad_t}", x2:"{pad_l}", y2:"{plot_h - pad_b}", stroke:"{theme.border_strong}", "stroke-width":"1" }
                    line { x1:"{pad_l}", y1:"{plot_h - pad_b}", x2:"{plot_w - pad_r}", y2:"{plot_h - pad_b}", stroke:"{theme.border_strong}", "stroke-width":"1" }
                    if let Some(y0) = zero_line_y {
                        line { class: "gs26-cal-zero-line", x1:"{pad_l}", y1:"{y0}", x2:"{plot_w - pad_r}", y2:"{y0}", stroke:"{theme.border_strong}", "stroke-width":"1", "stroke-dasharray":"4 4" }
                        text { class: "gs26-cal-plot-axis", x:"{pad_l + 4.0}", y:"{y0 - 4.0}", fill:"{theme.text_muted}", "font-size":"11", "0 {expected_unit}" }
                    }
                    {fit_zoom.clip(PlotBox::new(f64::from(pad_l), f64::from(pad_t), f64::from(plot_w - pad_l - pad_r), f64::from(plot_h - pad_t - pad_b)))}
                    if !fit_path.is_empty() {
                        path { class: "gs26-cal-fit-line", d: "{fit_path}", fill:"none", stroke:"{fit_color}", "stroke-width":"2.5", clip_path: "{fit_zoom.clip_url()}" }
                    }
                    for (cx, cy, selection) in plotted_points.clone().into_iter() {
                        circle {
                            class: "gs26-cal-dot",
                            "data-active": if highlighted_plot_point_idx == Some(selection) { "true" } else { "false" },
                            cx:"{cx}",
                            cy:"{cy}",
                            r: if highlighted_plot_point_idx == Some(selection) { "{GRAPH_POINT_RADIUS_ACTIVE}" } else { "{GRAPH_POINT_RADIUS_IDLE}" },
                            "data-kind": if selection == SelectedCalibrationPoint::Zero { "zero" } else { "point" },
                            // The zero is where the line reads 0, not a calibration point: a ring.
                            fill: if highlighted_plot_point_idx == Some(selection) { "{theme.info_accent}" } else if selection == SelectedCalibrationPoint::Zero { "none" } else { "{theme.warning_text}" },
                            stroke: if highlighted_plot_point_idx == Some(selection) { "{theme.info_text}" } else if selection == SelectedCalibrationPoint::Zero { "{fit_color}" } else { "none" },
                            "stroke-width": if highlighted_plot_point_idx == Some(selection) { "1.5" } else if selection == SelectedCalibrationPoint::Zero { "2" } else { "0" },
                            style: "cursor:pointer;",
                            onmouseenter: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |_| inspected_point_idx.set(Some(selection))
                            },
                            onmouseleave: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |_| inspected_point_idx.set(None)
                            },
                            onclick: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |evt| {
                                    evt.stop_propagation();
                                    inspected_point_idx.set(Some(selection));
                                }
                            }
                        }
                        circle {
                            class: "gs26-cal-hit",
                            cx:"{cx}",
                            cy:"{cy}",
                            r:"{GRAPH_POINT_TOUCH_RADIUS}",
                            fill:"transparent",
                            stroke:"transparent",
                            style:"cursor:pointer;",
                            onmouseenter: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |_| inspected_point_idx.set(Some(selection))
                            },
                            onmouseleave: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |_| inspected_point_idx.set(None)
                            },
                            onclick: {
                                let mut inspected_point_idx = inspected_point_idx;
                                move |evt| {
                                    evt.stop_propagation();
                                    inspected_point_idx.set(Some(selection));
                                }
                            }
                        }
                        if selection == SelectedCalibrationPoint::Zero {
                            text { class: "gs26-cal-zero-label", x:"{cx + 8.0}", y:"{cy - 8.0}", fill:"{fit_color}", "font-size":"11", "zero" }
                        }
                    }
                    text { class: "gs26-cal-plot-axis", x:"6", y:"14", fill:"{theme.text_muted}", "font-size":"11", {format!("y max {:.3}", y_max)} }
                    text { class: "gs26-cal-plot-axis", x:"6", y:"{plot_h - pad_b + 4.0}", fill:"{theme.text_muted}", "font-size":"11", {format!("y min {:.3}", y_min)} }
                    text { class: "gs26-cal-plot-axis", x:"{pad_l}", y:"{plot_h - 6.0}", fill:"{theme.text_muted}", "font-size":"11", {format!("x min {}", reading_unit.format(x_min, raw_precision))} }
                    text { class: "gs26-cal-plot-axis", x:"{plot_w - 130.0}", y:"{plot_h - 6.0}", fill:"{theme.text_muted}", "font-size":"11", {format!("x max {}", reading_unit.format(x_max, raw_precision))} }
                    {plot_rect(PlotBox::new(f64::from(pad_l), f64::from(pad_t), f64::from(plot_w - pad_l - pad_r), f64::from(plot_h - pad_t - pad_b)))}
                }
                GraphReadout { source: readout_source }
                crate::telemetry_dashboard::graph_zoom::GraphZoom { link: "", label: "Calibration fit", view: fit_zoom, domain: (f64::from(domain_min), f64::from(domain_max)) }
                if let (Some((raw, expected)), Some(panel_horizontal_style), Some(panel_top)) = (active_plot_point, point_overlay_horizontal_style.clone(), point_overlay_top.clone()) {
                    div {
                        class: "gs26-calibration-plot-overlay-desktop",
                        style: "position:absolute; {panel_horizontal_style} top:{panel_top}; transform:translateZ(0); width:{point_overlay_width_css}; max-width:calc(100% - 24px); box-sizing:border-box; padding:10px 12px; border-radius:14px; border:1px solid {theme.info_accent}; background:{theme.panel_background}; color:{theme.text_primary}; box-shadow:0 14px 28px rgba(0,0,0,0.28); pointer-events:none; z-index:3; overflow-wrap:anywhere;",
                        div { style: "font-size:11px; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.05em; margin-bottom:6px;", "Selected Point" }
                        div { style: "display:grid; gap:4px; font-size:12px; line-height:1.35;",
                            div { style: "display:flex; justify-content:space-between; gap:10px; flex-wrap:wrap;",
                                span { "Value" }
                                span { "{expected:.4} kg" }
                            }
                            div { style: "display:flex; justify-content:space-between; gap:10px; flex-wrap:wrap;",
                                span { if reading_unit.is_voltage() { "Reading" } else { "Raw" } }
                                span { "{reading_unit.format(raw, raw_precision)}" }
                            }
                        }
                    }
                }
                }
                div { class: "gs26-cal-plot-ranges", "aria-hidden": "true",
                    span { {format!("y min {:.3}", y_min)} }
                    span { {format!("y max {:.3}", y_max)} }
                    span { {format!("x min {}", reading_unit.format(x_min, raw_precision))} }
                    span { {format!("x max {}", reading_unit.format(x_max, raw_precision))} }
                }
                div {
                    class: "gs26-calibration-plot-overlay-mobile",
                    style: "display:none; width:100%; box-sizing:border-box; margin-top:10px; min-height:108px;",
                    if let Some((raw, expected)) = active_plot_point {
                        div {
                            style: "width:100%; box-sizing:border-box; padding:10px 12px; border-radius:14px; border:1px solid {theme.info_accent}; background:{theme.panel_background}; color:{theme.text_primary}; box-shadow:0 10px 24px rgba(0,0,0,0.18); overflow-wrap:anywhere;",
                            div { style: "font-size:11px; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.05em; margin-bottom:6px;", "Selected Point" }
                            div { style: "display:grid; gap:4px; font-size:12px; line-height:1.35;",
                                div { style: "display:flex; justify-content:space-between; gap:10px; flex-wrap:wrap;",
                                    span { "Value" }
                                    span { "{expected:.4} kg" }
                                }
                                div { style: "display:flex; justify-content:space-between; gap:10px; flex-wrap:wrap;",
                                    span { if reading_unit.is_voltage() { "Reading" } else { "Raw" } }
                                    span { "{reading_unit.format(raw, raw_precision)}" }
                                }
                            }
                        }
                    } else {
                        div { style: "font-size:11px; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.05em; margin-bottom:6px;", "Selected Point" }
                        div { style: "padding:10px 12px; border-radius:14px; border:1px dashed {theme.border}; background:{theme.panel_background}; color:{theme.text_muted}; font-size:12px;", "Tap a point to inspect its value and reading." }
                    }
                }
            }
                }
            }
            if let Some(sensor) = selected_sensor.as_ref().filter(|s| matches!(s.data_type.as_str(), "KG1000" | "KG50")) {
                crate::telemetry_dashboard::RememberedDetails { section_id: "calibration.temperature", class: "gs26-calibration-temperature gs26-cal-section", style: "{section_style}", summary_style: "cursor:pointer;font-weight:700;", summary: rsx! { "Temperature calibration and diagnostics — {sensor.label}" },
                    ThermalGeometryPreview { theme: theme.clone() }
                    ThermalCompensationMetrics {
                        theme: theme.clone(),
                        selected_sensor: selected_sensor.clone(),
                        calibration: cfg.read().clone(),
                        channel_key: channel_key.clone(),
                        dirty: *dirty.read(),
                    }
            if can_edit {
                if let Some(sensor) = selected_sensor.as_ref().filter(|s| matches!(s.data_type.as_str(), "KG1000" | "KG50")) {
                    LongZeroPanel { key:"long-zero-{sensor.id}",
                        theme: theme.clone(),
                        sensor: sensor.data_type.clone(),
                        dirty: *dirty.read(),
                        on_applied: { let mut cfg = cfg; let mut dirty = dirty; move |updated: CalibrationFile| { cfg.set(Some(updated)); dirty.set(false); } },
                    }
                }
            }
                    if can_edit {
                        ThermalPointCapture {
                            key: "thermal-point-{sensor.id}",
                            theme: theme.clone(),
                            sensor: sensor.data_type.clone(),
                            dirty: *dirty.read(),
                            on_applied: { let mut cfg = cfg; move |saved: CalibrationFile| { cfg.set(Some(saved)); } },
                        }
                    }

                }
            }

            if *sequence_dialog_open.read() {
                div {
                    style: "position:fixed; inset:0; z-index:4200; display:flex; align-items:center; justify-content:center; padding:20px; background:rgba(0,0,0,0.45);",
                    onclick: {
                        let mut sequence_dialog_open = sequence_dialog_open;
                        move |_| sequence_dialog_open.set(false)
                    },
                    div {
                        class: "gs26-modal",
                        style: "width:min(560px, 100%); max-height:calc(var(--gs26-app-height,100dvh) - 40px); overflow:auto; box-sizing:border-box; display:flex; flex-direction:column; gap:12px; padding:16px; border-radius:16px; border:1px solid {theme.tab_shell_border}; background:{theme.panel_background}; box-shadow:0 16px 40px rgba(0,0,0,0.35);",
                        onclick: move |evt| evt.stop_propagation(),
                        div {
                            style: "display:flex; align-items:flex-start; justify-content:space-between; gap:12px; flex-wrap:wrap;",
                            div {
                                div { style: "font-size:18px; font-weight:700; color:{theme.text_primary};",
                                    if *sequence_dialog_replace_existing.read() { "New sequence" } else { "Continue existing" }
                                }
                                div { style: "margin-top:4px; font-size:13px; color:{theme.text_muted};", "{sequence_dialog_status.read()}" }
                            }
                        }
                        if *sequence_dialog_replace_existing.read() {
                            div {
                                style: "padding:12px; border-radius:12px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text};",
                                div { style: "font-weight:700; margin-bottom:4px;", "Replace Existing Sequence" }
                                div { style: "font-size:13px;", "The first capture in this sequence will replace the current channel calibration points and fit." }
                                label { style: "margin-top:8px; display:flex; align-items:center; gap:8px; font-size:13px;",
                                    input {
                                        r#type: "checkbox",
                                        checked: *sequence_dialog_confirm_reset.read(),
                                        onchange: {
                                            let mut sequence_dialog_confirm_reset = sequence_dialog_confirm_reset;
                                            move |evt| {
                                                sequence_dialog_confirm_reset
                                                    .set(evt.checked());
                                            }
                                        }
                                    }
                                    span { "I understand this will replace the existing sequence data." }
                                }
                            }
                        }
                        div { style:"font-size:13px;color:{theme.text_secondary};",
                            if *sequence_direction.read() == CaptureDirection::Decreasing { "High to low" } else { "Low to high" }
                            " · Capture the reading at each known mass (kg); the fit is kg vs reading. Prefilled non-zero masses are editable in both sequences; zero captures remain 0 kg."
                        }
                        div { class: "gs26-cal-row", style: "{toolbar_style}",
                            label { class: "gs26-cal-field",
                                span { if *sequence_dialog_mode.read() == CaptureMode::SequenceZero { "Zero mass" } else { "Known mass" } }
                                span { class: "gs26-cal-unit",
                                    crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                                        input_style: "{input_style}",
                                        step: "0.01",
                                        placeholder: if *sequence_dialog_mode.read() == CaptureMode::SequenceZero { "Sequence zero mass (kg)" } else { "Sequence point mass (kg)" },
                                        value: "{sequence_dialog_weight.read()}",
                                        disabled: *sequence_dialog_mode.read() == CaptureMode::SequenceZero || *sequence_capture_busy.read(),
                                        oninput: {
                                            let mut sequence_dialog_weight = sequence_dialog_weight;
                                            move |raw: String| sequence_dialog_weight.set(raw)
                                        },
                                    }
                                    span { "{expected_unit}" }
                                }
                            }
                            label { class: "gs26-cal-field",
                                span { "Captured reading" }
                                input {
                                    style: "{input_style}",
                                    r#type: "text",
                                    readonly: true,
                                    placeholder: "Appears after capture",
                                    value: "{sequence_dialog_captured_raw.read()}",
                                }
                            }
                            button {
                                r#type: "button",
                                style: "{success_button_style}",
                                disabled: !can_edit || *sequence_capture_busy.read() || (*sequence_dialog_replace_existing.read() && !*sequence_dialog_confirm_reset.read()),
                                onclick: {
                                    let selected_sensor = selected_sensor.clone();
                                    let known_kg = known_kg;
                                    let mut cfg = cfg;
                                    let mut dirty = dirty;
                                    let mut status = status;
                                    let fit_mode = fit_mode;
                                    let mut sequence_dialog_mode = sequence_dialog_mode;
                                    let mut sequence_dialog_weight = sequence_dialog_weight;
                                    let mut sequence_dialog_captured_raw = sequence_dialog_captured_raw;
                                    let mut sequence_dialog_status = sequence_dialog_status;
                                    let mut sequence_dialog_replace_existing = sequence_dialog_replace_existing;
                                    let mut sequence_dialog_confirm_reset = sequence_dialog_confirm_reset;
                                    let sequence_direction = sequence_direction;
                                    let mut sequence_dialog_open = sequence_dialog_open;
                                    let mut sequence_capture_busy = sequence_capture_busy;
                                    move |_| {
                                        if *sequence_capture_busy.read() { return; }
                                        let Some(sensor) = selected_sensor.clone() else {
                                            sequence_dialog_status.set("No sensor selected.".to_string());
                                            return;
                                        };
                                        // Freeze the request before awaiting live samples. Changing
                                        // UI controls must not reinterpret or reset an in-flight capture.
                                        let mode = *sequence_dialog_mode.read();
                                        let weight = if mode == CaptureMode::SequenceZero {
                                            0.0
                                        } else {
                                            match sequence_dialog_weight.read().trim().parse::<f32>() {
                                                Ok(value) if value.is_finite() && value.abs() > 1e-6 => value,
                                                _ => {
                                                    sequence_dialog_status.set("Enter a finite non-zero sequence point mass.".to_string());
                                                    return;
                                                }
                                            }
                                        };
                                        let replace_existing = *sequence_dialog_replace_existing.read();
                                        if replace_existing && !*sequence_dialog_confirm_reset.read() { return; }
                                        if cfg.read().is_none() {
                                            sequence_dialog_status.set("Wait for calibration to load before capturing.".to_string());
                                            return;
                                        }
                                        sequence_capture_busy.set(true);
                                        sequence_dialog_status.set(format!(
                                            "Capturing and adding {} live samples for {}...",
                                            effective_capture_sample_count,
                                            sensor.label
                                        ));
                                        let sensor_label = sensor.label.clone();
                                        let capture_selection = selected_sensor_id.peek().clone();
                                        spawn(async move {
                                            let sensor = match current_sensor_spec(settings_owner, layout_cfg, sensor).await {
                                                Ok(sensor) => sensor,
                                                Err(err) => {
                                                    sequence_dialog_status.set(err);
                                                    sequence_capture_busy.set(false);
                                                    return;
                                                }
                                            };
                                            let reading_unit = calibration_capture::sensor_reading_unit(&sensor.raw_label);
                                            let capture_calibration = cfg.read().clone().unwrap_or_default();
                                            match capture_average_raw_sample(
                                                sensor.data_type.clone(),
                                                sensor.reading_sender().map(str::to_owned),
                                                effective_capture_sample_count,
                                                capture_calibration,
                                                sensor.capture_limits,
                                                reading_unit,
                                                |completed, target| {
                                                    sequence_dialog_status.set(format!(
                                                        "Capturing samples for {}: {}/{}",
                                                        sensor_label, completed, target
                                                    ));
                                                },
                                            )
                                            .await
                                            {
                                                Ok(_) if !settings_owner.current() || *selected_sensor_id.peek() != capture_selection => return,
                                                Ok((summary, temperature)) => {
                                                    let (raw, captured) = (summary.mean, summary.used);
                                                    let stats = summary.stats_text(reading_unit);
                                                    let warning = sensor.capture_limits.and_then(|l| l.warning(&summary, reading_unit)).map(|w| format!("{w} ")).unwrap_or_default();
                                                    let mut next = cfg.read().clone().unwrap_or_default();
                                                    if let Err(error) = apply_sequence_capture(
                                                        &mut next, &sensor.channel, mode, weight, raw, replace_existing,
                                                        sensor.repeat_points.then(|| (*sequence_direction.peek(), now_ms() as i64)),
                                                    ) {
                                                        sequence_dialog_status.set(error);
                                                        sequence_capture_busy.set(false);
                                                        return;
                                                    }
                                                    record_temperature_capture(&mut next, &sensor.data_type, if mode == CaptureMode::SequenceZero { 0.0 } else { weight }, raw, temperature);
                                                    let refit_err = refresh_local_fit_preview(
                                                        &mut next,
                                                        &sensor.channel,
                                                        fit_mode.read().as_str(),
                                                    )
                                                    .err();
                                                    cfg.set(Some(next));
                                                    dirty.set(true);
                                                    sequence_dialog_captured_raw.set(
                                                        format_reading(reading_unit, raw, Some(&sensor)),
                                                    );
                                                    if mode == CaptureMode::SequenceZero {
                                                        if let Some(err) = refit_err.as_ref() {
                                                            status.set(format!(
                                                                "Captured zero for {} locally, but preview refit failed: {}. Keeping the existing backend regression until a valid refit succeeds.",
                                                                sensor.label, err
                                                            ));
                                                        } else {
                                                            status.set(format!(
                                                                "Captured zero for {} locally. Continue adding points, then Save to push changes to the backend.",
                                                                sensor.label
                                                            ));
                                                        }
                                                        if *sequence_direction.read() == CaptureDirection::Decreasing && !replace_existing {
                                                            sequence_dialog_status.set(format!(
                                                                "{warning}Final zero captured as {} from {} samples on {} ({}). Review the fit, then save the calibration.",
                                                                format_reading(reading_unit, raw, Some(&sensor)), captured, sensor.label, stats
                                                            ));
                                                            sequence_dialog_open.set(false);
                                                        } else {
                                                            sequence_dialog_mode.set(CaptureMode::SequencePoint);
                                                            sequence_dialog_weight.set(known_kg.read().clone());
                                                            sequence_dialog_replace_existing.set(false);
                                                            sequence_dialog_confirm_reset.set(false);
                                                            sequence_dialog_status.set(format!(
                                                                "{warning}Zero captured as {} from {} samples on {} ({}). Add the next known mass and capture again.",
                                                                format_reading(reading_unit, raw, Some(&sensor)), captured, sensor.label, stats
                                                            ));
                                                        }
                                                    } else {
                                                        if let Some(err) = refit_err.as_ref() {
                                                            status.set(format!(
                                                                "Captured {} kg on {} locally, but preview refit failed: {}. Keeping the existing backend regression until a valid refit succeeds.",
                                                                weight, sensor.label, err
                                                            ));
                                                        } else {
                                                            status.set(format!(
                                                                "Captured {} kg on {} locally. Capture another point or Save to push changes to the backend.",
                                                                weight, sensor.label
                                                            ));
                                                        }
                                                        // Only the first capture of a new sequence replaces
                                                        // old data; subsequent high-to-low points must accumulate.
                                                        sequence_dialog_replace_existing.set(false);
                                                        sequence_dialog_confirm_reset.set(false);
                                                        sequence_dialog_status.set(format!(
                                                            "{warning}Added/updated {weight} kg as {} from {} samples on {} ({stats}). Enter the next mass and capture again.",
                                                            format_reading(reading_unit, raw, Some(&sensor)),
                                                            captured,
                                                            sensor.label
                                                        ));
                                                    }
                                                }
                                                Err(_) if !settings_owner.current() => return,
                                                Err(err) => sequence_dialog_status.set(err),
                                            }
                                            sequence_capture_busy.set(false);
                                        });
                                    }
                                },
                                if *sequence_dialog_mode.read() == CaptureMode::SequenceZero {
                                    "Capture Zero"
                                } else {
                                    "Capture Averaged Sample"
                                }
                            }
                            if repeat_points && sequence_has_weighted_points && !*sequence_dialog_replace_existing.read() {
                                button {
                                    r#type: "button",
                                    style: "{neutral_button_style}",
                                    disabled: !can_edit || *sequence_capture_busy.read(),
                                    onclick: {
                                        let channel = channel_key.clone();
                                        let mut cfg = cfg;
                                        let mut dirty = dirty;
                                        let mut sequence_dialog_status = sequence_dialog_status;
                                        move |_| {
                                            let Some(mut next) = cfg.read().clone() else { return; };
                                            let Some(last) = next.channels.get(&channel).and_then(|c| c.points.last().cloned()) else { return; };
                                            let index = next.channels[&channel].points.len() - 1;
                                            remove_point_by_key(&mut next, &channel, index);
                                            let refit = refresh_local_fit_preview(&mut next, &channel, fit_mode.read().as_str());
                                            cfg.set(Some(next));
                                            dirty.set(true);
                                            sequence_dialog_status.set(match refit {
                                                Ok(()) => format!("Removed the last point ({} kg).", last.expected),
                                                Err(error) => format!("Removed the last point ({} kg), but the refit failed: {error}", last.expected),
                                            });
                                        }
                                    },
                                    "Remove last point"
                                }
                            }
                            if *sequence_direction.read() == CaptureDirection::Decreasing
                                && *sequence_dialog_mode.read() == CaptureMode::SequencePoint
                                && !*sequence_dialog_replace_existing.read() && sequence_has_weighted_points {
                                button {
                                    r#type: "button",
                                    style: "{neutral_button_style}",
                                    disabled: !can_edit || *sequence_capture_busy.read(),
                                    onclick: {
                                        let mut sequence_dialog_mode = sequence_dialog_mode;
                                        let mut sequence_dialog_weight = sequence_dialog_weight;
                                        let mut sequence_dialog_status = sequence_dialog_status;
                                        move |_| {
                                            sequence_dialog_mode.set(CaptureMode::SequenceZero);
                                            sequence_dialog_weight.set("0".to_string());
                                            sequence_dialog_status.set("Remove all load and let the reading settle. Capture Zero to finish; all weighted points are preserved.".to_string());
                                        }
                                    },
                                    "Finish at zero…"
                                }
                            }
                        }
                        div {
                            style: "display:grid; gap:6px; padding:12px; border:1px solid {theme.border}; border-radius:12px; background:{theme.panel_background_alt};",
                            div { style: "font-size:12px; font-weight:700; color:{theme.text_secondary}; text-transform:uppercase; letter-spacing:0.04em;", "Current Points" }
                            pre { style: "margin:0; font-size:12px; line-height:1.5; color:{theme.text_primary}; white-space:pre-wrap; word-break:break-word; font-family:var(--gs-font-mono);", "{sequence_points_summary}" }
                        }
                        div { class: "gs26-cal-dialog-actions", style: "display:flex; justify-content:flex-end; gap:8px; flex-wrap:wrap;",
                            button {
                                style: "{neutral_button_style}",
                                onmounted: move |event| async move { let _ = event.data().set_focus(true).await; },
                                onclick: {
                                    let mut sequence_dialog_open = sequence_dialog_open;
                                    move |_| sequence_dialog_open.set(false)
                                },
                                "Cancel"
                            }
                            button {
                                style: "{success_button_style}",
                                disabled: !can_edit,
                                onclick: {
                                    let mut sequence_dialog_open = sequence_dialog_open;
                                    move |_| {
                                        sequence_dialog_open.set(false);
                                    }
                                },
                                "Done"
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
mod thermal_calibration_tests;

#[cfg(test)]
mod capture_safeguard_tests;

/// The graph readout of the calibration fit: the fit line's samples and the
/// points, by reading (in the unit the page shows) and known value.
fn calibration_readout(
    fit: &[(f32, f32)],
    points: &[(f32, f32)],
    plot: PlotBox,
    to_view: &dyn Fn(f32, f32) -> (f64, f64),
    reading_unit: calibration_capture::ReadingUnit,
    (expected_unit, fit_color, point_color): (&str, &str, &str),
) -> ReadoutSource {
    let per_volt = if reading_unit == calibration_capture::ReadingUnit::Millivolts {
        1000.0
    } else {
        1.0
    };
    let samples = |values: &[(f32, f32)]| {
        values
            .iter()
            .map(|&(x, y)| {
                let (vx, vy) = to_view(x, y);
                let (fx, fy) = plot.fraction(vx, vy);
                ReadoutPoint {
                    fx,
                    fy,
                    x: f64::from(x) * per_volt,
                    y: f64::from(y),
                }
            })
            .collect()
    };
    let x_unit = if reading_unit.is_voltage() {
        reading_unit.label()
    } else {
        ""
    };
    ReadoutSource::of(StaticReadout {
        x_label: "Reading".to_string(),
        x_format: XFormat::Unit(x_unit.to_string()),
        series: vec![
            ReadoutSeries {
                points: samples(fit),
                ..ReadoutSeries::new("Fit", expected_unit, fit_color)
            },
            ReadoutSeries {
                points: samples(points),
                ..ReadoutSeries::new("Point", expected_unit, point_color)
            },
        ],
    })
}
