//! Presentation shared by recording details, saved reports and their summaries.
//! Callers supply one formatted reading per row, including its display unit.
use super::list_keys;

pub(super) mod markers;

mod rows;
pub(super) use rows::{live_section, metrics, section};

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

#[cfg(test)]
mod tests {
    use super::*;
    use dioxus::prelude::*;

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
    fn pending_browser_readings_keep_their_targets_without_blank_rows() {
        let html = render(|| {
            rsx! {
                {live_section([("Count","pending-count"), ("Count","completed-count")])}
                {section("Missing",vec![("Count".into(),"--".into())],vec![])}
            }
        });
        assert_eq!(html.matches("hidden").count(), 2);
        for target in ["pending-count", "completed-count"] {
            assert_eq!(html.matches(target).count(), 1);
        }
        assert_eq!(html.matches("<dd").count(), 2);
        assert!(!html.contains("Missing"));
    }

    #[test]
    fn missing_readings_do_not_leave_an_empty_section_or_tile() {
        let page = render(|| {
            let missing: Vec<(String, String)> = ["  ", "-", "–", " — "]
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
