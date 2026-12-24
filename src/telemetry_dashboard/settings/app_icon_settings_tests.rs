use super::*;

#[derive(Props, Clone, PartialEq)]
struct FixtureProps {
    language: String,
    state: State,
}

fn fixture(props: FixtureProps) -> Element {
    rsx! { Picker { language: props.language, state: props.state, on_select: |_| {}, on_retry: |_| {} } }
}

fn markup(language: &str, state: State) -> String {
    let mut dom = VirtualDom::new_with_props(
        fixture,
        FixtureProps {
            language: language.to_owned(),
            state,
        },
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

fn pressed_tile(html: &str, id: &str) -> bool {
    let id_attr = format!("data-icon-choice=\"{id}\"");
    html.split("<button ")
        .skip(1)
        .filter_map(|item| item.split_once('>'))
        .any(|(attributes, _)| {
            attributes.contains(&id_attr) && attributes.contains("aria-pressed=\"true\"")
        })
}

#[test]
fn six_named_tiles_show_each_artwork_once_and_mark_only_the_confirmed_choice() {
    for (at, lang) in ["en", "es", "fr"].into_iter().enumerate() {
        for choice in ICONS {
            let html = markup(lang, State::Ready(choice.id.into()));
            assert_eq!(
                html.matches("data-icon-choice=\"").count(),
                ICONS.len(),
                "Every icon should have one interactive tile"
            );
            assert!(!html.contains("<select"));
            assert!(html.contains("role=\"group\""));
            assert!(pressed_tile(&html, choice.id));
            assert_eq!(html.matches("aria-pressed=\"true\"").count(), 1);
            assert_eq!(html.matches("data:image/png;base64,").count(), ICONS.len());
            for icon in ICONS {
                assert!(html.contains(icon.names[at]), "{}", icon.id);
            }
        }
    }
}

#[test]
fn an_unknown_device_icon_is_never_shown_as_station_default() {
    let html = markup(
        "en",
        State::Failed {
            current: None,
            reason: "The device could not read the app icon.".into(),
        },
    );
    assert!(html.contains("Try again"));
    assert!(html.contains("The device could not read the app icon."));
    assert!(html.contains("gs-disabled-reason"));
    // No dead tiles: an unreadable device shows the reason and Try again only.
    assert!(!html.contains("data-icon-choice"));
    assert!(!html.contains("aria-pressed=\"true\""));
}

#[test]
fn the_label_reads_like_theme_and_explains_the_platform_behind_its_info() {
    let html = markup("en", State::Ready("station".into()));
    assert!(html.contains("gs26-settings-app-icon-label"));
    assert!(html.contains("About App icon"));
    // The platform line is in the explanation, not on the page.
    assert!(!html.contains("gs-lead"));
    assert!(!html.contains("<strong"));
}

#[test]
fn changing_keeps_the_confirmed_tile_and_explains_why_choices_are_unavailable() {
    let html = markup("en", State::Applying("dish".into()));
    assert!(html.contains("Changing the app icon…") && html.contains("disabled"));
    assert!(pressed_tile(&html, "dish"));
    let html = markup(
        "en",
        State::Failed {
            current: Some("dish".into()),
            reason: "The device declined the icon change.".into(),
        },
    );
    assert!(html.contains("The device declined the icon change."));
    assert!(pressed_tile(&html, "dish"));
    assert!(!html.contains("Try again"));
}

#[test]
fn native_picker_states_render_for_the_browser_audit() {
    let states = [
        ("loading", State::Reading),
        ("current", State::Ready("station".into())),
        ("selected", State::Ready("ubseds".into())),
        ("applying", State::Applying("dish".into())),
        (
            "refused",
            State::Failed {
                current: Some("light".into()),
                reason: "The device declined the icon change.".into(),
            },
        ),
        (
            "unavailable",
            State::Failed {
                current: None,
                reason: "The device could not read the app icon.".into(),
            },
        ),
    ];
    for (state, data) in states {
        let body = markup("en", data);
        assert!(body.contains("App icon"));
        assert_eq!(body.contains("data-icon-choice"), state != "unavailable");
        if let Some(folder) = std::env::var_os("GS_NATIVE_ICON_FIXTURES") {
            let page = format!(
                "<!doctype html><html lang=en><head><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>App icon</title><style>{}{}{}</style></head><body class='gs26-settings'><main class='gs-card gs-fit'>{body}</main></body></html>",
                include_str!("../../design_system.css"),
                include_str!("../controls.css"),
                super::super::super::form_controls::SETTINGS_FORM_CSS,
            );
            std::fs::write(
                std::path::Path::new(&folder).join(format!("{state}.html")),
                page,
            )
            .expect("write native picker fixture");
        }
    }
}

#[test]
fn activating_a_tile_forwards_its_stable_id() {
    fn observed_picker() -> Element {
        let mut actual = use_signal(|| "station".to_owned());
        rsx! {
            Picker { language: "en".to_owned(), state: State::Ready(actual()),
                on_select: move |chosen: String| actual.set(chosen), on_retry: |_| {} }
        }
    }
    let mut dom = VirtualDom::new(observed_picker);
    let rendered = dom.rebuild_to_vec();
    let button = rendered
        .edits
        .iter()
        .filter_map(|edit| match edit {
            dioxus::core::Mutation::NewEventListener { name, id } if name == "click" => Some(*id),
            _ => None,
        })
        .nth(3)
        .expect("fourth icon tile");
    click_tile(&mut dom, button);
    assert!(pressed_tile(&dioxus::ssr::render(&dom), "pad"));
}

fn click_tile(dom: &mut VirtualDom, button: dioxus::core::ElementId) {
    dioxus::html::set_event_converter(Box::new(dioxus::html::SerializedHtmlEventConverter));
    let event = Event::new(
        std::rc::Rc::new(dioxus::html::PlatformEventData::new(Box::new(
            dioxus::html::SerializedMouseData::default(),
        ))) as std::rc::Rc<dyn std::any::Any>,
        true,
    );
    dom.runtime().handle_event("click", event, button);
    dom.process_events();
    dom.render_immediate_to_vec();
}
