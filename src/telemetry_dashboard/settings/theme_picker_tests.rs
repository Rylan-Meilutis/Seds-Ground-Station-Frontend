use super::*;

#[derive(Props, Clone, PartialEq)]
struct FixtureProps {
    value: String,
}

fn fixture(props: FixtureProps) -> Element {
    let choices = choices("en", &ThemeConfig::default(), "Ground Station theme".into());
    rsx! { ThemePicker { title: "Theme".to_string(), value: props.value, choices, onchange: |_| {} } }
}

fn markup(value: &str) -> String {
    let mut dom = VirtualDom::new_with_props(
        fixture,
        FixtureProps {
            value: value.to_owned(),
        },
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

fn tiles(html: &str) -> Vec<&str> {
    html.split("role=\"radio\"").skip(1).collect()
}

#[test]
fn every_theme_is_a_radio_card_with_one_checked_and_one_tab_stop() {
    let presets = super::super::builtin_theme_presets();
    for value in std::iter::once("backend").chain(presets.iter().map(|p| p.id.as_str())) {
        let html = markup(value);
        assert!(html.contains("role=\"radiogroup\""), "{html}");
        assert!(html.contains("aria-label=\"Theme\""));
        assert!(html.contains("data-visual-picker=\"theme\""));
        assert_eq!(
            tiles(&html).len(),
            presets.len() + 1,
            "station theme + presets"
        );
        assert_eq!(html.matches("aria-checked=\"true\"").count(), 1);
        assert_eq!(html.matches("tabindex=\"0\"").count(), 1, "one tab stop");
        let checked = html
            .split("<div ")
            .find(|tile| tile.contains("aria-checked=\"true\""))
            .unwrap();
        assert!(checked.contains(&format!("data-theme-choice=\"{value}\"")));
        assert_eq!(html.matches("✓").count(), 1);
    }
}

#[test]
fn each_preview_uses_the_colours_of_its_own_theme_definition() {
    let html = markup("default");
    for preset in super::super::builtin_theme_presets() {
        let applied = super::super::localized_theme(&ThemeConfig::default(), &preset.id);
        let tile = html
            .split("<div ")
            .find(|tile| tile.contains(&format!("data-theme-choice=\"{}\"", preset.id)))
            .unwrap();
        for colour in [
            &applied.app_background,
            &applied.panel_background,
            &applied.text_primary,
            &applied.info_accent,
            &applied.success_text,
        ] {
            assert!(
                tile.contains(colour.as_str()),
                "{} lacks {colour}",
                preset.id
            );
        }
        let name = preset.label.localized("en", &preset.id);
        assert!(
            tile.contains(&format!(">{name}<")),
            "{} named {name}",
            preset.id
        );
    }
}

#[test]
fn theme_names_are_sentence_case() {
    for preset in super::super::builtin_theme_presets() {
        let name = preset.label.localized("en", &preset.id);
        let later_capital = name
            .split(' ')
            .skip(1)
            .any(|word| word.chars().next().is_some_and(char::is_uppercase));
        assert!(!later_capital, "{name}: sentence case");
    }
}

#[test]
fn arrow_keys_wrap_and_home_end_jump() {
    assert_eq!(step(&Key::ArrowRight, 5, 6), Some(0));
    assert_eq!(step(&Key::ArrowLeft, 0, 6), Some(5));
    assert_eq!(step(&Key::ArrowDown, 2, 6), Some(3));
    assert_eq!(step(&Key::ArrowUp, 2, 6), Some(1));
    assert_eq!(step(&Key::Home, 4, 6), Some(0));
    assert_eq!(step(&Key::End, 1, 6), Some(5));
    assert_eq!(step(&Key::Tab, 1, 6), None);
    assert_eq!(step(&Key::ArrowRight, 0, 0), None);
}
