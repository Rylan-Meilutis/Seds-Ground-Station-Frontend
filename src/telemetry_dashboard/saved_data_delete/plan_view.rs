//! Plain-language review of exactly the files, links and consequences in a station plan.
use super::model::{LinkAction, Plan, Status};
use crate::telemetry_dashboard::{list_keys, review_details};
use dioxus::prelude::*;

fn display_status(plan: &Plan) -> &'static str {
    match plan.status {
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

pub(super) fn rows(plans: &[Plan]) -> Element {
    rsx! {
        div { class:"gs26-delete-plans",
            for (plan_key, plan) in list_keys::keyed(plans, |p|p.id.clone()) {
                article { key:"{plan_key}", "data-delete-plan":"{plan.id}",
                    h3 { if !plan.label.trim().is_empty() {"{plan.label}"} else {"{plan.id}"} }
                    {review_details::section("", vec![
                        ("Status".to_owned(),display_status(plan).to_owned()),
                        ("ID".to_owned(),plan.id.clone()),
                        ("Size".to_owned(),format!("{} bytes",plan.bytes))
                    ], vec![])}
                    if let Some(reason)=&plan.refusal {
                        p { class:"gs-notice gs-notice--warn", "{reason}" }
                    }
                    if let Some(reason)=&plan.protected_reason {
                        p { strong {"Protected. "} "{reason}" }
                    }
                    if let Some(consequence)=&plan.consequence {
                        p { class:"gs-notice gs-notice--warn", strong {"Accepted fire. "} "{consequence}" }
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
                    for (action,word) in [(LinkAction::Deleted,"Included in deletion"),(LinkAction::Kept,"Kept")] {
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
