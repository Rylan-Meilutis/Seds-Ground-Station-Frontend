//! Plot numbers stay inside the drawing. Full captions wrap below at the reader's text size.
use super::list_keys;
use dioxus::prelude::*;

pub(in crate::telemetry_dashboard) struct Mark {
    pub x: f64,
    pub seconds: f64,
    pub label: String,
    pub number: usize,
    pub number_x: f64,
    pub number_y: Option<usize>,
}

pub(in crate::telemetry_dashboard) fn layout(
    mut events: Vec<(f64, String)>,
    start: f64,
    end: f64,
    width: f64,
) -> Vec<Mark> {
    if !start.is_finite() || !end.is_finite() || end <= start || !width.is_finite() || width < 64.0
    {
        return Vec::new();
    }
    events.retain(|(t, label)| (start..=end).contains(t) && !label.trim().is_empty());
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    // For coincident events keep every entry in the list. Leave an index off
    // the plot when all annotation rows are occupied at that position.
    let mut next = [0.0; 4];
    events
        .into_iter()
        .enumerate()
        .map(|(i, (seconds, label))| {
            let x = (seconds - start) / (end - start) * width;
            let number_x = x.clamp(16.0, width - 16.0);
            let number_y = next.iter().position(|&free| number_x >= free).map(|row| {
                next[row] = number_x + 36.0;
                15 + row * 18
            });
            Mark {
                x,
                seconds,
                label,
                number: i + 1,
                number_x,
                number_y,
            }
        })
        .collect()
}

pub(in crate::telemetry_dashboard) fn captions(marks: &[Mark]) -> Element {
    if marks.is_empty() {
        return rsx! {};
    }
    rsx! {
        ol { "data-review-markers": "", aria_label: "Chart events",
            for (mark_key, mark) in list_keys::keyed(marks, |m| m.number.to_string()) {
                li { key: "{mark_key}", "{mark.seconds:.2} s · {mark.label}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_and_dense_labels_stay_inside_the_plot_and_keep_every_event() {
        let events = [
            (5.0, "End of the recorded time window"),
            (0.0, "First"),
            (0.0, "Second"),
            (0.0, "Third"),
            (0.0, "Fourth"),
            (0.0, "Fifth"),
            (6.0, "Out of range"),
            (0.0, ""),
            (f64::NAN, "Invalid"),
        ]
        .map(|(t, label)| (t, label.to_string()));
        let placed = layout(events.to_vec(), 0.0, 5.0, 600.0);
        assert_eq!(placed.len(), 6);
        assert_eq!(placed[0].x, 0.0);
        assert_eq!(placed[5].x, 600.0);
        assert!(placed.iter().all(|m| (16.0..=584.0).contains(&m.number_x)));
        assert_eq!(placed[4].number_y, None);
        assert!(placed[5].number_y.is_some());
        assert_eq!(placed[5].label, events[0].1);
        assert!(layout(events.to_vec(), 1.0, 1.0, 600.0).is_empty());
    }
}
