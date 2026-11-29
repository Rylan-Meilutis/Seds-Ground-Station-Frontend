//! Settings → General: when the lock-screen live status runs (phone apps).
use super::native::{self, Availability};
use super::{LIVE_ACTIVITY_MODE, Mode, set_mode};
use crate::telemetry_dashboard::layout::ThemeConfig;
use dioxus::prelude::*;

fn availability_text(availability: Availability) -> &'static str {
    match availability {
        Availability::Enabled => "",
        Availability::Disabled if cfg!(target_os = "ios") => {
            "Live Activities are off for this app. Turn them on in iOS Settings to see the status on the lock screen."
        }
        Availability::Disabled => {
            "Notifications are off for this app. Allow them in Android Settings to see the status on the lock screen."
        }
        Availability::Unsupported if cfg!(target_os = "ios") => {
            "Needs iOS 16.2 or later and a build that includes the Live Activity."
        }
        Availability::Unsupported => "",
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn LiveActivitySettingsCard(theme: ThemeConfig) -> Element {
    let selected = *LIVE_ACTIVITY_MODE.read();
    let note = availability_text(native::availability());
    let card = format!(
        "padding:16px; border-radius:14px; border:1px solid {}; background:{}; display:flex; flex-direction:column; gap:8px;",
        theme.border, theme.panel_background
    );
    let chip = |on: bool| {
        format!(
            "padding:6px 10px; border-radius:8px; border:1px solid {}; background:{}; color:{}; cursor:pointer;",
            if on {
                &theme.info_accent
            } else {
                &theme.button_border
            },
            if on {
                &theme.info_background
            } else {
                &theme.button_background
            },
            if on {
                &theme.info_text
            } else {
                &theme.button_text
            },
        )
    };
    rsx! {
        div { style: "{card}", "data-settings-card": "live-activity",
            div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "Lock screen status" }
            div { style: "font-size:13px; color:{theme.text_soft};",
                "Flight state, T-clock, abort and the station's key readings on the lock screen, updated by this app while it runs."
            }
            div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                for mode in Mode::ALL {
                    button {
                        r#type: "button",
                        aria_pressed: selected == mode,
                        style: chip(selected == mode),
                        onclick: move |_| set_mode(mode),
                        "{mode.label()}"
                    }
                }
            }
            if !note.is_empty() && selected != Mode::Off {
                div { role: "status", style: "font-size:13px; color:{theme.warning_text};", "{note}" }
            }
        }
    }
}
