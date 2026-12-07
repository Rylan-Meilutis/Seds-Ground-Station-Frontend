//! What a station mode means to this client, as the station serves it
//! (GroundStation26 `station_mode::profile`: `/api/station_mode`
//! `mode_profile`, `/api/station-modes` `modes[].profile`). The UI decides
//! presentation from these properties only; a mode id is an opaque key (the
//! remembered-section storage id, equality with the current mode). A mode the
//! station adds needs no change here. Presentation only: nothing here enables,
//! gates or sends a command.
use super::action_sections::ActionSection;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Where the integrated-ground-test presentation applies.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GroundTest {
    /// Always: the Ground test section leads, even with no control in it.
    Always,
    /// While the station reports the ground-test replay on (`igt_active`).
    WithReplay,
    /// Never (also an unknown value: nothing is shown that was not served).
    #[default]
    #[serde(other)]
    Never,
}

/// One Actions section after Safety and whether it starts open.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct SectionDefault {
    pub section: ActionSection,
    pub open: bool,
}

/// The operator label the station serves for one Actions section.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct SectionLabel {
    pub section: ActionSection,
    pub label: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct ModeProfile {
    pub label: String,
    /// Section order and default open state after Safety. A section name
    /// this client does not know reads as Other, as for a control; a
    /// malformed entry is skipped.
    #[serde(deserialize_with = "known_sections")]
    pub action_sections: Vec<SectionDefault>,
    /// The station's label for every section it may show (Safety, Ground
    /// test and Other included). Read through [`ModeProfile::section_label`];
    /// an unknown section name or a blank label is skipped.
    #[serde(deserialize_with = "known_labels")]
    pub section_labels: Vec<SectionLabel>,
    pub ground_test: GroundTest,
    /// The `/api/igt/settings` toggles the mode offers.
    pub ground_test_settings: Vec<String>,
    /// The primary enforces the operator bench interlocks and keeps their
    /// retained configuration.
    pub primary_interlocks: bool,
    /// Shown in the review before switching into the mode.
    pub switch_note: Option<String>,
}

fn known_sections<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<SectionDefault>, D::Error> {
    let raw = Vec::<Value>::deserialize(d)?;
    Ok(raw
        .into_iter()
        .filter_map(|entry| {
            let section = serde_json::from_value(entry.get("section")?.clone()).ok()?;
            let open = entry.get("open")?.as_bool()?;
            Some(SectionDefault { section, open })
        })
        .collect())
}

fn known_labels<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<SectionLabel>, D::Error> {
    let raw = Vec::<Value>::deserialize(d)?;
    Ok(raw
        .into_iter()
        .filter_map(|entry| {
            let section = serde_json::from_value(entry.get("section")?.clone()).ok()?;
            let label = entry.get("label")?.as_str()?.trim();
            (!label.is_empty()).then(|| SectionLabel {
                section,
                label: label.to_string(),
            })
        })
        .collect())
}

impl ModeProfile {
    /// The label to show for `section`: the station's, else this client's
    /// fallback ([`ActionSection::label`], for a station that serves none).
    pub fn section_label(&self, section: ActionSection) -> String {
        self.section_labels
            .iter()
            .find(|l| l.section == section)
            .map(|l| l.label.clone())
            .unwrap_or_else(|| section.label().to_string())
    }

    /// The profile a mode snapshot (`/api/station_mode`) serves for its
    /// effective mode; `None` while the mode is unknown or none was served.
    pub(crate) fn of_snapshot(snapshot: &Value) -> Option<Self> {
        snapshot["effective_mode"].as_str()?;
        Self::from_value(&snapshot["mode_profile"])
    }

    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        serde_json::from_value(value.clone()).ok()
    }

    /// The ground-test presentation applies, given the station's replay flag.
    pub(crate) fn ground_test_applies(&self, replay_active: bool) -> bool {
        match self.ground_test {
            GroundTest::Always => true,
            GroundTest::WithReplay => replay_active,
            GroundTest::Never => false,
        }
    }

    pub(crate) fn offers_setting(&self, key: &str) -> bool {
        self.ground_test_settings.iter().any(|s| s == key)
    }
}

/// The profile the station serves for `effective_mode` now (`None` while
/// unknown).
pub(crate) fn current() -> Option<ModeProfile> {
    ModeProfile::of_snapshot(&super::station_mode::current_snapshot())
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// The profile the backend serves for `mode_id`
    /// (contract fixture `station-modes/snapshot`).
    pub(crate) fn served(mode_id: &str) -> ModeProfile {
        ModeProfile::from_value(&served_value(mode_id))
            .unwrap_or_else(|| panic!("no served profile for {mode_id}"))
    }

    pub(crate) fn served_value(mode_id: &str) -> Value {
        let snapshot = crate::backend_contract::fixture("station-modes/snapshot");
        snapshot["modes"]
            .as_array()
            .and_then(|modes| modes.iter().find(|m| m["id"] == mode_id))
            .map(|m| m["profile"].clone())
            .unwrap_or_else(|| panic!("the backend serves no mode {mode_id}"))
    }

    /// A `/api/station_mode` body for `mode_id` with its served profile.
    pub(crate) fn snapshot(mode_id: &str) -> Value {
        serde_json::json!({"effective_mode": mode_id, "synchronized": true,
            "mode_profile": served_value(mode_id)})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_every_served_mode_and_ignores_what_it_does_not_know() {
        for id in [
            "normal",
            "hitl",
            "test_fire",
            "testing",
            "integrated_ground_test",
        ] {
            let p = test_support::served(id);
            assert!(!p.label.is_empty() && !p.action_sections.is_empty(), "{id}");
            // Every section's label comes from the station, Safety and Other too.
            for section in ActionSection::ALL {
                assert!(
                    p.section_labels.iter().any(|l| l.section == section),
                    "{id} serves no label for {section:?}"
                );
            }
            assert_eq!(p.section_label(ActionSection::Sequences), "Launch");
            assert_eq!(p.section_label(ActionSection::FlightComputer), "FC");
            assert_eq!(p.section_label(ActionSection::Safety), "Safety / Abort");
        }
        let p = ModeProfile::from_value(&serde_json::json!({"label":"Bench","ground_test":"sometimes",
            "action_sections":[{"section":"no_such_section","open":true},{"section":"testing","open":false}]}))
        .unwrap();
        assert_eq!(p.ground_test, GroundTest::Never);
        assert_eq!(
            p.action_sections,
            vec![
                SectionDefault {
                    section: ActionSection::Other,
                    open: true
                },
                SectionDefault {
                    section: ActionSection::Testing,
                    open: false
                }
            ],
            "an unknown section name is Other, as for a control"
        );
        assert_eq!(
            p.section_label(ActionSection::Testing),
            ActionSection::Testing.label(),
            "no served label: the client's fallback"
        );
        assert_eq!(
            ModeProfile::of_snapshot(&serde_json::json!({"mode_profile":{"label":"x"}})),
            None,
            "no effective mode, no profile"
        );
    }
}
