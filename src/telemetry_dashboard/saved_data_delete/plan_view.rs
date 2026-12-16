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
                    {review_details::section("", vec![
                        ("Status".to_owned(),display_status(plan.status, finished).to_owned()),
                        ("ID".to_owned(),plan.id.clone()),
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
                                        if !link.label.is_empty() {strong {"{link.label}"}}
                                        if link.id!=link.label {div {class:"gs26-file-path","{link.id}"}}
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
}
