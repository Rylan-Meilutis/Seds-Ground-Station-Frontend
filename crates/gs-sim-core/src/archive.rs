// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! Archive rows and the public result projection. A viewer never needs saved inputs.
use crate::api::{Figure, Problem};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Deserialize)]
pub struct RunRow {
    pub run: String,
    pub name: String,
    pub kind: String,
    pub state: String,
    pub created: String,
    pub pinned: bool,
}

impl RunRow {
    pub fn in_queue(&self) -> bool {
        matches!(
            self.state.as_str(),
            "queued" | "waiting" | "running" | "cancelling"
        )
    }

    pub fn state_label(&self) -> String {
        let name = self.state.replace('_', " ");
        let mut chars = name.chars();
        chars
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .chain(chars)
            .collect()
    }

    pub fn caption(&self) -> String {
        format!("{} · {}", self.name, self.run)
    }
}

#[derive(Clone, Default, Deserialize)]
pub struct RunList {
    pub runs: Vec<RunRow>,
    pub cursor: Option<String>,
}

impl RunList {
    /// Jobs can move between pages while the list is open. Update the original row by id.
    pub fn append(&mut self, page: Self) -> Result<(), String> {
        if self.cursor.is_some() && page.cursor == self.cursor {
            return Err("The station returned the same page again.".into());
        }
        for row in page.runs {
            if let Some(old) = self.runs.iter_mut().find(|old| old.run == row.run) {
                *old = row;
            } else {
                self.runs.push(row);
            }
        }
        self.cursor = page.cursor;
        Ok(())
    }
}

#[derive(Deserialize)]
pub struct PublicResult {
    pub run: String,
    pub results: BTreeMap<String, Figure>,
    pub messages: Vec<Problem>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str) -> RunRow {
        RunRow {
            run: id.into(),
            name: "Sample run".into(),
            kind: "example".into(),
            state: "queued".into(),
            created: "Monday".into(),
            pinned: false,
        }
    }

    #[test]
    fn paging_updates_by_run_id_when_display_names_repeat() {
        let mut list = RunList {
            runs: vec![row("r-left")],
            cursor: Some("next".into()),
        };
        let mut updated = row("r-left");
        updated.state = "finished".into();
        list.append(RunList {
            runs: vec![updated, row("r-right")],
            cursor: None,
        })
        .unwrap();
        assert_eq!(list.runs.len(), 2);
        assert!(!list.runs[0].in_queue());
        assert!(list.runs[1].in_queue());
        assert_ne!(list.runs[0].caption(), list.runs[1].caption());
        assert!(list.cursor.is_none());
    }

    #[test]
    fn repeated_cursor_keeps_the_original_rows() {
        let mut list = RunList {
            runs: vec![row("r-left")],
            cursor: Some("next".into()),
        };
        let duplicate = RunList {
            runs: vec![row("r-right")],
            cursor: Some("next".into()),
        };
        assert!(list.append(duplicate).is_err());
        assert_eq!(list.runs.len(), 1);
        assert_eq!(list.runs[0].run, "r-left");
    }
}
