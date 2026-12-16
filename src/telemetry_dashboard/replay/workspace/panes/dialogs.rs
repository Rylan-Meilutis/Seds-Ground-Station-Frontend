use super::model::{self, Axis, Library, Node, Selection};
use super::{Action, Choice, Dialog, View};
use crate::telemetry_dashboard::list_keys;
use dioxus::prelude::*;
use std::collections::BTreeMap;

#[component]
pub(super) fn PaneDialog(
    which: Dialog,
    root: String,
    library: Library,
    choices: Vec<Choice>,
    camera_ranges: BTreeMap<String, String>,
    compact_cameras: bool,
    apply: Callback<Action>,
    onclose: EventHandler<()>,
) -> Element {
    let title = match which {
        Dialog::Cameras => "Cameras",
        Dialog::Layouts => "Choose layout",
        Dialog::Editor => "Edit layout",
        Dialog::Views(_) => "Choose view",
    };
    let opener = match which {
        Dialog::Cameras => format!("{root}-cameras"),
        Dialog::Layouts => format!("{root}-layouts"),
        Dialog::Editor => format!("{root}-edit"),
        Dialog::Views(id) => format!("{root}-view-{id}"),
    };
    let dialog_id = format!("{root}-dialog");
    let show = dialog_id.clone();
    let fallback = format!("{root}-edit");
    use_drop(move || {
        document::eval(&format!(
            "requestAnimationFrame(()=>(document.getElementById('{opener}')??document.getElementById('{fallback}'))?.focus())"
        ));
    });
    rsx! {
        dialog { id:dialog_id, class:"gs26-info-dialog gs26-recording-picker gs26-replay-dialog",
            aria_label:title, aria_modal:true,
            onmounted:move |_| {document::eval(&format!("const d=document.getElementById('{show}');if(d&&!d.open)d.showModal();"));},
            oncancel:move |ev| {ev.prevent_default(); onclose.call(());},
            onkeydown:move |ev| if ev.key()==Key::Escape { ev.stop_propagation(); ev.prevent_default(); onclose.call(()); },
            div { class:"gs-section-header",
                h2 { "{title}" }
                button { r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_|onclose.call(()), "Close" }
            }
            match which {
                Dialog::Cameras => rsx!{ Cameras { choices, camera_ranges, layout:library.layout, compact_cameras, apply } },
                Dialog::Layouts => rsx!{ Presets { library, apply, onclose } },
                Dialog::Editor => rsx!{ Editor { library, choices, apply, onclose } },
                Dialog::Views(id) => rsx!{ Views { id, library, choices, apply, onclose } },
            }
        }
    }
}

#[component]
fn Cameras(
    choices: Vec<Choice>,
    camera_ranges: BTreeMap<String, String>,
    layout: model::Layout,
    compact_cameras: bool,
    apply: Callback<Action>,
) -> Element {
    let panes = layout.tree.leaves();
    let feeds: Vec<_> = choices
        .iter()
        .filter_map(|choice| {
            let View::Camera(role) = &choice.view else {
                return None;
            };
            choice.unavailable.is_none().then_some((role, choice))
        })
        .collect();
    if feeds.is_empty() {
        return rsx! {p { class:"gs-empty", role:"status", "No saved video is available." }};
    }
    rsx! {
        p { class:"gs-lead", "Saved video from this recording." }
        for (camera_key, (role, choice)) in list_keys::keyed(feeds, |(role,_)| (*role).clone()) {
            {
                let present = panes.iter().any(|(id, v)| **v == choice.view && !(compact_cameras && *id == 2));
                let has_slot = panes.iter().any(|(_,v)| **v == choice.view);
                let full = !has_slot && panes.len() >= model::MAX_PANES;
                let caption = if present { "Hide" } else { "Show" };
                let key = role.clone();
                rsx! {
                    div {key:"{camera_key}", class:"gs26-replay-camera-row", "data-replay-camera-choice":"{role}",
                        div {
                            strong { "{choice.label}" }
                            if let Some(range) = camera_ranges.get(role).filter(|r|!r.is_empty()) {
                                span { class:"gs-lead", "data-replay-camera-range":"", "{range}" }
                            }
                        }
                        button { r#type:"button", class:"gs-btn gs-btn--ghost", aria_label:"{caption} {choice.label}", disabled:full,
                            onclick:move |_|apply.call(Action::Camera(key.clone(), !present)), "{caption}" }
                        if full {p { class:"gs-disabled-reason", "Remove a pane to show another camera." }}
                    }
                }
            }
        }
    }
}

#[component]
fn Presets(library: Library, apply: Callback<Action>, onclose: EventHandler<()>) -> Element {
    let selections: Vec<_> = (0..model::PRESETS.len())
        .map(Selection::Preset)
        .chain(library.named.keys().cloned().map(Selection::Named))
        .collect();
    let mut selected = use_signal(|| {
        selections
            .iter()
            .position(|s| *s == library.selection)
            .unwrap_or(0)
    });
    let names = selections.clone();
    rsx! {
        label { class:"gs-form-label", "Layouts on this device"
            select { class:"gs-input", size:"{selections.len().clamp(3,8)}", aria_label:"Layouts on this device",
                value:"{selected()}", onchange:move |ev| if let Ok(i)=ev.value().parse::<usize>() {selected.set(i);},
                optgroup { label:"Presets",
                    for (i,label) in model::PRESETS.iter().enumerate() {
                        option { value:"{i}", selected:i==selected(), "{label}" }
                    }
                }
                if !library.named.is_empty() {
                    optgroup { label:"My layouts",
                        for (i,n) in library.named.keys().enumerate() {
                            option { value:"{i+3}", selected:i+3==selected(), "{n}" }
                        }
                    }
                }
            }
        }
        footer { class:"gs-btn-row gs26-replay-layout-tools gs26-replay-footer",
            button { r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_|onclose.call(()), "Cancel" }
            button { r#type:"button", class:"gs-btn gs-btn--primary", onclick:move |_| {
                if let Some(value)=names.get(selected()) { apply.call(Action::Choose(value.clone())); onclose.call(()); }
            }, "Use layout" }
        }
    }
}

#[component]
fn ViewSelect(
    choices: Vec<Choice>,
    current: View,
    tall: bool,
    onpick: EventHandler<View>,
) -> Element {
    let current_index = choices.iter().position(|c| c.view == current);
    let options = choices.clone();
    let label = model::caption(&current, &choices);
    let reason_count = choices.iter().filter(|c| c.unavailable.is_some()).count();
    rsx! {
        label { class:"gs-form-row", span { class:"gs-form-label", "View" }
            select { class:"gs-input", aria_label:"View", size:if tall {"7"} else {"1"},
                value:current_index.map(|v|v.to_string()).unwrap_or_default(),
                onchange:move |ev| {
                    if let Ok(i) = ev.value().parse::<usize>() && let Some(c) = options.get(i)
                        && c.unavailable.is_none() { onpick.call(c.view.clone()); }
                },
                if current_index.is_none() { option { value:"", selected:true, disabled:true, "{label}" } }
                for (index,c) in choices.iter().enumerate() {
                    option { value:"{index}", selected:current_index==Some(index), disabled:c.unavailable.is_some(), "{c.label}" }
                }
            }
        }
        if reason_count > 0 {
            crate::telemetry_dashboard::remembered_details::RememberedDetails {
                section_id:"replay.unavailable_views", summary:rsx!{"Unavailable views ({reason_count})"},
                for (reason_key, c) in crate::telemetry_dashboard::list_keys::keyed(choices.iter().filter(|c|c.unavailable.is_some()), |item|item.label.clone()) {
                    p { key:"{reason_key}",class:"gs-disabled-reason", "{c.label}. {c.unavailable.as_deref().unwrap_or_default()}" }
                }
            }
        }
    }
}

#[component]
fn Views(
    id: u64,
    library: Library,
    choices: Vec<Choice>,
    apply: Callback<Action>,
    onclose: EventHandler<()>,
) -> Element {
    let initial = library
        .layout
        .tree
        .leaves()
        .into_iter()
        .find(|(pane, _)| *pane == id)
        .map(|(_, v)| v.clone())
        .unwrap_or(View::Flight);
    let mut view = use_signal(|| initial);
    let allowed = choices
        .iter()
        .any(|c| c.view == view() && c.unavailable.is_none());
    rsx! {
        ViewSelect { choices, current:view(), tall:true, onpick:move |v|view.set(v) }
        if !allowed { p { class:"gs-disabled-reason", "Choose an available recorded view." } }
        footer { class:"gs-btn-row gs26-replay-layout-tools gs26-replay-footer",
            button { r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_|onclose.call(()), "Cancel" }
            button { r#type:"button", class:"gs-btn gs-btn--primary", disabled:!allowed, onclick:move |_| {
                apply.call(Action::View(id,view())); onclose.call(());
            }, "Use view" }
        }
    }
}

fn preview(node: &Node, selected: u64, choices: &[Choice], choose: Callback<u64>) -> Element {
    match node {
        Node::Pane { id, view } => {
            let id = *id;
            let label = model::caption(view, choices);
            rsx! {button { r#type:"button", class:"gs-btn", aria_pressed:selected==id,
            "data-layout-pane":"{id}", onclick:move |_|choose.call(id), "{label}" }}
        }
        Node::Split {
            axis,
            percent,
            first,
            second,
            ..
        } => {
            let across = *axis == Axis::Across;
            let first_size = if across {
                format!("flex:{} 1 7em", percent)
            } else {
                String::new()
            };
            let second_size = if across {
                format!("flex:{} 1 7em", 100 - percent)
            } else {
                String::new()
            };
            rsx! {div {class:"gs26-replay-preview", "data-across":"{across}",
                div {class:"gs26-replay-preview", style:first_size, {preview(first,selected,choices,choose)} }
                div {class:"gs26-replay-preview", style:second_size, {preview(second,selected,choices,choose)} }
            }}
        }
    }
}

#[component]
fn Editor(
    library: Library,
    choices: Vec<Choice>,
    apply: Callback<Action>,
    onclose: EventHandler<()>,
) -> Element {
    let mut draft = use_signal(|| library.layout.clone());
    let mut name = use_signal(|| match &library.selection {
        Selection::Named(n) => n.clone(),
        _ => String::new(),
    });
    let layout = draft();
    let pane = layout.selected;
    let leaves = layout.tree.leaves();
    let current = leaves
        .iter()
        .find(|(id, _)| *id == pane)
        .map(|(_, v)| (*v).clone())
        .unwrap_or(View::Flight);
    let new_view = model::available(&choices)
        .find(|v| !leaves.iter().any(|(_, used)| *used == *v))
        .or_else(|| model::available(&choices).next())
        .cloned()
        .unwrap_or_else(|| current.clone());
    let select_pane = use_callback(move |id| draft.write().selected = id);
    let split = use_callback(move |axis: Axis| {
        let mut d = draft.write();
        let id = d.selected;
        if let Some(next) = d.tree.split(id, axis, new_view.clone()) {
            d.selected = next;
        }
    });
    let at_limit = leaves.len() >= model::MAX_PANES;
    let parent = layout.tree.parent(pane);
    let available_name = library.name_available(&name());
    let valid = model::valid_name(&name()) && available_name;
    rsx! {
        div { role:"group", aria_label:"Choose a pane",
            p { class:"gs-section-label", "Choose a pane" }
            {preview(&layout.tree,pane,&choices,select_pane)}
        }
        ViewSelect { choices, current, tall:false, onpick:move |v|draft.write().tree.set_view(pane,v) }
        div { class:"gs-form-row", span {class:"gs-form-label","Split pane"}
            div { class:"gs-btn-row gs26-replay-layout-tools",
                button { r#type:"button", class:"gs-btn", disabled:at_limit, onclick:move |_|split.call(Axis::Across), "Left / right" }
                button { r#type:"button", class:"gs-btn", disabled:at_limit, onclick:move |_|split.call(Axis::Down), "Top / bottom" }
            }
            if at_limit { p { class:"gs-disabled-reason","Remove a pane before splitting another." } }
        }
        if let Some((id,axis,percent,first)) = parent {
            {
                let share = if first {percent} else {100-percent};
                let (label,less,more) = if axis==Axis::Across {("Pane width","Narrower","Wider")} else {("Pane height","Shorter","Taller")};
                rsx! {
                    div {class:"gs-form-row", span {class:"gs-form-label","{label}"}
                        div {class:"gs-btn-row gs26-replay-layout-tools",
                            button { r#type:"button", class:"gs-btn", disabled:share<=5, onclick:move |_|draft.write().tree.resize(id, if first {percent-5} else {percent+5}), "{less}" }
                            output { aria_live:"polite","{share}%" }
                            button { r#type:"button", class:"gs-btn", disabled:share>=95, onclick:move |_|draft.write().tree.resize(id, if first {percent+5} else {percent-5}), "{more}" }
                        }
                    }
                }
            }
        }
        label {class:"gs-form-row", span {class:"gs-form-label","Layout name"}
            input { class:"gs-input", r#type:"text", maxlength:"80", aria_label:"Layout name", value:"{name}", oninput:move |e|name.set(e.value()) }
        }
        p {class:"gs-lead", if !available_name {"That layout name is already in use."} else if !valid {"Enter a name to save this layout on this device."} else {"Layouts are saved on this device."} }
        footer { class:"gs-btn-row gs26-replay-layout-tools gs26-replay-footer",
            if parent.is_some() {
                button { r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_| {
                    let mut d = draft.write();
                    if let Some(id)=d.tree.remove(pane) {d.selected=id;}
                }, "Remove pane" }
            }
            button { r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_|onclose.call(()), "Cancel" }
            button { r#type:"button", class:"gs-btn gs-btn--primary", disabled:!valid, onclick:move |_| {
                apply.call(Action::Save(name(),draft())); onclose.call(());
            }, "Save layout" }
        }
    }
}
