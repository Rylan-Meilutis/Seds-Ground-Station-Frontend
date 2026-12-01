//! The one dismiss control for every dismissible toast, notice and result
//! card: the same × button everywhere (style in design_system.css,
//! `.gs26-dismiss`). Its accessible name says what it dismisses.
use dioxus::prelude::*;

#[component]
pub(crate) fn DismissButton(
    /// Accessible name, e.g. "Dismiss" or "Dismiss warning notification".
    #[props(default = "Dismiss".to_string())]
    label: String,
    onclick: EventHandler<MouseEvent>,
) -> Element {
    rsx! {
        button {
            r#type: "button",
            class: "gs26-dismiss",
            "aria-label": "{label}",
            title: "{label}",
            onclick: move |event| onclick.call(event),
            svg { view_box: "0 0 16 16", "aria-hidden": "true",
                path { d: "M4 4l8 8M12 4l-8 8", stroke: "currentColor", "stroke-width": "2", "stroke-linecap": "round", fill: "none" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_control_with_its_name() {
        let mut dom = VirtualDom::new(
            || rsx! { DismissButton { label: "Dismiss warning notification", onclick: |_| {} } },
        );
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        assert!(html.contains("class=\"gs26-dismiss\""), "{html}");
        assert!(html.contains("aria-label=\"Dismiss warning notification\""));
    }
}
