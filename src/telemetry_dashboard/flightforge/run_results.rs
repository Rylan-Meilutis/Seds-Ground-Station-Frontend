//! Read-only figures and time series shared by individual and compared runs.
use crate::telemetry_dashboard::graph_readout::{
    GraphReadout, PlotBox, ReadoutPoint, ReadoutSeries, ReadoutSource, StaticReadout, XFormat,
    plot_rect,
};
use std::collections::BTreeMap;

use dioxus::prelude::*;
use gs_sim_core::api::{Description, Figure, Graph, Output, Series};
use gs_sim_core::form;

use super::run_units::{DisplayUnit, NO_ABSOLUTE, NO_GAUGE, compact};
use crate::telemetry_dashboard::list_keys;

pub(super) fn figure_text(output: Option<&Output>, figure: &Figure, metric: bool) -> String {
    let unit = DisplayUnit::new(&figure.unit, metric);
    let digits = output
        .filter(|output| output.unit == figure.unit && unit.label == figure.unit)
        .map(|output| output.digits);
    let render = |value| unit.value_text(value, digits);
    let value = figure
        .value
        .map(render)
        .unwrap_or_else(|| "No result".into());
    match (figure.low, figure.high) {
        (Some(low), Some(high)) => format!("{value} · Range {} to {}", render(low), render(high)),
        (Some(low), None) => format!("{value} · Lower bound {}", render(low)),
        (None, Some(high)) => format!("{value} · Upper bound {}", render(high)),
        (None, None) => value,
    }
}

pub(super) fn figure_value(
    output: Option<&Output>,
    figure: &Figure,
    key: bool,
    metric: bool,
) -> Element {
    let text = figure_text(output, figure, metric);
    rsx! {
        if figure.unit == "psia" {
            div { class: "gs-disabled-reason", "{NO_GAUGE}" }
            small { "{text}" }
        } else {
            if key { strong { "{text}" } } else { "{text}" }
            if figure.unit == "psig" { div { small { "{NO_ABSOLUTE}" } } }
        }
    }
}

pub(super) fn figures(
    about: &Description,
    results: &BTreeMap<String, Figure>,
    metric: bool,
) -> Element {
    let described = about.outputs.iter().filter_map(|output| {
        Some((
            output.name.as_str(),
            output.label.as_str(),
            Some(output),
            results.get(&output.name)?,
        ))
    });
    let additional = results
        .iter()
        .filter(|(id, _)| {
            !about
                .outputs
                .iter()
                .any(|output| output.name == id.as_str())
        })
        .map(|(id, figure)| {
            (
                id.as_str(),
                figure.label.as_deref().unwrap_or(id),
                None,
                figure,
            )
        });
    let rows = described.chain(additional).collect::<Vec<_>>();
    rsx! {
        section { class: "gs-card",
            header { class: "gs-section-header", h3 { "Results" } }
            if rows.is_empty() {
                p { class: "gs-empty", "No figures in this run." }
            } else {
                dl {
                    for (figure_key, (_, label, output, figure)) in list_keys::keyed(rows, |row| row.0.to_owned()) {
                        div { key: "{figure_key}", class: "gs-form-row",
                            dt { "{label}" }
                            dd { {figure_value(output, figure, output.is_some_and(|output| output.key), metric)} }
                        }
                    }
                }
            }
        }
    }
}

type GraphSeries = BTreeMap<String, Result<Series, String>>;

pub(super) fn graphs(
    about: &Description,
    kind: &str,
    series: &GraphSeries,
    metric: bool,
) -> Element {
    comparison_graphs(about, kind, &[("", series)], metric)
}

pub(super) fn comparison_graphs(
    about: &Description,
    kind: &str,
    datasets: &[(&str, &GraphSeries)],
    metric: bool,
) -> Element {
    let unsupported = about
        .kinds
        .iter()
        .find(|candidate| candidate.id == kind)
        .into_iter()
        .flat_map(|kind| &kind.graphs)
        .filter_map(|id| {
            about
                .graphs
                .iter()
                .find(|graph| graph.id == *id && graph.kind != "lines")
        });
    rsx! {
        for (missing_key, graph) in list_keys::keyed(unsupported, |graph| graph.id.clone()) {
            p { key: "{missing_key}", class: "gs-notice gs-notice--warn", "The graph “{graph.label}” needs a newer app." }
        }
        for (graph_key, graph) in list_keys::keyed(form::graphs(about, kind), |graph| graph.id.clone()) {
            section { key: "{graph_key}", class: "gs-card",
                header { class: "gs-section-header", h3 { "{graph.label}" } }
                {series_chart(graph, datasets, metric)}
            }
        }
    }
}

#[derive(Clone, PartialEq)]
struct Curve {
    id: String,
    label: String,
    points: Vec<Option<(f64, f64)>>,
}

const STROKES: [&str; 4] = [
    "var(--gs-accent)",
    "var(--gs-warn-text)",
    "var(--gs-ok-text)",
    "var(--gs-text)",
];
const DASHES: [&str; 4] = ["none", "6 3", "2 2", "6 3 2 3"];

fn series_chart(graph: &Graph, datasets: &[(&str, &GraphSeries)], metric: bool) -> Element {
    // A newer worker may return a different unit for one column. Only lines in the
    // same display unit can share the vertical axis.
    let mut by_unit = BTreeMap::<String, Vec<Curve>>::new();
    let mut problems = Vec::new();
    let mut pending = false;
    for (dataset, (name, readings)) in datasets.iter().enumerate() {
        let Some(reading) = readings.get(&graph.id) else {
            pending = true;
            continue;
        };
        let series = match reading {
            Ok(series) => series,
            Err(reason) => {
                problems.push((dataset, reason.as_str()));
                continue;
            }
        };
        for column in &graph.columns {
            let Some(samples) = series.columns.get(&column.name) else {
                continue;
            };
            let unit = DisplayUnit::new(&samples.unit, metric);
            let points = series
                .time_s
                .iter()
                .zip(&samples.values)
                .map(|(time, value)| {
                    let value = unit.display((*value)?);
                    (time.is_finite() && value.is_finite()).then_some((*time, value))
                })
                .collect::<Vec<_>>();
            if points.iter().any(Option::is_some) {
                let label = if name.is_empty() {
                    column.label.clone()
                } else {
                    format!("{name} · {}", column.label)
                };
                by_unit
                    .entry(unit.label.to_owned())
                    .or_default()
                    .push(Curve {
                        id: format!("{dataset}-{}", column.name),
                        label,
                        points,
                    });
            }
        }
    }
    rsx! {
        for (problem_key, (_, reason)) in list_keys::keyed(&problems, |row| row.0.to_string()) {
            p { key: "{problem_key}", class: "gs-notice gs-notice--warn", "{reason}" }
        }
        if pending {
            p { class: "gs-lead", role: "status", "Loading curves…" }
        } else if by_unit.is_empty() && problems.is_empty() {
            p { class: "gs-empty", "No samples in this graph." }
        }
        for (unit_key, (unit, curves)) in list_keys::keyed(by_unit, |(unit, _)| unit.clone()) {
            div { key: "{unit_key}",
                if unit == "psia" { p { class: "gs-disabled-reason", "{NO_GAUGE}" } }
                CurvesPlot { label: graph.label.clone(), unit: unit.clone(), curves: curves.clone() }
                if unit == "psig" { small { "{NO_ABSOLUTE}" } }
            }
        }
    }
}

/// One graph's curves in one display unit. All of a run's graphs share its simulation time:
/// they zoom and pan together.
#[component]
fn CurvesPlot(label: String, unit: String, curves: Vec<Curve>) -> Element {
    let (label, unit, curves) = (label.as_str(), unit.as_str(), curves.as_slice());
    let points = curves
        .iter()
        .flat_map(|curve| curve.points.iter().flatten());
    let bounds = points.fold(
        (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ),
        |(x0, x1, y0, y1), &(x, y)| (x0.min(x), x1.max(x), y0.min(y), y1.max(y)),
    );
    let (d0, d1, y0, y1) = bounds;
    let zoom = crate::telemetry_dashboard::graph_zoom::use_zoom_view();
    let (x0, x1) = if d0 < d1 {
        zoom.visible((d0, d1))
    } else {
        (d0, d1)
    };
    let bounds = (x0, x1, y0, y1);
    let start = DisplayUnit::new("s", true).value_text(x0, None);
    let end = DisplayUnit::new("s", true).value_text(x1, None);
    let extent = format!("{} to {} {unit}", compact(y0), compact(y1));
    let readout = ReadoutSource::of(StaticReadout {
        x_label: "Time".to_string(),
        x_format: XFormat::Seconds,
        series: curves
            .iter()
            .enumerate()
            .map(|(index, curve)| ReadoutSeries {
                points: curve
                    .points
                    .iter()
                    .flatten()
                    .map(|&(x, y)| {
                        let (px, py) = curve_point((x, y), bounds);
                        let (fx, fy) = READOUT_PLOT.fraction(px, py);
                        ReadoutPoint { fx, fy, x, y }
                    })
                    .collect(),
                ..ReadoutSeries::new(curve.label.clone(), unit, STROKES[index % STROKES.len()])
            })
            .collect(),
    });
    rsx! {
        div { class: "gs26-readout-host",
        svg { view_box: "0 0 300 100", width: "100%", role: "img", style: "display:block;",
            "aria-label": "{label}, {extent}, {start} to {end}",
            {plot_rect(READOUT_PLOT)}
            {zoom.clip(READOUT_PLOT)}
            path { d: "M1 1V99H299", fill: "none", stroke: "var(--gs-line)" }
            for (curve_key, (index, curve)) in list_keys::keyed(curves.iter().enumerate(), |(_, curve)| curve.id.clone()) {
                path { key: "{curve_key}", d: curve_path(&curve.points, bounds), fill: "none", clip_path: "{zoom.clip_url()}",
                    stroke: STROKES[index % STROKES.len()], stroke_dasharray: DASHES[index % DASHES.len()],
                    stroke_linecap: "round",
                }
            }
        }
        GraphReadout { source: readout }
        if d0 < d1 {
            crate::telemetry_dashboard::graph_zoom::GraphZoom { link: "flightforge:time", label: label.to_string(), view: zoom, domain: (d0, d1) }
        }
        }
        if unit == "psia" { small { "{extent} · {start} to {end}" } }
        else { p { class: "gs-lead", "{extent} · {start} to {end}" } }
        ul {
            for (legend_key, (index, curve)) in list_keys::keyed(curves.iter().enumerate(), |(_, curve)| curve.id.clone()) {
                li { key: "{legend_key}",
                    svg { view_box: "0 0 24 8", width: "24", height: "8", "aria-hidden": "true",
                        path { d: "M0 4H24", stroke: STROKES[index % STROKES.len()], stroke_dasharray: DASHES[index % DASHES.len()] }
                    }
                    " {curve.label}"
                }
            }
        }
    }
}

/// The plotted area of the 300 x 100 view box (`curve_point`).
const READOUT_PLOT: PlotBox = PlotBox {
    left: 1.0,
    top: 1.0,
    width: 298.0,
    height: 98.0,
};

/// A sample's place in the 300 x 100 view box.
fn curve_point((x, y): (f64, f64), (x0, x1, y0, y1): (f64, f64, f64, f64)) -> (f64, f64) {
    let fraction = |value: f64, low: f64, high: f64| {
        if low == high {
            0.5
        } else if (high - low).is_infinite() {
            (value / 2.0 - low / 2.0) / (high / 2.0 - low / 2.0)
        } else {
            (value - low) / (high - low)
        }
    };
    (
        1.0 + 298.0 * fraction(x, x0, x1),
        99.0 - 98.0 * fraction(y, y0, y1),
    )
}

fn curve_path(points: &[Option<(f64, f64)>], bounds: (f64, f64, f64, f64)) -> String {
    use std::fmt::Write;
    let mut path = String::new();
    let mut connected = false;
    for point in points {
        let Some(point) = point else {
            connected = false;
            continue;
        };
        let (x, y) = curve_point(*point, bounds);
        if connected {
            let _ = write!(path, "L{x:.2} {y:.2}");
        } else {
            // A segment containing just one recorded sample stays visible.
            let _ = write!(path, "M{x:.2} {y:.2}l0 0");
        }
        connected = true;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_estimate_keeps_its_reported_interval() {
        let figure: Figure = serde_json::from_value(serde_json::json!({
            "unit":"ms","value":null,"low":500,"high":1250
        }))
        .unwrap();
        assert_eq!(
            figure_text(None, &figure, true),
            "No result · Range 0.5 s to 1.25 s"
        );
    }

    #[test]
    fn absolute_pressure_remains_secondary_without_a_station_reference() {
        fn fixture() -> Element {
            let description = Description::default();
            let sample =
                serde_json::from_value(serde_json::json!({"unit":"psia","value":7})).unwrap();
            let results = BTreeMap::from([("sample".into(), sample)]);
            let curves = [Curve {
                id: "example".into(),
                label: "Sample".into(),
                points: vec![Some((0.0, 7.0))],
            }];
            rsx! {
                {figures(&description, &results, true)}
                CurvesPlot { label: "Sample".to_string(), unit: "psia".to_string(), curves: curves.to_vec() }
            }
        }
        let mut dom = VirtualDom::new(fixture);
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        let gauge = html
            .find("Gauge pressure unavailable.")
            .expect("missing gauge state");
        let absolute = html
            .find("<small>7 psia</small>")
            .expect("missing secondary pressure");
        assert!(gauge < absolute);
        assert!(html.contains("<small>7 to 7 psia"));
        assert!(!html.contains("7 psig"));
    }

    #[test]
    fn a_gap_or_an_isolated_sample_starts_a_new_segment() {
        let points = [Some((0.0, 2.0)), None, Some((2.0, 2.0))];
        assert_eq!(
            curve_path(&points, (0.0, 2.0, 2.0, 2.0)),
            "M1.00 50.00l0 0M299.00 50.00l0 0"
        );
    }
}
