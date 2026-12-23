//! How the landing estimate evolved (GroundStation26 docs/live-prediction.md,
//! "Landing trace"): each estimate as it came, with its error from where the
//! rocket came down once the rocket's GPS fixed it. One table for the
//! Recovery card (`recovery.landing_trace`, `entries` with `t_ms`) and the
//! flight review (`landing_convergence`, `points` with `t_s`). The sources'
//! labels are the station's.
use super::sim_runs::Units;
use dioxus::prelude::*;
use serde_json::Value;

/// One row: (time, estimate, position, error).
pub(in crate::telemetry_dashboard) fn trace_rows(
    trace: &Value,
    units: Units,
) -> Vec<(String, String, String, String)> {
    let list = trace["entries"].as_array().or(trace["points"].as_array());
    let Some(list) = list else {
        return Vec::new();
    };
    let first = list.iter().find_map(|e| e["t_ms"].as_i64());
    list.iter()
        .map(|e| {
            let t = e["t_s"]
                .as_f64()
                .or_else(|| Some((e["t_ms"].as_i64()? - first?) as f64 / 1000.0));
            let time = t
                .map(|t| {
                    format!(
                        "{} s",
                        crate::telemetry_dashboard::number_text::signed(t, 0)
                    )
                })
                .unwrap_or_else(|| "—".into());
            let label = e["label"]
                .as_str()
                .or(e["source"].as_str())
                .unwrap_or("")
                .to_owned();
            let pos = match (e["lat_deg"].as_f64(), e["lon_deg"].as_f64()) {
                (Some(a), Some(b)) => format!("{a:.5}, {b:.5}"),
                _ => "—".into(),
            };
            let err = e["error_m"]
                .as_f64()
                .map(|m| units.dist_text(m))
                .unwrap_or_else(|| "—".into());
            (time, label, pos, err)
        })
        .collect()
}

/// The table, newest last (nothing without entries).
#[component]
pub(in crate::telemetry_dashboard) fn LandingTraceTable(
    trace: Value,
    place: String,
    units: Units,
) -> Element {
    let rows = trace_rows(&trace, units);
    if rows.is_empty() {
        return rsx! {};
    }
    let actual = trace["actual"].is_object();
    let note = trace["note"].as_str().unwrap_or("").to_owned();
    rsx! {
        div { "data-landing-trace": "",
            crate::telemetry_dashboard::RememberedDetails { section_id: "flight.landing_trace.{place}", summary: rsx! { "How the landing estimate evolved ({rows.len()})" },
                if !actual {
                    p { style: "margin:4px 0;font-size:0.8125rem;color:var(--gs-text-muted);", "Errors show once the rocket's GPS fixes it on the ground." }
                }
                // One estimate per row; it wraps to two lines when narrow (time and
                // estimate, then position and error), so nothing scrolls sideways.
                div { role: "list", style: "display:grid;gap:6px;font-size:0.8125rem;margin-top:4px;",
                    for (row_key, (time, label, pos, err)) in crate::telemetry_dashboard::list_keys::keyed(rows.clone(), |r: &(String, String, String, String)| format!("{}{}", r.0, r.1)) {
                        div { key: "{row_key}", role: "listitem", "data-landing-trace-row": "",
                            style: "display:flex;flex-wrap:wrap;gap:0 12px;align-items:baseline;min-width:0;",
                            span { style: "white-space:nowrap;font-variant-numeric:tabular-nums;", "{time}" }
                            span { style: "flex:1 1 12rem;min-width:0;", "{label}" }
                            span { style: "white-space:nowrap;font-variant-numeric:tabular-nums;color:var(--gs-text-muted);", "{pos}" }
                            if err != "—" {
                                span { "data-landing-trace-error": "", style: "white-space:nowrap;font-variant-numeric:tabular-nums;margin-left:auto;", "Error {err}" }
                            }
                        }
                    }
                }
                if !note.is_empty() {
                    p { style: "margin:4px 0 0;font-size:0.75rem;color:var(--gs-text-muted);", "{note}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_recovery_trace_is_timed_from_its_first_estimate() {
        let s = crate::backend_contract::fixture("live-prediction/status");
        let rows = trace_rows(&s["recovery"]["landing_trace"], Units { metric: true });
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].0, "0 s");
        assert_eq!(rows[3].0, "+770 s");
        assert_eq!(rows[0].1, "Live estimate (measured winds)");
        assert_eq!(rows[0].3, "701 m");
        assert_eq!(rows[3].3, "0 m");
        let feet = trace_rows(&s["recovery"]["landing_trace"], Units { metric: false });
        assert_eq!(feet[0].3, "0.44 mi");
    }

    #[test]
    fn the_review_points_keep_their_own_time() {
        let t = json!({"points": [{"t_s": 12.4, "source": "post_landing", "lat_deg": 31.0, "lon_deg": -102.0}]});
        assert_eq!(
            trace_rows(&t, Units { metric: true }),
            vec![(
                "+12 s".to_owned(),
                "post_landing".to_owned(),
                "31.00000, -102.00000".to_owned(),
                "—".to_owned()
            )]
        );
        assert!(trace_rows(&Value::Null, Units { metric: true }).is_empty());
    }
}
