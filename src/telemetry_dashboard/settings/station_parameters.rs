//! Station parameters (GroundStation26 `docs/backend/station-parameters.md`):
//! equipment values set ahead of time, such as the N2 and N2O regulator set
//! pressures. The station serves them as one generic list; this renders
//! whatever the list holds, one card per group, in the Settings > Ground
//! Station section each parameter names. Nothing here is specific to a
//! parameter: a new one on the station appears without a UI change.
use super::station_settings_request;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod site;

pub(crate) const PATH: &str = "/api/station/parameters";

/// The section keys this dashboard shows parameters in; any other key is
/// shown in Fill & launch (`mission`).
const SECTIONS: [&str; 8] = [
    "mission",
    "loadcells",
    "sequences",
    "flight",
    "weather",
    "network",
    "safety",
    "administration",
];

/// One parameter as `GET /api/station/parameters` serves it.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Parameter {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub section: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub unit: String,
    /// `number` or `integer`.
    #[serde(rename = "type", default = "number")]
    pub kind: String,
    pub min: f64,
    pub max: f64,
    #[serde(default)]
    pub step: Option<f64>,
    pub default: f64,
    pub value: f64,
    #[serde(default)]
    pub configured: bool,
    #[serde(default)]
    pub help: String,
    /// `send_commands` or `admin`.
    #[serde(default)]
    pub edit_permission: String,
    #[serde(default)]
    pub editable: bool,
    #[serde(default)]
    pub updated_at_ms: Option<i64>,
    #[serde(default)]
    pub updated_by: Option<String>,
    /// Named values (`{value, label}`), present only for a parameter with
    /// them; shown as buttons, or a select past [`MAX_BUTTON_CHOICES`].
    ///
    /// [`MAX_BUTTON_CHOICES`]: super::form_controls::MAX_BUTTON_CHOICES
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
    /// `boolean` (an on/off switch: an `integer` 0-1 with two choices) or
    /// `choice`; any other value is shown as the number field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
}

/// One named value of a parameter.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Choice {
    pub value: f64,
    pub label: String,
    /// Shown but not choosable; the station's reason is shown with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled_reason: Option<String>,
}

/// How a parameter is edited, from its `control` and `choices`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    Number,
    /// `"control":"boolean"`: an on/off switch.
    Switch,
    /// Three or fewer choices: a button group.
    Buttons,
    /// More than three choices: a select.
    Select,
}

/// A value the parameter's range and type accept.
fn in_range(parameter: &Parameter, value: f64) -> bool {
    value.is_finite()
        && value >= parameter.min
        && value <= parameter.max
        && (parameter.kind != "integer" || value.fract() == 0.0)
}

/// Whether `choices` are usable: labelled, unique, each in range, with the
/// current value and the default among them.
pub(crate) fn choices_valid(parameter: &Parameter) -> bool {
    let choices = &parameter.choices;
    let offered = |value: f64| choices.iter().any(|c| c.value == value);
    !choices.is_empty()
        && choices.iter().enumerate().all(|(idx, choice)| {
            !choice.label.trim().is_empty()
                && in_range(parameter, choice.value)
                && !choices[..idx].iter().any(|c| c.value == choice.value)
        })
        && offered(parameter.value)
        && offered(parameter.default)
}

/// Whether `control` is one this app renders and its description fits it.
pub(crate) fn control_valid(parameter: &Parameter) -> bool {
    match parameter.control.as_deref() {
        None => true,
        Some("choice") => !parameter.choices.is_empty(),
        Some("boolean") => {
            parameter.kind == "integer"
                && parameter.min == 0.0
                && parameter.max == 1.0
                && parameter.step == Some(1.0)
                && parameter.choices.len() == 2
                && parameter
                    .choices
                    .iter()
                    .all(|c| c.value == 0.0 || c.value == 1.0)
        }
        _ => false,
    }
}

/// The control a parameter is edited with. A description this app does not
/// understand stays the range-checked number field.
pub(crate) fn control_of(parameter: &Parameter) -> Control {
    if parameter.choices.is_empty() || !control_valid(parameter) || !choices_valid(parameter) {
        return Control::Number;
    }
    if parameter.control.as_deref() == Some("boolean") {
        Control::Switch
    } else if parameter.choices.len() <= super::form_controls::MAX_BUTTON_CHOICES {
        Control::Buttons
    } else {
        Control::Select
    }
}

/// The label a value is shown with: its choice's, else the number and unit.
fn value_text(parameter: &Parameter, value: f64) -> String {
    if control_of(parameter) != Control::Number
        && let Some(choice) = parameter.choices.iter().find(|c| c.value == value)
    {
        return choice.label.clone();
    }
    with_unit(value, &parameter.unit)
}

/// A select option's text: a disabled choice carries its reason.
fn choice_text(choice: &Choice) -> String {
    match choice
        .disabled_reason
        .as_deref()
        .filter(|r| !r.trim().is_empty())
    {
        Some(reason) => format!("{} ({reason})", choice.label),
        None => choice.label.clone(),
    }
}

fn number() -> String {
    "number".into()
}

#[derive(Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(try_from = "site::WireList")]
pub(crate) struct List {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub parameters: Vec<Parameter>,
    /// Set points the station says are above their regulator.
    #[serde(default)]
    pub warnings: Vec<SupplyWarning>,
    site: site::Catalog,
}

/// A pressure set point above the regulator that feeds it, as the station
/// words it (a warning only). Shown in every section it names.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct SupplyWarning {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub target_psi: f64,
    #[serde(default)]
    pub regulator: String,
    #[serde(default)]
    pub regulator_label: String,
    #[serde(default)]
    pub regulator_psi: f64,
    /// Settings > Ground Station section keys; none: Fill & launch.
    #[serde(default)]
    pub sections: Vec<String>,
    /// For the nitrous tank target, the station's supercharge rule that
    /// chose the regulator (`supercharge`, `no_supercharge`,
    /// `supercharge_unknown`); shown only through `message`.
    #[serde(default)]
    pub basis: Option<String>,
    pub message: String,
}

/// The warnings shown in one section.
pub(crate) fn warnings_in<'a>(list: &'a List, section: &str) -> Vec<&'a SupplyWarning> {
    list.warnings
        .iter()
        .filter(|w| {
            if w.sections.is_empty() {
                section == "mission"
            } else {
                w.sections.iter().any(|s| s == section)
            }
        })
        .collect()
}

/// How often an open section re-reads the list, so a warning follows a fill
/// target or GSE setting changed elsewhere.
const REFRESH_MS: u64 = 2_000;

/// `PUT /api/station/parameters`: `None` returns a parameter to its default.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Update {
    pub expected_revision: u64,
    pub values: BTreeMap<String, Option<f64>>,
}

/// A value being edited: typed text, or "use the default".
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Draft {
    Text(String),
    Default,
}

/// The section a parameter is shown in.
pub(crate) fn section_of(parameter: &Parameter) -> &str {
    if SECTIONS.contains(&parameter.section.as_str()) {
        &parameter.section
    } else {
        "mission"
    }
}

/// The groups of one section in list order, each with its parameters.
/// Only the parameters this account may change (`editable`, the station's
/// decision): a parameter it may not change is not shown at all, and a group
/// left empty has no card.
pub(crate) fn groups<'a>(list: &'a List, section: &str) -> Vec<(String, Vec<&'a Parameter>)> {
    let mut out: Vec<(String, Vec<&Parameter>)> = Vec::new();
    for parameter in list
        .parameters
        .iter()
        .filter(|p| p.editable && section_of(p) == section)
    {
        let group = if parameter.group.trim().is_empty() {
            "Station parameters".to_owned()
        } else {
            parameter.group.clone()
        };
        match out.iter_mut().find(|(name, _)| *name == group) {
            Some((_, items)) => items.push(parameter),
            None => out.push((group, vec![parameter])),
        }
    }
    out
}

/// A number as typed into the field: no trailing ".0".
pub(crate) fn format_value(value: f64) -> String {
    let text = format!("{value}");
    text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
}

fn with_unit(value: f64, unit: &str) -> String {
    if unit.is_empty() {
        format_value(value)
    } else {
        format!("{} {unit}", format_value(value))
    }
}

/// The station's rule, checked before sending: a number, a whole number for
/// `integer`, inside `min..=max`.
pub(crate) fn check(parameter: &Parameter, text: &str) -> Result<f64, String> {
    if text.trim().is_empty() {
        return Err(format!("{} is required.", parameter.label));
    }
    let value: f64 = text
        .trim()
        .parse()
        .map_err(|_| format!("{} must be a number.", parameter.label))?;
    if !value.is_finite() {
        return Err(format!("{} must be a number.", parameter.label));
    }
    if parameter.kind == "integer" && value.fract() != 0.0 {
        return Err(format!("{} must be a whole number.", parameter.label));
    }
    if value < parameter.min || value > parameter.max {
        return Err(format!(
            "{} must be between {} and {}.",
            parameter.label,
            format_value(parameter.min),
            with_unit(parameter.max, &parameter.unit)
        ));
    }
    Ok(value)
}

/// The values to send for one group's drafts: only the changed ones. The
/// first invalid draft is the error.
pub(crate) fn changes(
    parameters: &[&Parameter],
    drafts: &BTreeMap<String, Draft>,
) -> Result<BTreeMap<String, Option<f64>>, String> {
    let mut out = BTreeMap::new();
    for parameter in parameters {
        match drafts.get(&parameter.id) {
            None => {}
            Some(Draft::Default) => {
                if parameter.configured {
                    out.insert(parameter.id.clone(), None);
                }
            }
            Some(Draft::Text(text)) => {
                let value = check(parameter, text)?;
                if value != parameter.value && control_of(parameter) != Control::Number {
                    match parameter.choices.iter().find(|c| c.value == value) {
                        None => return Err(format!("Choose an option for {}.", parameter.label)),
                        Some(Choice {
                            disabled_reason: Some(reason),
                            ..
                        }) if !reason.trim().is_empty() => {
                            return Err(format!("{}: {reason}", parameter.label));
                        }
                        Some(_) => {}
                    }
                }
                if value != parameter.value {
                    out.insert(parameter.id.clone(), Some(value));
                }
            }
        }
    }
    Ok(out)
}

/// The confirmation's ids (`parameter:<id>`), old and new text for a save.
pub(crate) fn change_text(
    parameters: &[&Parameter],
    values: &BTreeMap<String, Option<f64>>,
) -> (Vec<String>, String, String) {
    let (mut ids, mut from, mut to) = (Vec::new(), Vec::new(), Vec::new());
    for parameter in parameters {
        let Some(next) = values.get(&parameter.id) else {
            continue;
        };
        ids.push(format!("parameter:{}", parameter.id));
        from.push(format!(
            "{} {}",
            parameter.label,
            value_text(parameter, parameter.value)
        ));
        to.push(match next {
            Some(value) => format!("{} {}", parameter.label, value_text(parameter, *value)),
            None => format!(
                "{} default {}",
                parameter.label,
                value_text(parameter, parameter.default)
            ),
        });
    }
    (ids, from.join(", "), to.join(", "))
}

fn updated_text(parameter: &Parameter) -> String {
    match (&parameter.updated_by, parameter.configured) {
        (_, false) => format!("Default ({})", value_text(parameter, parameter.default)),
        (Some(by), true) => format!(
            "Set by {by}; default {}",
            value_text(parameter, parameter.default)
        ),
        (None, true) => format!("Default {}", value_text(parameter, parameter.default)),
    }
}

const CONFLICT_TEXT: &str = "Not saved: the station parameters changed since they were read. They have been reloaded; check the values and save again.";

/// An older station without the list answers 404: show nothing.
fn missing_route(error: &str) -> bool {
    error.contains("404") || error.to_ascii_lowercase().contains("not found")
}

/// The station parameters of one Settings > Ground Station section.
#[component]
pub(in crate::telemetry_dashboard) fn StationParameterCards(
    section: String,
    theme: super::layout::ThemeConfig,
    #[props(default)] site_only: bool,
    #[props(default)] context: String,
) -> Element {
    let mut reopen = use_signal(|| 0_u64);
    let station = super::UrlConfig::base_http();
    let account = super::settings_access::identity();
    let key = format!("{station}|{account}|{section}|{context}|{}", reopen());
    rsx! {
        for (view_key, _) in crate::telemetry_dashboard::list_keys::keyed([key], String::clone) {
            ParameterCatalogView {
                key:"{view_key}", section:section.clone(), theme:theme.clone(), site_only,
                on_reopen:move |_|reopen += 1,
            }
        }
    }
}

#[component]
fn ParameterCatalogView(
    section: String,
    theme: super::layout::ThemeConfig,
    site_only: bool,
    on_reopen: EventHandler<()>,
) -> Element {
    let factory = station_settings_request::use_factory();
    let mut list = use_signal(|| None::<Result<List, String>>);
    let mut reload = use_signal(|| 0_u64);
    // A read that was already in flight when an explicit read-back completed
    // cannot overwrite the newly confirmed rows with an older catalog.
    let mut applied = use_signal(|| 0_u64);
    use_effect(move || {
        let _ = reload();
        let generation = *applied.peek();
        spawn(async move {
            let fetched = factory.get::<List>(PATH).await;
            if factory.current() && generation == *applied.peek() {
                list.set(Some(fetched));
            }
        });
    });
    // Keep the warnings current while the page is open; a station without
    // the list (or an error) is not asked again until reopened.
    use_future(move || async move {
        loop {
            crate::telemetry_dashboard::clock::sleep_ms(REFRESH_MS).await;
            if !factory.current() {
                return;
            }
            if !matches!(&*list.peek(), Some(Ok(_))) {
                continue;
            }
            let generation = *applied.peek();
            let fetched = factory.get::<List>(PATH).await;
            if !factory.current() || generation != *applied.peek() {
                continue;
            }
            match fetched {
                Ok(next) if list.peek().as_ref() != Some(&Ok(next.clone())) => {
                    list.set(Some(Ok(next)))
                }
                Err(error) => {
                    let old = list.peek().clone();
                    if let Some(Ok(mut old)) = old
                        && old.site.mark_stale(&error)
                    {
                        list.set(Some(Ok(old)));
                    }
                }
                _ => {}
            }
        }
    });
    let current = list.read().clone();
    match current {
        None if site_only || section == "network" => rsx! {
            p { class:"gs-empty", role:"status", "data-site-preferences":"", "Loading station preferences…" }
        },
        None => rsx! {},
        Some(Err(error)) if missing_route(&error) => rsx! {},
        Some(Err(error)) if site_only || section == "network" => rsx! {
            section { class:"gs-card gs26-station-card", "data-site-preferences":"", "data-station-parameters-error":"",
                h3 { "Station preferences" }
                p { class:"gs-notice gs-notice--warn", role:"alert", "{super::igt::refusal(&error)}" }
                div {class:"gs-btn-row", button {r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_|on_reopen.call(()), "Reload"} }
            }
        },
        Some(Err(error)) => rsx! {
            section { class: "gs-card gs26-station-card", "data-station-parameters-error": "",
                p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;",
                    "Cannot read the station parameters: {super::igt::refusal(&error)}"
                }
            }
        },
        Some(Ok(loaded)) => {
            let cards: Vec<(String, Vec<Parameter>)> = groups(&loaded, &section)
                .into_iter()
                .map(|(name, items)| (name, items.into_iter().cloned().collect()))
                .collect();
            let cards = if site_only { Vec::new() } else { cards };
            let warnings: Vec<SupplyWarning> = warnings_in(&loaded, &section)
                .into_iter()
                .cloned()
                .collect();
            rsx! {
                if !site_only && !warnings.is_empty() {
                    section { class: "gs-card gs26-station-card", "data-station-supply-warnings": "",
                        h3 { "Set point above its regulator" }
                        for (warning_key, warning) in crate::telemetry_dashboard::list_keys::keyed(warnings, |warning| warning.id.to_string()) {
                            p { key: "{warning_key}", role: "alert", class: "gs-notice gs-notice--warn",
                                "data-station-supply-warning": "{warning.id}", style: "margin:0;",
                                "{warning.message}"
                            }
                        }
                        p { class: "gs26-station-note",
                            "A warning only: the station refuses and changes nothing because of it. Raise the regulator or lower the set point."
                        }
                    }
                }
                if loaded.site.visible(&section) {
                    site::SitePreferences {
                        catalog: loaded.site.clone(), section: section.clone(),
                        on_loaded: move |next: List| { applied += 1; list.set(Some(Ok(next))); }, on_reopen,
                    }
                }
                for (name_key, (name, items)) in crate::telemetry_dashboard::list_keys::keyed(cards, |(name, _)| name.to_string()) {
                    ParameterGroup {
                        key: "{name_key}",
                        name: name.clone(),
                        parameters: items,
                        revision: loaded.revision,
                        theme: theme.clone(),
                        on_saved: move |next: List| list.set(Some(Ok(next))),
                        on_reload: move |_| reload += 1,
                    }
                }
            }
        }
    }
}

#[component]
fn ParameterGroup(
    name: String,
    parameters: Vec<Parameter>,
    revision: u64,
    theme: super::layout::ThemeConfig,
    on_saved: EventHandler<List>,
    on_reload: EventHandler<()>,
) -> Element {
    let factory = station_settings_request::use_factory();
    let mut drafts = use_signal(BTreeMap::<String, Draft>::new);
    let mut sending = use_signal(|| false);
    let mut result = use_signal(|| None::<(bool, String)>);
    let refs: Vec<&Parameter> = parameters.iter().collect();
    let pending = changes(&refs, &drafts.read());
    // Typed values not saved yet: leaving Settings asks first.
    super::settings_navigation::use_unsaved_changes(name.clone(), !drafts.read().is_empty());
    let group_parameters = parameters.clone();
    let group_name = name.clone();
    let save = move |_| {
        if *sending.peek() {
            return;
        }
        let refs: Vec<&Parameter> = group_parameters.iter().collect();
        let values = match changes(&refs, &drafts.peek()) {
            Ok(values) if !values.is_empty() => values,
            _ => return,
        };
        let (ids, from, to) = change_text(&refs, &values);
        let label = group_name.clone();
        let body = Update {
            expected_revision: revision,
            values,
        };
        let owner = factory.capture();
        sending.set(true);
        result.set(None);
        spawn(async move {
            let Some(asked) = super::setting_confirm::ask_group(&ids, label, from, to).await else {
                sending.set(false);
                return;
            };
            let reply = station_settings_request::put_captured::<_, List>(PATH, &body, owner).await;
            sending.set(false);
            match reply {
                Ok(next) => {
                    asked.record();
                    drafts.set(BTreeMap::new());
                    result.set(Some((
                        true,
                        "Saved. The station uses these values now.".into(),
                    )));
                    on_saved.call(next);
                }
                Err(_) if !factory.current() => {}
                // A stale revision (the station adds the list now); an offline
                // replay's refusal is a plain 409 and reads as itself.
                Err(error) if error.starts_with("HTTP 409") && error.contains("\"current\"") => {
                    result.set(Some((false, CONFLICT_TEXT.into())));
                    on_reload.call(());
                }
                Err(error) => result.set(Some((
                    false,
                    format!("Not saved: {}", super::igt::refusal(&error)),
                ))),
            }
        });
    };
    let can_save = matches!(&pending, Ok(values) if !values.is_empty());
    rsx! {
        section { class: "gs-card gs26-station-card", "data-station-parameters-group": "{name}",
            h3 { "{name}" }
            for parameter in parameters.iter().cloned() {
                {
                    let id = parameter.id.clone();
                    let input_id = format!("gs26-station-parameter-{id}");
                    let draft = drafts.read().get(&id).cloned();
                    let text = match &draft {
                        Some(Draft::Text(text)) => text.clone(),
                        Some(Draft::Default) => format_value(parameter.default),
                        None => format_value(parameter.value),
                    };
                    let problem = match &draft {
                        Some(Draft::Text(text)) => check(&parameter, text).err(),
                        _ => None,
                    };
                    let invalid = problem.is_some();
                    let disabled = !parameter.editable || sending();
                    let note = if matches!(draft, Some(Draft::Default)) {
                        format!("Returns to the default ({}) when saved", value_text(&parameter, parameter.default))
                    } else {
                        updated_text(&parameter)
                    };
                    let step = parameter.step.filter(|s| *s > 0.0).map(format_value).unwrap_or_else(|| "any".into());
                    let id_for_input = id.clone();
                    let id_for_default = id.clone();
                    let control = control_of(&parameter);
                    let named = control != Control::Number;
                    // A switch or a choice only stages the value: Save and its
                    // confirmation send it, as for a typed number.
                    let mut stage = move |id: String, value: String| { drafts.write().insert(id, Draft::Text(value)); };
                    let on = text == "1";
                    let current_label = parameter.choices.iter().find(|c| format_value(c.value) == text).map(|c| c.label.clone()).unwrap_or_default();
                    let switch_id = id.clone();
                    let buttons_id = id.clone();
                    let select_id = id.clone();
                    let show_default = parameter.editable && (parameter.configured || draft.is_some());
                    rsx! {
                        div { key: "{id}", "data-station-parameter": "{id}", style: "display:grid;gap:4px;min-width:0;",
                            div { class: "gs26-info-heading",
                                if named && control != Control::Select {
                                    span { class: "gs26-station-label", "{parameter.label}" }
                                } else {
                                    label { r#for: "{input_id}", class: "gs26-station-label", "{parameter.label}" }
                                }
                                if !parameter.help.is_empty() {
                                    super::info_modal::InfoButton { title: parameter.label.clone(), body: parameter.help.clone() }
                                }
                            }
                            div { style: "display:flex;flex-wrap:wrap;gap:8px;align-items:center;min-width:0;",
                                if control == Control::Switch {
                                    label { class: "gs26-station-switch", style: "display:inline-flex;gap:8px;align-items:center;min-width:0;",
                                        input { id: "{input_id}", r#type: "checkbox", role: "switch",
                                            "data-station-parameter-switch": "",
                                            aria_label: "{parameter.label}",
                                            checked: on, "aria-checked": "{on}", disabled,
                                            style: "width:20px;height:20px;flex:none;margin:0;",
                                            onchange: move |event: Event<FormData>| stage(switch_id.clone(), if event.checked() { "1".into() } else { "0".into() }),
                                        }
                                        span { aria_hidden: "true", "{current_label}" }
                                    }
                                } else if control == Control::Buttons {
                                    div { class: "gs-btn-row", role: "group", aria_label: "{parameter.label}",
                                        for (choice_key, choice) in crate::telemetry_dashboard::list_keys::keyed(parameter.choices.clone(), |c| format_value(c.value)) {
                                            {
                                                let number = format_value(choice.value);
                                                let active = number == text;
                                                let reason = choice.disabled_reason.clone().filter(|r| !r.trim().is_empty());
                                                let id = buttons_id.clone();
                                                rsx! {
                                                    button { key: "{choice_key}", r#type: "button",
                                                        class: if active { "gs-btn" } else { "gs-btn gs-btn--ghost" },
                                                        aria_pressed: active, disabled: disabled || (reason.is_some() && !active),
                                                        onclick: move |_| stage(id.clone(), number.clone()),
                                                        "{choice_text(&choice)}"
                                                    }
                                                }
                                            }
                                        }
                                    }
                                } else if control == Control::Select {
                                    super::form_controls::SettingSelect {
                                        label: String::new(),
                                        aria_label: parameter.label.clone(),
                                        id: input_id.clone(),
                                        value: text.clone(),
                                        options: parameter.choices.iter().map(|c| {
                                            let number = format_value(c.value);
                                            let off = c.disabled_reason.as_deref().is_some_and(|r| !r.trim().is_empty()) && number != text;
                                            super::form_controls::SelectOption::new(number, choice_text(c)).disabled(off)
                                        }).collect::<Vec<_>>(),
                                        disabled,
                                        onchange: move |value: String| stage(select_id.clone(), value),
                                    }
                                } else {
                                super::form_controls::NumberWithUnit {
                                    label: String::new(),
                                    aria_label: parameter.label.clone(),
                                    id: input_id.clone(),
                                    unit: parameter.unit.clone(),
                                    value: text,
                                    min: format_value(parameter.min),
                                    max: format_value(parameter.max),
                                    step,
                                    integer: parameter.kind == "integer",
                                    disabled,
                                    invalid,
                                    // The message below the row says why.
                                    quiet: true,
                                    oninput: move |raw: String| { drafts.write().insert(id_for_input.clone(), Draft::Text(raw)); },
                                }
                                }
                                if show_default {
                                    button { r#type: "button", class: "gs-btn", disabled,
                                        onclick: move |_| { drafts.write().insert(id_for_default.clone(), Draft::Default); },
                                        "Use default"
                                    }
                                }
                            }
                            p { class: "gs26-station-note", "{note}" }
                            if let Some(problem) = problem {
                                p { role: "alert", class: "gs-notice gs-notice--warn", "data-station-parameter-error": "", style: "margin:0;", "{problem}" }
                            }
                        }
                    }
                }
            }
            div { class: "gs26-station-actions",
                button { r#type: "button", class: "gs-btn gs-btn--primary", "data-station-parameters-save": "",
                    disabled: !can_save || sending(), onclick: save,
                    if sending() { "Saving…" } else { "Save" }
                }
                if drafts.read().len() > 0 {
                    button { r#type: "button", class: "gs-btn", disabled: sending(),
                        onclick: move |_| { drafts.set(BTreeMap::new()); result.set(None); },
                        "Discard changes"
                    }
                }
            }
            if let Some((ok, text)) = result() {
                p { role: if ok { "status" } else { "alert" }, "data-station-parameters-result": if ok { "saved" } else { "refused" },
                    class: if ok { "gs-notice" } else { "gs-notice gs-notice--danger" }, style: "margin:0;", "{text}" }
            }
        }
    }
}

#[cfg(test)]
mod tests;
