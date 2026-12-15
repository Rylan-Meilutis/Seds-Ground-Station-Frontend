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
    let groups = folders(&records, &Flights::default(), Some(&store), "");
    assert_eq!(
        groups.keys().copied().collect::<Vec<_>>(),
        [Section::Captures, Section::Other, Section::Rolling]
    );
    let captures = &groups[&Section::Captures];
    let (first, first_kinds) = captures.first_key_value().unwrap();
    assert_eq!(first.0.unwrap().to_string(), "1970-01-01");
    let row = &first_kinds[&Kind::TestFire][0];
    assert_eq!(row.title, "Notebook");
    assert_eq!(row.time_line(), "00:00:00 UTC · 15 s");
    assert_eq!(row.result.as_deref(), Some("No burn detected"));
    let unknown = &captures.last_key_value().unwrap().1[&Kind::Other][0];
    assert_eq!(unknown.time_line(), "Time unknown · Duration unknown");
    assert_eq!(unknown.result, None);
    assert!(folders(&records, &Flights::default(), Some(&store), "Hidden").is_empty());
}
#[test]
fn distinct_studio_sources_and_homonyms_survive_enrichment_search_and_unknown_values() {
    let records: Vec<Recording> = serde_json::from_value(json!([
        {"id":"A","bytes":30,"active":false,"kind":"capture","label":"Notebook","start_ms":10,"end_ms":0},
        {"id":"B","bytes":10,"active":false,"kind":"capture","label":"Notebook"}])).unwrap();
    let flights:Flights=serde_json::from_value(json!({"flights":[{"label":"Notebook","replay_id":"A",
        "event_type":"hitl","data_source":{"label":"Archive"},"alternatives":[{"replay_id":"C","data_source":{"label":"Bench copy"}}]}]})).unwrap();
    let groups = folders(&records, &flights, None, "Notebook");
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
        folders(&records, &flights, None, "Bench copy")[&Section::Captures]
            .values()
            .next()
            .unwrap()[&Kind::Hitl][0]
            .id,
        "C"
    );
}
