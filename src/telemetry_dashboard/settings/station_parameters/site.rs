//! Descriptions of shared, non-operational station preferences. The reserved
//! namespace never enters the legacy equipment editor or its write payload.
use super::{Draft, List, Parameter, SupplyWarning, check, format_value};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

mod view;
pub(super) use view::SitePreferences;

#[derive(Deserialize)]
pub(super) struct WireList {
    #[serde(default)]
    version: u32,
    revision: Option<u64>,
    schema_revision: Option<Value>,
    schema_error: Option<Value>,
    #[serde(default)]
    parameters: Vec<Value>,
    #[serde(default)]
    warnings: Vec<SupplyWarning>,
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
pub(super) struct Choice {
    value: f64,
    label: String,
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
pub(super) struct Preference {
    #[serde(flatten)]
    parameter: Parameter,
    #[serde(default)]
    choices: Vec<Choice>,
    control: Option<String>,
    #[serde(default, alias = "read_only_reason", alias = "reason")]
    disabled_reason: Option<String>,
    saved_value_error: Option<String>,
}

impl Preference {
    fn well_defined(&self) -> bool {
        let p = &self.parameter;
        let kind = matches!(p.kind.as_str(), "number" | "integer");
        let values = [p.default, p.value];
        let range = p.min <= p.max && values.iter().all(|v| self.accepts_number(*v));
        let unique = self.choices.iter().enumerate().all(|(idx, choice)| {
            !choice.label.trim().is_empty()
                && self.accepts_number(choice.value)
                && !self.choices[..idx]
                    .iter()
                    .any(|previous| previous.value == choice.value)
        });
        let control = match self.control.as_deref() {
            None => true,
            Some("choice") => !self.choices.is_empty(),
            Some("boolean") => {
                p.kind == "integer"
                    && p.min == 0.0
                    && p.max == 1.0
                    && p.step == Some(1.0)
                    && self.choices.len() == 2
                    && self
                        .choices
                        .iter()
                        .all(|c| c.value == 0.0 || c.value == 1.0)
            }
            _ => false,
        };
        kind && range
            && unique
            && control
            && !p.label.trim().is_empty()
            && p.step.is_none_or(|step| step.is_finite() && step > 0.0)
            && values.iter().all(|v| self.allowed_choice(*v))
    }

    fn accepts_number(&self, value: f64) -> bool {
        let p = &self.parameter;
        value.is_finite()
            && value >= p.min
            && value <= p.max
            && (p.kind != "integer" || value.fract() == 0.0)
    }

    fn allowed_choice(&self, value: f64) -> bool {
        self.choices.is_empty() || self.choices.iter().any(|choice| choice.value == value)
    }

    fn chosen(&self, text: &str) -> Result<f64, String> {
        let value = check(&self.parameter, text)?;
        if !self.allowed_choice(value) {
            return Err(format!("Choose an option for {}.", self.parameter.label));
        }
        Ok(value)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Catalog {
    revision: Option<u64>,
    schema: Option<String>,
    problem: Option<String>,
    rows: Vec<Preference>,
}

fn reason(value: &Value) -> Option<&str> {
    value
        .as_str()
        .or_else(|| {
            ["message", "reason", "error"]
                .into_iter()
                .find_map(|field| value.get(field).and_then(Value::as_str))
        })
        .filter(|text| !text.trim().is_empty())
}

impl TryFrom<WireList> for List {
    type Error = serde_json::Error;

    fn try_from(wire: WireList) -> Result<Self, Self::Error> {
        let schema = wire
            .schema_revision
            .as_ref()
            .and_then(Value::as_str)
            .filter(|id| !id.trim().is_empty())
            .map(str::to_owned);
        let mut site = Catalog {
            revision: wire.revision,
            schema,
            problem: wire.schema_error.as_ref().map(|value| {
                reason(value)
                    .unwrap_or("The station could not load its preferences.")
                    .to_owned()
            }),
            rows: Vec::new(),
        };
        let mut legacy = Vec::new();
        let mut seen = BTreeSet::new();
        for row in wire.parameters {
            let id = row.get("id").and_then(Value::as_str).unwrap_or("");
            if !id.starts_with("site.") {
                legacy.push(serde_json::from_value(row)?);
                continue;
            }
            if !seen.insert(id.to_owned()) || id.len() == "site.".len() {
                site.problem.get_or_insert_with(|| {
                    "The station sent conflicting preference descriptions.".into()
                });
                continue;
            }
            match serde_json::from_value::<Preference>(row) {
                Ok(item) => {
                    if !item.well_defined() {
                        site.problem.get_or_insert_with(|| {
                            "The station sent an unsupported preference description.".into()
                        });
                    }
                    site.rows.push(item);
                }
                Err(_) => {
                    site.problem.get_or_insert_with(|| {
                        "The station sent an incomplete preference description.".into()
                    });
                }
            }
        }
        if wire.version != 1 && (site.schema.is_some() || !site.rows.is_empty()) {
            site.problem.get_or_insert_with(|| {
                "This app cannot edit this station's preference format.".into()
            });
        }
        Ok(List {
            version: wire.version,
            revision: wire.revision.unwrap_or_default(),
            parameters: legacy,
            warnings: wire.warnings,
            site,
        })
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
struct Update {
    expected_revision: u64,
    expected_schema_revision: String,
    values: BTreeMap<String, Option<f64>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Edits {
    base: Option<(u64, String)>,
    values: BTreeMap<String, Draft>,
}

impl Catalog {
    fn confirms(&self, update: &Update) -> bool {
        self.blocked().is_none()
            && self.schema.as_deref() == Some(&update.expected_schema_revision)
            && self
                .revision
                .is_some_and(|revision| revision >= update.expected_revision)
            && update.values.iter().all(|(id, value)| {
                self.rows
                    .iter()
                    .find(|row| row.parameter.id == *id)
                    .is_some_and(|row| match value {
                        Some(value) => row.parameter.value == *value,
                        None => {
                            !row.parameter.configured
                                && row.parameter.value == row.parameter.default
                        }
                    })
            })
    }

    pub(super) fn mark_stale(&mut self, error: &str) -> bool {
        if (self.rows.is_empty() && self.schema.is_none()) || self.problem.is_some() {
            return false;
        }
        self.problem = Some(format!(
            "Could not refresh station preferences. {}",
            super::super::igt::refusal(error)
        ));
        true
    }

    fn stamp(&self) -> Option<(u64, String)> {
        Some((self.revision?, self.schema.clone()?))
    }

    fn blocked(&self) -> Option<&str> {
        self.problem.as_deref().or_else(|| {
            (self.revision.is_none() || self.schema.is_none()).then_some("Reload before editing.")
        })
    }

    fn rows_in(&self, section: &str) -> Vec<&Preference> {
        self.rows
            .iter()
            .filter(|row| row.parameter.section == section)
            .collect()
    }

    pub(super) fn visible(&self, section: &str) -> bool {
        !self.rows_in(section).is_empty()
            || (section == "network"
                && (self.problem.is_some() || (self.rows.is_empty() && self.schema.is_some())))
    }
}

impl Edits {
    fn edit(&mut self, catalog: &Catalog, id: &str, draft: Draft) {
        if self.values.is_empty() {
            self.base = catalog.stamp();
        }
        self.values.insert(id.to_owned(), draft);
    }

    fn update(&self, catalog: &Catalog, section: &str) -> Result<Option<Update>, String> {
        if self.values.is_empty() {
            return Ok(None);
        }
        if let Some(reason) = catalog.blocked() {
            return Err(reason.to_owned());
        }
        let stamp = catalog
            .stamp()
            .filter(|stamp| self.base.as_ref() == Some(stamp))
            .ok_or("Settings changed. Reload.")?;
        let rows = catalog.rows_in(section);
        let mut values = BTreeMap::new();
        for (id, draft) in &self.values {
            let row = rows
                .iter()
                .find(|row| &row.parameter.id == id)
                .ok_or("This preference is no longer listed. Reload to check again.")?;
            let p = &row.parameter;
            if !p.editable {
                return Err(row
                    .disabled_reason
                    .clone()
                    .unwrap_or_else(|| "This account can only view this preference.".into()));
            }
            match draft {
                Draft::Text(text) => {
                    let value = row.chosen(text)?;
                    if value != p.value {
                        values.insert(id.clone(), Some(value));
                    }
                }
                Draft::Default if p.configured => {
                    values.insert(id.clone(), None);
                }
                Draft::Default => {}
            }
        }
        Ok((!values.is_empty()).then(|| Update {
            expected_revision: stamp.0,
            expected_schema_revision: stamp.1,
            values,
        }))
    }
}

fn refusal(status: u16, text: &str) -> String {
    if let Ok(json) = serde_json::from_str::<Value>(text) {
        if let Some(message) = reason(&json) {
            return message.to_owned();
        }
    } else if !text.trim().is_empty() && !text.trim_start().starts_with('<') {
        return text.trim().to_owned();
    }
    format!("The station refused the request (HTTP {status}).")
}

#[cfg(test)]
mod tests;
