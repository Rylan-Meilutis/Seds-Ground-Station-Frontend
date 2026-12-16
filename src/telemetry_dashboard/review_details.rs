//! Presentation shared by recording details, saved reports and their summaries.
//! Callers supply one formatted reading per row, including its display unit.
use super::list_keys;
use dioxus::prelude::*;

pub(super) mod markers;

type Rows = Vec<(String, String)>;

fn present(value: &str) -> bool {
    !matches!(value.trim(), "" | "-" | "–" | "—")
}

fn readings(mut rows: Rows) -> Rows {
    rows.retain(|(label, value)| present(label) && present(value));
    rows
}

/// Each stateless slot has its own key, even when a station repeats a label.
/// An explanation can stand on its own when the reading was unavailable.
pub(super) fn section(title: &str, rows: Rows, notes: Vec<String>) -> Element {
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

/// Compact summary using the same label-over-number layout as run statistics.
pub(super) fn metrics(rows: Rows) -> Element {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn render(sample: fn() -> Element) -> String {
        let mut dom = VirtualDom::new(sample);
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    }

    #[test]
    fn missing_readings_do_not_leave_an_empty_section_or_tile() {
        let page = render(|| {
            let missing: Rows = ["  ", "-", "–", " — "]
                .map(|placeholder| ("Reading".into(), placeholder.into()))
                .into();
            rsx! {
                {section("Empty section", missing.clone(), vec![" ".into()])}
                {metrics(missing)}
            }
        });
        for text in ["Empty section", "Reading", "<dl", "data-review-"] {
            assert!(!page.contains(text), "{text}");
        }
    }

    #[test]
    fn repeated_labels_retain_their_distinct_readings_and_zero_is_a_value() {
        let page = render(|| {
            let readings = vec![
                ("Length".into(), "0 m".into()),
                ("Length".into(), "12 m".into()),
                ("Time".into(), "—".into()),
            ];
            rsx! {
                {metrics(readings.clone())}
                {section("Measurements", readings, vec!["One note.".into(), " One note. ".into()])}
            }
        });
        for text in ["0 m", "12 m"] {
            assert_eq!(page.matches(text).count(), 2);
        }
        assert_eq!(page.matches("<dt").count(), 4);
        assert_eq!(page.matches("<dd").count(), 4);
        assert!(!page.contains("Time"));
        assert_eq!(page.matches("One note.").count(), 1);
        assert!(page.rfind("</dl>").unwrap() < page.find("One note.").unwrap());
    }

    #[test]
    fn a_reason_can_explain_an_absent_measurement_without_a_placeholder() {
        let page = render(|| section("Review", vec![], vec!["No sample <saved>.".into()]));
        assert!(page.contains("Review") && page.contains("No sample"));
        assert!(!page.contains("<dl") && !page.contains("<saved>"));
    }
}
