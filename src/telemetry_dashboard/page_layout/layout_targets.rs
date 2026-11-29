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
use super::layout::{BatteryLayoutConfig, DataTabLayout, LayoutConfig};
use super::layout_editor::{
    Arrangement, DASHBOARD_TARGET, EditorItem, EditorSlot, LayoutModel, LayoutTarget, PAGES_TARGET,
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
    let available = available_main_tabs(layout, abort_only_mode, calibration);
    let catalog: Vec<EditorItem> = available
        .iter()
        .map(|tab| {
            let id = main_tab_to_str(*tab);
            EditorItem {
                id: id.to_string(),
                label: main_tab_label(layout, *tab),
                group: navigation_rail::group(id).to_string(),
                icon: Some(navigation_rail::icon(id)),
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
    let shown = configured_main_tabs(layout, abort_only_mode, calibration, &current);
    let defaults = configured_main_tabs(
        layout,
        abort_only_mode,
        calibration,
        &DashboardCustomization::default(),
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
}
