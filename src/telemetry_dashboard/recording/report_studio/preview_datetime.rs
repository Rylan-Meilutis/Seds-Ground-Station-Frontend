use dioxus::prelude::*;

#[derive(Clone, Copy)]
enum Part {
    Date,
    Time,
}

fn parts(draft: &str) -> (&str, &str) {
    draft.split_once('T').unwrap_or_default()
}

fn edit(draft: &str, part: Part, input: &str) -> String {
    let (date, time) = parts(draft);
    let (date, time) = match part {
        Part::Date => (input, time),
        Part::Time => (date, input),
    };
    if date.is_empty() && time.is_empty() {
        return String::new();
    }
    // A time input can serialize an exact minute with explicit zero seconds.
    // datetime-local normalizes that spelling to HH:MM.
    let time = if time.len() == 8 {
        time.strip_suffix(":00").unwrap_or(time)
    } else {
        time
    };
    format!("{date}T{time}")
}

#[component]
pub(super) fn PreviewDateTime(caption: &'static str, mut draft: Signal<String>) -> Element {
    let current = draft();
    let (date, time) = parts(&current);
    rsx! {
        fieldset { style: "border:0;margin:0;padding:0;min-width:0;max-width:100%;",
            legend { style: "padding:0;", "{caption}" }
            div { style: "display:flex;flex-wrap:wrap;gap:var(--gs-space-2);",
                label { style: "display:grid;min-width:0;max-width:100%;",
                    "Date"
                    input { r#type: "date", value: "{date}",
                        oninput: move |event| draft.with_mut(|text| *text = edit(text, Part::Date, &event.value())),
                    }
                }
                label { style: "display:grid;min-width:0;max-width:100%;",
                    "Time"
                    input { r#type: "time", value: "{time}", step: "60",
                        oninput: move |event| draft.with_mut(|text| *text = edit(text, Part::Time, &event.value())),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry_dashboard::recording::recording_download::input_utc_ms;

    #[test]
    fn either_input_order_gives_the_same_utc_minute() {
        let date_first = edit(&edit("", Part::Date, "2024-02-29"), Part::Time, "00:00");
        let time_first = edit(&edit("", Part::Time, "00:00:00"), Part::Date, "2024-02-29");
        assert_eq!(date_first, "2024-02-29T00:00");
        assert_eq!(time_first, date_first);
        assert_eq!(input_utc_ms(&date_first).unwrap(), 1_709_164_800_000);
    }

    #[test]
    fn partial_edits_keep_the_other_field_until_both_are_cleared() {
        let both = "2024-02-29T23:59";
        let date_only = edit(both, Part::Time, "");
        let time_only = edit(both, Part::Date, "");
        assert_eq!(parts(&date_only), ("2024-02-29", ""));
        assert_eq!(parts(&time_only), ("", "23:59"));
        assert!(input_utc_ms(&date_only).is_err());
        assert!(input_utc_ms(&time_only).is_err());
        assert_eq!(edit(&date_only, Part::Time, "23:59"), both);
        assert_eq!(edit(&time_only, Part::Date, "2024-02-29"), both);
        assert_eq!(edit(&date_only, Part::Date, ""), "");
        assert_eq!(edit(&time_only, Part::Time, ""), "");
        assert_eq!(parts(""), ("", ""));
    }

    #[test]
    fn preserves_minute_precision_without_rounding_other_values() {
        let draft = "2024-02-29T19:31";
        assert_eq!(edit(draft, Part::Time, "19:00"), "2024-02-29T19:00");
        assert_eq!(edit(draft, Part::Time, "19:31:00"), draft);
        assert!(input_utc_ms(&edit(draft, Part::Time, "19:31:01")).is_err());
    }
}
