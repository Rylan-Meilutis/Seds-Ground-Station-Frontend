//! Presentation of the station's two catalogue choices. The setup supplies
//! the effective values even when neither setting has a saved override.
use super::*;

impl Field {
    pub(super) fn is_motor(&self) -> bool {
        matches!(self.id.as_str(), "flightforge_motor" | "motor_grain")
    }

    pub(super) fn active_caption(&self) -> Option<&str> {
        self.in_use_label.as_deref().or(self.in_use.as_deref())
    }

    pub(super) fn apply_setup(&mut self, setup: &Value) {
        self.section = super::super::StationSection::Motor.key().into();
        let grain = self.id == "motor_grain";
        let (current, label) = if grain {
            (&setup["grain"], &setup["grain_label"])
        } else {
            (&setup["motor"]["name"], &setup["motor"]["label"])
        };
        let setup_text = |value: &Value| {
            value
                .as_str()
                .filter(|s| !s.trim().is_empty() && !s.chars().any(char::is_control))
                .map(str::to_owned)
        };
        self.in_use = setup_text(current);
        self.in_use_label = setup_text(label);

        // Older providers mark the default grain in its displayed caption.
        // Retain the original value as the only key sent back to the station.
        if grain {
            for choice in &mut self.options {
                if let Some(label) = choice.label.strip_suffix(" (the motor file's default)") {
                    choice.label = label.to_owned();
                    if self.default.is_none() {
                        choice.is_default = true;
                    }
                }
            }
        }
        let automatic = if grain {
            setup["grain_source"] == "motor_file_default"
        } else {
            !self.configured && self.value.is_none()
        };
        if automatic
            && self.default.is_none()
            && !self.options.iter().any(|o| o.is_default)
            && let Some(current) = &self.in_use
            && let Some(choice) = self.options.iter_mut().find(|o| &o.value == current)
        {
            choice.is_default = true;
        }
    }

    // The authenticated motor catalogue has already evaluated edit_permission
    // for this session. It need not duplicate either row in settings/access.
    // Other served controls still require their own unambiguous grant.
    pub(super) fn has_grant(&self, access: &settings_access::Known) -> bool {
        if self.is_motor() {
            self.editable
        } else {
            edit::granted(access, &self.id)
        }
    }

    fn unavailable_reason(&self, revision: Option<u64>) -> Option<&str> {
        let reason = self
            .disabled_reason
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if !self.editable {
            Some(reason.unwrap_or("You need permission to edit motor settings."))
        } else if revision.is_none() {
            Some("The station did not send a settings revision.")
        } else if self.options.is_empty() {
            Some(reason.unwrap_or("No alternatives available."))
        } else {
            None
        }
    }
}

pub(super) fn read_only_notices(rows: &[&Field], revision: Option<u64>) -> Vec<String> {
    let motor = rows.iter().filter(|row| row.is_motor());
    let reasons: Vec<_> = motor
        .clone()
        .filter_map(|row| {
            row.unavailable_reason(revision)
                .map(|why| (&row.label, why))
        })
        .collect();
    let Some((_, first)) = reasons.first() else {
        return vec![];
    };
    if reasons.len() == motor.count() && reasons.iter().all(|(_, why)| why == first) {
        return vec![first.to_string()];
    }
    reasons
        .into_iter()
        .map(|(label, why)| format!("{label} — {why}"))
        .collect()
}
