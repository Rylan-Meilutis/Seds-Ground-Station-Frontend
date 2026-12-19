//! Read-only presentation of a saved recording at the player cursor.
mod catalog;
pub(super) mod frame;
use super::saved_replay::{Frame, ReplayContext};
use crate::telemetry_dashboard::{
    js_eval,
    layout::ThemeConfig,
    live_diagrams::{
        render::{self, DiagramSvg},
        shown::LiveStore,
        topology::Topology,
    },
    vehicle_geometry::Geometry,
};
pub(in crate::telemetry_dashboard) use catalog::Catalog;
use dioxus::prelude::*;
use frame::{Observations, presentation};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT_DRAWING: AtomicUsize = AtomicUsize::new(1);

pub(super) fn ambiguous_senders<'a>(
    series: impl Iterator<Item = (&'a String, &'a String)>,
) -> BTreeSet<String> {
    let mut unique = BTreeMap::new();
    let mut ambiguous = BTreeSet::new();
    for (ty, sender) in series {
        if unique
            .insert(ty, sender)
            .is_some_and(|other| other != sender)
        {
            ambiguous.insert(ty.clone());
        }
    }
    ambiguous
}

pub(super) fn saved_catalog(c: &ReplayContext) -> Catalog {
    c.diagram_catalog.clone().unwrap_or_else(|| {
        if c.mode_source == "inferred" {
            Catalog::default()
        } else {
            Catalog::app_template(&c.recorded_mode)
        }
    })
}

#[component]
pub(super) fn SavedDiagram(context: ReplayContext, frame: Frame, theme: ThemeConfig) -> Element {
    let catalog = saved_catalog(&context);
    let timeline = Timeline::new(
        context
            .mode_timeline
            .iter()
            .map(|entry| (entry.from_ms, entry.igt_active)),
    );
    let igt = timeline.at(
        frame.at_ms,
        context.mode_source != "inferred" && context.recorded_mode == "integrated_ground_test",
    );
    let preferred = preferred(&context.recorded_mode);
    let view = catalog
        .views
        .iter()
        .find(|v| v.id == preferred)
        .or_else(|| catalog.views.first());
    rsx! {
        style {{render::CSS}}
        section {class:"gs26-recorded-diagram",aria_label:"Recorded system overview",
            if let Some(view)=view {
                p {"{catalog.origin}"}
                for (detail_key, art) in crate::telemetry_dashboard::list_keys::keyed(std::iter::once(view), |v|format!("{}-{}",context.recording,v.id)) {
                    Artwork {key:"{detail_key}",view:art.clone(),geometry:catalog.geometry.clone(),theme:theme.clone(),frame:frame.clone(),igt}
                }
            } else {p {class:"gs-empty","Diagram unavailable for this recording."}}
        }
    }
}

#[derive(Clone)]
struct Timeline(Rc<Vec<(i64, bool)>>);
impl Timeline {
    fn new(points: impl Iterator<Item = (i64, bool)>) -> Self {
        let mut points: Vec<_> = points.collect();
        // Stable ordering preserves the archive's last observation at the same instant.
        points.sort_by_key(|p| p.0);
        Self(Rc::new(points))
    }
    fn at(&self, at: i64, fallback: bool) -> bool {
        self.0
            .partition_point(|(t, _)| *t <= at)
            .checked_sub(1)
            .map_or(self.0.is_empty() && fallback, |i| self.0[i].1)
    }
}
fn preferred(mode: &str) -> String {
    match mode {
        "normal" | "flight" => "flight",
        "integrated_ground_test" => "ground_test",
        other => other,
    }
    .into()
}

#[component]
pub(super) fn Panel(
    catalog: Catalog,
    frame: Frame,
    theme: ThemeConfig,
    igt: bool,
    preferred: String,
) -> Element {
    let mut chosen = use_signal(String::new);
    let views = catalog.views.as_ref();
    let selected = chosen();
    let view = views
        .iter()
        .find(|v| v.id == selected)
        .or_else(|| views.iter().find(|v| v.id == preferred))
        .or_else(|| views.first());
    rsx! {
        style {{render::CSS}}
        section {class:"gs26-recorded-diagram","aria-label":"Recorded system overview",
            if let Some(view)=view{
                if views.len()>3 {
                    crate::telemetry_dashboard::settings::form_controls::SettingSelect {
                        label:"Diagram".to_string(),value:view.id.clone(),
                        options:views.iter().map(|v|crate::telemetry_dashboard::settings::form_controls::SelectOption::new(&v.id,&v.title)).collect(),
                        onchange:move|id|chosen.set(id),
                    }
                }else if views.len()>1{
                    div {class:"gs-btn-row",role:"group","aria-label":"Diagram",
                        for index in [0usize,1,2] {
                            if let Some(v)=views.get(index) {
                                button {r#type:"button",class:if view.id==v.id{"gs-btn gs-btn--primary"}else{"gs-btn gs-btn--ghost"},
                                    "aria-pressed":if view.id==v.id{"true"}else{"false"},
                                    onclick:{let id=v.id.clone();move |_|chosen.set(id.clone())},
                                    if view.id==v.id {span{aria_hidden:"true","✓ "}} "{v.title}"
                                }
                            }
                        }
                    }
                }
                p { "{catalog.origin}" }
                for (art_key, art) in crate::telemetry_dashboard::list_keys::keyed(std::iter::once(view), |v| v.id.clone()) {
                    Artwork{key:"{art_key}",view:art.clone(),geometry:catalog.geometry.clone(),theme:theme.clone(),frame:frame.clone(),igt,pane:true}
                }
            }else{p{class:"gs-empty",role:"status","Diagram unavailable for this recording."}}
        }
    }
}

#[component]
fn Artwork(
    view: Topology,
    geometry: Option<Rc<Geometry>>,
    theme: ThemeConfig,
    frame: Frame,
    igt: bool,
    #[props(default)] pane: bool,
) -> Element {
    let (shown, lines) = presentation(&view, &Observations { frame: &frame, igt });
    let id = use_hook(|| NEXT_DRAWING.fetch_add(1, Ordering::Relaxed));
    use_drop(move || {
        if pane {
            js_eval(&format!("window.gs26RecordedLabels?.dispose({id});"));
        }
    });
    let store = use_hook(|| LiveStore::new(shown.clone(), String::new()));
    if store.differs(&shown, "") {
        store.apply(shown, String::new());
    }
    let vars = render::theme_vars(&theme);
    // The saved drawing's tight view box fits the original type. At 200%
    // a reading needs room above its label and below its value.
    let vertical_padding = if view.readings.is_empty() { 0.0 } else { 24.0 };
    let mut view = view;
    if geometry.is_none() {
        // DiagramSvg otherwise fills vehicle slots with the current station's outline.
        for frame in &mut view.frames {
            frame.vehicle = None;
        }
    }
    let show_key = pane && !lines.is_empty();
    let readings = rsx! {
        dl {class:"gs26-recorded-values",
            for (row_key, row) in crate::telemetry_dashboard::list_keys::keyed(lines, |row| row.id.clone()) {
                div {key:"{row_key}","data-recorded-id":"{row.id}","data-recorded-state":"{row.state}",
                    "data-drawing-value":if pane { store.reading(&row.id).and_then(|s| s.peek().as_ref().map(|r|r.value.clone())) } else { None },
                    dt{"{row.label}"} dd{"{row.value}"}
                }
            }
        }
    };
    rsx! {
        div {id:"recorded-art-{id}",class:"gs26-recorded-art",style:"{vars}",onmounted:move |_| {
            if pane {
                let labels = include_str!("reading_layout.js");
                js_eval(&format!("{labels}\nwindow.gs26RecordedLabels.mount({id});"));
            }
        },DiagramSvg{topology:view,store:store.clone(),vertical_padding,vehicle:geometry.as_deref().cloned()}}
        if show_key {
            section {class:"gs26-recorded-key", aria_labelledby:"recorded-key-{id}",
                h4 {id:"recorded-key-{id}", "Diagram readings"}
                {readings}
            }
        } else {
            {readings}
        }
    }
}

#[cfg(test)]
mod tests;
