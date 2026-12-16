//! Presentation shared by recording details, saved reports and their summaries.
//! Callers supply one formatted reading per row, including its display unit.
use super::list_keys;
use dioxus::prelude::*;

pub(super) mod markers;

type Rows = Vec<(String, String)>;

/// The saved-data transport prefixes remote errors with an HTTP status.
/// Desktop errors can consist only of the response. Keep unparseable server
/// markup and partial JSON out of both views.
pub(super) fn read_problem(error: &str) -> String {
    let error = error.trim();
    let body = if error.starts_with("Export request failed (") || error.starts_with("HTTP ") {
        error.split_once(": ").map_or("", |(_, text)| text)
    } else {
        error
    };
    super::settings_access::response_reason(body)
        .filter(|text| !text.trim_start().starts_with(['<', '{', '[']))
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "The station gave no reason.".into())
}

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
    fn local_and_remote_refusals_show_the_reason_without_the_transport_body() {
        for error in [
            r#"Export request failed (403): {"reason":"Review unavailable.","extra":"omit"}"#,
            r#"HTTP 503: {"message":"Review unavailable."}"#,
            r#"{"error":"Review unavailable."}"#,
            "Review unavailable.",
        ] {
            assert_eq!(read_problem(error), "Review unavailable.");
        }
        for malformed in [
            r#"{"reason":"incomplete"#,
            "<html>Gateway</html>",
            r#"HTTP 403: {"unexpected":"omit"}"#,
        ] {
            assert_eq!(read_problem(malformed), "The station gave no reason.");
        }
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
