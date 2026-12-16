//! Read-only label/value groups shared by the dashboard and paired settings preview.
use super::list_keys;
use dioxus::prelude::*;

type Rows = Vec<(String, String)>;

fn present(value: &str) -> bool {
    !matches!(value.trim(), "" | "-" | "--" | "–" | "—")
}

fn readings(mut rows: Rows) -> Rows {
    rows.retain(|(label, value)| present(label) && present(value));
    rows
}

/// Each stateless slot has its own key, even when a station repeats a label.
/// An explanation can stand on its own when the reading was unavailable.
pub(crate) fn section(title: &str, rows: Rows, notes: Vec<String>) -> Element {
    let rows = readings(rows);
    let mut seen = std::collections::HashSet::new();
    let notes: Vec<_> = notes
        .iter()
        .map(|note| note.trim())
        .filter(|note| present(note) && seen.insert(*note))
        .collect();
    if rows.is_empty() && notes.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { "data-review-details": "",
            if present(title) {
                div { class: "gs-section-header", h4 { "{title}" } }
            }
            if !rows.is_empty() {
                dl {
                    for (row_key, (_, (label, value))) in list_keys::keyed(rows.into_iter().enumerate(), |(i, _)| format!("field-{i}")) {
                        div { key: "{row_key}",
                            dt { "{label}" }
                            dd { "{value}" }
                        }
                    }
                }
            }
            for (note_key, (_, note)) in list_keys::keyed(notes.into_iter().enumerate(), |(i, _)| format!("note-{i}")) {
                p { key: "{note_key}", "{note}" }
            }
        }
    }
}

/// Reading slots whose text is supplied by an existing browser updater.
/// Keep every target mounted, including when its first sample is pending.
/// The updater unhides a row only when the value becomes available.
pub(crate) fn live_section<const N: usize>(targets: [(&'static str, &'static str); N]) -> Element {
    rsx! {
        section { "data-review-details": "",
            dl {
                for (row_key, (label, id)) in list_keys::keyed(targets, |(_, id)| id.to_string()) {
                    div { key: "{row_key}", hidden: true,
                        dt { "{label}" }
                        dd { id:"{id}" }
                    }
                }
            }
        }
    }
}

/// Compact summary using the same label-over-number layout as run statistics.
pub(crate) fn metrics(rows: Rows) -> Element {
    let rows = readings(rows);
    if rows.is_empty() {
        return rsx! {};
    }
    rsx! {
        dl { "data-review-metrics": "",
            for (metric_key, (_, (label, value))) in list_keys::keyed(rows.into_iter().enumerate(), |(i, _)| format!("stat-{i}")) {
                div { key: "{metric_key}",
                    dt { "{label}" }
                    dd { "{value}" }
                }
            }
        }
    }
}
