//! Settings > Client > General > Appearance: the theme picker (msg424).
//!
//! One card per theme with a small preview of its own colours (background,
//! card, text, accent and a status colour), its name and a check on the
//! current one. The colours come from the theme definitions themselves
//! (`assets/themes/presets.json` and the station's theme), resolved the same
//! way as when the theme is applied: there is no second copy of them.
//!
//! A visual picker like the App icon grid: the settings choice rule (more
//! than three options is a select) names it as an exception
//! (`tests/test_settings_choice_controls.py`, `data-visual-picker`). It is a
//! radio group: one tab stop, arrow keys move and choose, Enter or Space
//! choose, and each card says whether it is checked.
use super::layout::ThemeConfig;
use dioxus::prelude::*;
use std::rc::Rc;

/// One theme the picker offers.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ThemeChoice {
    pub id: String,
    pub label: String,
    /// The theme as it is applied (contrast-normalised).
    pub theme: ThemeConfig,
}

/// Every theme the picker offers: the station's theme first, then the
/// built-in presets in catalogue order.
pub(super) fn choices(
    language: &str,
    station_theme: &ThemeConfig,
    station_label: String,
) -> Vec<ThemeChoice> {
    std::iter::once(ThemeChoice {
        id: "backend".into(),
        label: station_label,
        theme: super::localized_theme(station_theme, "backend"),
    })
    .chain(
        super::builtin_theme_presets()
            .iter()
            .map(|preset| ThemeChoice {
                id: preset.id.clone(),
                label: preset.label.localized(language, &preset.id),
                theme: super::localized_theme(station_theme, &preset.id),
            }),
    )
    .collect()
}

/// The index a key moves to in a radio group of `len` cards, if any.
pub(super) fn step(key: &Key, current: usize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match key {
        Key::ArrowRight | Key::ArrowDown => Some((current + 1) % len),
        Key::ArrowLeft | Key::ArrowUp => Some((current + len - 1) % len),
        Key::Home => Some(0),
        Key::End => Some(len - 1),
        _ => None,
    }
}

#[component]
pub(super) fn ThemePicker(
    title: String,
    value: String,
    choices: Vec<ThemeChoice>,
    onchange: EventHandler<String>,
) -> Element {
    let mut cards = use_signal(Vec::<Option<Rc<MountedData>>>::new);
    let count = choices.len();
    let selected = choices
        .iter()
        .position(|choice| choice.id == value)
        .unwrap_or(0);
    let ids: Vec<String> = choices.iter().map(|choice| choice.id.clone()).collect();
    rsx! {
        div { class: "gs26-settings-icon-grid gs26-settings-theme-grid", role: "radiogroup",
            aria_label: "{title}", "data-visual-picker": "theme",
            for (choice_key, (index, choice)) in crate::telemetry_dashboard::list_keys::keyed(choices.into_iter().enumerate(), |(_, c)| c.id.clone()) {
                {
                    let checked = index == selected;
                    let t = &choice.theme;
                    let id = choice.id.clone();
                    let ids = ids.clone();
                    rsx! {
                        div {
                            key: "{choice_key}",
                            role: "radio",
                            class: "gs26-settings-icon-tile gs26-settings-theme-tile",
                            tabindex: if checked { "0" } else { "-1" },
                            aria_checked: if checked { "true" } else { "false" },
                            "data-theme-choice": "{choice.id}",
                            onmounted: move |event| {
                                let mut list = cards.write();
                                if list.len() < count { list.resize(count, None); }
                                list[index] = Some(event.data());
                            },
                            onclick: move |_| onchange.call(id.clone()),
                            onkeydown: move |event: KeyboardEvent| {
                                let key = event.key();
                                if key == Key::Enter || matches!(&key, Key::Character(c) if c == " ") {
                                    event.prevent_default();
                                    onchange.call(ids[index].clone());
                                    return;
                                }
                                if let Some(next) = step(&key, index, count) {
                                    event.prevent_default();
                                    onchange.call(ids[next].clone());
                                    if let Some(Some(card)) = cards.peek().get(next).cloned() {
                                        spawn(async move { let _ = card.set_focus(true).await; });
                                    }
                                }
                            },
                            // The preview: the page background, a card with
                            // a line of text, the accent and a status colour.
                            span { class: "gs26-theme-swatch", aria_hidden: "true",
                                style: "background:{t.app_background};border-color:{t.border_strong}",
                                span { class: "gs26-theme-swatch-card",
                                    style: "background:{t.panel_background};border-color:{t.border};color:{t.text_primary}",
                                    span { class: "gs26-theme-swatch-text", "Aa" }
                                    span { class: "gs26-theme-swatch-bar", style: "background:{t.info_accent}" }
                                    span { class: "gs26-theme-swatch-dot", style: "background:{t.success_text}" }
                                }
                            }
                            span { "{choice.label}" }
                            if checked {
                                span { class: "gs26-settings-icon-check", aria_hidden: "true", "✓" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "theme_picker_tests.rs"]
mod tests;
