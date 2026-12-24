use super::super::flight_review_view::{RecordingReview, RecordingReviewView};
use super::*;
use crate::backend_contract::{decode, fixture};

const METRIC: super::super::sim_runs::Units = super::super::sim_runs::Units { metric: true };
const IMPERIAL: super::super::sim_runs::Units = super::super::sim_runs::Units { metric: false };

#[test]
fn sparse_stage_keeps_supplied_values_and_notes_without_internal_names() {
    let a = PredictionAccuracy {
        kind: "flight".into(),
        status: "compared".into(),
        columns: vec![Column {
            id: "sample_key".into(),
            label: "Sample size".into(),
            unit: "m".into(),
        }],
        stages: vec![StageRow {
            label: "Saved sample".into(),
            detail: "The observer added a note.".into(),
            metrics: vec![Metric {
                id: "sample_key".into(),
                predicted: Some(0.0),
                unit: "m".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let page = render(a);
    assert!(page.contains("Sample size") && page.contains("The observer added a note."));
    assert!(!page.contains("sample_key") && !page.contains("—"));
    assert!(!page.contains("actual not recorded") && !page.contains(">Recorded (UTC)<"));
}

fn render_review(review: RecordingReview) -> String {
    let mut dom = VirtualDom::new_with_props(
        |r: RecordingReview| rsx! { RecordingReviewView { theme: ThemeConfig::default(), review: Some(Ok(r)), on_close: None } },
        review,
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

fn render(a: PredictionAccuracy) -> String {
    let mut dom = VirtualDom::new_with_props(
        |a: PredictionAccuracy| rsx! { PredictionAccuracySection { accuracy: a, theme: ThemeConfig::default() } },
        a,
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

fn flight_fixture() -> PredictionAccuracy {
    let review: RecordingReview = decode("flight-review/prediction-accuracy");
    review
        .prediction_accuracy
        .expect("the whole review carries it")
}

#[test]
fn the_station_review_renders_its_stages_chart_and_landing_plot() {
    let review: RecordingReview = decode("flight-review/prediction-accuracy");
    let a = review.prediction_accuracy.clone().unwrap();
    assert_eq!((a.kind.as_str(), a.status.as_str()), ("flight", "compared"));
    let page = render_review(review);
    assert!(
        page.contains("data-prediction-accuracy=\"flight\""),
        "{page}"
    );
    assert!(page.contains("data-accuracy-status=\"compared\""));
    assert!(page.contains("data-accuracy-table=\"stages\""));
    assert!(page.contains("data-accuracy-table=\"refinements\""));
    assert_eq!(
        page.matches("data-accuracy-stage=").count(),
        a.stages.len() + a.refinements.len()
    );
    for stage in [
        "pre_fill_targets",
        "post_fill_estimate",
        "in_flight",
        "post_landing",
    ] {
        assert!(
            page.contains(&format!("data-accuracy-stage=\"{stage}\"")),
            "{stage}"
        );
    }
    // The published columns determine which saved readings appear (in the units the page used).
    let (fields, _) = stage_fields(
        &a.stages[0],
        &a.columns,
        &a.time_zero_label,
        super::super::sim_runs::Units::of_user(),
    );
    for (label, value) in fields {
        assert!(
            page.contains(&label) && page.contains(&value),
            "{label}: {value}"
        );
    }
    assert!(page.contains("data-apogee-chart"));
    assert!(
        page.contains("data-apogee-actual"),
        "the actual apogee reference line"
    );
    assert_eq!(
        page.matches("data-apogee-point=").count(),
        a.apogee_chart.points.len()
    );
    assert!(page.contains("data-landing-plot=\"actual landing\""));
    assert!(page.contains("data-landing-point=\"actual\""));
    assert!(page.contains("data-landing-point=\"pad\""));
    assert_eq!(
        page.matches("data-landing-point=\"in_flight\"").count(),
        a.landing_plot
            .predicted
            .iter()
            .filter(|p| p.stage == "in_flight")
            .count()
    );
}

#[test]
fn a_test_fire_renders_the_motor_comparison() {
    let value = fixture("flight-review/prediction-accuracy-test-fire");
    let review: RecordingReview = serde_json::from_value(value).unwrap();
    let a = review.prediction_accuracy.clone().unwrap();
    assert_eq!(a.kind, "motor");
    let page = render_review(review);
    assert!(
        page.contains("data-prediction-accuracy=\"motor\""),
        "{page}"
    );
    for row in &a.motor.as_ref().unwrap().rows {
        assert!(
            page.contains(&format!("data-comparison-row=\"{}\"", row.id)),
            "{}",
            row.id
        );
    }
    assert!(
        !page.contains("data-apogee-chart"),
        "no flight chart in a test fire"
    );
    assert!(!page.contains("Actual apogee"));
}

#[test]
fn missing_actuals_are_omitted_from_details_and_the_chart_legend() {
    let mut a = flight_fixture();
    a.actual = Actuals::default();
    for r in a.stages.iter_mut() {
        for m in r.metrics.iter_mut() {
            m.actual = None;
            m.error = None;
            m.error_pct = None;
            if m.predicted.is_some() {
                m.note = Some("not recorded".into());
            }
        }
        r.landing.distance_m = None;
        r.landing.bearing_deg = None;
        r.landing.note = Some("not recorded".into());
    }
    a.apogee_chart.actual = None;
    a.apogee_chart.actual_label = "actual apogee: not recorded".into();
    let page = render(a);
    assert!(!page.contains(">not recorded</dd>"));
    assert!(!page.contains("; actual not recorded"));
    assert!(!page.contains("Actual max speed") && !page.contains("Actual landing"));
    assert!(
        !page.contains("data-apogee-actual"),
        "no reference line without an actual"
    );
    assert!(!page.contains("actual apogee: not recorded"));
}

#[test]
fn no_history_shows_the_station_status_only() {
    let mut a = flight_fixture();
    a.status = "no_history".into();
    a.status_label = "No prediction history on this station.".into();
    let page = render(a);
    assert!(page.contains("data-accuracy-status=\"no_history\""));
    assert!(page.contains("No prediction history on this station."));
    assert!(!page.contains("data-accuracy-table"));
    assert!(!page.contains("data-apogee-chart"));
    assert!(
        page.contains("Actual apogee"),
        "the actuals are still listed"
    );
}

#[test]
fn texts_and_geometry() {
    let m = Metric {
        id: "apogee_m".into(),
        label: "Apogee".into(),
        unit: "m".into(),
        predicted: Some(2000.0),
        actual: Some(2100.0),
        error: Some(100.0),
        error_pct: Some(5.0),
        note: None,
    };
    let columns = [Column {
        id: m.id.clone(),
        label: m.label.clone(),
        unit: m.unit.clone(),
    }];
    let mut stage = StageRow {
        metrics: vec![m.clone()],
        ..Default::default()
    };
    let (fields, _) = stage_fields(&stage, &columns, "", METRIC);
    assert_eq!(
        fields,
        [
            ("Apogee (predicted)".into(), "2,000 m".into()),
            ("Apogee (actual)".into(), "2,100 m".into()),
            ("Apogee (difference)".into(), "+100 m".into()),
            ("Apogee (percentage difference)".into(), "+5.0 %".into()),
        ]
    );
    let speed = Metric {
        predicted: None,
        actual: Some(210.0),
        error: None,
        error_pct: None,
        note: Some("not predicted by this stage".into()),
        ..m.clone()
    };
    stage.metrics = vec![speed];
    let (fields, notes) = stage_fields(&stage, &columns, "", METRIC);
    assert_eq!(fields, [("Apogee (actual)".into(), "210 m".into())]);
    assert!(!notes.iter().any(|n| n == "not predicted by this stage"));
    let l = LandingError {
        distance_m: Some(1112.0),
        bearing_deg: Some(0.0),
        ..LandingError::default()
    };
    stage.landing = l;
    let (fields, _) = stage_fields(&stage, &columns, "", METRIC);
    assert!(fields.contains(&("Landing miss".into(), "1.11 km".into())));
    let (fields, _) = stage_fields(&stage, &columns, "", IMPERIAL);
    assert!(fields.contains(&("Landing miss".into(), "0.69 mi".into())));
    assert!(fields.contains(&("Landing bearing".into(), "0°".into())));
    let point = |t_s: f64, value: f64, before_launch: bool| ChartPoint {
        t_s,
        value,
        stage: if before_launch {
            "pre_fill_targets"
        } else {
            "in_flight"
        }
        .into(),
        label: String::new(),
        before_launch,
    };
    let chart = ApogeeChart {
        points: vec![
            point(-3600.0, 2000.0, true),
            point(1.7, 1900.0, false),
            point(21.7, 2098.0, false),
        ],
        actual: Some(2100.0),
        ..ApogeeChart::default()
    };
    let g = apogee_geometry(&chart, 600.0, 200.0);
    assert_eq!(g.panels.len(), 2, "before launch and in flight");
    assert_eq!(g.panels[0].2, "−60 min", "a real minus on the axis");
    assert!(g.points[0].0 < g.points[1].0 && g.points[1].0 < g.points[2].0);
    assert!(
        g.actual_y.unwrap() < g.points[1].1,
        "the actual is above the first refinement"
    );
    let plot = flight_fixture().landing_plot;
    assert!(landing_scale(&plot, 120.0) > 0.0);
}
