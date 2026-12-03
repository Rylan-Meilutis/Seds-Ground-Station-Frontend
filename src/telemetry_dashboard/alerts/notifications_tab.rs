use super::{PersistentNotification, format_timestamp_ms_clock, prelude::*};

#[component]
pub fn NotificationsTab(
    history: Signal<Vec<PersistentNotification>>,
    theme: ThemeConfig,
    on_clear: EventHandler<()>,
    #[props(default)] sequence_results: Vec<super::sequence_progress_model::ResultNotice>,
    #[props(default)] on_sequence_result: Option<
        EventHandler<super::sequence_progress_model::RunKey>,
    >,
) -> Element {
    // Newest at the top so a fresh notification is visible without scrolling.
    let mut entries = history.read().clone();
    entries.sort_by_key(|n| std::cmp::Reverse(n.timestamp_ms));
    let has_history = !entries.is_empty();
    let font_stack = "var(--gs-font)";
    let clear_button_style = format!(
        "padding:0.25rem 0.65rem; border-radius:999px; border:1px solid {}; background:{}; color:{}; font-size:0.75rem; font-family:{}; cursor:{}; opacity:{};",
        theme.button_border,
        theme.button_background,
        theme.button_text,
        font_stack,
        if has_history { "pointer" } else { "default" },
        if has_history { "1" } else { "0.45" },
    );

    rsx! {
        div { class:"gs26-message-history", style: "padding:4px 0 2px 0; color:{theme.text_primary}; height:100%; box-sizing:border-box; font-family:{font_stack};",
            div { style: "display:flex; align-items:center; gap:10px; margin:0 0 8px 0;",
                h2 { style: "margin:0; color:{theme.text_primary}; flex:1;", "{translate_text(\"Notifications History\")}" }
                button {
                    disabled: !has_history,
                    style: "{clear_button_style}",
                    onclick: move |_| {
                        on_clear.call(());
                    },
                    "{translate_text(\"Clear\")}"
                }
            }

            div { style: "display:flex; flex-direction:column; gap:6px;",
                for n in entries.iter() {
                    div {
                        class: "gs26-alert-card", "data-severity": "info",
                        style: "border:1px solid {theme.notification_border}; background:{theme.notification_background}; color:{theme.notification_text}; padding:8px 10px 10px 10px; border-radius:var(--gs-radius-lg,14px); font-family:{font_stack};",
                        div { style: "font-size:12px; opacity:0.85; line-height:1.25;", "{format_timestamp_ms_clock(n.timestamp_ms)}" }
                        div { style: "font-size:14px; line-height:1.3; padding-bottom:1px;",
                            if super::igt::is_simulated_message(&n.message) { span { class: "gs26-simulated-badge", "data-simulated": "true", style: "display:inline-block; margin-right:6px; padding:0 6px; border-radius:6px; background:#b91c1c; color:#fff; font-size:0.75em; font-weight:800; letter-spacing:0.04em;", "SIMULATED" } }
                            "{translate_text(&n.message)}"
                        }
                        if let Some(result) = sequence_results.iter().find(|result| result.notification_id == n.id && result.timestamp_ms == n.timestamp_ms) {
                            if let Some(open) = on_sequence_result {
                                button {
                                    r#type: "button",
                                    style: "margin-top:6px; border:1px solid currentColor; border-radius:7px; padding:5px 9px; background:transparent; color:inherit; cursor:pointer;",
                                    onclick: { let key=result.key.clone(); move |_| open.call(key.clone()) },
                                    "View sequence results"
                                }
                            }
                        }
                    }
                }
                if entries.is_empty() {
                    div { style: "color:{theme.text_muted};", "{translate_text(\"No notifications yet.\")}" }
                }
            }
        }
    }
}
