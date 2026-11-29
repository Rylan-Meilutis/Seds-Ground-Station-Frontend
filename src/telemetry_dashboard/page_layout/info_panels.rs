//! Personal ordering and visibility for informational panels, independent of viewport size.
use super::persist;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Bumped when Settings → Layout saves panel preferences, so mounted panel
/// lists reload them.
static PREFERENCES_REVISION: GlobalSignal<u64> = Signal::global(|| 0);
/// The panels each mounted page showed (page → id and title), so Settings →
/// Layout also offers panels it cannot derive from the station layout.
pub(in crate::telemetry_dashboard) static SEEN_PANELS: GlobalSignal<
    BTreeMap<String, Vec<(String, String)>>,
> = Signal::global(BTreeMap::new);

#[derive(Clone, PartialEq)]
pub(in crate::telemetry_dashboard) struct InfoPanel {
    pub id: String,
    pub title: String,
    pub category: String,
    pub content: Element,
}
impl InfoPanel {
    pub fn new(id: &str, title: &str, category: &str, content: Element) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            category: category.into(),
            content,
        }
    }
}
/// A page's saved panel order and the panels taken off.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub(in crate::telemetry_dashboard) struct Preferences {
    #[serde(default)]
    pub order: Vec<String>,
    #[serde(default)]
    pub hidden: Vec<String>,
}
fn preferences_key(page: &str) -> String {
    format!(
        "{}_panels_v1_{page}",
        super::personal_dashboard_customization_key()
    )
}
fn load(key: &str) -> Preferences {
    persist::get_string(key)
        .and_then(|raw| serde_json::from_str::<Preferences>(&raw).ok())
        .unwrap_or_default()
}
/// The saved preferences of one page of panels.
pub(in crate::telemetry_dashboard) fn load_preferences(page: &str) -> Preferences {
    load(&preferences_key(page))
}
/// Save one page's preferences (Settings → Layout) and refresh mounted pages.
pub(in crate::telemetry_dashboard) fn store_preferences(page: &str, value: &Preferences) {
    save(&preferences_key(page), value);
    *PREFERENCES_REVISION.write() += 1;
}
/// Panel ids in display order: saved order first, then new panels in their
/// own order.
pub(in crate::telemetry_dashboard) fn ordered_panel_ids(
    ids: &[String],
    preferences: &Preferences,
) -> Vec<String> {
    let mut ordered = Vec::new();
    for id in preferences.order.iter().chain(ids.iter()) {
        if ids.contains(id) && !ordered.contains(id) {
            ordered.push(id.clone());
        }
    }
    ordered
}
fn ordered_ids(panels: &[InfoPanel], preferences: &Preferences) -> Vec<String> {
    let ids: Vec<String> = panels.iter().map(|p| p.id.clone()).collect();
    ordered_panel_ids(&ids, preferences)
}
fn save(key: &str, value: &Preferences) {
    if let Ok(raw) = serde_json::to_string(value) {
        persist::set_string(key, &raw);
    }
}
#[component]
pub(in crate::telemetry_dashboard) fn InfoPanels(
    page: String,
    panels: Vec<InfoPanel>,
    #[props(default)] wide: bool,
    /// Arranged in Settings → Layout instead of in the page (no Arrange
    /// panels button).
    #[props(default)]
    arranged_in_settings: bool,
) -> Element {
    let key = preferences_key(&page);
    let initial = key.clone();
    let mut preferences = use_signal(move || load(&initial));
    // Settings → Layout saved: reload.
    let mut seen_revision = use_signal(|| *PREFERENCES_REVISION.peek());
    use_effect({
        let key = key.clone();
        move || {
            let revision = *PREFERENCES_REVISION.read();
            if revision != *seen_revision.peek() {
                seen_revision.set(revision);
                preferences.set(load(&key));
            }
        }
    });
    if arranged_in_settings {
        let seen: Vec<(String, String)> = panels
            .iter()
            .map(|panel| (panel.id.clone(), panel.title.clone()))
            .collect();
        if SEEN_PANELS.peek().get(&page) != Some(&seen) {
            let page = page.clone();
            spawn(async move {
                SEEN_PANELS.write().insert(page, seen);
            });
        }
    }
    let mut editing = use_signal(|| false);
    let mut selected = use_signal(|| "Overview".to_string());
    let mut categories = Vec::new();
    for panel in &panels {
        if !categories.contains(&panel.category) {
            categories.push(panel.category.clone());
        }
    }
    let active = if categories.contains(&selected.read()) {
        selected.read().clone()
    } else {
        categories.first().cloned().unwrap_or_default()
    };
    let order = ordered_ids(&panels, &preferences.read());
    rsx! {
        style {{include_str!("info_panels.css")}}
        section {class:"gs26-info-panels","data-wide":wide.to_string(),"aria-label":"Information panels",
            div {class:"gs26-info-toolbar",
                nav {"aria-label":"Information categories",if categories.len()>1 {for category in categories {
                    button {"aria-pressed":(active==category).to_string(),onclick:move |_|selected.set(category.clone()),"{category}"}
                }}}
                if !arranged_in_settings {
                    button {"aria-expanded":editing.read().to_string(),onclick:move |_|{let next=!*editing.read();editing.set(next);},if *editing.read(){"Done arranging"}else{"Arrange panels"}}
                }
            }
            if *editing.read() && !arranged_in_settings {
                div {class:"gs26-panel-editor",
                    div {class:"gs26-panel-editor-heading",span {"Saved for your account on this device."}
                        button {onclick:{let key=key.clone();move |_|{let next=Preferences::default();save(&key,&next);preferences.set(next);}},"Reset panels"}
                    }
                    for (index,id) in order.iter().enumerate() {
                        if let Some(panel)=panels.iter().find(|panel|&panel.id==id) {
                            {let id=id.clone();let ids=order.clone();let name=panel.title.clone();let category=panel.category.clone();let key=key.clone();
                            rsx! {div {class:"gs26-panel-editor-row",
                                label {input {r#type:"checkbox",checked:!preferences.read().hidden.contains(&id),onchange:{let id=id.clone();let key=key.clone();move |e|{let mut next=preferences.read().clone();next.hidden.retain(|old|old!=&id);if !e.checked(){next.hidden.push(id.clone());}save(&key,&next);preferences.set(next);}}} span {"{name}" small {"{category}"}}}
                                button {"aria-label":"Move {name} up",disabled:index==0,onclick:{let ids=ids.clone();let key=key.clone();move |_|{let mut next=preferences.read().clone();next.order=ids.clone();next.order.swap(index,index-1);save(&key,&next);preferences.set(next);}},"↑"}
                                button {"aria-label":"Move {name} down",disabled:index+1==ids.len(),onclick:move |_|{let mut next=preferences.read().clone();next.order=ids.clone();next.order.swap(index,index+1);save(&key,&next);preferences.set(next);},"↓"}
                            }}}
                        }
                    }
                }
            }
            div {class:"gs26-info-masonry",
                for id in &order {
                    if let Some(panel)=panels.iter().find(|panel|&panel.id==id && panel.category==active && !preferences.read().hidden.contains(id)) {
                        article {key:"{id}",class:"gs26-info-panel","data-panel-id":"{id}","aria-label":"{panel.title}",{panel.content.clone()}}
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_runtime_panels_append_and_duplicates_do_not_hide_information() {
        let panels = vec![
            InfoPanel::new("a", "A", "Overview", rsx! {}),
            InfoPanel::new("b", "B", "Overview", rsx! {}),
            InfoPanel::new("new", "New", "Network", rsx! {}),
        ];
        let prefs = Preferences {
            order: vec!["b".into(), "gone".into(), "b".into(), "a".into()],
            hidden: vec![],
        };
        assert_eq!(ordered_ids(&panels, &prefs), vec!["b", "a", "new"]);
    }
}
