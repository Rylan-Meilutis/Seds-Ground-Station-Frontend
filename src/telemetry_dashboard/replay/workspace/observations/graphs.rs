//! Plots accept absolute network milliseconds from this recording. Only the
//! coordinates of the drawing are scaled. Displayed observations come from the archive.
use crate::telemetry_dashboard::dashboard_messages::{
    format_timestamp_ms_clock, format_timestamp_ms_local_datetime,
};
use crate::telemetry_dashboard::graph_readout::{
    GraphReadout, PlotBox, ReadoutPoint, ReadoutSeries, ReadoutSource, StaticReadout, XFormat,
    plot_rect,
};
use dioxus::prelude::*;
use serde_json::Value;
use std::fmt::Write;

#[derive(Clone, PartialEq)]
struct Trace {
    label: String,
    unit: String,
    source: String,
    simulated: bool,
    line: String,
    low: f64,
    high: f64,
    points: Vec<(i64, Option<f64>)>,
    /// The drawn samples, for the graph readout (plot fractions and values).
    marks: Vec<ReadoutPoint>,
    /// Built once with the trace, so playback frames never rebuild it.
    readout: ReadoutSource,
    issue: Option<&'static str>,
}

fn position(at: i64, start: i64, end: i64) -> f64 {
    if start == end {
        return 500.0;
    }
    (i128::from(at) - i128::from(start)) as f64 / (i128::from(end) - i128::from(start)) as f64
        * 1000.0
}

fn points(doc: &Value, start: i64, end: i64) -> Result<Vec<(i64, Option<f64>)>, &'static str> {
    let mut result = Vec::new();
    let mut prior = None;
    let rows = doc.as_array().ok_or("No timestamped points were saved.")?;
    for row in rows {
        let pair = row
            .as_array()
            .filter(|p| p.len() == 2)
            .ok_or("The saved time or value is unavailable.")?;
        let time = pair[0]
            .as_i64()
            .ok_or("The saved network time is unavailable.")?;
        let value = if pair[1].is_null() {
            None
        } else {
            Some(
                pair[1]
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or("The saved value is unreadable.")?,
            )
        };
        if let Some((t, v)) = prior {
            if time < t || (time == t && value != v) {
                return Err("Recorded time is ambiguous for this series.");
            }
            if time == t {
                continue;
            }
        }
        prior = Some((time, value));
        if (start..=end).contains(&time) {
            result.push((time, value));
        }
    }
    if !result.iter().any(|(_, v)| v.is_some()) {
        return Err("No samples in the recording interval.");
    }
    Ok(result)
}

fn prepare(doc: &Value, thrust: bool, start: i64, end: i64) -> Trace {
    let text = |name: &str| doc[name].as_str().unwrap_or_default().trim().to_string();
    let mut trace = Trace {
        label: if thrust {
            "Thrust".into()
        } else {
            text("label")
        },
        unit: if thrust { "N".into() } else { text("unit") },
        source: text("source"),
        simulated: doc["simulated"].as_bool() == Some(true),
        line: String::new(),
        low: 0.0,
        high: 0.0,
        points: vec![],
        marks: vec![],
        readout: ReadoutSource::of(StaticReadout {
            x_label: String::new(),
            x_format: XFormat::Clock(super::super::timeline::clock_label),
            series: vec![],
        }),
        issue: None,
    };
    if trace.label.is_empty() {
        trace.label = "Unnamed saved series".into();
    }
    match points(&doc["points"], start, end) {
        Err(issue) => trace.issue = Some(issue),
        Ok(rows) => {
            let mut values = rows.iter().filter_map(|(_, v)| *v);
            if let Some(first) = values.next() {
                (trace.low, trace.high) =
                    values.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v)));
            }
            // Normalising first also handles finite extremes either side of zero.
            let bound = trace.low.abs().max(trace.high.abs());
            let mut gap = true;
            for (t, v) in &rows {
                let Some(v) = v else {
                    gap = true;
                    continue;
                };
                let x = position(*t, start, end);
                let y = if trace.low == trace.high {
                    50.0
                } else {
                    96.0 - 92.0 * (v / bound - trace.low / bound)
                        / (trace.high / bound - trace.low / bound)
                };
                if gap {
                    // A round, zero-length segment keeps an isolated sample visible.
                    let _ = write!(trace.line, "M{x:.3} {y:.3}h0 ");
                } else {
                    let _ = write!(trace.line, "L{x:.3} {y:.3} ");
                }
                gap = false;
                trace.marks.push(ReadoutPoint {
                    fx: x / 1000.0,
                    fy: y / 100.0,
                    x: *t as f64,
                    y: *v,
                });
            }
            trace.points = rows;
        }
    }
    trace.readout = readout(&trace);
    trace
}

fn series(overlay: &Value) -> impl Iterator<Item = (&Value, bool)> {
    let thrust = overlay.get("thrust").filter(|t| t.is_object());
    let others = overlay["series"].as_array().into_iter().flatten();
    thrust
        .into_iter()
        .map(|doc| (doc, true))
        .chain(others.map(|doc| (doc, false)))
}

pub(in super::super) fn has_recorded_graphs(overlay: &Value, start: i64, end: i64) -> bool {
    series(overlay).any(|(doc, _)| points(&doc["points"], start, end).is_ok())
}

fn recorded(overlay: &Value, start: i64, end: i64) -> Vec<Trace> {
    series(overlay)
        .map(|(doc, thrust)| prepare(doc, thrust, start, end))
        .collect()
}

/// The readout for one recorded graph: its own drawn samples, read on the Replay clock
/// (network time to the millisecond, like the workspace's cursor).
fn readout(trace: &Trace) -> ReadoutSource {
    ReadoutSource::of(StaticReadout {
        x_label: "Network time".to_string(),
        x_format: XFormat::Clock(super::super::timeline::clock_label),
        series: vec![ReadoutSeries {
            points: trace.marks.clone(),
            ..ReadoutSeries::new(trace.label.clone(), &trace.unit, "var(--gs-accent)")
        }],
    })
}

fn value_at(trace: &Trace, at: i64) -> String {
    match trace.points.binary_search_by_key(&at, |(t, _)| *t) {
        Ok(index) => trace.points[index]
            .1
            .map(|v| {
                format!("{} {}", display_value(v), trace.unit)
                    .trim_end()
                    .to_string()
            })
            .unwrap_or_else(|| "No sample at this time".into()),
        Err(i)
            if i > 0
                && i < trace.points.len()
                && trace.points[i - 1].1.is_some()
                && trace.points[i].1.is_some() =>
        {
            "Between recorded samples".into()
        }
        _ => "No sample at this time".into(),
    }
}

fn display_value(value: f64) -> String {
    if value != 0.0 && !(0.001..1_000_000.0).contains(&value.abs()) {
        format!("{value:e}")
    } else {
        value.to_string()
    }
}

fn axis_number(value: f64) -> String {
    if value != 0.0 && !(0.001..1_000_000.0).contains(&value.abs()) {
        format!("{value:.2e}")
    } else {
        let number = format!("{value:.3}");
        number.trim_end_matches('0').trim_end_matches('.').into()
    }
}

fn tick_labels(start: i64, end: i64) -> (String, String) {
    let start_date = format_timestamp_ms_local_datetime(start);
    let end_date = format_timestamp_ms_local_datetime(end);
    if start_date.split_whitespace().next() != end_date.split_whitespace().next() {
        return (start_date, end_date);
    }
    (
        format_timestamp_ms_clock(start),
        format_timestamp_ms_clock(end),
    )
}

#[component]
pub(super) fn RecordedGraphs(
    overlay: Value,
    start_ms: Option<i64>,
    end_ms: Option<i64>,
    at_ms: i64,
) -> Element {
    let zoom = crate::telemetry_dashboard::graph_zoom::use_zoom_view();
    let traces = use_memo(use_reactive(
        (&overlay, &start_ms, &end_ms),
        |(doc, start, end)| match (start, end) {
            (Some(start), Some(end)) if end >= start => recorded(&doc, start, end),
            _ => Vec::new(),
        },
    ));
    let (Some(start), Some(end)) = (start_ms, end_ms) else {
        return rsx! {p{class:"gs-empty",role:"status","Recording time bounds are unavailable."}};
    };
    if end < start {
        return rsx! {p{class:"gs-empty",role:"status","Recording time is ambiguous."}};
    }
    let data = traces.read();
    let cursor = position(at_ms, start, end);
    // The recorded graphs share the recording's clock: they zoom and pan together. The drawing
    // is stretched to the visible part (its lines keep their width), so playback frames never
    // rebuild the traces.
    let domain = (start as f64, end.max(start + 1) as f64);
    let (shown_start, shown_end) = zoom.visible(domain);
    let span = domain.1 - domain.0;
    let (low, high) = (
        (shown_start - domain.0) / span,
        (shown_end - domain.0) / span,
    );
    let stretch = crate::telemetry_dashboard::graph_zoom::stretch(
        (low, high),
        PlotBox::new(0.0, 0.0, 1000.0, 100.0),
    );
    let (first_tick, last_tick) = tick_labels(shown_start.round() as i64, shown_end.round() as i64);
    rsx! {
        if data.is_empty(){p{class:"gs-empty",role:"status","No saved graph series for this recording."}}
        for (chart_key, trace) in crate::telemetry_dashboard::list_keys::keyed(data.iter(), |v|v.label.clone()){
            figure{key:"{chart_key}","data-replay-chart":"{trace.label}",
                figcaption {
                    div {class:"gs26-replay-plot-heading",
                        strong {"{trace.label}" if !trace.unit.is_empty() {" ({trace.unit})"}}
                        if trace.issue.is_none(){span {"data-replay-chart-value":"",{value_at(trace,at_ms)}}}
                    }
                    if !trace.source.is_empty(){small{"{trace.source}"}}
                    if trace.simulated {span{class:"gs-badge","SIMULATED"}}
                }
                if let Some(issue)=trace.issue {p{class:"gs-empty",role:"status","{issue}"}}
                else{
                    div {class:"gs26-replay-plot",
                        div {class:"gs26-replay-plot-range",aria_label:"Value axis",
                            span {{axis_number(trace.high)}}
                            if trace.low!=trace.high {span {{axis_number(trace.low)}}}
                        }
                        div {class:"gs26-readout-host",
                        svg {view_box:"0 0 1000 100",preserve_aspect_ratio:"none",role:"img",
                            "aria-label":"{trace.label} against recorded network time",
                            {plot_rect(PlotBox::new(0.0, 0.0, 1000.0, 100.0))}
                            path{d:"M0 99H1000 M0 95V100 M500 95V100 M1000 95V100",fill:"none",stroke:"currentColor",vector_effect:"non-scaling-stroke"}
                            g { transform: "{stretch}",
                            path{d:"{trace.line}",fill:"none",stroke:"var(--gs-accent)",stroke_width:"2",
                                stroke_linecap:"round",stroke_linejoin:"round",vector_effect:"non-scaling-stroke"}
                            if (start..=end).contains(&at_ms) {
                                line{"data-replay-chart-cursor":"{at_ms}",x1:"{cursor}",x2:"{cursor}",y1:"0",y2:"100",
                                    stroke:"currentColor",stroke_dasharray:"4 3",vector_effect:"non-scaling-stroke"}
                            }
                            }
                        }
                        GraphReadout { source: trace.readout.within((low, high)) }
                        crate::telemetry_dashboard::graph_zoom::GraphZoom { link: "replay.recorded", label: trace.label.clone(), view: zoom, domain }
                        }
                        div{class:"gs26-replay-plot-ticks",aria_label:"Recorded network time ticks",
                            span{"{first_tick}"}
                            if end>start {span{"{last_tick}"}}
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
    use serde_json::json;

    #[test]
    fn a_report_view_requires_a_drawable_sample_in_the_recording_interval() {
        for (overlay, expected) in [
            (json!({"thrust":{"points":[]}}), false),
            (json!({"series":[{"points":[[10,null],[12,null]]}]}), false),
            (json!({"thrust":{"points":[[9,1],[15,2]]}}), false),
            (json!({"series":[{"points":[[12,1],[11,2]]}]}), false),
            (json!({"thrust":{"points":[[11,0]]}}), true),
            (
                json!({"thrust":{"points":[]}, "series":[{"points":[[12,0]]}]}),
                true,
            ),
        ] {
            assert_eq!(has_recorded_graphs(&overlay, 10, 14), expected);
            let rendered = recorded(&overlay, 10, 14);
            assert_eq!(
                rendered.iter().any(|trace| !trace.line.is_empty()),
                expected
            );
        }
    }

    #[test]
    fn shared_cursor_reports_measured_points_and_explicit_gaps() {
        let t = prepare(
            &json!({"label":"Desk lamp","unit":"lx","source":"Light meter",
            "points":[[1,0],[2,4],[2,4],[3,null],[5,7],[7,0]]}),
            false,
            0,
            9,
        );
        assert_eq!(t.issue, None);
        assert_eq!(t.points.len(), 5);
        assert_eq!(t.line.matches('M').count(), 2);
        assert_eq!(value_at(&t, 1), "0 lx");
        assert_eq!(value_at(&t, 2), "4 lx");
        for at in [0, 3, 4, 8] {
            assert_eq!(value_at(&t, at), "No sample at this time");
        }
        assert_eq!(value_at(&t, 6), "Between recorded samples");
        assert_eq!(value_at(&t, 5), "7 lx");
    }

    #[test]
    fn graph_readout_snaps_to_recorded_samples_and_skips_gaps() {
        let t = prepare(
            &json!({"label":"Ox tank","unit":"psi","points":[[1700000000000_i64,612.5],[1700000001000_i64,null],[1700000004000_i64,640.25]]}),
            false,
            1_700_000_000_000,
            1_700_000_004_000,
        );
        // The Replay clock needs the app's clock setting (a running app); read the same samples
        // with a plain formatter here.
        let ReadoutSource::Static(readout) = &t.readout else {
            panic!("a recorded graph reads its own samples");
        };
        assert_eq!(
            readout.x_format,
            XFormat::Clock(super::super::super::timeline::clock_label)
        );
        let plain = StaticReadout {
            x_format: XFormat::Clock(|ms| format!("t{ms}")),
            ..readout.as_ref().clone()
        };
        // The gap is not a sample: near it, the readout snaps to a recorded value.
        let hit = plain.hit(0.3).expect("a sample");
        assert_eq!(hit.rows[0].value, "612.5 psi");
        assert_eq!(hit.x, "t1700000000000");
        let hit = plain.hit(0.9).expect("a sample");
        assert_eq!(hit.rows[0].value, "640.25 psi");
        assert_eq!(hit.x_label, "Network time");
        assert!((hit.rows[0].fx - 1.0).abs() < 1e-9);
    }

    #[test]
    fn unmapped_or_conflicting_time_never_becomes_a_trace() {
        for data in [
            json!([[1001, 1], [1000, 2]]),
            json!([[1000, 2], [1000, 3]]),
            json!([[1000, null], [1000, 3]]),
            json!([[0.25, 1], [1.5, 2]]),
            json!([[1, 1], [2, 2]]),
            json!([[1000, "unknown"]]),
        ] {
            let trace = prepare(
                &json!({"label":"Garden light","points":data}),
                false,
                1000,
                1010,
            );
            assert!(trace.issue.is_some());
            assert!(trace.line.is_empty());
        }
    }

    #[test]
    fn isolated_samples_constant_series_and_extreme_scales_have_finite_coordinates() {
        let isolated = prepare(
            &json!({"points":[[10,null],[12,3],[14,null]]}),
            false,
            10,
            14,
        );
        assert!(isolated.line.contains("M500.000 50.000h0"));
        let values =
            json!({"series":[{"label":"Signed reading","points":[[0,-1.7e308],[1,1.7e308]]}]});
        let traces = recorded(&values, 0, 1);
        assert_eq!(traces.len(), 1);
        assert!(!traces[0].line.contains("NaN") && !traces[0].line.contains("inf"));
        assert_eq!(position(0, i64::MIN, i64::MAX), 500.0);
        assert_eq!(position(17, 17, 17), 500.0);
    }
}
