use super::*;
use serde_json::json;

fn row(id: &str) -> Value {
    json!({"id":id,"label":"Display rows","group":"Shared display","section":"network","type":"integer","min":1,"max":30,"step":1,"default":5,"value":10,"configured":true,"editable":true,"choices":[{"value":5,"label":"Compact"},{"value":10,"label":"Expanded"},{"value":20,"label":"Expanded"}]})
}
fn catalog(rows: Vec<Value>) -> List {
    serde_json::from_value(
        json!({"version":1,"revision":7,"schema_revision":"description-a","parameters":rows}),
    )
    .unwrap()
}
fn edit(list: &List, value: &str) -> Edits {
    let mut edits = Edits::default();
    edits.edit(&list.site, "site.rows", Draft::Text(value.into()));
    edits
}

#[test]
fn site_choices_use_the_stable_value_and_require_both_original_revisions() {
    let original = catalog(vec![row("site.rows")]);
    let draft = edit(&original, "20");
    let body = draft.update(&original.site, "network").unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(body).unwrap(),
        json!({"expected_revision":7,"expected_schema_revision":"description-a","values":{"site.rows":20.0}})
    );
    assert!(
        edit(&original, "11")
            .update(&original.site, "network")
            .is_err()
    );
    assert!(
        edit(&original, "10")
            .update(&original.site, "network")
            .unwrap()
            .is_none()
    );
    let mut reordered = row("site.rows");
    reordered["choices"].as_array_mut().unwrap().reverse();
    let mut changed = catalog(vec![reordered]);
    assert_eq!(
        draft
            .update(&changed.site, "network")
            .unwrap()
            .unwrap()
            .values["site.rows"],
        Some(20.)
    );
    changed.site.schema = Some("description-b".into());
    assert!(draft.update(&changed.site, "network").is_err());
    changed.site.schema = original.site.schema.clone();
    changed.site.revision = Some(8);
    assert!(draft.update(&changed.site, "network").is_err());
}

#[test]
fn site_values_stay_separate_from_old_settings_and_unavailable_descriptions() {
    let list = catalog(vec![row("old-field"), row("site.rows")]);
    assert_eq!(list.parameters.len(), 1);
    assert_eq!(list.parameters[0].id, "old-field");
    assert!(list.site.visible("network"));
    assert!(!list.site.visible("weather"));
    let mut future = row("site.rows");
    future["control"] = json!("future-control");
    let mut malformed = row("site.rows");
    malformed["choices"] = json!("invalid");
    for bad in [future, malformed] {
        let mixed = catalog(vec![row("old-field"), bad]);
        assert_eq!(mixed.parameters.len(), 1);
        assert!(mixed.site.blocked().is_some());
    }
    let stale: List =
        serde_json::from_value(json!({"version":1,"parameters":[row("site.rows")]})).unwrap();
    assert!(stale.site.blocked().is_some());
    let prior: List =
        serde_json::from_value(json!({"version":1,"revision":1,"parameters":[row("old-field")]}))
            .unwrap();
    assert!(!prior.site.visible("network"));
    assert!(
        catalog(vec![row("site.rows"), row("site.rows")])
            .site
            .blocked()
            .is_some()
    );
}

#[test]
fn site_numeric_boolean_resets_permissions_and_bounds_follow_each_description() {
    let mut bounded = row("site.rows");
    bounded.as_object_mut().unwrap().remove("choices");
    let list = catalog(vec![bounded]);
    assert!(edit(&list, "31").update(&list.site, "network").is_err());
    assert!(edit(&list, "4.5").update(&list.site, "network").is_err());
    let mut reset = Edits::default();
    reset.edit(&list.site, "site.rows", Draft::Default);
    assert_eq!(
        reset.update(&list.site, "network").unwrap().unwrap().values["site.rows"],
        None
    );
    let mut viewer = list.clone();
    viewer.site.rows[0].parameter.editable = false;
    viewer.site.rows[0].disabled_reason = Some("Shared display settings are read only.".into());
    assert_eq!(
        reset.update(&viewer.site, "network").unwrap_err(),
        "Shared display settings are read only."
    );
    assert!(reset.update(&list.site, "weather").is_err());
    let boolean = json!({"id":"site.labels","label":"Show labels","section":"network","type":"integer","min":0,"max":1,"step":1,"value":0,"default":1,"editable":true,"control":"boolean","choices":[{"value":1,"label":"Visible"},{"value":0,"label":"Hidden"}]});
    let bools = catalog(vec![boolean]);
    assert!(bools.site.blocked().is_none());
    let mut draft = Edits::default();
    draft.edit(&bools.site, "site.labels", Draft::Text("1".into()));
    assert_eq!(
        draft
            .update(&bools.site, "network")
            .unwrap()
            .unwrap()
            .values["site.labels"],
        Some(1.0)
    );
}

#[test]
fn site_refusals_find_the_station_reason_even_after_a_large_current_catalog() {
    let body =
        json!({"current":{"padding":"x".repeat(500)},"message":"The displayed choices changed."})
            .to_string();
    assert_eq!(refusal(409, &body), "The displayed choices changed.");
    assert_eq!(
        refusal(403, "This account may only read."),
        "This account may only read."
    );
    assert_eq!(
        refusal(500, "<html>"),
        "The station refused the request (HTTP 500)."
    );
}

#[test]
fn site_save_is_confirmed_only_by_a_matching_authoritative_read() {
    let mut list = catalog(vec![row("site.rows")]);
    let update = edit(&list, "20")
        .update(&list.site, "network")
        .unwrap()
        .unwrap();
    assert!(!list.site.confirms(&update));
    list.site.rows[0].parameter.value = 20.;
    list.site.revision = Some(8);
    assert!(list.site.confirms(&update));
    list.site.schema = Some("different".into());
    assert!(!list.site.confirms(&update));
}

#[test]
fn site_refresh_failures_keep_last_values_without_allowing_a_write() {
    let mut list = catalog(vec![row("site.rows")]);
    let draft = edit(&list, "20");
    assert!(list.site.mark_stale("HTTP 503: Reading paused."));
    assert!(
        draft
            .update(&list.site, "network")
            .unwrap_err()
            .contains("Reading paused.")
    );
    assert_eq!(list.site.rows[0].parameter.value, 10.);
    assert!(!list.site.mark_stale("A later failure."));
    assert!(!Catalog::default().mark_stale("Reading paused."));
}

fn render_field(row: Preference, disabled: bool) -> String {
    use dioxus::prelude::*;
    #[derive(Props, Clone, PartialEq)]
    struct FieldProps {
        row: Preference,
        disabled: bool,
    }
    #[allow(non_snake_case)]
    fn Field(props: FieldProps) -> Element {
        rsx! {
            view::PreferenceField { row: props.row, draft: None, disabled: props.disabled, reset: 0, on_edit: |_| {} }
        }
    }
    let mut dom = VirtualDom::new_with_props(Field, FieldProps { row, disabled });
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn a_site_boolean_row_is_the_same_switch_as_an_ordinary_row() {
    let boolean = json!({"id":"site.labels","label":"Show labels","group":"Shared display","section":"network","type":"integer","min":0,"max":1,"step":1,"value":1,"default":1,"editable":true,"control":"boolean","choices":[{"value":0,"label":"Hidden"},{"value":1,"label":"Visible"}]});
    let list = catalog(vec![boolean]);
    let labels = list.site.rows[0].clone();
    let html = render_field(labels.clone(), false);
    assert!(html.contains("role=\"switch\""), "{html}");
    assert!(
        html.contains("type=\"checkbox\"") && html.contains("aria-checked=\"true\""),
        "{html}"
    );
    assert!(html.contains("data-site-preference-switch"), "{html}");
    assert!(
        html.contains(">Visible<"),
        "the current choice's label: {html}"
    );
    assert!(!html.contains("aria-pressed"), "no button pair: {html}");
    assert!(!html.contains(">Hidden<"), "{html}");
    let html = render_field(labels, true);
    assert!(
        html.contains("role=\"switch\"") && html.contains("disabled"),
        "{html}"
    );
    // A three-choice row stays a button group.
    let html = render_field(catalog(vec![row("site.rows")]).site.rows[0].clone(), false);
    assert!(
        html.contains("aria-pressed") && !html.contains("role=\"switch\""),
        "{html}"
    );
}
