//! The mode profiles this device's station serves with a recorded mode, as a
//! Ground Station serves them (GroundStation26 `station_mode::profile`;
//! `/api/station_mode` `mode_profile`, `/api/station-modes`
//! `modes[].profile`). The station side owns these facts: the dashboard reads
//! only the served profile. A test keeps them equal to the backend's contract
//! fixture.
use serde_json::{Value, json};

/// Every section's operator label, as the station serves them
/// (`section_labels`; GroundStation26 `ControlSection::label`).
const SECTION_LABELS: [(&str, &str); 9] = [
    ("safety", "Safety / Abort"),
    ("ground_test", "Ground test"),
    ("fill_system", "Fill system"),
    ("sequences", "Launch"),
    ("flight_computer", "FC"),
    ("av_bay", "AV bay"),
    ("recovery", "Recovery"),
    ("testing", "Testing"),
    ("other", "Other"),
];

fn label_of(section: &str) -> &'static str {
    SECTION_LABELS
        .iter()
        .find(|(id, _)| *id == section)
        .map_or("Other", |(_, label)| label)
}

fn sections(list: &[(&str, bool)]) -> Value {
    Value::Array(
        list.iter()
            .map(|(section, open)| {
                json!({"section": section, "label": label_of(section), "open": open})
            })
            .collect(),
    )
}

fn section_labels() -> Value {
    Value::Array(
        SECTION_LABELS
            .iter()
            .map(|(section, label)| json!({"section": section, "label": label}))
            .collect(),
    )
}

/// The profile of a recorded mode id; `None` for an id no station serves.
pub(super) fn profile(mode_id: &str) -> Option<Value> {
    let (label, order, ground_test, settings): (&str, &[(&str, bool)], &str, &[&str]) =
        match mode_id {
            "normal" => (
                "Normal",
                &[
                    ("sequences", true),
                    ("flight_computer", true),
                    ("fill_system", true),
                    ("av_bay", true),
                    ("recovery", true),
                    ("testing", false),
                ],
                "never",
                &[],
            ),
            "hitl" => (
                "HITL",
                &[
                    ("sequences", true),
                    ("fill_system", true),
                    ("flight_computer", true),
                    ("av_bay", true),
                    ("recovery", true),
                    ("testing", true),
                ],
                "with_replay",
                &["hitl_replay"],
            ),
            "test_fire" => (
                "Test fire",
                &[
                    ("sequences", true),
                    ("fill_system", true),
                    ("recovery", true),
                    ("flight_computer", false),
                    ("av_bay", false),
                    ("testing", false),
                ],
                "never",
                &[],
            ),
            "testing" => (
                "Testing",
                &[
                    ("testing", true),
                    ("sequences", true),
                    ("flight_computer", true),
                    ("fill_system", true),
                    ("av_bay", true),
                    ("recovery", true),
                ],
                "never",
                &[],
            ),
            "integrated_ground_test" => (
                "Integrated ground test",
                &[
                    ("ground_test", true),
                    ("sequences", true),
                    ("fill_system", true),
                    ("flight_computer", true),
                    ("av_bay", true),
                    ("recovery", true),
                    ("testing", false),
                ],
                "always",
                &["mock_wet_dress"],
            ),
            _ => return None,
        };
    let switch_note = (mode_id == "integrated_ground_test").then_some(
        "Integrated ground test: a real fill and motor fire on the stand while the FC flies a simulated flight (a recorded one, or the stand's thrust). Every view shows a red SIMULATED FLIGHT DATA banner; the recovery pyros fire at the deployment events (an administrator types LIVE PYRO to enter the ground test).",
    );
    Some(json!({
        "label": label,
        "action_sections": sections(order),
        "section_labels": section_labels(),
        "ground_test": ground_test,
        "ground_test_settings": settings,
        "primary_interlocks": mode_id == "hitl",
        "switch_note": switch_note,
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_profile_equals_what_the_backend_serves() {
        let snapshot = crate::backend_contract::fixture("station-modes/snapshot");
        let modes = snapshot["modes"].as_array().unwrap();
        assert!(!modes.is_empty());
        for mode in modes {
            let id = mode["id"].as_str().unwrap();
            assert_eq!(super::profile(id).as_ref(), Some(&mode["profile"]), "{id}");
        }
        assert_eq!(super::profile("no_such_mode"), None);
    }
}
