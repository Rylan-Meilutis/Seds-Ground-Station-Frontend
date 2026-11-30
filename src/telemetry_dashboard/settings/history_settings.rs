//! Settings → History: how much telemetry to keep and how much the charts show.
//!
//! Each is a drop-down of the presets plus "Custom…", which reveals a minutes
//! field. "Show charts for" can't be longer than "Keep recent data": longer
//! presets are disabled, and shortening the kept data shortens the chart
//! window to match (with a note saying so).
use super::form_controls::{NumberWithUnit, SelectOption, SettingSelect};
use super::layout::ThemeConfig;
use super::{
    MAX_TELEMETRY_HISTORY_MINUTES, MIN_TELEMETRY_HISTORY_MINUTES, TELEMETRY_HISTORY_PRESET_MINUTES,
    localized_copy,
};
use dioxus::prelude::*;
use dioxus_signals::Signal;

const CUSTOM: &str = "custom";
const MINUTE_MS: u64 = 60_000;

/// The select value for `minutes`: its preset, or "custom" for any other
/// value or when the user picked Custom….
pub(in crate::telemetry_dashboard) fn choice_for(minutes: u64, custom_open: bool) -> String {
    if custom_open || !TELEMETRY_HISTORY_PRESET_MINUTES.contains(&minutes) {
        CUSTOM.to_string()
    } else {
        minutes.to_string()
    }
}

/// The chart window after the kept data changed to `retention_ms`: unchanged
/// when it fits, else shortened to the kept duration (`true`).
pub(in crate::telemetry_dashboard) fn clamp_view(view_ms: u64, retention_ms: u64) -> (u64, bool) {
    if view_ms > retention_ms {
        (retention_ms, true)
    } else {
        (view_ms, false)
    }
}

fn parse_minutes(raw: &str, max: u64) -> Option<u64> {
    raw.trim().parse::<u64>().ok().map(|value| {
        value.clamp(
            MIN_TELEMETRY_HISTORY_MINUTES,
            max.max(MIN_TELEMETRY_HISTORY_MINUTES),
        )
    })
}

#[component]
pub(in crate::telemetry_dashboard) fn HistorySettings(
    telemetry_retention_ms: Signal<u64>,
    telemetry_view_window_ms: Signal<u64>,
    language: String,
    theme: ThemeConfig,
    card_style: String,
) -> Element {
    let mut retention_custom = use_signal(|| false);
    let mut view_custom = use_signal(|| false);
    let mut retention_input = use_signal(String::new);
    let mut view_input = use_signal(String::new);
    // Minutes the chart window was shortened to by the last kept-data change.
    let mut view_shortened = use_signal(|| None::<u64>);

    let retention_ms = *telemetry_retention_ms.read();
    let retention_minutes = retention_ms / MINUTE_MS;
    let view_minutes = (*telemetry_view_window_ms.read()).min(retention_ms) / MINUTE_MS;
    let retention_choice = choice_for(retention_minutes, *retention_custom.read());
    let view_choice = choice_for(view_minutes, *view_custom.read());

    let min_word = localized_copy(&language, "min", "min", "min");
    let custom_word = localized_copy(&language, "Custom…", "Personalizado…", "Personnalise…");
    let longer_word = localized_copy(
        &language,
        "longer than kept data",
        "mas que los datos conservados",
        "plus long que les donnees conservees",
    );
    let title = localized_copy(&language, "History", "Historial", "Historique");
    let retention_title = localized_copy(
        &language,
        "Keep recent data",
        "Conservar datos recientes",
        "Conserver les donnees recentes",
    );
    let retention_desc = localized_copy(
        &language,
        "How long the dashboard keeps recent telemetry available locally before older samples are dropped.",
        "Cuanto tiempo el panel conserva la telemetria reciente localmente antes de descartar las muestras antiguas.",
        "Combien de temps le tableau de bord conserve la telemetrie recente localement avant de supprimer les anciens echantillons.",
    );
    let view_title = localized_copy(
        &language,
        "Show charts for",
        "Mostrar graficas durante",
        "Afficher les graphiques sur",
    );
    let view_desc = localized_copy(
        &language,
        "How much recent telemetry the charts show at once. It can't be longer than Keep recent data; shortening that shortens this to match.",
        "Cuanta telemetria reciente muestran las graficas a la vez. No puede ser mayor que los datos conservados; al acortarlos, esto se acorta igual.",
        "Combien de telemetrie recente les graphiques affichent a la fois. Cela ne peut pas depasser la duree conservee ; la reduire reduit aussi celle-ci.",
    );
    let custom_title = localized_copy(
        &language,
        "Custom duration",
        "Duracion personalizada",
        "Duree personnalisee",
    );
    let retention_hint = localized_copy(
        &language,
        "5 to 60 minutes.",
        "De 5 a 60 minutos.",
        "De 5 a 60 minutes.",
    );
    let kept_max = retention_minutes.max(MIN_TELEMETRY_HISTORY_MINUTES);
    let view_hint = localized_copy(
        &language,
        &format!("5 to {kept_max} minutes (the kept data)."),
        &format!("De 5 a {kept_max} minutos (los datos conservados)."),
        &format!("De 5 a {kept_max} minutes (les donnees conservees)."),
    );

    let mut retention_options: Vec<SelectOption> = TELEMETRY_HISTORY_PRESET_MINUTES
        .iter()
        .map(|m| SelectOption::new(m.to_string(), format!("{m} {min_word}")))
        .collect();
    retention_options.push(SelectOption::new(CUSTOM, custom_word.clone()));
    let mut view_options: Vec<SelectOption> = TELEMETRY_HISTORY_PRESET_MINUTES
        .iter()
        .map(|m| {
            let too_long = *m > retention_minutes;
            let label = if too_long {
                format!("{m} {min_word} ({longer_word})")
            } else {
                format!("{m} {min_word}")
            };
            SelectOption::new(m.to_string(), label).disabled(too_long)
        })
        .collect();
    view_options.push(SelectOption::new(CUSTOM, custom_word));

    let mut set_retention = move |minutes: u64| {
        let next_ms = minutes * MINUTE_MS;
        telemetry_retention_ms.set(next_ms);
        let (view_ms, shortened) = clamp_view(*telemetry_view_window_ms.peek(), next_ms);
        if shortened {
            telemetry_view_window_ms.set(view_ms);
            view_input.set((view_ms / MINUTE_MS).to_string());
            view_shortened.set(Some(view_ms / MINUTE_MS));
        }
    };
    let mut set_view = move |minutes: u64| {
        let retention_ms = *telemetry_retention_ms.peek();
        telemetry_view_window_ms.set((minutes * MINUTE_MS).min(retention_ms));
        view_shortened.set(None);
    };

    let shortened_note = (*view_shortened.read()).map(|minutes| {
        localized_copy(
            &language,
            &format!("Show charts for was shortened to {minutes} min to fit Keep recent data."),
            &format!("Mostrar graficas se acorto a {minutes} min para caber en los datos conservados."),
            &format!("L'affichage des graphiques a ete reduit a {minutes} min pour tenir dans les donnees conservees."),
        )
    });
    let retention_input_value = {
        let raw = retention_input.read().clone();
        if raw.is_empty() {
            retention_minutes.to_string()
        } else {
            raw
        }
    };
    let view_input_value = {
        let raw = view_input.read().clone();
        if raw.is_empty() {
            view_minutes.to_string()
        } else {
            raw
        }
    };

    rsx! {
        div { style: "margin-top:12px; {card_style}", "data-history-settings": "true",
            div { style: "font-size:15px; color:{theme.text_primary}; font-weight:700;", "{title}" }
            div { style: "display:flex; flex-direction:column; gap:8px;",
                div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;",
                    span { "{retention_title}" }
                    super::info_modal::InfoButton { title: retention_title.clone(), body: retention_desc }
                }
                SettingSelect {
                    label: String::new(),
                    aria_label: retention_title.clone(),
                    test_id: "history-retention".to_string(),
                    value: retention_choice.clone(),
                    options: retention_options,
                    onchange: move |value: String| {
                        if value == CUSTOM {
                            retention_input.set(retention_minutes.to_string());
                            retention_custom.set(true);
                        } else if let Ok(minutes) = value.parse::<u64>() {
                            retention_custom.set(false);
                            retention_input.set(String::new());
                            set_retention(minutes);
                        }
                    },
                }
                if retention_choice == CUSTOM {
                    NumberWithUnit {
                        label: custom_title.clone(),
                        unit: min_word.clone(),
                        value: retention_input_value,
                        min: MIN_TELEMETRY_HISTORY_MINUTES.to_string(),
                        max: MAX_TELEMETRY_HISTORY_MINUTES.to_string(),
                        step: "1".to_string(),
                        hint: retention_hint,
                        oninput: move |raw: String| {
                            retention_input.set(raw.clone());
                            if let Some(minutes) = parse_minutes(&raw, MAX_TELEMETRY_HISTORY_MINUTES) {
                                set_retention(minutes);
                            }
                        },
                    }
                }
            }
            div { style: "display:flex; flex-direction:column; gap:8px; margin-top:8px;",
                div { style: "font-size:13px; color:{theme.text_muted}; display:flex; align-items:center; gap:2px;",
                    span { "{view_title}" }
                    super::info_modal::InfoButton { title: view_title.clone(), body: view_desc }
                }
                SettingSelect {
                    label: String::new(),
                    aria_label: view_title.clone(),
                    test_id: "history-view".to_string(),
                    value: view_choice.clone(),
                    options: view_options,
                    onchange: move |value: String| {
                        if value == CUSTOM {
                            view_input.set(view_minutes.to_string());
                            view_custom.set(true);
                        } else if let Ok(minutes) = value.parse::<u64>() {
                            view_custom.set(false);
                            view_input.set(String::new());
                            set_view(minutes);
                        }
                    },
                }
                if view_choice == CUSTOM {
                    NumberWithUnit {
                        label: custom_title.clone(),
                        unit: min_word.clone(),
                        value: view_input_value,
                        min: MIN_TELEMETRY_HISTORY_MINUTES.to_string(),
                        max: retention_minutes.max(MIN_TELEMETRY_HISTORY_MINUTES).to_string(),
                        step: "1".to_string(),
                        hint: view_hint,
                        oninput: move |raw: String| {
                            view_input.set(raw.clone());
                            let kept = *telemetry_retention_ms.peek() / MINUTE_MS;
                            if let Some(minutes) = parse_minutes(&raw, kept) {
                                set_view(minutes);
                            }
                        },
                    }
                }
                if let Some(note) = shortened_note {
                    p { role: "status", class: "gs26-setting-hint", "data-history-shortened": "true", "{note}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_select_themselves_and_other_values_select_custom() {
        assert_eq!(choice_for(20, false), "20");
        assert_eq!(choice_for(15, false), CUSTOM);
        // Custom… chosen with a preset value keeps the field open.
        assert_eq!(choice_for(20, true), CUSTOM);
    }

    #[test]
    fn a_shorter_kept_duration_shortens_the_chart_window() {
        assert_eq!(
            clamp_view(30 * MINUTE_MS, 10 * MINUTE_MS),
            (10 * MINUTE_MS, true)
        );
        assert_eq!(
            clamp_view(5 * MINUTE_MS, 10 * MINUTE_MS),
            (5 * MINUTE_MS, false)
        );
        assert_eq!(
            clamp_view(10 * MINUTE_MS, 10 * MINUTE_MS),
            (10 * MINUTE_MS, false)
        );
    }

    #[test]
    fn custom_minutes_stay_in_range() {
        assert_eq!(parse_minutes("3", 60), Some(MIN_TELEMETRY_HISTORY_MINUTES));
        assert_eq!(parse_minutes("90", 60), Some(60));
        assert_eq!(parse_minutes("45", 20), Some(20));
        assert_eq!(parse_minutes(" 12 ", 60), Some(12));
        assert_eq!(parse_minutes("", 60), None);
    }
}
