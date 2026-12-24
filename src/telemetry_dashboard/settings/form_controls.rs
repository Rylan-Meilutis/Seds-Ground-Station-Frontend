//! Shared settings controls.
//!
//! Choice rule (README, "Settings, Cache, And Map Prefetch"): a choice with more than
//! [`MAX_BUTTON_CHOICES`] options is a drop-down [`SettingSelect`]; three or
//! fewer may be a button group whose buttons carry `aria-pressed`. Named visual
//! pickers, where each choice is its own picture (the App icon artwork, the
//! Theme colour previews, `data-visual-picker`), are the one exception.
//! `tests/settings-choice-controls-browser.mjs` walks every settings page and
//! fails on a larger button group.
use dioxus::prelude::*;

/// The most options a settings button group may have.
#[allow(dead_code)]
pub(in crate::telemetry_dashboard) const MAX_BUTTON_CHOICES: usize = 3;

/// Styles for the controls below; included once by the settings page.
pub(in crate::telemetry_dashboard) const SETTINGS_FORM_CSS: &str = r#"
.gs26-settings .gs26-setting-field{display:flex;flex-direction:column;gap:6px;min-width:0;max-width:100%}
.gs26-settings .gs26-setting-field>span:first-child{font-size:13px;color:var(--gs26-text-muted,#94a3b8)}
.gs26-settings select.gs26-setting-select{width:min(100%,22rem);cursor:pointer}
.gs26-settings .gs26-readout-field.gs26-setting-field{display:grid;grid-template-columns:minmax(0,1fr);max-width:min(100%,22rem)}
.gs26-settings .gs26-readout-field>select,.gs26-settings .gs26-readout-field>.gs26-readout-caption{grid-area:1/1}
.gs26-settings .gs26-readout-field>select{width:100%;height:100%;min-width:0;-webkit-text-fill-color:transparent;text-indent:-100vw}
.gs26-settings .gs26-readout-field>select:disabled{cursor:default}
.gs26-settings .gs26-readout-field>select>option{color:var(--gs-text);-webkit-text-fill-color:currentColor;text-indent:0}
.gs26-settings .gs26-readout-field>select>option:disabled{color:var(--gs-text-muted)}
.gs26-settings .gs26-readout-field>select:enabled+.gs26-readout-caption{color:var(--gs-text)}
.gs26-settings .gs26-readout-caption{z-index:1;align-self:center;pointer-events:none;padding:var(--gs-space-2) var(--gs-space-5) var(--gs-space-2) var(--gs-space-3);color:var(--gs-text-muted);line-height:1.35;overflow-wrap:anywhere}
.gs26-settings .gs26-number-unit{display:inline-flex;align-items:center;gap:8px;flex-wrap:nowrap;max-width:100%;min-width:0}
.gs26-settings .gs26-number-unit input{align-self:center!important;width:8rem!important;min-width:0;flex:0 1 auto!important}
.gs26-settings .gs26-number-unit-suffix{flex:none;white-space:nowrap;font-size:14px;color:var(--gs26-text-muted,#94a3b8)}
.gs26-settings .gs26-setting-hint{margin:0;font-size:12px;line-height:1.4;color:var(--gs26-text-muted,#94a3b8)}
"#;

/// A button-group choice chip (three or fewer options), the Client settings look.
pub(in crate::telemetry_dashboard) fn choice_chip_style(
    theme: &crate::telemetry_dashboard::layout::ThemeConfig,
    selected: bool,
) -> String {
    if selected {
        format!(
            "padding:8px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; font-family:var(--gs-font); font-size:0.9rem; font-weight:700; cursor:pointer;",
            theme.info_accent, theme.info_background, theme.text_primary
        )
    } else {
        format!(
            "padding:8px 12px; border-radius:999px; border:1px solid {}; background:{}; color:{}; font-family:var(--gs-font); font-size:0.9rem; font-weight:600; cursor:pointer;",
            theme.button_border, theme.button_background, theme.button_text
        )
    }
}

/// One drop-down option.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct SelectOption {
    pub value: String,
    pub label: String,
    /// Shown but not choosable; the label says why.
    pub disabled: bool,
}

impl SelectOption {
    pub(in crate::telemetry_dashboard) fn new(
        value: impl Into<String>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            disabled: false,
        }
    }

    pub(in crate::telemetry_dashboard) fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A labelled drop-down: the label above, the native `<select>` below (keyboard,
/// touch and screen readers get the platform picker).
#[component]
pub(in crate::telemetry_dashboard) fn SettingSelect(
    /// Visible label; also the select's accessible name unless `aria_label` is set.
    label: String,
    #[props(default)] aria_label: Option<String>,
    /// `data-setting-select` value for tests.
    #[props(default)]
    test_id: Option<String>,
    /// Element id, for a `label for` outside the control.
    #[props(default)]
    id: Option<String>,
    value: String,
    options: Vec<SelectOption>,
    #[props(default)] disabled: bool,
    /// An externally labelled field can wrap its caption while keeping the native option
    /// and its full description available to assistive technology.
    #[props(default)]
    readout_caption: Option<String>,
    onchange: EventHandler<String>,
) -> Element {
    let name = aria_label.unwrap_or_else(|| label.clone());
    let test_id = test_id.unwrap_or_default();
    let caption = readout_caption.filter(|_| label.is_empty());
    let field_class = if caption.is_some() {
        "gs26-setting-field gs26-readout-field"
    } else {
        "gs26-setting-field"
    };
    rsx! {
        label { class: field_class,
            if !label.is_empty() { span { "{label}" } }
            select {
                id: id.clone(),
                class: "gs26-setting-select",
                "aria-label": "{name}",
                "data-setting-select": "{test_id}",
                disabled,
                value: "{value}",
                onchange: move |event| onchange.call(event.value()),
                for option in options.iter() {
                    option {
                        key: "{option.value}",
                        value: "{option.value}",
                        selected: option.value == value,
                        disabled: option.disabled,
                        "{option.label}"
                    }
                }
            }
            if let Some(text) = caption {
                span { class: "gs26-readout-caption", aria_hidden: "true", "{text}" }
            }
        }
    }
}

pub(in crate::telemetry_dashboard) use super::number_field::NumberWithUnit;
