//! Device-local presentation for the recorded player. The owner supplies all
//! historical content and the one shared clock.
mod dialogs;
mod geometry;
mod model;
#[cfg(test)]
mod tests;

use self::geometry::{Divider, Rect};
use self::model::{Axis, Layout, Library, Phone, Selection};
use super::{Choice, View};
use crate::telemetry_dashboard::{list_keys, persist};
use dioxus::prelude::*;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_WORKSPACE: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    Layouts,
    Editor,
    Views(u64),
    Cameras,
}

#[derive(Clone)]
enum Action {
    Choose(Selection),
    Save(String, Layout),
    View(u64, View),
    Camera(String, bool),
    Resize(u64, u8),
    Phone(Phone),
    Page(i8),
}

#[derive(Deserialize)]
#[serde(tag = "kind")]
enum Gesture {
    Size {
        width: f64,
        height: f64,
        phone: bool,
        terrain_heights: Vec<(u64, f64)>,
    },
    Drag {
        id: u64,
        percent: u8,
    },
    Drop {
        id: u64,
        percent: u8,
    },
    Cancel,
    Page {
        step: i8,
    },
}

#[component]
pub(super) fn Panes(
    choices: Vec<Choice>,
    camera_ranges: BTreeMap<String, String>,
    camera_reason: Option<String>,
    render: Callback<(u64, View), Element>,
    revision: u64,
) -> Element {
    let instance = use_hook(|| NEXT_WORKSPACE.fetch_add(1, Ordering::Relaxed));
    let root = format!("gs26-replay-panes-{instance}");
    let mut saved = use_signal(|| {
        persist::get_string(model::STORAGE_KEY)
            .as_deref()
            .and_then(Library::decode)
    });
    let mut dialog = use_signal(|| None::<Dialog>);
    let mut viewport = use_signal(|| None::<(f64, f64, bool)>);
    let mut terrain_heights = use_signal(BTreeMap::<u64, f64>::new);
    let mut drag = use_signal(|| None::<(u64, u8)>);
    let mut save_failed = use_signal(|| false);
    let choices: Vec<_> = choices
        .into_iter()
        .filter(|c| model::safe_view(&c.view))
        .collect();
    let mut initial = use_signal(|| None::<Library>);
    use_effect(use_reactive((&choices,), move |(items,)| {
        if initial.peek().is_none() && model::available(&items).next().is_some() {
            initial.set(Some(Library::first(&items)));
        }
    }));
    let library = saved
        .read()
        .clone()
        .or_else(|| initial.read().clone())
        .unwrap_or_else(|| Library::first(&choices));
    let actions = choices.clone();
    let apply = use_callback(move |action: Action| {
        let mut next = saved
            .peek()
            .clone()
            .or_else(|| initial.peek().clone())
            .unwrap_or_else(|| Library::first(&actions));
        match action {
            Action::Choose(selected) => next.choose(selected, &actions),
            Action::Save(name, layout) => next.save_named(&name, layout),
            Action::View(id, view) => {
                if actions
                    .iter()
                    .any(|c| c.view == view && c.unavailable.is_none())
                {
                    next.layout.tree.set_view(id, view);
                }
            }
            Action::Camera(role, show) => next.layout.set_camera(&role, show, &actions),
            Action::Resize(id, percent) => next.layout.tree.resize(id, percent),
            Action::Phone(mode) => next.layout.phone = mode,
            Action::Page(step) => next.layout.page(step),
        }
        if let Ok(raw) = serde_json::to_string(&next) {
            persist::set_string(model::STORAGE_KEY, &raw);
            save_failed
                .set(persist::get_string(model::STORAGE_KEY).as_deref() != Some(raw.as_str()));
        }
        saved.set(Some(next));
    });
    use_drop(move || {
        document::eval(&format!(
            "window.gs26ReplayLayoutObservers?.get('gs26-replay-panes-{instance}')?.()"
        ));
    });
    let mut layout = library.layout.clone();
    if let Some((id, percent)) = drag() {
        layout.tree.resize(id, percent);
    }
    let panes = layout.tree.leaves();
    let measured = terrain_heights.read();
    let (min_w, min_h) = geometry::minimum(&layout.tree, &measured);
    let (w, h, narrow) = viewport().unwrap_or_default();
    let stack = narrow || w < min_w;
    let pager = stack && layout.phone == Phone::Swipe && panes.len() > 1;
    // The camera preset puts one feed above the plot on a phone. Both
    // feeds remain in the explicit pager and in user-arranged layouts.
    let compact_cameras = stack
        && !pager
        && library.selection == Selection::Preset(1)
        && !layout.secondary_camera_shown;
    let position = panes
        .iter()
        .position(|(id, _)| *id == layout.selected)
        .unwrap_or(0);
    let mut leaves = Vec::new();
    let mut bars = Vec::new();
    let height = h.max(min_h);
    if !stack && viewport().is_some() {
        geometry::place(
            &layout.tree,
            &measured,
            Rect {
                w,
                h: height,
                ..Rect::default()
            },
            &mut leaves,
            &mut bars,
        );
    }
    drop(measured);
    // A reused pane can cross the desktop breakpoint without remounting.
    // Clear every dimension set by the previous split, even during a resize.
    let canvas = if stack {
        "height:auto".to_owned()
    } else {
        format!("height:{height}em")
    };
    let mut visible = Vec::new();
    let numbered = panes.iter().copied().enumerate();
    let pane_id = |(_, (id, _)): &(usize, (u64, &View))| format!("pane-{id}");
    for (pane_key, (index, (id, view))) in list_keys::keyed(numbered, pane_id) {
        let secondary_camera = compact_cameras && id == 2 && matches!(view, View::Camera(_));
        if secondary_camera || (pager && index != position) {
            continue;
        }
        let area = leaves
            .iter()
            .find(|(pane, _)| *pane == id)
            .map(|(_, rect)| rect.css(w, height))
            .unwrap_or_else(|| "left:auto;top:auto;width:100%;height:auto".to_owned());
        let label = model::caption(view, &choices);
        let reason = match choices.iter().find(|choice| choice.view == *view) {
            Some(choice) => choice.unavailable.clone(),
            None if matches!(view, View::Camera(_)) => Some(
                camera_reason
                    .clone()
                    .unwrap_or_else(|| "This saved video source is unavailable.".into()),
            ),
            None => Some("This view is unavailable in this recording.".into()),
        };
        visible.push(rsx! {
            section { key:"{pane_key}", id:"{root}-pane-{id}", class:"gs-card gs26-replay-pane", style:area,
                "data-replay-pane":"{id}", aria_label:"Pane {index+1}: {label}",
                div { class:"gs-section-header",
                    button { id:"{root}-view-{id}", r#type:"button", class:"gs-btn", aria_haspopup:"dialog",
                        aria_label:"Choose view for pane {index+1}", onclick:move |_|dialog.set(Some(Dialog::Views(id))), "{label}" }
                }
                if let Some(reason) = reason {
                    p { class:"gs-empty", role:"status", "{reason}" }
                } else {
                    RecordedPane { id, view:view.clone(), revision, render }
                }
            }
        });
    }
    let mut handles = Vec::new();
    for (divider_key, bar) in list_keys::keyed(bars, |bar| format!("divider-{}", bar.id)) {
        handles.push(divider(divider_key, bar, &root, w, height, apply));
    }
    let camera_count = choices
        .iter()
        .filter(|c| c.unavailable.is_none() && matches!(c.view, View::Camera(_)))
        .count();
    let shown = dialog();
    rsx! {
        section { id:"{root}", class:"gs26-replay-panes", aria_label:"Replay panes",
            onmounted:move |_| {
                spawn(async move {
                    let mut js = document::eval(concat!(
                        include_str!("terrain/layout.js"), "\n", include_str!("panes/gestures.js")
                    ));
                    if js.send(format!("gs26-replay-panes-{instance}")).is_err() { return; }
                    while let Ok(message) = js.recv::<Gesture>().await {
                        match message {
                            Gesture::Size { width, height, phone, terrain_heights: heights } => {
                                if width.is_finite() && height.is_finite() && width > 0. {
                                    viewport.set(Some((width,height,phone)));
                                    terrain_heights.set(heights.into_iter().collect());
                                }
                            }
                            Gesture::Drag { id, percent } => drag.set(Some((id,percent))),
                            Gesture::Drop { id, percent } => { drag.set(None); apply.call(Action::Resize(id, percent)); }
                            Gesture::Cancel => drag.set(None),
                            Gesture::Page { step } => apply.call(Action::Page(step)),
                        }
                    }
                });
            },
            div { class:"gs-btn-row gs26-replay-layout-tools",
                span { class:"gs-form-label", "Layout" }
                button { id:"{root}-layouts", r#type:"button", class:"gs-btn", aria_haspopup:"dialog",
                    aria_label:"Choose layout", onclick:move |_|dialog.set(Some(Dialog::Layouts)),
                    "{library.selection.label()}" }
                button { id:"{root}-edit", r#type:"button", class:"gs-btn gs-btn--ghost", aria_haspopup:"dialog",
                    onclick:move |_|dialog.set(Some(Dialog::Editor)), "Edit layout" }
                if stack && viewport().is_some() && panes.len() > 1 {
                    div { class:"gs-btn-row gs26-replay-layout-tools", role:"group", aria_label:"Phone layout",
                        for (mode, name) in [(Phone::Stack,"Stack"),(Phone::Swipe,"Swipe")] {
                            button { r#type:"button", class:"gs-btn gs-btn--ghost", aria_pressed:layout.phone==mode,
                                onclick:move |_|apply.call(Action::Phone(mode)), "{name}" }
                        }
                    }
                }
                if camera_count > 0 {
                    button { id:"{root}-cameras", r#type:"button", class:"gs-btn gs-btn--ghost gs26-replay-camera-trigger", aria_haspopup:"dialog",
                        onclick:move |_|dialog.set(Some(Dialog::Cameras)), "Cameras ({camera_count})" }
                }
            }
            if save_failed() {
                p { class:"gs-disabled-reason", role:"status", "This device could not save the layout." }
            }
            if pager {
                nav { class:"gs26-replay-pager", aria_label:"Replay pages", tabindex:"-1", "data-replay-pager":"",
                    button { r#type:"button", class:"gs-btn gs-btn--ghost", aria_label:"Previous", disabled:position==0,
                        onclick:move |_|apply.call(Action::Page(-1)), "Previous" }
                    span { role:"status", "Pane {position+1} of {panes.len()}" }
                    button { r#type:"button", class:"gs-btn gs-btn--ghost", aria_label:"Next", disabled:position+1>=panes.len(),
                        onclick:move |_|apply.call(Action::Page(1)), "Next" }
                }
            }
            div { class:"gs26-replay-canvas", style:"{canvas}", "data-replay-stacked":"{stack}",
                if viewport().is_some() {
                    {visible.into_iter()}
                    {handles.into_iter()}
                }
            }
            if let Some(which) = shown {
                dialogs::PaneDialog { which, root:root.clone(), library:library.clone(), choices:choices.clone(), camera_ranges, compact_cameras, apply,
                    onclose:move |_|dialog.set(None) }
            }
        }
    }
}

#[component]
fn RecordedPane(
    id: u64,
    view: View,
    render: Callback<(u64, View), Element>,
    revision: u64,
) -> Element {
    let _ = revision;
    render.call((id, view))
}

fn divider(
    divider_key: String,
    bar: Divider,
    root: &str,
    width: f64,
    height: f64,
    apply: Callback<Action>,
) -> Element {
    let Divider {
        first_pane,
        id,
        axis,
        rect,
        start,
        span,
        percent,
        min,
        max,
    } = bar;
    let (orient, name) = match axis {
        Axis::Across => ("vertical", "Left and right pane sizes"),
        Axis::Down => ("horizontal", "Top and bottom pane sizes"),
    };
    rsx! {
        div { key:"{divider_key}", class:"gs26-replay-divider", role:"separator", tabindex:"0",
            style:"{rect.css(width, height)}", aria_label:name, aria_controls:"{root}-pane-{first_pane}", aria_orientation:orient, aria_valuemin:"{min}",
            aria_valuemax:"{max}", aria_valuenow:"{percent}", aria_valuetext:"{percent} percent",
            "data-replay-divider":"{id}", "data-start":"{start}", "data-span":"{span}",
            onkeydown:move |ev| {
                let next = match (axis, ev.key()) {
                    (Axis::Across, Key::ArrowLeft) | (Axis::Down,Key::ArrowUp) => percent.saturating_sub(5),
                    (Axis::Across, Key::ArrowRight) | (Axis::Down,Key::ArrowDown) => percent.saturating_add(5),
                    (_,Key::Home) => min, (_,Key::End) => max, _ => return,
                };
                ev.prevent_default(); ev.stop_propagation();
                apply.call(Action::Resize(id, next.clamp(min,max)));
            }
        }
    }
}
