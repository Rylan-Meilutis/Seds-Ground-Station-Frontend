//! Apogee planner (GroundStation26 `docs/apogee-planner.md`): a target apogee
//! and the day's weather become the nitrous fill mass target and the
//! supercharge (Turbocharge) pressure target. Administrators edit the planner
//! settings; anyone who may send commands can compute a plan and, after an
//! explicit confirmation, set it as the fill targets ("Set as fill targets",
//! the same gate as editing them by hand: command permission and Actions
//! enabled). The station refuses in Test fire and Testing modes, once the fill
//! has started, above the regulator that caps the tank pressure (N2 when
//! supercharged, N2O when not: the station's rule) and outside the Launch
//! mass window; the reason it gives is shown as is. It only sets the two nitrous targets, it
//! never starts a fill or actuates anything. Everything shown (weather,
//! fires, vehicle, recovery, OpenRocket check, band, landing zone) is the
//! station's.
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

mod types;
pub(crate) use types::*;
mod labels;
pub(crate) use labels::*;

pub(crate) const PATH: &str = "/api/apogee_planner";
pub(crate) const SETTINGS_PATH: &str = "/api/apogee_planner/settings";
pub(crate) const COMPUTE_PATH: &str = "/api/apogee_planner/compute";
pub(crate) const APPLY_PATH: &str = "/api/apogee_planner/apply";
pub(crate) const FETCH_PATH: &str = "/api/apogee_planner/weather/fetch";
/// Writes the plan's weather into the firmware simulation's plant conditions (admin; simulated-firmware stations).
pub(crate) const REHEARSE_PATH: &str = "/api/apogee_planner/sim_environment/apply";
pub(crate) const ORK_PATH: &str = "/api/apogee_planner/ork";
pub(crate) const CALIBRATE_PATH: &str = "/api/apogee_planner/calibrate_flight";
/// IREC/SA Cup minimum rail exit speed.
pub(crate) const MIN_RAIL_EXIT_MPS: f64 = 30.5;
pub(crate) const M_PER_FT: f64 = 0.3048;

// ------------------------------------------------------------ views

#[component]
pub(in crate::telemetry_dashboard) fn ApogeePlannerSettings(
    theme: super::layout::ThemeConfig,
    /// Whether the fill targets may be edited by hand now (Actions enabled
    /// when the layout requires it); "Set as fill targets" follows it.
    #[props(default = true)]
    fill_targets_editable: bool,
    /// The Actions unlock is on (Actions Disabled off and the station's
    /// software buttons when the layout asks): checked again on confirm.
    #[props(default = true)]
    actions_unlocked: bool,
) -> Element {
    rsx! {
        ApogeePlannerView { theme, admin: crate::auth::is_admin(), can_send: crate::auth::can_view_actions(), fill_targets_editable, actions_unlocked, initial: None }
    }
}

type NumberSetter = fn(&mut Settings, Option<f64>);
/// One planner number field: key, label, unit, value, setter, optional.
type NumberFieldSpec = (
    &'static str,
    &'static str,
    &'static str,
    String,
    NumberSetter,
    bool,
);

#[component]
pub(super) fn ApogeePlannerView(
    theme: super::layout::ThemeConfig,
    admin: bool,
    can_send: bool,
    #[props(default = true)] fill_targets_editable: bool,
    #[props(default = true)] actions_unlocked: bool,
    initial: Option<Status>,
) -> Element {
    let factory = super::station_settings_request::use_factory();
    let seeded = initial.is_some();
    let mut status = use_signal(move || initial.clone().map(Ok::<Status, String>));
    let mut draft = use_signal(|| None::<Settings>);
    let mut draft_rev = use_signal(|| 0u64);
    let mut invalid = use_signal(Vec::<String>::new);
    let mut target_text = use_signal(String::new);
    // What is typed in each number field, so a half-typed or refused value is
    // kept as typed until the draft is saved or discarded.
    let mut field_text = use_signal(std::collections::HashMap::<&'static str, String>::new);
    let mut revision = use_signal(|| 0u64);
    let mut busy = use_signal(|| false);
    let mut result = use_signal(|| None::<(bool, String)>);
    let mut confirming = use_signal(|| None::<Plan>);
    // The confirmation closes when the quiet-phase gate changes (a sequence
    // starts, the link drops), like the fill-target and setting dialogs.
    super::mission_phase::use_on_gate_change(move || {
        if confirming.peek().is_some() {
            confirming.set(None);
        }
    });
    // The unlock as it is now, for the check on confirm.
    let mut unlocked_now = use_signal(|| actions_unlocked);
    use_effect(use_reactive!(|actions_unlocked| {
        if *unlocked_now.peek() != actions_unlocked {
            unlocked_now.set(actions_unlocked);
        }
    }));
    let mut actual_text = use_signal(String::new);
    use_future(move || async move {
        if seeded {
            return;
        }
        loop {
            let current = *revision.peek();
            let fetched = factory.get::<Status>(PATH).await;
            status.set(Some(fetched));
            // Read on open, after every action and every 10 s (the apply gate follows the flight state).
            for _ in 0..40 {
                #[cfg(target_arch = "wasm32")]
                gloo_timers::future::TimeoutFuture::new(250).await;
                #[cfg(not(target_arch = "wasm32"))]
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                if *revision.peek() != current {
                    break;
                }
            }
        }
    });
    // Seed the editable copy from the station until the operator changes something.
    let loaded = status
        .read()
        .as_ref()
        .and_then(|s| s.as_ref().ok())
        .cloned();
    if let Some(s) = loaded.as_ref() {
        if draft.peek().is_none() {
            draft.set(Some(s.settings.clone()));
            if !field_text.peek().is_empty() {
                field_text.set(std::collections::HashMap::new());
            }
            target_text.set(format!(
                "{:.0}",
                to_unit(s.settings.target_apogee_m, &s.settings.display_unit)
            ));
        }
    }
    let Some(s) = loaded else {
        return rsx! {
            section { class: "gs26-apogee-planner", style: "display:grid;gap:10px;min-width:0;",
                h3 { style: "margin:0;", "Apogee planner" }
                match status() {
                    Some(Err(e)) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", "Cannot read the apogee planner: {super::igt::refusal(&e)}" } },
                    _ => rsx! { p { role: "status", "Reading the apogee planner…" } },
                }
            }
        };
    };
    let d = draft().unwrap_or_else(|| s.settings.clone());
    let unit = d.display_unit.clone();
    let ushort = if is_feet(&unit) { "ft" } else { "m" };
    let vehicle_kind = if s.vehicle.source == "ork" {
        "OpenRocket import"
    } else {
        "default assumptions"
    };
    let dirty = d != s.settings;
    let editable = admin && !busy();
    let plan = s.last_plan.clone();
    let apply_reason = apply_disabled_reason(
        &s,
        plan.as_ref(),
        can_send,
        fill_targets_editable,
        super::mission_phase::settings_gate(super::mission_phase::MISSION_PHASE.read().as_ref()),
    );
    let parsed_target = parse_altitude(&target_text.read(), &unit);

    // One action at a time; every reply refreshes the view.
    let mut run = move |label: &'static str,
                        work: std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Option<Status>, String>>>,
    >| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        result.set(None);
        spawn(async move {
            let reply = work.await;
            busy.set(false);
            confirming.set(None);
            match reply {
                Ok(next) => {
                    if let Some(next) = next {
                        status.set(Some(Ok(next)));
                    }
                    result.set(Some((true, label.to_string())));
                }
                Err(e) => result.set(Some((
                    false,
                    format!("{label} failed: {}", super::igt::refusal(&e)),
                ))),
            }
            revision += 1;
        });
    };

    let save = move |_| {
        let Some(mut next) = draft.peek().clone() else {
            return;
        };
        match parse_altitude(&target_text.peek(), &next.display_unit) {
            Ok(m) => next.target_apogee_m = m,
            Err(e) => {
                result.set(Some((false, e)));
                return;
            }
        }
        if !invalid.peek().is_empty() {
            result.set(Some((
                false,
                format!("Fix the fields first: {}.", invalid.peek().join(", ")),
            )));
            return;
        }
        let saved = status
            .peek()
            .as_ref()
            .and_then(|s| s.as_ref().ok())
            .map(|s| s.settings.clone());
        let (from, to) = match &saved {
            Some(saved) => super::setting_confirm::json_diff(saved, &next),
            None => ("unknown".into(), "the values entered".into()),
        };
        let owner = factory.capture();
        spawn(async move {
            let Some(asked) =
                super::setting_confirm::ask("apogee_planner_settings", from, to).await
            else {
                return;
            };
            let work = super::station_settings_request::put_captured::<_, Status>(
                SETTINGS_PATH,
                &next,
                owner,
            );
            draft.set(None);
            run(
                "Planner settings saved",
                Box::pin(async move {
                    let saved = work.await?;
                    asked.record();
                    Ok(Some(saved))
                }),
            );
        });
    };
    let compute = move |_| {
        let owner = factory.capture();
        let work = super::station_settings_request::post_captured::<_, Plan>(
            COMPUTE_PATH,
            &serde_json::json!({}),
            owner,
        );
        run(
            "Plan computed",
            Box::pin(async move {
                let plan = work.await?;
                let mut next = status
                    .peek()
                    .as_ref()
                    .and_then(|s| s.as_ref().ok())
                    .cloned()
                    .unwrap_or_default();
                next.last_plan = Some(plan);
                Ok(Some(next))
            }),
        );
    };
    let fetch = move |_| {
        let owner = factory.capture();
        let work = super::station_settings_request::post_captured::<_, Weather>(
            FETCH_PATH,
            &serde_json::json!({}),
            owner,
        );
        run(
            "Forecast fetched",
            Box::pin(async move {
                let weather = work.await?;
                let mut next = status
                    .peek()
                    .as_ref()
                    .and_then(|s| s.as_ref().ok())
                    .cloned()
                    .unwrap_or_default();
                next.weather_cache = Some(weather);
                Ok(Some(next))
            }),
        );
    };
    let rehearse = move |_| {
        let owner = factory.capture();
        let work = super::station_settings_request::post_captured::<_, serde_json::Value>(
            REHEARSE_PATH,
            &serde_json::json!({}),
            owner,
        );
        run(
            "Plan weather sent to the firmware simulation",
            Box::pin(async move { work.await.map(|_| None) }),
        );
    };
    let mut apply = move |plan: Plan| {
        let owner = factory.capture();
        let work = super::station_settings_request::post_captured_no_redirect::<_, Applied>(
            APPLY_PATH,
            &ApplyRequest {
                plan_id: plan.id.clone(),
            },
            owner,
        );
        // "Set as fill targets" asks in its own dialog (`confirming`) and
        // stays behind Actions; the confirmed change is logged like a setting.
        let (from, to) = (
            "the saved fill targets".to_string(),
            format!("plan {}", plan.id),
        );
        let asked = super::setting_confirm::confirmed_elsewhere("fill_targets", from, to);
        run(
            "Plan applied to the fill targets",
            Box::pin(async move {
                let applied = work.await?;
                asked.record();
                let mut next = status
                    .peek()
                    .as_ref()
                    .and_then(|s| s.as_ref().ok())
                    .cloned()
                    .unwrap_or_default();
                next.applied = Some(applied);
                Ok(Some(next))
            }),
        );
    };
    let mut show_zone = move |id: String| {
        let work =
            factory.get::<super::flight_plans::PlanDoc>(&super::flight_plans::plan_path(&id));
        run(
            "Trajectory and landing zone shown on the Map tab",
            Box::pin(async move {
                let doc = work.await?;
                super::flight_plans_view::show_on_map(&doc)?;
                Ok(None)
            }),
        );
    };
    let calibrate = move |_| {
        let actual = match parse_optional(&actual_text.peek()) {
            Ok(v) => v.map(|v| {
                if is_feet(&unit_for_calibration(&status)) {
                    v * M_PER_FT
                } else {
                    v
                }
            }),
            Err(()) => {
                result.set(Some((
                    false,
                    "Actual apogee must be a number or empty.".into(),
                )));
                return;
            }
        };
        let owner = factory.capture();
        let work = super::station_settings_request::post_captured::<_, Status>(
            CALIBRATE_PATH,
            &CalibrateRequest {
                actual_apogee_m: actual,
            },
            owner,
        );
        run(
            "Calibration point added",
            Box::pin(async move { work.await.map(Some) }),
        );
    };
    let clear_ork = move |_| {
        let owner = factory.capture();
        let work = super::station_settings_request::delete_captured::<Status>(ORK_PATH, owner);
        run(
            "Default vehicle restored",
            Box::pin(async move { work.await.map(Some) }),
        );
    };
    let upload_ork = move |event: Event<FormData>| {
        let Some(file) = event.files().first().cloned() else {
            return;
        };
        let owner = factory.capture();
        run(
            "OpenRocket file imported",
            Box::pin(async move {
                if file.size() > 16 * 1024 * 1024 {
                    return Err("The .ork file is larger than 16 MiB.".into());
                }
                let bytes = file
                    .read_bytes()
                    .await
                    .map_err(|e| format!("Cannot read the file: {e}"))?;
                super::station_settings_request::post_bytes_captured::<Status>(
                    ORK_PATH,
                    bytes.to_vec(),
                    owner,
                )
                .await
                .map(Some)
            }),
        );
    };

    let mut edit = move |f: &dyn Fn(&mut Settings)| {
        let mut next = draft.peek().clone().unwrap_or_default();
        f(&mut next);
        draft.set(Some(next));
    };
    let mut number_field =
        move |key: &'static str, text: String, set: NumberSetter, optional: bool| {
            match parse_optional(&text) {
                Ok(v) if v.is_some() || optional => {
                    invalid.with_mut(|list| list.retain(|k| k != key));
                    let mut next = draft.peek().clone().unwrap_or_default();
                    set(&mut next, v);
                    draft.set(Some(next));
                }
                _ => invalid.with_mut(|list| {
                    if !list.iter().any(|k| k == key) {
                        list.push(key.to_owned());
                    }
                }),
            }
        };
    let fields: Vec<NumberFieldSpec> = vec![
        (
            "temp",
            "Surface temperature",
            "°C",
            format!("{}", d.manual_weather.surface_temp_c),
            |s, v| s.manual_weather.surface_temp_c = v.unwrap_or_default(),
            false,
        ),
        (
            "pressure",
            "Surface pressure (empty = standard)",
            "hPa",
            opt_text(d.manual_weather.surface_pressure_hpa),
            |s, v| s.manual_weather.surface_pressure_hpa = v,
            true,
        ),
        (
            "wind",
            "Wind",
            "m/s",
            format!("{}", d.manual_weather.wind_mps),
            |s, v| s.manual_weather.wind_mps = v.unwrap_or_default(),
            false,
        ),
        (
            "wind_from",
            "Wind from",
            "°",
            format!("{}", d.manual_weather.wind_from_deg),
            |s, v| s.manual_weather.wind_from_deg = v.unwrap_or_default(),
            false,
        ),
        (
            "gust",
            "Gusts",
            "m/s",
            format!("{}", d.manual_weather.gust_mps),
            |s, v| s.manual_weather.gust_mps = v.unwrap_or_default(),
            false,
        ),
        (
            "w1",
            "Wind at 1 km (optional)",
            "m/s",
            opt_text(d.manual_weather.wind_1km_mps),
            |s, v| s.manual_weather.wind_1km_mps = v,
            true,
        ),
        (
            "w1d",
            "from",
            "°",
            opt_text(d.manual_weather.wind_1km_from_deg),
            |s, v| s.manual_weather.wind_1km_from_deg = v,
            true,
        ),
        (
            "w3",
            "Wind at 3 km (optional)",
            "m/s",
            opt_text(d.manual_weather.wind_3km_mps),
            |s, v| s.manual_weather.wind_3km_mps = v,
            true,
        ),
        (
            "w3d",
            "from",
            "°",
            opt_text(d.manual_weather.wind_3km_from_deg),
            |s, v| s.manual_weather.wind_3km_from_deg = v,
            true,
        ),
        (
            "rh",
            "Relative humidity (optional)",
            "%",
            opt_text(d.manual_weather.relative_humidity_pct),
            |s, v| s.manual_weather.relative_humidity_pct = v,
            true,
        ),
    ];
    let limit_fields: Vec<NumberFieldSpec> = vec![
        (
            "tank_temp",
            "Tank temperature override (empty = ambient)",
            "°C",
            opt_text(d.tank_temp_c),
            |s, v| s.tank_temp_c = v,
            true,
        ),
        (
            "tank_volume",
            "Run tank volume",
            "L",
            opt_text(d.tank_volume_l),
            |s, v| s.tank_volume_l = v,
            false,
        ),
        (
            "ullage",
            "Minimum ullage (fraction)",
            "",
            opt_text(d.min_ullage_frac),
            |s, v| s.min_ullage_frac = v,
            false,
        ),
        (
            "min_fill",
            "Minimum fill",
            "kg",
            opt_text(d.min_fill_kg),
            |s, v| s.min_fill_kg = v,
            false,
        ),
        (
            "meop",
            "Max supercharge / MEOP",
            "psi",
            opt_text(d.meop_psi),
            |s, v| s.meop_psi = v,
            false,
        ),
        (
            "nominal_sc",
            "Nominal supercharge (empty = current target)",
            "psi",
            opt_text(d.nominal_supercharge_psi),
            |s, v| s.nominal_supercharge_psi = v,
            true,
        ),
    ];
    let label_style =
        "display:grid;gap:2px;font-weight:700;max-width:100%;min-width:0;overflow-wrap:anywhere;";
    let rev = draft_rev();
    let show_fetch = s.settings.online_weather_enabled
        && matches!(s.settings.weather_source.as_str(), "open_meteo" | "auto");
    let dialog_plan = confirming();
    let dialog_lines = dialog_plan.as_ref().map(|p| {
        match s.apply_preview.as_ref().filter(|pr| pr.plan_id == p.id) {
            Some(preview) => preview_lines(preview),
            None => confirm_lines(p, &unit),
        }
    });
    let selection = d.fit_fire_ids();
    let station_pressure = d.use_station_pressure();
    let zone_id = plan
        .as_ref()
        .and_then(|p| p.landing_zone.as_ref())
        .map(|z| z.flight_plan_id.clone())
        .filter(|id| !id.is_empty());
    let fit_quality = plan.as_ref().and_then(|p| p.physics_fit.clone());

    rsx! {
        section { class: "gs26-apogee-planner", "data-apogee-planner": "", style: "display:grid;gap:10px;min-width:0;",
            super::info_modal::InfoHeading { title: "Apogee planner", info: "Computes the nitrous fill mass and supercharge pressure that reach the target apogee in the given weather.\n\nApplying a plan only sets the fill targets; it is allowed before the fill starts, and not in Test fire or Testing mode." }
            // The settings are an administrator's; other accounts see only
            // what they may do (fetch, compute, apply), never a read-only copy.
            if admin {
            fieldset { disabled: !editable, style: "display:grid;gap:8px;border:1px solid {theme.border_soft};border-radius:10px;padding:10px;min-width:0;",
                legend { "Target and weather" }
                // Dioxus honours `key` only on a template root, so each keyed block is
                // its own rsx!: Discard (draft_rev) then remounts its uncontrolled inputs.
                {rsx! { div { key: "target-{rev}", style: "display:flex;flex-wrap:wrap;gap:8px;align-items:end;",
                    crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                        label: "Target apogee (AGL)".to_owned(),
                        id: "gs26-apogee-target".to_owned(),
                        unit: ushort.to_owned(),
                        value: target_text(),
                        invalid: parsed_target.is_err(),
                        step: "any".to_owned(),
                        oninput: move |text: String| target_text.set(text),
                    }
                    crate::telemetry_dashboard::settings::form_controls::SettingSelect {
                        label: "Unit".to_owned(),
                        test_id: "planner-unit".to_owned(),
                        value: unit.clone(),
                        options: vec![
                            crate::telemetry_dashboard::settings::form_controls::SelectOption::new("ft", "ft"),
                            crate::telemetry_dashboard::settings::form_controls::SelectOption::new("m", "m"),
                        ],
                        onchange: move |next_unit: String| {
                            let current_unit = draft.peek().as_ref().map(|d| d.display_unit.clone()).unwrap_or_default();
                            let typed = target_text.peek().clone();
                            if let Ok(m) = parse_altitude(&typed, &current_unit) {
                                target_text.set(format!("{:.0}", to_unit(m, &next_unit)));
                            }
                            edit(&|s: &mut Settings| s.display_unit = next_unit.clone());
                        },
                    }
                    crate::telemetry_dashboard::settings::form_controls::SettingSelect {
                        label: "Weather source".to_owned(),
                        test_id: "planner-weather-source".to_owned(),
                        value: d.weather_source.clone(),
                        options: vec![
                            crate::telemetry_dashboard::settings::form_controls::SelectOption::new("auto", "Automatic"),
                            crate::telemetry_dashboard::settings::form_controls::SelectOption::new("manual", "Manual entry"),
                            crate::telemetry_dashboard::settings::form_controls::SelectOption::new("open_meteo", "Open-Meteo forecast (online)"),
                            crate::telemetry_dashboard::settings::form_controls::SelectOption::new("cached", "Last cached forecast"),
                        ],
                        onchange: move |v: String| edit(&|s: &mut Settings| s.weather_source = v.clone()),
                    }
                }}}
                if let Err(problem) = parsed_target.as_ref() {
                    p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;", "{problem}" }
                }
                label { style: "display:flex;gap:8px;align-items:center;",
                    input { r#type: "checkbox", checked: d.online_weather_enabled, "data-online-weather": "",
                        onchange: move |e| { let on = e.checked(); edit(&|s: &mut Settings| s.online_weather_enabled = on); } }
                    "Allow online weather (sends the launch site to Open-Meteo)"
                }
                label { style: "display:flex;gap:8px;align-items:center;",
                    input { r#type: "checkbox", checked: station_pressure, "data-station-pressure": "",
                        onchange: move |e| { let on = e.checked(); edit(&|s: &mut Settings| s.set_use_station_pressure(on)); } }
                    "Use the flight computer's barometer on the pad for the surface pressure"
                }
                if let Some(sp) = s.station_pressure.as_ref() {
                    p { "data-station-pressure-reading": "", style: "margin:0;color:{theme.text_muted};", "{sp.source}: {sp.pressure_pa / 100.0:.1} hPa, {sp.age_s:.0} s old." }
                }
                if let Some(err) = s.weather_fetch.last_error.as_ref() {
                    p { role: "status", "data-weather-fetch-error": "", class: "gs-notice gs-notice--warn", style: "margin:0;", "Last forecast fetch failed: {err}. The cached forecast, else the manual entry, is used." }
                }
                crate::telemetry_dashboard::RememberedDetails { section_id: "flight.apogee_planner.online_request", class: "gs-info", "data-online-preview": "", summary: rsx! { "What is sent" },
                    p { style: "margin:0;", "Exactly this request, with the launch site rounded to 0.01° (about 1 km). No key, station name or user is sent." }
                    code { style: "display:block;overflow-wrap:anywhere;font-size:12px;", "{s.online_request_preview}" }
                }
                {rsx! { div { key: "weather-{rev}", style: "display:flex;flex-wrap:wrap;gap:8px;align-items:end;",
                    for (key, label, unit, value, set, optional) in fields {
                        div { key: "{key}", "data-planner-field": "{key}", style: "min-width:0;",
                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                                label: label.to_owned(),
                                unit: unit.to_owned(),
                                value: field_text.read().get(key).cloned().unwrap_or(value),
                                invalid: invalid.read().iter().any(|k| k == key),
                                step: "any".to_owned(),
                                oninput: move |text: String| {
                                    field_text.write().insert(key, text.clone());
                                    number_field(key, text, set, optional);
                                },
                            }
                        }
                    }
                }}}
                crate::telemetry_dashboard::RememberedDetails {
                    section_id: "flight.apogee_planner.tank_limits",
                    summary: rsx! { "Tank and limits" },
                    {rsx! { div { key: "limits-{rev}", style: "display:flex;flex-wrap:wrap;gap:8px;align-items:end;",
                        for (key, label, unit, value, set, optional) in limit_fields {
                            div { key: "{key}", "data-planner-field": "{key}", style: "min-width:0;",
                                crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                                    label: label.to_owned(),
                                    unit: unit.to_owned(),
                                    hint: Some(limit_placeholder(&value, optional))
                                        .filter(|h| !h.is_empty() && !field_text.read().contains_key(key))
                                        .map(|_| "Not set: the station keeps its own value.".to_owned()),
                                    value: field_text.read().get(key).cloned().unwrap_or(value.clone()),
                                    invalid: invalid.read().iter().any(|k| k == key),
                                    step: "any".to_owned(),
                                    oninput: move |text: String| {
                                        field_text.write().insert(key, text.clone());
                                        number_field(key, text, set, optional);
                                    },
                                }
                            }
                        }
                    }}}
                }
                if admin {
                    div { style: "display:flex;flex-wrap:wrap;gap:8px;",
                        button { r#type: "button", class: "gs-btn gs-btn--primary", disabled: !dirty && parsed_target.as_ref().is_ok_and(|m| (*m - s.settings.target_apogee_m).abs() < 0.01) || busy(),
                            onclick: save, "Save planner settings" }
                        button { r#type: "button", class: "gs-btn", disabled: busy(),
                            onclick: move |_| {
                                draft.set(None);
                                invalid.set(Vec::new());
                                field_text.set(std::collections::HashMap::new());
                                draft_rev += 1;
                            },
                            "Discard changes" }
                    }
                }
            }
            }
            super::launch_weather::LaunchWeatherCard { theme: theme.clone() }
            div { style: "display:flex;flex-wrap:wrap;gap:8px;align-items:center;",
                if show_fetch {
                    button { r#type: "button", class: "gs-btn", disabled: !can_send || busy(), onclick: fetch, "Fetch forecast" }
                }
                button { r#type: "button", class: "gs-btn gs-btn--primary", "data-compute": "", disabled: !can_send || busy() || dirty, onclick: compute, "Compute" }
                if admin {
                    button { r#type: "button", class: "gs-btn", "data-rehearse": "", disabled: busy(),
                        title: "Stations running simulated firmware only: sets the simulation's ambient temperature and wind to the plan's weather.",
                        onclick: rehearse, "Rehearse in firmware sim" }
                }
                if dirty {
                    span { style: "color:{theme.text_muted};", "Save or discard the settings changes before computing." }
                }
                if let Some(w) = s.weather_cache.as_ref() {
                    span { style: "color:{theme.text_muted};", "Cached forecast: {provider_label(&w.provider)}, fetched {hhmm_utc(w.fetched_ms)}" }
                }
            }
            if let Some(p) = plan.clone() {
                PlanPanel { theme: theme.clone(), plan: p, unit: unit.clone() }
            }
            if let Some(id) = zone_id.clone() {
                div { style: "display:flex;flex-wrap:wrap;gap:8px;",
                    button { r#type: "button", class: "gs-btn", "data-show-landing-zone": "", disabled: busy(),
                        onclick: move |_| show_zone(id.clone()),
                        "Show trajectory and landing zone on the map" }
                }
            }
            div { style: "display:grid;gap:4px;",
                button { r#type: "button", class: "gs-btn gs-btn--primary", "data-apply": "", disabled: apply_reason.is_some() || busy(),
                    onclick: move |_| {
                        if let Some(p) = status.peek().as_ref().and_then(|s| s.as_ref().ok()).and_then(|s| s.last_plan.clone()) {
                            confirming.set(Some(p));
                        }
                    },
                    "Set as fill targets…"
                }
                if let Some(reason) = apply_reason.clone() {
                    p { role: "status", "data-apply-disabled-reason": "", style: "margin:0;color:{theme.text_muted};", "{reason}" }
                }
                for (w_key, w) in crate::telemetry_dashboard::list_keys::keyed(s.apply_preview.iter().filter(|pr| plan.as_ref().is_some_and(|p| p.id == pr.plan_id)).flat_map(|pr| pr.supply_warnings.iter()), |w| w.to_string()) {
                    p { key: "{w_key}", role: "status", "data-apply-supply-warning": "", class: "gs-notice gs-notice--warn", style: "margin:0;", "Once applied: {w}" }
                }
            }
            if let Some(a) = s.applied.as_ref() {
                p { role: "status", "data-applied-plan": "", style: "margin:0;",
                    "Last applied: {a.new_targets.nitrous_target_mass_kg:.2} kg at {a.new_targets.nitrous_target_pressure_psi:.0} psi for {altitude_label(a.plan.target_apogee_m, &unit)}, {hhmm_utc(a.applied_ms)} by {a.applied_by.clone().unwrap_or_default()}."
                }
            }
            if let Some(pf) = s.post_flight.clone() {
                section { "data-post-flight": "", style: "display:grid;gap:6px;border:1px solid {theme.border_soft};border-radius:10px;padding:10px;",
                    h4 { style: "margin:0;", "Predicted vs actual apogee" }
                    p { style: "margin:0;",
                        "Predicted {altitude_label(pf.predicted_apogee_m, &unit)} ({band_name(pf.band_confidence)} {band_label(pf.band_m, &unit)}); actual "
                        match pf.actual_apogee_m { Some(a) => altitude_label(a, &unit), None => "not reported yet".to_owned() }
                        if let Some(src) = pf.source.clone() { " ({src})" }
                        if let Some(err) = pf.error_m { ", error {to_unit(err, &unit):+.0} {ushort}" }
                        "."
                    }
                    div { style: "display:flex;flex-wrap:wrap;gap:8px;align-items:end;",
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                            label: "Actual apogee override (optional)".to_owned(),
                            unit: ushort.to_owned(),
                            value: actual_text(),
                            step: "any".to_owned(),
                            oninput: move |text: String| actual_text.set(text),
                        }
                        button { r#type: "button", class: "gs-btn", disabled: !can_send || busy(), onclick: calibrate, "Add calibration point" }
                    }
                }
            }
            crate::telemetry_dashboard::RememberedDetails { section_id: "flight.apogee_planner.motor_model", "data-motor-fit": "", summary: rsx! { "Motor model: {s.motor_fit.c_ref_ns_per_kg:.0} N·s per kg fill, n = {s.motor_fit.n:.2}, ±{s.motor_fit.sigma_c_rel * 100.0:.0}% from {s.motor_fit.fires.len()} fire(s)" },
                p { style: "margin:0;color:{theme.text_muted};", "Impulse = c(P) × fill reading, fitted from the accepted fires in the fire archive (reference pressure {s.motor_fit.p_ref_psi:.0} psi). Drag scale from flights: {s.flight_calibration.cd_scale:.3} ({s.flight_calibration.points.len()} point(s))." }
                ul {
                    for f in s.motor_fit.fires.iter() {
                        li { key: "{f.id}", "{fire_name(&f.label, f.fire_ms)}: {f.fill_kg:.2} kg, {f.impulse_ns / 1000.0:.2} kN·s, weight {f.weight:.2}" }
                    }
                }
                if admin && !s.available_fires.is_empty() {
                    fieldset { "data-fit-fires": "", disabled: !editable, style: "display:grid;gap:4px;border:1px solid {theme.border_soft};border-radius:10px;padding:8px;min-width:0;",
                        legend { "Fires used for the fit" }
                        for f in s.available_fires.iter().cloned() {
                            label { key: "{f.id}", style: "display:flex;gap:8px;align-items:center;overflow-wrap:anywhere;",
                                input { r#type: "checkbox", "data-fit-fire": "{f.id}",
                                    checked: selection.as_ref().map_or(f.selected, |ids| ids.contains(&f.id)),
                                    onchange: {
                                        let id = f.id.clone();
                                        let default = default_fit_ids(&s.available_fires);
                                        move |e: Event<FormData>| {
                                            let on = e.checked();
                                            let id = id.clone();
                                            let default = default.clone();
                                            edit(&move |st: &mut Settings| {
                                                let mut ids = st.fit_fire_ids().unwrap_or_else(|| default.clone());
                                                ids.retain(|x| *x != id);
                                                if on { ids.push(id.clone()); }
                                                // The station's default set: no saved selection (it follows new fires).
                                                let same = ids.len() == default.len() && default.iter().all(|a| ids.contains(a));
                                                st.set_fit_fire_ids(if same { None } else { Some(ids) });
                                            });
                                        }
                                    }
                                }
                                "{fire_name(&f.label, f.fire_ms)}: {f.fill_kg:.2} kg, {f.impulse_ns / 1000.0:.2} ± {f.impulse_sigma_ns / 1000.0:.2} kN·s"
                                if f.most_recent { " (most recent)" }
                                if !f.has_thrust_curve { " (no thrust curve)" }
                            }
                        }
                        if admin { p { style: "margin:0;color:{theme.text_muted};font-size:13px;", "Save the settings to fit from the ticked fires." } }
                    }
                }
                if !s.excluded_fires.is_empty() {
                    div { "data-excluded-fires": "", style: "display:grid;gap:2px;min-width:0;",
                        strong { "Not used by the fit" }
                        ul { style: "margin:0;",
                            for (f_key, f) in crate::telemetry_dashboard::list_keys::keyed(s.excluded_fires.iter(), |f| f.id.clone()) {
                                li { key: "{f_key}", "data-excluded-fire": "{f.id}", style: "overflow-wrap:anywhere;",
                                    "{fire_name(&f.label, f.fire_ms)}: {excluded_reason(f)}"
                                }
                            }
                        }
                    }
                }
                if let Some(q) = fit_quality.as_ref().filter(|q| !q.quality.is_empty()) {
                    div { style: "overflow-x:auto;max-width:100%;",
                    table { "data-fit-quality": "", style: "border-collapse:collapse;font-variant-numeric:tabular-nums;",
                        caption { style: "text-align:left;", "Fit quality ({q.source}, reduced χ² {q.reduced_chi2:.2}, impulse ±{q.impulse_sigma_rel * 100.0:.0}%)" }
                        thead { style: "white-space:nowrap;", tr { th { "Fire" } th { "Impulse error" } th { "Thrust RMS" } th { "Tank RMS" } } }
                        tbody { style: "white-space:nowrap;",
                            for f in q.quality.iter() {
                                tr { key: "{f.fire}", td { "{f.fire}" } td { "{f.impulse_error_pct:+.1} %" } td { "{f.thrust_rms_n:.0} N" }
                                    td { match f.tank_rms_psi { Some(t) => format!("{t:.0} psi"), None => "—".to_owned() } } }
                            }
                        }
                    }
                    }
                }
                if !s.motor_fit.history.is_empty() {
                    div { style: "overflow-x:auto;max-width:100%;",
                    table { style: "border-collapse:collapse;font-variant-numeric:tabular-nums;",
                        thead { style: "white-space:nowrap;", tr { th { "Fit at" } th { "c (N·s/kg)" } th { "n" } th { "Fires" } } }
                        tbody { style: "white-space:nowrap;",
                            for h in s.motor_fit.history.iter() {
                                tr { key: "{h.at_ms}", td { "{hhmm_utc(h.at_ms)}" } td { "{h.c_ref_ns_per_kg:.0}" } td { "{h.n:.2}" } td { "{h.fires}" } }
                            }
                        }
                    }
                    }
                }
            }
            crate::telemetry_dashboard::RememberedDetails { section_id: "flight.apogee_planner.vehicle", "data-vehicle": "", summary: rsx! { "Vehicle: {s.vehicle.name} ({vehicle_kind})" },
                p { style: "margin:0;", "Dry mass {s.vehicle.dry_mass_kg:.1} kg, length {s.vehicle.length_m:.2} m, diameter {s.vehicle.diameter_m * 1000.0:.0} mm, CNα {s.vehicle.cn_alpha_per_rad:.1}/rad, static margin {s.vehicle.static_margin_cal:.2} cal." }
                for w in s.vehicle.warnings.iter() {
                    p { class: "gs-notice gs-notice--warn", style: "margin:0;", "{w}" }
                }
                if let Some(r) = s.recovery.as_ref() {
                    div { "data-recovery": "{r.source}", style: "display:grid;gap:2px;",
                        strong { "Recovery ({r.source})" }
                        for (d_key, d) in crate::telemetry_dashboard::list_keys::keyed(r.devices.iter(), |d| d.name.clone()) {
                            span { key: "{d_key}", "{d.name}: Cd {d.cd:.2}, {d.area_m2:.2} m², at {d.deploy_event}"
                                if let Some(h) = d.deploy_altitude_agl_m { if d.deploy_event == "altitude" { " {h:.0} m AGL" } } }
                        }
                        for n in r.notes.iter() { span { "{n}" } }
                    }
                }
                if !s.openrocket_check.is_empty() {
                    div { style: "overflow-x:auto;max-width:100%;",
                        table { "data-ork-check": "", style: "border-collapse:collapse;",
                            caption { style: "text-align:left;", "The file's OpenRocket simulations flown by the station" }
                            thead { tr { th { "Simulation" } th { "OpenRocket" } th { "Station" } th { "Error" } } }
                            tbody {
                                for (c_key, c) in crate::telemetry_dashboard::list_keys::keyed(s.openrocket_check.iter(), |c| c.name.clone()) {
                                    tr { key: "{c_key}", td { "{c.name}" } td { "{altitude_label(c.openrocket.apogee_m, &unit)}" }
                                        td { "{altitude_label(c.station.apogee_m, &unit)}" } td { "{c.apogee_error_pct:+.1} %" } }
                                }
                            }
                        }
                    }
                }
                if admin {
                    div { style: "display:flex;flex-wrap:wrap;gap:8px;align-items:end;",
                        label { style: label_style, "Import OpenRocket .ork"
                            input { r#type: "file", accept: ".ork", disabled: busy(), onchange: upload_ork }
                        }
                        if s.vehicle.source == "ork" {
                            button { r#type: "button", class: "gs-btn", disabled: busy(), onclick: clear_ork, "Use default vehicle" }
                        }
                    }
                }
            }
            if let Some((ok, text)) = result() {
                p { role: if ok { "status" } else { "alert" }, class: if ok { "gs-notice" } else { "gs-notice gs-notice--danger" }, style: "margin:0;", "{text}" }
            }
        }
        if let (Some(p), Some(lines)) = (dialog_plan, dialog_lines) {
            super::igt_view::ConfirmDialog { id: "gs26-apogee-apply-confirm", title: "Set this plan as the fill targets?".to_string(), lines,
                confirm_label: "Set as fill targets".to_string(),
                busy: busy(),
                on_cancel: move |_| confirming.set(None),
                on_confirm: move |_| {
                    // The phase or the unlock may have changed while the dialog was open.
                    let gate = super::mission_phase::settings_gate(super::mission_phase::MISSION_PHASE.peek().as_ref());
                    if !apply_allowed_now(can_send, gate, *unlocked_now.peek()) {
                        confirming.set(None);
                        let why = gate.needs_unlock_reason().unwrap_or("Command permission is required");
                        result.set(Some((false, format!("Fill targets not set: {why}: enable Actions to change the fill targets, as for a manual edit."))));
                        return;
                    }
                    apply(p.clone())
                },
            }
        }
    }
}

fn unit_for_calibration(status: &Signal<Option<Result<Status, String>>>) -> String {
    status
        .peek()
        .as_ref()
        .and_then(|s| s.as_ref().ok())
        .map(|s| s.settings.display_unit.clone())
        .unwrap_or_else(|| "ft".into())
}

#[component]
fn PlanPanel(theme: super::layout::ThemeConfig, plan: Plan, unit: String) -> Element {
    let rows = plan_rows(&plan, &unit);
    let problem = status_label(&plan, &unit);
    let rail_low = rail_exit_low(&plan);
    let limits = plan.limits.limit_sources.join("; ");
    let fill_limits = plan.limits.fill_limit_sources.join("; ");
    let sensitivity = sensitivity_rows(&plan, &unit);
    rsx! {
        section { "data-plan": "{plan.status}", style: "display:grid;gap:6px;border:1px solid {theme.border_soft};border-radius:10px;padding:10px;min-width:0;",
            h4 { style: "margin:0;", "Plan for {altitude_label(plan.target_apogee_m, &unit)} (computed {hhmm_utc(plan.computed_ms)})" }
            if let Some(problem) = problem {
                p { role: "alert", "data-plan-unreachable": "", class: "gs-notice gs-notice--danger", style: "margin:0;", "{problem}" }
            }
            dl { style: "display:grid;grid-template-columns:max-content minmax(0,1fr);gap:4px 12px;margin:0;",
                for (label, value) in rows {
                    div { key: "{label}", style: "display:contents;",
                        dt { style: "font-weight:700;", "{label}" }
                        dd { style: "margin:0;overflow-wrap:break-word;font-variant-numeric:tabular-nums;", "{value}" }
                    }
                }
            }
            if rail_low {
                p { role: "alert", "data-rail-exit-low": "", class: "gs-notice gs-notice--warn", style: "margin:0;",
                    "Rail exit speed {plan.rail_exit_mps:.1} m/s is below the {MIN_RAIL_EXIT_MPS} m/s minimum." }
            }
            if !plan.warnings.is_empty() {
                ul { "data-plan-warnings": "", style: "margin:0;",
                    for (i, w) in plan.warnings.iter().enumerate() {
                        li { key: "{i}", class: "gs-notice gs-notice--warn", "{w}" }
                    }
                }
            }
            if !sensitivity.is_empty() {
                div { style: "overflow-x:auto;max-width:100%;",
                    table { "data-plan-sensitivity": "", style: "border-collapse:collapse;",
                        caption { style: "text-align:left;", "Apogee {band_name(plan.apogee_band_confidence)}, input by input (each at ±1σ; share of the spread)" }
                        thead { tr { th { "Input" } th { "Apogee −1σ … +1σ" } th { "Contribution" } } }
                        tbody { style: "font-variant-numeric:tabular-nums;",
                            for (label, range, sigma) in sensitivity {
                                tr { key: "{label}", td { "{label}" } td { style: "white-space:nowrap;", "{range}" } td { style: "white-space:nowrap;", "{sigma}" } }
                            }
                        }
                    }
                }
            }
            if !plan.limits.limit_sources.is_empty() {
                p { style: "margin:0;color:{theme.text_muted};font-size:13px;", "Pressure limits: {limits}" }
            }
            if !plan.limits.fill_limit_sources.is_empty() {
                p { style: "margin:0;color:{theme.text_muted};font-size:13px;", "Fill limits: {fill_limits}" }
            }
        }
    }
}

/// One line beside the Actions nitrous target when it came from an applied plan.
#[component]
pub(in crate::telemetry_dashboard) fn AppliedPlanNote(
    theme: super::layout::ThemeConfig,
    nitrous_mass_kg: f64,
    nitrous_psi: f64,
) -> Element {
    let factory = super::station_settings_request::use_factory();
    let mut status = use_signal(|| None::<Status>);
    use_future(move || async move {
        loop {
            if let Ok(s) = factory.get::<Status>(PATH).await {
                status.set(Some(s));
            }
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(15_000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
        }
    });
    let note = status().and_then(|s| {
        let unit = s.settings.display_unit.clone();
        s.applied
            .as_ref()
            .and_then(|a| applied_note(a, nitrous_mass_kg, nitrous_psi, &unit))
    });
    rsx! {
        if let Some(note) = note {
            div { "data-applied-plan-note": "", style: "font-size:12px;color:{theme.text_muted};", "{note}" }
        }
    }
}

#[cfg(test)]
mod tests;
