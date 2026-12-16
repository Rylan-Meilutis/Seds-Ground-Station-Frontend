use super::catalogue::{Kind, Section, Store, folders};
use crate::telemetry_dashboard::vehicle_replay::{Flights, Recording};
use serde_json::json;

#[test]
fn named_events_precede_newer_rolling_and_unknown_dates_sort_last() {
    let records: Vec<Recording> = serde_json::from_value(json!([
        {"id":"roll","bytes":5000,"active":true,"kind":"rolling","start_ms":172800000},
        {"id":"event","bytes":60,"active":false,"kind":"capture","start_ms":1,"end_ms":2},
        {"id":"undated","bytes":1,"active":false,"kind":"capture"},
        {"id":"legacy","bytes":1,"active":false}]))
    .unwrap();
    let store: Store = serde_json::from_value(json!({"groups":[{"captures":[
        {"id":"event","label":"Notebook","event_type":"launch","manifest":{"station_mode":"test_fire","event_start_ms":0,"window_start_ms":0,"window_end_ms":15000,"result":"No burn detected"}},
        {"id":"not-listable","label":"Absent","manifest":{"result":"Hidden"}}]}]})).unwrap();
    let groups = folders(&records, &Flights::default(), Some(&store), "", false);
    assert_eq!(
        groups.keys().copied().collect::<Vec<_>>(),
        [Section::Captures, Section::Other, Section::Rolling]
    );
    let captures = &groups[&Section::Captures];
    let (first, first_kinds) = captures.first_key_value().unwrap();
    let local = super::timestamps::local_timestamp(0).unwrap();
    assert_eq!(first.0, Some(local.date()));
    let row = &first_kinds[&Kind::TestFire][0];
    assert_eq!(row.title, "Notebook");
    assert_eq!(
        row.time_line(true),
        format!(
            "{:02}:{:02}:{:02} (station time) · 15 s",
            local.hour(),
            local.minute(),
            local.second()
        )
    );
    assert_eq!(row.result.as_deref(), Some("No burn detected"));
    let unknown = &captures.last_key_value().unwrap().1[&Kind::Other][0];
    assert_eq!(unknown.time_line(true), "Time unknown · Duration unknown");
    assert_eq!(unknown.result, None);
    assert!(folders(&records, &Flights::default(), Some(&store), "Hidden", false).is_empty());
}
#[test]
fn distinct_studio_sources_and_homonyms_survive_enrichment_search_and_unknown_values() {
    let records: Vec<Recording> = serde_json::from_value(json!([
        {"id":"A","bytes":30,"active":false,"kind":"capture","label":"Notebook","start_ms":10,"end_ms":0},
        {"id":"B","bytes":10,"active":false,"kind":"capture","label":"Notebook"}])).unwrap();
    let flights:Flights=serde_json::from_value(json!({"flights":[{"label":"Notebook","replay_id":"A",
        "event_type":"hitl","data_source":{"label":"Archive"},"alternatives":[{"replay_id":"C","data_source":{"label":"Bench copy"}}]}]})).unwrap();
    let groups = folders(&records, &flights, None, "Notebook", false);
    let rows: Vec<_> = groups
        .values()
        .flat_map(|s| s.values())
        .flat_map(|k| k.values())
        .flatten()
        .collect();
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter()
            .all(|r| r.detail.contains(&r.id) && r.duration.is_none() && r.result.is_none())
    );
    assert_eq!(
        folders(&records, &flights, None, "Bench copy", false)[&Section::Captures]
            .values()
            .next()
            .unwrap()[&Kind::Hitl][0]
            .id,
        "C"
    );
}

#[test]
fn saved_run_mode_uses_only_main_event_ids_sorted_by_time_across_kinds() {
    let records: Vec<Recording> = serde_json::from_value(json!([
        {"id":"older","bytes":30,"active":false,"kind":"capture","event_type":"hitl","start_ms":1000},
        {"id":"newer","bytes":30,"active":false,"kind":"capture","event_type":"launch","start_ms":2000},
        {"id":"manual","bytes":30,"active":false,"kind":"capture","event_type":"manual","label":"Launch"},
        {"id":"attachment","bytes":30,"active":false,"kind":"attachment","event_type":"launch"},
        {"id":"rolling","bytes":30,"active":false,"kind":"rolling"},
        {"id":"untagged","bytes":30,"active":false}
    ])).unwrap();
    let store:Store=serde_json::from_value(json!({"groups":[{"captures":[{"id":"newer","event_type":"launch","label":"Notebook","manifest":{"station_mode":"test_fire","result":"No burn detected"},"attachments":[{"id":"attachment"}]}]}]})).unwrap();
    let groups = folders(&records, &Flights::default(), Some(&store), "", true);
    let rows = &groups[&Section::Captures].first_key_value().unwrap().1[&Kind::Other];
    assert_eq!(
        rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["newer", "older"]
    );
    assert_eq!(rows[0].mode, "test_fire");
    assert_eq!(rows[0].result.as_deref(), Some("No burn detected"));
}

#[test]
fn an_older_partial_store_does_not_hide_a_station_listed_run() {
    let recordings: Vec<Recording> = serde_json::from_value(
        json!([{"id":"notebook","kind":"capture","event_type":"launch","active":false,"bytes":40}]),
    )
    .unwrap();
    let store: Store = serde_json::from_value(
        json!({"groups":[{"captures":[{"id":"notebook", "label":"Older notebook"}]}]}),
    )
    .unwrap();
    let groups = folders(&recordings, &Flights::default(), Some(&store), "", true);
    let selected = &groups[&Section::Captures].first_key_value().unwrap().1[&Kind::Other][0];
    assert_eq!(selected.id, "notebook");
    assert_eq!(selected.time_line(true), "Time unknown · Duration unknown");
    assert!(selected.mode.is_empty() && selected.result.is_none());
}

#[test]
fn exact_legacy_file_dates_fill_only_missing_metadata() {
    let records: Vec<Recording> = serde_json::from_value(json!([
        {"id":"groundstation_recording_2024-02-29_23-55-01_017.db","bytes":12,"active":false},
        {"id":"groundstation_recording_2024-02-30_23-55-01_017.db","bytes":12,"active":false},
        {"id":"groundstation_recording_2024-02-29_24-55-01_017.db","bytes":12,"active":false},
        {"id":"groundstation_recording_2024-02-29_23-55-01_017.db-wal","bytes":12,"active":false},
        {"id":"groundstation_recording_2024-02-29_23-55-01_000.db","bytes":12,"active":false,"start_ms":1}
    ])).unwrap();
    let groups = folders(&records, &Flights::default(), None, "", false);
    let days = &groups[&Section::Other];
    assert_eq!(
        days.len(),
        3,
        "dated file, metadata date and unrecognised names"
    );
    let rows: Vec<_> = days.values().flat_map(|k| &k[&Kind::Other]).collect();
    assert_eq!(rows.iter().filter(|r| r.time.is_none()).count(), 3);
    assert_eq!(
        rows[0].time.unwrap().unix_timestamp_nanos(),
        1_709_250_901_017_000_000
    );
    assert!(rows[0].time_line(true).contains("from file name"));
    assert!(!rows[1].time_line(true).contains("from file name"));
}

#[test]
fn station_classification_preserves_saved_names_and_keeps_unqualified_hardware_in_hitl() {
    let captures = json!([
        {"id":"fire", "event_type":"hitl", "label":"HITL run", "title":"Test fire (HITL)", "capture_purpose":"test_fire", "attachments":[{"id":"extra"}]},
        {"id":"named", "event_type":"hitl", "label":"Library note", "capture_purpose":"test_fire"},
        {"id":"title-only", "event_type":"hitl", "title":"Test fire (HITL)"},
        {"id":"purpose-only", "event_type":"hitl", "capture_purpose":"test_fire"},
        {"id":"ordinary", "event_type":"hitl", "title":"HITL run", "manifest":{"provenance":"hardware","simulated":false}},
        {"id":"simulation", "event_type":"hitl", "label":"Simulation note", "manifest":{"provenance":"firmware_sim","simulated":true}},
        {"id":"unknown", "event_type":"hitl", "capture_purpose":"other"},
        {"id":"custom", "event_type":"hitl", "label":"Test fire"}
    ]);
    let mut records: Vec<_> = captures
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| Recording {
            id: entry["id"].as_str().unwrap().to_owned(),
            label: Some("HITL run".into()),
            event_type: Some("hitl".into()),
            kind: Some("capture".into()),
            ..Default::default()
        })
        .collect();
    records.push(Recording {
        id: "extra".into(),
        label: Some("HITL run (attachment)".into()),
        kind: Some("attachment".into()),
        ..Default::default()
    });
    let store: Store = serde_json::from_value(json!({"groups":[{"captures":captures}]})).unwrap();
    let all = folders(&records, &Flights::default(), Some(&store), "", false);
    let kinds = all[&Section::Captures].first_key_value().unwrap().1;
    let names = |kind: Kind| {
        kinds[&kind]
            .iter()
            .map(|row| (row.id.as_str(), row.title.as_str()))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let fires = names(Kind::TestFire);
    assert_eq!(fires["fire"], "Test fire (HITL)");
    assert_eq!(fires["extra"], "Test fire (HITL) (attachment)");
    assert_eq!(fires["named"], "Library note");
    assert_eq!(fires["title-only"], "Test fire (HITL)");
    assert_eq!(fires["purpose-only"], "Test fire");
    let hitl = names(Kind::Hitl);
    assert_eq!(hitl["ordinary"], "HITL run");
    assert_eq!(hitl["simulation"], "Simulation note");
    assert_eq!(hitl["unknown"], "HITL run");
    assert_eq!(hitl["custom"], "Test fire");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_reused_recording_id_does_not_inherit_another_connections_title() {
    use super::ChosenTitle;
    use crate::{auth, telemetry_dashboard as dashboard};
    use dioxus::prelude::*;

    auth::hold_station_identity_for_test();
    let mut dom = VirtualDom::new(|| rsx! { div {} });
    dom.rebuild_in_place();
    dom.in_scope(ScopeId::ROOT, || {
        let prior_session = auth::current_session();
        let prior_status = auth::current_status();
        *dashboard::DASHBOARD_LIFE.write() = dashboard::DashboardLife::new_alive();
        auth::set_current_session(auth::StoredAuthSession {
            token: "fixture-reading-room".into(),
            remember_me: false,
            session: auth::SessionStatus {
                authenticated: true,
                username: Some("Desk librarian".into()),
                permissions: auth::Permissions {
                    view_data: true,
                    ..Default::default()
                },
                ..Default::default()
            },
        });

        let previous = ChosenTitle::remember(
            "same-id",
            "Reading room notebook".into(),
            Some("Stock title".into()),
        )
        .unwrap();
        assert_eq!(
            previous
                .for_recording("same-id", Some("Stock title"))
                .map(String::as_str),
            Some("Reading room notebook")
        );
        assert!(
            previous
                .for_recording("other-id", Some("Stock title"))
                .is_none()
        );

        assert!(previous.for_recording("same-id", Some("Renamed")).is_none());
        *dashboard::WS_EPOCH.write() += 1;
        assert!(
            previous
                .for_recording("same-id", Some("Stock title"))
                .is_none()
        );
        let current = ChosenTitle::remember("same-id", "Reading room list".into(), None).unwrap();
        assert_eq!(
            current.for_recording("same-id", None).map(String::as_str),
            Some("Reading room list")
        );
        match prior_session {
            Some(prior) => auth::set_current_session(prior),
            None => auth::set_logged_out_status(prior_status),
        }
    });
}
