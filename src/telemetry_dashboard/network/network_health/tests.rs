use super::*;

#[test]
fn power_monitor_and_current_sense_lines_follow_the_backend_report() {
    let mut report = BoardDiagnostics::default();
    assert!(power_monitor_lines(&report).is_empty() && current_sense_lines(&report).is_empty());
    report = serde_json::from_str(r#"{"version":1,"received_age_ms":0,"uptime_ticks":0,"uptime_frequency_hz":1000,"reset_flags":0,"watchdog_missing_mask":0,"heap_live_bytes":null,"heap_peak_bytes":null,"heap_region_bytes":null,"allocation_failures":null,"admission_refusals":0,"can_rx_drops":null,"can_tx_rejected":null,"uart_rx_drops":null,"tx_queue_high_water":null,"sd_accepted_records":null,"sd_processed_records":null,"sd_rejected_records":null,"sd_flushed_records":null,"sd_write_errors":null,"sd_max_write_ms":null,"adc_overruns":null,"diagnostic_send_failures":0,"power_monitors":{"voltage_present":true,"current_present":false,"retry_delay_ms":4000,"retries":9,"bus_clears":2,"failed_bus_clears":0},"current_sense":{"untrusted":["N2O","N2","Igniter","H-bridge"],"mismatch_abort_enabled":false,"mismatch_latched":["N2"]}}"#).unwrap();
    assert_eq!(
        power_monitor_lines(&report),
        vec![
            ("Voltage monitor (LTC2990): answering".to_string(), false),
            (
                "Current monitor (LTC2990): monitor absent, readings not trusted".to_string(),
                true
            ),
            ("Power monitor I2C retry every 4 s".to_string(), true),
            (
                "Power monitor I2C retries / bus clears / failed clears: 9 / 2 / 0".to_string(),
                false
            ),
        ]
    );
    // PB: no bus-clear counters.
    let pb: BoardDiagnostics = serde_json::from_str(
        &serde_json::to_string(&BoardDiagnostics {
            power_monitors: Some(crate::telemetry_dashboard::types::PowerMonitorHealth {
                voltage_present: false,
                current_present: true,
                retry_delay_ms: 0,
                retries: 3,
                bus_clears: None,
                failed_bus_clears: None,
            }),
            ..Default::default()
        })
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        power_monitor_lines(&pb),
        vec![
            (
                "Voltage monitor (LTC2990): monitor absent, readings not trusted".to_string(),
                true
            ),
            ("Current monitor (LTC2990): answering".to_string(), false),
            ("Power monitor I2C retries: 3".to_string(), false),
        ]
    );
    assert_eq!(
        current_sense_lines(&report),
        vec![
            (
                "Current sense untrusted (not acted on): N2O, N2, Igniter, H-bridge".to_string(),
                false
            ),
            ("Hall mismatch abort: off".to_string(), false),
            ("Current mismatch seen since boot: N2".to_string(), true),
        ]
    );
}
#[test]
fn daq_recording_state_is_never_silently_missing() {
    let mut row = NetworkBoardHealthEntry {
        sender_id: "DAQ".into(),
        healthy: true,
        ..Default::default()
    };
    assert!(
        daq_recording_pending(&row).is_some(),
        "an absent report is said out loud"
    );
    row.diagnostics = Some(BoardDiagnostics {
        sd_flags: Some(7),
        sd_status_received_age_ms: Some(0),
        ..Default::default()
    });
    assert!(daq_recording_pending(&row).is_none());
    assert!(
        board_health(&row).is_none(),
        "an SD-only report is not board health"
    );
    row.diagnostics.as_mut().unwrap().version = 1;
    assert!(board_health(&row).is_some());
    row.sender_id = "AB".into();
    row.diagnostics = None;
    assert!(daq_recording_pending(&row).is_none());
}
#[test]
fn launch_confirmation_requires_current_exact_application_report() {
    assert_eq!(launch_log_state(None, true, 0).0, "No confirmation yet");
    let mut status = LaunchLogStatus {
        session: 42,
        revision: 123,
        flags: 7,
        matches_expected: Some(true),
        expected_session: Some(42),
        ..Default::default()
    };
    assert_eq!(
        launch_log_state(Some(&status), true, 0).0,
        "Launch clock accepted"
    );
    status.matches_expected = Some(false);
    assert_eq!(
        launch_log_state(Some(&status), true, 0).0,
        "Awaiting DAQ acceptance"
    );
    status.matches_expected = Some(true);
    status.flags |= 16 | 32;
    assert_eq!(
        launch_log_state(Some(&status), true, 0).0,
        "Launch files open"
    );
    status.received_age_ms = 15_001;
    assert_eq!(
        launch_log_state(Some(&status), true, 0).0,
        "Confirmation stale"
    );
    status.received_age_ms = 0;
    assert_eq!(
        launch_log_state(Some(&status), false, 0).0,
        "Confirmation stale"
    );
    status.flags |= 8;
    assert_eq!(
        launch_log_state(Some(&status), true, 0).0,
        "Window ended; files draining"
    );
    status.flags = 1 | 2 | 4 | 8;
    assert_eq!(
        launch_log_state(Some(&status), true, 0).0,
        "Launch window closed"
    );
    status.session = 0;
    status.flags = 1;
    assert_eq!(
        launch_log_state(Some(&status), true, 0).0,
        "Normal log mode confirmed"
    );
    status.session = 42;
    assert_eq!(
        launch_log_state(Some(&status), true, 0).0,
        "Clock accepted; SD unavailable"
    );
    status.flags = 3;
    assert_eq!(
        launch_log_state(Some(&status), true, 0).0,
        "Clock accepted; awaiting time"
    );
    status.matches_expected = None;
    assert_eq!(
        launch_log_state(Some(&status), true, 0).0,
        "Unverified launch clock"
    );
}

#[test]
fn service_faults_are_summarised_only_when_present() {
    let mut report = BoardDiagnostics::default();
    assert_eq!(service_fault_summary(&report), None);
    report.service_faults = vec!["OTA storage unavailable".into(), " ".into()];
    assert_eq!(
        service_fault_summary(&report).as_deref(),
        Some("Service faults (still routing, retrying every 5 s): OTA storage unavailable")
    );
    let old: BoardDiagnostics = serde_json::from_str(
        r#"{"version":1,"received_age_ms":0,"uptime_ticks":0,"uptime_frequency_hz":1000,"reset_flags":0,"watchdog_missing_mask":0,"heap_live_bytes":null,"heap_peak_bytes":null,"heap_region_bytes":null,"allocation_failures":null,"admission_refusals":0,"can_rx_drops":null,"can_tx_rejected":null,"uart_rx_drops":null,"tx_queue_high_water":null,"sd_accepted_records":null,"sd_processed_records":null,"sd_rejected_records":null,"sd_flushed_records":null,"sd_write_errors":null,"sd_max_write_ms":null,"adc_overruns":null,"diagnostic_send_failures":0}"#,
    )
    .unwrap();
    assert!(
        old.service_faults.is_empty(),
        "older backends omit the field"
    );
}

#[test]
fn daq_input_line_names_active_faults_and_never_hides_staleness() {
    use super::board_display::Health;
    use crate::telemetry_dashboard::types::{DaqInputFaultStatus, DaqInputHealthStatus};
    let fault = |key: &str, label: &str, active, latched| DaqInputFaultStatus {
        key: key.into(),
        label: label.into(),
        active,
        latched,
        episodes: 1,
        advice: String::new(),
    };
    let mut row = NetworkBoardHealthEntry {
        sender_id: "DAQ".into(),
        ..Default::default()
    };
    assert!(
        daq_input_health(&row, true, 0).is_none(),
        "no block without a report"
    );
    let mut status = DaqInputHealthStatus {
        faults: vec![
            fault("supply_low", "DAQ supply (VMAIN) low", false, false),
            fault(
                "chamber_no_signal",
                "Chamber pressure transducer no signal",
                true,
                true,
            ),
        ],
        ..Default::default()
    };
    row.diagnostics = Some(BoardDiagnostics {
        daq_input: Some(status.clone()),
        ..Default::default()
    });
    assert_eq!(
        daq_input_health(&row, true, 0),
        Some((
            Health::Unhealthy,
            "Chamber pressure transducer no signal".into()
        ))
    );
    assert_eq!(
        daq_input_health(&row, true, 6_000).unwrap().0,
        Health::Stale
    );
    assert_eq!(daq_input_health(&row, false, 0).unwrap().0, Health::Stale);
    status.faults[1].active = false;
    status.faults[1].latched = false;
    status.faults[0].latched = true;
    row.diagnostics = Some(BoardDiagnostics {
        daq_input: Some(status),
        ..Default::default()
    });
    assert_eq!(
        daq_input_health(&row, true, 0),
        Some((Health::Healthy, "OK · brief: DAQ supply (VMAIN) low".into()))
    );
    assert_eq!(millivolts(Some(12)), "0.012 V");
    assert_eq!(millivolts(Some(11_060)), "11.06 V");
    // The backend's JSON for the block.
    let decoded: BoardDiagnostics = serde_json::from_str(r#"{"version":1,"received_age_ms":0,"uptime_ticks":0,"uptime_frequency_hz":1000,"reset_flags":0,"watchdog_missing_mask":0,"heap_live_bytes":null,"heap_peak_bytes":null,"heap_region_bytes":null,"allocation_failures":null,"admission_refusals":0,"can_rx_drops":null,"can_tx_rejected":null,"uart_rx_drops":null,"tx_queue_high_water":null,"sd_accepted_records":null,"sd_processed_records":null,"sd_rejected_records":null,"sd_flushed_records":null,"sd_write_errors":null,"sd_max_write_ms":null,"adc_overruns":null,"diagnostic_send_failures":0,"daq_input":{"received_age_ms":250,"faults":[{"key":"supply_low","label":"DAQ supply (VMAIN) low","active":true,"latched":true,"episodes":14,"advice":"Check the DAQ power/ground connector."}],"kg50_p6":true,"vmain_mv":11100,"vmain_min_mv":11030,"chamber_mv":null,"chamber_min_mv":null,"p6_imbalance_max_mv":4,"p6_common_mv":1137,"supply_low_mv":12500,"chamber_floor_mv":50}}"#).unwrap();
    let input = decoded.daq_input.unwrap();
    assert_eq!(
        (
            input.faults[0].episodes,
            input.vmain_min_mv,
            input.supply_low_mv
        ),
        (14, Some(11_030), 12_500)
    );
}

#[test]
fn station_described_health_lines_render_as_given() {
    let row: NetworkBoardHealthEntry = serde_json::from_value(serde_json::json!({
        "sender_id": "FC", "healthy": true, "age_ms": 0, "last_seen_ms": 0, "disconnects": 0, "reconnects": 0,
        "rx_observations": 0, "observed_ms": 0, "offline_ms": 0, "longest_outage_ms": 0, "current_outage_ms": 0,
        "health_lines": [
            {"key": "sd", "name": "SD", "badge": "Healthy", "tone": "healthy", "value": "Mounted, writable"},
            {"key": "kalman", "name": "Kalman", "badge": "Running", "tone": "healthy", "value": "Ascent · started by the FC itself"}
        ]
    })).unwrap();
    assert_eq!(row.health_lines.len(), 2);
    let mut dom = VirtualDom::new_with_props(
        |line: crate::telemetry_dashboard::types::BackendHealthLine| rsx! { {board_display::backend_health_line(&line)} },
        row.health_lines[1].clone(),
    );
    dom.rebuild_in_place();
    let html = dioxus::ssr::render(&dom);
    assert!(
        html.contains("data-health-line=\"kalman\"")
            && html.contains("Running")
            && html.contains("Ascent · started by the FC itself"),
        "{html}"
    );
    // Older stations omit the field; a station with none sends nothing.
    let bare: NetworkBoardHealthEntry = serde_json::from_value(serde_json::json!({
        "sender_id": "DAQ", "healthy": true, "age_ms": 0, "last_seen_ms": 0, "disconnects": 0, "reconnects": 0,
        "rx_observations": 0, "observed_ms": 0, "offline_ms": 0, "longest_outage_ms": 0, "current_outage_ms": 0
    })).unwrap();
    assert!(bare.health_lines.is_empty());
    assert!(
        serde_json::to_value(&bare)
            .unwrap()
            .get("health_lines")
            .is_none()
    );
    assert_eq!(
        board_display::tone_colors("stale"),
        board_display::tone_colors("warning")
    );
}

fn render_daq_input(status: DaqInputHealthStatus) -> String {
    let mut dom = VirtualDom::new_with_props(
        |status: DaqInputHealthStatus| rsx! { DaqInputHealth { status, connected: true, elapsed: 0, theme: ThemeConfig::default() } },
        status,
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

fn v2_status() -> DaqInputHealthStatus {
    serde_json::from_str(r#"{"received_age_ms":250,"faults":[{"key":"supply_low","label":"DAQ supply (VMAIN) low","active":false,"latched":false,"episodes":0,"advice":""}],"kg50_p6":false,"vmain_mv":12100,"vmain_min_mv":12050,"chamber_mv":null,"chamber_min_mv":null,"p6_imbalance_max_mv":null,"p6_common_mv":null,"supply_low_mv":11500,"chamber_floor_mv":50}"#).unwrap()
}

#[test]
fn v2_daq_input_status_renders_without_adc_or_vdda_lines() {
    let status = v2_status();
    assert!(
        status.adc_channels.is_empty() && status.vdda_v.is_none() && status.vdda_max_v.is_none()
    );
    let html = render_daq_input(status.clone());
    assert!(
        !html.contains("ADC over range") && !html.contains("VDDA") && !html.contains("data-adc"),
        "{html}"
    );
    assert!(html.contains("Supply (VMAIN)") && html.contains("DAQ supply (VMAIN) low"));
    let row = NetworkBoardHealthEntry {
        sender_id: "DAQ".into(),
        diagnostics: Some(BoardDiagnostics {
            daq_input: Some(status),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        daq_input_health(&row, true, 0),
        Some((board_display::Health::Healthy, "OK".into()))
    );
}

#[test]
fn daq_input_lists_over_range_channels_and_vdda() {
    use crate::telemetry_dashboard::types::{DaqAdcChannelStatus, Volts};
    let mut status: DaqInputHealthStatus = serde_json::from_str(r#"{"received_age_ms":250,"faults":[{"key":"vdda_high","label":"DAQ +3V3A (VDDA) high","active":false,"latched":true,"episodes":1,"advice":""}],"supply_low_mv":11500,"chamber_floor_mv":50,
            "adc_channels":[
              {"key":"kg50","label":"KG50 load cell","bit":2,"over_range_now":false,"low":false,"latched":true,"count_total":40,"count_recent":3,"first_over_range_ms":null,"last_over_range_ms":1000},
              {"key":"kg1000","label":"KG1000 load cell","bit":0,"over_range_now":true,"low":true,"latched":true,"count_total":120,"count_recent":95,"first_over_range_ms":10000,"last_over_range_ms":74000}],
            "vdda_v":3.31,"vdda_max_v":3.48}"#).unwrap();
    let lines = adc_channel_lines(&status, 75_000);
    assert_eq!(
        lines.iter().map(|l| l.key.as_str()).collect::<Vec<_>>(),
        ["kg1000", "kg50"],
        "over range now first"
    );
    assert_eq!(lines[0].state, "Over range (low) now");
    assert_eq!(lines[0].counts, "95 in the last 60 s · 120 since DAQ boot");
    assert_eq!(lines[0].episode.as_deref(), Some("Current episode: 1m 5s"));
    assert_eq!(lines[1].state, "Latched: recently over range");
    assert_eq!(
        lines[1].episode, None,
        "no current episode once it has ended"
    );

    assert_eq!(
        vdda_text(&status),
        Some(("3.31 V (max 3.48 V)".into(), VddaLevel::Warn))
    );
    assert_eq!(vdda_level(Some(3.30), Some(3.31)), VddaLevel::Ok);
    assert_eq!(vdda_level(Some(3.10), Some(3.20)), VddaLevel::Warn);
    assert_eq!(vdda_level(Some(3.30), Some(3.61)), VddaLevel::Danger);
    assert_eq!(vdda_level(Some(3.62), None), VddaLevel::Danger);
    assert_eq!(vdda_level(None, Some(3.40)), VddaLevel::Ok);

    let html = render_daq_input(status.clone());
    assert!(html.contains("data-adc-channel=\"kg1000\""), "{html}");
    assert!(html.contains("Over range (low) now") && html.contains("gs-badge--danger"));
    assert!(
        html.contains("KG50 load cell") && html.contains("3 in the last 60 s · 40 since DAQ boot")
    );
    assert!(html.contains("+3V3A (VDDA)") && html.contains("3.31 V (max 3.48 V)"));
    assert!(html.contains("data-vdda=\"warn\""));
    status.vdda_max_v = Some(Volts(3.65));
    assert!(render_daq_input(status.clone()).contains("data-vdda=\"danger\""));
    status.vdda_v = Some(Volts(3.30));
    status.vdda_max_v = Some(Volts(3.32));
    assert!(render_daq_input(status.clone()).contains("data-vdda=\"ok\""));

    // The card's Inputs line names a channel over range now.
    let row = NetworkBoardHealthEntry {
        sender_id: "DAQ".into(),
        diagnostics: Some(BoardDiagnostics {
            daq_input: Some(status.clone()),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        daq_input_health(&row, true, 0),
        Some((
            board_display::Health::Unhealthy,
            "ADC over range: KG1000 load cell".into()
        ))
    );
    status.adc_channels = vec![DaqAdcChannelStatus {
        key: "kg50".into(),
        label: "KG50".into(),
        latched: true,
        ..Default::default()
    }];
    let row = NetworkBoardHealthEntry {
        sender_id: "DAQ".into(),
        diagnostics: Some(BoardDiagnostics {
            daq_input: Some(status),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        daq_input_health(&row, true, 0).unwrap().0,
        board_display::Health::Healthy,
        "recent only: named in the panel, not red"
    );
}

#[test]
fn daq_input_shows_the_mcp_reference_and_warns_on_drift_or_default() {
    use crate::telemetry_dashboard::types::Volts;
    let mut status = v2_status();
    assert!(
        status.mcp_vref_v.is_none() && status.mcp_vref_source.is_none(),
        "serde default when absent"
    );
    assert_eq!(mcp_vref_line(&status, Some(2.2)), None);
    let decoded: DaqInputHealthStatus = serde_json::from_str(
        r#"{"received_age_ms":0,"supply_low_mv":0,"chamber_floor_mv":0,"mcp_vref_v":2.2,"mcp_vref_source":"station"}"#,
    ).unwrap();
    assert_eq!(decoded.mcp_vref_source.as_deref(), Some("station"));
    let (text, warning) = mcp_vref_line(&decoded, Some(2.2)).unwrap();
    assert_eq!(text, "2.200 V (station)");
    assert!(
        warning.unwrap().contains("2.35–2.45 V"),
        "2.2 V is a drifted part"
    );
    status.mcp_vref_v = Some(Volts(2.4));
    status.mcp_vref_source = Some("station".into());
    assert_eq!(
        mcp_vref_line(&status, Some(2.4)),
        Some(("2.400 V (station)".into(), None))
    );
    status.mcp_vref_source = Some("default".into());
    assert_eq!(
        mcp_vref_line(&status, Some(2.4)).unwrap().1,
        None,
        "default equal to the station setting"
    );
    assert!(
        mcp_vref_line(&status, Some(2.2))
            .unwrap()
            .1
            .unwrap()
            .contains("not the station's 2.200 V")
    );
    assert_eq!(
        mcp_vref_line(&status, None).unwrap().1,
        None,
        "station setting unknown"
    );
    let html = render_daq_input(decoded);
    assert!(
        html.contains("MCP3564R reference") && html.contains("2.200 V (station)"),
        "{html}"
    );
    assert!(html.contains("data-mcp-vref=\"warn\""));
    assert!(!render_daq_input(v2_status()).contains("MCP3564R"));
}

#[test]
fn sd_status_requires_fresh_successful_io_and_preserves_idle_completion() {
    let mut report = BoardDiagnostics {
        sd_status_received_age_ms: Some(1000),
        sd_flags: Some(3),
        sd_accepted_records: Some(100),
        sd_processed_records: Some(90),
        sd_last_write_age_ms: Some(200),
        ..Default::default()
    };
    assert_eq!(sd_state(&report, true, 0).0, "Writing");
    assert_eq!(sd_state(&report, false, 0).0, "Status stale");
    assert_eq!(sd_state(&report, true, 14_001).0, "Status stale");
    report.sd_status_received_age_ms = Some(0);
    report.sd_last_write_age_ms = Some(16_000);
    assert_eq!(sd_state(&report, true, 0).0, "Write stalled");
    report.sd_processed_records = Some(100);
    assert_eq!(sd_state(&report, true, 0).0, "Idle");
    report.sd_flags = Some(7);
    assert_eq!(sd_state(&report, true, 0).0, "Recording complete");
    report.sd_flags = Some(9);
    assert_eq!(sd_state(&report, true, 0).0, "Retry pending");
    report.sd_flags = Some(1);
    report.sd_init_failures = Some(1);
    assert_eq!(sd_state(&report, true, 0).0, "Card unavailable");
    report.sd_status_received_age_ms = None;
    assert_eq!(sd_state(&report, true, 0).0, "Status unavailable");
}
#[test]
fn queued_records_and_old_board_health_cannot_claim_sd_is_writing() {
    let mut report = BoardDiagnostics {
        received_age_ms: 0,
        sd_accepted_records: Some(100),
        sd_processed_records: Some(0),
        sd_flushed_records: Some(0),
        ..Default::default()
    };
    assert_eq!(sd_state(&report, true, 0).0, "Status unavailable");
    report.sd_status_received_age_ms = Some(0);
    report.sd_flags = Some(3);
    report.sd_last_write_age_ms = Some(0);
    assert_ne!(sd_state(&report, true, 0).0, "Writing");
    report.sd_status_received_age_ms = Some(16_000);
    assert_eq!(sd_state(&report, true, 0).0, "Status stale");
    assert_eq!(sd_io_age(None, 0, 0), "Not yet reported");
    assert_eq!(sd_io_age(Some(1000), 1000, 1000), "3s ago");
}
#[test]
fn temperature_is_signed_unit_labelled_and_expires_independently() {
    let mut row = NetworkBoardHealthEntry {
        diagnostics: Some(super::super::types::BoardDiagnostics {
            die_temperature_centi_c: Some(-1234),
            die_temperature_sample_age_ms: 200,
            received_age_ms: 5000,
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(temperature(&row, true, 0), "MCU die -12.34 °C");
    assert_eq!(temperature(&row, true, 9801), "Unavailable");
    assert_eq!(temperature(&row, false, 0), "Unavailable");
    row.cpu_temperature_centi_c = Some(5550);
    row.cpu_temperature_age_ms = 1;
    assert_eq!(temperature(&row, true, 0), "CPU 55.50 °C");
    row.cpu_temperature_centi_c = Some(20000);
    assert_eq!(temperature(&row, true, 0), "MCU die -12.34 °C");
}
#[test]
fn network_health_uses_backend_authority_even_for_an_old_displayed_age() {
    let row = NetworkBoardHealthEntry {
        healthy: true,
        age_ms: 30_000,
        ..Default::default()
    };
    assert!(healthy(&row, true, 999));
    assert!(healthy(&row, true, 1001));
    assert!(!healthy(&row, false, 0));
}
#[test]
fn old_servers_default_to_an_empty_health_list() {
    let msg: super::super::types::NetworkTopologyMsg =
        serde_json::from_str(r#"{"generated_ms":1}"#).unwrap();
    assert!(msg.health.is_empty());
}
