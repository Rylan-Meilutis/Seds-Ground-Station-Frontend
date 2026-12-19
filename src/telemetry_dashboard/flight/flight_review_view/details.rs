use super::{Event, FlightSummary, MotorView, RecordingReview};
use crate::telemetry_dashboard::review_details;
use dioxus::prelude::*;

type Rows = Vec<(String, String)>;

pub(super) fn empty_motor(m: &MotorView) -> bool {
    m.report.as_ref().is_none_or(|r| r == &Default::default())
        && m.predicted
            .as_ref()
            .is_none_or(|p| p == &Default::default())
        && m.series == Default::default()
        && m.reason.as_ref().is_none_or(|s| s.trim().is_empty())
        && m.report_origin.trim().is_empty()
}

/// A burn with recorded load-cell samples: what the oscillation review needs.
pub(super) fn has_burn(r: &RecordingReview) -> bool {
    r.motor.as_ref().is_some_and(|m| {
        m.report
            .as_ref()
            .is_some_and(|rep| rep.summary.burn_detected != Some(false))
            && (!m.series.kg1000_kg.is_empty() || !m.series.kg50_kg.is_empty())
    })
}

pub(super) fn empty_flight(f: &FlightSummary) -> bool {
    f == &FlightSummary {
        simulated: f.simulated,
        ..Default::default()
    }
}

pub(super) fn chart_title(title: &str, source: &str) -> String {
    let source = source.trim();
    if source.is_empty() {
        title.into()
    } else {
        format!("{title} ({})", source.replace('_', " "))
    }
}

pub(super) fn review_mode(label: &str, mode: Option<&str>) -> String {
    if !label.trim().is_empty() {
        return label.trim().into();
    }
    match mode {
        Some("normal") => "Normal",
        Some("hitl") => "HITL",
        Some("test_fire") => "Test fire",
        _ => "",
    }
    .into()
}

pub(super) fn recording_caption(review: &RecordingReview) -> String {
    let mode = review_mode(&review.mode_label, review.mode.as_deref());
    let source = match review.source_kind.as_str() {
        "capture" => "Capture",
        "recording" => "Recording",
        "rolling" => "Rolling recording",
        "merge_sd" => "Merged recording",
        "fire" => "Fire recording",
        _ => "",
    };
    let mut parts = Vec::<&str>::new();
    for value in [review.label.trim(), mode.as_str(), source] {
        if !value.is_empty() && !parts.iter().any(|part| part.eq_ignore_ascii_case(value)) {
            parts.push(value);
        }
    }
    parts.join(" · ")
}

fn number(rows: &mut Rows, label: &str, value: Option<f64>, digits: usize, unit: &str) {
    if let Some(value) = value.filter(|v| v.is_finite()) {
        let value = format!("{value:.digits$} {unit}").trim_end().to_owned();
        rows.push((label.into(), value));
    }
}

fn text(rows: &mut Rows, label: &str, value: &str) {
    let value = value.trim();
    if !value.is_empty() && value != "—" {
        rows.push((label.into(), value.replace('_', " ")));
    }
}

fn elapsed(flight: &FlightSummary, time: Option<i64>) -> Rows {
    let mut rows = vec![];
    for (label, origin) in [
        ("Time from T-0", flight.t0_ms),
        ("Time from launch", flight.launch_accepted_ms),
    ] {
        if let (Some(time), Some(origin)) = (time, origin) {
            let seconds = (i128::from(time) - i128::from(origin)) as f64 / 1000.0;
            rows.push((label.into(), format!("{seconds:+.1} s")));
        }
    }
    rows
}

pub(super) fn prediction_details(motor: &MotorView) -> Element {
    let Some(p) = motor.predicted.as_ref() else {
        return rsx! {};
    };
    let mut rows = vec![];
    number(&mut rows, "Predicted impulse", p.total_impulse_ns, 0, "N·s");
    number(
        &mut rows,
        "Prediction uncertainty",
        p.impulse_sigma_ns,
        0,
        "N·s",
    );
    if let (Some(measured), Some(predicted)) = (
        motor
            .report
            .as_ref()
            .and_then(|r| r.summary.total_impulse_ns),
        p.total_impulse_ns.filter(|v| *v > 0.0),
    ) {
        // Keep the existing comparison with the supplied prediction.
        rows.push((
            "Measured difference".into(),
            format!("{:+.1} %", (measured / predicted - 1.0) * 100.0),
        ));
    }
    review_details::section("Prediction", rows, vec![])
}

pub(super) fn flight_details(f: &FlightSummary) -> Element {
    let mut metrics = vec![];
    number(
        &mut metrics,
        "Apogee",
        f.apogee.as_ref().and_then(|p| p.value),
        0,
        "m",
    );
    number(
        &mut metrics,
        "Max velocity",
        f.max_velocity.as_ref().and_then(|p| p.value),
        0,
        "m/s",
    );
    number(&mut metrics, "Total flight time", f.flight_time_s, 1, "s");

    let mut altitude = vec![];
    if let Some(p) = &f.apogee {
        text(&mut altitude, "Apogee source", &p.source);
        altitude.extend(elapsed(f, p.t_ms));
    }
    for p in &f.altitude_maxima {
        let name = p.source.replace('_', " ");
        let label = if name.is_empty() {
            "Maximum altitude".into()
        } else {
            format!("Max {name}")
        };
        number(&mut altitude, &label, p.value, 0, "m");
    }
    number(
        &mut altitude,
        "FC-reported apogee",
        f.fc_reported_apogee_m,
        0,
        "m",
    );
    number(&mut altitude, "Time to apogee", f.time_to_apogee_s, 1, "s");
    if f.time_to_apogee_s.is_some() {
        text(&mut altitude, "Time reference", &f.time_to_apogee_from);
    }
    let mut motion = vec![];
    number(&mut motion, "Mach", f.max_mach, 2, "");
    number(
        &mut motion,
        "Max acceleration",
        f.max_acceleration.as_ref().and_then(|p| p.value),
        0,
        "m/s²",
    );
    number(
        &mut motion,
        "Max acceleration in g",
        f.max_acceleration_g,
        1,
        "g",
    );
    number(
        &mut motion,
        "Drogue descent rate",
        f.descent_rate_drogue_mps,
        1,
        "m/s",
    );
    number(
        &mut motion,
        "Main descent rate",
        f.descent_rate_main_mps,
        1,
        "m/s",
    );

    let mut landing = vec![];
    if let Some(t) = f.landed_ms {
        landing.extend(elapsed(f, Some(t)));
        text(&mut landing, "Touchdown source", &f.landed_source);
    }
    if let Some(coords) = f.landing.as_ref().and_then(|p| p.lat.zip(p.lon)) {
        text(
            &mut landing,
            "Landing (GPS)",
            &crate::geo_position::format_lat_lon(Some(coords), 5),
        );
        number(
            &mut landing,
            "Distance from pad",
            f.landing_distance_m,
            0,
            "m",
        );
        number(&mut landing, "Bearing", f.landing_bearing_deg, 0, "°");
    }
    rsx! {
        {review_details::metrics(metrics)}
        {review_details::section("Altitude", altitude, vec![])}
        {review_details::section("Motion", motion, vec![])}
        for (title, deployment) in [("Drogue deploy", &f.drogue), ("Main / reefing deploy", &f.main)] {
            if let Some(d) = deployment {
                {
                    let mut rows = elapsed(f, d.t_ms);
                    number(&mut rows, "Altitude", d.altitude_m, 0, "m");
                    text(&mut rows, "Source", &d.evidence);
                    let notes = if d.dry_run { vec!["DRY-RUN: not fired".into()] } else { vec![] };
                    review_details::section(title, rows, notes)
                }
            }
        }
        {review_details::section("Landing", landing, vec![])}
    }
}

pub(super) fn event_details(event: &Event) -> Element {
    let mut rows = vec![];
    number(&mut rows, "Time from T-0", event.t_plus_s, 1, "s");
    number(&mut rows, "Time from launch", event.t_launch_s, 1, "s");
    number(&mut rows, "Altitude", event.altitude_m, 0, "m");
    text(&mut rows, "Source", &event.source);
    if rows.is_empty() {
        return review_details::section("Event", vec![], vec![event.name.clone()]);
    }
    review_details::section(&event.name, rows, vec![])
}
