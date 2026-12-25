//! A single, read-only player for a selected archive or an explicitly opened file.
mod archive;
mod cameras;
mod observations;
mod panes;
mod player;
mod portable;
mod samples;
pub(in crate::telemetry_dashboard) mod terrain;
mod timeline;

use crate::telemetry_dashboard::{
    DashboardCustomization, MainTab, list_keys, local_station, open_dashboard_tool,
    recording::recording_picker::SavedRecordingPicker, recording_download::ExportOwner,
};
use dioxus::html::FileData;
use dioxus::prelude::*;
pub(super) use portable::PortableReplay;
use serde::{Deserialize, Serialize};
use std::rc::Rc;
pub(super) use timeline::clock_label;

/// A closing dialog yields to a user who has already moved on. Only use
/// these internal selectors from the rendered controls, never archive data.
fn restore_focus(selector: &str, fallback: Option<&str>) {
    let fallback = fallback.unwrap_or(selector);
    crate::telemetry_dashboard::js_eval(&format!(
        "requestAnimationFrame(()=>{{
            const active=document.activeElement;
            if(active&&active!==document.body&&active!==document.documentElement)return;
            (document.querySelector('{selector}')??document.querySelector('{fallback}'))?.focus();
        }})"
    ));
}

const CSS: &str = include_str!("../replay_view.css");

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum View {
    Flight,
    Overview,
    Sensors,
    Valves,
    Graphs,
    Camera(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Choice {
    pub view: View,
    pub label: String,
    pub unavailable: Option<String>,
}

#[derive(Clone)]
struct Binding(Option<Rc<ExportOwner>>);

impl Binding {
    fn valid(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|owner| owner.same_station_and_account() && crate::auth::can_view_data())
    }
}

impl PartialEq for Binding {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

#[derive(Clone)]
enum Selection {
    Saved {
        id: String,
        title: String,
        binding: Binding,
    },
    File(archive::Loaded),
}

impl Selection {
    fn saved(id: String, title: String) -> Self {
        Self::Saved {
            id,
            title,
            binding: Binding(ExportOwner::capture().ok()),
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::telemetry_dashboard) struct Navigation {
    active: Signal<MainTab>,
    customization: Signal<DashboardCustomization>,
    previous: Signal<Option<MainTab>>,
    selected: Signal<Option<Selection>>,
    generation: Signal<u64>,
}

impl Navigation {
    fn choose(mut self, selection: Selection) {
        self.generation.with_mut(|n| *n = n.wrapping_add(1));
        self.selected.set(Some(selection));
    }

    pub(in crate::telemetry_dashboard) fn forget_deleted(mut self, targets: &[String]) {
        let deleted = self.selected.with_peek(|selected| {
            let Some(Selection::Saved { id, .. }) = selected else {
                return false;
            };
            targets.iter().any(|target| {
                target == id
                    || super::saved_replay::merge_sd_id(target) == *id
                    || super::saved_replay::sd_only_id(target) == *id
            })
        });
        if deleted {
            self.retire();
            self.previous.set(None);
        }
    }

    pub(in crate::telemetry_dashboard) fn open(mut self, id: String, title: String) {
        let start = *self.active.peek();
        if start != MainTab::Vehicle {
            self.previous.set(Some(start));
        }
        self.choose(Selection::saved(id, title));
        open_dashboard_tool(MainTab::Vehicle, self.active, self.customization);
    }

    fn retire(mut self) {
        self.generation.with_mut(|n| *n = n.wrapping_add(1));
        self.selected.set(None);
    }

    fn close(mut self) {
        self.retire();
        let prior = self.previous.write().take();
        if let Some(tab) = prior {
            self.active.set(tab);
        }
    }
}

/// One dashboard selection. Direct links only accept a recording name, never
/// a host, credentials, commands or a replacement application route.
pub(in crate::telemetry_dashboard) fn use_navigation(
    active: Signal<MainTab>,
    customization: Signal<DashboardCustomization>,
    visible: Memo<Vec<MainTab>>,
) {
    let previous = use_signal(|| None);
    let selected = use_signal(|| None);
    let generation = use_signal(|| 0);
    let navigation = use_context_provider(move || Navigation {
        active,
        customization,
        previous,
        selected,
        generation,
    });
    let mut link = use_signal(recording_link);
    use_effect(move || {
        let pages = visible();
        if pages.is_empty() {
            return;
        }
        let Some(id) = link.peek().clone() else {
            return;
        };
        link.set(None);
        if pages.contains(&MainTab::Vehicle) && crate::auth::can_view_data() {
            clear_recording_link();
            navigation.choose(Selection::saved(id.clone(), id));
            let mut active = active;
            active.set(MainTab::Vehicle);
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn recording_link() -> Option<String> {
    let url = web_sys::Url::new(&web_sys::window()?.location().href().ok()?).ok()?;
    if !matches!(url.pathname().as_str(), "/" | "/dashboard") {
        return None;
    }
    url.search_params()
        .get("replay")
        .filter(|id| valid_link_id(id))
}

#[cfg(any(test, target_arch = "wasm32"))]
fn valid_link_id(id: &str) -> bool {
    !id.trim().is_empty()
        && id.len() <= 512
        && !id.contains(['/', '\\', '?', '#'])
        && !matches!(id, "." | "..")
        && !id.chars().any(char::is_control)
}

#[cfg(not(target_arch = "wasm32"))]
fn recording_link() -> Option<String> {
    None
}

fn clear_recording_link() {
    #[cfg(target_arch = "wasm32")]
    crate::telemetry_dashboard::js_eval(
        "(()=>{const u=new URL(location.href);u.searchParams.delete('replay');history.replaceState(history.state,'',u.href)})()",
    );
}

#[component]
pub(in crate::telemetry_dashboard) fn ReplayPage() -> Element {
    let navigation = use_context::<Navigation>();
    let mut picking = use_signal(|| false);
    let mut error = use_signal(String::new);
    let mut ticket = use_signal(|| 0u64);
    // The file task belongs to this page. A tab switch cancels it and
    // drops its progress state, so the next visit always has a picker.
    let mut opening = use_signal(|| false);
    let selected = (navigation.selected)();
    let epoch = (navigation.generation)();
    let chosen = selected.is_some();
    let mut close = move |_: ()| {
        opening.set(false);
        ticket.with_mut(|n| *n += 1);
        error.set(String::new());
        picking.set(false);
        navigation.close();
    };
    let choose = move |_| picking.set(true);
    let content = match selected {
        None => rsx! {},
        Some(Selection::Saved { id, title, binding }) => rsx! {
            for (station_key, _) in list_keys::keyed([epoch],u64::to_string) {
                player::StationPage{key:"{station_key}", id:id.clone(), title:title.clone(), binding:binding.clone(), on_choose:choose,on_close:close}
            }
        },
        Some(Selection::File(data)) => rsx! {
            for (local_key, _) in list_keys::keyed([epoch],u64::to_string) {
                player::Player {key:"{local_key}",title:data.0.file.as_ref().map(|f|f.title.clone()).unwrap_or_default(), data:data.clone(), on_choose:choose, on_close:close }
            }
        },
    };
    rsx! {
        style { "{CSS}" }
        div { class:"gs26-r1-page gs26-page",
            if !error().is_empty() {
                p {role:"status",class:"gs-disabled-reason","{error}"}
            }
            {content}
            if opening() {
                div {class:"gs26-r1-picker-shell", "data-replay-workspace":"",
                    p {role:"status","Opening file…"}
                    button {r#type:"button",class:"gs-btn",onclick:move |_|close(()),"Cancel"}
                }
            } else if !chosen || picking() {
                div {class:"gs26-r1-picker-shell", "data-replay-workspace":(!chosen).then_some(""),
                    SavedRecordingPicker {
                        can_cancel:chosen,
                        on_select:move |(id,title)|{
                            ticket.with_mut(|n|*n+=1);
                            error.set(String::new());
                            picking.set(false);
                            navigation.choose(Selection::saved(id,title));
                        },
                        on_cancel:move |_|{
                            ticket.with_mut(|n|*n+=1);
                            picking.set(false);
                            restore_focus("[data-replay-choose]", None);
                        },
                        on_open_file:move |file:FileData|{
                            picking.set(false);
                            error.set(String::new());
                            opening.set(true);
                            ticket.with_mut(|n|*n+=1);
                            let requested = *ticket.peek();
                            navigation.retire();
                            let epoch = *navigation.generation.peek();
                            let path = super::offline_preview::picked_path(&file);
                            let name = file.name();
                            spawn(async move {
                                let opened = open_document(file).await.and_then(|session|PortableReplay::from_session(&session));
                                if !ticket.try_peek().is_ok_and(|now|*now==requested)
                                    || !navigation.generation.try_peek().is_ok_and(|g|*g==epoch) {return;}
                                opening.set(false);
                                match opened {
                                    Ok(doc)=>{
                                        error.set(String::new());
                                        super::offline_preview::remember(&name,path.as_deref());
                                        navigation.choose(Selection::File(archive::Archive::file(Rc::new(doc))));
                                    }
                                    Err(reason)=>{
                                        error.set(reason);
                                    }
                                }
                            });
                        }
                    }
                }
            }
        }
    }
}

async fn open_document(file: FileData) -> Result<local_station::Session, String> {
    if file.size() as usize > crate::opened_file::MAX_BYTES {
        return Err("Choose a replay file no larger than 192 MiB.".into());
    }
    let bytes = file
        .read_bytes()
        .await
        .map_err(|_| "This replay file cannot be read.")?;
    super::offline_preview::open_bytes(&file.name(), &bytes)
        .map_err(|_| "This file is not a readable replay.".to_owned())
}

#[derive(Clone, Props)]
pub(super) struct FilePageProps {
    pub(super) document: Rc<PortableReplay>,
    pub(super) on_close: EventHandler<()>,
    pub(super) on_replace: EventHandler<FileData>,
}

impl PartialEq for FilePageProps {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.document, &other.document)
            && self.on_close == other.on_close
            && self.on_replace == other.on_replace
    }
}

#[allow(non_snake_case)]
pub(super) fn FilePage(props: FilePageProps) -> Element {
    let data = use_hook(|| archive::Archive::file(props.document.clone()));
    rsx! {
        style { "{CSS}" }
        div {class:"gs26-r1-page gs26-page",
            player::Player {data, title:props.document.title.clone(),on_close:props.on_close,on_file:props.on_replace}
        }
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn OpenFile(on_open: EventHandler<FileData>) -> Element {
    rsx! {
        label {class:"gs-btn gs-btn--ghost gs26-r1-file", "Open file"
            input {r#type:"file", "data-replay-file":"", aria_label:"Open file",
                onchange:move|event|if let Some(file)=event.files().into_iter().next(){on_open.call(file)}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgetting_deleted_recordings_retires_only_the_matching_replay_and_sd_views() {
        let dom = VirtualDom::new(|| rsx! {});
        dom.in_scope(ScopeId::ROOT, || {
            for id in ["sample", "merge-sd.sample", "sd-only.sample"] {
                let nav = Navigation {
                    active: Signal::new(MainTab::DataExport),
                    customization: Signal::new(DashboardCustomization::default()),
                    previous: Signal::new(Some(MainTab::DataExport)),
                    selected: Signal::new(Some(Selection::Saved {
                        id: id.into(),
                        title: "Example".into(),
                        binding: Binding(None),
                    })),
                    generation: Signal::new(1),
                };
                nav.forget_deleted(&["other".into()]);
                assert!(nav.selected.peek().is_some());
                assert_eq!(*nav.generation.peek(), 1);
                nav.forget_deleted(&["other".into(), "sample".into()]);
                assert!(nav.selected.peek().is_none());
                assert!(nav.previous.peek().is_none());
                assert_eq!(*nav.generation.peek(), 2);
                assert!(*nav.active.peek() == MainTab::DataExport);
            }
        });
    }

    #[test]
    fn links_carry_only_a_single_recording_key() {
        assert!(valid_link_id("clip:20261110-A"));
        for bad in [
            "",
            "  ",
            ".",
            "..",
            "/elsewhere",
            "http://offline",
            "a#b",
            "a?b",
            "a\nb",
        ] {
            assert!(!valid_link_id(bad));
        }
    }
}
