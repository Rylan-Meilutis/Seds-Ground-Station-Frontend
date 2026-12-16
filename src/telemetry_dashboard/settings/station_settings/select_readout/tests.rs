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
    let field = &catalog.0[0];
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
        (false, None, NOT_SET),
        (true, None, UNAVAILABLE),
        (true, Some("retired"), UNAVAILABLE),
        (false, Some("one"), UNAVAILABLE),
    ] {
        let mut row = desk(configured, value);
        row["default"] = json!("one");
        let catalog = Catalog::from_wire(json!({"settings":[row]})).unwrap();
        assert!(catalog.0[0].selected().is_none());
        assert_eq!(catalog.0[0].missing_label(), caption);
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
    assert_eq!(valid.0[0].missing_label(), NOT_SET);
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
