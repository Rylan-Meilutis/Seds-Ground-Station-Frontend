use super::Fire;
use crate::telemetry_dashboard::{
    flight::burn_report_view::{environment_notes, environment_rows, phase_notes, phase_rows},
    format_timestamp_ms_local_datetime, review_details,
};
use dioxus::prelude::*;

fn values<const N: usize>(fields: [(&str, Option<f64>, usize, &str); N]) -> Vec<(String, String)> {
    fields
        .into_iter()
        .filter_map(|(label, value, digits, unit)| {
            value.map(|value| (label.to_owned(), format!("{value:.digits$} {unit}")))
        })
        .collect()
}

pub(super) fn summary(fire: &Fire) -> Element {
    review_details::metrics(values([
        ("Impulse", fire.impulse_ns, 0, "N·s"),
        ("Fill", fire.fill_kg, 2, "kg"),
    ]))
}

pub(super) fn sections(fire: &Fire) -> Element {
    if super::legacy_non_burn(fire) {
        return rsx! { p { class: "gs-lead", "No burn detected" } };
    }
    let fill = values([
        ("Before ignition", fire.fill_before_kg, 2, "kg"),
        ("At ignition", fire.fill_kg, 2, "kg"),
        ("After the burn", fire.fill_after_kg, 2, "kg"),
    ]);
    let pressures = values([
        ("Tank at ignition", fire.tank_psi_at_ignition, 0, "psi"),
        ("Maximum tank pressure", fire.tank_psi_max, 0, "psi"),
        ("Peak chamber pressure", fire.chamber_peak_psi, 0, "psi"),
        ("Supercharge", fire.supercharge_psi, 0, "psi"),
    ]);
    let pressure_notes = match fire.chamber_valid {
        Some(true) => vec!["The chamber pressure reading was valid.".into()],
        Some(false) => vec!["The chamber pressure reading was invalid.".into()],
        None => Vec::new(),
    };
    let thrust = values([
        ("Total impulse", fire.impulse_ns, 0, "N·s"),
        ("Impulse uncertainty", fire.impulse_sigma_ns, 0, "N·s"),
        ("Burn time", fire.burn_time_s, 2, "s"),
        ("Peak thrust", fire.peak_thrust_n, 0, "N"),
    ]);
    let environment = super::Environment {
        ambient_c: fire.environment.ambient_c.or(fire.ambient_c),
        ..fire.environment.clone()
    };
    let mut conditions = values([("Tank temperature", fire.tank_temp_c, 1, "°C")]);
    conditions.extend(environment_rows(&environment));

    let mut review = Vec::new();
    if let Some(source) = match fire.source.as_str() {
        "burn_report" => Some("Burn report"),
        "seed" | "import" | "imported" => Some("Imported record"),
        _ => None,
    } {
        review.push(("Source".into(), source.into()));
    }
    if fire.simulated {
        review.push(("Record type".into(), "Simulation".into()));
    }
    let fit = match fire.in_fit {
        Some(true) => Some("Included"),
        _ if fire.review.exclude_from_fit => Some("Excluded"),
        Some(false) => Some("Not included"),
        None => None,
    };
    if let Some(value) = fit {
        review.push(("Motor fit".into(), value.into()));
    }
    if fire.applied_plan.is_some() {
        review.push(("Applied plan".into(), "Recorded".into()));
    }
    if let Some(name) = &fire.review.reviewed_by {
        review.push(("Reviewed by".into(), name.clone()));
    }
    if let Some(time) = fire.review.reviewed_ms {
        review.push((
            "Reviewed at".into(),
            format_timestamp_ms_local_datetime(time),
        ));
    }
    let mut review_notes = Vec::new();
    if let Some(text) = fire
        .result
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        // A burn report's result is how its recording ended ("Launch clock
        // reset"): a value with its label. Imported records keep free text.
        if fire.source == "burn_report" {
            review.push(("Recording ended".into(), text.to_owned()));
        } else {
            review_notes.push(text.to_owned());
        }
    }
    // Earlier stations stored the rejection reason on the first line of these notes.
    let shown_reason = super::status_reason(fire);
    let stored_reason = fire.review.reason.as_deref().map(super::legacy_review_text);
    review_notes.extend(
        fire.review
            .notes
            .lines()
            .map(super::legacy_review_text)
            .filter(|line| {
                !line.is_empty()
                    && Some(*line) != shown_reason.as_deref()
                    && Some(*line) != stored_reason
            })
            .map(str::to_owned),
    );

    let (received, gaps) =
        crate::telemetry_dashboard::flight::burn_report_view::channels::rows(&fire.channels);
    rsx! {
        {review_details::section("Fill", fill, vec![])}
        {review_details::section("Pressures", pressures, pressure_notes)}
        {review_details::section("Thrust and impulse", thrust, vec![])}
        {review_details::section("Burn phases", phase_rows(fire.phases.as_ref()), phase_notes(fire.phases.as_ref()))}
        {review_details::section("Conditions", conditions, environment_notes(&environment))}
        {review_details::section("Data received", received, gaps)}
        {review_details::section("Review", review, review_notes)}
    }
}
