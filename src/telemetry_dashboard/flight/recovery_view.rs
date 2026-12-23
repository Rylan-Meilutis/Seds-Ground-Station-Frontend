//! After landing: where the rocket came down against what was predicted
//! (GroundStation26 docs/live-prediction.md, "Landing and recovery"). The
//! station's `recovery` block gives the drift from the pad, how far off the
//! pre-flight prediction and the last in-flight estimate were, and the
//! bearing and distance from the ground station. Shown on the Map tab and the
//! Simulator page; nothing here knows the vehicle or the site.
use super::layout::ThemeConfig;
use super::sim_runs::Units;
use dioxus::prelude::*;
use serde_json::Value;

/// "4.30 km at 37°" / "820 m at 112°" in the user's distance units.
pub(in crate::telemetry_dashboard) fn leg_text(v: &Value, units: Units) -> Option<String> {
    let d = v["distance_m"].as_f64()?;
    let b = v["bearing_deg"].as_f64()?;
    Some(format!("{} at {b:.0}°", units.dist_text(d)))
}

/// The card's rows: (label, value, test id), from the station's block.
pub(in crate::telemetry_dashboard) fn recovery_rows(
    r: &Value,
    units: Units,
) -> Vec<(String, String, &'static str)> {
    if !r.is_object() {
        return Vec::new();
    }
    let mut rows = Vec::new();
    if let (Some(lat), Some(lon)) = (
        r["landed"]["lat_deg"].as_f64(),
        r["landed"]["lon_deg"].as_f64(),
    ) {
        let within = r["landed"]["radius_m"]
            .as_f64()
            .map(|m| format!(" (within {})", units.dist_text(m)))
            .unwrap_or_default();
        rows.push((
            "Came down at".into(),
            format!("{lat:.5}, {lon:.5}{within}"),
            "landed",
        ));
    }
    if let Some(t) = leg_text(&r["from_station"], units) {
        let source = r["from_station"]["source"]
            .as_str()
            .unwrap_or("the station");
        rows.push((format!("From {source}"), t, "from-station"));
    }
    if let Some(t) = leg_text(&r["drift_from_pad"], units) {
        rows.push(("Drift from the pad".into(), t, "drift"));
    }
    if let Some(t) = leg_text(&r["preflight"], units) {
        let area = match r["preflight"]["inside_area"].as_bool() {
            Some(true) => ", inside its 95 % area",
            Some(false) => ", outside its 95 % area",
            None => "",
        };
        rows.push((
            "Off the pre-flight prediction".into(),
            format!("{t}{area}"),
            "preflight",
        ));
    }
    if let Some(t) = leg_text(&r["in_flight"], units) {
        rows.push(("Off the last in-flight estimate".into(), t, "in-flight"));
    }
    rows
}

/// The card (nothing before the station has a landed position).
#[component]
pub(in crate::telemetry_dashboard) fn RecoveryCard(theme: ThemeConfig, place: String) -> Element {
    let status = super::simulator_page::STATUS.read().clone();
    let r = status
        .as_ref()
        .map(|s| s["recovery"].clone())
        .unwrap_or(Value::Null);
    let units = Units::of_user();
    let rows = recovery_rows(&r, units);
    if rows.is_empty() {
        return rsx! {};
    }
    let note = r["note"].as_str().unwrap_or("").to_string();
    // On the Map tab the map stays in view: one line, the rest in a closed disclosure.
    let compact = place == "map";
    let headline = rows
        .iter()
        .find(|r| r.2 == "from-station")
        .or_else(|| rows.iter().find(|r| r.2 == "drift"))
        .map(|r| format!("{}: {}", r.0, r.1));
    let body = rsx! {
        // Label and value side by side when both fit, else the value under its label.
        dl { style: "display:grid;gap:4px;margin:0;",
            for (row_key, (label, value, id)) in crate::telemetry_dashboard::list_keys::keyed(rows.clone(), |r: &(String, String, &'static str)| r.2.to_string()) {
                div { key: "{row_key}", style: "display:flex;flex-wrap:wrap;gap:0 12px;min-width:0;",
                    dt { style: "flex:1 1 12rem;min-width:0;color:{theme.text_muted};", "{label}" }
                    dd { "data-recovery-row": "{id}", style: "flex:1 1 12rem;min-width:0;margin:0;font-variant-numeric:tabular-nums;overflow-wrap:anywhere;", "{value}" }
                }
            }
        }
        super::landing_trace_view::LandingTraceTable { trace: r["landing_trace"].clone(), place: format!("recovery_{place}"), units }
        if !note.is_empty() {
            p { style: "margin:0;font-size:0.75rem;color:{theme.text_muted};", "{note}" }
        }
    };
    rsx! {
        section { class: "gs-card", "data-recovery": "{place}",
            style: "display:grid;gap:4px;margin:8px;min-width:0;max-inline-size:36rem;box-sizing:border-box;color:{theme.text_primary};",
            div { style: "display:flex;flex-wrap:wrap;gap:6px;align-items:center;",
                strong { "Recovery" }
                span { class: "gs-badge gs-badge--warn", "Prediction" }
            }
            if compact {
                if let Some(h) = headline.clone() {
                    p { "data-recovery-headline": "", style: "margin:0;font-variant-numeric:tabular-nums;", "{h}" }
                }
                crate::telemetry_dashboard::RememberedDetails { section_id: "flight.recovery.map.details", summary: rsx! { "Where it came down, against the predictions" },
                    div { style: "display:grid;gap:4px;margin-top:4px;", {body} }
                }
            } else {
                {body}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_landing_is_compared_with_each_prediction() {
        let s = crate::backend_contract::fixture("live-prediction/status");
        let rows = recovery_rows(&s["recovery"], Units { metric: true });
        let ids: Vec<&str> = rows.iter().map(|r| r.2).collect();
        assert_eq!(
            ids,
            ["landed", "from-station", "drift", "preflight", "in-flight"]
        );
        assert!(rows[1].0.starts_with("From launch site"), "{rows:?}");
        assert!(
            rows[2].1.ends_with('°') && rows[2].1.contains(" km at "),
            "{rows:?}"
        );
        assert!(rows[3].1.contains("95 % area"), "{rows:?}");
        assert!(recovery_rows(&Value::Null, Units { metric: true }).is_empty());
        // Imperial users get feet and miles.
        let imperial = recovery_rows(&s["recovery"], Units { metric: false });
        assert!(imperial[2].1.contains(" mi at "), "{imperial:?}");
        assert!(imperial[0].1.ends_with(" ft)"), "{imperial:?}");
    }

    #[test]
    fn legs_follow_the_users_distance_units() {
        assert_eq!(
            leg_text(
                &json!({"distance_m": 820.0, "bearing_deg": 112.4}),
                Units { metric: true }
            )
            .as_deref(),
            Some("820 m at 112°")
        );
        assert_eq!(
            leg_text(
                &json!({"distance_m": 4321.0, "bearing_deg": 37.0}),
                Units { metric: true }
            )
            .as_deref(),
            Some("4.32 km at 37°")
        );
        assert_eq!(
            leg_text(
                &json!({"distance_m": 4321.0, "bearing_deg": 37.0}),
                Units { metric: false }
            )
            .as_deref(),
            Some("2.68 mi at 37°")
        );
        assert_eq!(
            leg_text(
                &json!({"distance_m": 100.0, "bearing_deg": 37.0}),
                Units { metric: false }
            )
            .as_deref(),
            Some("328 ft at 37°")
        );
        assert!(leg_text(&json!({"distance_m": 1.0}), Units { metric: true }).is_none());
    }
}
