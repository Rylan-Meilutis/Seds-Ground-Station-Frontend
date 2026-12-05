//! The shared searched area: its runtime (the station's merged layer on the
//! map, this device's location access), the per-device setting in Settings >
//! Map, the app-wide "sharing" indicator and the legend in the recovery
//! search panel. `searched_area` is the pure part; the opt-in it triggers and
//! the upload queue are `recovery_search_view`'s.
use super::layout::ThemeConfig;
use super::recovery_search_native as native;
use super::searched_area::*;
use dioxus::prelude::*;

/// "Share my searched area during recovery", saved on this device.
pub(crate) static SETTING: GlobalSignal<ShareSetting> =
    Signal::global(|| ShareSetting::parse(super::persist::get_string(SETTING_KEY).as_deref()));
/// This device's location access, re-read every few seconds.
pub(crate) static ACCESS: GlobalSignal<LocationAccess> = Signal::global(|| LocationAccess::Unknown);
/// The station's merged layer.
pub(crate) static AREA: GlobalSignal<Option<SearchedArea>> = Signal::global(|| None);
/// The current minute, so "N min ago" texts move on.
static MINUTE: GlobalSignal<i64> = Signal::global(|| 0);

fn now_ms() -> i64 {
    super::current_wallclock_ms()
}

pub(crate) fn save_setting(setting: ShareSetting) {
    super::persist::set_string(SETTING_KEY, &setting.to_json());
    *SETTING.write() = setting;
}

/// The OS permission on iOS/Android, the browser's on the web; a desktop
/// build uses the dashboard's own location source.
async fn read_access() -> LocationAccess {
    if native::SUPPORTED {
        return LocationAccess::from_native(native::permission());
    }
    #[cfg(target_arch = "wasm32")]
    {
        let mut script = document::eval(
            r#"
            (async () => {
                if (!('geolocation' in navigator)) return 'unsupported';
                if (!navigator.permissions || !navigator.permissions.query) return 'prompt';
                try { return (await navigator.permissions.query({name: 'geolocation'})).state; }
                catch (e) { return 'prompt'; }
            })().then(state => dioxus.send(state));
            "#,
        );
        script
            .recv::<String>()
            .await
            .map_or(LocationAccess::Unknown, |s| LocationAccess::from_web(&s))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        LocationAccess::Granted
    }
}

/// Asks for location once, from the user's own tap on the setting ("while
/// using" only; never "Always").
fn ask_for_location() {
    native::request_permission_if_needed();
    #[cfg(target_arch = "wasm32")]
    document::eval(
        "if ('geolocation' in navigator) navigator.geolocation.getCurrentPosition(() => {}, () => {}, {maximumAge: 60000, timeout: 30000});",
    );
}

/// Mounted once (inside `RecoverySearchRuntime`): follows the station's
/// searched area (pushed over `/ws`; polled from an older station) and draws
/// it as the map's `searched_area` overlay, and re-reads location access.
#[component]
pub(in crate::telemetry_dashboard) fn SearchedAreaRuntime() -> Element {
    use_future(move || async move {
        let (mut last_js, mut last_js_ms) = (String::new(), 0i64);
        loop {
            let now = now_ms();
            let access = read_access().await;
            if *ACCESS.peek() != access {
                *ACCESS.write() = access;
            }
            if *MINUTE.peek() != now / 60_000 {
                *MINUTE.write() = now / 60_000;
            }
            match super::http_get_json::<SearchedArea>(PATH).await {
                Ok(doc) if doc.format == "gs26.searched_area" => {
                    if AREA.peek().as_ref() != Some(&doc) {
                        *AREA.write() = Some(doc);
                    }
                }
                Ok(_) => {}
                Err(e) if e.contains("404") => *AREA.write() = None,
                Err(_) => {}
            }
            let overlays: Vec<serde_json::Value> = AREA
                .peek()
                .as_ref()
                .and_then(|a| map_overlay(a, now))
                .into_iter()
                .collect();
            let js = overlays_js(&overlays);
            // Re-sent on change and every 30 s (labels age; the map may load later).
            if js != last_js || now - last_js_ms >= 30_000 {
                super::js_eval(&js);
                last_js = js;
                last_js_ms = now;
            }
            let running = AREA.peek().as_ref().is_some_and(|a| a.session_id.is_some());
            super::status_push::wait(PATH, if running { 5_000 } else { 20_000 }).await;
        }
    });
    use_drop(|| super::js_eval(&overlays_js(&[])));
    rsx! {}
}

/// Shown on every page while this device sends its location.
#[component]
pub(in crate::telemetry_dashboard) fn SharingIndicator() -> Element {
    rsx! {
        div { role: "status", "data-search-sharing-indicator": "true",
            "aria-label": "Sharing your location with the station for the recovery search",
            style: "position:fixed;top:calc(env(safe-area-inset-top, 0px) + 4px);left:50%;transform:translateX(-50%);z-index:2150;pointer-events:none;padding:3px 10px;border-radius:999px;background:#7f1d1d;color:#fecaca;font:700 12px/1.3 var(--gs-font, system-ui);box-shadow:0 1px 6px rgba(0,0,0,.4);white-space:nowrap;max-width:calc(100vw - 32px);overflow:hidden;text-overflow:ellipsis;",
            "● Sharing searched area"
        }
    }
}

/// The station's layer as a legend: a colour per user, "searched by X, N min
/// ago", the area and the sweep width; for an administrator a "Clear" per
/// user (`on_clear` with the user's id and name; the panel confirms).
#[component]
pub(in crate::telemetry_dashboard) fn SearchedAreaLegend(
    theme: ThemeConfig,
    #[props(default)] can_clear_all: bool,
    #[props(default)] on_clear: EventHandler<(String, String)>,
) -> Element {
    let _minute = MINUTE.read();
    let Some(area) = AREA.read().clone().filter(|a| a.session_id.is_some()) else {
        return rsx! {};
    };
    let now = now_ms();
    rsx! {
        div { "data-searched-area-legend": "{area.users.len()}", style: "display:grid;gap:3px;min-width:0;",
            span { style: "font-weight:700;", "Searched area" }
            if area.users.is_empty() {
                span { style: "color:{theme.text_muted};", "Nobody has searched yet." }
            }
            ul { style: "margin:0;padding:0;list-style:none;display:grid;gap:2px;",
                for user in area.users.iter().cloned() {
                    li { key: "{user.id}", "data-searched-by": "{user.username}",
                        title: "{tooltip(&user.label, now, user.last_ms)}",
                        style: "display:flex;gap:6px;align-items:center;flex-wrap:wrap;min-width:0;",
                        span { style: "width:12px;height:12px;border-radius:3px;background:{user.color};opacity:.8;display:inline-block;flex:none;" }
                        span { "{tooltip(&user.label, now, user.last_ms)}" }
                        span { style: "color:{theme.text_muted};",
                            "{area_text(user.area_m2)} · sweep {sweep_text(&user.swath_width_m)}"
                        }
                        if can_clear_all && user.points > 0 {
                            button { r#type: "button", "data-search-clear-user": "{user.username}",
                                "aria-label": "Clear {user.username}'s searched area",
                                style: "padding:1px 8px;border-radius:999px;border:1px solid {theme.error_border};background:none;color:{theme.error_text};cursor:pointer;font-size:0.75rem;",
                                onclick: {
                                    let (id, name) = (user.id.clone(), user.username.clone());
                                    move |_| on_clear.call((id.clone(), name.clone()))
                                },
                                "Clear"
                            }
                        }
                    }
                }
            }
        }
    }
}

fn sweep_text(widths: &[f64]) -> String {
    let list: Vec<String> = widths.iter().map(|w| format!("{w:.0} m")).collect();
    if list.is_empty() {
        "—".into()
    } else {
        list.join(", ")
    }
}

/// Settings > Map: "Share my searched area during recovery" and the sweep
/// width, saved on this device.
#[component]
pub(in crate::telemetry_dashboard) fn ShareSearchedAreaSetting(theme: ThemeConfig) -> Element {
    use crate::telemetry_dashboard::settings::form_controls::{
        SelectOption, SettingSelect, choice_chip_style,
    };
    let setting = *SETTING.read();
    let access = *ACCESS.read();
    let sharing = super::recovery_search_view::DEVICE.read().sharing;
    let reason = unavailable_reason(access);
    let options: Vec<SelectOption> = SWEEP_PRESETS_M
        .iter()
        .map(|m| SelectOption::new(m.to_string(), format!("{m} m")))
        .collect();
    rsx! {
        div { "data-share-searched-area": if setting.on { "on" } else { "off" },
            "data-location-access": "{access:?}",
            style: "display:flex; flex-direction:column; gap:8px; margin-top:10px;",
            div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;",
                span { "Share my searched area during recovery" }
                crate::telemetry_dashboard::settings::info_modal::InfoButton {
                    title: "Share my searched area during recovery".to_string(),
                    body: "Off by default, saved on this device.\n\nWhen on, and only while the station's recovery search is running, this device sends its location track to the station. The station widens it by your sweep width (how far to each side you can spot the rocket) and shows it to everyone as the searched area, in your colour, so nobody searches the same ground twice.\n\nNothing is sent during normal operations. Sharing stops when the search ends, when you press Stop sharing, or when you turn this off. Out of signal, positions wait on this device and are sent when you are back in range.\n\nThe searched area is for display only; it never triggers anything on the station.".to_string(),
                }
            }
            div { style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap;",
                button { r#type: "button", "data-share-searched-area-off": "", aria_pressed: !setting.on,
                    style: choice_chip_style(&theme, !setting.on),
                    onclick: move |_| {
                        let mut next = *SETTING.peek();
                        next.on = false;
                        save_setting(next);
                        super::recovery_search_view::setting_turned_off();
                    },
                    "Off"
                }
                button { r#type: "button", "data-share-searched-area-on": "", aria_pressed: setting.on,
                    disabled: reason.is_some() && !setting.on,
                    style: choice_chip_style(&theme, setting.on),
                    onclick: move |_| {
                        let mut next = *SETTING.peek();
                        next.on = true;
                        save_setting(next);
                        ask_for_location();
                        super::recovery_search_view::setting_turned_on();
                    },
                    "On"
                }
                if sharing {
                    span { role: "status", style: "padding:2px 8px;border-radius:999px;background:#7f1d1d;color:#fecaca;font-weight:800;font-size:12px;",
                        "● Sharing now"
                    }
                }
            }
            if let Some(reason) = reason {
                p { class: "gs26-setting-hint", "data-share-searched-area-unavailable": "", style: "color:{theme.warning_text};", "{reason}" }
            } else if setting.on && access == LocationAccess::Prompt {
                p { class: "gs26-setting-hint",
                    "Allow location when asked; nothing is shared until you do. "
                    button { r#type: "button", style: "{choice_chip_style(&theme, false)}", onclick: move |_| ask_for_location(), "Ask for location" }
                }
            }
            SettingSelect { label: "Sweep width".to_string(), test_id: "recovery-sweep".to_string(),
                aria_label: "Sweep width (how far to each side you can see)".to_string(),
                value: setting.sweep_m.to_string(), options,
                onchange: move |raw: String| {
                    if let Ok(m) = raw.parse::<u32>() && SWEEP_PRESETS_M.contains(&m) {
                        let mut next = *SETTING.peek();
                        next.sweep_m = m;
                        save_setting(next);
                        super::recovery_search_view::sweep_changed();
                    }
                },
            }
            p { class: "gs26-setting-hint", "How far to each side of your path you can spot the rocket. Applies to the next search you share in (or now, when sharing)." }
        }
    }
}
