use super::LayoutConfig;

#[test]
fn parses_layout_endpoint_payload() {
    let payload = r##"{
            "version": 1,
            "connection_tab": {
                "sections": [
                    { "kind": "board_status", "title": "Board Status" }
                ]
            },
            "actions_tab": {
                "actions": [
                    {
                        "label": "Launch",
                        "cmd": "Launch",
                        "border": "#22c55e",
                        "bg": "#022c22",
                        "fg": "#bbf7d0"
                    }
                ]
            },
            "data_tab": {
                "tabs": [
                    {
                        "id": "GYRO_DATA",
                        "label": "GYRO_DATA",
                        "channels": ["Roll", "Pitch", "Yaw"],
                        "chart": { "enabled": true }
                    }
                ]
            },
            "state_tab": {
                "states": [
                    {
                        "states": ["Startup"],
                        "sections": [
                            {
                                "title": "Connected Devices",
                                "widgets": [
                                    { "kind": "board_status" }
                                ]
                            }
                        ]
                    }
                ]
            }
        }"##;

    let layout: LayoutConfig = serde_json::from_str(payload).expect("valid layout payload");

    assert_eq!(layout.version, 1);
    assert_eq!(layout.connection_tab.sections.len(), 1);
    assert_eq!(layout.actions_tab.actions.len(), 1);
    assert_eq!(layout.data_tab.tabs[0].channels.len(), 3);
    assert_eq!(layout.state_tab.states.len(), 1);
}

#[test]
fn validates_documented_full_layout_example() {
    let payload = include_str!("../../../../docs/api-examples/layout.full.json");
    let layout: LayoutConfig = serde_json::from_str(payload).expect("valid layout json");

    layout
        .validate()
        .expect("documented layout should validate");
}

#[test]
fn parses_chart_series_sender_id() {
    let payload = r##"{
            "version": 1,
            "connection_tab": { "sections": [{ "kind": "board_status", "title": "Board Status" }] },
            "actions_tab": { "actions": [] },
            "data_tab": {
                "tabs": [
                    {
                        "id": "BATTERY_VOLTAGE",
                        "label": "Battery",
                        "channels": ["Voltage"],
                        "chart": { "enabled": true }
                    }
                ]
            },
            "state_tab": {
                "states": [
                    {
                        "states": ["Startup"],
                        "sections": [
                            {
                                "title": "Power",
                                "widgets": [
                                    {
                                        "kind": "chart",
                                        "chart_series": [
                                            {
                                                "data_type": "BATTERY_VOLTAGE",
                                                "index": 0,
                                                "sender_id": "PB",
                                                "label": "AV Bay"
                                            }
                                        ]
                                    }
                                ]
                            }
                        ]
                    }
                ]
            }
        }"##;

    let layout: LayoutConfig = serde_json::from_str(payload).expect("valid layout payload");
    let series = layout.state_tab.states[0].sections[0].widgets[0]
        .chart_series
        .as_ref()
        .expect("chart series");

    assert_eq!(series[0].sender_id.as_deref(), Some("PB"));
    layout
        .validate()
        .expect("sender-aware chart series validates");
}

#[test]
fn rejects_known_chart_series_index_outside_channel_count() {
    let payload = r##"{
            "version": 1,
            "connection_tab": { "sections": [{ "kind": "board_status", "title": "Board Status" }] },
            "actions_tab": { "actions": [] },
            "data_tab": {
                "tabs": [
                    {
                        "id": "BATTERY_VOLTAGE",
                        "label": "Battery",
                        "channels": ["Voltage"],
                        "chart": { "enabled": true }
                    }
                ]
            },
            "state_tab": {
                "states": [
                    {
                        "states": ["Startup"],
                        "sections": [
                            {
                                "title": "Power",
                                "widgets": [
                                    {
                                        "kind": "chart",
                                        "chart_series": [
                                            {
                                                "data_type": "BATTERY_VOLTAGE",
                                                "index": 3,
                                                "label": "Bad"
                                            }
                                        ]
                                    }
                                ]
                            }
                        ]
                    }
                ]
            }
        }"##;

    let layout: LayoutConfig = serde_json::from_str(payload).expect("valid layout payload");
    let err = layout
        .validate()
        .expect_err("invalid series index should fail");

    assert!(err.contains("outside data type 'BATTERY_VOLTAGE' channel count 1"));
}
