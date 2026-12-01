//! Settings → Data → Data Display Filters: one drop-down per data group.
//!
//! Stored per group on this device (unchanged): no `gs26_data_filter::{id}`
//! key and no `gs26_data_filter_param::{id}::*` key = the station's default;
//! otherwise the key names the filter and the param keys its values.
//! [`client_filter`] turns that into the filter the displays apply
//! (`data::display_filter`): this device's choice, else the station's.
use super::form_controls::{NumberWithUnit, SelectOption, SettingSelect};
use super::layout::ThemeConfig;
use super::{localized_copy, persist};
use dioxus::prelude::*;
use dioxus_signals::Signal;
use std::collections::HashMap;

/// The select value for "use the station's default".
pub(in crate::telemetry_dashboard) const STATION_DEFAULT: &str = "station";

/// A group's station default when its views (subtabs) carry different filters.
pub(in crate::telemetry_dashboard) const MIXED: &str = "mixed";

/// Every filter, in menu order.
pub(in crate::telemetry_dashboard) const FILTER_KINDS: [&str; 9] = [
    "raw",
    "time_average",
    "low_pass",
    "high_pass",
    "exponential_average",
    "median",
    "min_max",
    "deadband",
    "rate_limit",
];

const PARAMS: [&str; 5] = [
    "window_ms",
    "cutoff_hz",
    "alpha",
    "deadband",
    "max_rate_per_sec",
];

#[derive(Clone, Debug, PartialEq)]
pub struct DataFilterSettingsRow {
    pub id: String,
    pub label: String,
    pub backend_default: String,
    pub backend_window_ms: Option<u64>,
    pub backend_cutoff_hz: Option<f32>,
    pub backend_alpha: Option<f32>,
    pub backend_deadband: Option<f32>,
    pub backend_max_rate_per_sec: Option<f32>,
}

impl DataFilterSettingsRow {
    fn backend_param(&self, param: &str) -> Option<f32> {
        match param {
            "window_ms" => self.backend_window_ms.map(|value| value as f32),
            "cutoff_hz" => self.backend_cutoff_hz,
            "alpha" => self.backend_alpha,
            "deadband" => self.backend_deadband,
            "max_rate_per_sec" => self.backend_max_rate_per_sec,
            _ => None,
        }
    }
}

fn storage_key(tab_id: &str) -> String {
    format!("gs26_data_filter::{tab_id}")
}

fn param_storage_key(tab_id: &str, param: &str) -> String {
    format!("gs26_data_filter_param::{tab_id}::{param}")
}

fn param_storage_prefix(tab_id: &str) -> String {
    format!("gs26_data_filter_param::{tab_id}::")
}

fn has_param_override(tab_id: &str) -> bool {
    PARAMS
        .iter()
        .any(|param| persist::get_string(&param_storage_key(tab_id, param)).is_some())
}

/// What the group's select shows: [`STATION_DEFAULT`] or one filter kind.
/// `session` is a choice made in this session, `stored` the saved kind.
pub(in crate::telemetry_dashboard) fn selected_choice(
    session: Option<&str>,
    stored: Option<&str>,
    params_overridden: bool,
    backend_default: &str,
) -> String {
    match session.or(stored) {
        Some(kind) => kind.to_string(),
        // A saved value without a saved kind is an explicit choice of the
        // station's filter with that value (as before).
        None if params_overridden && backend_default != MIXED => backend_default.to_string(),
        None => STATION_DEFAULT.to_string(),
    }
}

/// The parameters a filter takes.
pub(in crate::telemetry_dashboard) fn filter_params(kind: &str) -> &'static [&'static str] {
    match kind {
        "time_average" | "median" | "min_max" => &["window_ms"],
        "low_pass" | "high_pass" => &["cutoff_hz"],
        "exponential_average" => &["alpha"],
        "deadband" => &["deadband"],
        "rate_limit" => &["max_rate_per_sec"],
        _ => &[],
    }
}

fn fallback(param: &str) -> f32 {
    crate::telemetry_dashboard::display_filter::param_fallback(param)
}

/// This device's filter for a data group: `None` keeps the station's
/// default; otherwise the saved filter with its saved values (a value not
/// saved is the station's, else the default).
pub(in crate::telemetry_dashboard) fn client_filter(
    row: &DataFilterSettingsRow,
) -> Option<super::layout::DataDisplayFilter> {
    let stored = persist::get_string(&storage_key(&row.id));
    let choice = selected_choice(
        None,
        stored.as_deref(),
        has_param_override(&row.id),
        &row.backend_default,
    );
    let kind = crate::telemetry_dashboard::display_filter::kind_from_key(&choice)?;
    let param = |param: &str| {
        persist::get_string(&param_storage_key(&row.id, param))
            .and_then(|raw| raw.trim().parse::<f32>().ok())
            .filter(|value| value.is_finite())
            .or_else(|| row.backend_param(param))
    };
    Some(super::layout::DataDisplayFilter {
        enabled: true,
        kind,
        window_ms: param("window_ms")
            .filter(|value| *value >= 1.0)
            .map(|value| value.round() as u64),
        cutoff_hz: param("cutoff_hz"),
        alpha: param("alpha"),
        deadband: param("deadband"),
        max_rate_per_sec: param("max_rate_per_sec"),
    })
}

/// Applies a changed choice to the displayed data at once.
fn apply_choices() {
    crate::telemetry_dashboard::display_filter::reload_client_choices();
}

fn format_number(value: f32) -> String {
    if value.fract().abs() < f32::EPSILON {
        format!("{}", value as i64)
    } else {
        format!("{value:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

fn filter_label(language: &str, kind: &str) -> String {
    match kind {
        "time_average" => localized_copy(language, "Average", "Promedio", "Moyenne"),
        "low_pass" => localized_copy(language, "Low-pass", "Paso bajo", "Passe-bas"),
        "high_pass" => localized_copy(language, "High-pass", "Paso alto", "Passe-haut"),
        "exponential_average" => localized_copy(language, "EMA", "EMA", "Moy. exp."),
        "median" => localized_copy(language, "Median", "Mediana", "Mediane"),
        "min_max" => localized_copy(language, "Min/max", "Min/max", "Min/max"),
        "deadband" => localized_copy(language, "Deadband", "Banda muerta", "Zone morte"),
        "rate_limit" => localized_copy(language, "Rate limit", "Limite de tasa", "Limite de taux"),
        MIXED => localized_copy(language, "Per view", "Por vista", "Par vue"),
        _ => localized_copy(language, "Raw", "Sin filtro", "Brut"),
    }
}

/// (label, unit, min, max, step)
fn param_meta(
    language: &str,
    param: &str,
) -> (
    String,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    match param {
        "window_ms" => (
            localized_copy(language, "Window", "Ventana", "Fenetre"),
            "ms",
            "20",
            "",
            "20",
        ),
        "cutoff_hz" => (
            localized_copy(language, "Cutoff", "Corte", "Coupure"),
            "Hz",
            "0.01",
            "",
            "0.1",
        ),
        "alpha" => (
            localized_copy(language, "Alpha", "Alfa", "Alpha"),
            "",
            "0.01",
            "1",
            "0.01",
        ),
        "deadband" => (
            localized_copy(language, "Deadband", "Banda muerta", "Zone morte"),
            "",
            "0",
            "",
            "0.01",
        ),
        _ => (
            localized_copy(language, "Max rate", "Tasa max", "Taux max"),
            "/s",
            "0",
            "",
            "0.1",
        ),
    }
}

/// The station default as one line of parameters ("Cutoff 8 Hz").
fn station_params_text(language: &str, row: &DataFilterSettingsRow) -> String {
    if row.backend_default == MIXED {
        return localized_copy(
            language,
            "Each view has its own filter. Set by the station.",
            "Cada vista tiene su filtro. Definido por la estacion.",
            "Chaque vue a son filtre. Defini par la station.",
        );
    }
    let params = filter_params(&row.backend_default);
    if params.is_empty() {
        return localized_copy(
            language,
            "No filtering. Set by the station.",
            "Sin filtro. Definido por la estacion.",
            "Aucun filtrage. Defini par la station.",
        );
    }
    let values = params
        .iter()
        .map(|param| {
            let (label, unit, ..) = param_meta(language, param);
            let value = format_number(row.backend_param(param).unwrap_or_else(|| fallback(param)));
            format!(
                "{label} {value}{}",
                if unit.is_empty() {
                    String::new()
                } else {
                    format!(" {unit}")
                }
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{values}. {}",
        localized_copy(
            language,
            "Set by the station.",
            "Definido por la estacion.",
            "Defini par la station."
        )
    )
}

#[component]
pub(in crate::telemetry_dashboard) fn DataFilterGroup(
    row: DataFilterSettingsRow,
    data_filter_overrides: Signal<HashMap<String, String>>,
    language: String,
    theme: ThemeConfig,
) -> Element {
    let stored = persist::get_string(&storage_key(&row.id));
    let session = data_filter_overrides.read().get(&row.id).cloned();
    let choice = selected_choice(
        session.as_deref(),
        stored.as_deref(),
        has_param_override(&row.id),
        &row.backend_default,
    );
    let station_word = localized_copy(
        &language,
        "Groundstation default",
        "Predeterminado de la estacion",
        "Defaut station sol",
    );
    let default_label = filter_label(&language, &row.backend_default);
    let mut options = vec![SelectOption::new(
        STATION_DEFAULT,
        format!("{station_word} ({default_label})"),
    )];
    options.extend(
        FILTER_KINDS
            .iter()
            .map(|kind| SelectOption::new(*kind, filter_label(&language, kind))),
    );
    let filter_word = localized_copy(&language, "Filter", "Filtro", "Filtre");
    let row_id = row.id.clone();
    let on_choice = move |value: String| {
        let mut next = data_filter_overrides.read().clone();
        if value == STATION_DEFAULT {
            next.remove(&row_id);
            persist::_remove(&storage_key(&row_id));
            persist::remove_prefix(&param_storage_prefix(&row_id));
        } else if FILTER_KINDS.contains(&value.as_str()) {
            next.insert(row_id.clone(), value.clone());
            persist::set_string(&storage_key(&row_id), &value);
        } else {
            return;
        }
        data_filter_overrides.set(next);
        apply_choices();
    };
    rsx! {
        div {
            "data-filter-group": "{row.id}",
            role: "group",
            "aria-label": "{row.label}",
            style: "display:flex; flex-direction:column; gap:8px; padding:12px; border-radius:12px; border:1px solid {theme.border_soft}; background:{theme.panel_background_alt}; min-width:0;",
            div { style: "font-size:14px; color:{theme.text_primary}; font-weight:700; overflow-wrap:anywhere;", "{row.label}" }
            div {
                "data-filter-default": "{row.id}",
                title: "{station_word}: {default_label}",
                style: "font-size:12px; color:{theme.text_muted}; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; min-width:0;",
                "{station_word}: {default_label}"
            }
            SettingSelect {
                label: filter_word.clone(),
                aria_label: format!("{} {}", row.label, filter_word.to_lowercase()),
                test_id: row.id.clone(),
                value: choice.clone(),
                options,
                onchange: on_choice,
            }
            div { "data-filter-params": "{row.id}", style: "display:flex; flex-wrap:wrap; gap:10px 16px; min-width:0;",
                if choice == STATION_DEFAULT {
                    p { class: "gs26-setting-hint", "data-filter-station-params": "{row.id}", "{station_params_text(&language, &row)}" }
                } else {
                    for param in filter_params(&choice).iter().copied() {
                        {
                            let (label, unit, min, max, step) = param_meta(&language, param);
                            let value = persist::get_string(&param_storage_key(&row.id, param))
                                .unwrap_or_else(|| format_number(row.backend_param(param).unwrap_or_else(|| fallback(param))));
                            let row_id = row.id.clone();
                            let kind = choice.clone();
                            rsx! {
                                NumberWithUnit {
                                    key: "{param}",
                                    label,
                                    unit: unit.to_string(),
                                    value,
                                    min: (!min.is_empty()).then(|| min.to_string()),
                                    max: (!max.is_empty()).then(|| max.to_string()),
                                    step: step.to_string(),
                                    // Empty: back to the station's value for this parameter.
                                    optional: true,
                                    // Saved and applied on blur or Enter, once valid.
                                    oncommit: move |value: Option<f64>| {
                                        match value {
                                            Some(value) => persist::set_string(&param_storage_key(&row_id, param), &super::numeric_draft::format_number(value)),
                                            None => persist::_remove(&param_storage_key(&row_id, param)),
                                        }
                                        persist::set_string(&storage_key(&row_id), &kind);
                                        let mut next = data_filter_overrides.read().clone();
                                        next.entry(row_id.clone()).or_insert_with(|| kind.clone());
                                        data_filter_overrides.set(next);
                                        apply_choices();
                                    },
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_saved_is_the_station_default() {
        assert_eq!(
            selected_choice(None, None, false, "low_pass"),
            STATION_DEFAULT
        );
    }

    #[test]
    fn a_saved_filter_is_selected_even_when_it_matches_the_default() {
        // Before, "Groundstation default" and "Low-pass" both looked selected.
        assert_eq!(
            selected_choice(None, Some("low_pass"), false, "low_pass"),
            "low_pass"
        );
        assert_eq!(
            selected_choice(Some("median"), Some("low_pass"), false, "low_pass"),
            "median"
        );
    }

    #[test]
    fn a_saved_value_without_a_saved_filter_is_the_default_filter_chosen() {
        assert_eq!(selected_choice(None, None, true, "low_pass"), "low_pass");
    }

    #[test]
    fn every_filter_names_its_parameters() {
        for kind in FILTER_KINDS {
            for param in filter_params(kind) {
                assert!(PARAMS.contains(param), "{kind}: {param}");
            }
        }
        assert!(filter_params("raw").is_empty());
        assert_eq!(filter_params("low_pass"), &["cutoff_hz"]);
    }

    #[test]
    fn station_parameters_read_as_one_line() {
        let row = DataFilterSettingsRow {
            id: "ACCEL".into(),
            label: "Acceleration".into(),
            backend_default: "low_pass".into(),
            backend_window_ms: None,
            backend_cutoff_hz: Some(8.0),
            backend_alpha: None,
            backend_deadband: None,
            backend_max_rate_per_sec: None,
        };
        assert_eq!(
            station_params_text("en", &row),
            "Cutoff 8 Hz. Set by the station."
        );
        let raw = DataFilterSettingsRow {
            backend_default: "raw".into(),
            ..row
        };
        assert_eq!(
            station_params_text("en", &raw),
            "No filtering. Set by the station."
        );
    }
}
