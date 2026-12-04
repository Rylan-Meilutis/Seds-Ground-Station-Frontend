use super::*;
use crate::telemetry_dashboard::layout::{
    ChartSeriesSpec, DataChartGroup, DataSubtabSpec, DataSummaryItem,
};

fn filter(kind: DataDisplayFilterKind) -> DataDisplayFilter {
    DataDisplayFilter {
        enabled: true,
        kind,
        window_ms: None,
        cutoff_hz: None,
        alpha: None,
        deadband: None,
        max_rate_per_sec: None,
    }
}

fn low_pass(cutoff_hz: f32) -> DataDisplayFilter {
    DataDisplayFilter {
        cutoff_hz: Some(cutoff_hz),
        ..filter(DataDisplayFilterKind::LowPass)
    }
}

fn average(window_ms: u64) -> DataDisplayFilter {
    DataDisplayFilter {
        window_ms: Some(window_ms),
        ..filter(DataDisplayFilterKind::TimeAverage)
    }
}

fn tab(id: &str, display_filter: Option<DataDisplayFilter>) -> DataTabSpec {
    DataTabSpec {
        id: id.into(),
        label: id.into(),
        channels: vec!["a".into()],
        chart: None,
        chart_groups: None,
        subtabs: None,
        boolean_labels: None,
        channel_boolean_labels: None,
        channel_formatters: None,
        show_min_max: None,
        display_filter,
    }
}

fn subtab(id: &str, data_type: &str, display_filter: Option<DataDisplayFilter>) -> DataSubtabSpec {
    DataSubtabSpec {
        id: id.into(),
        label: id.into(),
        data_type: Some(data_type.into()),
        sender_id: None,
        channels: None,
        chart: None,
        chart_groups: None,
        summary_items: None,
        boolean_labels: None,
        channel_boolean_labels: None,
        channel_formatters: None,
        show_min_max: None,
        display_filter,
        live_ingest_status: None,
    }
}

/// OX_TANK_PRESSURE low-pass 8 Hz at the tab; LOADCELL's views KG1000
/// averaged, PT low-passed, CHAMBER on the layout default (raw); GPS raw.
fn station_layout() -> DataTabLayout {
    let mut loadcell = tab("LOADCELL", None);
    let mut kg1000 = subtab("kg1000", "KG1000", Some(average(500)));
    kg1000.summary_items = Some(vec![DataSummaryItem {
        label: "Mass".into(),
        data_type: "KG1000_MASS".into(),
        index: 0,
        sender_id: None,
        formatter: None,
        boolean_labels: None,
        show_min_max: None,
        display_filter: None,
    }]);
    loadcell.subtabs = Some(vec![
        kg1000,
        subtab("pt", "PRESSURE_TRANSDUCER", Some(low_pass(8.0))),
        subtab("chamber", "CHAMBER", None),
    ]);
    let mut baro = tab("BAROMETER_DATA", Some(low_pass(8.0)));
    baro.chart_groups = Some(vec![DataChartGroup {
        title: None,
        data_type: None,
        sender_id: None,
        labels: None,
        channels: vec![0],
        chart_series: Some(vec![ChartSeriesSpec {
            data_type: "BAROMETER_LOCAL".into(),
            index: 0,
            sender_id: None,
            label: None,
            display_filter: Some(low_pass(2.0)),
        }]),
        scale_mode: None,
        display_filter: None,
    }]);
    DataTabLayout {
        tabs: vec![
            tab("OX_TANK_PRESSURE", Some(low_pass(8.0))),
            loadcell,
            baro,
            tab(
                "GPS_DATA",
                Some(DataDisplayFilter {
                    enabled: false,
                    ..filter(DataDisplayFilterKind::Raw)
                }),
            ),
        ],
        sender_split_data_types: Vec::new(),
        default_display_filter: Some(DataDisplayFilter {
            enabled: false,
            ..filter(DataDisplayFilterKind::Raw)
        }),
    }
}

#[test]
fn station_filters_apply_from_the_most_specific_level() {
    let specs = resolve_filters(&station_layout(), |_| None);
    assert_eq!(
        specs.get("OX_TANK_PRESSURE"),
        Some(&FilterSpec::LowPass { cutoff_hz: 8.0 })
    );
    assert_eq!(
        specs.get("KG1000"),
        Some(&FilterSpec::TimeAverage { window_ms: 500 })
    );
    // A summary item inherits its view's filter.
    assert_eq!(
        specs.get("KG1000_MASS"),
        Some(&FilterSpec::TimeAverage { window_ms: 500 })
    );
    assert_eq!(
        specs.get("PRESSURE_TRANSDUCER"),
        Some(&FilterSpec::LowPass { cutoff_hz: 8.0 })
    );
    // A chart series names its own filter.
    assert_eq!(
        specs.get("BAROMETER_LOCAL"),
        Some(&FilterSpec::LowPass { cutoff_hz: 2.0 })
    );
    // The layout default is raw (disabled), and GPS is raw.
    assert!(!specs.contains_key("CHAMBER"));
    assert!(!specs.contains_key("GPS_DATA"));
}

#[test]
fn a_client_choice_beats_the_station_default_for_every_source_of_its_group() {
    let specs = resolve_filters(&station_layout(), |tab| {
        (tab.id == "LOADCELL").then(|| DataDisplayFilter {
            window_ms: Some(250),
            ..filter(DataDisplayFilterKind::Median)
        })
    });
    for source in ["KG1000", "KG1000_MASS", "PRESSURE_TRANSDUCER", "CHAMBER"] {
        assert_eq!(
            specs.get(source),
            Some(&FilterSpec::Median { window_ms: 250 }),
            "{source}"
        );
    }
    // Other groups keep the station's.
    assert_eq!(
        specs.get("OX_TANK_PRESSURE"),
        Some(&FilterSpec::LowPass { cutoff_hz: 8.0 })
    );
}

#[test]
fn a_client_raw_choice_turns_the_station_filter_off() {
    let specs = resolve_filters(&station_layout(), |tab| {
        (tab.id == "OX_TANK_PRESSURE").then(|| filter(DataDisplayFilterKind::Raw))
    });
    assert!(!specs.contains_key("OX_TANK_PRESSURE"));
    assert!(specs.contains_key("KG1000"));
}

#[test]
fn a_client_choice_can_filter_what_the_station_shows_raw() {
    let specs = resolve_filters(&station_layout(), |tab| {
        (tab.id == "GPS_DATA").then(|| DataDisplayFilter {
            alpha: Some(0.5),
            ..filter(DataDisplayFilterKind::ExponentialAverage)
        })
    });
    assert_eq!(
        specs.get("GPS_DATA"),
        Some(&FilterSpec::ExponentialAverage { alpha: 0.5 })
    );
}

#[test]
fn a_source_in_two_groups_takes_the_first_groups_filter() {
    let mut layout = station_layout();
    let mut daq = tab("DAQ", None);
    daq.subtabs = Some(vec![subtab("kg", "KG1000", Some(low_pass(1.0)))]);
    layout.tabs.push(daq);
    let station = resolve_filters(&layout, |_| None);
    assert_eq!(
        station.get("KG1000"),
        Some(&FilterSpec::TimeAverage { window_ms: 500 })
    );
    // A client choice in either group beats both station filters; the first
    // group's client choice wins over a later one.
    let later_only = resolve_filters(&layout, |tab| {
        (tab.id == "DAQ").then(|| filter(DataDisplayFilterKind::Raw))
    });
    assert!(!later_only.contains_key("KG1000"));
    let both = resolve_filters(&layout, |tab| match tab.id.as_str() {
        "LOADCELL" => Some(low_pass(3.0)),
        "DAQ" => Some(filter(DataDisplayFilterKind::Raw)),
        _ => None,
    });
    assert_eq!(
        both.get("KG1000"),
        Some(&FilterSpec::LowPass { cutoff_hz: 3.0 })
    );
}

#[test]
fn missing_or_invalid_parameters_take_the_defaults() {
    assert_eq!(
        FilterSpec::from_layout(&filter(DataDisplayFilterKind::LowPass)),
        Some(FilterSpec::LowPass { cutoff_hz: 8.0 })
    );
    assert_eq!(
        FilterSpec::from_layout(&DataDisplayFilter {
            alpha: Some(7.0),
            ..filter(DataDisplayFilterKind::ExponentialAverage)
        }),
        Some(FilterSpec::ExponentialAverage { alpha: 1.0 })
    );
    assert_eq!(
        FilterSpec::from_layout(&DataDisplayFilter {
            window_ms: Some(0),
            ..filter(DataDisplayFilterKind::Median)
        }),
        Some(FilterSpec::Median { window_ms: 500 })
    );
    assert_eq!(
        FilterSpec::from_layout(&DataDisplayFilter {
            cutoff_hz: Some(-1.0),
            ..filter(DataDisplayFilterKind::HighPass)
        }),
        Some(FilterSpec::HighPass { cutoff_hz: 8.0 })
    );
    assert_eq!(
        FilterSpec::from_layout(&filter(DataDisplayFilterKind::Raw)),
        None
    );
    assert_eq!(
        kind_from_key("min_max"),
        Some(DataDisplayFilterKind::MinMax)
    );
    assert_eq!(kind_from_key("station"), None);
}

fn run(spec: FilterSpec, samples: &[(i64, f32)]) -> Vec<f32> {
    let mut state = FilterState::new(spec);
    let mut out = Vec::new();
    samples
        .iter()
        .map(|(t, x)| {
            state.push_into(*t, &[Some(*x)], |_| false, &mut out);
            out[0].unwrap()
        })
        .collect()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn low_pass_smooths_a_fast_stream_and_follows_a_sparse_one() {
    let fast = run(
        FilterSpec::LowPass { cutoff_hz: 1.0 },
        &[(0, 0.0), (10, 10.0), (20, 10.0)],
    );
    assert_eq!(fast[0], 0.0);
    assert!(fast[1] > 0.0 && fast[1] < 1.0, "{fast:?}");
    assert!(fast[2] > fast[1] && fast[2] < 2.0, "{fast:?}");
    // One sample a second with an 8 Hz cutoff reads the sample itself.
    let sparse = run(
        FilterSpec::LowPass { cutoff_hz: 8.0 },
        &[(0, 0.0), (1_000, 10.0), (2_000, 20.0)],
    );
    assert!(
        close(sparse[1], 10.0) && close(sparse[2], 20.0),
        "{sparse:?}"
    );
}

#[test]
fn windowed_filters_use_the_samples_inside_their_window() {
    let samples = [(0, 1.0), (100, 9.0), (200, 2.0), (300, 4.0), (700, 6.0)];
    let average = run(FilterSpec::TimeAverage { window_ms: 250 }, &samples);
    assert!(close(average[2], (1.0 + 9.0 + 2.0) / 3.0), "{average:?}");
    assert!(close(average[3], (9.0 + 2.0 + 4.0) / 3.0), "{average:?}");
    assert!(close(average[4], 6.0), "{average:?}");
    let median = run(FilterSpec::Median { window_ms: 1_000 }, &samples);
    assert!(close(median[2], 2.0), "{median:?}");
    assert!(close(median[4], 4.0), "{median:?}");
    let min_max = run(FilterSpec::MinMax { window_ms: 1_000 }, &samples);
    assert!(close(min_max[4], (1.0 + 9.0) / 2.0), "{min_max:?}");
}

#[test]
fn deadband_rate_limit_ema_and_high_pass() {
    let deadband = run(
        FilterSpec::Deadband { deadband: 1.0 },
        &[(0, 10.0), (10, 10.5), (20, 11.5), (30, 11.0)],
    );
    assert_eq!(deadband, vec![10.0, 10.0, 11.5, 11.5]);
    let rate = run(
        FilterSpec::RateLimit {
            max_rate_per_sec: 10.0,
        },
        &[(0, 0.0), (100, 100.0), (200, 100.0)],
    );
    assert!(close(rate[1], 1.0) && close(rate[2], 2.0), "{rate:?}");
    let ema = run(
        FilterSpec::ExponentialAverage { alpha: 0.5 },
        &[(0, 0.0), (10, 10.0), (20, 10.0)],
    );
    assert_eq!(ema, vec![0.0, 5.0, 7.5]);
    let high = run(
        FilterSpec::HighPass { cutoff_hz: 1.0 },
        &[(0, 5.0), (10, 5.0), (20, 6.0)],
    );
    assert_eq!(high[0], 0.0);
    assert!(close(high[1], 0.0));
    assert!(high[2] > 0.9 && high[2] <= 1.0, "{high:?}");
}

#[test]
fn a_gap_or_a_clock_step_back_starts_afresh() {
    let spec = FilterSpec::ExponentialAverage { alpha: 0.5 };
    let after_gap = run(spec, &[(0, 0.0), (10, 10.0), (10 + GAP_MS + 1, 100.0)]);
    assert_eq!(after_gap[2], 100.0);
    let stepped_back = run(spec, &[(GAP_MS * 3, 0.0), (0, 100.0)]);
    assert_eq!(stepped_back[1], 100.0);
}

#[test]
fn missing_and_over_range_channels_pass_through() {
    let mut state = FilterState::new(FilterSpec::ExponentialAverage { alpha: 0.5 });
    let mut out = Vec::new();
    state.push_into(0, &[Some(0.0), Some(0.0), None], |_| false, &mut out);
    state.push_into(
        10,
        &[Some(10.0), Some(99.0), Some(f32::NAN)],
        |channel| channel == 1,
        &mut out,
    );
    assert_eq!(out[0], Some(5.0));
    assert_eq!(out[1], Some(99.0));
    assert!(out[2].is_some_and(f32::is_nan));
    // The over-range sample did not move channel 1's filter.
    state.push_into(20, &[Some(10.0), Some(10.0), None], |_| false, &mut out);
    assert_eq!(out[1], Some(5.0));
}

#[test]
fn a_series_is_filtered_in_time_order() {
    let mut samples = vec![(0, 0.0), (10, 10.0)];
    FilterState::filter_series(FilterSpec::ExponentialAverage { alpha: 0.5 }, &mut samples);
    assert_eq!(samples, vec![(0, 0.0), (10, 5.0)]);
}

#[test]
fn settings_rows_name_the_station_filter_of_each_group() {
    let rows =
        crate::telemetry_dashboard::dashboard_settings::data_filter_rows_for(&station_layout());
    let row = |id: &str| rows.iter().find(|row| row.id == id).unwrap();
    assert_eq!(row("OX_TANK_PRESSURE").backend_default, "low_pass");
    assert_eq!(row("OX_TANK_PRESSURE").backend_cutoff_hz, Some(8.0));
    // LOADCELL's views differ: the row says so instead of naming one.
    assert_eq!(
        row("LOADCELL").backend_default,
        crate::telemetry_dashboard::settings::data_filter_settings::MIXED
    );
    assert_eq!(row("GPS_DATA").backend_default, "raw");
    let mut same = station_layout();
    same.tabs[1].subtabs = Some(vec![
        subtab("a", "KG1000", Some(average(500))),
        subtab("b", "KG50", Some(average(500))),
    ]);
    let rows = crate::telemetry_dashboard::dashboard_settings::data_filter_rows_for(&same);
    let loadcell = rows.iter().find(|row| row.id == "LOADCELL").unwrap();
    assert_eq!(loadcell.backend_default, "time_average");
    assert_eq!(loadcell.backend_window_ms, Some(500));
}

fn row(data_type: &str, sender: &str, at: i64, value: f32) -> TelemetryRow {
    TelemetryRow {
        over_range: 0,
        over_range_low: 0,
        source_timestamp_ms: None,
        timestamp_ms: at,
        received_timestamp_ms: at,
        data_type: data_type.into(),
        data_type_id: Default::default(),
        sender_id: sender.into(),
        sender_id_id: Default::default(),
        values: vec![Some(value)],
    }
}

#[test]
fn a_readout_shows_the_filtered_latest_value_only_for_the_row_it_saw() {
    // The installed filters and their latest values are global; a reset
    // of the latest store elsewhere drops those values.
    let _guard = crate::telemetry_dashboard::latest_telemetry_test_guard();
    let source = "FILTER_TEST_LATEST";
    install_specs_for_tests(&[(source, FilterSpec::ExponentialAverage { alpha: 0.5 })]);
    observe_live_rows(&[row(source, "GB", 1_000, 0.0), row(source, "VB", 1_000, 4.0)]);
    observe_live_rows(&[row(source, "GB", 1_010, 10.0)]);
    let mut latest = row(source, "GB", 1_010, 10.0);
    apply_to_latest(&mut latest);
    assert_eq!(latest.values, vec![Some(5.0)]);
    // Senders are filtered apart.
    let mut other = row(source, "VB", 1_000, 4.0);
    apply_to_latest(&mut other);
    assert_eq!(other.values, vec![Some(4.0)]);
    // A row the filter has not seen shows as received.
    let mut unseen = row(source, "GB", 2_000, 7.0);
    apply_to_latest(&mut unseen);
    assert_eq!(unseen.values, vec![Some(7.0)]);
    // No filter: untouched, and the live path does nothing.
    install_specs_for_tests(&[]);
    observe_live_rows(&[row(source, "GB", 1_020, 10.0)]);
    let mut raw = row(source, "GB", 1_020, 10.0);
    apply_to_latest(&mut raw);
    assert_eq!(raw.values, vec![Some(10.0)]);
}

#[test]
fn a_reseed_restarts_the_filters_from_the_snapshot() {
    // The installed filters and their latest values are global; a reset
    // of the latest store elsewhere drops those values.
    let _guard = crate::telemetry_dashboard::latest_telemetry_test_guard();
    let source = "FILTER_TEST_RESEED";
    install_specs_for_tests(&[(source, FilterSpec::ExponentialAverage { alpha: 0.5 })]);
    // Out of order in the snapshot: filtered in time order.
    reseed_latest(&[row(source, "", 1_010, 10.0), row(source, "", 1_000, 0.0)]);
    let mut latest = row(source, "", 1_010, 10.0);
    apply_to_latest(&mut latest);
    assert_eq!(latest.values, vec![Some(5.0)]);
    install_specs_for_tests(&[]);
}
