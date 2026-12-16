//! Station-supplied saved-data plans. No request or storage side effects.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub(crate) const MAX_ITEMS: usize = 200;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Recording,
    SimRun,
    FireArchive,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Item {
    pub kind: Kind,
    pub id: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Flags {
    pub protected: bool,
    pub accepted_fire: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct DeleteRequest {
    pub items: Vec<Item>,
    pub protected: bool,
    pub accepted_fire: bool,
}

impl DeleteRequest {
    pub fn new(items: Vec<Item>, flags: Flags) -> Result<Self, String> {
        let mut remaining = selected_ids(&items)?;
        let unique = items
            .iter()
            .filter(|item| remaining.remove(&(item.kind, item.id.as_str())));
        Ok(Self {
            items: unique.cloned().collect(),
            protected: flags.protected,
            accepted_fire: flags.accepted_fire,
        })
    }
}

fn selected_ids(items: &[Item]) -> Result<BTreeSet<(Kind, &str)>, String> {
    if !(1..=MAX_ITEMS).contains(&items.len()) {
        return Err("Select between 1 and 200 items.".into());
    }
    let mut ids = BTreeSet::new();
    for item in items {
        if !usable_id(&item.id) {
            return Err("A selected item has no usable ID.".into());
        }
        ids.insert((item.kind, item.id.as_str()));
    }
    Ok(ids)
}

fn usable_id(id: &str) -> bool {
    !id.trim().is_empty() && !id.chars().any(char::is_control)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Need {
    Protected,
    AcceptedFire,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    WouldDelete,
    NeedsConfirmation,
    Refused,
    NotFound,
    Deleted,
    Failed,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LinkAction {
    Deleted,
    Kept,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileEntry {
    pub path: String,
    pub bytes: u64,
    pub what: String,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(deny_unknown_fields)]
pub(crate) struct Linked {
    pub kind: String,
    pub id: String,
    pub label: String,
    pub action: LinkAction,
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plan {
    pub kind: Kind,
    pub id: String,
    pub label: String,
    pub status: Status,
    pub found: bool,
    pub protected: bool,
    pub protected_reason: Option<String>,
    pub accepted_fire: bool,
    pub consequence: Option<String>,
    pub needs: Vec<Need>,
    pub refusal: Option<String>,
    pub bytes: u64,
    pub files: Vec<FileEntry>,
    pub linked: Vec<Linked>,
}

impl Plan {
    pub fn item(&self) -> Item {
        Item {
            kind: self.kind,
            id: self.id.clone(),
        }
    }

    fn validate(&self, flags: Flags, is_preview: bool) -> Result<(), String> {
        let mut missing = BTreeSet::new();
        if (!self.protected && self.protected_reason.is_some())
            || (!self.accepted_fire && self.consequence.is_some())
        {
            return Err("The station returned a warning without its confirmation flag.".into());
        }
        if self.protected {
            if !has_text(&self.protected_reason) {
                return Err("The station omitted the protection reason.".into());
            }
            if !flags.protected {
                missing.insert(Need::Protected);
            }
        }
        if self.accepted_fire {
            if !has_text(&self.consequence) {
                return Err(
                    "The station omitted the consequence of deleting an accepted fire.".into(),
                );
            }
            if !flags.accepted_fire {
                missing.insert(Need::AcceptedFire);
            }
        }
        if missing != need_set(&self.needs)? {
            return Err("The confirmation flags disagree with the station’s item details.".into());
        }
        let consistent = match self.status {
            Status::Refused => has_text(&self.refusal),
            Status::NotFound => !self.found && self.refusal.is_none(),
            Status::NeedsConfirmation => {
                self.found && !missing.is_empty() && self.refusal.is_none()
            }
            Status::WouldDelete | Status::Deleted => {
                let correct_phase = (self.status == Status::WouldDelete) == is_preview;
                correct_phase && self.found && missing.is_empty() && self.refusal.is_none()
            }
            Status::Failed => {
                !is_preview && self.found && missing.is_empty() && has_text(&self.refusal)
            }
        };
        if !consistent {
            return Err("The station returned an inconsistent item status.".into());
        }
        if !self.found && (!self.files.is_empty() || !self.linked.is_empty()) {
            return Err("A missing item has a file or linked item in its plan.".into());
        }

        let mut paths = BTreeSet::new();
        for file in &self.files {
            if !relative_file(&file.path) || !paths.insert(file.path.as_str()) {
                return Err("The station returned an invalid or repeated file name.".into());
            }
            if !matches!(
                file.what.as_str(),
                "recording"
                    | "manifest"
                    | "burn_report"
                    | "csv"
                    | "board_sd"
                    | "attachment"
                    | "fire_record"
                    | "trace"
                    | "sim_run"
                    | "file"
            ) {
                return Err("The station returned an unknown file type.".into());
            }
        }
        if byte_sum(self.files.iter().map(|f| f.bytes))? != self.bytes {
            return Err("The item size does not match its listed files.".into());
        }
        let mut links = BTreeSet::new();
        for link in &self.linked {
            if !matches!(
                link.kind.as_str(),
                "csv"
                    | "burn_report"
                    | "board_sd"
                    | "attachment"
                    | "fire_archive"
                    | "capture"
                    | "seed"
            ) || !usable_id(&link.id)
                || !links.insert((link.kind.as_str(), link.id.as_str()))
            {
                return Err("The station returned an unknown or repeated linked item.".into());
            }
        }
        Ok(())
    }

    fn same_effect(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.id == other.id
            && self.label == other.label
            && self.found == other.found
            && self.protected == other.protected
            && self.protected_reason == other.protected_reason
            && self.accepted_fire == other.accepted_fire
            && self.consequence == other.consequence
            && self.refusal == other.refusal
            && (self.status == other.status
                || (self.status == Status::NeedsConfirmation
                    && other.status == Status::WouldDelete))
            && other.needs.iter().all(|need| self.needs.contains(need))
            && self.bytes == other.bytes
            && self.files.iter().collect::<BTreeSet<_>>() == other.files.iter().collect()
            && self.linked.iter().collect::<BTreeSet<_>>() == other.linked.iter().collect()
    }
}

fn has_text(value: &Option<String>) -> bool {
    value.as_deref().is_some_and(|s| !s.trim().is_empty())
}

fn relative_file(path: &str) -> bool {
    usable_id(path)
        && !(path.as_bytes().get(1) == Some(&b':') && path.as_bytes()[0].is_ascii_alphabetic())
        && path
            .split(['/', '\\'])
            .all(|part| !matches!(part, "" | "." | ".."))
}

fn need_set(needs: &[Need]) -> Result<BTreeSet<Need>, String> {
    let set: BTreeSet<_> = needs.iter().copied().collect();
    if set.len() != needs.len() {
        return Err("The station repeated a confirmation requirement.".into());
    }
    Ok(set)
}

fn byte_sum(mut bytes: impl Iterator<Item = u64>) -> Result<u64, String> {
    bytes
        .try_fold(0_u64, u64::checked_add)
        .ok_or_else(|| "The reported size exceeds the supported range.".into())
}

fn validate_rows(
    rows: &[Plan],
    selected: &[Item],
    flags: Flags,
    is_preview: bool,
) -> Result<(), String> {
    let mut remaining = selected_ids(selected)?;
    for row in rows {
        if !remaining.remove(&(row.kind, row.id.as_str())) {
            return Err("The station returned an unexpected or repeated item.".into());
        }
        row.validate(flags, is_preview)?;
    }
    if !remaining.is_empty() {
        return Err("The station did not return every selected item.".into());
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Preview {
    pub items: Vec<Plan>,
    pub would_delete: usize,
    pub total_bytes: u64,
    pub needs: Vec<Need>,
}

impl Preview {
    pub fn validate(&self, selected: &[Item], flags: Flags) -> Result<(), String> {
        validate_rows(&self.items, selected, flags, true)?;
        let ready = self
            .items
            .iter()
            .filter(|p| p.status == Status::WouldDelete);
        if self.would_delete != ready.clone().count()
            || self.total_bytes != byte_sum(ready.map(|p| p.bytes))?
        {
            return Err("The preview totals disagree with the items ready to delete.".into());
        }
        let missing: BTreeSet<_> = self
            .items
            .iter()
            .flat_map(|p| p.needs.iter().copied())
            .collect();
        if missing != need_set(&self.needs)? {
            return Err("The preview does not list the same confirmations as its items.".into());
        }
        Ok(())
    }

    /// Compare two validated previews. Flags can clear a need and move its bytes
    /// into the eligible subtotal. All effects, including response order, stay bound.
    pub fn same_plan(&self, updated: &Self) -> bool {
        self.items.len() == updated.items.len()
            && self
                .items
                .iter()
                .zip(&updated.items)
                .all(|(left, right)| left.same_effect(right))
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeleteResult {
    pub results: Vec<Plan>,
    pub deleted: usize,
    pub not_deleted: usize,
    pub bytes_freed: u64,
}

impl DeleteResult {
    pub fn validate(&self, selected: &[Item], flags: Flags) -> Result<(), String> {
        validate_rows(&self.results, selected, flags, false)?;
        let removed = self.results.iter().filter(|p| p.status == Status::Deleted);
        let count = removed.clone().count();
        if self.deleted != count
            || self.not_deleted != self.results.len() - count
            || self.bytes_freed != byte_sum(removed.map(|p| p.bytes))?
        {
            return Err("The deletion totals disagree with the individual results.".into());
        }
        Ok(())
    }

    /// Use only after the result has been validated for this request.
    pub fn deleted_items(&self) -> Vec<Item> {
        self.results
            .iter()
            .filter(|p| p.status == Status::Deleted)
            .map(Plan::item)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn item(kind: Kind, id: &str) -> Item {
        Item {
            kind,
            id: id.to_owned(),
        }
    }

    fn row(id: &str) -> Value {
        json!({
            "kind":"recording","id":id,"label":"Example","status":"would_delete",
            "found":true,"protected":false,"protected_reason":null,"accepted_fire":false,
            "consequence":null,"needs":[],"refusal":null,"bytes":3,
            "files":[{"path":"saved/example.txt","what":"file","bytes":3}],
            "linked":[{"kind":"capture","id":"source-a","label":"Source","action":"kept","note":"Source stays."}]
        })
    }

    fn protected(id: &str) -> Value {
        let mut r = row(id);
        r["status"] = json!("needs_confirmation");
        r["protected"] = json!(true);
        r["protected_reason"] = json!("An operator saved this item.");
        r["accepted_fire"] = json!(true);
        r["consequence"] = json!("The station would change its selected item.");
        r["needs"] = json!(["protected", "accepted_fire"]);
        r
    }

    fn preview(rows: Vec<Value>, count: usize, bytes: u64, needs: &[&str]) -> Preview {
        serde_json::from_value(json!({
            "items":rows,"would_delete":count,"total_bytes":bytes,"needs":needs
        }))
        .unwrap()
    }

    #[test]
    fn requests_keep_first_seen_typed_ids_and_send_only_reviewed_flags() {
        let a = item(Kind::Recording, "desk-a");
        let b = item(Kind::SimRun, "desk-a");
        let c = item(Kind::FireArchive, "desk-archive");
        let flags = Flags {
            protected: true,
            accepted_fire: false,
        };
        let request =
            DeleteRequest::new(vec![a.clone(), b.clone(), a.clone(), c.clone()], flags).unwrap();
        assert_eq!(
            serde_json::to_value(request).unwrap(),
            json!({
                "items":[{"kind":"recording","id":"desk-a"},{"kind":"sim_run","id":"desk-a"},
                         {"kind":"fire_archive","id":"desk-archive"}],
                "protected":true,"accepted_fire":false
            })
        );
        assert!(DeleteRequest::new(vec![], flags).is_err());
        assert!(DeleteRequest::new(vec![a; 201], flags).is_err());
        assert!(
            DeleteRequest::new(
                (0..200)
                    .map(|n| item(Kind::Recording, &n.to_string()))
                    .collect(),
                flags
            )
            .is_ok()
        );
        assert!(DeleteRequest::new(vec![item(Kind::Recording, "  ")], flags).is_err());
        assert!(DeleteRequest::new(vec![item(Kind::Recording, "desk\nitem")], flags).is_err());
        assert!(
            serde_json::from_value::<Item>(json!({"kind":"flightforge_run","id":"desk-a"}))
                .is_err()
        );
    }

    #[test]
    fn preview_counts_only_ready_rows_and_includes_needs_even_on_refused_rows() {
        let mut refused = protected("other");
        refused["status"] = json!("refused");
        refused["refusal"] = json!("The item is busy.");
        let first = item(Kind::Recording, "first");
        let selection = [first.clone(), item(Kind::Recording, "other"), first];
        let p = preview(
            vec![row("first"), refused],
            1,
            3,
            &["accepted_fire", "protected"],
        );
        assert!(p.validate(&selection, Flags::default()).is_ok());
        let mut wrong = p.clone();
        wrong.total_bytes = 6;
        assert!(wrong.validate(&selection, Flags::default()).is_err());
        let mut wrong = p.clone();
        wrong.would_delete = 2;
        assert!(wrong.validate(&selection, Flags::default()).is_err());
        let mut wrong = p;
        wrong.needs.pop();
        assert!(wrong.validate(&selection, Flags::default()).is_err());
    }

    #[test]
    fn unknown_incomplete_or_wrong_phase_rows_cannot_authorize_a_selection() {
        let selection = [item(Kind::Recording, "a")];
        let flags = Flags::default();
        for field in [
            "kind",
            "id",
            "found",
            "protected",
            "accepted_fire",
            "needs",
            "status",
            "bytes",
            "files",
            "linked",
        ] {
            let mut value = row("a");
            value.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Plan>(value).is_err(), "{field}");
        }
        for (field, value) in [
            ("kind", json!("unknown")),
            ("status", json!("queued")),
            ("needs", json!(["unknown"])),
            ("protected", json!(1)),
            ("bytes", json!(-1)),
        ] {
            let mut r = row("a");
            r[field] = value;
            assert!(serde_json::from_value::<Plan>(r).is_err(), "{field}");
        }
        let mut bad_action = row("a");
        bad_action["linked"][0]["action"] = json!("archive");
        assert!(serde_json::from_value::<Plan>(bad_action).is_err());
        for (field, value) in [
            ("kind", json!("sim_run")),
            ("id", json!("different")),
            ("status", json!("deleted")),
            ("found", json!(false)),
            ("needs", json!(["protected"])),
            ("bytes", json!(4)),
            ("protected_reason", json!("Unflagged protection")),
        ] {
            let mut r = row("a");
            r[field] = value;
            assert!(
                preview(vec![r], 1, 3, &[])
                    .validate(&selection, flags)
                    .is_err(),
                "{field}"
            );
        }
        assert!(
            preview(vec![], 0, 0, &[])
                .validate(&selection, flags)
                .is_err()
        );
        assert!(
            preview(vec![row("a"), row("a")], 2, 6, &[])
                .validate(&selection, flags)
                .is_err()
        );
        let mut protected = protected("a");
        protected["protected_reason"] = json!(" ");
        assert!(
            preview(vec![protected], 0, 0, &["protected", "accepted_fire"])
                .validate(&selection, flags)
                .is_err()
        );
    }

    #[test]
    fn fresh_preview_compares_material_effects_and_allows_only_cleared_confirmations() {
        let selection = [item(Kind::Recording, "a")];
        let before = preview(vec![protected("a")], 0, 0, &["protected", "accepted_fire"]);
        let flags = Flags {
            protected: true,
            accepted_fire: true,
        };
        let mut r = protected("a");
        r["needs"] = json!([]);
        r["status"] = json!("would_delete");
        let after = preview(vec![r], 1, 3, &[]);
        assert!(before.validate(&selection, Flags::default()).is_ok());
        assert!(after.validate(&selection, flags).is_ok());
        assert!(after.validate(&selection, Flags::default()).is_err());
        assert!(before.same_plan(&after));
        assert!(!after.same_plan(&before));
        for mutate in [
            (|r: &mut Plan| r.label.push('!')) as fn(&mut Plan),
            |r| r.protected_reason = Some("Different reason".into()),
            |r| r.consequence = Some("Different consequence".into()),
            |r| r.files[0].path.push('x'),
            |r| r.linked[0].action = LinkAction::Deleted,
            |r| r.linked[0].note.push('!'),
            |r| {
                r.status = Status::Refused;
                r.refusal = Some("Busy".into());
            },
            |r| {
                r.files[0].bytes += 1;
                r.bytes += 1;
            },
        ] {
            let mut changed = after.clone();
            mutate(&mut changed.items[0]);
            assert!(!before.same_plan(&changed));
        }
    }

    #[test]
    fn file_accounting_checks_subtotals_and_overflow_but_allows_overlaps_across_items() {
        let a = item(Kind::Recording, "a");
        let b = item(Kind::Recording, "b");
        let flags = Flags::default();
        let both = [a.clone(), b];
        assert!(
            preview(vec![row("a"), row("b")], 2, 6, &[])
                .validate(&both, flags)
                .is_ok()
        );
        for path in ["", "/absolute", "a/../b", "C:\\root\\a"] {
            let mut r = row("a");
            r["files"][0]["path"] = json!(path);
            assert!(
                preview(vec![r], 1, 3, &[])
                    .validate(std::slice::from_ref(&a), flags)
                    .is_err()
            );
        }
        let mut duplicate = row("a");
        let file = duplicate["files"][0].clone();
        duplicate["files"].as_array_mut().unwrap().push(file);
        duplicate["bytes"] = json!(6);
        assert!(
            preview(vec![duplicate], 1, 6, &[])
                .validate(std::slice::from_ref(&a), flags)
                .is_err()
        );
        let mut huge = row("a");
        huge["bytes"] = json!(u64::MAX);
        huge["files"][0]["bytes"] = json!(u64::MAX);
        assert!(
            preview(vec![huge.clone(), row("b")], 2, 2, &[])
                .validate(&both, flags)
                .is_err()
        );
        huge["files"]
            .as_array_mut()
            .unwrap()
            .push(json!({"what":"file","path":"saved/extra","bytes":1}));
        assert!(
            preview(vec![huge], 1, u64::MAX, &[])
                .validate(&[a], flags)
                .is_err()
        );
    }

    #[test]
    fn mixed_results_keep_each_outcome_and_only_report_confirmed_deleted_ids() {
        let mut removed = row("a");
        removed["status"] = json!("deleted");
        let mut failed = row("b");
        failed["status"] = json!("failed");
        failed["refusal"] = json!("The station could not complete removal.");
        let mut refused = row("c");
        refused["status"] = json!("refused");
        refused["refusal"] = json!("Busy.");
        let mut missing = row("d");
        missing["status"] = json!("not_found");
        missing["found"] = json!(false);
        missing["files"] = json!([]);
        missing["linked"] = json!([]);
        missing["bytes"] = json!(0);
        let result: DeleteResult = serde_json::from_value(json!({
            "results":[removed,failed,refused,missing,protected("e")],
            "deleted":1,"not_deleted":4,"bytes_freed":3
        }))
        .unwrap();
        let selected: Vec<_> = ["a", "b", "c", "d", "e"]
            .into_iter()
            .map(|id| item(Kind::Recording, id))
            .collect();
        assert!(result.validate(&selected, Flags::default()).is_ok());
        assert_eq!(result.deleted_items(), vec![selected[0].clone()]);
        assert!(result.validate(&selected[..4], Flags::default()).is_err());
        for change in [
            (|r: &mut DeleteResult| r.not_deleted = 0) as fn(&mut DeleteResult),
            |r| r.bytes_freed = 0,
            |r| r.deleted = 5,
            |r| r.results[1].refusal = None,
            |r| r.results[0].status = Status::WouldDelete,
            |r| r.results[0].id = "other".into(),
            |r| r.results[0].protected = true,
        ] {
            let mut bad = result.clone();
            change(&mut bad);
            assert!(bad.validate(&selected, Flags::default()).is_err());
        }
    }
}
