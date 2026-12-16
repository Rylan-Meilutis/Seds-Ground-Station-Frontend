//! Station-described, read-only choices on the ordinary Settings page.
use crate::telemetry_dashboard::{
    list_keys, recording_download,
    settings::{
        form_controls::{MAX_BUTTON_CHOICES, SelectOption, SettingSelect},
        info_modal::InfoButton,
        station_settings_request,
    },
    station_mode_observer,
};
use dioxus::prelude::*;
use serde::Deserialize;
use serde_json::Value;

const PATH: &str = "/api/station/motor-prediction";
const UNREADABLE: &str = "Choice list unreadable.";
const NOT_SET: &str = "Not set";
const UNAVAILABLE: &str = "Saved choice unavailable";

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Choice {
    value: String,
    label: String,
    disabled: bool,
    reason: Option<String>,
}

impl Choice {
    fn reason(&self) -> Option<&str> {
        self.disabled.then(|| {
            self.reason
                .as_deref()
                .filter(|reason| !reason.trim().is_empty())
                .unwrap_or("Unavailable.")
        })
    }
    fn caption(&self) -> String {
        match self.reason() {
            Some(reason) => format!("{} — {reason}", self.label),
            None => self.label.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Field {
    id: String,
    label: String,
    section: String,
    group: String,
    options: Vec<Choice>,
    configured: bool,
    value: Option<String>,
    help: Option<String>,
}

impl Field {
    fn selected(&self) -> Option<&Choice> {
        let value = self.value.as_ref().filter(|_| self.configured)?;
        let mut matches = self.options.iter().filter(|choice| &choice.value == value);
        let chosen = matches.next()?;
        matches.next().is_none().then_some(chosen)
    }

    fn missing_label(&self) -> &'static str {
        if !self.configured && self.value.is_none() {
            NOT_SET
        } else {
            UNAVAILABLE
        }
    }

    fn option_notes(&self) -> String {
        self.options
            .iter()
            .map(Choice::caption)
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Catalog(Vec<Field>);

impl Catalog {
    fn from_wire(body: Value) -> Result<Self, String> {
        let rows = body
            .get("settings")
            .and_then(Value::as_array)
            .ok_or_else(|| UNREADABLE.to_owned())?;
        let mut fields = Vec::new();
        let mut ids = std::collections::HashSet::new();
        for row in rows.iter().filter(|r| r["type"] == "select") {
            if row.get("value").is_none() {
                return Err("Incomplete station choice.".to_owned());
            }
            let field: Field = serde_json::from_value(row.clone())
                .map_err(|_| "Incomplete station choice.".to_owned())?;
            let mut values = std::collections::HashSet::new();
            if [&field.id, &field.label, &field.group, &field.section]
                .iter()
                .any(|part| part.trim().is_empty())
                || !ids.insert(field.id.clone())
                || field.options.iter().any(|o| {
                    o.value.is_empty() || o.label.trim().is_empty() || !values.insert(&o.value)
                })
            {
                return Err("Incomplete station choice.".to_owned());
            }
            fields.push(field);
        }
        Ok(Self(fields))
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn extra_sections(&self) -> Vec<(&str, &str)> {
        let mut seen = std::collections::HashSet::new();
        self.0
            .iter()
            .filter(|f| {
                !super::StationSection::ALL
                    .iter()
                    .any(|section| section.key() == f.section)
                    && seen.insert(f.section.as_str())
            })
            .map(|f| (f.id.as_str(), f.section.as_str()))
            .collect()
    }

    pub(super) fn contains(&self, section: &str) -> bool {
        self.0.iter().any(|f| f.section == section)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Read {
    Loading,
    Loaded(Catalog),
    Unavailable(String),
}

fn read_error(status: u16, body: &str) -> String {
    super::super::settings_access::response_reason(body).unwrap_or_else(|| match status {
        401 | 403 => "Station choices are restricted.".to_owned(),
        _ => "Station choices unavailable.".to_owned(),
    })
}

fn from_reply(status: u16, body: &str) -> Read {
    if status == 404 {
        return Read::Loaded(Catalog::default());
    }
    if !(200..300).contains(&status) {
        return Read::Unavailable(read_error(status, body));
    }
    let leading = body
        .trim_start()
        .chars()
        .take(15)
        .collect::<String>()
        .to_ascii_lowercase();
    if leading.starts_with("<!doctype html")
        || leading.starts_with("<html>")
        || leading.starts_with("<html ")
    {
        return Read::Loaded(Catalog::default());
    }
    serde_json::from_str(body)
        .map_err(|_| UNREADABLE.to_owned())
        .and_then(Catalog::from_wire)
        .map(Read::Loaded)
        .unwrap_or_else(Read::Unavailable)
}

pub(super) struct Observation {
    scope: String,
    owner: Option<std::rc::Rc<recording_download::ExportOwner>>,
    read: Read,
}

impl Observation {
    pub(super) fn for_scope(&self, scope: &str) -> Option<&Read> {
        (self.scope == scope && self.owner.as_ref().is_none_or(|owner| owner.is_current()))
            .then_some(&self.read)
    }
}

#[component]
pub(super) fn Loader(
    scope: String,
    mut result: Signal<Option<Observation>>,
    mut retired: Signal<u64>,
) -> Element {
    let alive = recording_download::use_export_lifetime();
    use_future(move || {
        let scope = scope.clone();
        let alive = alive.clone();
        async move {
            let owner = station_mode_observer::owner(alive.clone()).ok();
            let read = if let Some(owner) = &owner {
                let request =
                    recording_download::saved_response_captured(PATH, owner.clone(), Ok(None));
                let reply = station_settings_request::bounded(async {
                    request
                        .await
                        .map_err(|_| "Could not read station choices.".to_string())
                })
                .await;
                match reply {
                    Ok(reply) => from_reply(reply.status, &reply.text),
                    Err(reason) => Read::Unavailable(reason),
                }
            } else {
                Read::Unavailable("The station connection changed.".into())
            };
            if !alive.load(std::sync::atomic::Ordering::Acquire) {
                return;
            }
            result.set(Some(Observation {
                scope,
                owner: owner.clone(),
                read,
            }));
            if let Some(owner) = owner {
                // Subscribe to this mounted observer's cancellation, including a new
                // credential for the same username. Only a retired owner causes a new GET.
                let _ = owner.wait(std::future::pending::<()>()).await;
                if alive.load(std::sync::atomic::Ordering::Acquire) {
                    retired += 1;
                }
            }
        }
    });
    rsx! {}
}

#[component]
pub(super) fn Cards(catalog: Catalog, section: String) -> Element {
    let rows: Vec<_> = catalog
        .0
        .iter()
        .filter(|row| row.section == section)
        .collect();
    let mut seen = std::collections::HashSet::new();
    let groups = rows
        .iter()
        .copied()
        .filter(|f| seen.insert(f.group.as_str()));
    rsx! {
        for (group_key, group) in list_keys::keyed(groups, |row|row.id.clone()) {
            section { key:"{group_key}", class:"gs-card gs26-station-card gs-fit", "data-station-select-group":"true",
                h3 { "{group.group}" }
                p { class:"gs-lead", "View only." }
                for (field_key, field) in list_keys::keyed(rows.iter().copied().filter(|f|f.group==group.group), |f|f.id.clone()) {
                    Row { key:"{field_key}", field:field.clone() }
                }
            }
        }
    }
}

#[component]
fn Row(field: Field) -> Element {
    let selected = field.selected();
    let chosen = selected.map(|o| o.value.clone()).unwrap_or_default();
    let missing = field.missing_label();
    let count = field.options.len();
    let count_text = match count {
        0 => "No options".to_owned(),
        1 => "1 option".to_owned(),
        n => format!("{n} options"),
    };
    let detail_needed = count > MAX_BUTTON_CHOICES || field.options.iter().any(|o| o.disabled);
    rsx! {
        div {class:"gs-form-row", "data-station-select-id":"{field.id}",
            div {class:"gs26-info-heading",
                span {class:"gs-form-label", "{field.label}"}
                if let Some(help)=field.help.as_deref().filter(|s|!s.trim().is_empty()){
                    InfoButton {title:field.label.clone(),body:help.to_owned(),full_size:true}
                }
            }
            div {
                if count>MAX_BUTTON_CHOICES {
                    {
                        let mut options:Vec<_>=field.options.iter().map(|o|SelectOption::new(&o.value,o.caption()).disabled(o.disabled)).collect();
                        if selected.is_none() { options.insert(0,SelectOption::new("",missing).disabled(true)); }
                        let caption=selected.map_or(missing,|o|o.label.as_str()).to_owned();
                        rsx! { SettingSelect {label:String::new(),aria_label:field.label.clone(),options,value:chosen.clone(),disabled:true,readout_caption:caption,onchange:move |_|{}} }
                    }
                } else if count>0 {
                    div {class:"gs-btn-row",role:"group",aria_label:"{field.label}",
                        for (choice_key, choice) in list_keys::keyed(field.options.iter(),|o|o.value.clone()){
                            {let pressed=selected.is_some_and(|s|s.value==choice.value);
                            rsx! {button {key:"{choice_key}",r#type:"button",disabled:true,aria_pressed:pressed,
                                class:if pressed {"gs-btn"}else{"gs-btn gs-btn--ghost"}, "{choice.label}"}}}
                        }
                    }
                }
                if let Some(reason)=selected.and_then(Choice::reason){p {class:"gs-disabled-reason", "{reason}"}}
                if selected.is_none() && count<=MAX_BUTTON_CHOICES {span {class:"gs-disabled-reason", "{missing}"}}
                div {class:"gs26-info-heading", span {class:"gs-lead", "{count_text}"}
                    if detail_needed {InfoButton {title:format!("Options for {}",field.label),body:field.option_notes(),full_size:true}}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
