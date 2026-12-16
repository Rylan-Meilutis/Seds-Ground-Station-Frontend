//! What Settings → Layout can arrange. Each function builds one
//! [`LayoutTarget`] for the generic editor in `layout_editor.rs`.
//!
//! To add a target (the watch, say): write a function here that returns a
//! `LayoutTarget` with its slots (for a watch: "Watch face", "Actions"), a
//! catalog of the items the backend offers, the saved and default
//! arrangements, a preview frame (a watch-shaped box drawing the
//! arrangement) and an `on_save` that stores it; then add it to the list
//! `dashboard_component.rs` passes to `LayoutEditor`.
use super::custom_dashboard::{self, Card};
use super::data_tab::DataPanelPage;
use super::info_panels::{self, Preferences};
use super::layout::{BatteryLayoutConfig, DataTabLayout, LayoutConfig};
use super::layout_editor::{
    Arrangement, DASHBOARD_TARGET, DATA_TARGET, EditorItem, EditorSlot, LayoutModel, LayoutTarget,
    PAGES_TARGET,
};
use super::navigation_rail;
use super::{
    DashboardCustomization, MainTab, available_main_tabs, configured_main_tabs, main_tab_from_str,
    main_tab_label, main_tab_to_str, save_dashboard_customization,
};
use dioxus::prelude::*;

/// Pages: the tabs listed in the sidebar and the tab menu, in order. Pages
/// not placed are switched off.
pub(in crate::telemetry_dashboard) fn pages_target(
    layout: &LayoutConfig,
    abort_only_mode: bool,
    calibration: Option<bool>,
    mut customization: Signal<DashboardCustomization>,
) -> LayoutTarget {
    let access = crate::auth::PageAccess::current();
    let available = available_main_tabs(layout, abort_only_mode, calibration, access);
    let catalog: Vec<EditorItem> = available
        .iter()
        .map(|tab| {
            let id = main_tab_to_str(*tab);
            let label = main_tab_label(layout, *tab);
            EditorItem {
                id: id.to_string(),
                icon: Some(navigation_rail::entry_icon(id, &label)),
                label,
                group: navigation_rail::group(id).to_string(),
                locked: *tab == MainTab::State,
                hint: String::new(),
                ..Default::default()
            }
        })
        .collect();
    let ids = |tabs: Vec<MainTab>| {
        tabs.into_iter()
            .map(|tab| main_tab_to_str(tab).to_string())
            .collect::<Vec<_>>()
    };
    let current = customization.read().clone();
    let shown = configured_main_tabs(layout, abort_only_mode, calibration, &current, access);
    let defaults = configured_main_tabs(
        layout,
        abort_only_mode,
        calibration,
        &DashboardCustomization::default(),
        access,
    );
    let labels = catalog.clone();
    LayoutTarget {
        model: LayoutModel {
            id: PAGES_TARGET.to_string(),
            title: "Pages".to_string(),
            slots: vec![EditorSlot {
                title: "Tabs".to_string(),
                hint: "In this order in the tab menu; the sidebar groups them by section"
                    .to_string(),
                ..Default::default()
            }],
            catalog,
            initial: vec![ids(shown)],
            defaults: vec![ids(defaults)],
        },
        preview: Callback::new(
            move |arrangement: Arrangement| rsx! { PagesPreview { items: labels.clone(), arrangement } },
        ),
        item_details: None,
        on_save: Callback::new(move |arrangement: Arrangement| {
            let next = customization_from(&available, &customization.peek(), &arrangement);
            save_dashboard_customization(&next);
            customization.set(next);
        }),
    }
}

/// The saved page layout for an editor arrangement: placed pages in order
/// and on, the rest off.
pub(super) fn customization_from(
    available: &[MainTab],
    previous: &DashboardCustomization,
    arrangement: &Arrangement,
) -> DashboardCustomization {
    let placed: Vec<String> = arrangement.first().cloned().unwrap_or_default();
    let mut next = DashboardCustomization {
        order: placed.clone(),
        hidden: Vec::new(),
    };
    for id in &previous.order {
        if !next.order.contains(id) {
            next.order.push(id.clone());
        }
    }
    for tab in available {
        let id = main_tab_to_str(*tab).to_string();
        if *tab != MainTab::State && !placed.contains(&id) {
            next.hidden.push(id);
        }
    }
    // Pages this session cannot see keep their previous setting.
    for id in &previous.hidden {
        if !available.contains(&main_tab_from_str(id)) && !next.hidden.contains(id) {
            next.hidden.push(id.clone());
        }
    }
    next
}

#[component]
fn PagesPreview(items: Vec<EditorItem>, arrangement: Arrangement) -> Element {
    let find = |id: &String| items.iter().find(|item| &item.id == id).cloned();
    let tabs: Vec<EditorItem> = arrangement
        .first()
        .map(|ids| ids.iter().filter_map(find).collect())
        .unwrap_or_default();
    rsx! {
        div { style: "display:flex;flex-direction:column;gap:2px;font-size:12px;",
            for group in navigation_rail::GROUPS {
                if tabs.iter().any(|item| item.group == group) {
                    div { key: "g-{group}",
                        div { style: "margin:4px 0 2px;font-size:10px;text-transform:uppercase;letter-spacing:.1em;color:#64748b;", "{group}" }
                        for item in tabs.iter().filter(|item| item.group == group) {
                            div { key: "t-{item.id}", style: "display:flex;align-items:center;gap:8px;padding:5px 8px;border-radius:8px;color:#cbd5e1;",
                                if let Some(icon) = item.icon { svg { view_box: "0 0 24 24", style: "width:16px;height:16px;fill:none;stroke:currentColor;stroke-width:1.5;", path { d: icon } } }
                                span { "{item.label}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Dashboard cards: the order and which are shown. Hidden cards and new
/// telemetry or camera cards come from + Add; ✎ edits a card's source.
pub(in crate::telemetry_dashboard) fn dashboard_target(
    cards: Signal<Vec<Card>>,
    data_layout: &DataTabLayout,
    battery: &BatteryLayoutConfig,
    valves: &[(usize, String)],
) -> LayoutTarget {
    let current = cards.read().clone();
    let defaults = custom_dashboard::default_cards(data_layout, battery, valves);
    // Defaults the viewer removed come back with Reset to defaults.
    let mut catalog = custom_dashboard::editor_items(&current);
    for item in custom_dashboard::editor_items(&defaults) {
        if !catalog.iter().any(|other| other.id == item.id) {
            catalog.push(item);
        }
    }
    let preview_items = catalog.clone();
    let details_layout = data_layout.clone();
    LayoutTarget {
        model: LayoutModel {
            id: DASHBOARD_TARGET.to_string(),
            title: "Dashboard".to_string(),
            slots: vec![EditorSlot {
                title: "Dashboard cards".to_string(),
                hint: "Shown top to bottom, grouped by section".to_string(),
                max: Some(32),
                ..Default::default()
            }],
            catalog,
            initial: custom_dashboard::arrangement(&current),
            defaults: custom_dashboard::arrangement(&defaults),
        },
        preview: Callback::new(move |arrangement: Arrangement| {
            rsx! {
                custom_dashboard::DashboardPreview { items: preview_items.clone(), ids: arrangement.first().cloned().unwrap_or_default() }
            }
        }),
        item_details: Some(Callback::new(move |id: String| {
            rsx! {
                custom_dashboard::CardDetails { card_id: id, data_layout: details_layout.clone() }
            }
        })),
        on_save: Callback::new(move |arrangement: Arrangement| {
            let next = custom_dashboard::apply_arrangement(&cards.peek(), &defaults, &arrangement);
            custom_dashboard::store_cards(cards, next);
        }),
    }
}

/// Data tab: the charts of each Data tab view, in order. Charts taken off are
/// hidden in that view. Views come from the station layout, plus any panel a
/// mounted Data tab showed that the layout does not describe.
pub(in crate::telemetry_dashboard) fn data_target(
    data_layout: &DataTabLayout,
    fill_source: Option<&str>,
) -> LayoutTarget {
    let mut pages = super::data_tab::data_panel_pages(data_layout.clone(), fill_source);
    merge_seen_panels(&mut pages, &info_panels::SEEN_PANELS.peek());
    let saved: Vec<Preferences> = pages
        .iter()
        .map(|page| info_panels::load_preferences(&page.page))
        .collect();
    data_target_from(pages, saved)
}

/// Add panels a mounted page showed that the layout-derived pages lack.
pub(super) fn merge_seen_panels(
    pages: &mut Vec<DataPanelPage>,
    seen: &std::collections::BTreeMap<String, Vec<(String, String)>>,
) {
    for (page, panels) in seen {
        if !page.starts_with("data-") {
            continue;
        }
        match pages.iter_mut().find(|other| &other.page == page) {
            Some(existing) => {
                for panel in panels {
                    if !existing.panels.iter().any(|(id, _)| *id == panel.0) {
                        existing.panels.push(panel.clone());
                    }
                }
            }
            None => pages.push(DataPanelPage {
                page: page.clone(),
                title: page.trim_start_matches("data-").to_string(),
                panels: panels.clone(),
            }),
        }
    }
}

/// Item ids are `<page>|<panel id>`: panel ids repeat across views.
fn data_item_id(page: &str, panel: &str) -> String {
    format!("{page}|{panel}")
}

fn data_target_from(pages: Vec<DataPanelPage>, saved: Vec<Preferences>) -> LayoutTarget {
    let model = data_model(&pages, &saved);
    let preview_pages = pages.clone();
    LayoutTarget {
        model,
        preview: Callback::new(move |arrangement: Arrangement| {
            rsx! { DataPreview { pages: preview_pages.clone(), arrangement } }
        }),
        item_details: None,
        on_save: Callback::new(move |arrangement: Arrangement| {
            for (index, page) in pages.iter().enumerate() {
                let previous = saved.get(index).cloned().unwrap_or_default();
                let placed = arrangement.get(index).cloned().unwrap_or_default();
                let next = data_preferences_from(page, &previous, &placed);
                if next != previous {
                    info_panels::store_preferences(&page.page, &next);
                }
            }
        }),
    }
}

/// One slot per view; each view's charts go only in its own slot.
pub(super) fn data_model(pages: &[DataPanelPage], saved: &[Preferences]) -> LayoutModel {
    let mut catalog = Vec::new();
    let mut slots = Vec::new();
    let mut initial = Vec::new();
    let mut defaults = Vec::new();
    for (page, preferences) in pages.iter().zip(saved.iter()) {
        let ids: Vec<String> = page.panels.iter().map(|(id, _)| id.clone()).collect();
        for (id, title) in &page.panels {
            catalog.push(EditorItem {
                id: data_item_id(&page.page, id),
                label: title.clone(),
                group: page.title.clone(),
                kind: page.page.clone(),
                ..Default::default()
            });
        }
        slots.push(EditorSlot {
            title: page.title.clone(),
            hint: "Charts, top to bottom".to_string(),
            accepts: page.page.clone(),
            ..Default::default()
        });
        initial.push(
            info_panels::ordered_panel_ids(&ids, preferences)
                .into_iter()
                .filter(|id| !preferences.hidden.contains(id))
                .map(|id| data_item_id(&page.page, &id))
                .collect(),
        );
        defaults.push(ids.iter().map(|id| data_item_id(&page.page, id)).collect());
    }
    LayoutModel {
        id: DATA_TARGET.to_string(),
        title: "Data".to_string(),
        slots,
        catalog,
        initial,
        defaults,
    }
}

/// A view's saved preferences for its placed charts: their order first (then
/// panels the editor did not know, as before), the rest hidden.
pub(super) fn data_preferences_from(
    page: &DataPanelPage,
    previous: &Preferences,
    placed: &[String],
) -> Preferences {
    let prefix = format!("{}|", page.page);
    let placed: Vec<String> = placed
        .iter()
        .filter_map(|id| id.strip_prefix(&prefix).map(str::to_string))
        .collect();
    let known = |id: &String| page.panels.iter().any(|(other, _)| other == id);
    let mut next = Preferences {
        order: placed.clone(),
        hidden: Vec::new(),
    };
    for id in &previous.order {
        if !known(id) && !next.order.contains(id) {
            next.order.push(id.clone());
        }
    }
    for (id, _) in &page.panels {
        if !placed.contains(id) {
            next.hidden.push(id.clone());
        }
    }
    for id in &previous.hidden {
        if !known(id) && !next.hidden.contains(id) {
            next.hidden.push(id.clone());
        }
    }
    next
}

#[component]
fn DataPreview(pages: Vec<DataPanelPage>, arrangement: Arrangement) -> Element {
    rsx! {
        div { style: "display:flex;flex-direction:column;gap:8px;font-size:12px;",
            for (index, page) in pages.iter().enumerate() {
                div { key: "{page.page}",
                    div { style: "margin:2px 0 4px;font-size:10px;text-transform:uppercase;letter-spacing:.1em;color:#64748b;", "{page.title}" }
                    if arrangement.get(index).is_none_or(|ids| ids.is_empty()) {
                        div { style: "padding:6px 8px;color:#64748b;", "No charts" }
                    }
                    for id in arrangement.get(index).cloned().unwrap_or_default() {
                        {
                            let label = page.panels.iter().find(|(panel, _)| data_item_id(&page.page, panel) == id).map(|(_, title)| title.clone()).unwrap_or_default();
                            rsx! {
                                div { key: "{id}", style: "display:flex;align-items:center;gap:8px;margin:0 0 4px;padding:10px 8px;border-radius:8px;border:1px solid #334155;color:#cbd5e1;",
                                    svg { view_box: "0 0 24 24", style: "width:16px;height:16px;fill:none;stroke:currentColor;stroke-width:1.5;", path { d: "M3 3v18h18 M5 16l4-7 4 5 6-9" } }
                                    span { "{label}" }
                                }
                            }
                        }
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
    fn saving_pages_turns_unplaced_pages_off_and_keeps_the_dashboard_on() {
        let available = [
            MainTab::State,
            MainTab::Map,
            MainTab::Data,
            MainTab::RawStreams,
            MainTab::Checklists,
        ];
        let previous = DashboardCustomization::default();
        let arrangement = vec![vec!["map".to_string(), "raw-streams".to_string()]];
        let next = customization_from(&available, &previous, &arrangement);
        assert!(!next.is_hidden(MainTab::State) && !next.is_hidden(MainTab::Map));
        assert!(!next.is_hidden(MainTab::RawStreams));
        assert!(next.is_hidden(MainTab::Data) && next.is_hidden(MainTab::Checklists));
        assert_eq!(
            next.order[..2],
            ["map".to_string(), "raw-streams".to_string()]
        );
        // A page this account cannot see keeps its earlier choice.
        let previous = DashboardCustomization {
            hidden: vec!["stream-manager".into()],
            ..Default::default()
        };
        let next = customization_from(&available, &previous, &arrangement);
        assert!(next.hidden.contains(&"stream-manager".to_string()));
    }

    #[test]
    fn data_arrangement_keeps_saved_orders_and_hides_removed_charts() {
        let page = DataPanelPage {
            page: "data-PT".into(),
            title: "Pressure".into(),
            panels: vec![
                ("a".into(), "A".into()),
                ("b".into(), "B".into()),
                ("c".into(), "C".into()),
            ],
        };
        // A saved order from the in-page arranger, with a chart this layout no longer has.
        let saved = Preferences {
            order: vec!["c".into(), "gone".into(), "a".into()],
            hidden: vec!["b".into(), "old".into()],
        };
        let target = data_model(std::slice::from_ref(&page), std::slice::from_ref(&saved));
        let id = |panel: &str| data_item_id("data-PT", panel);
        assert_eq!(target.initial, vec![vec![id("c"), id("a")]]);
        assert_eq!(target.defaults, vec![vec![id("a"), id("b"), id("c")]]);
        assert_eq!(target.slots[0].accepts, "data-PT");
        assert!(target.catalog.iter().all(|item| item.kind == "data-PT"));
        // Put B back first and take C off.
        let next = data_preferences_from(&page, &saved, &[id("b"), id("a")]);
        assert_eq!(next.order, ["b", "a", "gone"]);
        assert_eq!(next.hidden, ["c", "old"]);
        // A panel a mounted Data tab showed shows up in the editor.
        let mut pages = vec![page];
        let mut seen = std::collections::BTreeMap::new();
        seen.insert(
            "data-PT".to_string(),
            vec![("coords".to_string(), "Coordinates".to_string())],
        );
        seen.insert(
            "detailed".to_string(),
            vec![("x".to_string(), "X".to_string())],
        );
        merge_seen_panels(&mut pages, &seen);
        assert_eq!(pages.len(), 1);
        assert!(pages[0].panels.iter().any(|(id, _)| id == "coords"));
    }
}
