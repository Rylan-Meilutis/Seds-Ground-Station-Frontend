//! How the landing estimate evolved (GroundStation26 docs/live-prediction.md,
//! "Landing trace"): each estimate as it came, with its error from where the
//! rocket came down once the rocket's GPS fixed it. One table for the
//! Recovery card (`recovery.landing_trace`, `entries` with `t_ms`) and the
//! flight review (`landing_convergence`, `points` with `t_s`). The sources'
//! labels are the station's.
use dioxus::prelude::*;
use serde_json::Value;

/// One row: (time, estimate, position, error).
pub(in crate::telemetry_dashboard) fn trace_rows(
    trace: &Value,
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
                .map(|m| {
                    format!(
                        "{} m",
                        crate::telemetry_dashboard::number_text::grouped(m, 0)
                    )
                })
                .unwrap_or_else(|| "—".into());
            (time, label, pos, err)
        })
        .collect()
}

/// The table, newest last (nothing without entries).
#[component]
pub(in crate::telemetry_dashboard) fn LandingTraceTable(trace: Value, place: String) -> Element {
    let rows = trace_rows(&trace);
    if rows.is_empty() {
        return rsx! {};
    }
    let actual = trace["actual"].is_object();
    let note = trace["note"].as_str().unwrap_or("").to_owned();
    rsx! {
        div { "data-landing-trace": "",
            crate::telemetry_dashboard::RememberedDetails { section_id: "flight.landing_trace.{place}", summary: rsx! { "How the landing estimate evolved ({rows.len()})" },
                if !actual {
                    p { style: "margin:4px 0;font-size:var(--gs-text-sm);color:var(--gs-text-muted);", "Errors show once the rocket's GPS fixes it on the ground." }
                }
                div { style: "overflow-x:auto;max-width:100%;",
                    table { style: "border-collapse:collapse;font-size:var(--gs-text-sm);",
                        thead { tr {
                            th { style: "text-align:left;padding:2px 8px 2px 0;", "Time" }
                            th { style: "text-align:left;padding:2px 8px;", "Estimate" }
                            th { style: "text-align:left;padding:2px 8px;", "Position" }
                            th { style: "text-align:right;padding:2px 0 2px 8px;", "Error" }
                        } }
                        tbody {
                            for (row_key, (time, label, pos, err)) in crate::telemetry_dashboard::list_keys::keyed(rows.clone(), |r: &(String, String, String, String)| format!("{}{}", r.0, r.1)) {
                                tr { key: "{row_key}", "data-landing-trace-row": "",
                                    td { style: "padding:2px 8px 2px 0;white-space:nowrap;font-variant-numeric:tabular-nums;", "{time}" }
                                    td { style: "padding:2px 8px;", "{label}" }
                                    td { style: "padding:2px 8px;white-space:nowrap;font-variant-numeric:tabular-nums;", "{pos}" }
                                    td { style: "padding:2px 0 2px 8px;text-align:right;white-space:nowrap;font-variant-numeric:tabular-nums;", "{err}" }
                                }
                            }
                        }
                    }
                }
                if !note.is_empty() {
                    p { style: "margin:4px 0 0;font-size:12px;color:var(--gs-text-muted);", "{note}" }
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
        let rows = trace_rows(&s["recovery"]["landing_trace"]);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].0, "0 s");
        assert_eq!(rows[3].0, "+770 s");
        assert_eq!(rows[0].1, "Live estimate (measured winds)");
        assert_eq!(rows[0].3, "701 m");
        assert_eq!(rows[3].3, "0 m");
    }

    #[test]
    fn the_review_points_keep_their_own_time() {
        let t = json!({"points": [{"t_s": 12.4, "source": "post_landing", "lat_deg": 31.0, "lon_deg": -102.0}]});
        assert_eq!(
            trace_rows(&t),
            vec![(
                "+12 s".to_owned(),
                "post_landing".to_owned(),
                "31.00000, -102.00000".to_owned(),
                "—".to_owned()
            )]
        );
        assert!(trace_rows(&Value::Null).is_empty());
    }
}
