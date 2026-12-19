use super::*;

fn point(fx: f64, y: f64) -> ReadoutPoint {
    ReadoutPoint {
        fx,
        fy: 0.5,
        x: fx * 10.0,
        y,
    }
}

#[test]
fn the_nearest_sample_is_picked_by_horizontal_distance() {
    let points = [
        point(0.1, 1.0),
        point(0.4, 2.0),
        point(0.45, 9.0),
        point(0.9, 3.0),
    ];
    assert_eq!(nearest_sample(&points, 0.0), Some(0));
    assert_eq!(nearest_sample(&points, 0.41), Some(1));
    assert_eq!(nearest_sample(&points, 0.44), Some(2));
    assert_eq!(nearest_sample(&points, 1.0), Some(3));
    // A tie keeps the earlier sample.
    assert_eq!(nearest_sample(&points, 0.25), Some(0));
    assert_eq!(nearest_sample(&[], 0.5), None);
}

#[test]
fn samples_outside_the_plot_or_without_a_value_are_never_picked() {
    let points = [
        point(-0.2, 1.0),
        point(0.6, f64::NAN),
        point(1.3, 2.0),
        point(0.2, 4.0),
    ];
    assert_eq!(nearest_sample(&points, 0.65), Some(3));
    assert_eq!(nearest_sample(&points[..3], 0.5), None);
}

#[test]
fn snapping_lands_on_a_local_peak_not_an_interpolation() {
    // A sharp peak between two coarse samples: the readout shows the peak's own value.
    let series = ReadoutSeries::new("Thrust", "N", "#fff").with_linear(
        [
            (0.0, 10.0),
            (1.0, 900.0),
            (1.02, 1234.5),
            (1.04, 880.0),
            (4.0, 0.0),
        ],
        (0.0, 4.0, 0.0, 1300.0),
    );
    let readout = StaticReadout {
        x_label: "Time".into(),
        x_format: XFormat::Seconds,
        series: vec![series],
    };
    let hit = readout.hit(1.021 / 4.0).expect("a sample");
    assert_eq!(hit.x, "1.02 s");
    assert_eq!(hit.rows.len(), 1);
    assert_eq!(hit.rows[0].value, "1234.5 N");
    assert!((hit.fx - 0.255).abs() < 1e-9);
    assert!((hit.rows[0].fy - (1.0 - 1234.5 / 1300.0)).abs() < 1e-9);
}

#[test]
fn each_series_shows_its_own_nearest_sample_and_far_series_are_left_out() {
    let near = ReadoutSeries::new("Tank", "psi", "red")
        .with_linear([(0.0, 1.0), (5.0, 2.0), (10.0, 3.0)], (0.0, 10.0, 0.0, 4.0));
    let offset = ReadoutSeries::new("Chamber", "psi", "blue")
        .with_linear([(5.2, 7.0)], (0.0, 10.0, 0.0, 8.0));
    let far =
        ReadoutSeries::new("Late", "kg", "green").with_linear([(9.5, 1.0)], (0.0, 10.0, 0.0, 2.0));
    let readout = StaticReadout {
        x_label: "Time".into(),
        x_format: XFormat::Seconds,
        series: vec![near, offset, far],
    };
    let hit = readout.hit(0.5).expect("a sample");
    assert_eq!(hit.x, "5 s");
    let rows: Vec<(&str, &str, Option<&str>)> = hit
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.value.as_str(), r.at.as_deref()))
        .collect();
    assert_eq!(
        rows,
        vec![("Tank", "2 psi", None), ("Chamber", "7 psi", Some("5.2 s")),]
    );
}

#[test]
fn a_graph_without_samples_has_no_readout() {
    let readout = StaticReadout {
        x_label: "Time".into(),
        x_format: XFormat::Seconds,
        series: vec![ReadoutSeries::new("Empty", "N", "red")],
    };
    assert_eq!(readout.hit(0.5), None);
    assert_eq!(readout.hit(f64::NAN), None);
}

#[test]
fn values_keep_six_significant_digits_without_trailing_zeros() {
    assert_eq!(number_text(0.0), "0");
    assert_eq!(number_text(-0.0), "0");
    assert_eq!(number_text(1234.5678), "1234.57");
    assert_eq!(number_text(812.0), "812");
    assert_eq!(number_text(0.000123456789), "0.000123457");
    assert_eq!(number_text(-3.5), "−3.5");
    assert_eq!(number_text(2_500_000.4), "2500000");
    assert_eq!(number_text(f64::from(0.1_f32)), "0.1");
    assert_eq!(number_text(-0.0000004), "−0.0000004");
    assert_eq!(number_text(f64::NAN), "no value");
}

#[test]
fn times_read_as_durations_to_the_millisecond() {
    assert_eq!(duration_text(0.0), "0 s");
    assert_eq!(duration_text(0.24), "240 ms");
    assert_eq!(duration_text(-0.02), "−20 ms");
    assert_eq!(duration_text(3.25), "3.25 s");
    assert_eq!(duration_text(-12.0), "−12 s");
    assert_eq!(duration_text(59.9996), "1 min");
    assert_eq!(duration_text(-270.72), "−4 min 30.72 s");
    assert_eq!(duration_text(f64::INFINITY), "no time");
}

#[test]
fn x_formats_follow_the_graph_axis() {
    assert_eq!(XFormat::from_unit("s").text(1.5), "1.5 s");
    assert_eq!(XFormat::from_unit("ms").text(-1500.0), "−1.5 s");
    assert_eq!(XFormat::from_unit("m").text(152.25), "152.25 m");
    assert_eq!(XFormat::Unit(String::new()).text(7.0), "7");
    assert_eq!(XFormat::UtcMs.text(1_700_000_000_123.0), "22:13:20.123 UTC");
}

#[test]
fn plot_boxes_give_fractions_of_their_own_area() {
    let plot = PlotBox::new(1.0, 1.0, 298.0, 98.0);
    assert_eq!(plot.fraction(1.0, 99.0), (0.0, 1.0));
    assert_eq!(plot.fraction(150.0, 50.0), (0.5, 0.5));
}

#[test]
fn the_bridge_and_controller_stay_display_only() {
    // The page side only listens: it never prevents a default action (page scroll), never
    // calls the station and only reads the time axis.
    for forbidden in [
        "preventDefault",
        "fetch(",
        "XMLHttpRequest",
        "WebSocket",
        "/api/",
    ] {
        assert!(!SCRIPT.contains(forbidden), "{forbidden}");
        assert!(
            !bridge_script("gs26-readout-1").contains(forbidden),
            "{forbidden}"
        );
    }
    assert!(bridge_script("gs26-readout-1").contains("gs26MountGraphReadout('gs26-readout-1'"));
}

#[test]
fn a_clock_format_uses_the_graphs_own_formatter() {
    let clock = XFormat::Clock(|ms| format!("clock {ms}"));
    assert_eq!(clock.text(1_700_000_000_123.4), "clock 1700000000123");
    assert_eq!(clock.text(f64::NAN), "no time");
}
