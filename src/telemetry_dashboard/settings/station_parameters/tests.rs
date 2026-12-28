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
    #[props(default = "mission".to_string())]
    section: String,
}

#[allow(non_snake_case)]
fn Host(props: HostProps) -> Element {
    let cards: Vec<(String, Vec<Parameter>)> = groups(&props.list, &props.section)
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
    render_section(list, "mission")
}

fn render_section(list: List, section: &str) -> String {
    let section = section.to_string();
    let mut dom = VirtualDom::new_with_props(Host, HostProps { list, section });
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

fn named(id: &str, choices: serde_json::Value, control: Option<&str>) -> Parameter {
    let mut row = serde_json::json!({
        "id":id,"label":"Mode","section":"network","group":"Modes","type":"integer",
        "min":0,"max":5,"step":1,"default":0,"value":0,"editable":true,"choices":choices
    });
    if let Some(control) = control {
        row["control"] = control.into();
    }
    serde_json::from_value(row).unwrap()
}

fn options(count: usize) -> serde_json::Value {
    (0..count)
        .map(|v| serde_json::json!({"value":v,"label":format!("Option {v}")}))
        .collect()
}

#[test]
fn ordinary_rows_honour_the_station_control_and_choices() {
    let list = operator();
    let audio = groups(&list, "network");
    let (name, items) = audio
        .iter()
        .find(|(name, _)| name == "Stream audio")
        .expect("the stream audio card");
    assert_eq!(name, "Stream audio");
    let ids: Vec<&str> = items.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["stream_voice_levelling", "stream_voice_level_dbfs"]);
    let levelling = items[0];
    assert_eq!(levelling.control.as_deref(), Some("boolean"));
    let labels: Vec<&str> = levelling.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["On", "Off"]);
    assert_eq!(control_of(levelling), Control::Switch);
    assert_eq!(control_of(items[1]), Control::Number, "a plain range");
    // The settings select rule: three or fewer named values are buttons,
    // more is a select.
    assert_eq!(control_of(&named("m3", options(3), None)), Control::Buttons);
    assert_eq!(
        control_of(&named("m4", options(4), Some("choice"))),
        Control::Select
    );
    // A description this app does not understand stays a checked number field.
    assert_eq!(
        control_of(&named("bad", options(3), Some("dial"))),
        Control::Number
    );
    assert_eq!(
        control_of(&named("bool", options(3), Some("boolean"))),
        Control::Number
    );
    assert_eq!(
        control_of(&named(
            "range",
            serde_json::json!([{"value":9,"label":"Nine"}]),
            None
        )),
        Control::Number,
        "a choice outside the range"
    );
}

#[test]
fn named_values_send_only_an_offered_choice_through_save() {
    let list = operator();
    let items: Vec<&Parameter> = list.parameters.iter().collect();
    let mut drafts = BTreeMap::new();
    drafts.insert(
        "stream_voice_levelling".to_string(),
        Draft::Text("0".into()),
    );
    assert_eq!(
        changes(&items, &drafts).unwrap(),
        BTreeMap::from([("stream_voice_levelling".to_string(), Some(0.0))])
    );
    let values = changes(&items, &drafts).unwrap();
    let (ids, from, to) = change_text(&items, &values);
    assert_eq!(ids, ["parameter:stream_voice_levelling"]);
    assert_eq!(from, "Level crew voices in the stream On");
    assert_eq!(to, "Level crew voices in the stream Off");
    let mut four = named("m4", options(4), None);
    four.choices[2].disabled_reason = Some("Needs the second camera.".into());
    let refs = vec![&four];
    let pick = |v: &str| {
        changes(
            &refs,
            &BTreeMap::from([("m4".to_string(), Draft::Text(v.into()))]),
        )
    };
    assert_eq!(pick("3").unwrap()["m4"], Some(3.0));
    assert_eq!(pick("4").unwrap_err(), "Choose an option for Mode.");
    assert_eq!(pick("2").unwrap_err(), "Mode: Needs the second camera.");
}

#[test]
fn a_boolean_row_renders_as_a_switch_and_many_choices_as_a_select() {
    let html = render_section(operator(), "network");
    assert!(
        html.contains("data-station-parameters-group=\"Stream audio\""),
        "{html}"
    );
    let row = html
        .split("data-station-parameter=\"stream_voice_levelling\"")
        .nth(1)
        .and_then(|rest| rest.split("data-station-parameter=\"").next())
        .expect("the levelling row");
    assert!(row.contains("role=\"switch\""), "{row}");
    assert!(
        row.contains("type=\"checkbox\"") && row.contains("aria-checked=\"true\""),
        "{row}"
    );
    assert!(
        row.contains(">On<"),
        "the station's label for the current value: {row}"
    );
    assert!(
        !row.contains("type=\"number\"") && !row.contains("inputmode"),
        "{row}"
    );
    assert!(row.contains("data-station-parameter-switch"), "{row}");
    let mut list = operator();
    let mut four = named("m4", options(4), None);
    four.choices[2].disabled_reason = Some("Needs the second camera.".into());
    list.parameters.push(four);
    list.parameters.push(named("m3", options(3), None));
    let html = render_section(list, "network");
    let select = html.split("data-station-parameter=\"m4\"").nth(1).unwrap();
    assert!(select.contains("<select"), "{select}");
    assert!(
        select.contains("Option 2 (Needs the second camera.)"),
        "a disabled option says why: {select}"
    );
    let buttons = html.split("data-station-parameter=\"m3\"").nth(1).unwrap();
    assert!(
        buttons.contains("aria-pressed=true") && !buttons.contains("<select"),
        "{buttons}"
    );
}
