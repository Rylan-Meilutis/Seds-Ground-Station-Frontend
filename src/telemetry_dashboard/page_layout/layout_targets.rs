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
    _available_main_tabs, _main_tab_from_str, _main_tab_label, _main_tab_to_str,
    _primary_and_more_tabs, DashboardCustomization, MainTab, save_dashboard_customization,
};
use dioxus::prelude::*;

const TOP_BAR_MAX: usize = 6;

/// Pages: the top bar and the More menu. Pages not placed are switched off.
pub(in crate::telemetry_dashboard) fn pages_target(
    layout: &LayoutConfig,
    abort_only_mode: bool,
    calibration: Option<bool>,
    mut customization: Signal<DashboardCustomization>,
) -> LayoutTarget {
    let available = _available_main_tabs(layout, abort_only_mode, calibration);
    let catalog: Vec<EditorItem> = available
        .iter()
        .map(|tab| {
            let id = _main_tab_to_str(*tab);
            EditorItem {
                id: id.to_string(),
                label: _main_tab_label(layout, *tab),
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
            .map(|tab| _main_tab_to_str(tab).to_string())
            .collect::<Vec<_>>()
    };
    let current = customization.read().clone();
    let (primary, more) = _primary_and_more_tabs(layout, abort_only_mode, calibration, &current);
    let (default_primary, default_more) = _primary_and_more_tabs(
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
            slots: vec![
                EditorSlot {
                    title: "Top bar".to_string(),
                    hint: format!("Always in view · up to {TOP_BAR_MAX}"),
                    max: Some(TOP_BAR_MAX),
                    ..Default::default()
                },
                EditorSlot {
                    title: "More".to_string(),
                    hint: "Grouped under More".to_string(),
                    ..Default::default()
                },
            ],
            catalog,
            initial: vec![ids(primary), ids(more)],
            defaults: vec![ids(default_primary), ids(default_more)],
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
    let primary: Vec<String> = arrangement.first().cloned().unwrap_or_default();
    let more: Vec<String> = arrangement.get(1).cloned().unwrap_or_default();
    let mut next = DashboardCustomization {
        order: Vec::new(),
        hidden: Vec::new(),
        primary: Vec::new(),
        shown: Vec::new(),
        ..Default::default()
    };
    next.order = primary.iter().chain(more.iter()).cloned().collect();
    for id in &previous.order {
        if !next.order.contains(id) {
            next.order.push(id.clone());
        }
    }
    next.primary = primary.clone();
    if !next.primary.iter().any(|id| id == "state") {
        next.primary.insert(0, "state".to_string());
    }
    for tab in available {
        let id = _main_tab_to_str(*tab).to_string();
        if *tab == MainTab::State {
            continue;
        }
        if primary.contains(&id) || more.contains(&id) {
            next.show(*tab);
        } else {
            next.hidden.push(id);
        }
    }
    // Pages this session cannot see keep their previous setting.
    for id in previous.hidden.iter().chain(previous.shown.iter()) {
        let tab = _main_tab_from_str(id);
        if !available.contains(&tab) {
            if previous.hidden.contains(id) && !next.hidden.contains(id) {
                next.hidden.push(id.clone());
            }
            if previous.shown.contains(id) && !next.shown.contains(id) {
                next.shown.push(id.clone());
            }
        }
    }
    next
}

#[component]
fn PagesPreview(items: Vec<EditorItem>, arrangement: Arrangement) -> Element {
    let find = |id: &String| items.iter().find(|item| &item.id == id).cloned();
    let primary: Vec<EditorItem> = arrangement
        .first()
        .map(|ids| ids.iter().filter_map(find).collect())
        .unwrap_or_default();
    let more: Vec<EditorItem> = arrangement
        .get(1)
        .map(|ids| ids.iter().filter_map(find).collect())
        .unwrap_or_default();
    rsx! {
        div { style: "display:flex;flex-direction:column;gap:6px;font-size:12px;",
            for item in primary.iter() {
                div { key: "p-{item.id}", style: "display:flex;align-items:center;gap:8px;padding:7px 8px;border-radius:8px;background:#16354a;color:#b8e4f3;",
                    if let Some(icon) = item.icon { svg { view_box: "0 0 24 24", style: "width:16px;height:16px;fill:none;stroke:currentColor;stroke-width:1.5;", path { d: icon } } }
                    span { "{item.label}" }
                }
            }
            if !more.is_empty() {
                div { style: "padding:7px 8px;border:1px dashed #334155;border-radius:8px;color:#cbd5e1;font-weight:600;", "··· More ▾" }
                div { style: "padding-left:10px;display:flex;flex-direction:column;gap:2px;",
                    for group in navigation_rail::GROUPS {
                        if more.iter().any(|item| item.group == group) {
                            div { key: "g-{group}",
                                div { style: "margin:4px 0 2px;font-size:10px;text-transform:uppercase;letter-spacing:.1em;color:#64748b;", "{group}" }
                                for item in more.iter().filter(|item| item.group == group) {
                                    div { key: "m-{item.id}", style: "padding:3px 6px;color:#94a3b8;", "{item.label}" }
                                }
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
    fn saving_pages_turns_unplaced_pages_off_and_keeps_the_dashboard_first() {
        let available = [
            MainTab::State,
            MainTab::Map,
            MainTab::Data,
            MainTab::RawStreams,
            MainTab::Checklists,
        ];
        let previous = DashboardCustomization::default();
        let arrangement = vec![vec!["map".to_string()], vec!["raw-streams".to_string()]];
        let next = customization_from(&available, &previous, &arrangement);
        assert!(
            next.is_primary(MainTab::State)
                && next.is_primary(MainTab::Map)
                && !next.is_primary(MainTab::Data)
        );
        assert!(
            !next.is_hidden(MainTab::RawStreams),
            "an off-by-default page placed in More is on"
        );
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
