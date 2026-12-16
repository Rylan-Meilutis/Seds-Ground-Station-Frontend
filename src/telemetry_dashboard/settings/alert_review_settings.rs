//! Settings → Client → Telemetry → alerts: "Keep my own dismissals local".
//! Off (default): this device's Acknowledge and Dismiss on a station
//! condition apply on every connected device. On: they stay on this device.
//! Items about this device's own link to the station are always local.
use super::layout::ThemeConfig;
use crate::telemetry_dashboard::alerts::occurrence_reviews::KEEP_LOCAL_STORAGE_KEY;
use crate::telemetry_dashboard::persist;
use dioxus::prelude::*;

#[component]
pub(in crate::telemetry_dashboard) fn AlertReviewSettings(
    theme: ThemeConfig,
    chip_selected: String,
    chip_idle: String,
    on_label: String,
    off_label: String,
) -> Element {
    let mut keep_local = use_signal(|| persist::get_or(KEEP_LOCAL_STORAGE_KEY, "off") == "on");
    let mut set = move |value: bool| {
        keep_local.set(value);
        persist::set_string(KEEP_LOCAL_STORAGE_KEY, if value { "on" } else { "off" });
    };
    let value = keep_local();
    let title = "Keep my own dismissals local";
    let body = "Off: when you acknowledge or dismiss a station error or warning, every connected device shows it acknowledged or dismissed, with your name and the time. On: it stays on this device only. A new occurrence alerts again either way. This device's own connection notices are always local.";
    rsx! {
        div { class: "gs26-alert-review-setting", style: "margin-top:12px;",
            div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;",
                span { "{title}" }
                super::info_modal::InfoButton { title: title.to_string(), body: body.to_string() }
            }
            div { role: "group", "aria-label": title, style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap; margin-top:6px;",
                button {
                    aria_pressed: !value,
                    style: if !value { chip_selected.clone() } else { chip_idle.clone() },
                    onclick: move |_| set(false),
                    "{off_label}"
                }
                button {
                    aria_pressed: value,
                    style: if value { chip_selected.clone() } else { chip_idle.clone() },
                    onclick: move |_| set(true),
                    "{on_label}"
                }
            }
        }
    }
}
