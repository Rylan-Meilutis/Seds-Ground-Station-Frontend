use super::super::saved_replay::{Sample, frame_at};
use super::*;
use crate::telemetry_dashboard::live_diagrams::derive::{Inputs, Value as DisplayValue};
use serde_json::{Value, json};

fn sample(ty: &str, sender: &str, at: i64) -> Sample {
    Sample {
        data_type: ty.into(),
        sender_id: sender.into(),
        timestamp_ms: at,
        values: vec![Some(7.)],
        ..Default::default()
    }
}
fn report(ty: &str, at: i64, doc: Value) -> Sample {
    Sample {
        diagnostic: Some(doc),
        ..sample(ty, "Desk", at)
    }
}

#[test]
fn sparse_verified_drawings_survive_unrelated_malformed_catalog_members() {
    let doc = json!({"origin":"export","diagrams":[null,"bad",8,{"schema":1,"id":"meter","title":"Water meter","view_box":[0,0,100,100]}]});
    let catalog = Catalog::read(&doc, "export");
    assert_eq!(catalog.views.len(), 1);
    assert_eq!(catalog.views[0].id, "meter");
    assert!(Catalog::read(&doc, "unknown").views.is_empty());
}

#[test]
fn recorded_vehicle_slot_draws_only_an_archive_supplied_outline() {
    let mut catalog = Catalog::read(
        &json!({"diagrams":[{
            "schema":1,"id":"notebook","title":"Notebook drawing","view_box":[0,0,300,200],
            "frames":[{"id":"sample","label":"Sample","x":5,"y":5,"w":100,"h":100,
                "vehicle":{"x":20,"y":20,"w":50,"h":50}}]
        }]}),
        "capture",
    );
    let render = |catalog| {
        let mut dom = VirtualDom::new_with_props(
            Panel,
            PanelProps {
                catalog,
                frame: Frame::default(),
                theme: ThemeConfig::default(),
                igt: false,
                preferred: "notebook".into(),
            },
        );
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    };
    let missing = render(catalog.clone());
    assert!(missing.contains("data-diagram=\"notebook\""));
    assert!(!missing.contains("data-vehicle="));
    let value = json!({"schema":"gs26.vehicle_geometry","version":1,
        "source":{"kind":"notebook","rocket":"Notebook outline"},
        "length_m":1,"diameter_m":0.5,"profile":[[0,0.25],[1,0.25]]});
    catalog.geometry = Some(Rc::new(
        crate::telemetry_dashboard::vehicle_geometry::parse(&value.to_string()).unwrap(),
    ));
    let supplied = render(catalog);
    assert!(supplied.contains("data-vehicle=\"sample\""));
    assert!(supplied.contains("data-vehicle-source=\"notebook\""));
    assert!(supplied.contains("Notebook outline"));
}

#[test]
fn unobserved_bindings_and_template_defaults_stay_unknown() {
    let catalog = Catalog::read(
        &json!({"diagrams":[{"schema":1,"id":"indoor","title":"Utility","view_box":[0,0,100,100],
       "readings":[{"id":"fallback","x":10,"y":10,"label":"Gauge","value":{"unavailable":true}},
                   {"id":"setpoint","x":40,"y":10,"label":"Nominal","value":{"constant":3}}]}]}),
        "mode_template",
    );
    let (_, rows) = presentation(
        &catalog.views[0],
        &Observations {
            frame: &Frame::default(),
            igt: false,
        },
    );
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|r| r.value == "Unknown" && r.state == "unknown")
    );
}

#[test]
fn null_overrange_expiry_duplicate_sender_and_future_rows_are_distinct() {
    let mut old = sample("LEVEL", "West", 3);
    old.valid_until_ms = Some(6);
    let mut null = sample("LEVEL", "East", 4);
    null.values = vec![None];
    let mut over = sample("LEVEL", "North", 4);
    over.over_range = 1;
    let rows = [old, null, over, sample("LEVEL", "West", 10)];
    let first = frame_at(&[], &rows, 6);
    let input = Observations {
        frame: &first,
        igt: false,
    };
    assert_eq!(
        input.telemetry("LEVEL", Some("West"), 0).unwrap().value,
        DisplayValue::Num(7.)
    );
    assert_eq!(input.telemetry("LEVEL", Some("East"), 0), None);
    assert!(matches!(
        input.telemetry("LEVEL", Some("North"), 0).unwrap().value,
        DisplayValue::OverRange(_)
    ));
    assert_eq!(input.telemetry("LEVEL", None, 0), None);
    let expired = frame_at(&[], &rows, 7);
    assert_eq!(
        Observations {
            frame: &expired,
            igt: false
        }
        .telemetry("LEVEL", Some("West"), 0),
        None
    );
    let mut only = frame_at(&[], &rows, 3);
    only.ambiguous_types.insert("LEVEL".into());
    assert_eq!(
        Observations {
            frame: &only,
            igt: false
        }
        .telemetry("LEVEL", None, 0),
        None
    );
}

#[test]
fn health_and_membership_use_only_latest_recorded_observation() {
    let net = "REC_NETWORK_STATE";
    let gap = "REC_DIAGNOSTIC_GAP";
    let full = report(
        net,
        100,
        json!({"topology_valid":true,"topology_encoding":"node-table-v1",
        "nodes":[0],"node_table":[{"sender":"East"}],"health":[{"sender_id":"North","healthy":false}]}),
    );
    let lost = report(gap, 200, json!({"quality":"gap"}));
    let seen = frame_at(&[], &[full.clone()], 110);
    let inputs = Observations {
        frame: &seen,
        igt: false,
    };
    assert_eq!(
        inputs.board("North").unwrap().value,
        DisplayValue::Bool(false)
    );
    assert_eq!(
        inputs.board("East").unwrap().value,
        DisplayValue::Bool(true)
    );
    assert_eq!(inputs.board("South"), None);
    let newer = frame_at(&[], &[full, lost], 225);
    assert_eq!(
        Observations {
            frame: &newer,
            igt: false
        }
        .board("East"),
        None
    );
    let mut abbreviated = report(
        gap,
        300,
        json!({"topology_valid":false,"health":[{"sender_id":"South","healthy":true}]}),
    );
    abbreviated.valid_until_ms = Some(320);
    for (at, expected) in [(301, true), (325, false)] {
        let state = frame_at(&[], std::slice::from_ref(&abbreviated), at);
        assert_eq!(
            Observations {
                frame: &state,
                igt: false
            }
            .board("South")
            .is_some(),
            expected
        );
    }
}

#[test]
fn an_inferred_mode_remains_unknown_for_old_sources() {
    let context: ReplayContext =
        serde_json::from_value(json!({"mode_source":"inferred","recorded_mode":"normal"})).unwrap();
    assert!(saved_catalog(&context).views.is_empty());
}

#[test]
fn later_mode_record_cannot_advance_mode_before_its_timestamp() {
    assert!(!Timeline::new([(120, true)].into_iter()).at(119, true));
    assert!(Timeline::new([(120, true)].into_iter()).at(120, false));
    assert!(Timeline::new(std::iter::empty()).at(1, true));
}

#[test]
fn sorted_mode_history_uses_the_last_same_time_observation_and_rewinds() {
    let timeline = Timeline::new([(75, false), (25, false), (25, true)].into_iter());
    for (at, expected) in [
        (99, false),
        (25, true),
        (24, false),
        (74, true),
        (75, false),
    ] {
        assert_eq!(timeline.at(at, false), expected, "cursor {at}");
    }
}
