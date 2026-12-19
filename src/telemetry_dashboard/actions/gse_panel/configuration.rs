//! GSE configuration editor.
use super::*;

/// Configuration only: mounting this component never starts a sequence or valve.
#[component]
pub(in crate::telemetry_dashboard) fn GseConfiguration(
    abort_only_mode: bool,
    theme: ThemeConfig,
) -> Element {
    let mut settings = use_signal(|| None::<Settings>);
    let mut config_grant = use_signal(|| None::<config_compatibility::Grant>);
    let mut nitrogen_rows = use_signal(Vec::<NitrogenStepDraft>::new);
    let mut fill_draft = use_signal(FillDraft::default);
    let mut status = use_signal(Status::default);
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut online = use_signal(|| false);
    // Limit fields whose typed text is not a usable value yet: Save waits.
    let limit_errors =
        use_signal(crate::telemetry_dashboard::settings::numeric_draft::NumberFormErrors::new);
    use_future(move || async move {
        loop {
            if config_grant
                .peek()
                .as_ref()
                .is_none_or(|grant| !grant.current())
            {
                // Retire the old schema capability BEFORE obtaining another
                // station/session's actual configuration. Never reuse a draft.
                config_grant.set(None);
                settings.set(None);
                online.set(false);
                message.set(String::new());
                match config_compatibility::Grant::load().await {
                    Ok((cfg, grant)) => {
                        nitrogen_rows.set(nitrogen_drafts(&cfg));
                        fill_draft.set(FillDraft::from(&cfg));
                        settings.set(Some(cfg));
                        config_grant.set(Some(grant));
                    }
                    Err(error) => {
                        message.set(format!("GSE configuration unavailable: {error}"));
                        delay().await;
                        continue;
                    }
                }
            }
            let Some(grant) = config_grant.peek().clone() else {
                delay().await;
                continue;
            };
            match grant.status::<Status>().await {
                Ok(next) if grant.current() => {
                    if !["idle", "passed", "cancelled", "fault"].contains(&next.phase.as_str())
                        && let Some(cfg) = settings.write().as_mut()
                    {
                        cfg.dry_self_test_confirmed = false;
                    }
                    status.set(next);
                    online.set(true);
                }
                _ => online.set(false),
            }
            delay().await;
        }
    });
    let active = !["idle", "passed", "cancelled", "fault"].contains(&status.read().phase.as_str());
    let gate = crate::telemetry_dashboard::mission_phase::settings_gate(
        crate::telemetry_dashboard::mission_phase::MISSION_PHASE
            .read()
            .as_ref(),
    );
    let can_edit = online()
        && config_grant
            .read()
            .as_ref()
            .is_some_and(|grant| grant.current())
        && auth::current_status().station_role.as_deref() != Some("rrls")
        && auth::can_view_actions()
        && !active
        // The Actions unlock matters only outside a quiet ground phase; the
        // station refuses the same, and a save during an active GSE sequence
        // or Cold Flow in any case.
        && gse_config_locked_reason(gate, abort_only_mode).is_none()
        && !busy();
    let lock_reason = if active {
        Some("A GSE sequence is running.".to_string())
    } else if auth::can_view_actions() {
        gse_config_locked_reason(gate, abort_only_mode)
    } else {
        None
    };
    // The header toggle as it is now, for the check after the confirmation.
    let mut actions_disabled_now = use_signal(|| abort_only_mode);
    use_effect(use_reactive!(|abort_only_mode| {
        if *actions_disabled_now.peek() != abort_only_mode {
            actions_disabled_now.set(abort_only_mode);
        }
    }));
    crate::telemetry_dashboard::mission_phase::use_cancel_confirm_on_gate_change("gse_config");
    let cold_flow_supported = config_grant
        .read()
        .as_ref()
        .is_some_and(|grant| grant.cold_flow_supported());
    let turbo_deadband_supported = config_grant
        .read()
        .as_ref()
        .is_some_and(|grant| grant.turbo_deadband_supported());
    let rows = nitrogen_rows.read().clone();
    let step_error = validated_nitrogen_steps(&rows).err();
    let fill = fill_draft.read().clone();
    let launch_window_supported = config_grant
        .read()
        .as_ref()
        .is_some_and(|grant| grant.launch_window_supported());
    let fill_error = validated_fill(&fill)
        .err()
        .or_else(|| validated_launch_window(&fill, launch_window_supported).err());
    let limit_error =
        crate::telemetry_dashboard::settings::numeric_draft::form_problem(&limit_errors.read());
    rsx! {
        section { class: "gs26-station-gse-settings", style: "display:grid;gap:12px;min-width:0;",
            super::super::info_modal::InfoHeading { title: "GSE limits and plumbing", info: "Changes apply to the next operation; permissions and interlocks still apply." }
            // Only for accounts whose command list allows the plumbing drive.
            if super::super::settings_access::can("plumbing_drive") {
                super::super::plumbing_drive::PlumbingDriveSelector { theme: theme.clone() }
            }
                    crate::telemetry_dashboard::RememberedDetails {
                    section_id: "gse.configuration.nitrogen_test_settings",
                    summary_style: "cursor:pointer;color:{theme.text_muted};font-size:13px;",
                    summary: rsx! {"Nitrogen test settings"},
                    if let Some(cfg)=settings.read().clone() {
                        div {style:"display:grid;gap:12px;padding-top:12px;max-width:880px;min-width:0;",
                            if cfg.nitrogen_steps.is_empty() {
                                p {style:"margin:0;font-size:12px;color:{theme.text_muted};", "Legacy profile · saving stores the steps below."}
                            }
                            for (index, row) in rows.iter().enumerate() {
                                fieldset {key:"n2-step-{index}",style:"margin:0;padding:10px;border:1px solid {theme.border};border-radius:10px;min-width:0;",
                                    legend {style:"padding:0 5px;font-size:13px;", "Step {index + 1}"}
                                    div {style:"display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,130px),1fr));gap:10px;align-items:end;",
                                        label {style:"display:grid;gap:5px;min-width:0;", "Pressure (psi)"
                                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "0.1", step: "0.1", value: row.pressure.clone(), disabled:!can_edit, aria_label: "Step {index + 1} pressure in psi", input_style: "box-sizing:border-box;width:100%;min-width:0;min-height:44px;", oninput: move |raw: String| {nitrogen_rows.write()[index].pressure=raw;} }
                                        }
                                        label {style:"display:grid;gap:5px;min-width:0;", "Settle wait (s)"
                                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "1", max: "600", step: "0.1", value: row.settle.clone(), disabled:!can_edit, aria_label: "Step {index + 1} settling seconds", input_style: "box-sizing:border-box;width:100%;min-width:0;min-height:44px;", oninput: move |raw: String| {nitrogen_rows.write()[index].settle=raw;} }
                                        }
                                        label {style:"display:grid;gap:5px;min-width:0;", "Leak-test hold (s)"
                                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "1", max: "600", step: "0.1", value: row.hold.clone(), disabled:!can_edit, aria_label: "Step {index + 1} holding seconds", input_style: "box-sizing:border-box;width:100%;min-width:0;min-height:44px;", oninput: move |raw: String| {nitrogen_rows.write()[index].hold=raw;} }
                                        }
                                    }
                                    div {style:"display:flex;gap:8px;flex-wrap:wrap;margin-top:10px;",
                                        button {r#type:"button",aria_label:"Move step {index + 1} up",disabled:!can_edit||index==0,style:"min-height:44px;min-width:44px;width:auto;padding:6px 12px;",onclick:move |_|nitrogen_rows.write().swap(index,index-1),"↑"}
                                        button {r#type:"button",aria_label:"Move step {index + 1} down",disabled:!can_edit||index+1==rows.len(),style:"min-height:44px;min-width:44px;width:auto;padding:6px 12px;",onclick:move |_|nitrogen_rows.write().swap(index,index+1),"↓"}
                                        button {r#type:"button",disabled:!can_edit,style:"min-height:44px;width:auto;padding:6px 12px;",onclick:move |_|{nitrogen_rows.write().remove(index);},"Remove"}
                                    }
                                }
                            }
                            div {style:"display:flex;gap:10px;flex-wrap:wrap;align-items:center;",
                                button {r#type:"button",disabled:!can_edit||rows.len()>=32,style:"min-height:44px;width:auto;padding:8px 12px;",onclick:move |_|{
                                    let pressure=nitrogen_rows.read().last().and_then(|row|row.pressure.parse::<f32>().ok()).filter(|v|v.is_finite()).unwrap_or(0.0)+50.0;
                                    nitrogen_rows.write().push(NitrogenStepDraft {pressure:pressure.to_string(),settle:"2".into(),hold:"5".into()});
                                },"Add pressure step"}
                                ControlHelp {title:"pressure steps",compact:true,paragraphs:vec!["Targets run in ascending order. Settling starts after nitrogen closes at the target; the hold checks for pressure loss. Each wait is 1–600 seconds; total waits are limited to one hour.".into(),"Saving changes the next test only. It does not run valves. Existing pressure ceilings and interlocks still apply.".into()]}
                            }
                            if let Some(error)=step_error.as_ref() {p {role:"alert",style:"margin:0;font-size:13px;color:{theme.text_primary};", "{error}"}}
                        }
                        div {style:"display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,190px),1fr));gap:12px;padding-top:16px;max-width:880px;",
                            label {style:"display:grid;gap:5px;min-width:0;", "Maximum acceptable empty-tank PT offset (psi, required)" crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {input_style:"box-sizing:border-box;width:100%;min-width:0;min-height:44px;",min:"0",step:"0.1",value:cfg.maximum_zero_offset_psi.map(|v|v.to_string()).unwrap_or_default(),disabled:!can_edit,form:limit_errors,aria_label:"Maximum acceptable empty-tank PT offset (psi, required)",oncommit:move |v:Option<f64>|{if let Some(c)=settings.write().as_mut(){c.maximum_zero_offset_psi=v.map(|v|v as f32);}}}}
                            label {style:"display:grid;gap:5px;min-width:0;", "Hardware pressure ceiling (psi; required for Supercharge)" crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {input_style:"box-sizing:border-box;width:100%;min-width:0;min-height:44px;",min:"0.1",step:"0.1",optional:true,value:cfg.pressure_ceiling_psi.map(|v|v.to_string()).unwrap_or_default(),disabled:!can_edit,form:limit_errors,aria_label:"Hardware pressure ceiling (psi; required for Supercharge)",oncommit:move |v:Option<f64>|{if let Some(c)=settings.write().as_mut(){c.pressure_ceiling_psi=v.map(|v|v as f32);}}}}
                        }
                        label {style:"display:grid;gap:5px;max-width:440px;", "Maximum added nitrogen mass (kg, required for Supercharge)"
                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {min:"0.001",step:"0.01",optional:true,disabled:!can_edit,form:limit_errors,aria_label:"Maximum added nitrogen mass (kg, required for Supercharge)",value:cfg.turbocharge_max_added_mass_kg.map(|v|v.to_string()).unwrap_or_default(),oncommit:move|v:Option<f64>|{if let Some(c)=settings.write().as_mut(){c.turbocharge_max_added_mass_kg=v.map(|v|v as f32);}}}
                            small {"Blank disables Supercharge. This cumulative allowance is separate from liquid-fill tolerance."}
                        }
                        label {style:"display:grid;gap:6px;max-width:440px;min-width:0;", "Supercharge pressure deadband (psi)"
                            select {aria_label:"Supercharge pressure deadband (psi)",style:"box-sizing:border-box;width:100%;min-width:0;min-height:44px;",disabled:!can_edit||!turbo_deadband_supported,value:cfg.turbocharge_pressure_deadband_psi.to_string(),onchange:move |event|{
                                if !can_edit||!turbo_deadband_supported{return;}
                                if let Ok(value)=event.value().parse::<f32>() && [8.0,12.0,16.0].contains(&value)
                                    && let Some(config)=settings.write().as_mut(){config.turbocharge_pressure_deadband_psi=value;}
                            },
                                if ![8.0,12.0,16.0].contains(&cfg.turbocharge_pressure_deadband_psi) {option {value:cfg.turbocharge_pressure_deadband_psi.to_string(),disabled:true,"Current {cfg.turbocharge_pressure_deadband_psi} psi"}}
                                for psi in [8,12,16] {option {value:psi.to_string(),"{psi} psi"}}
                            }
                            small {"Nitrogen stops at the pressure target. A fall within this band does not trigger a top-up. The hardware pressure ceiling is unchanged."}
                            if !turbo_deadband_supported {small {role:"status","Supercharge deadband configuration is unavailable on this ground station; other settings can still be saved."}}
                        }
                        label {style:"display:grid;gap:6px;margin-top:16px;max-width:400px;min-width:0;", "Cold Flow nitrogen target (psi)"
                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {min:"0.001",step:"0.1",optional:true,disabled:!can_edit||!cold_flow_supported,form:limit_errors,aria_label:"Cold Flow nitrogen target (psi)",value:cfg.cold_flow_target_psi.map(|v|v.to_string()).unwrap_or_default(),input_style:"width:100%;min-height:44px;box-sizing:border-box;",oncommit:move|v:Option<f64>|{if let Some(c)=settings.write().as_mut(){c.cold_flow_target_psi=v.map(|v|v as f32);}}}
                            small {"Blank disables Auto Cold Flow. This target is separate from nitrogen tests, fill and Supercharge."}
                            if !cold_flow_supported {small {role:"status","Cold Flow configuration is unavailable on this ground station; other settings can still be saved."}}
                        }
                        fieldset {style:"margin:16px 0 0;padding:12px;border:1px solid {theme.border};border-radius:10px;max-width:880px;min-width:0;box-sizing:border-box;",
                            legend {style:"padding:0 5px;font-size:13px;", "Nitrous fill precision"}
                            div {style:"display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,150px),1fr));gap:10px;",
                                label {style:"display:grid;gap:5px;min-width:0;", "Overfill allowance (kg)"
                                    crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "0", max: "0.1", step: "0.01", value: fill.overfill.clone(), disabled:!can_edit, input_style: "width:100%;min-width:0;min-height:44px;box-sizing:border-box;", oninput: move |raw: String| fill_draft.write().overfill=raw }
                                }
                                label {style:"display:grid;gap:5px;min-width:0;", "Mass tolerance (kg)"
                                    crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "0.001", max: "0.07", step: "0.01", value: fill.tolerance.clone(), disabled:!can_edit, input_style: "width:100%;min-width:0;min-height:44px;box-sizing:border-box;", oninput: move |raw: String| fill_draft.write().tolerance=raw }
                                }
                                label {style:"display:grid;gap:5px;min-width:0;", "Vent settling wait (s)"
                                    crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "1", max: "600", step: "0.1", value: fill.settle.clone(), disabled:!can_edit, input_style: "width:100%;min-width:0;min-height:44px;box-sizing:border-box;", oninput: move |raw: String| fill_draft.write().settle=raw }
                                }
                            }
                            if launch_window_supported {
                                div {style:"display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,150px),1fr));gap:10px;margin-top:10px;",
                                    label {style:"display:grid;gap:5px;min-width:0;", "Launch mass minimum (kg)"
                                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "0", step: "0.1", value: fill.launch_min.clone(), disabled:!can_edit, input_style: "width:100%;min-width:0;min-height:44px;box-sizing:border-box;", oninput: move |raw: String| fill_draft.write().launch_min=raw }
                                    }
                                    label {style:"display:grid;gap:5px;min-width:0;", "Launch mass maximum (kg)"
                                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "0", step: "0.1", value: fill.launch_max.clone(), disabled:!can_edit, input_style: "width:100%;min-width:0;min-height:44px;box-sizing:border-box;", oninput: move |raw: String| fill_draft.write().launch_max=raw }
                                    }
                                }
                                small {"Launch, plumbing retraction and the first Supercharge need a nitrous mass inside this window, limits included. The fill target is still the automatic cutoff and hold level."}
                            }
                            ControlHelp {title:"fill precision",compact:true,paragraphs:vec!["The overfill allowance is limited to 0.1 kg. Mass tolerance accounts for load-cell noise and is limited to ±0.07 kg. The settling wait lets the mass stabilize between vent adjustments.".into(),"These limits control the automated sequence; they are not a guarantee of sensor accuracy. Existing pressure and connection interlocks remain active.".into()]}
                            if let Some(error)=fill_error.as_ref() {p {role:"alert",style:"margin:0;font-size:13px;color:{theme.text_primary};", "{error}"}}
                        }
                        button {style:"margin-top:12px;padding:10px 14px;min-height:44px;width:auto;max-width:100%;",disabled:!can_edit||step_error.is_some()||fill_error.is_some()||limit_error.is_some(),onclick:move |_|{
                            if !limit_errors.peek().is_empty() {return;}
                            let Some(mut cfg)=settings.read().clone() else{return;};
                            if let Err(error)=install_nitrogen_drafts(&mut cfg,&nitrogen_rows.read()) {message.set(error);return;}
                            let (overfill,tolerance,settle)=match validated_fill(&fill_draft.read()) {Ok(next)=>next,Err(error)=>{message.set(error);return;}};
                            cfg.fill_overfill_kg=overfill;cfg.fill_tolerance_kg=tolerance;cfg.fill_settle_ms=settle;
                            match validated_launch_window(&fill_draft.read(),launch_window_supported) {
                                Ok(Some((min,max)))=>{cfg.launch_mass_min_kg=Some(min);cfg.launch_mass_max_kg=Some(max);}
                                Ok(None)=>{}
                                Err(error)=>{message.set(error);return;}
                            }
                            let Some(grant)=config_grant.peek().clone().filter(|grant|grant.current()) else {message.set("Ground station configuration changed; reload it before saving.".into());return;};
                            let (from,to)=match settings.peek().as_ref() {Some(saved)=>crate::telemetry_dashboard::setting_confirm::json_diff(saved,&cfg),None=>("unknown".to_string(),"the values entered".to_string())};
                            busy.set(true);
                            spawn(async move {
                                let Some(asked)=crate::telemetry_dashboard::setting_confirm::ask("gse_config",from,to).await else {busy.set(false);return;};
                                if !grant.current(){busy.set(false);return;}
                                // The phase or the unlock may have changed while the dialog was open.
                                let actions_disabled=*actions_disabled_now.peek();
                                let gate=crate::telemetry_dashboard::mission_phase::settings_gate(crate::telemetry_dashboard::mission_phase::MISSION_PHASE.peek().as_ref());
                                if let Some(reason)=gse_config_locked_reason(gate,actions_disabled) {message.set(format!("GSE configuration not saved: {reason}"));busy.set(false);return;}
                                let result=grant.save_with(&cfg,!actions_disabled).await;
                                if !grant.current(){return;}
                                match result {Ok((next,next_grant))=>{asked.record();nitrogen_rows.set(nitrogen_drafts(&next));fill_draft.set(FillDraft::from(&next));settings.set(Some(next));config_grant.set(Some(next_grant));message.set("GSE configuration saved".into());},Err(err)=>message.set(err)}
                                busy.set(false);
                            });
                        },"Save GSE configuration"}
                        super::super::disabled_reason::DisabledReason {subject:"Saving".to_string(),reason:lock_reason.clone(),control:"save-gse-configuration".to_string()}
                        if let Some(error)=limit_error.as_ref() {p {role:"alert","data-gse-limit-error":"",style:"margin:0;font-size:13px;color:{theme.text_primary};", "Save unavailable: {error}"}}
                    }
                }
            if !message.read().is_empty() { p { role: "status", "{message}" } }
        }
    }
}

/// Why saving the GSE configuration needs the Actions unlock now, or None:
/// with Actions Disabled on, only a quiet ground phase admits a save. The
/// reason names the phase (running sequence, aborted, Launch or flight, or
/// not known yet).
pub(in crate::telemetry_dashboard) fn gse_config_locked_reason(
    gate: crate::telemetry_dashboard::mission_phase::SettingsGate,
    actions_disabled: bool,
) -> Option<String> {
    if !actions_disabled {
        return None;
    }
    gate.needs_unlock_reason()
        .map(|why| format!("{why}: unlock Actions (header toggle) to save."))
}
