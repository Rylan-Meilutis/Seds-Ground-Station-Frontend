use super::*;
use serde_json::json;

fn desk(configured: bool, value: Option<&str>) -> Value {
    json!({"id":"desk","type":"select","label":"Desk style","section":"mission","group":"Paper","options":[
        {"label":"Printed","value":"one","disabled":false},{"label":"Printed","value":"two","disabled":true,"reason":"This sheet is handwritten."}],
        "editable":true,"help":"Desk display.","value":value,"configured":configured})
}

#[test]
fn saved_choice_joins_by_value_and_reports_the_existing_disabled_reason() {
    let catalog = Catalog::from_wire(json!({"settings":[desk(true,Some("two"))]})).unwrap();
    assert!(catalog.contains("mission"));
    let field = &catalog.fields[0];
    let picked = field.selected().unwrap();
    assert_eq!(picked.value, "two");
    assert_eq!(picked.label, "Printed");
    assert_eq!(picked.caption(), "Printed — This sheet is handwritten.");
    assert_eq!(picked.reason(), Some("This sheet is handwritten."));
    assert!(field.option_notes().contains("This sheet is handwritten."));
    assert!(field.selected().unwrap().disabled);
}

#[test]
fn implicit_defaults_conflicting_selections_and_retired_options_remain_distinct() {
    for (configured, value, caption) in [
        // Implicit choices are covered by the station default test below.
        (true, None, UNAVAILABLE),
        (true, Some("retired"), UNAVAILABLE),
        (false, Some("one"), UNAVAILABLE),
    ] {
        let mut row = desk(configured, value);
        row["default"] = json!("one");
        let catalog = Catalog::from_wire(json!({"settings":[row]})).unwrap();
        assert!(catalog.fields[0].selected().is_none());
        assert_eq!(catalog.fields[0].missing_label(), caption);
    }
}

#[test]
fn unreadable_select_rows_do_not_silently_choose_an_option() {
    let mut row = desk(true, Some("two"));
    row["options"][0]["value"] = json!("two");
    assert!(Catalog::from_wire(json!({"settings":[row]})).is_err());
    assert!(Catalog::from_wire(json!({"settings":[{"type":"select"}]})).is_err());
    assert!(
        !Catalog::from_wire(json!({"settings":[{"type":"number"}]}))
            .unwrap()
            .contains("mission")
    );
}

#[test]
fn diagnostic_bodies_stay_out_of_choice_read_and_write_notices() {
    for body in [
        "unexpected diagnostic",
        r#""private upstream message""#,
        "<html>Gateway log</html>",
        r#"{"error":"Internal detail","reason":null}"#,
        r#"{"reason":"   ","message":42}"#,
    ] {
        assert_eq!(read_error(500, body), "Station choices unavailable.");
        assert_eq!(edit::refusal(500, body), "Could not save this setting.");
    }
    let body = r#"{"reason":" ","message":"  The desk has moved. "}"#;
    assert_eq!(read_error(403, body), "The desk has moved.");
    assert_eq!(edit::refusal(409, body), "The desk has moved.");
}

#[test]
fn refusal_status_reasons_are_distinct_from_unavailable_routes() {
    assert!(matches!(from_reply(404, ""), Read::Loaded(c) if c.is_empty()));
    assert_eq!(
        read_error(403, r#"{"reason":"Office readers only."}"#),
        "Office readers only."
    );
    assert_ne!(read_error(403, ""), read_error(500, ""));
}

#[test]
fn unknown_sections_can_be_discovered_without_granting_editor_access() {
    let mut a = desk(false, None);
    a["section"] = json!("paper-trays");
    let mut b = a.clone();
    b["id"] = json!("shelf");
    let c = Catalog::from_wire(json!({"settings":[a,b]})).unwrap();
    assert_eq!(c.extra_sections(), [("desk", "paper-trays")]);
}
#[test]
fn an_old_app_shell_differs_from_broken_station_json() {
    for body in [
        "<!DOCTYPE html><html></html>",
        "  <HTML lang='en'>",
        "<html></html>",
    ] {
        assert!(matches!(from_reply(200,body),Read::Loaded(c) if c.is_empty()));
    }
    for body in ["paper source unavailable", "{broken", "null", ""] {
        assert_eq!(from_reply(200, body), Read::Unavailable(UNREADABLE.into()));
    }
}

#[test]
fn missing_value_is_not_an_unset_choice_and_duplicate_setting_ids_are_invalid() {
    let mut field = desk(false, None);
    assert!(Catalog::from_wire(json!({"settings":[field.clone(),field.clone()]})).is_err());
    field.as_object_mut().unwrap().remove("value");
    assert!(Catalog::from_wire(json!({"settings":[field]})).is_err());
    let valid = Catalog::from_wire(json!({"settings":[desk(false,None)]})).unwrap();
    assert_eq!(valid.fields[0].missing_label(), NO_SELECTION);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn same_username_and_grants_cannot_display_a_previous_credentials_readout() {
    use crate::{auth, telemetry_dashboard as dashboard};
    auth::hold_station_identity_for_test();
    let mut dom = VirtualDom::new(|| rsx! {div{}});
    dom.rebuild_in_place();
    dom.in_scope(ScopeId::ROOT, || {
        let prior_session = auth::current_session();
        let prior_status = auth::current_status();
        *dashboard::DASHBOARD_LIFE.write() = dashboard::DashboardLife::new_alive();
        let sign_in = |fixture: &str| {
            auth::set_current_session(auth::StoredAuthSession {
                token: fixture.to_owned(),
                remember_me: false,
                session: auth::SessionStatus {
                    authenticated: true,
                    username: Some("Desk librarian".to_owned()),
                    permissions: auth::Permissions {
                        view_data: true,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            })
        };
        let observe = || Observation {
            status: edit::Status::Ready,
            writer: None,
            scope: "reading room".into(),
            owner: Some(
                recording_download::ExportOwner::capture_observer_selected(|| true).unwrap(),
            ),
            read: Read::Loaded(
                Catalog::from_wire(json!({"settings":[desk(true,Some("one"))]})).unwrap(),
            ),
        };
        sign_in("original-desk-fixture");
        let old = observe();
        assert!(old.for_scope("reading room").is_some());
        sign_in("replacement-desk-fixture");
        assert!(
            old.for_scope("reading room").is_none(),
            "A retired observer must withhold the earlier choices"
        );
        assert!(observe().for_scope("reading room").is_some());
        match prior_session {
            Some(prior) => auth::set_current_session(prior),
            None => auth::set_logged_out_status(prior_status),
        }
    });
}

#[test]
fn a_known_default_is_visible_without_a_saved_value_and_is_never_guessed() {
    let mut row = desk(false, None);
    let unselected = Catalog::from_wire(json!({"settings":[row.clone()]})).unwrap();
    assert!(unselected.fields[0].selected().is_none());
    row["default"] = json!("one");
    let default = Catalog::from_wire(json!({"settings":[row.clone()]})).unwrap();
    let choice = default.fields[0].selected().unwrap();
    assert!(choice.is_default);
    assert_eq!(choice.value, "one");
    row["default"] = json!("removed");
    let removed = Catalog::from_wire(json!({"settings":[row]})).unwrap();
    assert!(removed.fields[0].selected().is_none());
    assert_eq!(removed.fields[0].missing_label(), UNAVAILABLE);
}

#[test]
fn option_ids_survive_missing_labels_and_are_not_confused_by_duplicate_captions() {
    let mut row = desk(false, None);
    row["options"] = json!([
        {"id":"stock_20","disabled":false, "is_default":true},
        {"id":"stock_17","label":"Small","disabled":false},
        {"id":"stock_21","label":"Small","disabled":false}
    ]);
    let list = Catalog::from_wire(json!({"settings":[row.clone()]})).unwrap();
    let selected = list.fields[0].selected().unwrap();
    assert_eq!(selected.value, "stock_20");
    assert_eq!(selected.label, "stock_20");
    assert!(list.fields[0].option_notes().contains("Small (stock_21)"));
    row["options"][1]["is_default"] = json!(true);
    assert_eq!(
        Catalog::from_wire(json!({"settings":[row.clone()]})),
        Err(INCOMPLETE.into())
    );
    row["options"][1]["is_default"] = json!(false);
    row["default"] = json!("stock_21");
    assert_eq!(
        Catalog::from_wire(json!({"settings":[row]})),
        Err(INCOMPLETE.into())
    );
}

#[test]
fn a_choice_change_is_limited_to_the_offered_value_revision_and_both_grants() {
    let mut row = desk(true, Some("two"));
    let mut list = Catalog::from_wire(json!({"settings":[row.clone()],"revision":8})).unwrap();
    let mut change = edit::Change {
        field: "desk".into(),
        value: "one".into(),
        revision: 8,
    };
    assert_eq!(
        list.update(&change, true).map(|proposal| proposal.body),
        Some(json!({"expected_revision":8,"values":{"desk":"one"}}))
    );
    assert_eq!(list.update(&change, false), None);
    list.fields[0].editable = false;
    assert_eq!(list.update(&change, true), None);
    list.fields[0].editable = true;
    for invalid in ["", "two", "retired"] {
        change.value = invalid.to_string();
        assert_eq!(list.update(&change, true), None);
    }
    change.value = "one".into();
    change.revision = 9;
    assert_eq!(list.update(&change, true), None);
    change.revision = 8;
    list.revision = None;
    assert_eq!(list.update(&change, true), None);
    row["value"] = json!("one");
    let same = Catalog::from_wire(json!({"settings":[row],"revision":8})).unwrap();
    assert_eq!(same.update(&change, true), None);
    assert!(!same.accepted(&change));
}

#[test]
fn a_refused_or_mismatched_response_never_becomes_an_acknowledged_selection() {
    let change = edit::Change {
        field: "desk".into(),
        value: "one".into(),
        revision: 12,
    };
    for (rev, value, ok) in [
        (11, "one", false),
        (12, "one", false),
        (13, "two", false),
        (13, "one", true),
    ] {
        let list = Catalog::from_wire(json!({"settings":[desk(true,Some(value))],"revision":rev}))
            .unwrap();
        assert_eq!(list.accepted(&change), ok);
    }
    assert!(Catalog::from_wire(json!({"reason":"Refused."})).is_err());
    assert_eq!(
        edit::refusal(409, r#"{"reason":"This desk changed."}"#),
        "This desk changed."
    );
    assert!(!edit::refusal(500, "unexpected diagnostic").contains("diagnostic"));
}

#[test]
fn only_supplied_file_information_adds_a_section_for_a_reader() {
    let empty = Catalog::from_wire(json!({"settings":[]})).unwrap();
    assert!(!empty.contains("mission"));
    let with_info =
        Catalog::from_wire(json!({"settings":[],"setup":{"motor":{"name":"Notebook.txt"}}}))
            .unwrap();
    assert!(with_info.contains("motor"));
    assert!(!with_info.contains("mission"));
    assert!(!with_info.is_empty());
    assert!(!with_info.contains("network"));
    assert_eq!(empty.metadata, FileMetadata::NotProvided);
}

#[test]
fn a_catalogue_cannot_grant_itself_an_edit_without_unique_settings_access() {
    use settings_access::{Access, Known};
    let grant = |pairs: &[bool]| {
        let rows: Vec<_> = pairs
            .iter()
            .map(|editable| json!({"id":"desk","section":"mission","editable":editable}))
            .collect();
        Known::Loaded(serde_json::from_value::<Access>(json!({"settings":rows})).unwrap())
    };
    for unavailable in [
        Known::Loading,
        Known::Failed("Refused.".into()),
        grant(&[]),
        grant(&[false]),
        grant(&[true, false]),
        grant(&[true, true]),
    ] {
        assert!(!edit::granted(&unavailable, "desk"));
    }
    assert!(edit::granted(&grant(&[true]), "desk"));
    assert!(!edit::granted(&grant(&[true]), "shelf"));
}

#[test]
fn reviewing_a_choice_again_detects_a_changed_grant_consequence_or_default() {
    let change = edit::Change {
        field: "desk".into(),
        value: "one".into(),
        revision: 8,
    };
    let mut field = desk(false, None);
    field["default"] = json!("two");
    let observe = |field: &Value| Observation {
        scope: "reading room".into(),
        owner: None,
        read: Read::Loaded(Catalog::from_wire(json!({"settings":[field], "revision":8})).unwrap()),
        status: edit::Status::Ready,
        writer: None,
    };
    let access = |editable: bool, level: &str, affects: &str| {
        settings_access::Known::Loaded(
            serde_json::from_value(json!({"settings":[
                {"id":"desk", "section":"mission", "label":"Desk style", "editable":editable,
                 "confirm":level, "affects":affects}
            ]}))
            .unwrap(),
        )
    };
    let initial = access(true, "required", "Notebook appearance.");
    let observed = observe(&field);
    for pending in [
        settings_access::Known::Loading,
        settings_access::Known::Failed("Account changed.".into()),
    ] {
        assert!(observed.review(&change, &pending).is_none());
    }
    let reviewed = observed.review(&change, &initial).unwrap();
    assert_eq!(reviewed.0.from, "Choice 2 of 2 (Printed)");
    assert_eq!(reviewed.0.to, "Choice 1 of 2 (Printed)");
    assert_eq!(
        reviewed.0.body,
        json!({"expected_revision":8,"values":{"desk":"one"}})
    );
    assert!(
        observed
            .review(&change, &access(false, "required", "Notebook appearance."))
            .is_none()
    );
    for other in [
        access(true, "none", "Notebook appearance."),
        access(true, "required", "Shared notebooks."),
    ] {
        assert_ne!(observed.review(&change, &other).unwrap(), reviewed);
    }
    field["default"] = Value::Null;
    let unselected = observe(&field).review(&change, &initial).unwrap();
    assert_ne!(unselected, reviewed);
    assert_eq!(unselected.0.from, NO_SELECTION);
    assert_eq!(unselected.0.to, "Printed");
}

fn sample_motor_list() -> Value {
    let mut fields = vec![];
    for id in ["flightforge_motor", "motor_grain"] {
        fields.push(json!({
            "id":id, "section":"mission", "group":"Notebook entries", "label":"Desk index",
            "type":"select", "configured":false, "value":null, "editable":true,
            "edit_permission":"send_commands",
            "options":[
                {"value":"desk","label":"Office","disabled":false},
                {"value":"drawer","label":"Drawer","disabled":false}
            ]
        }));
    }
    json!({"settings":fields,"revision":9,
       "setup":{"motor":{"name":"desk"},"grain":"desk","grain_source":"motor_file_default"}})
}

#[test]
fn authenticated_motor_catalogue_supplies_both_active_choices_and_edit_permissions() {
    use crate::telemetry_dashboard::settings::setting_confirm;
    let mut data = sample_motor_list();
    let list = Catalog::from_wire(data.clone()).unwrap();
    assert!(list.contains("motor"));
    assert!(!list.contains("mission"));
    let observe = |list| Observation {
        scope: "notebook".into(),
        owner: None,
        read: Read::Loaded(list),
        status: edit::Status::Ready,
        writer: None,
    };
    let view = observe(list.clone());
    for field in &list.fields {
        let active = field.selected().unwrap();
        assert_eq!(active.label, "Office");
        assert!(active.is_default);
        let change = edit::Change {
            field: field.id.clone(),
            value: "drawer".into(),
            revision: 9,
        };
        let (proposal, declaration) = view
            .review(&change, &settings_access::Known::Loading)
            .unwrap();
        assert_eq!(
            (proposal.from.as_str(), proposal.to.as_str()),
            ("Office", "Drawer")
        );
        assert_eq!(declaration.level, setting_confirm::Level::Required);
        assert_eq!(declaration.label, field.label);
        for effect in [
            "Predicted",
            "burn report",
            "live prediction",
            "reruns",
            "Simulator",
        ] {
            assert!(declaration.affects.contains(effect));
        }
        let mut changed = list.clone();
        changed
            .fields
            .iter_mut()
            .find(|f| f.id == field.id)
            .unwrap()
            .editable = false;
        assert!(
            observe(changed)
                .review(&change, &settings_access::Known::Loading)
                .is_none()
        );
        let mut response = list.clone();
        response.revision = Some(10);
        // Even an exact effective value cannot substitute for an explicit acknowledgement.
        assert!(!response.accepted(&edit::Change {
            value: "desk".into(),
            ..change
        }));
    }
    for row in data["settings"].as_array_mut().unwrap() {
        row["editable"] = json!(false);
    }
    let list = Catalog::from_wire(data).unwrap();
    let rows = list.fields.iter().collect::<Vec<_>>();
    assert_eq!(
        motor::read_only_notices(&rows, list.revision),
        ["You need permission to edit motor settings."]
    );
}

#[test]
fn active_values_remain_visible_without_alternatives_and_read_only_causes_are_scoped() {
    let mut data = sample_motor_list();
    data["settings"][0]["options"] = json!([]);
    data["settings"][1]["editable"] = json!(false);
    data["settings"][1]["disabled_reason"] = json!("Ask a librarian.");
    let list = Catalog::from_wire(data).unwrap();
    let rows = list.fields.iter().collect::<Vec<_>>();
    assert_eq!(rows[0].missing_label(), "desk");
    assert!(!rows[0].can_change(list.revision, true));
    assert_eq!(
        motor::read_only_notices(&rows, list.revision),
        [
            "Desk index — No alternatives available.",
            "Desk index — Ask a librarian."
        ]
    );
}

#[test]
fn active_captions_are_visible_without_matching_options_and_are_never_option_keys() {
    let mut data = sample_motor_list();
    data["setup"] = json!({
        "motor":{"name":"unlisted-file","label":"Office catalogue"},
        "grain_label":"Desk paper"
    });
    // A label is useful without an ID, even when it happens to match an offered value.
    data["settings"][0]["options"][0]["value"] = json!("Office catalogue");
    data["settings"][1]["options"][0]["value"] = json!("Desk paper");
    data["settings"][1]["options"][0]["is_default"] = json!(true);
    let list = Catalog::from_wire(data.clone()).unwrap();
    for (field, caption) in list.fields.iter().zip(["Office catalogue", "Desk paper"]) {
        assert!(field.selected().is_none());
        assert_eq!(field.missing_label(), caption);
    }

    data["setup"]["motor"]["name"] = json!("drawer");
    data["setup"]["grain"] = json!("retired-paper");
    data["setup"]["grain_label"] = json!("  ");
    let list = Catalog::from_wire(data).unwrap();
    assert_eq!(list.fields[0].selected().unwrap().label, "Drawer");
    assert_eq!(list.fields[1].missing_label(), "retired-paper");
}

#[test]
fn default_suffix_is_presented_once_and_never_part_of_the_stored_value() {
    let mut data = sample_motor_list();
    data["setup"]["grain"] = json!("drawer");
    data["setup"]["grain_source"] = json!("setting");
    data["settings"][1]["options"][0]["label"] = json!("Office (the motor file's default)");
    let list = Catalog::from_wire(data).unwrap();
    let row = &list.fields[1];
    assert_eq!(row.selected().unwrap().label, "Drawer");
    assert_eq!(row.options[0].caption(), "Office (Default)");
    let change = edit::Change {
        field: row.id.clone(),
        value: "desk".into(),
        revision: 9,
    };
    assert_eq!(
        list.update(&change, true).unwrap().body["values"]["motor_grain"],
        "desk"
    );
}

#[test]
fn a_refused_setup_can_offer_a_default_without_claiming_it_is_in_use() {
    let mut data = sample_motor_list();
    data["setup"] = json!({"refusal":"Select a file first.","grain":null,"motor":null});
    data["settings"][1]["default"] = json!("drawer");
    let list = Catalog::from_wire(data).unwrap();
    assert!(list.metadata.refused());
    let grain = &list.fields[1];
    assert_eq!(grain.selected(), None);
    assert!(grain.options[1].is_default);
    assert_eq!(grain.missing_label(), NO_SELECTION);
    let choose_default = edit::Change {
        field: grain.id.clone(),
        value: "drawer".into(),
        revision: 9,
    };
    assert_eq!(
        list.update(&choose_default, true).unwrap().from,
        NO_SELECTION
    );
}

#[test]
fn logging_prevents_double_submission_but_an_unconfirmed_audit_leaves_the_saved_value_usable() {
    let id = "flightforge_motor".to_owned();
    assert!(edit::Status::Recording(id.clone()).busy());
    assert!(!edit::Status::AuditUnconfirmed(id).busy());
    assert!(!edit::Status::Ready.busy());
}
