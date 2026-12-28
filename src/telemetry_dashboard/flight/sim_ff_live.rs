//! The live FlightForge flight (GroundStation26 docs/flightforge-worker.md,
//! "Live flight"): the station's `flightforge_live` block in the live
//! prediction status. On the pad it shows what the newest flight flew (the
//! measured fill, tank pressure and N2O temperature, each with its source),
//! what it predicts, and whether its burn is the in-flight prediction's
//! motor; in flight and after landing, FlightForge's flight with the measured
//! inputs beside the built-in predictor, each labelled. Everything comes from
//! the station; the setting lives in the Simulator settings.
use super::apogee_band_view::altitude;
use super::sim_runs::Units;
use dioxus::prelude::*;
use serde_json::Value;

/// The card's text from the block (None when the station has no block).
#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct LiveFfText {
    pub state: String,
    pub badge: &'static str,
    pub reason: Option<String>,
    /// "7.50 kg, 700 psig, 15.0 °C · Station weather".
    pub inputs: Option<String>,
    /// Each with its source ("Fill: loaded fill (…)").
    pub sources: Vec<String>,
    /// (label, value).
    pub figures: Vec<(String, String)>,
    pub burn: Option<String>,
    pub error: Option<String>,
    pub pending: bool,
    /// "On the pad", "In flight", "After landing", "Paused".
    pub mode: String,
    /// The worker's share of the computer, in words.
    pub limits: Option<String>,
}

fn state_label(state: &str) -> (&'static str, &'static str) {
    match state {
        "running" => ("Flying now", "gs-badge--info"),
        "ready" => ("Up to date", "gs-badge--ok"),
        "idle" => ("Waiting", "gs-badge--warn"),
        _ => ("Off", ""),
    }
}

/// Altitudes in the station's `unit` (as the rest of the page); distances
/// and speeds in the user's `units` (Map distance units).
pub(in crate::telemetry_dashboard) fn live_ff_text(
    block: &Value,
    unit: &str,
    units: Units,
) -> Option<LiveFfText> {
    if !block.is_object() {
        return None;
    }
    let (state, badge) = state_label(block["state"].as_str().unwrap_or("off"));
    let latest = &block["latest"];
    let i = &latest["inputs"];
    let num = |v: &Value, d: usize| v.as_f64().map(|x| format!("{x:.d$}"));
    let measured = latest["mode"] == "measured";
    let pad_inputs = match (
        num(&i["fill_kg"], 2),
        num(&i["tank_psig"], 0),
        num(&i["tank_c"], 1),
    ) {
        (Some(f), Some(p), Some(t)) => {
            let w = i["weather_label"]
                .as_str()
                .or(i["weather"].as_str())
                .unwrap_or("");
            Some(if w.is_empty() {
                format!("{f} kg, {p} psig, {t} °C")
            } else {
                format!("{f} kg, {p} psig, {t} °C · {w}")
            })
        }
        _ => None,
    };
    let inputs = if measured {
        i["thrust_factor"].as_f64().map(|k| {
            let burnout = i["burnout_s"]
                .as_f64()
                .map(|b| format!(", burnout {b:.2} s"))
                .unwrap_or_default();
            format!(
                "thrust ×{k:.3}{burnout}, {} measured wind layers",
                i["wind_layers"].as_u64().unwrap_or(0)
            )
        })
    } else {
        pad_inputs
    };
    let sources = [
        ("Fill", "fill"),
        ("Tank pressure", "tank_pressure"),
        ("N2O temperature", "tank_temperature"),
    ]
    .iter()
    .filter_map(|(l, k)| Some(format!("{l}: {}", i["sources"][*k].as_str()?)))
    .collect();
    let r = &latest["result"];
    let mut figures = Vec::new();
    if r["apogee_m"].is_number() {
        figures.push(("Apogee".to_owned(), altitude(&r["apogee_m"], unit)));
    }
    if let Some(v) = r["max_speed_m_s"].as_f64() {
        figures.push(("Top speed".to_owned(), units.speed_text(v)));
    }
    if let (Some(d), Some(b)) = (
        r["landing"]["distance_m"].as_f64(),
        r["landing"]["bearing_deg"].as_f64(),
    ) {
        figures.push((
            "Lands".to_owned(),
            format!("{} at {b:.0}° from the pad", units.dist_text(d)),
        ));
    }
    let c = &latest["comparison"];
    if measured && c.is_object() {
        if c["builtin"]["apogee_m"].is_number() {
            figures.push((
                "Built-in predictor's apogee".to_owned(),
                altitude(&c["builtin"]["apogee_m"], unit),
            ));
        }
        if let Some(d) = c["apogee_difference_m"].as_f64() {
            let d = if unit == "ft" { d / 0.3048 } else { d };
            figures.push((
                "FlightForge minus built-in".to_owned(),
                format!(
                    "{} {unit}",
                    crate::telemetry_dashboard::number_text::signed(d, 0)
                ),
            ));
        }
        if let (Some(d), Some(b)) = (
            c["landing_apart"]["distance_m"].as_f64(),
            c["landing_apart"]["bearing_deg"].as_f64(),
        ) {
            figures.push((
                "Landings apart".to_owned(),
                format!("{} at {b:.0}°", units.dist_text(d)),
            ));
        }
    }
    let burn = (latest.is_object() && !measured).then(|| {
        if latest["used_for_burn"] == true {
            "Its burn is the in-flight prediction's motor.".to_owned()
        } else {
            "Its burn is not used: the values moved or the station left the pad.".to_owned()
        }
    });
    Some(LiveFfText {
        state: state.to_owned(),
        badge,
        reason: block["reason"].as_str().map(str::to_owned),
        inputs,
        sources,
        figures,
        burn: burn.filter(|_| latest["state"] == "finished"),
        error: latest["error"].as_str().map(str::to_owned),
        pending: block["pending"] == true,
        mode: match block["mode"].as_str() {
            Some("in_flight") => "In flight",
            Some("landed") => "After landing",
            Some("paused") => "Paused",
            _ => "On the pad",
        }
        .to_owned(),
        limits: block["limits"]["nice"].as_i64().map(|n| {
            format!("FlightForge runs at the lowest priority (nice {n}) on one processor core.")
        }),
    })
}

/// The card on the Simulator page (nothing without a station block).
#[component]
pub(in crate::telemetry_dashboard) fn FfLiveCard(block: Value, unit: String) -> Element {
    let Some(t) = live_ff_text(&block, &unit, Units::of_user()) else {
        return rsx! {};
    };
    rsx! {
        section { class: "gs-card gs26-scaled-card", "data-ff-live": "", style: "display:grid;gap:6px;min-width:0;",
            div { style: "display:flex;flex-wrap:wrap;gap:6px;align-items:center;",
                h3 { style: "margin:0;", "Live FlightForge flight" }
                span { class: "gs-badge", "data-ff-live-mode": "", "{t.mode}" }
                span { class: "gs-badge gs-badge--warn", "Simulation" }
                span { class: "gs-badge {t.badge}", "data-ff-live-state": "", "{t.state}" }
            }
            if let Some(r) = t.reason.clone() {
                p { "data-ff-live-reason": "", class: "gs26-card-body", style: "color:var(--gs-text-muted);", "{r}" }
            }
            if let Some(i) = t.inputs.clone() {
                p { class: "gs26-card-headline", "data-ff-live-headline": "", "Newest flight: " strong { "{i}" } }
            }
            if t.pending {
                p { class: "gs26-card-note", "The values moved: the next flight flies the newest ones." }
            }
            if !t.figures.is_empty() {
                crate::telemetry_dashboard::KeyValueTiles {
                    for (figure_key, (l, v)) in crate::telemetry_dashboard::list_keys::keyed(t.figures.clone(), |f: &(String, String)| f.0.clone()) {
                        crate::telemetry_dashboard::KvTile { key: "{figure_key}", "data-ff-live-figure": "{l}", label: l, value: v }
                    }
                }
            }
            if let Some(b) = t.burn.clone() {
                p { "data-ff-live-burn": "", class: "gs26-card-body", "{b}" }
            }
            if let Some(e) = t.error.clone() {
                p { class: "gs-notice gs-notice--warn", style: "margin:0;", "{e}" }
            }
            if !t.sources.is_empty() {
                crate::telemetry_dashboard::RememberedDetails { section_id: "simulator.ff_live.sources", summary_style: "font-size:0.875rem;", summary: rsx! { "Where the values come from" },
                    ul { class: "gs26-card-body", style: "margin:4px 0 0;padding-left:18px;",
                        for (source_key, s) in crate::telemetry_dashboard::list_keys::keyed(t.sources.clone(), |s: &String| s.clone()) { li { key: "{source_key}", "{s}" } }
                    }
                }
            }
            if let Some(l) = t.limits.clone() {
                p { class: "gs26-card-note", "{l}" }
            }
            p { class: "gs26-card-note", "Advisory: it changes only the prediction, never a fill target, a setting or a command." }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn block() -> Value {
        crate::backend_contract::fixture("live-prediction/status")["flightforge_live"].clone()
    }

    #[test]
    fn the_newest_flight_shows_its_values_result_and_burn() {
        let t = live_ff_text(&block(), "m", Units { metric: true }).expect("block");
        assert_eq!(t.state, "Up to date");
        assert_eq!(
            t.inputs.as_deref(),
            Some("7.50 kg, 700 psig, 15.0 °C · Station weather (example)")
        );
        assert_eq!(t.figures[0], ("Apogee".to_owned(), "3,050 m".to_owned()));
        assert!(t.figures.iter().any(|f| f.0 == "Lands"));
        assert_eq!(
            t.burn.as_deref(),
            Some("Its burn is the in-flight prediction's motor.")
        );
        assert_eq!(t.sources.len(), 3);
        assert_eq!(t.mode, "On the pad");
        assert!(t.limits.unwrap().contains("nice 19"));
    }

    #[test]
    fn in_flight_flightforge_is_shown_beside_the_built_in_predictor() {
        let mut b = block();
        b["mode"] = json!("in_flight");
        b["latest"] = json!({"mode": "measured", "state": "finished", "inputs": {"thrust_factor": 1.024, "burnout_s": 6.2, "wind_layers": 3},
            "result": {"apogee_m": 3100.0}, "comparison": {"builtin": {"apogee_m": 3000.0}, "apogee_difference_m": 100.0,
            "landing_apart": {"distance_m": 140.0, "bearing_deg": 75.0}}});
        let t = live_ff_text(&b, "m", Units { metric: true }).unwrap();
        assert_eq!(t.mode, "In flight");
        assert_eq!(
            t.inputs.as_deref(),
            Some("thrust ×1.024, burnout 6.20 s, 3 measured wind layers")
        );
        let f: Vec<(&str, &str)> = t
            .figures
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        assert_eq!(
            f,
            vec![
                ("Apogee", "3,100 m"),
                ("Built-in predictor's apogee", "3,000 m"),
                ("FlightForge minus built-in", "+100 m"),
                ("Landings apart", "140 m at 75°")
            ]
        );
        assert!(t.burn.is_none(), "no pad burn line in flight");
        // Distances follow the user's units; altitudes the station's.
        let t = live_ff_text(&b, "ft", Units { metric: false }).unwrap();
        let apart = t.figures.iter().find(|f| f.0 == "Landings apart").unwrap();
        assert_eq!(apart.1, "459 ft at 75°");
        assert_eq!(t.figures[0].1, "10,171 ft");
    }

    #[test]
    fn off_it_says_where_to_turn_it_on_and_no_block_shows_nothing() {
        let off = json!({"enabled": false, "state": "off", "reason": "Turn on it in the Simulator settings.", "latest": null});
        let t = live_ff_text(&off, "ft", Units { metric: false }).unwrap();
        assert_eq!(t.state, "Off");
        assert!(t.reason.unwrap().contains("Simulator settings"));
        assert!(t.figures.is_empty() && t.burn.is_none() && t.inputs.is_none());
        assert!(live_ff_text(&Value::Null, "m", Units { metric: true }).is_none());
    }
}
