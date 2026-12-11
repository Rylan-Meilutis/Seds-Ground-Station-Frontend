// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! Worker settings from the versioned document. Draft strings use the worker's units.
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Deserialize)]
pub struct Setting {
    #[serde(default)]
    pub label: String,
    pub value: i64,
    pub min: i64,
    pub max: i64,
    #[serde(default)]
    pub unit: String,
    pub help: String,
    pub origin: String,
}

impl Setting {
    pub fn label(&self, id: &str) -> String {
        if !self.label.is_empty() {
            return self.label.clone();
        }
        let name = id.replace('_', " ");
        let mut chars = name.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect(),
            None => id.into(),
        }
    }

    pub fn parse(&self, id: &str, text: &str) -> Result<i64, String> {
        let label = self.label(id);
        let text = text.trim();
        // Unit conversion may place a value a few floating-point steps from an integer.
        let value = text
            .parse::<i64>()
            .ok()
            .or_else(|| {
                let number = text.parse::<f64>().ok()?;
                let rounded = number.round();
                let tolerance = (number.abs().max(1.0) * f64::EPSILON * 4.0).min(1e-9);
                (number.is_finite()
                    && (number - rounded).abs() <= tolerance
                    && rounded.abs() <= (1_u64 << 53) as f64)
                    .then_some(rounded as i64)
            })
            .ok_or_else(|| format!("Enter a whole setting value for {label}."))?;
        if value < self.min.max(0) || value > self.max {
            return Err(format!("{label} is outside the permitted range."));
        }
        Ok(value)
    }

    pub fn origin_label(&self) -> &str {
        match self.origin.as_str() {
            "by_hand" => "Set by hand",
            "speed_test" => "From the speed test",
            "safe" => "Safe default",
            other => other,
        }
    }
}

#[derive(Clone, Deserialize)]
pub struct Document {
    pub revision: u64,
    pub values: BTreeMap<String, Setting>,
}

impl Document {
    pub fn changes(
        &self,
        drafts: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, i64>, String> {
        let mut changes = BTreeMap::new();
        for (id, text) in drafts {
            let field = self
                .values
                .get(id)
                .ok_or_else(|| "A setting is no longer available. Reload settings.".to_owned())?;
            let value = field.parse(id, text)?;
            if value != field.value {
                changes.insert(id.clone(), value);
            }
        }
        Ok(changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> Document {
        serde_json::from_value(serde_json::json!({"revision":7,"values":{
            "samples": {"value":4,"min":1,"max":9,"unit":"items","origin":"safe","help":"Example count."},
            "keep_days": {"value":3,"min":1,"max":8,"unit":"days","origin":"safe","help":"Example retention."}
        }})).unwrap()
    }

    #[test]
    fn only_modified_settings_reach_the_save_request() {
        let doc = document();
        let mut drafts = BTreeMap::from([("samples".into(), "5".into())]);
        assert_eq!(
            doc.changes(&drafts).unwrap(),
            BTreeMap::from([("samples".into(), 5)])
        );
        drafts.insert("samples".into(), "4".into());
        assert!(doc.changes(&drafts).unwrap().is_empty());
    }

    #[test]
    fn out_of_bounds_or_fractional_values_cannot_be_saved() {
        let doc = document();
        for text in ["5.0001", "10", "-1", "", "NaN"] {
            assert!(
                doc.changes(&BTreeMap::from([("samples".into(), text.into())]))
                    .is_err()
            );
        }
    }
}
