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
    layout.show_fill_targets = true;
    let mut fill_targets = use_signal(|| None::<FillTargetsConfig>);
    let mut fill_targets_status = use_signal(String::new);
    let mut fill_targets_busy = use_signal(|| false);
    // Target fields whose typed text is not a usable value yet.
    let fill_target_errors =
        use_signal(crate::telemetry_dashboard::settings::numeric_draft::NumberFormErrors::new);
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
    let gate = crate::telemetry_dashboard::mission_phase::settings_gate(
        crate::telemetry_dashboard::mission_phase::MISSION_PHASE
            .read()
            .as_ref(),
    );
    let require_station_actions = layout.fill_targets_require_actions_enabled;
    let fill_targets_editable = fill_targets_editable(
        auth::can_view_actions(),
        gate == crate::telemetry_dashboard::mission_phase::SettingsGate::Quiet,
        abort_only_mode,
        !require_station_actions || software_buttons_enabled,
    );
    let locked_reason = fill_targets_locked_reason(
        auth::can_view_actions(),
        gate,
        abort_only_mode,
        !require_station_actions || software_buttons_enabled,
    );
    // The header toggle as it is now, for the check after the confirmation.
    let mut actions_disabled_now = use_signal(|| abort_only_mode);
    use_effect(use_reactive!(|abort_only_mode| {
        if *actions_disabled_now.peek() != abort_only_mode {
            actions_disabled_now.set(abort_only_mode);
        }
    }));
    // A confirmation opened in a quiet phase closes when a sequence starts or
    // the link drops; the gate is checked again after it in any case.
    crate::telemetry_dashboard::mission_phase::use_cancel_confirm_on_gate_change("fill_targets");
    rsx! {
        section { class: "gs26-station-mission-settings", style: "display:grid;gap:12px;min-width:0;",
            div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 320px), 1fr)); gap:12px; align-items:start; width:100%; max-width:none; box-sizing:border-box;",
                if layout.show_fill_targets {
                    div { style: "{setup_panel_style(&theme)}",
                    h3 { style: "margin:0; color:{theme.text_primary};", "{translate_text(\"Fill targets\")}" }
                    if let Some(cfg) = fill_targets.read().clone() {
                        div { style: "display:grid; grid-template-columns:repeat(auto-fit, minmax(min(100%, 220px), 1fr)); gap:10px;",
                            for (field_key, (field, title, target)) in crate::telemetry_dashboard::list_keys::keyed(fill_target_editors(&layout, &cfg), |(field, _, _)| field.to_string()) {
                                // Keyed by fluid only: a value arriving from the station must not
                                // remount (and wipe) a field being typed in.
                                FillTargetEditor { key: "{field_key}", title, field, target, theme: theme.clone(), fill_targets: fill_targets, fill_targets_status: fill_targets_status, errors: fill_target_errors, enabled: fill_targets_editable }
                            }
                        }
                        super::super::apogee_planner::AppliedPlanNote { theme: theme.clone(), nitrous_mass_kg: f64::from(cfg.nitrous.target_mass_kg), nitrous_psi: f64::from(cfg.nitrous.target_pressure_psi) }
                        button {
                            class: "gs-btn gs-btn--primary", style: "justify-self:start;",
                            disabled: *fill_targets_busy.read() || !fill_targets_editable || !fill_target_errors.read().is_empty(),
                            onclick: move |_| {
                                if *fill_targets_busy.read() || !fill_targets_editable || !fill_target_errors.peek().is_empty() {
                                    return;
                                }
                                let Some(next_cfg) = fill_targets.read().clone() else {
                                    return;
                                };
                                let (from, to) = match backend_fill_targets.peek().as_ref() { Some(saved) => crate::telemetry_dashboard::setting_confirm::json_diff(saved, &next_cfg), None => ("unknown".to_string(), "the values entered".to_string()) };
                                fill_targets_busy.set(true);
                                spawn(async move {
                                    let Some(confirmed) = crate::telemetry_dashboard::setting_confirm::ask("fill_targets", from, to).await else {
                                        fill_targets_busy.set(false);
                                        return;
                                    };
                                    // The phase or the unlock may have changed while the dialog was open.
                                    let gate = crate::telemetry_dashboard::mission_phase::settings_gate(crate::telemetry_dashboard::mission_phase::MISSION_PHASE.peek().as_ref());
                                    let actions_disabled = *actions_disabled_now.peek();
                                    let station_actions_enabled = !require_station_actions || action_policy.peek().software_buttons_enabled;
                                    if let Some(reason) = fill_targets_locked_reason(auth::can_view_actions(), gate, actions_disabled, station_actions_enabled) {
                                        fill_targets_status.set(format!("Fill targets not saved: {reason}"));
                                        fill_targets_busy.set(false);
                                        return;
                                    }
                                    let body = fill_targets_body(&next_cfg, !actions_disabled && station_actions_enabled);
                                    fill_targets_status.set("Saving fill targets…".to_string());
                                    match settings_owner.post::<serde_json::Value, FillTargetsConfig>(
                                        "/api/fill_targets",
                                        &body,
                                        ).await {
                                            Ok(saved) => {
                                                confirmed.record();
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
                        super::super::disabled_reason::DisabledReason {subject:"Saving".to_string(),reason:locked_reason.clone().or_else(|| crate::telemetry_dashboard::settings::numeric_draft::form_problem(&fill_target_errors.read())),control:"save-fill-targets".to_string()}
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

/// Saving fill targets needs command permission. While no sequence runs it
/// needs nothing else; while one runs (or the phase is unknown) it also needs
/// the Actions unlock: Actions Disabled off and, when the layout asks for it,
/// the station's software buttons enabled. The station keeps its refusals
/// and a save never sends a board command.
pub(in crate::telemetry_dashboard) fn fill_targets_editable(
    command_permission: bool,
    no_sequence_running: bool,
    actions_disabled: bool,
    station_actions_enabled: bool,
) -> bool {
    command_permission && (no_sequence_running || (!actions_disabled && station_actions_enabled))
}

/// Why saving fill targets is unavailable, or None. Outside a quiet ground
/// phase the reason names the phase (a running sequence, an aborted vehicle,
/// Launch or flight, or a phase not known yet) and the missing unlock.
pub(in crate::telemetry_dashboard) fn fill_targets_locked_reason(
    command_permission: bool,
    gate: crate::telemetry_dashboard::mission_phase::SettingsGate,
    actions_disabled: bool,
    station_actions_enabled: bool,
) -> Option<String> {
    if !command_permission {
        return Some("Saving fill targets needs command permission.".to_string());
    }
    let why = gate.needs_unlock_reason()?;
    if actions_disabled {
        Some(format!("{why}: unlock Actions (header toggle) to save."))
    } else if !station_actions_enabled {
        Some(format!("{why}: enable actions to edit fill targets."))
    } else {
        None
    }
}

/// The save body: the targets, plus `actions_unlocked: true` only while the
/// Actions unlock is on. Without it the station refuses a target change
/// outside a quiet ground phase.
pub(in crate::telemetry_dashboard) fn fill_targets_body(
    cfg: &FillTargetsConfig,
    actions_unlocked: bool,
) -> serde_json::Value {
    let mut body = serde_json::to_value(cfg).unwrap_or_default();
    if actions_unlocked && let Some(object) = body.as_object_mut() {
        object.insert("actions_unlocked".into(), serde_json::Value::Bool(true));
    }
    body
}

/// Automatic loadcell zeroing (Settings > Ground Station > Loadcells).
#[component]
pub(in crate::telemetry_dashboard) fn LoadcellZeroSettings() -> Element {
    let settings_owner = super::super::station_settings_request::use_factory();
    // A setting: the station's permissions (command and calibration edit)
    // gate it, never Actions Disabled. The station refuses a change during
    // fill or launch and that reason is shown.
    let no_command_permission = !auth::can_view_actions();
    let mut auto_zero = use_signal(|| None::<bool>);
    let mut zero_before_launch = use_signal(|| None::<bool>);
    let mut auto_zero_busy = use_signal(|| false);
    let mut redraw = use_signal(|| 0u64);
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
        (
            no_command_permission,
            "Changing automatic zero needs command permission.",
        ),
    ]);
    rsx! {
            div { class: "gs-card gs26-station-card", "data-loadcell-zero": "",
            h3 { "Loadcell zero" }
            div { class: "gs26-check-row",
            // Keyed by `redraw` so a cancelled change shows the saved state.
            for (redraw_key, _) in crate::telemetry_dashboard::list_keys::keyed([redraw()], |r| format!("auto-zero-{r}")) { label { key: "{redraw_key}",
                input { r#type: "checkbox", checked: auto_zero().unwrap_or(false),
                    disabled: auto_zero().is_none() || auto_zero_busy() || no_command_permission || !auth::can_edit_calibration(),
                    onchange: move |event| {
                        let enabled = event.checked();
                        auto_zero_busy.set(true);
                        spawn(async move {
                            let Some(confirmed) = crate::telemetry_dashboard::setting_confirm::ask("auto_zero", on_off(!enabled, "Auto-zero before fill and launch"), on_off(enabled, "Auto-zero before fill and launch")).await else {
                                // Cancelled: redraw the box on the saved state.
                                *redraw.write() += 1;
                                auto_zero_busy.set(false);
                                return;
                            };
                            match settings_owner.post::<_, serde_json::Value>("/api/auto_zero", &serde_json::json!({"enabled": enabled})).await {
                                Ok(saved) => {
                                    confirmed.record();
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
            } }
            super::super::info_modal::InfoButton {title:"Automatic zero",body:"Fill uses 200 recent samples when stable within ±0.8 kg. Otherwise it captures 200 fresh samples and ignores isolated outliers.\n\nTurning this off preserves the existing tare. Offsets beyond ±0.8 kg require inspection and manual tare."}
            }
            div { class: "gs26-check-row",
            // Keyed by `redraw` so a cancelled change shows the saved state.
            for (redraw_key, _) in crate::telemetry_dashboard::list_keys::keyed([redraw()], |r| format!("zero-before-launch-{r}")) { label { key: "{redraw_key}",
                input { r#type: "checkbox", checked: zero_before_launch().unwrap_or(false),
                    disabled: zero_before_launch().is_none() || auto_zero_busy() || no_command_permission || !auth::can_edit_calibration(),
                    onchange: move |event| {
                        let before_launch = event.checked();
                        auto_zero_busy.set(true);
                        spawn(async move {
                            let Some(confirmed) = crate::telemetry_dashboard::setting_confirm::ask("auto_zero", on_off(!before_launch, "Zero loadcell before Launch"), on_off(before_launch, "Zero loadcell before Launch")).await else {
                                *redraw.write() += 1;
                                auto_zero_busy.set(false);
                                return;
                            };
                            match settings_owner.post::<_, serde_json::Value>("/api/auto_zero", &serde_json::json!({"before_launch": before_launch})).await {
                                Ok(saved) => {
                                    confirmed.record();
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
            } }
            super::super::info_modal::InfoButton {title:"Zero before Launch",body:"Off by default. When on, pressing Launch first zeroes the 1000 kg loadcell (at least 100 samples, up to 10 seconds, same ±0.8 kg check) and sends the tare to the DAQ. Launch, T-10 and the DAQ launch file start only after that, so the launch file uses the new zero.\n\nCancel, Stop or Abort during the zero cancels the Launch. If the zero fails, Launch is still sent and warns that the previous calibration is in use. When on, it replaces the zero that otherwise runs during the countdown."}
            }
            super::super::disabled_reason::DisabledReason {subject:"Changing".to_string(),reason:reason.clone(),control:"loadcell-zero".to_string()}
            if !auto_zero_message().is_empty() { p { class: "gs26-station-note", "{auto_zero_message}" } }
            }
    }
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
    errors: Signal<crate::telemetry_dashboard::settings::numeric_draft::NumberFormErrors>,
    enabled: bool,
) -> Element {
    let mut fill_targets = fill_targets;
    let mut fill_targets_status = fill_targets_status;
    let committed_mass_value = format!("{:.2}", target.target_mass_kg);
    let committed_pressure_value = format!("{:.1}", target.target_pressure_psi);
    let input_css = format!(
        "{} cursor:{};",
        input_style(&theme),
        if enabled { "text" } else { "not-allowed" }
    );
    let opacity = if enabled { "1.0" } else { "0.6" };
    let (mass_title, mass_field) = (title.clone(), field.clone());
    let (pressure_title, pressure_field) = (title.clone(), field.clone());
    rsx! {
        div { style: "padding:12px; border-radius:12px; border:1px solid {theme.border}; background:{theme.panel_background_alt}; display:flex; flex-direction:column; gap:10px; opacity:{opacity};",
            div { style: "font-size:14px; font-weight:700; color:{theme.text_primary};", "{translate_text(&title)}" }
            div { style: "display:flex; flex-direction:column; gap:6px;",
                label { style: "font-size:12px; color:{theme.text_muted}; font-weight:600;", "{translate_text(\"Target mass (kg)\")}" }
                // Typed freely; applied to the draft targets on blur or Enter.
                crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                    aria_label: format!("{title} target mass (kg)"),
                    value: committed_mass_value,
                    disabled: !enabled,
                    input_style: input_css.clone(),
                    form: errors,
                    oncommit: move |value: Option<f64>| {
                        let Some(value) = value else { return };
                        if let Err(err) = commit_fill_target_mass(&mass_title, &mass_field, &value.to_string(), &mut fill_targets, &mut fill_targets_status) {
                            fill_targets_status.set(err);
                        }
                    },
                }
            }
            div { style: "display:flex; flex-direction:column; gap:6px;",
                label { style: "font-size:12px; color:{theme.text_muted}; font-weight:600;", "{translate_text(\"Target pressure (psi)\")}" }
                crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                    aria_label: format!("{title} target pressure (psi)"),
                    value: committed_pressure_value,
                    disabled: !enabled,
                    min: "0".to_string(),
                    input_style: input_css,
                    form: errors,
                    oncommit: move |value: Option<f64>| {
                        let Some(value) = value else { return };
                        if let Err(err) = commit_fill_target_pressure(&pressure_title, &pressure_field, &value.to_string(), &mut fill_targets, &mut fill_targets_status) {
                            fill_targets_status.set(err);
                        }
                    },
                }
            }
        }
    }
}

/// "<setting>: on/off", as the confirmation shows a checkbox.
fn on_off(on: bool, setting: &str) -> String {
    format!("{setting}: {}", if on { "on" } else { "off" })
}

#[cfg(test)]
mod fill_target_gate_tests {
    use super::fill_targets_editable;

    #[test]
    fn with_no_sequence_running_saving_needs_only_command_permission() {
        // Actions Disabled on and the station's software buttons off.
        assert!(fill_targets_editable(true, true, true, false));
        assert!(!fill_targets_editable(false, true, false, true));
    }

    #[test]
    fn while_a_sequence_runs_saving_keeps_the_actions_unlock() {
        assert!(!fill_targets_editable(true, false, true, true));
        assert!(!fill_targets_editable(true, false, false, false));
        assert!(fill_targets_editable(true, false, false, true));
        assert!(!fill_targets_editable(false, false, false, true));
    }

    #[test]
    fn each_locked_phase_has_its_own_reason() {
        use super::fill_targets_locked_reason as reason;
        use crate::telemetry_dashboard::mission_phase::SettingsGate as G;
        assert_eq!(reason(true, G::Quiet, true, false), None);
        assert_eq!(
            reason(true, G::Running, true, true).as_deref(),
            Some("A sequence is running: unlock Actions (header toggle) to save.")
        );
        assert_eq!(
            reason(true, G::Running, false, false).as_deref(),
            Some("A sequence is running: enable actions to edit fill targets.")
        );
        assert_eq!(reason(true, G::Running, false, true), None);
        for gate in [G::Aborted, G::Unknown, G::Flight] {
            let text = reason(true, gate, true, true).unwrap();
            assert!(!text.contains("sequence is running"), "{gate:?}: {text}");
        }
        assert!(
            reason(true, G::Aborted, true, true)
                .unwrap()
                .starts_with("The vehicle is aborted")
        );
        assert!(
            reason(true, G::Unknown, true, true)
                .unwrap()
                .starts_with("The station's phase is not known yet")
        );
        assert_eq!(
            reason(false, G::Quiet, false, true).as_deref(),
            Some("Saving fill targets needs command permission.")
        );
    }

    #[test]
    fn the_body_says_actions_unlocked_only_while_unlocked() {
        let cfg: crate::telemetry_dashboard::FillTargetsConfig =
            serde_json::from_value(serde_json::json!({
                "version": 1,
                "nitrogen": {"target_mass_kg": 0.5, "target_pressure_psi": 500.0},
                "nitrous": {"target_mass_kg": 8.0, "target_pressure_psi": 750.0}
            }))
            .unwrap();
        assert!(
            super::fill_targets_body(&cfg, false)
                .get("actions_unlocked")
                .is_none()
        );
        assert_eq!(
            super::fill_targets_body(&cfg, true)["actions_unlocked"],
            serde_json::Value::Bool(true)
        );
    }
}
