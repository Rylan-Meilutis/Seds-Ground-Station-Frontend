//! Readable sections for measurements already present in a saved report.
use super::{
    Environment, Phases, Report, impulse_text, over_range_row, pt_source_name, trace_source_name,
};
use crate::telemetry_dashboard::review_details;
use dioxus::prelude::*;

type Rows = Vec<(String, String)>;
pub(super) type Section = (&'static str, Rows, Vec<String>);

fn reading(rows: &mut Rows, label: &str, value: Option<f64>, digits: usize, unit: &str) {
    if let Some(v) = value {
        rows.push((
            label.into(),
            format!("{v:.digits$} {unit}").trim_end().into(),
        ));
    }
}

fn named(rows: &mut Rows, label: &str, value: &str) {
    if !value.trim().is_empty() {
        rows.push((label.into(), value.replace('_', " ")));
    }
}

pub(crate) fn phase_rows(phases: Option<&Phases>) -> Rows {
    let mut rows = Vec::new();
    let Some(p) = phases else { return rows };
    if let Some(time) = p.transition_s {
        let uncertainty = p
            .transition_sigma_s
            .map(|v| format!(" ± {v:.2} s"))
            .unwrap_or_default();
        rows.push((
            "Liquid to vapour".into(),
            format!("T{time:+.2} s{uncertainty}"),
        ));
        named(&mut rows, "Transition confidence", &p.confidence_label);
        reading(
            &mut rows,
            "Tank pressure at transition",
            p.tank_psi_at_transition,
            0,
            "psi",
        );
    }
    reading(&mut rows, "Total burn time", p.total_burn_s, 2, "s");
    reading(&mut rows, "Liquid burn time", p.liquid_burn_s, 2, "s");
    reading(&mut rows, "Vapour burn time", p.vapor_burn_s, 2, "s");
    reading(&mut rows, "Liquid impulse", p.liquid_impulse_ns, 0, "N·s");
    reading(&mut rows, "Vapour impulse", p.vapor_impulse_ns, 0, "N·s");
    reading(
        &mut rows,
        "Liquid share of impulse",
        p.liquid_impulse_fraction.map(|f| f * 100.0),
        0,
        "%",
    );
    reading(
        &mut rows,
        "Average liquid thrust",
        p.liquid_avg_thrust_n,
        0,
        "N",
    );
    reading(
        &mut rows,
        "Average vapour thrust",
        p.vapor_avg_thrust_n,
        0,
        "N",
    );
    if let Some(t) = p.tank_empty_s {
        rows.push(("Tank empty".into(), format!("T{t:+.2} s")));
    }
    rows
}

pub(crate) fn phase_notes(phases: Option<&Phases>) -> Vec<String> {
    let Some(p) = phases else { return Vec::new() };
    let mut notes: Vec<String> = p
        .notes
        .iter()
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .collect();
    let channels: Vec<_> = p
        .evidence
        .iter()
        .filter(|e| e.used && !e.channel.trim().is_empty())
        .map(|e| e.channel.replace('_', " "))
        .collect();
    if p.transition_s.is_some() && !channels.is_empty() {
        notes.push(format!("Transition based on {}.", channels.join(" and ")));
    }
    notes
}

pub(crate) fn environment_rows(e: &Environment) -> Rows {
    let mut rows = Vec::new();
    reading(
        &mut rows,
        "Nitrous oxide at ignition",
        e.n2o_temp_c,
        1,
        "°C",
    );
    reading(&mut rows, "Ambient temperature", e.ambient_c, 1, "°C");
    reading(
        &mut rows,
        "Ambient pressure",
        e.ambient_pa.map(|p| p / 1000.0),
        1,
        "kPa",
    );
    rows
}

pub(crate) fn environment_notes(e: &Environment) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(source) = e
        .n2o_temp_source
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        notes.push(format!(
            "Nitrous oxide temperature source: {}.",
            source.replace('_', " ")
        ));
    }
    if let Some(source) = e.ambient_source.as_deref().filter(|s| !s.trim().is_empty()) {
        notes.push(format!(
            "Ambient conditions source: {}.",
            source.replace('_', " ")
        ));
    }
    notes
}

/// The second peak unit is a display conversion of the supplied force.
pub(crate) fn summary_metrics(r: &Report) -> Rows {
    let mut rows = Vec::new();
    if r.summary.burn_detected == Some(false) {
        return rows;
    }
    // A recording that ends in the burn (or a thrust cell beyond its range)
    // gives lower bounds: the station says so with `impulse_lower_bound` and
    // `incomplete`.
    let at_least = |yes: bool| if yes { "≥ " } else { "" };
    let cut = r.incomplete.is_some();
    if let Some(n) = r.summary.peak_thrust_n {
        rows.push((
            "Peak thrust".into(),
            format!(
                "{}{n:.0} N ({:.1} kgf)",
                at_least(cut || r.impulse_lower_bound),
                n / 9.80665
            ),
        ));
    }
    if r.summary.total_impulse_ns.is_some() {
        rows.push(("Total impulse".into(), impulse_text(r)));
    }
    if let Some(s) = r.summary.burn_time_s {
        rows.push(("Burn time".into(), format!("{}{s:.2} s", at_least(cut))));
    }
    reading(
        &mut rows,
        "Fill at ignition",
        r.fill_at_ignition_kg.or(r.environment.fill_kg),
        2,
        "kg",
    );
    reading(&mut rows, "Specific impulse (Isp)", r.isp_s, 0, "s");
    rows
}

fn fill(r: &Report) -> Section {
    let mut rows = Vec::new();
    reading(&mut rows, "Fill after burn", r.fill_after_kg, 2, "kg");
    reading(
        &mut rows,
        "Propellant consumed",
        r.propellant_consumed_kg,
        2,
        "kg",
    );
    reading(&mut rows, "Oxidizer consumed", r.oxidizer_kg, 2, "kg");
    reading(&mut rows, "Fuel consumed", r.fuel_kg, 2, "kg");
    reading(&mut rows, "Oxidizer to fuel ratio", r.of_ratio, 2, "");
    let mut notes = Vec::new();
    if r.kg50_absent {
        notes.push("No KG50 reading. The report uses KG1000 alone for thrust.".into());
    }
    if r.of_ratio.is_some() {
        notes.push("The ratio counts all loaded nitrous oxide as expelled.".into());
    }
    ("Fill", rows, notes)
}

fn pressure_source(
    rows: &mut Rows,
    notes: &mut Vec<String>,
    name: &str,
    source: &str,
    secondary: Option<&str>,
    reason: &str,
) {
    for (label, value) in [
        (format!("{name} pressure source"), Some(source)),
        (format!("{name} secondary source"), secondary),
    ] {
        if let Some(value) = value.filter(|s| *s != "none") {
            named(rows, &label, pt_source_name(value));
        }
    }
    if !reason.trim().is_empty() {
        notes.push(reason.into());
    }
}

fn pressures(r: &Report) -> Section {
    let mut rows = Vec::new();
    let mut notes = Vec::new();
    reading(
        &mut rows,
        "Tank pressure at ignition",
        r.tank_psi_at_ignition
            .or(r.environment.tank_psi_at_ignition),
        0,
        "psi",
    );
    reading(&mut rows, "Peak tank pressure", r.tank_psi_max, 0, "psi");
    reading(&mut rows, "Final tank pressure", r.tank_psi_end, 0, "psi");
    if let Some(c) = r.chamber.as_ref().filter(|c| c.valid) {
        reading(&mut rows, "Peak chamber pressure", c.peak_psi, 0, "psi");
        reading(&mut rows, "Mean chamber pressure", c.mean_psi, 0, "psi");
    }
    if let Some(t) = &r.tank_pressure_source {
        pressure_source(
            &mut rows,
            &mut notes,
            "Tank",
            &t.source,
            t.secondary.as_deref(),
            &t.reason,
        );
    }
    if let Some(c) = &r.chamber_pressure_source {
        pressure_source(
            &mut rows,
            &mut notes,
            "Chamber",
            &c.source,
            c.secondary.as_deref(),
            &c.reason,
        );
    }
    ("Pressures", rows, notes)
}

fn thrust(r: &Report) -> Section {
    let mut rows = Vec::new();
    reading(&mut rows, "Average thrust", r.average_thrust_n, 0, "N");
    rows.extend(over_range_row(r));
    let mut notes = Vec::new();
    if r.summary.burn_time_s.is_some() {
        notes.push("Burn time is measured at 5% of peak thrust.".into());
    }
    if r.impulse_lower_bound && r.over_range_gap_s > 0.0 {
        notes.push(
            "Total impulse is a lower bound because a thrust load cell exceeded its range.".into(),
        );
    } else if r.impulse_lower_bound {
        // Another reason (a recording that ends in the burn, readings above
        // the cell's rating): the station's notes on this report name it.
        notes.push(
            "Total impulse is a lower bound; the station's notes on this report say why.".into(),
        );
    } else if r.over_range_gap_s > 0.0 {
        notes.push("The thrust data gap occurred when a load cell exceeded its range.".into());
    }
    ("Thrust & impulse", rows, notes)
}

fn sources(r: &Report) -> Section {
    let mut rows = Vec::new();
    let c = &r.coverage;
    for (label, supplied, count) in [
        ("DAQ SD file", c.daq_sd, c.daq_rows),
        ("Station telemetry", c.gs_telemetry, c.gs_rows),
        ("HTFP SD file", c.htfp_sd, c.htfp_rows),
        ("HTFP live stream", c.htfp_live, c.htfp_live_rows),
    ] {
        let value = match (supplied, count) {
            (Some(false), _) | (None, None) => continue,
            (_, Some(1)) => "1 row".into(),
            (_, Some(count)) => format!("{count} rows"),
            (Some(true), None) => "Available".into(),
        };
        rows.push((label.into(), value));
    }
    let t = &r.trace_sources;
    for (label, codes) in [
        ("KG1000 source", &t.kg1000),
        ("KG50 source", &t.kg50),
        ("Tank trace source", &t.tank),
        ("Chamber trace source", &t.chamber),
    ] {
        let names: Vec<_> = codes
            .iter()
            .filter(|s| !s.trim().is_empty())
            .map(|s| trace_source_name(s))
            .collect();
        named(&mut rows, label, &names.join(", "));
    }
    ("Measurement sources", rows, Vec::new())
}

pub(super) fn sections(r: &Report) -> Vec<Section> {
    if r.summary.burn_detected == Some(false) {
        return Vec::new();
    }
    [
        fill(r),
        pressures(r),
        thrust(r),
        (
            "Burn phases",
            phase_rows(r.phases.as_ref()),
            phase_notes(r.phases.as_ref()),
        ),
        (
            "Environment",
            environment_rows(&r.environment),
            environment_notes(&r.environment),
        ),
        sources(r),
        {
            let (rows, notes) = super::channels::rows(&r.channels);
            ("Data received", rows, notes)
        },
    ]
    .into_iter()
    .filter(|(_, rows, notes)| !rows.is_empty() || !notes.is_empty())
    .collect()
}

pub(super) fn render_sections(sections: Vec<Section>) -> Element {
    use crate::telemetry_dashboard::list_keys;
    rsx! {
        for (section_key, (title, rows, notes)) in list_keys::keyed(sections, |(title, _, _)| title.to_string()) {
            div { key: "{section_key}",
                {review_details::section(title, rows, notes)}
            }
        }
    }
}

pub(crate) fn report_sections(r: &Report) -> Element {
    render_sections(sections(r))
}

pub(super) fn review_notes(r: &Report) -> Vec<String> {
    let mut notes = Vec::new();
    if r.summary.status == "provisional" {
        notes.push("Provisional: computed from the station's telemetry only. It is recomputed when the DAQ SD launch file arrives.".into());
    }
    if r.summary.simulated {
        notes.push("Simulated data: excluded from the motor fit by default.".into());
    }
    if r.archive_id.as_ref().is_some_and(|id| !id.is_empty()) {
        notes.push("See the fire in Fire archive.".into());
    }
    notes
}
