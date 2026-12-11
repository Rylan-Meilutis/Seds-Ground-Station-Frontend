// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! Builds the pages from what FlightForge describes. What this app does not know is named, never guessed.

use serde_json::Value;

use crate::api::{Description, Field, Graph, Input, Kind, MotorDetails, Run, Type};

/// The form of `system.describe` that this app can read.
pub const FORMAT: u64 = 1;
/// Parts that this app uses, as in `capabilities`, with a name for the user.
const USED: [(&str, &str); 5] = [
    ("runs", "single runs"),
    ("sweeps", "comparing values"),
    ("ranges", "ranges"),
    ("conditions", "place and weather kept with a run"),
    ("export", "export"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Section<'a> {
    pub label: &'a str,
    pub advanced: bool,
    pub items: Vec<Item<'a>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item<'a> {
    pub input: &'a Input,
    pub field: &'a Field,
}

impl Item<'_> {
    /// Instead of an entry field.
    pub fn notice(&self) -> Option<&'static str> {
        (!can_enter(self.input)).then_some("Needs a newer app. The motor's own value is used.")
    }
}

pub fn can_enter(input: &Input) -> bool {
    matches!(input.kind, Type::Number | Type::Choice | Type::Switch)
}

/// The inputs of this motor for this kind of run, in FlightForge's order. Inputs of an unknown group come last, under "More".
pub fn sections<'a>(
    about: &'a Description,
    motor: &'a MotorDetails,
    kind: &str,
) -> Vec<Section<'a>> {
    let items = |here: &dyn Fn(&str) -> bool| -> Vec<Item<'a>> {
        let inputs = about
            .inputs
            .iter()
            .filter(|i| here(&i.group) && i.kinds.iter().any(|k| k == kind));
        inputs
            .filter_map(|input| {
                Some(Item {
                    input,
                    field: motor.fields.iter().find(|f| f.name == input.name)?,
                })
            })
            .collect()
    };
    let mut all: Vec<Section> = about
        .groups
        .iter()
        .map(|g| Section {
            label: &g.label,
            advanced: g.advanced,
            items: items(&|id| id == g.id),
        })
        .collect();
    let rest = items(&|id| about.groups.iter().all(|g| g.id != id));
    all.push(Section {
        label: "More",
        advanced: false,
        items: rest,
    });
    all.retain(|s| !s.items.is_empty());
    all
}

/// The value to send for a text. None: it is not allowed.
pub fn value(input: &Input, text: &str) -> Option<Value> {
    let text = text.trim();
    let chosen = |list: &[crate::api::Choice]| {
        list.iter()
            .find(|c| {
                c.value
                    .as_str()
                    .map_or_else(|| c.value.to_string() == text, |v| v == text)
            })
            .map(|c| c.value.clone())
    };
    match input.kind {
        Type::Number => chosen(&input.words).or_else(|| number(text).map(Value::from)),
        Type::Choice => chosen(&input.choices),
        Type::Switch => text.parse::<bool>().ok().map(Value::from),
        Type::Axes | Type::Unknown => None,
    }
}

pub fn number(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|x: &f64| x.is_finite())
}

/// What is wrong with a text, as far as it can be seen without FlightForge, which has the last word.
pub fn wrong(item: &Item, text: &str) -> Option<String> {
    let Some(value) = value(item.input, text) else {
        return Some(
            if item.input.kind == Type::Number {
                "Enter a number."
            } else {
                "Choose one of the values."
            }
            .into(),
        );
    };
    let (x, unit) = (value.as_f64()?, &item.input.unit);
    match (item.field.min, item.field.max) {
        (Some(min), Some(max)) if x < min || x > max => Some(
            format!("Enter {min} to {max} {unit}")
                .trim_end()
                .to_string()
                + ".",
        ),
        _ => None,
    }
}

/// Why this kind of run cannot be started here. None: it can.
pub fn refused(kind: &Kind) -> Option<String> {
    let unknown = |o: &&Input| o.required && o.kind == Type::Unknown;
    if let Some(option) = kind.options.iter().find(unknown) {
        return Some(format!(
            "\"{}\" needs a newer app, because of \"{}\".",
            kind.label, option.label
        ));
    }
    let not_built = kind.measured || kind.options.iter().any(|o| o.required);
    not_built.then(|| format!("This app cannot start \"{}\" yet.", kind.label))
}

/// Graphs of a kind that this app can draw.
pub fn graphs<'a>(about: &'a Description, kind: &str) -> Vec<&'a Graph> {
    of_kind(about, kind).filter(|g| g.kind == "lines").collect()
}

fn of_kind<'a>(about: &'a Description, kind: &str) -> impl Iterator<Item = &'a Graph> {
    let ids = about
        .kinds
        .iter()
        .find(|k| k.id == kind)
        .map(|k| k.graphs.as_slice())
        .unwrap_or_default();
    ids.iter()
        .filter_map(|id| about.graphs.iter().find(|g| g.id == *id))
}

/// What is missing on either side, in plain sentences.
pub fn missing(about: &Description, capabilities: &[String], kind: &str) -> Vec<String> {
    let mut all: Vec<String> = USED
        .iter()
        .filter(|(id, _)| !capabilities.iter().any(|c| c == id))
        .map(|(_, name)| {
            format!("This FlightForge has no {name}. A newer FlightForge may have it.")
        })
        .collect();
    all.extend(about.kinds.iter().filter_map(refused));
    all.extend(
        of_kind(about, kind)
            .filter(|g| g.kind != "lines")
            .map(|g| format!("The graph \"{}\" needs a newer app.", g.label)),
    );
    all
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub text: String,
    pub key: bool,
}

/// All results of a run: in FlightForge's order, then those that it does not describe.
pub fn results(about: &Description, run: &Run) -> Vec<Row> {
    let row = |label: &str, value: Option<f64>, unit: &str, digits: Option<usize>, key| {
        let text = match (value, digits) {
            (None, _) => "No result".to_string(),
            (Some(x), Some(digits)) => format!("{x:.digits$} {unit}"),
            (Some(x), None) => format!("{x} {unit}"),
        };
        Row {
            label: label.into(),
            text: text.trim_end().into(),
            key,
        }
    };
    let known = about.outputs.iter().filter_map(|o| {
        let figure = run.results.get(&o.name)?;
        // Digits belong to the described unit. In another one they could round everything away.
        let digits = (figure.unit == o.unit).then_some(o.digits);
        Some(row(&o.label, figure.value, &figure.unit, digits, o.key))
    });
    let other = run
        .results
        .iter()
        .filter(|(name, _)| about.outputs.iter().all(|o| o.name != **name))
        .map(|(name, f)| {
            row(
                f.label.as_deref().unwrap_or(name),
                f.value,
                &f.unit,
                None,
                false,
            )
        });
    known.chain(other).collect()
}
