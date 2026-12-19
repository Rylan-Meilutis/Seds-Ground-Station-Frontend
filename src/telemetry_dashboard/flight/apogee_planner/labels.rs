//! Unit conversion, labels and plan rows.
use super::*;

// ------------------------------------------------------------ pure helpers

pub(crate) fn is_feet(unit: &str) -> bool {
    unit != "m"
}

/// Metres in the display unit.
pub(crate) fn to_unit(m: f64, unit: &str) -> f64 {
    if is_feet(unit) { m / M_PER_FT } else { m }
}

/// Display-unit text as metres; positive and finite only.
pub(crate) fn parse_altitude(text: &str, unit: &str) -> Result<f64, String> {
    let value: f64 = text
        .trim()
        .parse()
        .map_err(|_| "Target apogee must be a number.".to_string())?;
    if !value.is_finite() || value <= 0.0 {
        return Err("Target apogee must be above zero.".into());
    }
    let m = if is_feet(unit) {
        value * M_PER_FT
    } else {
        value
    };
    if m > 30_000.0 {
        return Err("Target apogee must be below 30 km.".into());
    }
    Ok(m)
}

pub(crate) fn altitude_label(m: f64, unit: &str) -> String {
    format!(
        "{:.0} {}",
        to_unit(m, unit),
        if is_feet(unit) { "ft" } else { "m" }
    )
}

pub(crate) fn band_label(band: [f64; 2], unit: &str) -> String {
    format!(
        "{:.0}–{:.0} {}",
        to_unit(band[0], unit),
        to_unit(band[1], unit),
        if is_feet(unit) { "ft" } else { "m" }
    )
}

/// The band's name from its served confidence: "90 % band", or "±1σ" for
/// an older station's band.
pub(crate) fn band_name(confidence: f64) -> String {
    if confidence > 0.0 {
        format!("{:.0} % band", confidence * 100.0)
    } else {
        "±1σ".into()
    }
}

pub(crate) fn age_label(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "unknown age".into();
    }
    let s = seconds.round() as i64;
    if s < 90 {
        format!("{s} s old")
    } else if s < 90 * 60 {
        format!("{} min old", (s + 30) / 60)
    } else if s < 48 * 3600 {
        format!("{:.1} h old", s as f64 / 3600.0)
    } else {
        format!("{} days old", s / 86_400)
    }
}

pub(crate) fn provider_label(provider: &str) -> &'static str {
    match provider {
        "open_meteo" => "Open-Meteo forecast",
        "manual" => "Manual entry",
        "cached" => "Cached forecast",
        "auto" => "Automatic",
        _ => "Unknown source",
    }
}

/// HH:MM UTC of a Unix ms time.
pub(crate) fn hhmm_utc(ms: i64) -> String {
    let minutes = ms.div_euclid(60_000).rem_euclid(24 * 60);
    format!("{:02}:{:02} UTC", minutes / 60, minutes % 60)
}

pub(crate) fn status_label(plan: &Plan, unit: &str) -> Option<String> {
    match plan.status.as_str() {
        "ok" => None,
        "unreachable_high" => Some(format!(
            "Target not reachable: the most this vehicle can reach in these conditions is {} (max fill at the highest allowed supercharge).",
            altitude_label(plan.max_achievable_apogee_m, unit)
        )),
        "unreachable_low" => Some(format!(
            "Target below the minimum: the minimum fill already reaches {}.",
            altitude_label(plan.min_achievable_apogee_m, unit)
        )),
        other => Some(format!("Plan status: {other}")),
    }
}

pub(crate) fn rail_exit_low(plan: &Plan) -> bool {
    plan.rail_exit_mps > 0.0 && plan.rail_exit_mps < MIN_RAIL_EXIT_MPS
}

/// Whether "Set as fill targets" may be sent now, checked again when the
/// dialog is confirmed: command permission, and outside a quiet ground
/// phase the Actions unlock (`actions_unlocked`: Actions Disabled off and the
/// station's software buttons when the layout asks for them).
pub(crate) fn apply_allowed_now(
    can_send: bool,
    gate: super::super::mission_phase::SettingsGate,
    actions_unlocked: bool,
) -> bool {
    can_send && (gate == super::super::mission_phase::SettingsGate::Quiet || actions_unlocked)
}

/// Why "Set as fill targets" is unavailable, or None: the same gate as
/// editing the fill targets by hand (command permission; the Actions unlock
/// while a sequence runs, the vehicle is aborted or the phase is unknown),
/// then the station's own reason. `gate` names why the unlock is needed.
pub(crate) fn apply_disabled_reason(
    status: &Status,
    plan: Option<&Plan>,
    can_send: bool,
    fill_targets_editable: bool,
    gate: super::super::mission_phase::SettingsGate,
) -> Option<String> {
    if !can_send {
        return Some("Command permission is required to set the fill targets.".into());
    }
    if !fill_targets_editable {
        let why = gate.needs_unlock_reason().unwrap_or("Actions are disabled");
        return Some(format!(
            "{why}: enable Actions to change the fill targets, as for a manual edit."
        ));
    }
    if !status.apply_gate.allowed {
        return Some(
            status
                .apply_gate
                .reason
                .clone()
                .unwrap_or_else(|| "The station does not allow applying a plan now.".into()),
        );
    }
    let Some(plan) = plan else {
        return Some("Compute a plan first.".into());
    };
    if !plan.reachable() {
        return Some("This plan does not reach the target; it cannot be applied.".into());
    }
    if let Some(p) = status
        .apply_preview
        .as_ref()
        .filter(|p| p.plan_id == plan.id)
        && !p.allowed
    {
        return Some(
            p.refusal
                .clone()
                .unwrap_or_else(|| "The station refuses this plan now.".into()),
        );
    }
    None
}

/// The confirmation for "Set as fill targets": the station's preview (old →
/// new, every warning, the plan it came from) when it has one for this plan.
pub(crate) fn preview_lines(preview: &ApplyPreview) -> Vec<String> {
    let mut lines = vec![
        format!(
            "Nitrous fill mass target: {:.2} kg → {:.2} kg.",
            preview.from.nitrous_target_mass_kg, preview.to.nitrous_target_mass_kg
        ),
        format!(
            "Supercharge pressure target: {:.0} psi → {:.0} psi.",
            preview.from.nitrous_target_pressure_psi, preview.to.nitrous_target_pressure_psi
        ),
    ];
    lines.extend(preview.warnings.iter().map(|w| format!("Warning: {w}")));
    lines.extend(
        preview
            .supply_warnings
            .iter()
            .map(|w| format!("Supply warning once applied: {w}")),
    );
    if !preview.basis.is_empty() {
        lines.push(format!("From: {}", preview.basis));
    } else if preview.computed_ms > 0 {
        lines.push(format!(
            "From the plan computed {}.",
            crate::telemetry_dashboard::format_timestamp_ms_local_datetime(preview.computed_ms)
        ));
    }
    lines.push("Only these two nitrous targets change, as when editing them by hand. The fill is not started and nothing is actuated. The station logs who set them and from which plan.".into());
    lines
}

/// The band's rows, input by input: the apogee at the input's ∓1σ and its
/// 1σ effect with its share of the spread.
pub(crate) fn sensitivity_rows(plan: &Plan, unit: &str) -> Vec<(String, String, String)> {
    plan.sensitivity
        .iter()
        .map(|f| {
            (
                f.label.clone(),
                format!(
                    "{} … {}",
                    altitude_label(f.minus_apogee_m, unit),
                    altitude_label(f.plus_apogee_m, unit)
                ),
                if f.share > 0.0 {
                    format!(
                        "±{:.0} {} ({:.0} %)",
                        to_unit(f.sigma_m, unit),
                        if is_feet(unit) { "ft" } else { "m" },
                        f.share * 100.0
                    )
                } else {
                    format!(
                        "±{:.0} {}",
                        to_unit(f.sigma_m, unit),
                        if is_feet(unit) { "ft" } else { "m" }
                    )
                },
            )
        })
        .collect()
}

pub(crate) fn confirm_lines(plan: &Plan, unit: &str) -> Vec<String> {
    let old = &plan.current_targets;
    vec![
        format!("Nitrous fill mass target: {:.2} kg → {:.2} kg.", old.nitrous_target_mass_kg, plan.fill_mass_kg),
        format!("Supercharge pressure target: {:.0} psi → {:.0} psi.", old.nitrous_target_pressure_psi, plan.supercharge_psi),
        format!(
            "Target {}; predicted {} ({} {}).",
            altitude_label(plan.target_apogee_m, unit),
            altitude_label(plan.apogee_m, unit),
            band_name(plan.apogee_band_confidence),
            band_label(plan.apogee_band_m, unit)
        ),
        format!(
            "Weather: {}, {}, {:.1} °C, wind {:.1} m/s from {:.0}°.",
            provider_label(&plan.weather.provider),
            age_label(plan.weather_age_s),
            plan.weather.surface_temp_c,
            plan.weather.wind_mps,
            plan.weather.wind_from_deg
        ),
        format!(
            "Vehicle: {}; motor fit from {} fire(s), ±{:.0}% impulse.",
            if plan.vehicle_source.is_empty() { "default" } else { plan.vehicle_source.as_str() },
            plan.motor_fit.fires,
            plan.motor_fit.sigma_c_rel * 100.0
        ),
        "This only sets the fill targets (the same as editing them by hand). Nothing is actuated. The station logs who applied it and with which inputs.".into(),
    ]
}

/// The note for the Actions fill targets when they still match the applied plan.
pub(crate) fn applied_note(
    applied: &Applied,
    nitrous_mass_kg: f64,
    nitrous_psi: f64,
    unit: &str,
) -> Option<String> {
    let t = &applied.new_targets;
    let same = (t.nitrous_target_mass_kg - nitrous_mass_kg).abs() < 0.005
        && (t.nitrous_target_pressure_psi - nitrous_psi).abs() < 0.05;
    same.then(|| {
        format!(
            "Set by apogee plan for {} at {} by {}",
            altitude_label(applied.plan.target_apogee_m, unit),
            hhmm_utc(applied.applied_ms),
            applied
                .applied_by
                .as_deref()
                .filter(|u| !u.is_empty())
                .unwrap_or("an operator")
        )
    })
}

pub(crate) fn plan_rows(plan: &Plan, unit: &str) -> Vec<(String, String)> {
    let mut rows = vec![
        (
            "Nitrous fill mass".to_owned(),
            format!(
                "{:.2} kg (±1σ impulse: {:.2}–{:.2} kg)",
                plan.fill_mass_kg, plan.fill_band_kg[0], plan.fill_band_kg[1]
            ),
        ),
        (
            "Supercharge pressure".to_owned(),
            format!("{:.0} psi", plan.supercharge_psi),
        ),
        (
            "Predicted apogee".to_owned(),
            format!(
                "{} ({} {})",
                altitude_label(plan.apogee_m, unit),
                band_name(plan.apogee_band_confidence),
                band_label(plan.apogee_band_m, unit)
            ),
        ),
        (
            "Total impulse".to_owned(),
            format!(
                "{:.2} ± {:.2} kN·s",
                plan.impulse_ns / 1000.0,
                plan.impulse_sigma_ns / 1000.0
            ),
        ),
        (
            "Rail exit speed".to_owned(),
            format!("{:.1} m/s", plan.rail_exit_mps),
        ),
        ("Max Mach".to_owned(), format!("{:.2}", plan.max_mach)),
        (
            "Time to apogee".to_owned(),
            format!(
                "{:.1} s (burnout {:.1} s)",
                plan.time_to_apogee_s, plan.burnout_s
            ),
        ),
        (
            "Landing drift".to_owned(),
            format!(
                "{:.0} m toward {:.0}°",
                plan.drift_m, plan.drift_bearing_deg
            ),
        ),
        (
            "Max fill / min fill".to_owned(),
            format!(
                "{:.2} kg / {:.2} kg",
                plan.limits.max_fill_kg, plan.limits.min_fill_kg
            ),
        ),
        (
            "Supercharge limit".to_owned(),
            format!(
                "{:.0} psi (N2O vapour pressure {:.0} psi)",
                plan.limits.max_supercharge_psi, plan.limits.vapour_pressure_psi
            ),
        ),
    ];
    if plan.apogee_per_kg_m > 0.0 {
        rows.push((
            "Apogee per kg of fill".to_owned(),
            format!(
                "{:.0} {}/kg",
                to_unit(plan.apogee_per_kg_m, unit),
                if is_feet(unit) { "ft" } else { "m" }
            ),
        ));
    }
    let r = &plan.limits.regulators;
    if r.n2_psi.is_some() || r.n2o_psi.is_some() {
        let v = |x: Option<f64>| x.map_or("not set".to_owned(), |p| format!("{p:.0} psi"));
        rows.push((
            "Regulators".to_owned(),
            format!("N2 {}, N2O {} ({})", v(r.n2_psi), v(r.n2o_psi), r.source),
        ));
        rows.push((
            "Tank pressure capped by".to_owned(),
            match r.supercharge {
                Some(true) => "N2 regulator (supercharged: Supercharge on)",
                Some(false) => "N2O regulator (not supercharged: Supercharge off)",
                None => "N2 regulator (supercharge state not known)",
            }
            .to_owned(),
        ));
    }
    if let Some([lo, hi]) = plan.limits.launch_mass_window_kg {
        rows.push((
            "Launch mass window".to_owned(),
            format!("{lo:.2}–{hi:.2} kg"),
        ));
    }
    if let Some(z) = plan.landing_zone.as_ref() {
        if let Some(l) = z.landing.as_ref() {
            let zone = z
                .landing_ellipse
                .as_ref()
                .map(|e| {
                    format!(
                        "; 95% zone {:.0} × {:.0} m along {:.0}° ({} flights)",
                        2.0 * e.semi_major_m,
                        2.0 * e.semi_minor_m,
                        e.major_bearing_deg,
                        z.samples
                    )
                })
                .unwrap_or_default();
            rows.push((
                "Predicted landing".to_owned(),
                format!(
                    "{}{zone}",
                    crate::geo_position::format_lat_lon(Some((l.lat_deg, l.lon_deg)), 5)
                ),
            ));
        }
    }
    let pressure = plan
        .weather
        .pressure_source
        .as_deref()
        .map(|src| format!(" (pressure: {src})"))
        .unwrap_or_default();
    let hpa = plan
        .weather
        .surface_pressure_pa
        .map_or("standard pressure".to_owned(), |p| {
            format!("{:.0} hPa", p / 100.0)
        });
    let humidity = plan
        .weather
        .relative_humidity_pct
        .map(|h| format!(", {h:.0} % RH"))
        .unwrap_or_default();
    rows.push((
        "Weather used".to_owned(),
        format!(
            "{}, {} — {:.1} °C, {hpa}, wind {:.1} m/s from {:.0}° (gust {:.1})",
            provider_label(&plan.weather.provider),
            age_label(plan.weather_age_s),
            plan.weather.surface_temp_c,
            plan.weather.wind_mps,
            plan.weather.wind_from_deg,
            plan.weather.gust_mps
        ) + &humidity
            + &format!(", {} level(s) aloft", plan.weather.levels.len())
            + &pressure,
    ));
    rows
}

pub(super) fn opt_text(value: Option<f64>) -> String {
    value.map(|v| format!("{v}")).unwrap_or_default()
}

/// A required tank or limit value the station did not send reads "not set".
pub(super) fn limit_placeholder(value: &str, optional: bool) -> &'static str {
    if value.is_empty() && !optional {
        "not set"
    } else {
        ""
    }
}

/// Empty text is None; anything else must be a finite number.
pub(crate) fn parse_optional(text: &str) -> Result<Option<f64>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(Some)
        .ok_or(())
}

/// A fire's name with its local time when the station sends one.
pub(crate) fn fire_name(label: &str, fire_ms: Option<i64>) -> String {
    match fire_ms {
        Some(ms) => format!(
            "{label} · {}",
            crate::telemetry_dashboard::format_timestamp_ms_local_datetime(ms)
        ),
        None => label.to_owned(),
    }
}

/// The fires the fit uses when no selection is saved: a station that marks
/// the most recent fire uses only that one; an older station uses them all.
pub(crate) fn default_fit_ids(fires: &[AvailableFire]) -> Vec<String> {
    let recent: Vec<String> = fires
        .iter()
        .filter(|f| f.most_recent)
        .map(|f| f.id.clone())
        .collect();
    if recent.is_empty() && !fires.iter().any(|f| f.fire_ms.is_some()) {
        fires.iter().map(|f| f.id.clone()).collect()
    } else {
        recent
    }
}

/// Why the fit leaves this record out, in the station's words when it gives them.
pub(crate) fn excluded_reason(fire: &ExcludedFire) -> String {
    let mut text = fire
        .why
        .clone()
        .filter(|w| !w.trim().is_empty())
        .unwrap_or_else(|| match fire.status.as_str() {
            "rejected" => "rejected".into(),
            "pending" => "pending review".into(),
            _ if fire.simulated => "simulated".into(),
            _ if fire.burn_detected == Some(false) => "no burn detected".into(),
            other => other.to_owned(),
        });
    if let Some(reason) = fire
        .reason
        .as_ref()
        .filter(|r| !r.trim().is_empty() && !text.contains(r.as_str()))
    {
        text.push_str(&format!(" ({reason})"));
    }
    if let Some(by) = &fire.reviewed_by {
        text.push_str(&format!(", reviewed by {by}"));
        if let Some(at) = fire.reviewed_ms {
            text.push_str(&format!(
                " {}",
                crate::telemetry_dashboard::format_timestamp_ms_local_datetime(at)
            ));
        }
    }
    text
}
