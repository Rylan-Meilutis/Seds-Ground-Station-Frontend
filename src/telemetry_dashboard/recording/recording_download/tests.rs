use super::*;

#[test]
fn a_skipped_error_body_does_not_change_ordinary_downloads() {
    for status in [200, 206, 299] {
        assert!(ErrorBody::Skip.read(status) && ErrorBody::Include.read(status));
    }
    for status in [300, 401, 403, 404, 410, 503] {
        assert!(!ErrorBody::Skip.read(status));
        assert!(ErrorBody::Include.read(status));
    }
    let response = SavedBytesError::Http(404, "x".repeat(201));
    assert_eq!(
        response.message(0),
        format!("HTTP 404: {}", "x".repeat(200))
    );
    assert_eq!(
        SavedBytesError::TooLarge.message(8 << 20),
        "The download exceeds 8 MiB."
    );
    assert_eq!(
        SavedBytesError::Read("Offline".into()).message(0),
        "Offline"
    );
}

#[test]
fn only_transport_and_temporary_http_failures_allow_original_lease_retention() {
    for status in [408, 429, 500, 502, 503, 504] {
        assert!(temporary_http_status(status));
    }
    for status in [200, 400, 401, 403, 404, 409, 422] {
        assert!(!temporary_http_status(status));
    }
    assert!(!SavedJsonError::from("Invalid JSON fixture").transient);
    assert!(!SavedJsonError::from("Owner retired fixture".to_owned()).transient);
    assert!(SavedJsonError::transport("Synthetic disconnect".into()).transient);
}
#[test]
fn a_refused_refresh_retires_the_selected_recording_but_a_temporary_failure_keeps_it() {
    let id = "event.manual.notebook.db";
    let records = || {
        vec![Recording {
            id: id.into(),
            label: Some("Notebook".into()),
            ..Default::default()
        }]
    };
    let (rows, error) = recording_refresh(Ok(records()));
    assert_eq!(choose_recording(&rows.unwrap(), id), id);
    assert!(error.is_none());

    for status in [401, 403, 503] {
        let (next, error) = recording_refresh(Err(SavedJsonError {
            message: "List unavailable.".into(),
            transient: temporary_http_status(status),
        }));
        let visible = next.unwrap_or_else(records);
        assert_eq!(error.as_deref(), Some("List unavailable."));
        if status == 503 {
            assert_eq!(choose_recording(&visible, id), id);
        } else {
            assert!(visible.is_empty());
            let selected = choose_recording(&visible, id);
            assert!(selected.is_empty());
            assert_eq!(choose_recording(&records(), &selected), "");
        }
    }
    let (next, _) = recording_refresh(Err("Unreadable list.".into()));
    assert!(next.unwrap().is_empty());
}

#[test]
fn export_tab_has_a_distinct_persistent_id() {
    use super::super::{MainTab, main_tab_from_str, main_tab_to_str};
    assert_eq!(main_tab_to_str(MainTab::DataExport), "data-export");
    assert!(main_tab_from_str("data-export") == MainTab::DataExport);
    assert!(main_tab_from_str("data") == MainTab::Data);
}
#[test]
fn date_range_is_explicit_utc_and_validated() {
    assert_eq!(input_utc_ms("2026-01-01T00:00").unwrap(), 1767225600000);
    assert!(
        range_path("2026-01-01T00:00", "2026-01-01T00:01")
            .unwrap()
            .contains("start_ms=1767225600000")
    );
    assert!(range_path("2026-01-01T00:01", "2026-01-01T00:00").is_err());
    assert!(input_utc_ms("2026-02-30T00:00").is_err());
}
#[test]
fn csv_route_and_selection_are_mode_independent() {
    let id = "groundstation_recording_2026-09-16_12-00-00_000.db";
    assert_eq!(
        download_path(id).unwrap(),
        format!("/api/recordings/{id}/csv")
    );
    assert!(download_path("../auth.db").is_err());
    let records = vec![Recording {
        id: id.into(),
        bytes: 1,
        active: true,
        kind: None,
        event_type: None,
        ..Default::default()
    }];
    for id in [
        "rolling.segment_2026-11-20_12-00-00_000.db",
        "event.fill.2026-11-20_12-00-00_000_fill.db",
        "event.launch.f1.groundstation_recording_1.db",
    ] {
        assert_eq!(
            download_path(id).unwrap(),
            format!("/api/recordings/{id}/csv")
        );
    }
    for bad in [
        "event.fill..db",
        "event.fill.a/b.db",
        "rolling.other.db",
        "event.fill.a.b.c.db",
        "x.db",
    ] {
        assert!(download_path(bad).is_err(), "{bad}");
    }
    assert_eq!(choose_recording(&records, ""), "");
    assert_eq!(choose_recording(&records, id), id);
    assert!(choose_recording(&[], id).is_empty());
}
#[test]
fn clock_capability_distinguishes_host_limits_from_account_permission() {
    let clock: ClockStatus = serde_json::from_value(serde_json::json!({
        "utc_ms":1_800_000_000_000u64,"network_utc_ms":1_799_999_000_000i64,
        "can_set_system_time":false,"set_system_time_permission":true,
        "system_time_unavailable_reason":"Linux host needs CAP_SYS_TIME"
    }))
    .unwrap();
    assert!(clock.set_system_time_permission);
    assert!(!clock.can_set_system_time);
    assert!(
        clock
            .system_time_unavailable_reason
            .unwrap()
            .contains("CAP_SYS_TIME")
    );
    assert_eq!(clock.network_time_base, None);
}
#[test]
fn clock_status_decodes_and_describes_the_network_time_base() {
    let clock: ClockStatus = serde_json::from_value(serde_json::json!({
        "utc_ms":1_800_000_000_000u64,"network_utc_ms":1_800_000_000_000i64,
        "can_set_system_time":true,"set_system_time_permission":true,
        "system_time_unavailable_reason":null,
        "network_time_base":{"epoch":3,"newest_seen_epoch":4,"holding":true,
            "steps_allowed":false,"steps":2,
            "last_step":{"delta_ms":-13_680_000i64,"reason":"utc_anchor",
                "from_epoch":2,"to_epoch":3,"age_ms":150_000u64}}
    }))
    .unwrap();
    let lines = time_base_lines(clock.network_time_base.as_ref().unwrap());
    assert_eq!(
        lines[0],
        "Time base: epoch 3 (re-anchoring to epoch 4), holding until its source adopts this epoch"
    );
    assert!(lines[1].starts_with("Steps inhibited"));
    assert_eq!(
        lines[2],
        "Last step: -3.8 h (utc anchor), 2 min ago; 2 steps since start"
    );
    let idle: NetworkTimeBase = serde_json::from_value(serde_json::json!({
        "epoch":0,"newest_seen_epoch":0,"holding":false,"steps_allowed":true,
        "steps":0,"last_step":null
    }))
    .unwrap();
    let lines = time_base_lines(&idle);
    assert_eq!(lines[0], "Time base: epoch 0");
    assert!(lines[1].starts_with("Steps allowed: corrections over 1 s step at once"));
    assert_eq!(lines[2], "No network clock step since start");
    let unconfigured: ClockStatus = serde_json::from_value(serde_json::json!({
        "utc_ms":1u64,"network_utc_ms":null,"can_set_system_time":false,
        "network_time_base":null
    }))
    .unwrap();
    assert_eq!(unconfigured.network_time_base, None);
}
