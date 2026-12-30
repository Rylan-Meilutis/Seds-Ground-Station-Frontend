//! The fill cutoff source choices (`GET /api/fill_targets` `fill_source_choices`).
//!
//! The station lists each source with its label, and disables one with its
//! reason while it must not be chosen (for example a source the station rules
//! out while the tank is filled). Its labels win over the app's and the settings list's; a disabled
//! source stays in the list, not choosable, with the reason in its label.
use super::super::form_controls::SelectOption;
use serde_json::Value;

fn text(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// Applies the station's choices to `options` (matched by value; a value the
/// app does not offer is not added). Returns each source's note, by value.
pub(super) fn apply(raw: &Value, options: &mut [SelectOption]) -> Vec<(String, String)> {
    let Some(rows) = raw.get("fill_source_choices").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut notes = Vec::new();
    for option in options.iter_mut() {
        let Some(row) = rows
            .iter()
            .find(|row| row.get("value").and_then(Value::as_str) == Some(option.value.as_str()))
        else {
            continue;
        };
        let label = text(&row["label"]).unwrap_or(&option.label).to_owned();
        let disabled = row["disabled"].as_bool() == Some(true);
        option.label = match text(&row["reason"]).filter(|_| disabled) {
            Some(reason) => format!("{label} — {reason}"),
            None => label,
        };
        option.disabled = disabled;
        if let Some(note) = text(&row["note"]) {
            notes.push((option.value.clone(), note.to_owned()));
        }
    }
    notes
}

/// The station lists `value` as not choosable now.
pub(super) fn refused(raw: &Value, value: &str) -> bool {
    raw.get("fill_source_choices")
        .and_then(Value::as_array)
        .is_some_and(|rows| {
            rows.iter().any(|row| {
                row.get("value").and_then(Value::as_str) == Some(value)
                    && row["disabled"].as_bool() == Some(true)
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn options() -> Vec<SelectOption> {
        vec![
            SelectOption::new("kg50", "app 50"),
            SelectOption::new("kg1000_absolute", "app 1000"),
        ]
    }

    #[test]
    fn the_stations_labels_win_and_a_disabled_source_says_why() {
        let mut list = options();
        let notes = apply(
            &json!({"fill_source":"kg50","fill_source_choices":[
                {"value":"kg50","label":"50 kg loadcell (signed calibrated value)","disabled":false,"reason":null},
                {"value":"kg1000_absolute","label":"1000 kg loadcell (absolute calibrated value)","disabled":true,
                 "reason":"The tank may hold nitrous.",
                 "note":"Start fill is refused with this source; the 8.9 kg limit always reads the 50 kg cell."},
                {"value":"other","label":"Not offered here","disabled":false,"reason":null}]}),
            &mut list,
        );
        assert_eq!(
            list,
            vec![
                SelectOption::new("kg50", "50 kg loadcell (signed calibrated value)"),
                SelectOption::new(
                    "kg1000_absolute",
                    "1000 kg loadcell (absolute calibrated value) — The tank may hold nitrous."
                )
                .disabled(true),
            ]
        );
        assert_eq!(
            notes,
            vec![(
                "kg1000_absolute".into(),
                "Start fill is refused with this source; the 8.9 kg limit always reads the 50 kg cell."
                    .into()
            )]
        );
    }

    #[test]
    fn a_station_without_choices_changes_nothing() {
        let mut list = options();
        assert!(apply(&json!({"fill_source":"kg50"}), &mut list).is_empty());
        assert_eq!(list, options());
        // Enabled again: no reason in the label, choosable.
        let mut list = options();
        apply(
            &json!({"fill_source_choices":[{"value":"kg1000_absolute","label":"","disabled":false,"reason":"stale"}]}),
            &mut list,
        );
        assert_eq!(list, options());
        assert!(!refused(&json!({}), "kg1000_absolute"));
        assert!(refused(
            &json!({"fill_source_choices":[{"value":"kg1000_absolute","disabled":true}]}),
            "kg1000_absolute"
        ));
    }
}
