//! Plain-language review of exactly the files, links and consequences in a station plan.
use super::model::{LinkAction, Plan, Status};
use crate::telemetry_dashboard::{list_keys, review_details};
use dioxus::prelude::*;

fn link_titles(status: Status) -> [(LinkAction, &'static str); 2] {
    if matches!(
        status,
        Status::Failed | Status::Refused | Status::NotFound | Status::NeedsConfirmation
    ) {
        [
            (LinkAction::Deleted, "Planned for deletion"),
            (LinkAction::Kept, "Planned to keep"),
        ]
    } else {
        [
            (LinkAction::Deleted, "Included in deletion"),
            (LinkAction::Kept, "Kept"),
        ]
    }
}

fn display_status(status: Status, finished: bool) -> &'static str {
    match status {
        Status::NeedsConfirmation if finished => "Not deleted. Confirmation required.",
        Status::WouldDelete => "Ready to delete",
        Status::NeedsConfirmation => "Confirmation required",
        Status::NotFound => "No longer available",
        Status::Refused => "Cannot delete",
        Status::Deleted => "Deleted",
        Status::Failed => "Deletion failed",
    }
}

fn file_label(what: &str) -> &'static str {
    match what {
        "recording" => "Recording",
        "manifest" => "Recording details",
        "burn_report" => "Burn report",
        "csv" => "CSV export",
        "board_sd" => "Board SD file",
        "attachment" => "Attachment",
        "fire_record" => "Fire archive entry",
        "trace" => "Recorded trace",
        "sim_run" => "Simulator run",
        _ => "File",
    }
}

pub(super) fn rows(plans: &[Plan], finished: bool) -> Element {
    rsx! {
        div { class:"gs26-delete-plans",
            for (plan_key, plan) in list_keys::keyed(plans, |p|p.id.clone()) {
                article { key:"{plan_key}", "data-delete-plan":"{plan.id}",
                    h3 { if !plan.label.trim().is_empty() {"{plan.label}"} else {"{plan.id}"} }
                    if let Some(consequence)=&plan.consequence {
                        p { class:"gs-notice gs-notice--warn", strong {"Accepted fire. "} "{consequence}" }
                    }
                    // The heading is the station's label; its id only stands in for a missing one.
                    {review_details::section("", vec![
                        ("Status".to_owned(),display_status(plan.status, finished).to_owned()),
                        ("Size".to_owned(),format!("{} bytes",plan.bytes))
                    ], vec![])}
                    if let Some(reason)=&plan.refusal {
                        p { class:"gs-notice gs-notice--warn", "{reason}" }
                    }
                    if let Some(reason)=&plan.protected_reason {
                        p { strong {"Protected. "} "{reason}" }
                    }
                    if !plan.files.is_empty() {
                        h4 {"Files"}
                        ul {
                            for (file_key, file) in list_keys::keyed(&plan.files,|file|file.path.clone()) {
                                li { key:"{file_key}","data-delete-file":"{file.path}",
                                    strong {"{file_label(&file.what)}"}
                                    span {" · {file.bytes} bytes"}
                                    div {class:"gs26-file-path","{file.path}"}
                                }
                            }
                        }
                    }
                    for (action,word) in link_titles(plan.status) {
                        if plan.linked.iter().any(|link|link.action==action) {
                            h4 {"{word}"}
                            ul {
                                for (link_key, link) in list_keys::keyed(plan.linked.iter().filter(|link|link.action==action),|link|format!("{}-{}",link.kind,link.id)){
                                    li { key:"{link_key}","data-delete-link-action":if action==LinkAction::Kept {"kept"}else{"deleted"},
                                        if !link.label.trim().is_empty() {strong {"{link.label}"}}
                                        else {div {class:"gs26-file-path","{link.id}"}}
                                        if !link.note.trim().is_empty() {p {"{link.note}"}}
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_confirmation_in_the_final_result_means_the_record_was_retained() {
        assert_eq!(
            display_status(Status::NeedsConfirmation, false),
            "Confirmation required"
        );
        assert_eq!(
            display_status(Status::NeedsConfirmation, true),
            "Not deleted. Confirmation required."
        );
    }

    #[test]
    fn unsuccessful_links_are_identified_as_plans_and_never_claim_an_outcome() {
        for status in [
            Status::Failed,
            Status::Refused,
            Status::NotFound,
            Status::NeedsConfirmation,
        ] {
            assert_eq!(
                link_titles(status),
                [
                    (LinkAction::Deleted, "Planned for deletion"),
                    (LinkAction::Kept, "Planned to keep"),
                ]
            );
        }
        assert_eq!(link_titles(Status::Deleted)[1], (LinkAction::Kept, "Kept"));
    }

    fn render(plans: Vec<Plan>) -> String {
        let mut dom = VirtualDom::new_with_props(|plans: Vec<Plan>| rows(&plans, false), plans);
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    }

    fn plan(id: &str, label: &str, link_id: &str, link_label: &str) -> Plan {
        serde_json::from_value(serde_json::json!({
            "kind": "recording", "id": id, "label": label, "status": "would_delete",
            "found": true, "protected": false, "protected_reason": null, "accepted_fire": false,
            "consequence": null, "needs": [], "refusal": null, "bytes": 12,
            "files": [{"path": "example/one/recording.db", "bytes": 12, "what": "recording"}],
            "linked": [{"kind": "burn_report", "id": link_id, "label": link_label,
                "action": "deleted", "note": "Goes with the recording."}]
        }))
        .unwrap()
    }

    // The station's labels name each item; an id is shown only where its label is missing.
    #[test]
    fn labels_replace_ids_and_ids_stand_in_only_for_missing_labels() {
        let named = render(vec![plan(
            "rec-17",
            "Example recording",
            "rep-17",
            "Example report",
        )]);
        assert!(named.contains("Example recording") && named.contains("Example report"));
        assert!(!named.contains(">rec-17<") && !named.contains(">rep-17<"));
        assert!(!named.contains(">ID<"));
        let unnamed = render(vec![plan("rec-18", " ", "rep-18", "")]);
        assert!(unnamed.contains(">rec-18<") && unnamed.contains(">rep-18<"));
        assert_eq!(unnamed.matches(">rec-18<").count(), 1);
    }
}
