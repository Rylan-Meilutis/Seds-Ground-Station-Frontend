//! Display the station's current choices, scoped to a single mounted observation.
use crate::telemetry_dashboard::{
    checklists::file_details::{FileDetailsSection, FileMetadata},
    list_keys, recording_download,
    settings::{
        form_controls::{MAX_BUTTON_CHOICES, SelectOption, SettingSelect},
        info_modal::InfoButton,
        settings_access, station_settings_request,
    },
    station_mode_observer,
};
use dioxus::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

const PATH: &str = "/api/station/motor-prediction";
const UNREADABLE: &str = "Choice list unreadable.";
const INCOMPLETE: &str = "Incomplete station choice.";
const NO_SELECTION: &str = "No selection";
const UNAVAILABLE: &str = "Saved choice unavailable";

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Choice {
    #[serde(default)]
    value: String,
    id: Option<String>,
    #[serde(default)]
    label: String,
    disabled: bool,
    reason: Option<String>,
    #[serde(default)]
    is_default: bool,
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
        let label = if self.is_default {
            format!("{} (Default)", self.label)
        } else {
            self.label.clone()
        };
        match self.reason() {
            Some(reason) => format!("{label} — {reason}"),
            None => label,
        }
    }

    fn note(&self) -> String {
        let id = self.id.as_deref().unwrap_or(&self.value);
        if id == self.label {
            self.caption()
        } else {
            format!("{} ({id})", self.caption())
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
    default: Option<String>,
    help: Option<String>,
    #[serde(default)]
    editable: bool,
    disabled_reason: Option<String>,
    // A selected setting and the value in use can differ, e.g. when the
    // station chooses its default file. Only settings are ever written.
    #[serde(skip)]
    in_use: Option<String>,
    #[serde(skip)]
    in_use_label: Option<String>,
    #[serde(skip)]
    setup_refused: bool,
}

impl Field {
    // Old catalogues use value. New ones may also supply a display id.
    // Never use the human label as a storage key or guess a missing default.
    fn normalize(&mut self) -> Result<(), String> {
        let mut values = std::collections::HashSet::new();
        let mut defaults = 0;
        for option in &mut self.options {
            if option.value.is_empty() {
                option.value = option.id.clone().unwrap_or_default();
            }
            if option.value.trim().is_empty() || !values.insert(option.value.clone()) {
                return Err(INCOMPLETE.into());
            }
            if option.label.trim().is_empty() {
                option.label = option
                    .id
                    .as_ref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&option.value)
                    .clone();
            }
            if let Some(default) = self.default.as_ref() {
                let matches = &option.value == default;
                if option.is_default && !matches {
                    return Err(INCOMPLETE.into());
                }
                option.is_default = matches;
            }
            defaults += usize::from(option.is_default);
        }
        if defaults > 1 {
            return Err(INCOMPLETE.into());
        }
        Ok(())
    }

    fn selected(&self) -> Option<&Choice> {
        if let Some(value) = self.in_use.as_deref()
            && let Some(active) = self.options.iter().find(|o| o.value == value)
        {
            return Some(active);
        }
        // An active name or caption may have no corresponding option key.
        // In that case only an explicitly saved value can identify an option.
        if self.active_caption().is_some() && !self.configured {
            return None;
        }
        match (self.configured, self.value.as_deref()) {
            (true, Some(value)) => self.options.iter().find(|o| o.value == value),
            (false, None) if !self.setup_refused => self.options.iter().find(|o| o.is_default),
            _ => None,
        }
    }

    fn missing_label(&self) -> &str {
        if let Some(value) = self.active_caption() {
            return value;
        }
        if !self.configured
            && self.value.is_none()
            && (self.default.is_none() || self.setup_refused)
        {
            NO_SELECTION
        } else {
            UNAVAILABLE
        }
    }

    fn option_notes(&self) -> String {
        self.help
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .into_iter()
            .chain(self.options.iter().map(|o| {
                if self.is_motor() {
                    o.caption()
                } else {
                    o.note()
                }
            }))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    fn can_change(&self, revision: Option<u64>, granted: bool) -> bool {
        revision.is_some() && granted && self.editable && !self.options.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Catalog {
    fields: Vec<Field>,
    revision: Option<u64>,
    metadata: FileMetadata,
}

impl Catalog {
    fn from_wire(body: Value) -> Result<Self, String> {
        let rows = body
            .get("settings")
            .and_then(Value::as_array)
            .ok_or_else(|| UNREADABLE.to_owned())?;
        let metadata = FileMetadata::from_catalog(&body);
        let mut fields = Vec::new();
        let mut ids = std::collections::HashSet::new();
        for row in rows.iter().filter(|r| r["type"] == "select") {
            if row.get("value").is_none() {
                return Err(INCOMPLETE.into());
            }
            let mut field: Field =
                serde_json::from_value(row.clone()).map_err(|_| INCOMPLETE.to_owned())?;
            if [&field.id, &field.label, &field.group, &field.section]
                .iter()
                .any(|part| part.trim().is_empty())
                || !ids.insert(field.id.clone())
            {
                return Err(INCOMPLETE.into());
            }
            if field.is_motor() {
                // Offered defaults can still be chosen, even when the station
                // explicitly says it could not select a setup.
                field.setup_refused = metadata.refused();
                field.apply_setup(&body["setup"]);
            }
            field.normalize()?;
            fields.push(field);
        }
        Ok(Self {
            fields,
            revision: body.get("revision").and_then(Value::as_u64),
            metadata,
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.metadata == FileMetadata::NotProvided
    }

    pub(super) fn extra_sections(&self) -> Vec<(&str, &str)> {
        let mut seen = std::collections::HashSet::new();
        self.fields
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

    fn shows_file(&self, section: &str) -> bool {
        section == super::StationSection::Motor.key() && self.metadata != FileMetadata::NotProvided
    }

    pub(super) fn contains(&self, section: &str) -> bool {
        self.fields.iter().any(|f| f.section == section) || self.shows_file(section)
    }
}

mod edit;
mod motor;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Read {
    Loading,
    Loaded(Catalog),
    Unavailable(String),
}

// A proxy can return diagnostic text, HTML or even a JSON string. Only the
// named station response fields carry a user-facing setting refusal.
fn choice_notice(body: &str) -> Option<String> {
    let reply = serde_json::from_str::<Value>(body).ok()?;
    let object = reply.as_object()?;
    ["reason", "message"]
        .into_iter()
        .filter_map(|field| object.get(field)?.as_str())
        .map(str::trim)
        .find(|text| !text.is_empty())
        .map(str::to_owned)
}

fn read_error(status: u16, body: &str) -> String {
    choice_notice(body).unwrap_or_else(|| match status {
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
    status: edit::Status,
    writer: Option<Callback<edit::Change>>,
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
    let writer = edit::use_writer(result);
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
                status: edit::Status::Ready,
                writer: Some(writer),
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
pub(super) fn Cards(
    catalog: Catalog,
    section: String,
    result: Signal<Option<Observation>>,
    mut retired: Signal<u64>,
) -> Element {
    let target = use_signal(|| None::<std::rc::Rc<MountedData>>);
    let rows: Vec<_> = catalog
        .fields
        .iter()
        .filter(|row| row.section == section)
        .collect();
    let mut seen = std::collections::HashSet::new();
    let groups = rows
        .iter()
        .copied()
        .filter(|f| seen.insert(f.group.as_str()));
    let Some((writer, status)) = result
        .read()
        .as_ref()
        .map(|view| (view.writer, view.status.clone()))
    else {
        return rsx! {};
    };
    let metadata = catalog.shows_file(&section);
    let program = crate::telemetry_dashboard::flight::simulator_provider::current_program();
    let file = catalog.metadata.clone().for_display(program.as_ref());
    // These are navigation destinations, never new options or editing grants.
    let destination = rows
        .iter()
        .copied()
        .find(|f| f.id == "flightforge_motor")
        .or_else(|| rows.iter().copied().find(|f| f.id == "motor_grain"));
    let file_group = destination
        .or_else(|| rows.first().copied())
        .map(|row| row.group.as_str());
    let notices = motor::read_only_notices(&rows, catalog.revision);
    let open_setting = destination.map(|_| {
        Callback::new(move |_: ()| {
            if let Some(element) = target.peek().clone() {
                spawn(async move {
                    let _ = element.set_focus(true).await;
                    let _ = element.scroll_to(ScrollBehavior::Instant).await;
                });
            }
        })
    });
    rsx! {
        for (group_key, group) in list_keys::keyed(groups, |row|row.id.clone()) {
            section { key:"{group_key}", class:"gs-card gs26-station-card gs-fit", "data-station-select-group":"true",
                h3 { "{group.group}" }
                if metadata && file.refused() && file_group == Some(group.group.as_str()) {
                    FileDetailsSection {metadata:file.clone(), on_setting:open_setting}
                }
                if file_group == Some(group.group.as_str()) {
                    for (notice_key, notice) in list_keys::keyed(notices.iter(), |s|s.to_string()) {
                        p {key:"{notice_key}",class:"gs-lead", "{notice}"}
                    }
                }
                for (field_key, field) in list_keys::keyed(rows.iter().copied().filter(|f|f.group==group.group), |f|f.id.clone()) {
                    Row { key:"{field_key}", field:field.clone(), revision:catalog.revision, writer, status:status.clone(),
                        location:destination.filter(|d|d.id==field.id).map(|_|target),
                        reload:move |_| retired.set(retired().saturating_add(1)) }
                }
                if metadata && !file.refused() && file_group == Some(group.group.as_str()) {
                    FileDetailsSection {metadata:file.clone(), on_setting:open_setting}
                }
            }
        }
        if metadata && rows.is_empty() {
            section { class:"gs-card gs26-station-card gs-fit",
                FileDetailsSection {metadata:file.clone()}
            }
        }
    }
}

#[component]
fn Row(
    field: Field,
    location: Option<Signal<Option<std::rc::Rc<MountedData>>>>,
    revision: Option<u64>,
    writer: Option<Callback<edit::Change>>,
    status: edit::Status,
    reload: EventHandler<()>,
) -> Element {
    let selected = field.selected();
    let chosen = selected.map(|o| o.value.clone()).unwrap_or_default();
    let missing = field.missing_label();
    let notes = field.option_notes();
    let count = field.options.len();
    let editable = field.can_change(
        revision,
        field.has_grant(settings_access::ACCESS.read().current()),
    );
    let busy = status.busy();
    let id = field.id.clone();
    let submit = move |value: String| {
        if let (Some(revision), Some(writer)) = (revision, writer) {
            writer.call(edit::Change {
                revision,
                field: id.clone(),
                value,
            });
        }
    };
    rsx! {
        div {class:"gs-form-row", "data-station-select-id":"{field.id}",
            tabindex:location.map(|_|"-1"),
            role:location.map(|_|"group"),
            aria_label:location.map(|_|field.label.clone()),
            onmounted:move |event| {
                if let Some(mut destination) = location {
                    destination.set(Some(event.data()));
                }
            },
            div {class:"gs26-info-heading",
                span {class:"gs-form-label", "{field.label}"}
                if !notes.is_empty() {
                    InfoButton {title:field.label.clone(),body:notes}
                }
            }
            div { class:"gs26-choice-value",
                if !editable || writer.is_none() {
                    if let Some(option) = selected {
                        div { class:"gs26-choice-current",
                            span {"{option.label}"}
                            if option.is_default { DefaultTag {} }
                        }
                    } else if field.active_caption().is_some() {
                        div {class:"gs26-choice-current", span {"{missing}"}}
                    } else {
                        span {class:"gs-disabled-reason", "{missing}"}
                    }
                } else if count>MAX_BUTTON_CHOICES {
                    {
                        let mut options:Vec<_>=field.options.iter().map(|o|SelectOption::new(&o.value,o.caption()).disabled(o.disabled)).collect();
                        if selected.is_none() { options.insert(0,SelectOption::new("",missing).disabled(true)); }
                        let caption=selected.map_or(missing,|o|o.label.as_str()).to_owned();
                        rsx! {
                            for (select_key, value) in list_keys::keyed([chosen.clone()], |v|format!("{v}-{busy}")) {
                                SettingSelect {key:"{select_key}",label:String::new(),aria_label:field.label.clone(),options:options.clone(),value:value.clone(),disabled:busy,readout_caption:caption.clone(),onchange:submit.clone()}
                            }
                            if selected.is_some_and(|o|o.is_default) { DefaultTag {} }
                        }
                    }
                } else {
                    div {class:"gs-btn-row",role:"group",aria_label:"{field.label}",
                        for (choice_key, choice) in list_keys::keyed(field.options.iter(),|o|o.value.clone()){
                            {
                                let pressed=chosen==choice.value;
                                let value=choice.value.clone();
                                let select=submit.clone();
                                rsx! {
                                    button {key:"{choice_key}",r#type:"button",disabled:busy || choice.disabled,aria_pressed:pressed,
                                        class:if pressed {"gs-btn gs-btn--primary"}else{"gs-btn gs-btn--ghost"},
                                        onclick:move |_|select(value.clone()),
                                        span {"{choice.label}"}
                                        if choice.is_default { DefaultTag {} }
                                    }
                                }
                            }
                        }
                    }
                    if selected.is_none() {span {class:"gs-disabled-reason", "{missing}"}}
                    for (option_key, option) in list_keys::keyed(field.options.iter().filter(|o|o.disabled && o.value!=chosen),|o|o.value.clone()){
                        p {key:"{option_key}",class:"gs-disabled-reason", "{option.caption()}"}
                    }
                }
                if let Some(reason)=selected.and_then(Choice::reason){p {class:"gs-disabled-reason", "{reason}"}}
                match &status {
                    edit::Status::Pending(id) if id == &field.id => rsx! { p {role:"status", "Saving…"} },
                    edit::Status::Recording(id) if id == &field.id => rsx! {
                        p {role:"status", "Saved. Logging the change…"}
                    },
                    edit::Status::AuditUnconfirmed(id) if id == &field.id => rsx! {
                        p {role:"alert","data-audit-unconfirmed":"",class:"gs-lead",
                            "Setting saved. The station did not confirm the log entry."}
                    },
                    edit::Status::Failed(id, reason) if id == &field.id => rsx! {
                        p {role:"alert", class:"gs-disabled-reason","{reason}"}
                        button {r#type:"button", class:"gs-btn gs-btn--ghost",onclick:move |_|reload.call(()),"Reload"}
                    },
                    _ => rsx! {},
                }
            }
        }
    }
}

#[component]
fn DefaultTag() -> Element {
    rsx! { small {class:"gs26-choice-default","Default"} }
}

#[cfg(test)]
mod tests;
