//! Browse one station checklist without offering changes to its document.
use super::{Checklist, Document, SyncStatus, item_conflicted};
use crate::telemetry_dashboard::recording_download::SavedJsonError;
use dioxus::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum ReadStatus {
    Loading,
    Current,
    Stale(String),
    Unavailable(String),
}

impl ReadStatus {
    pub(super) fn is_current(&self) -> bool {
        matches!(self, Self::Current)
    }

    pub(super) fn has_document(&self) -> bool {
        matches!(self, Self::Current | Self::Stale(_))
    }

    pub(super) fn for_owner(&self, current_owner: bool) -> &Self {
        if self.has_document() && !current_owner {
            &Self::Loading
        } else {
            self
        }
    }

    pub(super) fn after_error(&self, same_owner: bool, error: SavedJsonError) -> Self {
        if same_owner && self.has_document() && error.transient {
            Self::Stale(error.message)
        } else {
            Self::Unavailable(error.message)
        }
    }
}

/// Lists that share a title are told apart by their place among them, as
/// "Title", "Title (2)", "Title (3)" in the station's order; never by id.
fn list_label(list: &Checklist, lists: &[Checklist]) -> String {
    let place = lists
        .iter()
        .filter(|other| other.title == list.title)
        .position(|other| other.id == list.id)
        .unwrap_or(0);
    if place == 0 {
        list.title.clone()
    } else {
        format!("{} ({})", list.title, place + 1)
    }
}

pub(super) fn view(
    document: &Document,
    sync: &SyncStatus,
    read: &ReadStatus,
    mut selected: Signal<String>,
) -> Element {
    let lists = &document.checklists;
    let current = lists
        .iter()
        .find(|list| list.id == *selected.read())
        .or_else(|| lists.first());
    rsx! {
        section { class: "gs-card gs-fit gs26-checklist-readonly", "aria-label": "Checklist items",
            match read {
                ReadStatus::Loading => rsx! { p { class: "gs-empty", role: "status", "Loading checklists…" } },
                ReadStatus::Unavailable(reason) => rsx! { p { class: "gs-notice gs-notice--warn", role: "status", "{reason}" } },
                ReadStatus::Stale(reason) => rsx! {
                    div { class: "gs-notice gs-notice--warn", role: "status",
                        p { "Showing the last received checklist." }
                        p { "{reason}" }
                    }
                },
                ReadStatus::Current => rsx! {},
            }
            if read.has_document() {
                if let Some(list) = current {
                    if lists.len() > 3 {
                        label { class: "gs-form-row", "Checklist"
                            span { class: "gs26-checklist-select",
                                select { value: list.id.clone(), onchange: move |event| selected.set(event.value()),
                                    for (list_key, choice) in crate::telemetry_dashboard::list_keys::keyed(lists, |list| list.id.clone()) {
                                        option { key: "{list_key}", value: choice.id.clone(), selected: choice.id == list.id,
                                            {list_label(choice, lists)}
                                        }
                                    }
                                }
                                span { class: "gs26-checklist-caption", aria_hidden: "true", {list_label(list, lists)} }
                            }
                        }
                    } else if lists.len() > 1 {
                        div { class: "gs-btn-row", role: "group", "aria-label": "Checklist",
                            for (list_key, choice) in crate::telemetry_dashboard::list_keys::keyed(lists, |list| list.id.clone()) {
                                {let id = choice.id.clone(); rsx!{
                                    button { class: "gs-btn", key: "{list_key}", "aria-pressed": (choice.id == list.id).to_string(),
                                        onclick: move |_| selected.set(id.clone()), span { {list_label(choice, lists)} }
                                    }
                                }}
                            }
                        }
                    }
                    h3 { "{list.title}" }
                    if list.items.is_empty() {
                        p { class: "gs-empty", "No items in this checklist." }
                    } else {
                        ol {
                            for (item_key, item) in crate::telemetry_dashboard::list_keys::keyed(&list.items, |item| item.id.clone()) {
                                li { key: "{item_key}",
                                    span { "{item.text} " }
                                    if item_conflicted(sync, &list.id, &item.id) {
                                        span { class: "gs-badge gs-badge--warn", "Conflicting updates" }
                                    } else if item.checked {
                                        span { class: "gs-badge gs-badge--ok", "Complete" }
                                    } else {
                                        span { class: "gs-badge gs-badge--info", "Incomplete" }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    p { class: "gs-empty", "No checklists available." }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(transient: bool) -> SavedJsonError {
        SavedJsonError {
            message: "Station response".into(),
            transient,
        }
    }

    #[test]
    fn temporary_loss_keeps_only_previously_available_data() {
        assert!(
            !ReadStatus::Loading
                .after_error(true, failure(true))
                .has_document()
        );
        assert!(
            ReadStatus::Current
                .after_error(true, failure(true))
                .has_document()
        );
        assert!(
            !ReadStatus::Current
                .after_error(false, failure(true))
                .has_document()
        );
        let refusal = ReadStatus::Current.after_error(true, failure(false));
        assert_eq!(refusal, ReadStatus::Unavailable("Station response".into()));
        assert!(!refusal.has_document());
        assert!(!refusal.after_error(true, failure(true)).has_document());
    }

    #[test]
    fn stale_or_current_documents_are_visible_only_to_their_current_owner() {
        for status in [
            ReadStatus::Current,
            ReadStatus::Stale("Read interrupted".into()),
        ] {
            assert_eq!(status.for_owner(true), &status);
            assert_eq!(status.for_owner(false), &ReadStatus::Loading);
        }
        for status in [
            ReadStatus::Loading,
            ReadStatus::Unavailable("Access refused".into()),
        ] {
            assert_eq!(status.for_owner(false), &status);
            assert_eq!(status.for_owner(true), &status);
        }
    }

    #[test]
    fn only_a_current_checklist_supports_progress() {
        assert!(ReadStatus::Current.for_owner(true).is_current());
        assert!(!ReadStatus::Current.for_owner(false).is_current());
        for status in [
            ReadStatus::Loading,
            ReadStatus::Stale("Temporary read failure".into()),
            ReadStatus::Unavailable("Station refused the read".into()),
        ] {
            assert!(!status.for_owner(true).is_current());
        }
    }

    #[test]
    fn equal_titles_stay_distinct_after_reordering() {
        let list = |id: &str, title: &str| Checklist {
            id: id.into(),
            title: title.into(),
            ..Default::default()
        };
        let mut lists = vec![
            list("first", "Review"),
            list("second", "Review"),
            list("third", "Notes"),
        ];
        assert_eq!(list_label(&lists[0], &lists), "Review");
        assert_eq!(list_label(&lists[1], &lists), "Review (2)");
        assert_eq!(list_label(&lists[2], &lists), "Notes");
        lists.reverse();
        assert_eq!(list_label(&lists[0], &lists), "Notes");
        assert_eq!(list_label(&lists[1], &lists), "Review");
        assert_eq!(list_label(&lists[2], &lists), "Review (2)");
        lists.push(list("fourth", "Review"));
        assert_eq!(list_label(&lists[3], &lists), "Review (3)");
        for list in &lists {
            assert!(!list_label(list, &lists).contains(&list.id));
        }
    }
}
