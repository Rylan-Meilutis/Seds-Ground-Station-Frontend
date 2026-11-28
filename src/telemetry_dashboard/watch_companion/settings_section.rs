//! Settings → Watch: choose and order watch pages, the rows on each page,
//! up to two opt-in actions per page and the cycle items; set the cycle
//! interval, compass, power and direct-link options. Edits sync to the watch and,
//! when signed in, to the account.
use super::registry;
use super::settings::{
    AudioRoute, MAX_CYCLE_ITEMS, MAX_MAP_CAP_MB, MAX_PAGE_ACTIONS, MAX_PAGE_ITEMS,
    MAX_VOICE_VOLUME, MIN_MAP_CAP_MB, North, Power, PttMode, Units, VoiceChannel, WatchSettings,
};
use super::{WATCH_RECORD, WATCH_SYNC, bridge, edit_settings, sleep_ms};
use crate::telemetry_dashboard::layout::ThemeConfig;
use dioxus::prelude::*;

const INTERVALS_S: &[u32] = &[2, 3, 5, 8, 10, 15, 30, 60];
const STALE_S: &[u32] = &[10, 15, 30, 60, 120, 300, 600];

fn item_label(id: &str) -> &'static str {
    registry::item(id)
        .map(|i| i.label)
        .unwrap_or("Unknown item")
}

#[component]
pub(in crate::telemetry_dashboard) fn WatchSettingsSection(theme: ThemeConfig) -> Element {
    let mut link = use_signal(bridge::link_state);
    use_future(move || async move {
        loop {
            sleep_ms(2_000).await;
            let next = bridge::link_state();
            if *link.peek() != next {
                link.set(next);
            }
        }
    });
    // Refreshed with the link poll: the GS action list and token state.
    let mut catalog = use_signal(super::action_catalog);
    let mut direct_text = use_signal(super::direct_status_text);
    let mut map_text = use_signal(super::map_sync::status_text);
    use_future(move || async move {
        loop {
            sleep_ms(2_000).await;
            let next = super::action_catalog();
            if *catalog.peek() != next {
                catalog.set(next);
            }
            let next = super::direct_status_text();
            if *direct_text.peek() != next {
                direct_text.set(next);
            }
            let next = super::map_sync::status_text();
            if *map_text.peek() != next {
                map_text.set(next);
            }
        }
    });
    let settings: WatchSettings = WATCH_RECORD.read().settings.clone();
    let sync = *WATCH_SYNC.read();
    let link_text = link.read().summary();
    let catalog_now = catalog.read().clone();
    let offered: Vec<super::actions::CatalogAction> =
        catalog_now.as_ref().map(|c| c.actions.clone()).unwrap_or_default();
    let excluded_text = catalog_now
        .as_ref()
        .map(|c| c.excluded.iter().map(|e| e.cmd.as_str()).collect::<Vec<_>>().join(", "))
        .unwrap_or_default();
    let direct_line = direct_text.read().clone();
    let map_line = map_text.read().clone();

    let card = format!(
        "padding:16px; border-radius:14px; border:1px solid {}; background:{}; display:flex; flex-direction:column; gap:10px;",
        theme.border, theme.panel_background
    );
    let row = "display:flex; align-items:center; gap:8px; flex-wrap:wrap; min-height:36px;";
    let muted = format!("color:{}; font-size:0.9rem;", theme.text_secondary);
    let button = format!(
        "padding:6px 10px; border-radius:8px; border:1px solid {}; background:{}; color:{}; cursor:pointer; min-width:36px;",
        theme.button_border, theme.button_background, theme.button_text
    );
    let select = button.clone();
    let heading = format!("margin:0; font-size:1.05rem; color:{};", theme.text_primary);

    let unselected: Vec<&registry::ItemDef> = registry::ITEMS
        .iter()
        .filter(|i| !settings.cycle.items.iter().any(|s| s == i.id))
        .collect();
    let cycle_full = settings.cycle.items.len() >= MAX_CYCLE_ITEMS;

    rsx! {
        div { style: "display:flex; flex-direction:column; gap:14px;", "data-testid": "watch-settings",
            div { style: "{card}",
                h3 { style: "{heading}", "Watch companion" }
                p { style: "{muted} margin:0;",
                    "Read-only Apple Watch and Wear OS pages, an auto-cycle page and a recovery compass. "
                    "The watch shows whatever station this phone is connected to and is marked DEMO in the offline preview. "
                    "Settings changed here or on the watch stay in sync."
                }
                div { style: "{row}", strong { "Watch: " } span { "{link_text}" } }
                div { style: "{row}", strong { "Settings: " } span { "{sync.label()}" } }
            }

            div { style: "{card}",
                h3 { style: "{heading}", "Direct link" }
                p { style: "{muted} margin:0;",
                    "When this phone's app is suspended or out of reach, the watch reads the station itself over its own "
                    "network with a watch token issued for your account. The token can read the watch status and send only "
                    "the actions you put on watch pages; signing out on the phone revokes it."
                }
                label { style: "{row}",
                    input { r#type: "checkbox", checked: settings.direct_link,
                        onchange: move |_| edit_settings(|s| s.direct_link = !s.direct_link) }
                    "Let the watch reach the station directly"
                }
                div { style: "{row}",
                    span { style: "{muted} flex:1;", "{direct_line}" }
                    button { style: "{button}", "aria-label": "Revoke the watch token",
                        onclick: move |_| { spawn(super::revoke_direct_link()); },
                        "Revoke watch token" }
                }
            }

            div { style: "{card}",
                h3 { style: "{heading}", "Pages" }
                p { style: "{muted} margin:0;",
                    "Swipe order on the watch. Turn off pages you do not need. Open a page to choose its rows and actions."
                }
                for (index, page) in settings.pages.iter().enumerate() {
                    {
                        let id = page.id.clone();
                        let (id_toggle, id_up, id_down) = (id.clone(), id.clone(), id.clone());
                        let def = registry::page(&id);
                        let title = def.map(|d| d.title).unwrap_or("Unknown");
                        let kind = def.map(|d| d.kind);
                        let is_items = matches!(kind, Some(registry::PageKind::Items | registry::PageKind::Dashboard));
                        let is_dashboard = kind == Some(registry::PageKind::Dashboard);
                        let max_actions = kind.map_or(MAX_PAGE_ACTIONS, super::settings::max_page_actions);
                        let detail = if is_items {
                            page.items.iter().map(|i| item_label(i)).collect::<Vec<_>>().join(", ")
                        } else {
                            def.map(|d| d.kind.wire().to_string()).unwrap_or_default()
                        };
                        let action_note = if page.actions.is_empty() {
                            String::new()
                        } else {
                            format!(" · actions: {}", page.actions.join(", "))
                        };
                        let last = index + 1 == settings.pages.len();
                        let rows = page.items.clone();
                        let addable: Vec<&registry::ItemDef> = registry::ITEMS
                            .iter()
                            .filter(|i| !page.items.iter().any(|s| s == i.id))
                            .collect();
                        let rows_full = page.items.len() >= MAX_PAGE_ITEMS;
                        let chosen = page.actions.clone();
                        let actions_full = chosen.len() >= max_actions;
                        let unavailable: Vec<String> = chosen
                            .iter()
                            .filter(|c| super::actions::permitted(std::slice::from_ref(c), &offered, 1).is_empty())
                            .cloned()
                            .collect();
                        let page_offered = offered.clone();
                        let id_add = id.clone();
                        rsx! {
                            div { key: "{id}", style: "display:flex; flex-direction:column; gap:6px; border-top:1px solid {theme.border}; padding-top:6px;",
                                div { style: "{row}",
                                    label { style: "display:flex; align-items:center; gap:8px; flex:1; min-width:180px;",
                                        input { r#type: "checkbox", checked: page.enabled,
                                            onchange: move |_| edit_settings(|s| s.toggle_page(&id_toggle)) }
                                        span { strong { "{title}" } span { style: "{muted}", " · {detail}{action_note}" } }
                                    }
                                    button { style: "{button}", disabled: index == 0, "aria-label": "Move {title} earlier",
                                        onclick: move |_| edit_settings(|s| s.move_page(&id_up, true)), "↑" }
                                    button { style: "{button}", disabled: last, "aria-label": "Move {title} later",
                                        onclick: move |_| edit_settings(|s| s.move_page(&id_down, false)), "↓" }
                                }
                                details { style: "margin-left:28px;",
                                    summary { style: "{muted} cursor:pointer;", "Configure {title}" }
                                    div { style: "display:flex; flex-direction:column; gap:6px; padding:6px 0;",
                                        if is_dashboard {
                                            span { style: "{muted}", "No rows or actions chosen: the station's default highlights." }
                                        }
                                        if is_items {
                                            strong { "Rows (up to {MAX_PAGE_ITEMS})" }
                                            for (row_index, item) in rows.iter().enumerate() {
                                                {
                                                    let (pid_up, pid_down, pid_rm) = (id.clone(), id.clone(), id.clone());
                                                    let (it_up, it_down, it_rm) = (item.clone(), item.clone(), item.clone());
                                                    let label = item_label(item);
                                                    let first = row_index == 0;
                                                    let last_row = row_index + 1 == rows.len();
                                                    let only = rows.len() == 1;
                                                    rsx! {
                                                        div { key: "{id}-{item}", style: "{row}",
                                                            span { style: "flex:1; min-width:140px;", "{row_index + 1}. {label}" }
                                                            button { style: "{button}", disabled: first, "aria-label": "Move {label} up on {title}",
                                                                onclick: move |_| edit_settings(|s| s.move_page_item(&pid_up, &it_up, true)), "↑" }
                                                            button { style: "{button}", disabled: last_row, "aria-label": "Move {label} down on {title}",
                                                                onclick: move |_| edit_settings(|s| s.move_page_item(&pid_down, &it_down, false)), "↓" }
                                                            button { style: "{button}", disabled: only, "aria-label": "Remove {label} from {title}",
                                                                onclick: move |_| edit_settings(|s| s.toggle_page_item(&pid_rm, &it_rm)), "Remove" }
                                                        }
                                                    }
                                                }
                                            }
                                            div { style: "{row}",
                                                span { "Add row" }
                                                select { style: "{select}", disabled: rows_full, value: "",
                                                    onchange: move |e| { let item = e.value(); if !item.is_empty() { edit_settings(|s| s.toggle_page_item(&id_add, &item)) } },
                                                    option { value: "", if rows_full { "Limit of {MAX_PAGE_ITEMS} rows" } else { "Choose an item…" } }
                                                    for item in addable.iter() {
                                                        option { value: "{item.id}", "{item.group}: {item.label}" }
                                                    }
                                                }
                                            }
                                        }
                                        if max_actions == 0 {
                                            span { style: "{muted}", "Shows every watch action the station offers your account, grouped like the Actions tab." }
                                        } else {
                                        strong { "Actions (up to {max_actions})" }
                                        if page_offered.is_empty() {
                                            span { style: "{muted}", "This station offers no watch actions for your account (or the list has not loaded yet)." }
                                        }
                                        for action in page_offered.iter() {
                                            {
                                                let checked = chosen.iter().any(|c| c == &action.cmd);
                                                let (pid, cmd) = (id.clone(), action.cmd.clone());
                                                let state = if action.enabled {
                                                    String::new()
                                                } else {
                                                    format!(" · now disabled: {}", action.reason.clone().unwrap_or_default())
                                                };
                                                rsx! {
                                                    label { key: "{id}-a-{action.cmd}", style: "{row}",
                                                        input { r#type: "checkbox", checked: checked, disabled: !checked && actions_full,
                                                            onchange: move |_| edit_settings(|s| { s.toggle_page_action(&pid, &cmd); }) }
                                                        span { "{action.label} " span { style: "{muted}", "{action.cmd}{state}" } }
                                                    }
                                                }
                                            }
                                        }
                                        for cmd in unavailable.iter() {
                                            {
                                                let (pid, c) = (id.clone(), cmd.clone());
                                                rsx! {
                                                    div { key: "{id}-u-{cmd}", style: "{row}",
                                                        span { style: "{muted} flex:1;", "{cmd}: not offered on this station for your account (hidden on the watch)" }
                                                        button { style: "{button}", onclick: move |_| edit_settings(|s| { s.toggle_page_action(&pid, &c); }), "Remove" }
                                                    }
                                                }
                                            }
                                        }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            div { style: "{card}",
                h3 { style: "{heading}", "Watch actions" }
                p { style: "{muted} margin:0;",
                    "The watch's Actions page shows every action this station lets your account run on the watch, grouped like the Actions tab; "
                    "the dashboard highlights up to six and each other page may show up to two buttons, chosen above. "
                    "Every press needs a confirmation on the watch (the button opens Confirm and Cancel with the command to be sent), "
                    "goes to the station's normal command check with the watch token, and shows accepted, refused (with the reason) "
                    "or outcome unknown. A button the station has disabled shows the station's reason and cannot be pressed."
                }
                p { style: "{muted} margin:0;",
                    "Launch and pyro actions (Launch, igniter, parachute deploy) and bench interlocks are never offered on the watch."
                    if !excluded_text.is_empty() { " Not offered here: {excluded_text}." }
                }
            }

            div { style: "{card}",
                h3 { style: "{heading}", "Auto-cycle" }
                p { style: "{muted} margin:0;", "The cycle page shows one item at a time, in this order." }
                div { style: "{row}",
                    span { "Interval" }
                    select { style: "{select}", value: "{settings.cycle.interval_s}",
                        onchange: move |e| if let Ok(v) = e.value().parse::<u32>() { edit_settings(|s| s.cycle.interval_s = v) },
                        for v in INTERVALS_S.iter().copied() {
                            option { value: "{v}", selected: v == settings.cycle.interval_s, "{v} s" }
                        }
                    }
                    label { style: "display:flex; align-items:center; gap:6px;",
                        input { r#type: "checkbox", checked: settings.cycle.autostart,
                            onchange: move |_| edit_settings(|s| s.cycle.autostart = !s.cycle.autostart) }
                        "Start cycling when the page opens"
                    }
                }
                for (index, id) in settings.cycle.items.iter().enumerate() {
                    {
                        let (id_rm, id_up, id_down) = (id.clone(), id.clone(), id.clone());
                        let label = item_label(id);
                        let last = index + 1 == settings.cycle.items.len();
                        let only = settings.cycle.items.len() == 1;
                        rsx! {
                            div { key: "{id}", style: "{row}",
                                span { style: "flex:1; min-width:160px;", "{index + 1}. {label}" }
                                button { style: "{button}", disabled: index == 0, "aria-label": "Move {label} earlier",
                                    onclick: move |_| edit_settings(|s| s.move_cycle_item(&id_up, true)), "↑" }
                                button { style: "{button}", disabled: last, "aria-label": "Move {label} later",
                                    onclick: move |_| edit_settings(|s| s.move_cycle_item(&id_down, false)), "↓" }
                                button { style: "{button}", disabled: only, "aria-label": "Remove {label}",
                                    onclick: move |_| edit_settings(|s| s.toggle_cycle_item(&id_rm)), "Remove" }
                            }
                        }
                    }
                }
                if !unselected.is_empty() {
                    div { style: "{row}",
                        span { "Add" }
                        select { style: "{select}", disabled: cycle_full, value: "",
                            onchange: move |e| { let id = e.value(); if !id.is_empty() { edit_settings(|s| s.toggle_cycle_item(&id)) } },
                            option { value: "", if cycle_full { "Limit of {MAX_CYCLE_ITEMS} items" } else { "Choose an item…" } }
                            for item in unselected.iter() {
                                option { value: "{item.id}", "{item.group}: {item.label}" }
                            }
                        }
                    }
                }
            }

            div { style: "{card}",
                h3 { style: "{heading}", "Recovery compass" }
                p { style: "{muted} margin:0;",
                    "Bearing and distance from the watch to the rocket's latest GPS fix and to the stations. "
                    "Station targets use live station GPS, or the saved station position (labelled) when there is no fix."
                }
                div { style: "{row}",
                    span { "Bearings" }
                    select { style: "{select}",
                        onchange: move |e| { let north = if e.value() == "magnetic" { North::Magnetic } else { North::True }; edit_settings(|s| s.compass.north = north) },
                        option { value: "true", selected: settings.compass.north == North::True, "True north" }
                        option { value: "magnetic", selected: settings.compass.north == North::Magnetic, "Magnetic north" }
                    }
                    span { "Stale after" }
                    select { style: "{select}",
                        onchange: move |e| if let Ok(v) = e.value().parse::<u32>() { edit_settings(|s| s.compass.stale_after_s = v) },
                        for v in STALE_S.iter().copied() {
                            option { value: "{v}", selected: v == settings.compass.stale_after_s, "{v} s" }
                        }
                    }
                }
                div { style: "{row}",
                    for (id, label) in registry::TARGETS.iter().copied() {
                        label { key: "{id}", style: "display:flex; align-items:center; gap:6px;",
                            input { r#type: "checkbox", checked: settings.compass.targets.iter().any(|t| t == id),
                                onchange: move |_| edit_settings(|s| s.toggle_target(id)) }
                            "{label}"
                        }
                    }
                }
            }

            div { style: "{card}",
                h3 { style: "{heading}", "Map background" }
                p { style: "{muted} margin:0;",
                    "Shows the station's map tiles under the watch compass. The phone takes them from the station "
                    "(as the map tab does, so it works without internet) around the rocket's last fix, the ground "
                    "station and the RRLS, and sends the watch only the tiles it is missing."
                }
                label { style: "{row}",
                    input { r#type: "checkbox", checked: settings.map.enabled,
                        onchange: move |_| edit_settings(|s| s.map.enabled = !s.map.enabled) }
                    "Map background on the compass"
                }
                div { style: "{row}",
                    span { "Size cap" }
                    select { style: "{select}", disabled: !settings.map.enabled, "aria-label": "Map tile size cap",
                        onchange: move |e| if let Ok(v) = e.value().parse::<u32>() { edit_settings(|s| s.map.cap_mb = v) },
                        for v in MIN_MAP_CAP_MB..=MAX_MAP_CAP_MB {
                            option { value: "{v}", selected: v == settings.map.cap_mb, "{v} MB" }
                        }
                    }
                }
                if settings.map.enabled && !map_line.is_empty() {
                    div { style: "{row}", span { style: "{muted}", "{map_line}" } }
                }
            }

            div { style: "{card}", "data-testid": "watch-voice-settings",
                h3 { style: "{heading}", "Voice" }
                p { style: "{muted} margin:0;",
                    "Push-to-talk crew voice on the watch, in the same channel as the station's Crew voice page. "
                    "The watch connects to the station itself (so it keeps working while this phone sleeps) and "
                    "relays through the phone only when it cannot. Needs Direct link and an account with voice "
                    "permission. While the watch has voice, this phone's voice page pauses so the two never echo."
                }
                label { style: "{row}",
                    input { r#type: "checkbox", checked: settings.voice.enabled,
                        onchange: move |_| edit_settings(|s| s.voice.enabled = !s.voice.enabled) }
                    "Voice on the watch"
                }
                if settings.voice.enabled && !settings.direct_link {
                    div { style: "{row}", span { style: "{muted}", "Turn on Direct link above: watch voice uses the watch token." } }
                }
                if settings.voice.enabled && !settings.voice_wanted() && settings.direct_link {
                    div { style: "{row}", span { style: "{muted}", "Turn on the Voice page under Pages to use voice on the watch." } }
                }
                div { style: "{row}",
                    span { "Channel" }
                    select { style: "{select}", disabled: !settings.voice.enabled, "aria-label": "Default voice channel",
                        onchange: move |e| { let c = if e.value() == "crew_radio" { VoiceChannel::CrewRadio } else { VoiceChannel::Crew }; edit_settings(|s| s.voice.channel = c) },
                        option { value: "crew", selected: settings.voice.channel == VoiceChannel::Crew, "Crew voice" }
                        option { value: "crew_radio", selected: settings.voice.channel == VoiceChannel::CrewRadio, "Crew voice + recovery radio" }
                    }
                    span { "Push to talk" }
                    select { style: "{select}", disabled: !settings.voice.enabled, "aria-label": "Push-to-talk mode",
                        onchange: move |e| { let m = if e.value() == "toggle" { PttMode::Toggle } else { PttMode::Hold }; edit_settings(|s| s.voice.ptt = m) },
                        option { value: "hold", selected: settings.voice.ptt == PttMode::Hold, "Press and hold" }
                        option { value: "toggle", selected: settings.voice.ptt == PttMode::Toggle, "Tap to start, tap to stop" }
                    }
                }
                div { style: "{row}",
                    span { "Audio" }
                    select { style: "{select}", disabled: !settings.voice.enabled, "aria-label": "Watch audio route",
                        onchange: move |e| {
                            let r = match e.value().as_str() { "speaker" => AudioRoute::Speaker, "bluetooth" => AudioRoute::Bluetooth, _ => AudioRoute::Auto };
                            edit_settings(|s| s.voice.route = r)
                        },
                        option { value: "auto", selected: settings.voice.route == AudioRoute::Auto, "Headset when connected, else watch" }
                        option { value: "speaker", selected: settings.voice.route == AudioRoute::Speaker, "Watch speaker" }
                        option { value: "bluetooth", selected: settings.voice.route == AudioRoute::Bluetooth, "Bluetooth headset / AirPods" }
                    }
                    span { "Volume" }
                    select { style: "{select}", disabled: !settings.voice.enabled, "aria-label": "Watch voice volume",
                        onchange: move |e| if let Ok(v) = e.value().parse::<u32>() { edit_settings(|s| s.voice.volume = v) },
                        for v in (0..=MAX_VOICE_VOLUME).step_by(10) {
                            option { value: "{v}", selected: v == settings.voice.volume, "{v} %" }
                        }
                        if settings.voice.volume % 10 != 0 {
                            option { value: "{settings.voice.volume}", selected: true, "{settings.voice.volume} %" }
                        }
                    }
                }
                label { style: "{row}",
                    input { r#type: "checkbox", checked: settings.voice.haptics, disabled: !settings.voice.enabled,
                        onchange: move |_| edit_settings(|s| s.voice.haptics = !s.voice.haptics) }
                    "Tap when push-to-talk starts and stops"
                }
                label { style: "{row}",
                    input { r#type: "checkbox", checked: settings.voice.talker_haptics, disabled: !settings.voice.enabled,
                        onchange: move |_| edit_settings(|s| s.voice.talker_haptics = !s.voice.talker_haptics) }
                    "Tap when someone starts talking"
                }
                p { style: "{muted} margin:0;",
                    "The Digital Crown (Wear OS: rotating bezel or crown) changes the volume on the watch's voice page."
                }
            }

            div { style: "{card}",
                h3 { style: "{heading}", "Display and battery" }
                div { style: "{row}",
                    span { "Units" }
                    select { style: "{select}",
                        onchange: move |e| { let units = if e.value() == "imperial" { Units::Imperial } else { Units::Metric }; edit_settings(|s| s.units = units) },
                        option { value: "metric", selected: settings.units == Units::Metric, "Metric (m, km)" }
                        option { value: "imperial", selected: settings.units == Units::Imperial, "Imperial (ft, mi)" }
                    }
                    span { "Updates" }
                    select { style: "{select}",
                        onchange: move |e| {
                            let power = match e.value().as_str() { "saver" => Power::Saver, "recovery" => Power::Recovery, _ => Power::Balanced };
                            edit_settings(|s| s.power = power)
                        },
                        option { value: "saver", selected: settings.power == Power::Saver, "Battery saver (5 s)" }
                        option { value: "balanced", selected: settings.power == Power::Balanced, "Balanced (2 s)" }
                        option { value: "recovery", selected: settings.power == Power::Recovery, "Recovery (1 s)" }
                    }
                }
                p { style: "{muted} margin:0;",
                    "Rates apply while the watch app is open; in the background the watch gets the latest state every 10–60 s."
                }
            }
        }
    }
}

/// Settings → Maintenance diagnostics on the phone apps: the raw watch link
/// bits and why the Watch tab is shown or hidden. Shown even when the tab
/// is hidden, which is when it is needed.
#[component]
pub(in crate::telemetry_dashboard) fn WatchLinkDiagnostics(theme: ThemeConfig) -> Element {
    let mut line = use_signal(super::watch_link_diagnostics);
    use_future(move || async move {
        loop {
            sleep_ms(2_000).await;
            let next = super::watch_link_diagnostics();
            if *line.peek() != next {
                line.set(next);
            }
        }
    });
    if !super::COMPANION_PLATFORM {
        return rsx! {};
    }
    rsx! {
        div { style: "font-size:12px; color:{theme.text_soft}; font-family:var(--gs-font-mono); overflow-wrap:anywhere;",
            "data-testid": "watch-link-diagnostics",
            "Watch link: {line}"
        }
    }
}
