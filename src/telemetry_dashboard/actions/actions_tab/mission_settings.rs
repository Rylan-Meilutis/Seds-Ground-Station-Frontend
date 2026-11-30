//! Mission settings and fill target editors.
use super::*;

/// Shared mission configuration lives in Ground Station Settings, not Actions.
#[component]
pub(in crate::telemetry_dashboard) fn MissionSettings(
    mut layout: ActionsTabLayout,
    action_policy: Signal<ActionPolicyMsg>,
    backend_fill_targets: Signal<Option<FillTargetsConfig>>,
    abort_only_mode: bool,
    theme: ThemeConfig,
) -> Element {
    let settings_owner = super::super::station_settings_request::use_factory();
    let abort_only_mode = abort_only_mode || !auth::can_view_actions();
    layout.show_flight_setup = true;
    layout.show_fill_targets = true;
    let mut flight_setup = use_signal(|| None::<FlightSetupConfig>);
    let mut flight_setup_status = use_signal(String::new);
    let mut flight_setup_busy = use_signal(|| false);
    let mut fill_targets = use_signal(|| None::<FillTargetsConfig>);
    let mut fill_targets_status = use_signal(String::new);
    let mut fill_targets_busy = use_signal(|| false);
    use_effect(move || {
        if !settings_owner.current() {
            return;
        }
        spawn(async move {
            match settings_owner
                .get::<FlightSetupConfig>("/api/flight_setup")
                .await
            {
                Ok(cfg) => flight_setup.set(Some(cfg)),
                Err(_) if !settings_owner.current() => (),
                Err(err) => flight_setup_status.set(format!("Flight setup load failed: {err}")),
            }
        });
    });
    use_effect(move || {
        if !settings_owner.current() {
            return;
        }
        spawn(async move {
            match settings_owner
                .get::<FillTargetsConfig>("/api/fill_targets")
                .await
            {
                Ok(cfg) => {
                    let mut backend_fill_targets = backend_fill_targets;
                    backend_fill_targets.set(Some(cfg.clone()));
                    let mut fill_targets = fill_targets;
                    fill_targets.set(Some(cfg));
                }
                Err(_) if !settings_owner.current() => (),
                Err(err) => fill_targets_status.set(format!("Fill targets load failed: {err}")),
            }
        });
    });
    use_effect(move || {
        if !settings_owner.current() {
            return;
        }
        if fill_targets_status.read().starts_with("Unsaved") {
            return;
        }
        if let Some(cfg) = backend_fill_targets.read().clone() {
            fill_targets.set(Some(cfg));
        }
    });
    let software_buttons_enabled = action_policy.read().software_buttons_enabled;
    let fill_targets_editable = !abort_only_mode
        && (!layout.fill_targets_require_actions_enabled || software_buttons_enabled);
    rsx! {
        section { class: "gs26-station-mission-settings", style: "display:grid;gap:12px;min-width:0;",
            div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 320px), 1fr)); gap:12px; align-items:start; width:100%; max-width:none; box-sizing:border-box;",
                if layout.show_flight_setup {
                    div { style: "{setup_panel_style(&theme)}",
                    h3 { style: "margin:0; color:{theme.text_primary};", "Flight and weather profile" }
                    if let Some(cfg) = flight_setup.read().clone() {
                        div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 280px), 1fr)); gap:12px; align-items:start; min-width:0;",
                            div { style: "display:flex; flex-direction:column; gap:8px; min-width:0;",
                                label { r#for: "gs26-flight-profile", style: "font-size:13px; font-weight:600; color:{theme.text_primary};", "{translate_text(\"Flight profile\")}" }
                                select {
                                    id: "gs26-flight-profile",
                                    style: "{input_style(&theme)} max-width:100%; min-width:0;",
                                    value: "{cfg.selected_profile_id}",
                                    disabled: abort_only_mode || flight_setup_busy(),
                                    onchange: {
                                        move |evt| {
                                            let next_id = evt.value();
                                            let Some(mut next_cfg) = flight_setup.read().clone() else {
                                                return;
                                            };
                                            next_cfg.selected_profile_id = next_id.clone();
                                            flight_setup.set(Some(next_cfg.clone()));
                                            flight_setup_status.set("Saving flight setup…".to_string());
                                            spawn(async move {
                                                match settings_owner.post::<FlightSetupConfig, FlightSetupConfig>(
                                                    "/api/flight_setup",
                                                    &next_cfg,
                                                ).await {
                                                    Ok(saved) => {
                                                        flight_setup.set(Some(saved));
                                                        flight_setup_status.set(format!("Selected profile {next_id}."));
                                                    }
                                                    Err(_) if !settings_owner.current() => (),
                                                    Err(err) => {
                                                        flight_setup_status.set(format!("Flight setup save failed: {err}"));
                                                    }
                                                }
                                            });
                                        }
                                    },
                                    for profile in cfg.profiles.iter() {
                                        option {
                                            value: "{profile.id}",
                                            "{profile.label} (wind {profile.wind_level})"
                                        }
                                    }
                                }
                                button {
                                    class: "gs-btn gs-btn--primary", style: "justify-self:start;",
                                    disabled: *flight_setup_busy.read() || abort_only_mode,
                                    onclick: move |_| {
                                        let is_busy = *flight_setup_busy.read();
                                        if is_busy || abort_only_mode {
                                            return;
                                        }
                                        flight_setup_busy.set(true);
                                        flight_setup_status.set("Applying flight setup…".to_string());
                                        spawn(async move {
                                            let body = EmptyApplyReq {};
                                            match settings_owner.post::<EmptyApplyReq, FlightSetupApplyResponse>(
                                                "/api/flight_setup/apply",
                                                &body,
                                            ).await {
                                                Ok(resp) => {
                                                    flight_setup_status.set(format!(
                                                        "Applied wind {} profile ({} bytes queued).",
                                                        resp.wind_level, resp.payload_bytes
                                                    ));
                                                }
                                                Err(_) if !settings_owner.current() => return,
                                                Err(err) => {
                                                    flight_setup_status.set(format!("Flight setup apply failed: {err}"));
                                                }
                                            }
                                            flight_setup_busy.set(false);
                                        });
                                    },
                                    "{translate_text(\"Apply to flight computer\")}"
                                }
                                if abort_only_mode {
                                    super::super::disabled_reason::DisabledReason {subject:"Apply".to_string(),reason:Some("Actions Disabled is on (header toggle).".to_string()),control:"apply-flight-setup".to_string()}
                                }
                                if !flight_setup_status.read().is_empty() {
                                    div { style: "font-size:12px; color:{theme.text_muted};", "{flight_setup_status.read().clone()}" }
                                }
                            }
                            details { class: "gs26-profile-values gs26-disclosure", style: "min-width:0;",
                                summary { "Profile values" }
                            div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 140px), 1fr)); gap:8px; min-width:0;",
                                if let Some(profile) = selected_profile(&cfg) {
                                    {flight_setup_metric("Profile", profile.label.clone(), &theme)}
                                    {flight_setup_metric("Wind", format!("{}", profile.wind_level), &theme)}
                                    {flight_setup_metric("Q position", format!("{:.3}", profile.kalman.process_position_variance), &theme)}
                                    {flight_setup_metric("Q velocity", format!("{:.3}", profile.kalman.process_velocity_variance), &theme)}
                                    {flight_setup_metric("Accel R", format!("{:.3}", profile.kalman.accel_variance), &theme)}
                                    {flight_setup_metric("Baro R", format!("{:.3}", profile.kalman.baro_altitude_variance), &theme)}
                                    {flight_setup_metric("GPS altitude R", format!("{:.3}", profile.kalman.gps_altitude_variance), &theme)}
                                    {flight_setup_metric("GPS velocity R", format!("{:.3}", profile.kalman.gps_velocity_variance), &theme)}
                                }
                            }
                            }
                        }
                    } else {
                        div { style: "font-size:13px; color:{theme.text_muted};", "{translate_text(\"Loading flight setup…\")}" }
                    }
                }
                }
                if layout.show_fill_targets {
                    div { style: "{setup_panel_style(&theme)}",
                    h3 { style: "margin:0; color:{theme.text_primary};", "{translate_text(\"Fill targets\")}" }
                    if let Some(cfg) = fill_targets.read().clone() {
                        div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 220px), 1fr)); gap:10px;",
                            for (field, title, target) in fill_target_editors(&layout, &cfg) {
                                FillTargetEditor { key: "{field}-{target.target_mass_kg:.2}-{target.target_pressure_psi:.1}", title, field, target, theme: theme.clone(), fill_targets: fill_targets, fill_targets_status: fill_targets_status, enabled: fill_targets_editable }
                            }
                        }
                        super::super::apogee_planner::AppliedPlanNote { theme: theme.clone(), nitrous_mass_kg: f64::from(cfg.nitrous.target_mass_kg), nitrous_psi: f64::from(cfg.nitrous.target_pressure_psi) }
                        button {
                            class: "gs-btn gs-btn--primary", style: "justify-self:start;",
                            disabled: *fill_targets_busy.read() || !fill_targets_editable,
                            onclick: move |_| {
                                if *fill_targets_busy.read() || !fill_targets_editable {
                                    return;
                                }
                                let Some(next_cfg) = fill_targets.read().clone() else {
                                    return;
                                };
                                fill_targets_busy.set(true);
                                fill_targets_status.set("Saving fill targets…".to_string());
                                spawn(async move {
                                    match settings_owner.post::<FillTargetsConfig, FillTargetsConfig>(
                                        "/api/fill_targets",
                                        &next_cfg,
                                        ).await {
                                            Ok(saved) => {
                                                backend_fill_targets.set(Some(saved.clone()));
                                                fill_targets.set(Some(saved));
                                                fill_targets_status.set("Fill targets saved.".to_string());
                                            }
                                        Err(_) if !settings_owner.current() => return,
                                        Err(err) => {
                                            fill_targets_status.set(format!("Fill targets save failed: {err}"));
                                        }
                                    }
                                    fill_targets_busy.set(false);
                                });
                            },
                            "{translate_text(\"Save fill targets\")}"
                        }
                        super::super::disabled_reason::DisabledReason {subject:"Saving".to_string(),reason:(!fill_targets_editable).then(|| if abort_only_mode { "Actions Disabled is on (header toggle).".to_string() } else { translate_text("Enable actions to edit fill targets.") }),control:"save-fill-targets".to_string()}
                        if !fill_targets_status.read().is_empty() {
                            div { style: "font-size:12px; color:{theme.text_muted};", "{fill_targets_status.read().clone()}" }
                        }
                    } else {
                        div { style: "font-size:13px; color:{theme.text_muted};", "{translate_text(\"Loading fill targets…\")}" }
                    }
                }
                }
            }
        }
    }
}

/// Automatic loadcell zeroing (Settings > Ground Station > Loadcells).
#[component]
pub(in crate::telemetry_dashboard) fn LoadcellZeroSettings(abort_only_mode: bool) -> Element {
    let settings_owner = super::super::station_settings_request::use_factory();
    let abort_only_mode = abort_only_mode || !auth::can_view_actions();
    let mut auto_zero = use_signal(|| None::<bool>);
    let mut zero_before_launch = use_signal(|| None::<bool>);
    let mut auto_zero_busy = use_signal(|| false);
    let mut auto_zero_message = use_signal(String::new);
    use_effect(move || {
        if !settings_owner.current() {
            return;
        }
        spawn(async move {
            match settings_owner
                .get::<serde_json::Value>("/api/auto_zero")
                .await
            {
                Ok(value) => {
                    auto_zero.set(value["enabled"].as_bool());
                    // Older stations omit the opt-in field; it is off there.
                    zero_before_launch.set(
                        value["enabled"]
                            .as_bool()
                            .map(|_| value["before_launch"].as_bool().unwrap_or(false)),
                    );
                }
                Err(_) if !settings_owner.current() => (),
                Err(error) => {
                    auto_zero_message.set(format!("Automatic zero settings unavailable: {error}"))
                }
            }
        });
    });
    let reason = super::super::disabled_reason::first_reason(&[
        (
            !auth::can_edit_calibration(),
            "This account cannot change calibration settings.",
        ),
        (abort_only_mode, "Actions Disabled is on (header toggle)."),
    ]);
    rsx! {
            div { class: "gs-card gs26-station-card", "data-loadcell-zero": "",
            h3 { "Loadcell zero" }
            div { class: "gs26-check-row",
            label {
                input { r#type: "checkbox", checked: auto_zero().unwrap_or(false),
                    disabled: auto_zero().is_none() || auto_zero_busy() || abort_only_mode || !auth::can_edit_calibration(),
                    onchange: move |event| {
                        let enabled = event.checked();
                        auto_zero_busy.set(true);
                        spawn(async move {
                            match settings_owner.post::<_, serde_json::Value>("/api/auto_zero", &serde_json::json!({"enabled": enabled})).await {
                                Ok(saved) => {
                                    auto_zero.set(saved["enabled"].as_bool());
                                    zero_before_launch.set(Some(saved["before_launch"].as_bool().unwrap_or(false)));
                                    auto_zero_message.set("Automatic zero setting saved".into());
                                }
                                Err(_) if !settings_owner.current() => return,
                                Err(error) => auto_zero_message.set(format!("Setting not changed: {error}")),
                            }
                            auto_zero_busy.set(false);
                        });
                    }
                }
                " Auto-zero before fill and launch"
            }
            super::super::info_modal::InfoButton {title:"Automatic zero",body:"Fill uses 200 recent samples when stable within ±0.8 kg. Otherwise it captures 200 fresh samples and ignores isolated outliers.\n\nTurning this off preserves the existing tare. Offsets beyond ±0.8 kg require inspection and manual tare."}
            }
            div { class: "gs26-check-row",
            label {
                input { r#type: "checkbox", checked: zero_before_launch().unwrap_or(false),
                    disabled: zero_before_launch().is_none() || auto_zero_busy() || abort_only_mode || !auth::can_edit_calibration(),
                    onchange: move |event| {
                        let before_launch = event.checked();
                        auto_zero_busy.set(true);
                        spawn(async move {
                            match settings_owner.post::<_, serde_json::Value>("/api/auto_zero", &serde_json::json!({"before_launch": before_launch})).await {
                                Ok(saved) => {
                                    auto_zero.set(saved["enabled"].as_bool());
                                    zero_before_launch.set(Some(saved["before_launch"].as_bool().unwrap_or(false)));
                                    auto_zero_message.set("Zero before Launch setting saved".into());
                                }
                                Err(_) if !settings_owner.current() => return,
                                Err(error) => auto_zero_message.set(format!("Setting not changed: {error}")),
                            }
                            auto_zero_busy.set(false);
                        });
                    }
                }
                " Zero loadcell before Launch"
            }
            super::super::info_modal::InfoButton {title:"Zero before Launch",body:"Off by default. When on, pressing Launch first zeroes the 1000 kg loadcell (at least 100 samples, up to 10 seconds, same ±0.8 kg check) and sends the tare to the DAQ. Launch, T-10 and the DAQ launch file start only after that, so the launch file uses the new zero.\n\nCancel, Stop or Abort during the zero cancels the Launch. If the zero fails, Launch is still sent and warns that the previous calibration is in use. When on, it replaces the zero that otherwise runs during the countdown."}
            }
            super::super::disabled_reason::DisabledReason {subject:"Changing".to_string(),reason:reason.clone(),control:"loadcell-zero".to_string()}
            if !auto_zero_message().is_empty() { p { class: "gs26-station-note", "{auto_zero_message}" } }
            }
    }
}

pub(super) fn flight_setup_metric(label: &str, value: String, theme: &ThemeConfig) -> Element {
    rsx! {
        div { style: "padding:10px 12px; border-radius:10px; border:1px solid {theme.border}; background:{theme.panel_background_alt};",
            div { style: "font-size:12px; color:{theme.text_muted}; margin-bottom:4px;", "{translate_text(label)}" }
            div { style: "font-size:14px; color:{theme.text_primary}; font-family:var(--gs-font-mono);", "{value}" }
        }
    }
}

pub(super) fn sanitize_fill_target_input(raw: &str) -> String {
    raw.chars()
        .filter(|ch| ch.is_ascii_digit() || matches!(ch, '-' | '.'))
        .collect()
}

pub(super) fn commit_fill_target_mass(
    title: &str,
    field: &str,
    draft: &str,
    fill_targets: &mut Signal<Option<FillTargetsConfig>>,
    fill_targets_status: &mut Signal<String>,
) -> Result<String, String> {
    let value = draft
        .trim()
        .parse::<f32>()
        .map_err(|_| format!("Enter a valid target mass for {title}."))?;
    let normalized = if value.abs() < 0.01 {
        if value.is_sign_negative() {
            -0.01
        } else {
            0.01
        }
    } else {
        value
    };
    let Some(mut next_cfg) = fill_targets.read().clone() else {
        return Err("Fill targets are not loaded yet.".to_string());
    };
    if let Some(target) = next_cfg.fluid_mut(field) {
        target.target_mass_kg = normalized;
    }
    fill_targets.set(Some(next_cfg));
    fill_targets_status.set("Unsaved fill target changes.".to_string());
    Ok(format!("{normalized:.2}"))
}

pub(super) fn commit_fill_target_pressure(
    title: &str,
    field: &str,
    draft: &str,
    fill_targets: &mut Signal<Option<FillTargetsConfig>>,
    fill_targets_status: &mut Signal<String>,
) -> Result<String, String> {
    let value = draft
        .trim()
        .parse::<f32>()
        .map_err(|_| format!("Enter a valid target pressure for {title}."))?;
    let normalized = value.max(0.0);
    let Some(mut next_cfg) = fill_targets.read().clone() else {
        return Err("Fill targets are not loaded yet.".to_string());
    };
    if let Some(target) = next_cfg.fluid_mut(field) {
        target.target_pressure_psi = normalized;
    }
    fill_targets.set(Some(next_cfg));
    fill_targets_status.set("Unsaved fill target changes.".to_string());
    Ok(format!("{normalized:.1}"))
}

/// `(field, title, targets)` of each fill-target editor: the layout's
/// `fill_target_fluids` (built-in nitrogen and nitrous when it names none)
/// that the station's fill-targets document carries.
pub(super) fn fill_target_editors(
    layout: &ActionsTabLayout,
    cfg: &FillTargetsConfig,
) -> Vec<(String, String, FluidFillTarget)> {
    super::super::vehicle_bindings::fluids_of(&layout.fill_target_fluids)
        .into_iter()
        .filter_map(|(id, label)| cfg.fluid(&id).cloned().map(|target| (id, label, target)))
        .collect()
}

#[component]
pub(super) fn FillTargetEditor(
    title: String,
    field: String,
    target: FluidFillTarget,
    theme: ThemeConfig,
    fill_targets: Signal<Option<FillTargetsConfig>>,
    fill_targets_status: Signal<String>,
    enabled: bool,
) -> Element {
    let mut fill_targets = fill_targets;
    let mut fill_targets_status = fill_targets_status;
    let mut mass_draft = use_signal(|| format!("{:.2}", target.target_mass_kg));
    let mut pressure_draft = use_signal(|| format!("{:.1}", target.target_pressure_psi));
    let committed_mass_value = format!("{:.2}", target.target_mass_kg);
    let committed_pressure_value = format!("{:.1}", target.target_pressure_psi);
    let cursor = if enabled { "text" } else { "not-allowed" };
    let opacity = if enabled { "1.0" } else { "0.6" };
    let (mass_title, mass_field) = (title.clone(), field.clone());
    let (pressure_title, pressure_field) = (title.clone(), field.clone());
    rsx! {
        div { style: "padding:12px; border-radius:12px; border:1px solid {theme.border}; background:{theme.panel_background_alt}; display:flex; flex-direction:column; gap:10px; opacity:{opacity};",
            div { style: "font-size:14px; font-weight:700; color:{theme.text_primary};", "{translate_text(&title)}" }
            div { style: "display:flex; flex-direction:column; gap:6px;",
                label { style: "font-size:12px; color:{theme.text_muted}; font-weight:600;", "{translate_text(\"Target mass (kg)\")}" }
                input {
                    aria_label: "{title} target mass (kg)",
                    r#type: "text",
                    inputmode: "decimal",
                    disabled: !enabled,
                    style: "{input_style(&theme)} cursor:{cursor};",
                    value: "{mass_draft.read().clone()}",
                    oninput: move |evt| {
                        if !enabled {
                            return;
                        }
                        mass_draft.set(sanitize_fill_target_input(&evt.value()));
                    },
                    onblur: move |_| {
                        if !enabled {
                            mass_draft.set(committed_mass_value.clone());
                            return;
                        }
                        let current_draft = mass_draft.read().clone();
                        match commit_fill_target_mass(
                            &mass_title,
                            &mass_field,
                            current_draft.as_str(),
                            &mut fill_targets,
                            &mut fill_targets_status,
                        ) {
                            Ok(next) => mass_draft.set(next),
                            Err(err) => {
                                fill_targets_status.set(err);
                                mass_draft.set(committed_mass_value.clone());
                            }
                        }
                    }
                }
            }
            div { style: "display:flex; flex-direction:column; gap:6px;",
                label { style: "font-size:12px; color:{theme.text_muted}; font-weight:600;", "{translate_text(\"Target pressure (psi)\")}" }
                input {
                    aria_label: "{title} target pressure (psi)",
                    r#type: "text",
                    inputmode: "decimal",
                    disabled: !enabled,
                    style: "{input_style(&theme)} cursor:{cursor};",
                    value: "{pressure_draft.read().clone()}",
                    oninput: move |evt| {
                        if !enabled {
                            return;
                        }
                        pressure_draft.set(sanitize_fill_target_input(&evt.value()));
                    },
                    onblur: move |_| {
                        if !enabled {
                            pressure_draft.set(committed_pressure_value.clone());
                            return;
                        }
                        let current_draft = pressure_draft.read().clone();
                        match commit_fill_target_pressure(
                            &pressure_title,
                            &pressure_field,
                            current_draft.as_str(),
                            &mut fill_targets,
                            &mut fill_targets_status,
                        ) {
                            Ok(next) => pressure_draft.set(next),
                            Err(err) => {
                                fill_targets_status.set(err);
                                pressure_draft.set(committed_pressure_value.clone());
                            }
                        }
                    }
                }
            }
        }
    }
}
