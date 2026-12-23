//! The live apogee in flight (GroundStation26 docs/live-prediction.md, "Live
//! apogee"): the station's predicted maximum altitude from the newest rocket
//! data, with its 90 % band and its age. Shown on Mission Live, the Map tab
//! and the Dashboard while the station is in flight; the predicted path ahead
//! is the station's `predicted_path` map layer and the programme's trajectory.
//!
//! Always labelled a prediction; once no fresh prediction has come for the
//! station's `stale_after_s` it is shown stale. Nothing here knows the
//! vehicle: values, the band's inputs and the motor's label are the station's.
use super::apogee_band_view::{altitude, band_info, band_suffix, unit_of};
use super::layout::ThemeConfig;
use dioxus::prelude::*;
use serde_json::{Value, json};

/// The card's text, from the status at the station clock `now_ms`.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct LiveApogeeText {
    pub value: String,
    /// " (9 600–10 400 ft, 90 %)".
    pub band: String,
    /// What the prediction rests on now, in a line.
    pub basis: String,
    /// "updated 0.4 s ago" / "no new prediction for 12 s".
    pub age: String,
    pub stale: bool,
    /// The FC's measured maximum, once known.
    pub measured: Option<String>,
    /// The band's (i) text.
    pub info: Option<String>,
    /// How much the prediction moved and why (docs/live-prediction.md,
    /// "Moved and why"): the step's line and the causes since the first
    /// in-flight prediction.
    pub moved: Option<String>,
    pub causes: Vec<String>,
}

/// Signed metres in the unit ("+48 ft").
fn delta(m: f64, unit: &str) -> String {
    let v = if unit == "ft" { m / 0.3048 } else { m };
    format!(
        "{} {unit}",
        crate::telemetry_dashboard::number_text::signed(v, 0)
    )
}

/// The station's `moved` block as text.
fn moved_text(m: &Value, unit: &str) -> (Option<String>, Vec<String>) {
    if !m.is_object() {
        return (None, Vec::new());
    }
    let mut parts = Vec::new();
    if let Some(step) = m["step_m"].as_f64() {
        let why: Vec<&str> = m["step_reasons"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if why.is_empty() {
            parts.push(format!("{} since the last update", delta(step, unit)));
        } else {
            parts.push(format!(
                "{} since the last update ({})",
                delta(step, unit),
                why.join("; ")
            ));
        }
    }
    if let Some(p) = m["since_preflight_m"].as_f64() {
        parts.push(format!(
            "{} against the pre-flight estimate",
            delta(p, unit)
        ));
    }
    let causes = m["causes"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    Some(format!(
                        "{}: {}",
                        c["label"].as_str()?,
                        delta(c["moved_m"].as_f64()?, unit)
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    ((!parts.is_empty()).then(|| parts.join(", ")), causes)
}

fn seconds(s: f64) -> String {
    if s < 10.0 {
        format!("{s:.1} s")
    } else if s < 120.0 {
        format!("{s:.0} s")
    } else {
        format!("{:.0} min", s / 60.0)
    }
}

/// The live apogee while the station is in flight (None otherwise, or before
/// its first in-flight prediction). The age is the station's `created_ms`
/// against `now_ms` (the station clock as this client estimates it), so a
/// quiet link ages it here too; without a clock the station's own `age_s`.
pub(in crate::telemetry_dashboard) fn live_apogee(
    status: &Value,
    now_ms: Option<i64>,
) -> Option<LiveApogeeText> {
    if status["stage_now"] != "in_flight" {
        return None;
    }
    let f = &status["in_flight"];
    let a = &f["apogee"];
    if !a.is_object() || !a["apogee_m_agl"].is_number() {
        return None;
    }
    let unit = unit_of(status);
    let age_s = match (now_ms, f["created_ms"].as_i64()) {
        (Some(now), Some(created)) => (now - created).max(0) as f64 / 1000.0,
        _ => f["age_s"].as_f64().unwrap_or(0.0),
    };
    let stale_after = f["stale_after_s"].as_f64().unwrap_or(3.0);
    let stale = f["stale"] == true || age_s > stale_after;
    let flight = json!({"apogee_band": a["band"]});
    let basis = match a["basis"].as_str() {
        Some("boost") => {
            let motor = a["motor"].as_str().filter(|m| !m.is_empty());
            let measured = a["boost"]["thrust_source"] == "accelerometer";
            match (motor, measured) {
                (Some(m), true) => {
                    format!("Motor burning: {m}, scaled to the measured acceleration")
                }
                (Some(m), false) => format!("Motor burning: {m}"),
                (None, _) => "Motor burning".to_owned(),
            }
        }
        Some("coast") => match a["time_to_apogee_s"].as_f64() {
            Some(t) => format!("Coasting: apogee in {}", seconds(t)),
            None => "Coasting".to_owned(),
        },
        Some("measured") => "Climb over: the highest altitude measured".to_owned(),
        _ => String::new(),
    };
    let (moved, causes) = moved_text(&f["moved"], unit);
    Some(LiveApogeeText {
        moved,
        causes,
        value: altitude(&a["apogee_m_agl"], unit),
        band: band_suffix(&flight, unit),
        basis,
        age: if stale {
            format!("No new prediction for {}", seconds(age_s))
        } else {
            format!("Updated {} ago", seconds(age_s))
        },
        stale,
        measured: f["actual_apogee_m_agl"]
            .as_f64()
            .filter(|v| v.is_finite())
            .map(|_| altitude(&f["actual_apogee_m_agl"], unit)),
        info: band_info(&flight, unit),
    })
}

/// The card; `runtime` mounts the status reader where the page has none.
#[component]
pub(in crate::telemetry_dashboard) fn LiveApogeeCard(
    theme: ThemeConfig,
    place: String,
    #[props(default)] runtime: bool,
) -> Element {
    // Redrawn every second while shown, so the age runs on a quiet link.
    let mut tick = use_signal(|| 0u64);
    use_future(move || async move {
        loop {
            super::sleep_ms(1_000).await;
            *tick.write() += 1;
        }
    });
    let _ = tick.read();
    let status = super::simulator_page::STATUS.read().clone();
    let now = super::station_now_estimate_ms();
    let text = status.as_ref().and_then(|s| live_apogee(s, Some(now)));
    rsx! {
        if runtime {
            super::simulator_page::LivePredictionRuntime {}
        }
        if let Some(t) = text {
            section { class: "gs-card", "data-live-apogee": "{place}", "data-stale": "{t.stale}",
                style: "display:grid;gap:4px;margin:8px;min-width:0;max-inline-size:36rem;box-sizing:border-box;color:{theme.text_primary};",
                div { style: "display:flex;flex-wrap:wrap;gap:6px;align-items:center;",
                    strong { "Predicted apogee" }
                    span { class: "gs-badge gs-badge--warn", "Prediction" }
                    if t.stale {
                        span { class: "gs-badge gs-badge--danger", "data-live-apogee-stale": "", "Stale" }
                    }
                }
                div { "data-live-apogee-value": "", style: if t.stale { "opacity:0.6;" } else { "" },
                    strong { style: "font-size:1.5rem;margin-right:6px;", "{t.value}" }
                    span { "{t.band}" }
                    if let Some(body) = t.info.clone() {
                        span { style: "margin-left:6px;",
                            crate::telemetry_dashboard::info_modal::InfoButton { title: "Apogee band".to_string(), body }
                        }
                    }
                }
                if !t.basis.is_empty() {
                    p { style: "margin:0;color:{theme.text_muted};", "{t.basis}" }
                }
                p { "data-live-apogee-age": "", role: "status", style: "margin:0;color:{theme.text_muted};", "{t.age}" }
                if let Some(m) = t.measured.clone() {
                    p { style: "margin:0;", "Measured apogee (FC): {m}" }
                }
                if let Some(m) = t.moved.clone() {
                    p { "data-live-apogee-moved": "", style: "margin:0;color:{theme.text_muted};", "Moved {m}" }
                }
                if !t.causes.is_empty() {
                    div { "data-live-apogee-causes": "",
                        crate::telemetry_dashboard::RememberedDetails { section_id: "flight.live_apogee.moved_causes", summary: rsx! { "Why it moved since the first in-flight prediction" },
                            ul { style: "margin:4px 0 0;padding-left:18px;",
                                for (cause_key, c) in crate::telemetry_dashboard::list_keys::keyed(t.causes.clone(), |c: &String| c.clone()) {
                                    li { key: "{cause_key}", "{c}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status() -> Value {
        let mut s = crate::backend_contract::fixture("live-prediction/status");
        s["stage_now"] = json!("in_flight");
        s
    }

    #[test]
    fn the_live_apogee_shows_in_flight_with_its_band_and_age() {
        let s = status();
        let created = s["in_flight"]["created_ms"].as_i64().unwrap();
        let t = live_apogee(&s, Some(created + 400)).expect("in flight");
        assert!(t.value.ends_with(" ft"), "{t:?}");
        assert!(t.band.contains("90 %"), "{t:?}");
        assert_eq!(t.age, "Updated 0.4 s ago");
        assert!(!t.stale);
        assert!(t.basis.starts_with("Coasting"), "{t:?}");
        assert!(t.info.is_some());
        // Not in flight: nothing.
        let mut ground = s.clone();
        ground["stage_now"] = json!("post_landing");
        assert!(live_apogee(&ground, Some(created)).is_none());
        // No apogee (an older station): nothing.
        let mut old = s.clone();
        old["in_flight"].as_object_mut().unwrap().remove("apogee");
        assert!(live_apogee(&old, Some(created)).is_none());
    }

    #[test]
    fn a_prediction_with_no_fresh_data_is_stale() {
        let s = status();
        let created = s["in_flight"]["created_ms"].as_i64().unwrap();
        let t = live_apogee(&s, Some(created + 12_000)).unwrap();
        assert!(t.stale);
        assert_eq!(t.age, "No new prediction for 12 s");
        // The station's own flag counts too.
        let mut flagged = s.clone();
        flagged["in_flight"]["stale"] = json!(true);
        assert!(live_apogee(&flagged, Some(created)).unwrap().stale);
        // Without a clock the station's age.
        let mut aged = s.clone();
        aged["in_flight"]["age_s"] = json!(5.0);
        assert!(live_apogee(&aged, None).unwrap().stale);
    }

    #[test]
    fn the_basis_and_units_follow_the_station() {
        let mut s = status();
        s["display_unit"] = json!("m");
        s["in_flight"]["apogee"]["basis"] = json!("boost");
        s["in_flight"]["apogee"]["motor"] = json!("predicted motor for the loaded fill");
        s["in_flight"]["apogee"]["boost"] = json!({"thrust_source": "accelerometer"});
        s["in_flight"]["actual_apogee_m_agl"] = json!(3001.0);
        let t = live_apogee(&s, None).unwrap();
        assert!(t.value.ends_with(" m"));
        assert_eq!(
            t.basis,
            "Motor burning: predicted motor for the loaded fill, scaled to the measured acceleration"
        );
        assert_eq!(t.measured.as_deref(), Some("3,001 m"));
        // Moved and why, in the station's unit.
        assert_eq!(
            t.moved.as_deref(),
            Some(
                "+3 m since the last update (Thrust factor 1.018 → 1.024), −62 m against the pre-flight estimate"
            )
        );
        assert_eq!(t.causes[0], "The measured thrust (accelerometer): +48 m");
        s["in_flight"].as_object_mut().unwrap().remove("moved");
        assert!(live_apogee(&s, None).unwrap().moved.is_none());
        s["in_flight"]["apogee"]["basis"] = json!("measured");
        assert_eq!(
            live_apogee(&s, None).unwrap().basis,
            "Climb over: the highest altitude measured"
        );
    }
}
