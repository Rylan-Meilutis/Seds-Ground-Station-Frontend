use super::super::flight_review_view::{RecordingReview, RecordingReviewView};
use super::*;
use crate::backend_contract::{decode, fixture};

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
    // Each row's apogee cell is the station's numbers.
    let first = &a.stages[0].metrics[0];
    assert!(page.contains(&metric_text(first)), "{}", metric_text(first));
    assert!(page.contains(&landing_text(&a.stages[0].landing)));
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
fn missing_actuals_show_not_recorded() {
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
    assert!(
        page.contains("<dd style=\"margin:0;\">not recorded</dd>"),
        "{page}"
    );
    assert!(page.contains("; actual not recorded"));
    assert!(
        !page.contains("data-apogee-actual"),
        "no reference line without an actual"
    );
    assert!(page.contains("actual apogee: not recorded"));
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
    assert_eq!(metric_text(&m), "2000 m → 2100 m (+100 m, +5.0 %)");
    let speed = Metric {
        predicted: None,
        actual: Some(210.0),
        note: Some("not predicted by this stage".into()),
        ..m.clone()
    };
    assert_eq!(metric_text(&speed), "not predicted by this stage");
    let l = LandingError {
        distance_m: Some(1112.0),
        bearing_deg: Some(0.0),
        ..LandingError::default()
    };
    assert_eq!(landing_text(&l), "1112 m, bearing 0°");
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
    assert_eq!(g.panels[0].2, "-60 min");
    assert!(g.points[0].0 < g.points[1].0 && g.points[1].0 < g.points[2].0);
    assert!(
        g.actual_y.unwrap() < g.points[1].1,
        "the actual is above the first refinement"
    );
    let plot = flight_fixture().landing_plot;
    assert!(landing_scale(&plot, 120.0) > 0.0);
}
