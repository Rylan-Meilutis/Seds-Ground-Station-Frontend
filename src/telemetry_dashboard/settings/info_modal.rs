//! A small (i) button that opens the long explanation of a setting in a
//! dialog, so settings and other dense screens stay short.
use dioxus::prelude::*;

pub(in crate::telemetry_dashboard) const INFO_CSS: &str = r#"
button.gs26-info-button.gs26-info-button{display:inline-flex;align-items:center;justify-content:center;width:28px!important;min-width:28px!important;height:28px!important;min-height:28px!important;padding:0!important;margin:0 0 0 6px;border-radius:50%!important;border:1px solid var(--gs-control-border,#405269);background:transparent!important;color:var(--gs26-text-muted,#94a3b8);font:600 14px/1 Georgia,serif!important;font-style:italic!important;cursor:pointer;vertical-align:middle;flex:none}
button.gs26-info-button.gs26-info-button:hover{color:var(--gs-control-text,#edf3fa)}
.gs26-info-backdrop{position:fixed;inset:0;z-index:6000;display:flex;align-items:center;justify-content:center;padding:16px;background:rgba(2,6,23,.72)}
.gs26-info-dialog{width:min(520px,100%);max-height:80dvh;overflow:auto;box-sizing:border-box;padding:18px 18px 14px;border-radius:14px;border:1px solid var(--gs-control-border,#405269);background:var(--gs26-panel-background,#0b1220);color:var(--gs26-app-text,#edf3ff);box-shadow:0 20px 48px #000a}
.gs26-info-dialog h2{margin:0 0 10px;font-size:17px}
.gs26-info-dialog p{margin:0 0 10px;font-size:14px;line-height:1.5;color:var(--gs26-text-secondary,#cbd5e1)}
.gs26-info-dialog footer{display:flex;justify-content:flex-end}
.gs26-info-heading{display:flex;align-items:center;gap:2px;min-width:0;flex-wrap:wrap}
.gs26-info-heading>h3{margin:0;font-size:15px;line-height:1.3}
"#;

/// The (i) button and, while open, its dialog. Paragraphs are separated by
/// blank lines in `body`.
#[component]
pub(in crate::telemetry_dashboard) fn InfoButton(title: String, body: String) -> Element {
    let mut open = use_signal(|| false);
    rsx! {
        button {
            r#type: "button",
            class: "gs26-info-button",
            title: "About {title}",
            "aria-label": "About {title}",
            "aria-haspopup": "dialog",
            onclick: move |event| {
                event.stop_propagation();
                open.set(true);
            },
            "i"
        }
        if *open.read() {
            InfoDialog { title: title.clone(), body: body.clone(), on_close: move |_| open.set(false) }
        }
    }
}

/// A settings heading with its explanation behind an (i) button, so the
/// block itself shows only its controls.
#[component]
pub(in crate::telemetry_dashboard) fn InfoHeading(title: String, info: String) -> Element {
    rsx! {
        div { class: "gs26-info-heading",
            h3 { "{title}" }
            InfoButton { title: title.clone(), body: info }
        }
    }
}

#[component]
pub(super) fn InfoDialog(title: String, body: String, on_close: EventHandler<()>) -> Element {
    rsx! {
        div {
            class: "gs26-info-backdrop",
            onclick: move |event| {
                event.stop_propagation();
                on_close.call(());
            },
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    on_close.call(());
                }
            },
            div {
                class: "gs26-info-dialog",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": "{title}",
                onclick: move |event| event.stop_propagation(),
                h2 { "{title}" }
                for (index, paragraph) in body.split("\n\n").enumerate() {
                    p { key: "{index}", "{paragraph}" }
                }
                footer {
                    button { r#type: "button", autofocus: true, onclick: move |_| on_close.call(()), "Close" }
                }
            }
        }
    }
}
