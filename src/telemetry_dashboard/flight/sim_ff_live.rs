//! The live FlightForge flight on the pad (GroundStation26
//! docs/flightforge-worker.md, "Live flight on the pad"): the station's
//! `flightforge_live` block in the live prediction status. It shows what the
//! newest flight flew (the measured fill, tank pressure and N2O temperature,
//! each with its source), what it predicts, and whether its burn is the
//! in-flight prediction's motor. Everything comes from the station; the
//! setting lives in the Simulator settings.
use super::apogee_band_view::altitude;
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
}

fn state_label(state: &str) -> (&'static str, &'static str) {
    match state {
        "running" => ("Flying now", "gs-badge--info"),
        "ready" => ("Up to date", "gs-badge--ok"),
        "idle" => ("Waiting", "gs-badge--warn"),
        _ => ("Off", ""),
    }
}

pub(in crate::telemetry_dashboard) fn live_ff_text(
    block: &Value,
    unit: &str,
) -> Option<LiveFfText> {
    if !block.is_object() {
        return None;
    }
    let (state, badge) = state_label(block["state"].as_str().unwrap_or("off"));
    let latest = &block["latest"];
    let i = &latest["inputs"];
    let num = |v: &Value, d: usize| v.as_f64().map(|x| format!("{x:.d$}"));
    let inputs = match (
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
        figures.push(("Top speed".to_owned(), format!("{v:.0} m/s")));
    }
    if let (Some(d), Some(b)) = (
        r["landing"]["distance_m"].as_f64(),
        r["landing"]["bearing_deg"].as_f64(),
    ) {
        figures.push((
            "Lands".to_owned(),
            format!("{d:.0} m at {b:.0}° from the pad"),
        ));
    }
    let burn = latest.is_object().then(|| {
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
    })
}

/// The card on the Simulator page (nothing without a station block).
#[component]
pub(in crate::telemetry_dashboard) fn FfLiveCard(block: Value, unit: String) -> Element {
    let Some(t) = live_ff_text(&block, &unit) else {
        return rsx! {};
    };
    rsx! {
        section { class: "gs-card", "data-ff-live": "", style: "display:grid;gap:6px;min-width:0;",
            div { style: "display:flex;flex-wrap:wrap;gap:6px;align-items:center;",
                h3 { style: "margin:0;", "Live FlightForge flight on the pad" }
                span { class: "gs-badge gs-badge--warn", "Simulation" }
                span { class: "gs-badge {t.badge}", "data-ff-live-state": "", "{t.state}" }
            }
            if let Some(r) = t.reason.clone() {
                p { "data-ff-live-reason": "", style: "margin:0;color:var(--gs-text-muted);", "{r}" }
            }
            if let Some(i) = t.inputs.clone() {
                p { style: "margin:0;", "Newest flight: " strong { "{i}" } }
            }
            if t.pending {
                p { style: "margin:0;font-size:12px;color:var(--gs-text-muted);", "The values moved: the next flight flies the newest ones." }
            }
            if !t.figures.is_empty() {
                div { class: "gs26-sim-figures",
                    for (figure_key, (l, v)) in crate::telemetry_dashboard::list_keys::keyed(t.figures.clone(), |f: &(String, String)| f.0.clone()) {
                        div { class: "gs26-sim-figure", key: "{figure_key}", "data-ff-live-figure": "{l}", span { "{l}" } strong { "{v}" } }
                    }
                }
            }
            if let Some(b) = t.burn.clone() {
                p { "data-ff-live-burn": "", style: "margin:0;", "{b}" }
            }
            if let Some(e) = t.error.clone() {
                p { class: "gs-notice gs-notice--warn", style: "margin:0;", "{e}" }
            }
            if !t.sources.is_empty() {
                crate::telemetry_dashboard::RememberedDetails { section_id: "simulator.ff_live.sources", summary: rsx! { "Where the values come from" },
                    ul { style: "margin:4px 0 0;padding-left:18px;font-size:13px;",
                        for (source_key, s) in crate::telemetry_dashboard::list_keys::keyed(t.sources.clone(), |s: &String| s.clone()) { li { key: "{source_key}", "{s}" } }
                    }
                }
            }
            p { style: "margin:0;font-size:12px;color:var(--gs-text-muted);", "Advisory: it changes only the prediction, never a fill target, a setting or a command." }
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
        let t = live_ff_text(&block(), "m").expect("block");
        assert_eq!(t.state, "Up to date");
        assert_eq!(
            t.inputs.as_deref(),
            Some("7.50 kg, 700 psig, 15.0 °C · Station weather (example)")
        );
        assert_eq!(t.figures[0], ("Apogee".to_owned(), "3050 m".to_owned()));
        assert!(t.figures.iter().any(|f| f.0 == "Lands"));
        assert_eq!(
            t.burn.as_deref(),
            Some("Its burn is the in-flight prediction's motor.")
        );
        assert_eq!(t.sources.len(), 3);
    }

    #[test]
    fn off_it_says_where_to_turn_it_on_and_no_block_shows_nothing() {
        let off = json!({"enabled": false, "state": "off", "reason": "Turn on it in the Simulator settings.", "latest": null});
        let t = live_ff_text(&off, "ft").unwrap();
        assert_eq!(t.state, "Off");
        assert!(t.reason.unwrap().contains("Simulator settings"));
        assert!(t.figures.is_empty() && t.burn.is_none() && t.inputs.is_none());
        assert!(live_ff_text(&Value::Null, "m").is_none());
    }
}
