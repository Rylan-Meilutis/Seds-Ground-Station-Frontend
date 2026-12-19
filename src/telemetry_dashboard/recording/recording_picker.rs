//! One saved-recording chooser for Recordings, map replay and Studio.
use crate::telemetry_dashboard::{
    RememberedDetails, js_eval, list_keys, neutral_request_owner,
    recording_download::ExportOwner,
    replay::vehicle_replay::{Flights, Recording},
};
use catalogue::{Row, Section, Store, folders};
use dioxus::prelude::*;
use std::rc::Rc;

mod catalogue;
mod replay;
pub(in crate::telemetry_dashboard) use replay::SavedRecordingPicker;
#[cfg(test)]
mod tests;
mod timestamps;

const CSS: &str = include_str!("recording_picker/picker.css");

#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) enum Choice {
    Recording(String),
    Live,
}

struct ChosenTitle {
    id: String,
    title: String,
    listed_title: Option<String>,
    owner: Rc<ExportOwner>,
}

impl ChosenTitle {
    fn remember(id: &str, title: String, listed_title: Option<String>) -> Option<Self> {
        Some(Self {
            id: id.to_owned(),
            title,
            listed_title,
            owner: ExportOwner::capture_observer_selected(|| true).ok()?,
        })
    }

    fn for_recording(&self, id: &str, listed_title: Option<&str>) -> Option<&String> {
        (self.id == id && self.listed_title.as_deref() == listed_title && self.owner.is_current())
            .then_some(&self.title)
    }
}

pub(super) fn recording_label(recordings: &[Recording], selected: &str) -> Option<String> {
    recordings
        .iter()
        .find(|recording| recording.id == selected)
        .and_then(|recording| recording.label.as_ref())
        .filter(|label| !label.trim().is_empty())
        .cloned()
}

#[component]
pub(in crate::telemetry_dashboard) fn RecordingPicker(
    id: &'static str,
    label: &'static str,
    recordings: Vec<Recording>,
    selected: String,
    onchoice: EventHandler<Choice>,
    #[props(default)] flights: Flights,
    #[props(default)] disabled: bool,
    #[props(default)] clearable: bool,
    #[props(default)] runs_only: bool,
    #[props(default)] loading: bool,
    #[props(default)] unavailable: bool,
    #[props(default)] offer_live: bool,
    #[props(default)] live_selected: bool,
    #[props(default = "gs-btn")] class: &'static str,
) -> Element {
    let mut open = use_signal(|| false);
    let mut chosen_title = use_signal(|| None::<ChosenTitle>);
    let title = if runs_only {
        "Choose run".into()
    } else if live_selected {
        "Live flight".into()
    } else if selected.is_empty() {
        "Choose a recording".into()
    } else {
        let listed = catalogue::listed_title(&recordings, &flights, &selected);
        let cached = chosen_title.read();
        cached
            .as_ref()
            .and_then(|entry| entry.for_recording(&selected, listed.as_deref()))
            .cloned()
            .or(listed)
            .unwrap_or_else(|| selected.clone())
    };
    let close = use_callback(move |_: ()| {
        open.set(false);
        let opener = serde_json::to_string(id).expect("static picker ID");
        js_eval(&format!(
            "requestAnimationFrame(()=>document.getElementById({opener})?.focus())"
        ));
    });
    rsx! {
        style { "{CSS}" }
        button { id, class: "{class} gs26-picker-trigger", r#type:"button", disabled,
            aria_label:label, aria_haspopup:"dialog", title:"{title}",
            "data-recording-picked":"{selected}", onclick:move |_|open.set(true), "{title}" }
        if open() && !disabled {
            PickerDialog { id, recordings:recordings.clone(), flights:flights.clone(), selected:selected.clone(), clearable, runs_only, loading, unavailable, offer_live, live_selected,
                onclose:close, onchoice:move |(choice, title)|{
                    chosen_title.set(match &choice {
                        Choice::Recording(id) if !id.is_empty() => ChosenTitle::remember(id, title, catalogue::listed_title(&recordings, &flights, id)),
                        _ => None,
                    });
                    onchoice.call(choice);
                    close.call(());
                } }
        }
    }
}

#[component]
fn PickerDialog(
    id: &'static str,
    recordings: Vec<Recording>,
    flights: Flights,
    selected: String,
    clearable: bool,
    runs_only: bool,
    loading: bool,
    unavailable: bool,
    offer_live: bool,
    live_selected: bool,
    onclose: EventHandler<()>,
    onchoice: EventHandler<(Choice, String)>,
) -> Element {
    let authority = neutral_request_owner::use_factory();
    // Optional store metadata never grants additional choices. Old stations still
    // provide their original recordings even when their richer catalogue is absent.
    let store = use_resource(move || authority.get::<Store>("/api/recordings/store"));
    let mut search = use_signal(String::new);
    let groups = folders(
        &recordings,
        &flights,
        store
            .read()
            .as_ref()
            .filter(|_| authority.current())
            .and_then(|v| v.as_ref().ok()),
        &search.read(),
        runs_only,
    );
    let searching = !search.read().trim().is_empty();
    let dialog_id = format!("{id}-dialog");
    let heading = if runs_only {
        "Choose a saved run"
    } else {
        "Choose a recording"
    };
    let dialog_js = serde_json::to_string(&dialog_id).expect("static picker ID");
    rsx! {
        dialog { id:"{dialog_id}", class:"gs26-info-dialog gs26-recording-picker",
            aria_label:heading, aria_modal:true,
            onmounted:move |_|js_eval(&format!("(()=>{{const d=document.getElementById({dialog_js});if(d&&!d.open){{d.showModal();d.querySelector('input')?.focus()}}}})()")),
            onkeydown:move |event|if event.key()==Key::Escape { event.prevent_default(); event.stop_propagation(); onclose.call(()); },
            oncancel:move |event|{event.prevent_default();onclose.call(())},
            div { class:"gs26-picker-head",
                h2 { "{heading}" }
                button { class:"gs-btn gs-btn--ghost", r#type:"button", onclick:move |_|onclose.call(()),"Close" }
            }
            input { class:"gs-input", r#type:"search", aria_label:"Search recordings", placeholder:"Search",
                value:"{search}", oninput:move |event|search.set(event.value()) }
            div { class:"gs26-picker-results",
                if offer_live && !searching {
                    button { class:"gs-btn gs26-picker-row", r#type:"button", aria_pressed:live_selected,
                        onclick:move |_|onchoice.call((Choice::Live, String::new())), "Live flight" }
                }
                if clearable && !selected.is_empty() && !searching {
                    button { class:"gs-btn gs-btn--ghost", r#type:"button",
                        onclick:move |_|onchoice.call((Choice::Recording(String::new()), String::new())), "Clear selection" }
                }
                if unavailable { p { role:"status", "The station’s recording list is unavailable." } }
                if loading { p { role:"status", "Loading recordings…" } }
                if groups.is_empty() && !loading && !unavailable {
                    p { role:"status", if searching { "No matching recordings." } else if runs_only { "No saved runs." } else { "No saved recordings." } }
                }
                for (section_key, (section, days)) in list_keys::keyed(groups, |(section,_)|section.title().to_owned()) {
                    section { key:"{section_key}", aria_label:section.title(),
                        h3 { "{section.title()}" }
                        for (day_key, (date, kinds)) in list_keys::keyed(days, |(date,_)|format!("{:?}",date.0)) {
                            {let day = date.0.map(|d|d.to_string()).unwrap_or_else(||"Date unknown".into());
                            rsx! { PickerFolder { key:"{day_key}", folder:format!("{id}.{section_key}.{day_key}"),
                                title:day, searching, default_open:section != Section::Rolling,
                                for (kind_key, (kind, rows)) in list_keys::keyed(kinds, |(kind,_)|kind.title().to_owned()) {
                                    if section == Section::Captures && !runs_only {
                                        PickerFolder { key:"{kind_key}", folder:format!("{id}.{section_key}.{day_key}.{kind_key}"),
                                            title:kind.title().to_string(), searching, default_open:true,
                                            for (row_key, row) in list_keys::keyed(rows, |row|row.id.clone()) {
                                                PickerRow { key:"{row_key}", selected:row.id == selected, row, onchoice }
                                            }
                                        }
                                    } else {
                                        for (row_key, row) in list_keys::keyed(rows, |row|row.id.clone()) {
                                            PickerRow { key:"{row_key}", selected:row.id == selected, row, onchoice }
                                        }
                                    }
                                }
                            }}}
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn PickerFolder(
    folder: String,
    title: String,
    searching: bool,
    default_open: bool,
    children: Element,
) -> Element {
    // A search exposes every match without changing the saved disclosure choice.
    if searching {
        rsx! { div { class:"gs26-picker-matches", h4 { "{title}" } {children} } }
    } else {
        rsx! { RememberedDetails { section_id:"recording.picker.{folder}", default_open, summary:rsx! { "{title}" }, {children} } }
    }
}

#[component]
fn PickerRow(row: Row, selected: bool, onchoice: EventHandler<(Choice, String)>) -> Element {
    let time = row.time_line(*crate::telemetry_dashboard::PREFERRED_CLOCK_24H.read());
    let choice = (Choice::Recording(row.id.clone()), row.title.clone());
    let mode = crate::telemetry_dashboard::station_mode_observer::OBSERVED
        .read()
        .as_ref()
        .filter(|station| station.owner.is_current())
        .and_then(|station| station.value.modes.iter().find(|mode| mode.id == row.mode))
        .map(|mode| mode.label.clone())
        .unwrap_or_else(|| match row.mode.as_str() {
            "hitl" => "HITL".to_owned(),
            "test_fire" => "Test fire".to_owned(),
            "normal" => "Normal".to_owned(),
            other => other.replace('_', " "),
        });
    rsx! {
        button { class:"gs-btn gs26-picker-row", r#type:"button", aria_pressed:selected,
            "data-recording-id":"{row.id}", onclick:move |_|onchoice.call(choice.clone()),
            strong { "{row.title}" }
            span { "{time}" if !row.detail.is_empty() { " · {row.detail}" } }
            if !mode.is_empty() { span { "Mode · {mode}" } }
            if let Some(result) = row.result { span { "{result}" } }
        }
    }
}
