//! A small (i) button that opens the long explanation of a setting in a
//! dialog, so settings and other dense screens stay short. Its style is in
//! design_system.css (loaded on every page).
use dioxus::prelude::*;

/// The (i) button and, while open, its dialog. Paragraphs are separated by
/// blank lines in `body`.
#[component]
pub(in crate::telemetry_dashboard) fn InfoButton(
    title: String,
    body: String,
    #[props(default)] full_size: bool,
) -> Element {
    let mut open = use_signal(|| false);
    rsx! {
        button {
            r#type: "button",
            class: if full_size { "gs-btn gs-btn--ghost" } else { "gs26-info-button" },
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
            InfoDialog { title: title.clone(), body: body.clone(), full_size, on_close: move |_| open.set(false) }
        }
    }
}

/// A heading with its explanation behind an (i) button, so the block itself
/// shows only its controls. This is the app's one pattern for explanations:
/// pages keep at most one short visible line and put the rest here.
/// `level` picks h2 (page title), h3 (default, section) or h4.
#[component]
pub(in crate::telemetry_dashboard) fn InfoHeading(
    title: String,
    info: String,
    #[props(default = 3)] level: u8,
) -> Element {
    rsx! {
        div { class: "gs26-info-heading",
            match level {
                2 => rsx! { h2 { "{title}" } },
                4 => rsx! { h4 { "{title}" } },
                _ => rsx! { h3 { "{title}" } },
            }
            InfoButton { title: title.clone(), body: info }
        }
    }
}

#[component]
pub(super) fn InfoDialog(
    title: String,
    body: String,
    #[props(default)] full_size: bool,
    on_close: EventHandler<()>,
) -> Element {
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
                    button { class: if full_size { "gs-btn" } else { "" }, r#type: "button", autofocus: true, onclick: move |_| on_close.call(()), "Close" }
                }
            }
        }
    }
}
