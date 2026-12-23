use super::*;
use crate::backend_contract::{decode, fixture};

fn operator() -> List {
    decode("station-parameters/list-operator")
}

#[test]
fn the_station_list_decodes_and_groups_into_cards() {
    let list = operator();
    assert_eq!(list.version, 1);
    let cards = groups(&list, "mission");
    assert_eq!(cards.len(), 2, "one card per group");
    // The fill and dump test's thresholds are their own group (station 487).
    let (test_name, test_items) = &cards[1];
    assert_eq!(test_name, "Fill and dump test");
    let test_ids: Vec<&str> = test_items.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        test_ids,
        [
            "fill_dump_empty_mass_kg",
            "fill_dump_empty_pressure_psi",
            "fill_dump_empty_hold_s",
            "fill_dump_fault_mass_kg"
        ]
    );
    let (name, items) = &cards[0];
    assert_eq!(name, "Fill system supply");
    let ids: Vec<&str> = items.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "n2_regulator_set_psi",
            "n2o_regulator_set_psi",
            "n2_bottle_psi"
        ],
        "both regulators, each with its own set pressure, in the station's order"
    );
    assert!(items.iter().all(|p| p.editable && !p.configured));
    assert!(groups(&list, "loadcells").is_empty());
    // An account that may not change them gets no card at all, not a
    // read-only one.
    let viewer: List = decode("station-parameters/list-viewer");
    assert!(viewer.parameters.iter().all(|p| !p.editable));
    assert!(groups(&viewer, "mission").is_empty());
}

#[test]
fn saved_values_conflicts_and_refusals_decode() {
    let saved: List = decode("station-parameters/put-saved");
    let n2o = saved
        .parameters
        .iter()
        .find(|p| p.id == "n2o_regulator_set_psi")
        .unwrap();
    assert_eq!((n2o.value, n2o.configured), (650.0, true));
    assert_eq!(n2o.updated_by.as_deref(), Some("operator"));
    assert!(updated_text(n2o).contains("Set by operator"));
    assert!(saved.revision > operator().revision);
    let invalid = fixture("station-parameters/put-invalid");
    let refusal = super::super::igt::refusal(&format!("HTTP 422: {invalid}"));
    assert_eq!(
        refusal,
        "N2O regulator set pressure must be between 0 and 1500 psi."
    );
    let forbidden = fixture("station-parameters/put-forbidden");
    assert!(
        super::super::igt::refusal(&format!("HTTP 403: {forbidden}"))
            .contains("requires command permission")
    );
    let conflict = fixture("station-parameters/put-conflict");
    let current: List = serde_json::from_value(conflict["current"].clone()).unwrap();
    assert_eq!(current.revision, saved.revision);
    let audit = fixture("station-parameters/audit");
    assert_eq!(audit["entries"].as_array().unwrap().len(), 2);
}

#[test]
fn values_are_checked_like_the_station_does() {
    let list = operator();
    let n2o = list
        .parameters
        .iter()
        .find(|p| p.id == "n2o_regulator_set_psi")
        .unwrap();
    assert_eq!(check(n2o, " 650 "), Ok(650.0));
    assert_eq!(check(n2o, "0"), Ok(0.0));
    assert_eq!(
        check(n2o, "1501"),
        Err("N2O regulator set pressure must be between 0 and 1500 psi.".into())
    );
    assert!(check(n2o, "-1").is_err());
    assert!(check(n2o, "abc").is_err());
    assert!(check(n2o, "NaN").is_err());
    assert_eq!(
        check(n2o, ""),
        Err("N2O regulator set pressure is required.".into())
    );
    assert_eq!(
        check(n2o, "  "),
        Err("N2O regulator set pressure is required.".into())
    );
    let mut whole = n2o.clone();
    whole.kind = "integer".into();
    assert_eq!(
        check(&whole, "1.5"),
        Err("N2O regulator set pressure must be a whole number.".into())
    );
}

#[test]
fn only_changed_values_are_sent() {
    let list = operator();
    let items: Vec<&Parameter> = list.parameters.iter().collect();
    let mut drafts = BTreeMap::new();
    assert!(changes(&items, &drafts).unwrap().is_empty());
    drafts.insert("n2_regulator_set_psi".into(), Draft::Text("1000".into()));
    assert!(changes(&items, &drafts).unwrap().is_empty(), "unchanged");
    drafts.insert("n2o_regulator_set_psi".into(), Draft::Text("700".into()));
    drafts.insert("n2_bottle_psi".into(), Draft::Default);
    assert_eq!(
        changes(&items, &drafts).unwrap(),
        BTreeMap::from([("n2o_regulator_set_psi".to_string(), Some(700.0))]),
        "a default at its default sends nothing"
    );
    drafts.insert("n2_bottle_psi".into(), Draft::Text("x".into()));
    assert!(changes(&items, &drafts).is_err());
    // A configured value returned to its default is sent as null.
    let saved: List = decode("station-parameters/put-saved");
    let items: Vec<&Parameter> = saved.parameters.iter().collect();
    let drafts = BTreeMap::from([("n2o_regulator_set_psi".to_string(), Draft::Default)]);
    assert_eq!(
        changes(&items, &drafts).unwrap(),
        BTreeMap::from([("n2o_regulator_set_psi".to_string(), None)])
    );
}

#[test]
fn an_unknown_section_shows_in_fill_and_launch() {
    let mut list = operator();
    list.parameters[0].section = "equipment".into();
    list.parameters[1].section = "loadcells".into();
    list.parameters[1].group = String::new();
    assert_eq!(section_of(&list.parameters[0]), "mission");
    assert_eq!(groups(&list, "loadcells")[0].0, "Station parameters");
    assert_eq!(groups(&list, "mission")[0].1.len(), 2);
    assert_eq!(format_value(2200.0), "2200");
    assert_eq!(format_value(802.5), "802.5");
}

#[derive(Props, Clone, PartialEq)]
struct HostProps {
    list: List,
}

#[allow(non_snake_case)]
fn Host(props: HostProps) -> Element {
    let cards: Vec<(String, Vec<Parameter>)> = groups(&props.list, "mission")
        .into_iter()
        .map(|(name, items)| (name, items.into_iter().cloned().collect()))
        .collect();
    rsx! {
        for (name, parameters) in cards {
            ParameterGroup {
                key: "{name}",
                name: name.clone(),
                parameters,
                revision: props.list.revision,
                theme: super::super::layout::ThemeConfig::default(),
                on_saved: move |_| {},
                on_reload: move |_| {},
            }
        }
    }
}

fn render(list: List) -> String {
    let mut dom = VirtualDom::new_with_props(Host, HostProps { list });
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn a_group_renders_one_card_with_help_behind_info() {
    let html = render(operator());
    assert!(
        html.contains("data-station-parameters-group=\"Fill system supply\""),
        "{html}"
    );
    assert!(html.contains("N2O regulator set pressure"));
    assert!(
        html.contains("About N2O regulator set pressure"),
        "help behind (i)"
    );
    assert!(
        html.contains("min=\"0\"") && html.contains("max=\"1500\"") && html.contains("step=\"5\"")
    );
    assert!(html.contains("value=\"750\""));
    assert!(html.contains("Default (750 psi)"));
    assert!(html.contains("data-station-parameters-save"));
    assert!(!html.contains("Read only"));
    // An account that may not change them sees no card at all.
    let viewer = render(decode("station-parameters/list-viewer"));
    assert!(
        !viewer.contains("data-station-parameters-group"),
        "{viewer}"
    );
    assert!(!viewer.contains("Read only") && !viewer.contains("data-station-parameters-save"));
}

#[test]
fn supply_warnings_decode_and_show_in_the_sections_they_name() {
    assert!(operator().warnings.is_empty(), "defaults: no warning");
    let saved: List = decode("station-parameters/put-saved");
    assert_eq!(
        saved.warnings.len(),
        1,
        "N2O regulator 650 psi below the 750 psi fill target"
    );
    let warning = &saved.warnings[0];
    assert_eq!(warning.id, "n2o_fill_target");
    assert_eq!((warning.target_psi, warning.regulator_psi), (750.0, 650.0));
    assert_eq!(warning.regulator, "n2o_regulator_set_psi");
    // Turbocharge off (the GSE default): the station checks the tank target
    // against the N2O regulator and says why.
    assert_eq!(warning.basis.as_deref(), Some("no_supercharge"));
    assert_eq!(
        warning.message,
        "N2O fill target 750 psi is above the N2O regulator set pressure 650 psi; it can't be reached (Supercharge is off, so the tank is not supercharged and reaches at most the N2O regulator set pressure and the N2O vapour pressure)."
    );
    // Shown where the fill target is set and where Turbocharge is configured.
    assert_eq!(warnings_in(&saved, "mission").len(), 1);
    assert_eq!(warnings_in(&saved, "sequences").len(), 1);
    assert!(warnings_in(&saved, "loadcells").is_empty());
    let mut gse = saved.clone();
    gse.warnings[0].sections = vec!["mission".into()];
    assert!(warnings_in(&gse, "sequences").is_empty());
    gse.warnings[0].sections = vec!["sequences".into(), "mission".into()];
    assert_eq!(warnings_in(&gse, "sequences").len(), 1);
    gse.warnings[0].sections.clear();
    assert_eq!(
        warnings_in(&gse, "mission").len(),
        1,
        "no section: Fill & launch"
    );
    assert!(warnings_in(&gse, "sequences").is_empty());
}

#[test]
fn configured_preferences_never_enter_legacy_single_revision_writes() {
    let list: List = serde_json::from_value(serde_json::json!({
        "version":1,"revision":3,"schema_revision":"invented-settings",
        "parameters":[{
            "id":"site.rows","section":"network","label":"Display rows","group":"Display",
            "type":"integer","min":1,"max":20,"value":5,"default":5,"editable":true
        }]
    }))
    .unwrap();
    assert!(
        groups(&list, "network").is_empty(),
        "a configured preference entered an editor that cannot pin its definition"
    );
}
