//! Retire an open saved report only on a confirmed removal reported by its station.
use super::{List, Report, selected_detail};
use crate::telemetry_dashboard::station_settings_request::Factory;
use dioxus::prelude::*;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Reader {
    pub(super) list: Option<Result<List, String>>,
    pub(super) selected: Option<String>,
    pub(super) detail: Option<Result<Report, String>>,
    pub(super) index_revision: u64,
    selection_revision: u64,
}

impl Reader {
    pub(super) fn receive_list(&mut self, revision: u64, reply: Result<List, String>) {
        if self.index_revision == revision {
            self.list = Some(reply);
        }
    }

    pub(super) fn open(&mut self, id: String) -> u64 {
        self.close();
        self.selected = Some(id);
        self.selection_revision
    }

    pub(super) fn close(&mut self) {
        self.selection_revision = self.selection_revision.wrapping_add(1);
        self.selected = None;
        self.detail = None;
    }

    pub(super) fn receive_detail(
        &mut self,
        revision: u64,
        id: &str,
        reply: Result<Report, String>,
    ) {
        if self.selection_revision == revision && self.selected.as_deref() == Some(id) {
            self.detail = Some(reply.and_then(|report| selected_detail(id, report)));
        }
    }

    fn forget(&mut self, ids: &BTreeSet<&str>) {
        // A list read already in flight can still contain the deleted cards.
        self.index_revision = self.index_revision.wrapping_add(1);
        if let Some(Ok(list)) = &mut self.list {
            list.reports.retain(|card| !ids.contains(card.id.as_str()));
        }
        if self.selected.as_deref().is_some_and(|id| ids.contains(id)) {
            self.close();
        }
    }
}

// The same saved report can be open in more than one pane. Retain only mounted
// readers; the original request owner limits each notification to the current account and station.
static READERS: GlobalSignal<Vec<(Factory, Signal<Reader>)>> = Signal::global(Vec::new);

pub(super) fn use_reader(factory: Factory) -> Signal<Reader> {
    let reader = use_signal(Reader::default);
    use_hook(move || READERS.write().push((factory, reader)));
    use_drop(move || READERS.write().retain(|(_, mounted)| *mounted != reader));
    reader
}

pub(in crate::telemetry_dashboard) fn forget_deleted_reports(ids: BTreeSet<&str>) {
    if ids.is_empty() {
        return;
    }
    for (factory, mut reader) in READERS.peek().iter().copied() {
        if factory.current() {
            reader.write().forget(&ids);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry_dashboard::flight::burn_report_view::catalog::Card;

    fn index(ids: &[&str]) -> List {
        List {
            reports: ids
                .iter()
                .map(|id| {
                    let mut card = Card::default();
                    card.id = (*id).into();
                    card
                })
                .collect(),
            ..List::default()
        }
    }

    fn report(id: &str) -> Report {
        let mut saved = Report::default();
        saved.summary.id = id.into();
        saved
    }

    #[test]
    fn a_missing_index_entry_or_a_failed_read_keeps_the_selected_report() {
        let mut reader = Reader::default();
        let request = reader.open("empty".into());
        reader.receive_detail(request, "empty", Ok(report("empty")));
        for response in [Ok(index(&[])), Err("Unavailable".to_string())] {
            reader.receive_list(0, response);
            assert_eq!(reader.selected.as_deref(), Some("empty"));
            assert_eq!(reader.detail, Some(Ok(report("empty"))));
        }
    }

    #[test]
    fn confirmed_removals_preserve_other_selections_and_ignore_late_reads() {
        let mut kept = Reader::default();
        let mut gone = Reader::default();
        let first_request = gone.open("first".into());
        let other_request = kept.open("other".into());
        for reader in [&mut kept, &mut gone] {
            reader.receive_list(0, Ok(index(&["first", "second", "other"])));
            reader.forget(&BTreeSet::from(["first"]));
            let in_flight = reader.index_revision;
            reader.forget(&BTreeSet::from(["second"]));
            reader.receive_list(in_flight, Ok(index(&["second", "other"])));
            reader.receive_list(0, Ok(index(&["first", "second", "other"])));
            assert_eq!(reader.list, Some(Ok(index(&["other"]))));
        }
        gone.receive_detail(first_request, "first", Ok(report("first")));
        assert!(gone.selected.is_none() && gone.detail.is_none());
        kept.receive_detail(other_request, "other", Ok(report("other")));
        assert_eq!(kept.detail, Some(Ok(report("other"))));
        // A new read can show a record explicitly reintroduced by the station.
        gone.receive_list(gone.index_revision, Ok(index(&["first", "other"])));
        assert_eq!(gone.list, Some(Ok(index(&["first", "other"]))));
    }
}
