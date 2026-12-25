//! Settings > Client > Tools: which tools the header's Tools menu shows, and
//! in what order. The rows come from the tools list (page_layout/tools_menu.rs);
//! nothing here names a tool. Kept on this device; Reset to defaults forgets
//! the choice, so each tool takes its default for this kind of device again.
//! What does not apply is left out rather than shown disabled: an always-on
//! tool says "Always on" instead of a switch, a row has no up button at the
//! top or down button at the bottom, and Reset shows only when something
//! differs from the defaults.
use crate::telemetry_dashboard::layout::ThemeConfig;
use crate::telemetry_dashboard::list_keys;
use crate::telemetry_dashboard::tools_menu::{self, CHOICES, COMPASS, DEVICE_CLASS};
use dioxus::prelude::*;

const STYLE: &str = r#"
.gs26-tools-list{display:flex;flex-direction:column;margin:0;padding:0;list-style:none}
.gs26-tools-row{display:flex;align-items:center;gap:var(--gs-space-2);min-width:0;padding:var(--gs-space-1) 0}
.gs26-tools-row+.gs26-tools-row{border-top:1px solid var(--gs-control-border,var(--gs-line))}
.gs26-tools-switch{flex:1 1 auto;display:flex;align-items:center;gap:10px;min-width:0;min-height:44px;cursor:pointer}
.gs26-tools-always{cursor:default}
.gs26-tools-always::before{content:"";width:20px;flex:none}
.gs26-tools-switch input{width:20px;height:20px;flex:none;margin:0}
.gs26-tools-switch svg{width:20px;height:20px;flex:none;fill:none;stroke:currentColor;stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round;opacity:.85}
.gs26-tools-text{display:flex;flex-direction:column;min-width:0;overflow-wrap:break-word}
.gs26-tools-uses{font:400 var(--gs-text-xs)/1.35 var(--gs-font);color:var(--gs-text-muted)}
.gs26-tools-move{display:flex;flex:none;gap:var(--gs-space-1)}
.gs26-tools-move .gs-btn{width:44px;padding:0}
.gs26-tools-move .gs-btn[data-tool-move-none]{visibility:hidden}
"#;

/// Puts focus back on the moved row's button, or its other one at an end.
fn refocus(id: &str, direction: &str) {
    let other = if direction == "up" { "down" } else { "up" };
    document::eval(&format!(
        "requestAnimationFrame(()=>{{const pick=d=>document.querySelector('[data-tool-move=\"{id}:'+d+'\"]');const b=pick('{direction}');(b&&!b.disabled?b:pick('{other}'))?.focus();}});"
    ));
}

#[component]
pub(in crate::telemetry_dashboard) fn ToolsSettings(
    theme: ThemeConfig,
    card_style: String,
) -> Element {
    let choices = CHOICES.read().clone();
    let class = *DEVICE_CLASS.read();
    let compass = *COMPASS.read();
    let rows = tools_menu::ordered(&choices, compass);
    let last = rows.len().saturating_sub(1);
    let changed = !tools_menu::at_defaults(&choices, class, compass);
    rsx! {
        style { {STYLE} }
        div { class: "gs26-tools-settings", "data-tools-settings": "", style: "{card_style}",
            div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "Tools menu" }
            p { class: "gs-lead", "Turn tools on or off and set their order in the menu." }
            ul { class: "gs26-tools-list",
                for (tool_key, (index, info)) in list_keys::keyed(rows.into_iter().enumerate(), |(_, info)| info.id.to_string()) {
                    li { key: "{tool_key}", class: "gs26-tools-row", "data-tool": info.id,
                        if let Some(reason) = info.always_on {
                            div { class: "gs26-tools-switch gs26-tools-always", "data-tool-always": "",
                                svg { view_box: "0 0 24 24", "aria-hidden": "true", path { d: info.icon } }
                                span { class: "gs26-tools-text",
                                    span { "{info.label}" }
                                    span { class: "gs26-tools-uses", "{reason}" }
                                }
                            }
                        } else {
                            label { class: "gs26-tools-switch",
                                input { r#type: "checkbox",
                                    checked: tools_menu::is_on(info, &choices, class),
                                    onchange: {
                                        let id = info.id;
                                        move |event: FormEvent| tools_menu::update(|choices| tools_menu::switched(choices, id, event.checked()))
                                    },
                                }
                                svg { view_box: "0 0 24 24", "aria-hidden": "true", path { d: info.icon } }
                                span { class: "gs26-tools-text",
                                    span { "{info.label}" }
                                    if let Some(uses) = tools_menu::uses_line(info.uses) {
                                        span { class: "gs26-tools-uses", "{uses}" }
                                    }
                                }
                            }
                        }
                        div { class: "gs26-tools-move",
                            button { r#type: "button", class: "gs-btn gs-btn--ghost",
                                "data-tool-move": "{info.id}:up",
                                "aria-label": "Move {info.label} up",
                                title: "Move up",
                                // Kept in place but unseen at the top, so the columns line up.
                                disabled: index == 0,
                                "data-tool-move-none": (index == 0).then_some(""),
                                onclick: {
                                    let id = info.id;
                                    move |_| {
                                        tools_menu::update(|choices| tools_menu::moved(choices, id, -1, compass));
                                        refocus(id, "up");
                                    }
                                },
                                "↑"
                            }
                            button { r#type: "button", class: "gs-btn gs-btn--ghost",
                                "data-tool-move": "{info.id}:down",
                                "aria-label": "Move {info.label} down",
                                title: "Move down",
                                disabled: index == last,
                                "data-tool-move-none": (index == last).then_some(""),
                                onclick: {
                                    let id = info.id;
                                    move |_| {
                                        tools_menu::update(|choices| tools_menu::moved(choices, id, 1, compass));
                                        refocus(id, "down");
                                    }
                                },
                                "↓"
                            }
                        }
                    }
                }
            }
            if changed {
                div { class: "gs-btn-row",
                    button { r#type: "button", class: "gs-btn gs-btn--ghost", "data-tools-reset": "",
                        onclick: move |_| tools_menu::reset(),
                        "Reset to defaults"
                    }
                }
            }
        }
    }
}
