//! In-memory portable documents exercise the same parser as an open file.
use super::*;
use crate::telemetry_dashboard::local_station::{RouteEntry, replay_file};
use serde_json::json;

fn paper() -> Session {
    let document = json!({
        "format":"seds-replay", "version":1, "recording":"Journal 1", "label":"Shelf A",
        "replay_context":{"recorded_mode":"testing","provenance":"simulated","simulated":true},
        "layout":{"data_tab":{"tabs":[{"id":"COUNT","label":"Pieces","channels":["Box"]}]}},
        "samples":[
            {"timestamp_ms":3000,"data_type":"COUNT","sender_id":"Left","values":[8]},
            {"timestamp_ms":1000,"id":9,"data_type":"COUNT","sender_id":"Left",
             "values":[3,null],"valid_until_ms":1100,"decoded":{"label":"Three"}},
            {"timestamp_ms":1000,"id":8,"data_type":"COUNT","sender_id":"Left","values":[2]},
            {"timestamp_ms":2000,"data_type":"COUNT","sender_id":"Right","values":[5]}
        ],
        "alerts":[{"timestamp_ms":2000,"severity":"warning","message":"Notebook entry"}],
        "replay_extras":{"trajectory":{
            "points":[{"timestamp_ms":1000,"latitude":2,"longitude":3,"altitude_m":4}],
            "events":[{"t_ms":2000,"kind":"note","label":"Second notebook entry"}]},
            "terrain":{"available":true},"unrelated":{"private":"omitted"}}
    });
    replay_file::open("desk.json", &document.to_string()).unwrap()
}

#[test]
fn file_frames_seek_in_either_direction_and_keep_saved_validity() {
    let file = PortableReplay::from_session(&paper()).unwrap();
    assert_eq!(
        (&file.recording[..], &file.title[..]),
        ("Journal 1", "Shelf A")
    );
    assert_eq!((file.start_ms, file.end_ms), (1000, 3000));
    let key = ("COUNT".into(), "Left".into());
    assert!(file.frame_at(999).latest.is_empty());
    assert_eq!(file.frame_at(3000).latest[&key].values, [Some(8.0)]);
    let rewind = file.frame_at(1000);
    assert_eq!(rewind.latest.len(), 1);
    assert!(rewind.ambiguous_types.contains("COUNT"));
    assert_eq!(rewind.latest[&key].id, 9);
    assert_eq!(rewind.latest[&key].values, [Some(3.0), None]);
    assert_eq!(rewind.latest[&key].valid_until_ms, Some(1100));
    assert_eq!(rewind.latest[&key].decoded, Some(json!({"label":"Three"})));
    assert_eq!(file.frame_at(1500).latest[&key].valid_until_ms, Some(1100));
    assert!(file.frame_at(3001).latest.is_empty());
}

#[test]
fn archive_context_labels_and_coincident_events_survive() {
    let file = PortableReplay::from_session(&paper()).unwrap();
    assert_eq!(file.context.recorded_mode, "testing");
    assert!(file.context.read_only && file.context.replay && file.context.simulated);
    assert_eq!(file.context.series.len(), 2);
    assert_eq!(file.labels["COUNT"], ("Pieces".into(), vec!["Box".into()]));
    assert_eq!(file.events.len(), 2);
    assert!(file.events.iter().all(|event| event.timestamp_ms == 2000));
    assert_ne!(file.events[0].id, file.events[1].id);
    assert!(file.events.iter().any(|e| e.label == "Notebook entry"));
    assert!(
        file.events
            .iter()
            .any(|e| e.label == "Second notebook entry")
    );
    assert_eq!(
        file.trajectory.as_ref().unwrap().points[0].timestamp_ms,
        1000
    );
    assert_eq!(
        file.terrain_extras.as_deref(),
        Some(&json!({"terrain":{"available":true}}))
    );
    assert!(file.overlay.is_none() && file.media.is_none());
}

#[test]
fn legacy_mode_is_distinct_from_the_player_default_and_yields_to_recorded_context() {
    let mut doc = json!({"format":"seds-replay", "samples":[
        {"timestamp_ms":1, "sender_id":"Desk", "data_type":"COUNT", "values":[1]}
    ]});
    let open = |doc: &Value| replay_file::open("desk.json", &doc.to_string()).unwrap();
    for mode in [Value::Null, json!(" "), json!(17)] {
        doc["mode"] = mode;
        let session = open(&doc);
        assert!(session.file_mode.is_none());
        let file = PortableReplay::from_session(&session).unwrap();
        assert_eq!(file.context.recorded_mode, "unknown");
        assert!(diagrams::saved_catalog(&file.context).views.is_empty());
    }
    doc["mode"] = json!("other-layout");
    let file = PortableReplay::from_session(&open(&doc)).unwrap();
    assert_eq!(file.context.recorded_mode, "other-layout");
    assert!(diagrams::saved_catalog(&file.context).views.is_empty());

    doc["mode"] = json!("integrated_ground_test");
    let mut session = open(&doc);
    assert_eq!(session.file_mode.as_deref(), Some("integrated_ground_test"));
    assert_eq!(session.replay_document.as_ref().unwrap()["mode"], "flight");
    let file = PortableReplay::from_session(&session).unwrap();
    assert_eq!(file.context.recorded_mode, "integrated_ground_test");
    assert!(
        diagrams::saved_catalog(&file.context)
            .views
            .iter()
            .any(|v| v.id == "ground_test")
    );
    session.manifest = Some(json!({"recorded_mode":"test_fire"}));
    let file = PortableReplay::from_session(&session).unwrap();
    assert_eq!(file.context.recorded_mode, "test_fire");
    assert_eq!(file.context.mode_source, "manifest");
    session.replay_document.as_mut().unwrap()["replay_context"] =
        json!({"recorded_mode":"normal", "mode_source":"recording_rows"});
    let file = PortableReplay::from_session(&session).unwrap();
    assert_eq!(file.context.recorded_mode, "normal");
    assert_eq!(file.context.mode_source, "recording_rows");
}

#[test]
fn file_drawing_accepts_only_its_valid_saved_outline() {
    let mut doc = json!({"format":"seds-replay","mode":"flight","samples":[
        {"timestamp_ms":10,"data_type":"COUNT","values":[2]}
    ]});
    let catalog = |doc: &Value| {
        let session = replay_file::open("desk.json", &doc.to_string()).unwrap();
        let file = PortableReplay::from_session(&session).unwrap();
        diagrams::saved_catalog(&file.context)
    };
    assert!(catalog(&doc).geometry.is_none());
    doc["vehicle_geometry"] = json!({"schema":"gs26.vehicle_geometry", "version":1,
        "source":{"kind":"notebook"}, "length_m":1.0,"diameter_m":0.5,
        "profile":[[0,0.25],[1,0.25]]});
    let stored = catalog(&doc).geometry.unwrap();
    assert_eq!(stored.source.kind, "notebook");
    assert_eq!(stored.source.rocket, "Recorded vehicle");
    doc["replay_context"] = json!({"diagram_catalog":{"origin":"capture","diagrams":[]}});
    assert!(catalog(&doc).views.is_empty());
    doc["vehicle_geometry"]["version"] = json!(27);
    assert!(catalog(&doc).geometry.is_none());
}

#[test]
fn foreign_documents_and_missing_observations_stay_unavailable() {
    let mut session = paper();
    session.source = Source::Demo;
    assert!(PortableReplay::from_session(&session).is_err());
    session.source = Source::Replay {
        file_name: "desk.json".into(),
    };
    session.manifest = Some(json!({"source":{"recording":"Different journal"}}));
    assert!(PortableReplay::from_session(&session).is_err());
    session.manifest = None;
    let doc = session.replay_document.as_mut().unwrap();
    doc.as_object_mut().unwrap().remove("replay_extras");
    doc.as_object_mut().unwrap().remove("replay_context");
    session.routes.insert(
        "/api/recordings/Another/replay/overlays".into(),
        RouteEntry {
            body: Rc::new(br#"{"series":[]}"#.to_vec()),
            media_type: "application/json".into(),
        },
    );
    let file = PortableReplay::from_session(&session).unwrap();
    assert!(file.trajectory.is_none() && file.overlay.is_none() && file.terrain_extras.is_none());
    assert_eq!(file.context.mode_source, "inferred");
    assert_eq!(file.context.recorded_mode, "unknown");
}

#[test]
fn scoped_bundle_metadata_preserves_bounds_and_media_identity() {
    let mut session = paper();
    session.manifest = Some(json!({"source":{"recording":"Journal 1"},
        "time_range":{"start_ms":900,"end_ms":3500},"recorded_mode":"testing"}));
    session.routes.insert(
        "/api/recordings/Journal%201/replay/overlays".into(),
        RouteEntry {
            body: Rc::new(br#"{"series":[{"label":"Pieces","points":[[1000,3]]}]}"#.to_vec()),
            media_type: "application/json".into(),
        },
    );
    let media = Rc::new(local_station::media::Media::default());
    session.media = Some(media.clone());
    let file = PortableReplay::from_session(&session).unwrap();
    assert_eq!((file.start_ms, file.end_ms), (900, 3500));
    assert_eq!(file.overlay.unwrap()["series"][0]["label"], "Pieces");
    assert!(Rc::ptr_eq(&media, &file.media.unwrap()));
}

#[test]
fn sparse_old_file_keeps_decoded_rows_and_uses_only_the_file_basename() {
    let document = json!({"format":"seds-replay","samples":[
        {"timestamp_ms":10,"data_type":"NOTE","decoded":{"label":"Entry"}},
        {"timestamp_ms":12,"data_type":"NOTE","valid_until_ms":"unknown","values":[9]}
    ]});
    let session = replay_file::open("desk/folder/journal.json", &document.to_string()).unwrap();
    let file = PortableReplay::from_session(&session).unwrap();
    assert_eq!(file.title, "journal.json");
    assert_eq!(file.recording, file.title);
    assert_eq!((file.start_ms, file.end_ms), (10, 10));
    let frame = file.frame_at(10);
    let row = &frame.latest[&("NOTE".to_owned(), String::new())];
    assert_eq!(row.decoded, Some(json!({"label":"Entry"})));
    assert!(row.values.is_empty());
}

#[test]
fn two_files_with_one_recording_name_keep_their_own_payload() {
    let first = PortableReplay::from_session(&paper()).unwrap();
    let document = json!({"format":"seds-replay","recording":"Journal 1","samples":[
        {"timestamp_ms":2000,"data_type":"COUNT","sender_id":"Left","values":[14]}
    ]});
    let second = replay_file::open("other.json", &document.to_string()).unwrap();
    let second = PortableReplay::from_session(&second).unwrap();
    let key = ("COUNT".into(), "Left".into());
    assert_eq!(first.frame_at(2000).latest[&key].values[0], Some(3.0));
    assert_eq!(second.frame_at(2000).latest[&key].values[0], Some(14.0));
    assert!(
        second.events.is_empty() && second.trajectory.is_none() && second.terrain_extras.is_none()
    );
}

#[test]
fn imagery_credit_belongs_only_to_a_file_with_embedded_images() {
    let mut session = paper();
    session.replay_document.as_mut().unwrap()["replay_extras"]["imagery_attribution"] =
        json!("Garden survey");
    let file = PortableReplay::from_session(&session).unwrap();
    // The notebook carries a heightmap, independently of any raster tiles.
    assert_eq!(
        file.terrain_extras.as_deref(),
        Some(&json!({"terrain":{"available":true}}))
    );
    session.replay_document.as_mut().unwrap()["replay_extras"]["terrain_tiles"] =
        json!({"1/1/1":"AQID"});
    for (input, expected) in [
        (" Garden survey ", Some("Garden survey")),
        ("   ", None),
        ("Garden\nSurvey", None),
        (&"x".repeat(1025), None),
    ] {
        session.replay_document.as_mut().unwrap()["replay_extras"]["imagery_attribution"] =
            json!(input);
        let file = PortableReplay::from_session(&session).unwrap();
        let extras = file.terrain_extras.unwrap();
        assert_eq!(extras["imagery_attribution"].as_str(), expected);
        assert_eq!(extras["terrain_tiles"]["1/1/1"], "AQID");
    }
}

#[test]
fn tile_keys_select_embedded_bytes_and_review_events_use_recorded_instants() {
    let mut session = paper();
    let doc = session.replay_document.as_mut().unwrap();
    doc["replay_extras"]["terrain_tiles"] = json!({"1/1/1":"AQID","other":"BA==","1/0/1":"bad?"});
    doc["replay_extras"]["flight_review"] = json!({"flight":{"events":[
        {"t_ms":2000,"name":"Notebook closed"}, {"name":"Undated entry"}, {"t_ms":4000,"name":"Outside interval"}]}});
    let file = PortableReplay::from_session(&session).unwrap();
    assert_eq!(
        file.terrain_extras.unwrap()["terrain_tiles"],
        json!({"1/1/1":"AQID"})
    );
    assert_eq!(
        file.events
            .iter()
            .filter(|e| e.source == "Saved review")
            .count(),
        1
    );
    assert!(
        file.events
            .iter()
            .any(|e| e.label == "Notebook closed" && e.timestamp_ms == 2000)
    );
}

#[test]
fn recorded_diagram_and_older_export_layouts_have_distinct_provenance() {
    let mut session = paper();
    let drawing =
        json!({"schema":1,"id":"notebook","title":"Notebook drawing","view_box":[0,0,120,80]});
    let diagrams = json!({"diagrams":[drawing.clone()]});
    session.routes.insert(
        "/api/diagrams".into(),
        RouteEntry {
            body: Rc::new(diagrams.to_string().into_bytes()),
            media_type: "application/json".into(),
        },
    );
    let file = PortableReplay::from_session(&session).unwrap();
    let catalog = file.context.diagram_catalog.unwrap();
    assert_eq!(catalog.origin, "Layout saved at export");
    assert_eq!(catalog.views[0].title, "Notebook drawing");
    session.replay_document.as_mut().unwrap()["replay_context"]["diagram_catalog"] =
        json!({"origin":"capture","diagrams":[drawing]});
    let file = PortableReplay::from_session(&session).unwrap();
    assert_eq!(
        file.context.diagram_catalog.unwrap().origin,
        "Layout saved with the recording"
    );
}

#[test]
fn a_present_empty_or_unreadable_export_drawing_suppresses_the_mode_template() {
    let mut session = paper();
    session.replay_document.as_mut().unwrap()["replay_context"]["recorded_mode"] = json!("normal");
    let file = PortableReplay::from_session(&session).unwrap();
    assert!(super::super::observations::has_drawings(&file.context));
    for body in [
        br#"{"diagrams":[]}"#.as_slice(),
        b"invalid json",
        br#"{"diagrams":[null]}"#,
    ] {
        session.routes.insert(
            "/api/diagrams".into(),
            RouteEntry {
                body: Rc::new(body.to_vec()),
                media_type: "application/json".into(),
            },
        );
        let file = PortableReplay::from_session(&session).unwrap();
        assert!(
            file.context
                .diagram_catalog
                .as_ref()
                .unwrap()
                .views
                .is_empty()
        );
        assert!(!super::super::observations::has_drawings(&file.context));
    }
}

#[test]
fn portable_outline_retains_later_mode_templates_only_if_no_saved_drawing_was_supplied() {
    let mut doc = json!({"format":"seds-replay","samples":[
        {"timestamp_ms":10,"sender_id":"Desk","data_type":"COUNT","values":[2]},
        {"timestamp_ms":20,"sender_id":"Desk","data_type":"COUNT","values":[3]}],
        "vehicle_geometry":{"schema":"gs26.vehicle_geometry","version":1,"source":{"kind":"notebook"},
            "length_m":1.0,"diameter_m":0.5,"profile":[[0,0.25],[1,0.25]]},
        "replay_context":{"mode_timeline":[{"from_ms":15,"mode":"normal"}]}
    });
    let read = |doc: &Value| {
        let session = replay_file::open("desk.json", &doc.to_string()).unwrap();
        PortableReplay::from_session(&session).unwrap().context
    };
    let ctx = read(&doc);
    assert_eq!(ctx.mode_source, "inferred");
    assert!(ctx.diagram_catalog.as_ref().unwrap().geometry.is_some());
    assert!(super::super::observations::has_drawings(&ctx));
    doc["replay_context"]["diagram_catalog"] = json!({"origin":"capture","diagrams":[]});
    assert!(!super::super::observations::has_drawings(&read(&doc)));
}
