//! Launch weather (GroundStation26 `docs/launch-weather.md`): the launch date,
//! time and place whose weather the apogee planner and the Simulator's runs
//! fly. The station keeps the one plan, asks the weather service for that
//! hour (forecast ahead, archive for old days) and serves the result with
//! the source of every value; this card edits the plan (accounts the station
//! lets edit it) and shows what the station pulled. Advisory: it feeds
//! predictions only, never Launch, ABORT, valves or commands, and saving it
//! sends nothing to a board. Read when shown and after each save; no timer.
use super::layout::ThemeConfig;
use dioxus::prelude::*;

mod model;
pub(crate) use model::*;

#[component]
pub(in crate::telemetry_dashboard) fn LaunchWeatherCard(
    theme: ThemeConfig,
    /// A view to show without asking the station (tests).
    #[props(default)]
    initial: Option<View>,
) -> Element {
    let factory = super::station_settings_request::use_factory();
    let seeded = initial.is_some();
    let mut view = use_signal(move || initial.clone().map(Ok::<View, String>));
    let mut reads = use_signal(|| 0u64);
    let mut draft = use_signal(|| None::<Draft>);
    // Remounts the typed fields when the draft is seeded again.
    let mut draft_rev = use_signal(|| 0u64);
    let mut busy = use_signal(|| false);
    // (accepted, what happened, the station's reason on its own line)
    let mut result = use_signal(|| None::<(bool, String, String)>);
    let mut confirm_clear = use_signal(|| false);
    let _read = use_resource(move || {
        let n = reads();
        async move {
            if seeded && n == 0 {
                return;
            }
            let fetched = factory.get::<View>(PATH).await;
            view.set(Some(fetched));
        }
    });
    let metric = super::sim_runs::Units::of_user().metric;
    let units = FieldUnits { metric };
    let shown = super::sim_runs::Units { metric };
    let loaded = view.read().as_ref().and_then(|v| v.as_ref().ok()).cloned();
    if let Some(v) = loaded.as_ref()
        && draft.peek().is_none()
    {
        draft.set(Some(Draft::from_plan(v.plan.as_ref(), units)));
        draft_rev += 1;
    }
    // The planner's own fieldsets ("Target and weather").
    let fieldset_style = format!(
        "display:grid;grid-template-columns:minmax(0,1fr);gap:8px;border:1px solid {};border-radius:10px;padding:10px;min-width:0;",
        theme.border_soft
    );
    let Some(v) = loaded else {
        return match view() {
            // An older station has no launch weather: nothing to show.
            Some(Err(e)) if e.contains("404") => rsx! {},
            Some(Err(e)) => rsx! {
                fieldset { "data-launch-weather": "error", style: "{fieldset_style}",
                    legend { "Launch weather" }
                    p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;", "Cannot read the launch weather: {super::igt::refusal(&e)}" }
                }
            },
            _ => rsx! {
                fieldset { "data-launch-weather": "loading", style: "{fieldset_style}",
                    legend { "Launch weather" }
                    p { role: "status", class: "gs-empty", "Reading the launch weather…" }
                }
            },
        };
    };
    let d = draft().unwrap_or_default();
    let rev = draft_rev();
    let editable = v.can_edit;
    let info = info_text(&v);
    let zone_line = d
        .offset(device_offset_minutes, device_time_zone())
        .map(|(offset, zone)| match zone {
            Some(z) => format!("Time zone: {z}, {}.", offset_text(offset)),
            // A loaded plan without a zone name keeps its own offset.
            None if d.kept_offset.is_some() => format!("Time zone: {}.", offset_text(offset)),
            None => format!("Time zone: {} (this device).", offset_text(offset)),
        });
    let options: Vec<crate::telemetry_dashboard::settings::form_controls::SelectOption> =
        place_options(&v)
            .into_iter()
            .map(|(value, label, disabled)| {
                crate::telemetry_dashboard::settings::form_controls::SelectOption::new(value, label)
                    .disabled(disabled)
            })
            .collect();
    let revision = v.revision;
    let has_plan = v.plan.is_some();
    let limits = v.limits.clone();
    let places = v.places.clone();

    let mut edit = move |f: &dyn Fn(&mut Draft)| {
        let mut next = draft.peek().clone().unwrap_or_default();
        f(&mut next);
        draft.set(Some(next));
    };
    // One write at a time; the answer (or a fresh read after a refusal) is shown.
    let mut send = move |plan: Option<Plan>, done: &'static str| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        result.set(None);
        let owner = factory.capture();
        let work = super::station_settings_request::put_captured_with_reason::<_, View>(
            PATH,
            &Update {
                expected_revision: revision,
                plan,
            },
            owner,
            refusal_text,
        );
        spawn(async move {
            let reply = work.await;
            busy.set(false);
            confirm_clear.set(false);
            match reply {
                Ok(next) => {
                    view.set(Some(Ok(next)));
                    draft.set(None);
                    result.set(Some((true, done.to_string(), String::new())));
                }
                Err(e) => {
                    result.set(Some((
                        false,
                        "Not saved: the station refused it.".to_string(),
                        format!("Reason: {e}"),
                    )));
                    reads += 1;
                }
            }
        });
    };
    let save = move |_| {
        let Some(current) = draft.peek().clone() else {
            return;
        };
        match current.build(units, &limits, device_offset_minutes, device_time_zone()) {
            Ok(plan) => send(Some(plan), "Saved."),
            Err(problem) => result.set(Some((false, problem, String::new()))),
        }
    };
    let field = |label: &str, unit: &str| (label.to_owned(), unit.to_owned());
    let typed_fields: Vec<(
        &'static str,
        (String, String),
        String,
        fn(&mut Draft, String),
    )> = vec![
        (
            "temperature",
            field("Temperature", units.temperature()),
            d.temperature.clone(),
            |d, t| d.temperature = t,
        ),
        (
            "pressure",
            field("Site pressure (psia)", "psia"),
            d.pressure_psia.clone(),
            |d, t| d.pressure_psia = t,
        ),
        (
            "wind",
            field("Wind speed", units.wind()),
            d.wind.clone(),
            |d, t| d.wind = t,
        ),
        (
            "wind_from",
            field("Wind from", "°"),
            d.wind_from.clone(),
            |d, t| d.wind_from = t,
        ),
        (
            "humidity",
            field("Relative humidity", "%"),
            d.humidity.clone(),
            |d, t| d.humidity = t,
        ),
    ];
    let coordinate_fields: Vec<(
        &'static str,
        (String, String),
        String,
        fn(&mut Draft, String),
    )> = vec![
        (
            "latitude",
            field("Latitude", "°"),
            d.latitude.clone(),
            |d, t| d.latitude = t,
        ),
        (
            "longitude",
            field("Longitude", "°"),
            d.longitude.clone(),
            |d, t| d.longitude = t,
        ),
        (
            "altitude",
            field("Altitude (MSL)", units.altitude()),
            d.altitude.clone(),
            |d, t| d.altitude = t,
        ),
    ];

    rsx! {
        fieldset { "data-launch-weather": "", disabled: busy(), style: "{fieldset_style}",
            legend { style: "display:flex;align-items:center;",
                "Launch weather"
                super::info_modal::InfoButton { title: "Launch weather".to_string(), body: info }
            }
            if !v.advisory.is_empty() {
                p { class: "gs-lead", "data-launch-weather-advisory": "", "{v.advisory}" }
            }
            if editable {
                div { style: "display:flex;flex-wrap:wrap;gap:8px;align-items:end;",
                    label { class: "gs26-setting-field",
                        span { "Launch date" }
                        input { r#type: "date", "data-launch-weather-date": "", value: "{d.date}",
                            oninput: move |e| { let t = e.value(); edit(&|d: &mut Draft| { d.date = t.clone(); d.kept_offset = None; d.kept_zone = None; }); } }
                    }
                    label { class: "gs26-setting-field",
                        span { "Launch time (local)" }
                        input { r#type: "time", step: "60", "data-launch-weather-time": "", value: "{d.clock}",
                            oninput: move |e| { let t = e.value(); edit(&|d: &mut Draft| { d.clock = t.clone(); d.kept_offset = None; d.kept_zone = None; }); } }
                    }
                    crate::telemetry_dashboard::settings::form_controls::SettingSelect {
                        label: "Place".to_owned(),
                        test_id: "launch-weather-place".to_owned(),
                        value: d.place.clone(),
                        options,
                        onchange: move |next: String| {
                            let from = places.get(&draft.peek().as_ref().map(|d| d.place.clone()).unwrap_or_default()).cloned();
                            edit(&|d: &mut Draft| {
                                // Typed coordinates start from the place chosen before.
                                if next == TYPED && d.latitude.is_empty() && let Some(p) = from.as_ref() {
                                    d.latitude = format!("{:.5}", p.latitude);
                                    d.longitude = format!("{:.5}", p.longitude);
                                    if let Some(a) = p.altitude_m {
                                        d.altitude = format!("{:.0}", if units.metric { a } else { a / 0.3048 });
                                    }
                                }
                                d.place = next.clone();
                            });
                        },
                    }
                }
                if let Some(line) = zone_line {
                    p { class: "gs-lead", "data-launch-weather-zone": "", "{line}" }
                }
                if d.place == TYPED {
                    div { style: "display:flex;flex-wrap:wrap;gap:8px;align-items:end;",
                        for (field_key, (key, (label, unit), value, set)) in crate::telemetry_dashboard::list_keys::keyed(coordinate_fields, |f| f.0.to_string()) {
                            div { key: "{field_key}", "data-launch-weather-field": "{key}", style: "min-width:0;",
                                crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                                    label, unit, value, step: "any".to_owned(), reset: rev,
                                    oninput: move |text: String| edit(&|d: &mut Draft| set(d, text.clone())),
                                }
                            }
                        }
                    }
                }
                p { class: "gs-lead", "Typed values win over the weather service; leave a field empty to use it." }
                div { style: "display:flex;flex-wrap:wrap;gap:8px;align-items:end;",
                    for (field_key, (key, (label, unit), value, set)) in crate::telemetry_dashboard::list_keys::keyed(typed_fields, |f| f.0.to_string()) {
                        div { key: "{field_key}", "data-launch-weather-field": "{key}", style: "min-width:0;",
                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                                label, unit, value, step: "any".to_owned(), reset: rev,
                                oninput: move |text: String| edit(&|d: &mut Draft| set(d, text.clone())),
                            }
                        }
                    }
                }
                div { style: "display:flex;flex-wrap:wrap;gap:8px;",
                    button { r#type: "button", class: "gs-btn gs-btn--primary", "data-launch-weather-save": "", disabled: busy(), onclick: save, "Save" }
                    if has_plan {
                        button { r#type: "button", class: "gs-btn", "data-launch-weather-clear": "", disabled: busy(),
                            onclick: move |_| confirm_clear.set(true), "Clear plan" }
                    }
                }
            } else {
                p { class: "gs-disabled-reason", "data-launch-weather-read-only": "",
                    "Read-only: changing the launch plan needs {permission_words(&v.edit_permission)}." }
            }
            if let Some((ok, text, reason)) = result() {
                p { role: if ok { "status" } else { "alert" }, "data-launch-weather-result": if ok { "ok" } else { "refused" },
                    class: if ok { "gs-notice" } else { "gs-notice gs-notice--danger" }, style: "margin:0;",
                    span { style: "display:block;", "{text}" }
                    if !reason.is_empty() { span { style: "display:block;", "{reason}" } }
                }
            }
            match v.weather.clone() {
                Some(w) => rsx! { WeatherResult { weather: w, label: v.label.clone(), places: v.places.clone(), units: shown } },
                None => rsx! { p { class: "gs-empty", "data-launch-weather-empty": "", "No launch plan: the planner flies its own weather source." } },
            }
        }
        if confirm_clear() {
            super::igt_view::ConfirmDialog { id: "gs26-launch-weather-clear", title: "Clear the launch plan?".to_string(),
                lines: vec![
                    "The launch date, time, place and typed values are removed for every device.".to_string(),
                    "The planner and Simulator runs go back to the planner's own weather source.".to_string(),
                ],
                confirm_label: "Clear plan".to_string(),
                busy: busy(),
                on_cancel: move |_| confirm_clear.set(false),
                on_confirm: move |_| send(None, "Plan cleared."),
            }
        }
    }
}

/// The (i): what the card does, the station's endpoint rule and what is sent.
fn info_text(v: &View) -> String {
    let service = if v.rules.service.is_empty() {
        "the weather service".to_string()
    } else {
        v.rules.service.clone()
    };
    let mut text = format!(
        "The launch date, time and place whose weather the apogee planner and the Simulator's runs fly, instead of now at the FC launch site.\n\nThe station asks {service} for that hour: the forecast up to {} days ahead, the archive for days more than {} days ago. Further ahead there is no forecast yet: the standard atmosphere and the typed values are flown.",
        v.rules.forecast_days_ahead, v.rules.archive_after_days
    );
    if !v.rules.sent.is_empty() {
        text.push_str("\n\n");
        text.push_str(&v.rules.sent);
    }
    text.push_str("\n\nWhile a plan is set, its weather is the planner's input whatever the planner's weather source; a Simulator run that asks for manual or cached weather keeps its own. Clear the plan to go back.");
    text
}

#[component]
fn WeatherResult(
    weather: Weather,
    label: Option<String>,
    places: Places,
    units: super::sim_runs::Units,
) -> Element {
    let w = weather;
    let (status, status_class) = status_label(&w.status);
    let place = match &w.plan.site {
        Site::Saved { saved } => place_label(&places, saved),
        Site::Typed { .. } => w
            .place
            .name
            .clone()
            .unwrap_or_else(|| "Typed coordinates".into()),
    };
    let mut rows: Vec<(&'static str, String)> = vec![
        ("Launch", launch_time_text(&w.plan)),
        (
            "Place",
            format!(
                "{place}, {:.4}, {:.4}, {}",
                w.place.latitude,
                w.place.longitude,
                units.alt_text(w.altitude_m.value)
            ),
        ),
    ];
    // The station's `label` names the source, the hour and the fetch age; the
    // rows add only what it does not say.
    if let Some(model) = w.model.clone() {
        rows.push(("Model", model));
    }
    if label.is_none() {
        rows.push((
            "Weather for",
            utc_hour_text(w.valid_time.as_deref().unwrap_or(&w.hour_utc)),
        ));
    }
    if let Some(ms) = w.fetched_ms {
        rows.push(("Fetched", utc_ms_text(ms)));
    }
    let c = &w.conditions;
    let surface: Vec<(&'static str, String, String)> = [
        (
            "Temperature",
            c.temperature_c
                .as_ref()
                .map(|v| (units.temp_text(v.value), v.source.clone())),
        ),
        (
            "Site pressure (psia)",
            c.pressure_psia
                .as_ref()
                .map(|v| (format!("{:.2} psia", v.value), v.source.clone())),
        ),
        (
            "Wind speed",
            c.wind_m_s
                .as_ref()
                .map(|v| (units.wind_text(v.value), v.source.clone())),
        ),
        (
            "Wind from",
            c.wind_from_deg
                .as_ref()
                .map(|v| (format!("{:.0}°", v.value), v.source.clone())),
        ),
        (
            "Relative humidity",
            c.relative_humidity_pct
                .as_ref()
                .map(|v| (format!("{:.0} %", v.value), v.source.clone())),
        ),
        (
            "Gusts",
            c.wind_gust_m_s
                .as_ref()
                .map(|v| (units.wind_text(v.value), v.source.clone())),
        ),
    ]
    .into_iter()
    .filter_map(|(name, v)| v.map(|(value, source)| (name, value, source)))
    .collect();
    let profile: Vec<(String, String, String)> = w
        .wind_profile
        .iter()
        .map(|l| {
            (
                units.alt_text(l.height_agl_m),
                units.wind_text(l.speed_m_s),
                format!("{:.0}°", l.from_deg),
            )
        })
        .collect();
    let note = w.note.clone().filter(|_| note_warns(&w.status));
    // Badges here read in sentence case like the rest of the settings page.
    let badge_style = "text-transform:none;letter-spacing:normal;";
    let row_style = "display:flex;flex-wrap:wrap;column-gap:12px;row-gap:2px;align-items:baseline;";
    let label_style = "flex:0 0 11rem;max-width:100%;font-weight:700;";
    let cell = "text-align:left;white-space:nowrap;padding:2px 16px 2px 0;";
    rsx! {
        div { "data-launch-weather-result-status": "{w.status}", style: "display:grid;grid-template-columns:minmax(0,1fr);gap:6px;min-width:0;",
            p { style: "margin:0;display:flex;flex-wrap:wrap;gap:6px;align-items:center;",
                span { class: "{status_class}", style: "{badge_style}", "data-launch-weather-status": "", "{status}" }
                if let Some(l) = label { span { style: "overflow-wrap:anywhere;", "{l}" } }
            }
            if let Some(n) = note {
                p { role: "status", class: "gs-notice gs-notice--warn", "data-launch-weather-note": "", "{n}" }
            }
            // Label beside value where there is room, the value under its label when narrow.
            dl { style: "display:grid;gap:4px;margin:0;",
                for (row_key, (name, value)) in crate::telemetry_dashboard::list_keys::keyed(rows, |r| r.0.to_string()) {
                    div { key: "{row_key}", style: "{row_style}",
                        dt { style: "{label_style}", "{name}" }
                        dd { style: "flex:1 1 15rem;min-width:0;margin:0;overflow-wrap:break-word;font-variant-numeric:tabular-nums;", "{value}" }
                    }
                }
                for (value_key, (name, value, source)) in crate::telemetry_dashboard::list_keys::keyed(surface, |r| r.0.to_string()) {
                    div { key: "{value_key}", style: "{row_style}", "data-launch-weather-value": "{name}", "data-launch-weather-source": "{source}",
                        dt { style: "{label_style}", "{name}" }
                        dd { style: "flex:1 1 15rem;min-width:0;margin:0;display:flex;flex-wrap:wrap;gap:6px;align-items:center;font-variant-numeric:tabular-nums;",
                            span { "{value}" }
                            span { class: "{source_badge(&source)}", style: "{badge_style}", "{source_label(&source)}" }
                        }
                    }
                }
            }
            if !profile.is_empty() {
                p { style: "margin:0;font-weight:700;", "Wind by height above ground" }
                div { style: "overflow-x:auto;max-width:100%;",
                    table { "data-launch-weather-profile": "", style: "border-collapse:collapse;",
                        thead { tr { th { style: "{cell}", "Height" } th { style: "{cell}", "Speed" } th { style: "{cell}", "From" } } }
                        tbody { style: "font-variant-numeric:tabular-nums;",
                            for (level_key, (height, speed, from)) in crate::telemetry_dashboard::list_keys::keyed(profile, |l| l.0.clone()) {
                                tr { key: "{level_key}", td { style: "{cell}", "{height}" } td { style: "{cell}", "{speed}" } td { style: "{cell}", "{from}" } }
                            }
                        }
                    }
                }
            }
            if !w.wind_profile_note.is_empty() {
                p { "data-launch-weather-profile-note": "", class: "gs-lead", "{w.wind_profile_note}" }
            }
        }
    }
}

#[cfg(test)]
mod tests;
