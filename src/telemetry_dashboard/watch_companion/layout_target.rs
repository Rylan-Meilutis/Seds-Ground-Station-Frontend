//! The watch as a target of the layout editor (Settings → Layout → Watch).
//!
//! It edits the watch layout in the watch settings document
//! (docs/watch-companion.md "Format and storage"):
//! * the dashboard's highlighted data (`pages[id=dashboard].items`, ≤ 8) and
//!   actions (`.actions`, ≤ 6); empty means the station's default;
//! * the Data tab's cards: the enabled items pages in `pages` order, and each
//!   card's rows (`items`, ≤ 8, never empty);
//! * the tabs: the enabled pages that are neither items pages nor the
//!   dashboard, in `pages` order.
//!
//! Saving goes through `edit_settings`, the same path as every other watch
//! setting, so it syncs to the account and to the watch.
use super::registry::{self, PageKind};
use super::settings::{MAX_DASHBOARD_ACTIONS, MAX_PAGE_ACTIONS, MAX_PAGE_ITEMS, WatchSettings};
use crate::telemetry_dashboard::layout_editor::{
    Arrangement, EditorItem, EditorSlot, LayoutModel, LayoutTarget,
};
use dioxus::prelude::*;

pub(crate) const WATCH_TARGET: &str = "watch";

const DASH_DATA: usize = 0;
const DASH_ACTIONS: usize = 1;
const CARDS: usize = 2;
const TABS: usize = 3;
/// Card rows slots start here, one per items page in registry order; the
/// cards' button slots follow them.
const FIRST_ROWS: usize = 4;

fn first_buttons() -> usize {
    FIRST_ROWS + items_pages().count()
}

fn items_pages() -> impl Iterator<Item = &'static registry::PageDef> {
    registry::PAGES
        .iter()
        .filter(|page| page.kind == PageKind::Items)
}

fn tab_pages() -> impl Iterator<Item = &'static registry::PageDef> {
    registry::PAGES
        .iter()
        .filter(|page| !matches!(page.kind, PageKind::Items | PageKind::Dashboard))
}

fn dash_item(id: &str) -> String {
    format!("dash/{id}")
}
fn action(cmd: &str) -> String {
    format!("action/{cmd}")
}
fn card(page: &str) -> String {
    format!("card/{page}")
}
fn tab(page: &str) -> String {
    format!("tab/{page}")
}
fn row(page: &str, item: &str) -> String {
    format!("row/{page}/{item}")
}
fn button(page: &str, cmd: &str) -> String {
    format!("button/{page}/{cmd}")
}
/// The part after the namespace (`row/flight/altitude` → `altitude`).
fn bare(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}

fn page_of<'a>(settings: &'a WatchSettings, id: &str) -> Option<&'a super::settings::PageSetting> {
    settings.pages.iter().find(|page| page.id == id)
}

fn item_label(id: &str) -> String {
    registry::item(id)
        .map(|item| item.label.to_string())
        .unwrap_or_else(|| id.to_string())
}

/// The editor model for `settings`; `offered` is the station's watch actions
/// as (command, label).
pub(crate) fn watch_model(settings: &WatchSettings, offered: &[(String, String)]) -> LayoutModel {
    let mut catalog = Vec::new();
    for def in registry::ITEMS {
        catalog.push(EditorItem {
            id: dash_item(def.id),
            label: def.label.into(),
            group: def.group.into(),
            kind: "dash-item".into(),
            ..Default::default()
        });
    }
    let dashboard = page_of(settings, "dashboard");
    let mut actions: Vec<(String, String)> = offered.to_vec();
    for cmd in dashboard
        .map(|page| page.actions.clone())
        .unwrap_or_default()
    {
        if !actions.iter().any(|(c, _)| *c == cmd) {
            actions.push((cmd.clone(), format!("{cmd} (not offered now)")));
        }
    }
    for (cmd, label) in &actions {
        let label = if label.is_empty() {
            cmd.clone()
        } else {
            label.clone()
        };
        catalog.push(EditorItem {
            id: action(cmd),
            label,
            group: "Actions".into(),
            kind: "action".into(),
            ..Default::default()
        });
    }
    for page in items_pages() {
        catalog.push(EditorItem {
            id: card(page.id),
            label: page.title.into(),
            group: "Data cards".into(),
            kind: "card".into(),
            ..Default::default()
        });
        for def in registry::ITEMS {
            catalog.push(EditorItem {
                id: row(page.id, def.id),
                label: def.label.into(),
                group: def.group.into(),
                kind: format!("row/{}", page.id),
                ..Default::default()
            });
        }
    }
    for page in items_pages() {
        let mut cmds = actions.clone();
        for cmd in page_of(settings, page.id)
            .map(|p| p.actions.clone())
            .unwrap_or_default()
        {
            if !cmds.iter().any(|(c, _)| *c == cmd) {
                cmds.push((cmd.clone(), format!("{cmd} (not offered now)")));
            }
        }
        for (cmd, label) in cmds {
            let label = if label.is_empty() { cmd.clone() } else { label };
            catalog.push(EditorItem {
                id: button(page.id, &cmd),
                label,
                group: "Actions".into(),
                kind: format!("button/{}", page.id),
                ..Default::default()
            });
        }
    }
    for page in tab_pages() {
        catalog.push(EditorItem {
            id: tab(page.id),
            label: page.title.into(),
            group: "Tabs".into(),
            kind: "tab".into(),
            ..Default::default()
        });
    }

    let mut slots = vec![
        EditorSlot {
            title: "Watch dashboard data".into(),
            hint: format!(
                "Highlighted readings · up to {MAX_PAGE_ITEMS} · empty: the station's choice"
            ),
            max: Some(MAX_PAGE_ITEMS),
            accepts: "dash-item".into(),
            ..Default::default()
        },
        EditorSlot {
            title: "Watch dashboard actions".into(),
            hint: format!(
                "Up to {MAX_DASHBOARD_ACTIONS} · each press asks to confirm · empty: the station's choice"
            ),
            max: Some(MAX_DASHBOARD_ACTIONS),
            accepts: "action".into(),
            ..Default::default()
        },
        EditorSlot {
            title: "Data cards".into(),
            hint: "Cards on the Data tab, in order".into(),
            accepts: "card".into(),
            ..Default::default()
        },
        EditorSlot {
            title: "Tabs".into(),
            hint: "Swipe order after the Dashboard and Data tabs".into(),
            accepts: "tab".into(),
            ..Default::default()
        },
    ];
    for page in items_pages() {
        slots.push(EditorSlot {
            title: format!("{} card rows", page.title),
            hint: format!(
                "Up to {MAX_PAGE_ITEMS} · shown while the {} card is on",
                page.title
            ),
            max: Some(MAX_PAGE_ITEMS),
            min: 1,
            accepts: format!("row/{}", page.id),
        });
    }
    for page in items_pages() {
        slots.push(EditorSlot {
            title: format!("{} card buttons", page.title),
            hint: format!(
                "Up to {MAX_PAGE_ACTIONS} action buttons on the {} card",
                page.title
            ),
            max: Some(MAX_PAGE_ACTIONS),
            accepts: format!("button/{}", page.id),
            ..Default::default()
        });
    }
    LayoutModel {
        id: WATCH_TARGET.into(),
        title: "Watch".into(),
        slots,
        catalog,
        initial: arrangement(settings),
        defaults: arrangement(&WatchSettings::default()),
    }
}

/// The arrangement `settings` stands for.
pub(crate) fn arrangement(settings: &WatchSettings) -> Arrangement {
    let dashboard = page_of(settings, "dashboard");
    let mut out: Arrangement = vec![
        dashboard
            .map(|page| page.items.iter().map(|id| dash_item(id)).collect())
            .unwrap_or_default(),
        dashboard
            .map(|page| page.actions.iter().map(|cmd| action(cmd)).collect())
            .unwrap_or_default(),
        Vec::new(),
        Vec::new(),
    ];
    for page in &settings.pages {
        let Some(def) = registry::page(&page.id) else {
            continue;
        };
        if !page.enabled {
            continue;
        }
        match def.kind {
            PageKind::Items => out[CARDS].push(card(&page.id)),
            PageKind::Dashboard => {}
            _ => out[TABS].push(tab(&page.id)),
        }
    }
    for def in items_pages() {
        let rows = page_of(settings, def.id)
            .map(|page| page.items.clone())
            .unwrap_or_else(|| def.items.iter().map(|id| id.to_string()).collect());
        out.push(rows.iter().map(|item| row(def.id, item)).collect());
    }
    for def in items_pages() {
        let cmds = page_of(settings, def.id)
            .map(|p| p.actions.clone())
            .unwrap_or_default();
        out.push(cmds.iter().map(|cmd| button(def.id, cmd)).collect());
    }
    out
}

/// `settings` with the editor's arrangement applied. Cards and tabs move
/// only within the positions their kind already holds in `pages`, so the
/// two orders never disturb each other; lists that did not change are left
/// as they were (an untouched dashboard keeps following the station).
pub(crate) fn apply(settings: &WatchSettings, arrangement: &Arrangement) -> WatchSettings {
    let mut next = settings.clone();
    let before = self::arrangement(settings);
    let list = |slot: usize| arrangement.get(slot).cloned().unwrap_or_default();
    if let Some(page) = next.pages.iter_mut().find(|page| page.id == "dashboard") {
        if list(DASH_DATA) != before[DASH_DATA] {
            page.items = list(DASH_DATA)
                .iter()
                .map(|id| bare(id).to_string())
                .collect();
        }
        if list(DASH_ACTIONS) != before[DASH_ACTIONS] {
            page.actions = list(DASH_ACTIONS)
                .iter()
                .map(|id| bare(id).to_string())
                .collect();
        }
    }
    for (index, def) in items_pages().enumerate() {
        let rows: Vec<String> = list(FIRST_ROWS + index)
            .iter()
            .map(|id| bare(id).to_string())
            .collect();
        if let Some(page) = next.pages.iter_mut().find(|page| page.id == def.id)
            && !rows.is_empty()
        {
            page.items = rows;
        }
        let slot = first_buttons() + index;
        if list(slot) != before[slot]
            && let Some(page) = next.pages.iter_mut().find(|page| page.id == def.id)
        {
            page.actions = list(slot).iter().map(|id| bare(id).to_string()).collect();
        }
    }
    let cards: Vec<String> = list(CARDS).iter().map(|id| bare(id).to_string()).collect();
    let tabs: Vec<String> = list(TABS).iter().map(|id| bare(id).to_string()).collect();
    arrange(&mut next, PageKind::Items, &cards);
    let tab_kind = |kind: PageKind| !matches!(kind, PageKind::Items | PageKind::Dashboard);
    arrange_where(&mut next, tab_kind, &tabs);
    next
}

fn arrange(settings: &mut WatchSettings, kind: PageKind, enabled: &[String]) {
    arrange_where(settings, |k| k == kind, enabled);
}

/// Placed pages are on, in `enabled` order; the others are off and keep
/// their slots (so an untouched layout with an opt-in page that is off, like
/// the auto-cycle page, round-trips unchanged). All within the positions
/// pages of this kind held.
fn arrange_where(
    settings: &mut WatchSettings,
    is_kind: impl Fn(PageKind) -> bool,
    enabled: &[String],
) {
    let of_kind = |id: &str| registry::page(id).is_some_and(|def| is_kind(def.kind));
    let positions: Vec<usize> = settings
        .pages
        .iter()
        .enumerate()
        .filter(|(_, page)| of_kind(&page.id))
        .map(|(i, _)| i)
        .collect();
    let current: Vec<_> = positions
        .iter()
        .map(|i| settings.pages[*i].clone())
        .collect();
    let mut placed = enabled
        .iter()
        .filter_map(|id| current.iter().find(|page| page.id == *id).cloned());
    let pages: Vec<_> = current
        .iter()
        .map(|page| {
            if enabled.contains(&page.id) {
                placed.next().map(|mut p| {
                    p.enabled = true;
                    p
                })
            } else {
                Some(super::settings::PageSetting {
                    enabled: false,
                    ..page.clone()
                })
            }
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or(current);
    for (slot, page) in positions.into_iter().zip(pages) {
        settings.pages[slot] = page;
    }
}

/// The target for the editor, saving through the watch settings path.
pub(crate) fn watch_target() -> LayoutTarget {
    let settings = super::current_settings();
    let offered: Vec<(String, String)> = super::action_catalog()
        .map(|catalog| {
            catalog
                .actions
                .iter()
                .map(|a| (a.cmd.clone(), a.label.clone()))
                .collect()
        })
        .unwrap_or_default();
    target_for(&settings, &offered)
}

fn target_for(settings: &WatchSettings, offered: &[(String, String)]) -> LayoutTarget {
    let model = watch_model(settings, offered);
    let labels = model.catalog.clone();
    LayoutTarget {
        model,
        preview: Callback::new(
            move |arrangement: Arrangement| rsx! { WatchPreview { items: labels.clone(), arrangement } },
        ),
        item_details: None,
        on_save: Callback::new(move |arrangement: Arrangement| {
            super::edit_settings(|settings| *settings = apply(settings, &arrangement));
        }),
    }
}

const PREVIEW_CSS: &str = r#"
.gs26-watch-preview{display:flex;flex-wrap:wrap;gap:12px;justify-content:center}
.gs26-watch-face{width:168px;height:204px;box-sizing:border-box;padding:12px 10px;border-radius:44px;border:6px solid #334155;background:#000;color:#e2e8f0;font-size:11px;overflow:hidden;display:flex;flex-direction:column;gap:4px;box-shadow:0 0 0 2px #0f172a}
.gs26-watch-face h3{margin:0 0 2px;font-size:12px;color:#38bdf8;text-align:center}
.gs26-watch-face .row{display:flex;justify-content:space-between;gap:4px;border-bottom:1px solid #1e293b;padding:1px 0}
.gs26-watch-face .row span:last-child{color:#64748b}
.gs26-watch-face .act{padding:3px 6px;border-radius:9px;background:#7f1d1d;color:#fee2e2;text-align:center;font-weight:600}
.gs26-watch-face .card{padding:4px 6px;border-radius:8px;background:#111827}
.gs26-watch-face .card b{display:block;color:#a5b4fc}
.gs26-watch-face .muted{color:#64748b;text-align:center}
"#;

#[component]
fn WatchPreview(items: Vec<EditorItem>, arrangement: Arrangement) -> Element {
    let label = |id: &String| {
        items
            .iter()
            .find(|item| &item.id == id)
            .map(|item| item.label.clone())
            .unwrap_or_else(|| bare(id).to_string())
    };
    let slot = |index: usize| arrangement.get(index).cloned().unwrap_or_default();
    let data = slot(DASH_DATA);
    let actions = slot(DASH_ACTIONS);
    let cards = slot(CARDS);
    let tabs = slot(TABS);
    let rows_for = |page: &str| -> Vec<String> {
        items_pages()
            .position(|def| def.id == page)
            .map(|index| {
                slot(FIRST_ROWS + index)
                    .iter()
                    .map(|id| item_label(bare(id)))
                    .collect()
            })
            .unwrap_or_default()
    };
    rsx! {
        style { {PREVIEW_CSS} }
        div { class: "gs26-watch-preview",
            div { class: "gs26-watch-face", "aria-label": "Watch dashboard preview",
                h3 { "Dashboard" }
                div { class: "row", b { "State · T-clock" } }
                if data.is_empty() { div { class: "muted", "Station's highlights" } }
                for id in data.iter().take(5) { div { key: "{id}", class: "row", span { "{label(id)}" } span { "—" } } }
                if data.len() > 5 { div { class: "muted", {format!("+{} more", data.len() - 5)} } }
                for id in actions.iter().take(2) { div { key: "{id}", class: "act", "{label(id)}" } }
                if actions.len() > 2 { div { class: "muted", {format!("+{} actions", actions.len() - 2)} } }
            }
            div { class: "gs26-watch-face", "aria-label": "Watch Data tab preview",
                h3 { "Data" }
                if cards.is_empty() { div { class: "muted", "No cards" } }
                for id in cards.iter().take(3) {
                    div { key: "{id}", class: "card",
                        b { "{label(id)}" }
                        {rows_for(bare(id)).into_iter().take(3).collect::<Vec<_>>().join(" · ")}
                    }
                }
                if cards.len() > 3 { div { class: "muted", {format!("+{} cards", cards.len() - 3)} } }
            }
            div { class: "gs26-watch-face", "aria-label": "Watch tabs preview",
                h3 { "Tabs" }
                div { class: "row", span { "1 · Dashboard" } }
                div { class: "row", span { "2 · Data" } }
                for (index, id) in tabs.iter().enumerate() { div { key: "{id}", class: "row", span { {format!("{} · {}", index + 3, label(id))} } } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With `GS_WATCH_EDITOR_PROOF=<dir>`, writes the editor on the watch
    /// target as static HTML (`guide.html` on first use, `editor.html`
    /// after) for screenshots; the web build has no watch to open it on.
    #[test]
    fn watch_editor_renders_for_screenshots() {
        fn proof() -> Element {
            let offered = vec![
                ("Abort".to_string(), "Abort".to_string()),
                ("Dump".to_string(), "Dump".to_string()),
                ("VentOpen".to_string(), "Vent open".to_string()),
            ];
            let mut settings = WatchSettings::default();
            if let Some(page) = settings.pages.iter_mut().find(|p| p.id == "dashboard") {
                page.items = vec!["altitude".into(), "tank_pressure".into(), "velocity".into()];
                page.actions = vec!["Abort".into()];
            }
            let target = target_for(&settings, &offered);
            rsx! {
                style { {include_str!("../controls.css")} }
                style { "body{{margin:0;background:#030712;color:#edf3ff;font-family:system-ui,sans-serif}}" }
                crate::telemetry_dashboard::layout_editor::LayoutEditor {
                    targets: vec![target],
                    start: WATCH_TARGET.to_string(),
                    theme: crate::telemetry_dashboard::layout::ThemeConfig::default(),
                    on_close: |_| {},
                }
            }
        }
        let render = || {
            let mut dom = VirtualDom::new(proof);
            dom.rebuild_in_place();
            dioxus::ssr::render(&dom)
        };
        let guide = render();
        assert!(
            guide.contains("Watch dashboard data")
                && guide.contains("Flight card rows")
                && guide.contains("Drag to arrange"),
            "{guide}"
        );
        assert!(guide.contains("aria-label=\"Watch dashboard preview\""));
        crate::telemetry_dashboard::persist::set_string("layout-editor-guide-done", "done");
        let editor = render();
        assert!(!editor.contains("Drag to arrange"));
        if let Some(dir) = std::env::var_os("GS_WATCH_EDITOR_PROOF") {
            let dir = std::path::PathBuf::from(dir);
            for (name, body) in [("guide.html", &guide), ("editor.html", &editor)] {
                std::fs::write(dir.join(name), format!("<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><body>{body}</body>")).unwrap();
            }
        }
    }
    use crate::telemetry_dashboard::layout_editor::{add_item, move_item, remove_item};

    fn offered() -> Vec<(String, String)> {
        vec![
            ("Abort".into(), "Abort".into()),
            ("Dump".into(), "Dump".into()),
        ]
    }

    #[test]
    fn the_default_layout_round_trips_unchanged() {
        let settings = WatchSettings::default();
        let model = watch_model(&settings, &offered());
        assert_eq!(apply(&settings, &model.initial), settings);
        assert!(
            model.initial[DASH_DATA].is_empty(),
            "the default dashboard follows the station"
        );
        assert!(model.initial[CARDS].contains(&"card/flight".to_string()));
        assert!(model.initial[TABS].contains(&"tab/compass".to_string()));
    }

    #[test]
    fn edits_land_in_the_watch_settings_document() {
        let settings = WatchSettings::default();
        let model = watch_model(&settings, &offered());
        let mut a = model.initial.clone();
        assert!(add_item(&model, &mut a, "dash/altitude", DASH_DATA).is_some());
        assert!(add_item(&model, &mut a, "action/Abort", DASH_ACTIONS).is_some());
        assert!(
            add_item(&model, &mut a, "action/Abort", DASH_DATA).is_none(),
            "an action is not a reading"
        );
        assert!(remove_item(&model, &mut a, "card/health"));
        assert!(remove_item(&model, &mut a, "tab/compass"));
        assert!(
            !model.initial[TABS].contains(&"tab/cycle".to_string()),
            "the auto-cycle page is opt-in"
        );
        let trajectory = a[CARDS]
            .iter()
            .position(|id| id == "card/trajectory")
            .unwrap();
        assert!(move_item(&model, &mut a, "card/trajectory", CARDS, 0));
        assert!(trajectory > 0);
        assert!(move_item(&model, &mut a, "tab/voice", TABS, 0));
        let next = apply(&settings, &a).sanitize();
        let dashboard = next.page_setting("dashboard").unwrap();
        assert_eq!(dashboard.items, ["altitude"]);
        assert_eq!(dashboard.actions, ["Abort"]);
        assert!(!next.page_setting("health").unwrap().enabled);
        assert!(!next.page_setting("compass").unwrap().enabled);
        assert!(!next.page_setting("cycle").unwrap().enabled);
        let order: Vec<&str> = next.pages.iter().map(|p| p.id.as_str()).collect();
        let pos = |id: &str| order.iter().position(|p| *p == id).unwrap();
        assert!(pos("trajectory") < pos("flight"), "cards reordered");
        assert!(pos("voice") < pos("actions"), "tabs reordered");
        // Cards stay in card positions and tabs in tab positions.
        let kinds: Vec<bool> = next
            .pages
            .iter()
            .map(|p| registry::page(&p.id).unwrap().kind == PageKind::Items)
            .collect();
        let before: Vec<bool> = settings
            .pages
            .iter()
            .map(|p| registry::page(&p.id).unwrap().kind == PageKind::Items)
            .collect();
        assert_eq!(kinds, before);
        assert_eq!(arrangement(&next), a);
    }

    #[test]
    fn card_rows_are_per_card_and_never_empty() {
        let settings = WatchSettings::default();
        let model = watch_model(&settings, &offered());
        let flight = FIRST_ROWS + items_pages().position(|p| p.id == "flight").unwrap();
        let mut a = model.initial.clone();
        assert!(add_item(&model, &mut a, "row/flight/gps_sats", flight).is_some());
        assert!(
            add_item(&model, &mut a, "row/trajectory/tank_pressure", flight).is_none(),
            "another card's row"
        );
        for id in a[flight].clone() {
            remove_item(&model, &mut a, &id);
        }
        assert_eq!(
            crate::telemetry_dashboard::layout_editor::missing(&model, &a).as_deref(),
            Some("Flight card rows needs at least 1")
        );
        // Even if saved, an emptied card keeps its rows.
        let next = apply(&settings, &a);
        assert_eq!(
            next.page_setting("flight").unwrap().items,
            settings.page_setting("flight").unwrap().items
        );
    }
}
