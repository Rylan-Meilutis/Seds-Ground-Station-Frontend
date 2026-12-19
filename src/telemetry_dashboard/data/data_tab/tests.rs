#[test]
fn fill_percentage_follows_selected_loadcell_in_sensor_and_daq_tabs() {
    let fixture = serde_json::json!({"tabs": (["LOADCELL", "DAQ"].map(|id| serde_json::json!({
        "id": id, "label": id, "channels": [], "subtabs": [
            {"id": "large", "label": "1000kg", "data_type": "KG1000",
             "chart_groups": [{"title": "Calibrated", "data_type": "LOADCELL_WEIGHT_KG", "channels": [0]},
                {"title": "Fill %", "data_type": "LOADCELL_FILL_PERCENT", "channels": [0]}],
             "summary_items": [{"label": "Fill %", "data_type": "LOADCELL_FILL_PERCENT", "index": 0}]},
            {"id": "small", "label": "50kg", "data_type": "KG50",
             "chart_groups": [{"title": "Calibrated", "data_type": "LOADCELL_50_WEIGHT_KG", "channels": [0]}],
             "summary_items": [{"label": "Mass", "data_type": "LOADCELL_50_WEIGHT_KG", "index": 0}]}
        ]
    })))});
    let original: super::DataTabLayout = serde_json::from_value(fixture).unwrap();
    for (source, selected) in [
        (Some("kg50"), Some("KG50")),
        (Some("kg1000_absolute"), Some("KG1000")),
        (None, None),
        (Some("invalid"), None),
    ] {
        let layout = super::layout_for_fill_source(original.clone(), source);
        assert_eq!(original.tabs.len(), layout.tabs.len());
        for tab in &layout.tabs {
            for subtab in tab.subtabs.as_ref().unwrap() {
                let expected =
                    usize::from(selected.is_some() && subtab.data_type.as_deref() == selected);
                assert_eq!(
                    subtab
                        .chart_groups
                        .as_ref()
                        .unwrap()
                        .iter()
                        .filter(|g| g.data_type.as_deref() == Some("LOADCELL_FILL_PERCENT"))
                        .count(),
                    expected,
                    "{} {} charts",
                    tab.id,
                    subtab.id
                );
                assert_eq!(
                    subtab
                        .summary_items
                        .as_ref()
                        .unwrap()
                        .iter()
                        .filter(|i| i.data_type == "LOADCELL_FILL_PERCENT")
                        .count(),
                    expected,
                    "{} {} summaries",
                    tab.id,
                    subtab.id
                );
                assert!(
                    subtab
                        .chart_groups
                        .as_ref()
                        .unwrap()
                        .iter()
                        .any(|g| g.title.as_deref() == Some("Calibrated"))
                );
            }
        }
        assert_eq!(
            super::layout_for_fill_source(layout.clone(), source),
            layout,
            "rerender must not duplicate fill widgets"
        );
    }
    let small = super::layout_for_fill_source(original.clone(), Some("kg50"));
    assert_eq!(
        super::layout_for_fill_source(small, Some("kg1000_absolute")),
        super::layout_for_fill_source(original, Some("kg1000_absolute"))
    );
}

use super::{
    DataChartGroup, DataSource, DataSummaryItem, chart_groups_have_graph_source,
    chart_series_for_group, data_live_panel_has_telemetry, effective_chart_groups,
};
use crate::telemetry_dashboard::{TelemetryRow, reset_latest_telemetry};
use once_cell::sync::Lazy;
use std::sync::Mutex;

static DATA_TAB_TEST_GUARD: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[test]
fn inferred_chart_series_preserves_summary_sender_id() {
    let group = DataChartGroup {
        title: Some("Battery".to_string()),
        data_type: None,
        sender_id: None,
        labels: Some(vec!["Battery".to_string()]),
        channels: vec![0],
        chart_series: None,
        scale_mode: None,
        display_filter: None,
    };
    let summary_items = vec![DataSummaryItem {
        label: "Battery".to_string(),
        data_type: "BATTERY_VOLTAGE".to_string(),
        index: 0,
        sender_id: Some("PB".to_string()),
        formatter: None,
        boolean_labels: None,
        show_min_max: None,
        display_filter: None,
    }];

    let series = chart_series_for_group(&group, &summary_items, &[])
        .expect("summary items should infer chart series");

    assert_eq!(series.len(), 1);
    assert_eq!(series[0].data_type, "BATTERY_VOLTAGE");
    assert_eq!(series[0].sender_id.as_deref(), Some("PB"));
}

#[test]
fn summary_only_subtab_builds_default_chart_group_channels() {
    let groups = effective_chart_groups(None, None, 0, 2);

    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].channels, vec![0, 1]);
}

#[test]
fn summary_only_subtab_has_graph_source_from_inferred_series() {
    let group = DataChartGroup {
        title: None,
        data_type: None,
        sender_id: None,
        labels: None,
        channels: vec![0],
        chart_series: None,
        scale_mode: None,
        display_filter: None,
    };
    let summary_items = vec![DataSummaryItem {
        label: "AV Bay".to_string(),
        data_type: "BATTERY_VOLTAGE".to_string(),
        index: 0,
        sender_id: Some("PB".to_string()),
        formatter: None,
        boolean_labels: None,
        show_min_max: None,
        display_filter: None,
    }];

    assert!(chart_groups_have_graph_source(
        &[group],
        &summary_items,
        &[]
    ));
}

#[test]
fn sender_scoped_chart_group_counts_as_live_telemetry() {
    let _guard = DATA_TAB_TEST_GUARD.lock().unwrap();
    let _latest = crate::telemetry_dashboard::latest_telemetry_test_guard();
    reset_latest_telemetry(&[]);
    reset_latest_telemetry(&[TelemetryRow {
        over_range: 0,
        over_range_low: 0,
        source_timestamp_ms: None,
        timestamp_ms: 1_700_000_050_000,
        received_timestamp_ms: 1_700_000_050_000,
        data_type: "BATTERY_VOLTAGE".to_string(),
        data_type_id: Default::default(),
        sender_id: "PB".to_string(),
        sender_id_id: Default::default(),
        values: vec![Some(12.4)],
    }]);

    let group = DataChartGroup {
        title: Some("Battery".to_string()),
        data_type: None,
        sender_id: None,
        labels: Some(vec!["Battery".to_string()]),
        channels: vec![0],
        chart_series: None,
        scale_mode: None,
        display_filter: None,
    };
    let summary_items = vec![DataSummaryItem {
        label: "Battery".to_string(),
        data_type: "BATTERY_VOLTAGE".to_string(),
        index: 0,
        sender_id: Some("PB".to_string()),
        formatter: None,
        boolean_labels: None,
        show_min_max: None,
        display_filter: None,
    }];

    assert!(data_live_panel_has_telemetry(
        Some(&DataSource {
            data_type: "BATTERY_VOLTAGE".to_string(),
            sender_id: None,
        }),
        &summary_items,
        &[group],
        &["Battery".to_string()],
    ));

    reset_latest_telemetry(&[]);
}

#[test]
fn settings_arranges_the_same_chart_panels_the_data_tab_draws() {
    let fixture = serde_json::json!({"tabs": [
        {"id": "PT", "label": "Pressure", "channels": ["A", "B"],
         "chart_groups": [{"title": "Tank", "channels": [0]}, {"channels": [1]}]},
        {"id": "LOADCELL", "label": "Loadcell", "channels": [], "subtabs": [
            {"id": "large", "label": "1000kg", "data_type": "KG1000",
             "chart_groups": [{"title": "Calibrated", "data_type": "LOADCELL_WEIGHT_KG", "channels": [0]}]},
            {"id": "off", "label": "Off", "data_type": "KG50", "chart": {"enabled": false}}
        ]}
    ]});
    let layout: super::DataTabLayout = serde_json::from_value(fixture).unwrap();
    // Labels are translated through the language signal.
    use dioxus::prelude::*;
    let dom = VirtualDom::new(|| rsx! {});
    let pages = dom.in_runtime(|| super::data_panel_pages(layout.clone(), None));
    let pt = pages.iter().find(|page| page.page == "data-PT").unwrap();
    assert_eq!(pt.title, "Pressure");
    let titles: Vec<&str> = pt.panels.iter().map(|(_, title)| title.as_str()).collect();
    assert_eq!(titles, ["Tank", "Chart 2"]);
    let groups = layout.tabs[0].chart_groups.clone().unwrap();
    assert_eq!(pt.panels[0], super::chart_panel_id(&groups[0], 0, "PT"));
    let large = pages
        .iter()
        .find(|page| page.page == "data-KG1000")
        .unwrap();
    assert_eq!(large.title, "Loadcell › 1000kg");
    assert!(
        pages.iter().all(|page| page.page != "data-KG50"),
        "a view with charts off has nothing to arrange"
    );
}

#[test]
fn graph_readout_units_come_from_the_tabs_channel_formatters() {
    let group: DataChartGroup = serde_json::from_value(serde_json::json!({
        "title": "Ox tank and fill line", "data_type": "FILL_PRESSURE", "channels": [0, 1]
    }))
    .expect("chart group");
    let psi = |suffix: &str| super::ValueFormatter {
        kind: None,
        precision: Some(1),
        prefix: None,
        suffix: Some(suffix.to_string()),
    };
    let formatters = [psi(" psi"), psi(" psig")];
    let labels = ["Ox tank".to_string(), "Fill line".to_string()];
    // Labels are translated through the language signal.
    use dioxus::prelude::*;
    let dom = VirtualDom::new(|| rsx! {});
    let source = dom.in_runtime(|| {
        super::chart_group::live_readout_source_for_tests(
            &group,
            "FILL_PRESSURE",
            &formatters,
            &labels,
        )
    });
    let crate::telemetry_dashboard::graph_readout::ReadoutSource::Live(live) = source else {
        panic!("a live chart reads the chart cache");
    };
    let units: Vec<&str> = live.series.iter().map(|s| s.suffix.as_str()).collect();
    assert_eq!(units, [" psi", " psig"]);
    // Another data type's chart does not borrow this tab's units.
    let source = dom.in_runtime(|| {
        super::chart_group::live_readout_source_for_tests(&group, "OTHER_TAB", &formatters, &labels)
    });
    let crate::telemetry_dashboard::graph_readout::ReadoutSource::Live(live) = source else {
        panic!("a live chart reads the chart cache");
    };
    assert!(live.series.iter().all(|s| s.suffix.is_empty()));
}
