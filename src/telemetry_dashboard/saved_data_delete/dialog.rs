//! A new selection always starts with an unconfirmed station preview.
//! Neither editing a selection nor reopening the dialog reuses a confirmation.
use super::model::{DeleteRequest, DeleteResult, Flags, Item, LinkAction, Preview, Status};
use super::{
    Controls, DELETE, PREVIEW, STYLE, Unavailable, access_refused, check_access, plan_view,
};
use crate::telemetry_dashboard::{
    js_eval, list_keys, recording_download::ExportOwner,
    station_settings_request::post_captured_no_redirect,
};
use dioxus::prelude::*;
use std::{
    collections::BTreeSet,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_DIALOG: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Loading,
    Review(Preview),
    Protected(Preview),
    Checking,
    Waiting,
    Message(String),
    Finished(DeleteResult),
}

impl Step {
    fn finished(&self) -> bool {
        matches!(self, Self::Message(_) | Self::Finished(_))
    }
}

fn eligible(plan: &Preview) -> bool {
    let mut files = BTreeSet::new();
    !plan.items.is_empty()
        && plan.items.iter().all(|row| {
            matches!(row.status, Status::WouldDelete | Status::NeedsConfirmation)
                && row
                    .files
                    .iter()
                    .all(|file| files.insert(file.path.as_str()))
        })
}

fn deleted_reports(reply: &DeleteResult) -> BTreeSet<&str> {
    reply
        .results
        .iter()
        .filter(|row| row.status == Status::Deleted)
        .flat_map(|row| &row.linked)
        .filter(|link| link.kind == "burn_report" && link.action == LinkAction::Deleted)
        .map(|link| link.id.as_str())
        .collect()
}

enum ReviewFailure {
    Denied,
    Invalid(String),
}

impl From<String> for ReviewFailure {
    fn from(message: String) -> Self {
        Self::Invalid(message)
    }
}

async fn preview(owner: Rc<ExportOwner>, body: &DeleteRequest) -> Result<Preview, ReviewFailure> {
    let reply: Preview = post_captured_no_redirect(PREVIEW, body, Ok(owner))
        .await
        .map_err(|error| {
            if access_refused(&error) {
                ReviewFailure::Denied
            } else {
                ReviewFailure::Invalid(
                    "The station could not show what would be deleted. Nothing was deleted.".into(),
                )
            }
        })?;
    reply.validate(
        &body.items,
        Flags {
            protected: body.protected,
            accepted_fire: body.accepted_fire,
        },
    )?;
    Ok(reply)
}

#[derive(Clone, Copy)]
struct Request {
    controls: Controls,
    turn: u64,
    step: Signal<Step>,
    accepted: Signal<bool>,
    on_finished: EventHandler<Vec<String>>,
}

impl Request {
    fn active(self) -> bool {
        self.step.try_peek().is_ok() && self.controls.current(self.turn)
    }

    async fn recheck(self, owner: Rc<ExportOwner>) -> bool {
        let access = check_access(owner).await;
        if !self.active() {
            return false;
        }
        if let Err(reason) = access {
            self.controls.revoke(reason);
            return false;
        }
        true
    }

    fn blocked(mut self, failure: ReviewFailure) {
        match failure {
            ReviewFailure::Denied => self.controls.revoke(Unavailable::Denied),
            ReviewFailure::Invalid(reason) => self.step.set(Step::Message(reason)),
        }
    }

    fn start(mut self, items: Vec<Item>) {
        let Some(owner) = self.controls.owner() else {
            return;
        };
        spawn(async move {
            if !self.recheck(owner.clone()).await {
                return;
            }
            let response = async {
                let body = DeleteRequest::new(items, Flags::default())?;
                if !self.active() {
                    return Err(ReviewFailure::Invalid("The selection changed.".into()));
                }
                preview(owner, &body).await
            }
            .await;
            if self.active() {
                match response {
                    Ok(plan) => self.step.set(Step::Review(plan)),
                    Err(failure) => self.blocked(failure),
                }
            }
        });
    }

    fn cancel(self) {
        if self.active() && !matches!(*self.step.peek(), Step::Waiting) {
            self.controls.close();
        }
    }

    fn advance(mut self, second_step: bool, dom_id: &str) {
        if !self.active() {
            return;
        }
        let Some(owner) = self.controls.owner() else {
            return;
        };
        let first = match &*self.step.peek() {
            Step::Review(p) if !second_step => p.clone(),
            Step::Protected(p) if second_step => p.clone(),
            _ => return,
        };
        if !eligible(&first) {
            return;
        }
        let flags = Flags {
            protected: first.items.iter().any(|row| row.protected),
            accepted_fire: first.items.iter().any(|row| row.accepted_fire),
        };
        if flags.accepted_fire && !*self.accepted.peek() {
            return;
        }
        if flags.protected && !second_step {
            self.step.set(Step::Protected(first));
            js_eval(&format!(
                "requestAnimationFrame(()=>{{const panel=document.getElementById('{dom_id}');if(panel){{panel.querySelector('[data-delete-content]').scrollTop=0;panel.querySelector('[data-delete-cancel]')?.focus();}}}})"
            ));
            return;
        }
        let selected = self.controls.review.peek().clone();
        let Ok(body) = DeleteRequest::new(selected, flags) else {
            return;
        };
        // Once this step changes, a second click cannot submit another request.
        self.step.set(Step::Checking);
        spawn(async move {
            if !self.recheck(owner.clone()).await {
                return;
            }
            let checked = preview(owner.clone(), &body).await;
            if !self.active() {
                return;
            }
            match checked {
                Err(failure) => {
                    self.blocked(failure);
                    return;
                }
                // Keep each refusal and its explanation visible. This read-only
                // review has no confirmation button, including for mixed results.
                Ok(next) if !eligible(&next) => {
                    self.accepted.set(false);
                    self.step.set(Step::Review(next));
                    return;
                }
                Ok(next) if !first.same_plan(&next) || next.would_delete != body.items.len() => {
                    self.step.set(Step::Message("The files or warnings changed. Nothing was deleted. Close this review and check the items again.".into()));
                    return;
                }
                Ok(_) => {}
            }
            self.step.set(Step::Waiting);
            // A permission notice can close the dialog while the reply is
            // in flight. Keep that single request tied to the collection.
            dioxus::core::Runtime::current()
                .spawn(self.controls.collection, self.submit(owner, body, flags));
        });
    }

    async fn submit(mut self, owner: Rc<ExportOwner>, body: DeleteRequest, flags: Flags) {
        if !self.active() {
            return;
        }
        let response =
            post_captured_no_redirect::<_, DeleteResult>(DELETE, &body, Ok(owner.clone())).await;
        if !self.active() {
            // A retired review cannot clear a later selection or publish
            // results. Reconcile by reading only on the same visible page.
            if owner.is_current() && crate::auth::can_view_data() {
                self.on_finished.call(Vec::new());
            }
            return;
        }
        if response.as_ref().is_err_and(|error| access_refused(error)) {
            self.controls.revoke(Unavailable::Denied);
            return;
        }
        let outcome = response.and_then(|reply| {
            reply.validate(&body.items, flags)?;
            Ok(reply)
        });
        let ids = match outcome {
            Ok(reply) => {
                let ids: Vec<_> = reply
                    .deleted_items()
                    .into_iter()
                    .map(|item| item.id)
                    .collect();
                self.controls
                    .selected
                    .write()
                    .retain(|id| !ids.contains(id));
                super::super::flight::burn_report_view::forget_deleted_reports(deleted_reports(
                    &reply,
                ));
                self.step.set(Step::Finished(reply));
                ids
            }
            Err(_) => {
                // The response may have been lost after a successful write.
                // Do not repeat the operation or assume any particular outcome.
                self.step.set(Step::Message("The station did not confirm which items were deleted. Check the refreshed list before trying again.".into()));
                Vec::new()
            }
        };
        self.on_finished.call(ids);
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn ReviewDialog(
    controls: Controls,
    on_finished: EventHandler<Vec<String>>,
) -> Element {
    if let Some(reason) = *controls.unavailable.read() {
        return rsx! {
            div { class:"gs-btn-row",
                p { "data-delete-denied":"", role:"status", class:"gs-notice gs-notice--warn",
                    "{reason.message()}"
                }
                button { class:"gs-btn gs-btn--ghost", r#type:"button", "data-delete-retry":"",
                    onclick:move |_|controls.retry(), "Check permission again" }
            }
        };
    }
    if !controls.allowed() || !controls.busy() {
        return rsx! {};
    }
    rsx! {
        for (dialog_key, turn) in list_keys::keyed([*controls.turn.read()], |turn|turn.to_string()){
            Review { key:"{dialog_key}",turn,controls,on_finished }
        }
    }
}

#[component]
fn Review(controls: Controls, turn: u64, on_finished: EventHandler<Vec<String>>) -> Element {
    let id = use_hook(|| {
        format!(
            "gs26-delete-{}",
            NEXT_DIALOG.fetch_add(1, Ordering::Relaxed)
        )
    });
    let step = use_signal(|| Step::Loading);
    let mut accepted = use_signal(|| false);
    let request = Request {
        controls,
        turn,
        step,
        accepted,
        on_finished,
    };
    use_future(move || async move {
        request.start(controls.review.peek().clone());
    });
    let current = step();
    let waiting = matches!(current, Step::Waiting);
    let protected = matches!(current, Step::Protected(_));
    let finished = current.finished();
    let title = match current {
        Step::Finished(_) => "Deletion results",
        Step::Message(_) => "Check saved data",
        Step::Protected(_) => "Delete protected data?",
        _ => "Review deletion",
    };
    let setup = include_str!("dialog.js").replace("__IDENTIFIER__", &id);
    let protected_id = id.clone();
    let dom_next = id.clone();
    let dom_id = id.clone();
    let check_id = id.clone();
    rsx! {
        style { {STYLE} }
        div {
            id:"{id}", "data-delete-review":"",class:"gs26-delete-overlay",
            onmounted:move |_|js_eval(&setup),
            onkeydown:move |event| if event.key()==Key::Escape {
                event.prevent_default();
                event.stop_propagation();
                request.cancel();
            },
            section { role:"dialog",aria_label:title,class:"gs-card gs26-delete-dialog",
                h2 { "{title}" }
                div { "data-delete-content":"",tabindex:"0",
                    match &current {
                        Step::Loading=> rsx!{ p {role:"status","Checking the selected items…"} },
                        Step::Checking=>rsx!{p {role:"status",
                            onmounted:move |_|js_eval(&format!("document.getElementById('{check_id}')?.querySelector('[data-delete-cancel]')?.focus()")),
                            "Checking the files again…"
                        }},
                        Step::Waiting=>rsx!{p {role:"status","Waiting for the station to finish…"}},
                        Step::Message(reason)=>rsx!{p {role:"alert","{reason}"}},
                        Step::Finished(result)=>rsx!{
                            p {role:"status","Deleted {result.deleted}. Not deleted {result.not_deleted}. Freed {result.bytes_freed} bytes."}
                            {plan_view::rows(&result.results, true)}
                        },
                        Step::Review(plan)|Step::Protected(plan)=>rsx!{
                            if !eligible(plan) {
                                p {class:"gs-notice gs-notice--warn",role:"status",
                                    if plan.items.iter().any(|row| matches!(row.status,Status::Refused|Status::NotFound)) {
                                        "Cancel and leave out unavailable records."
                                    } else {
                                        "Cancel and choose only one of the records that share a file."
                                    }
                                }
                            } else if protected {
                                p {class:"gs-notice gs-notice--warn","This selection includes protected data. Confirm that you want to delete the listed files permanently."}
                            } else {
                                p {"The station will check the files again before deletion. Deletion is permanent."}
                            }
                            {plan_view::rows(&plan.items, false)}
                        }
                    }
                }
                footer { class:"gs-btn-row",
                    if let Step::Review(plan)|Step::Protected(plan)=&current {
                        if plan.items.iter().any(|row|row.accepted_fire) && eligible(plan) {
                            label {class:"gs26-delete-accepted",
                                input {r#type:"checkbox", "data-delete-accepted":"",checked:accepted(),
                                    onchange:move |e|accepted.set(e.checked())}
                                "I understand how this affects the accepted fire."
                            }
                        }
                    }
                    if finished {
                        button {class:"gs-btn gs-btn--ghost",r#type:"button","data-delete-close":"",
                            onmounted:move |_|js_eval(&format!("document.getElementById('{dom_id}')?.querySelector('[data-delete-close]')?.focus()")),
                            onclick:move |_|request.cancel(),"Close"}
                    } else {
                        button { class:"gs-btn gs-btn--ghost",r#type:"button","data-delete-cancel":"",disabled:waiting,
                             onclick:move |_|request.cancel(),"Cancel" }
                    }
                    if let Step::Review(plan)|Step::Protected(plan)=&current {
                        if eligible(plan) {
                            if protected {
                                button { class:"gs-btn gs-btn--danger", r#type:"button","data-delete-protected":"",
                                    disabled:plan.items.iter().any(|row|row.accepted_fire)&&!accepted(),
                                    onclick:move |_|request.advance(true,&protected_id), "Delete permanently"
                                }
                            } else {
                                button { class:"gs-btn gs-btn--danger", r#type:"button",
                                    "data-delete-continue":plan.items.iter().any(|row|row.protected).then_some(""),
                                    "data-delete-confirm":(!plan.items.iter().any(|row|row.protected)).then_some(""),
                                    disabled:plan.items.iter().any(|row|row.accepted_fire)&&!accepted(),
                                    onclick:move |_|request.advance(false,&dom_next),
                                    if plan.items.iter().any(|row|row.protected) {"Continue"}
                                    else {"Delete"}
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
mod report_removal_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_deleted_report_link_on_a_deleted_item_retires_a_reader() {
        let row = |id: &str, status: &str, links: &[(&str, &str, &str)]| {
            json!({
                "id":id, "kind":"recording", "label":id, "status":status, "found":true,
                "protected":false, "accepted_fire":false, "needs":[], "bytes":0, "files":[],
                "linked": links.iter().map(|(kind, id, action)| json!({
                    "kind":kind, "id":id, "label":id, "action":action, "note":""
                })).collect::<Vec<_>>(),
                "refusal": if status == "failed" {Some("Still in use.")} else {None}
            })
        };
        let reply = serde_json::from_value(json!({
            "deleted":1, "not_deleted":1, "bytes_freed":0,
            "results":[
                row("first", "deleted", &[("burn_report","gone","deleted"),("burn_report","kept","kept"),("csv","other","deleted")]),
                row("second", "failed", &[("burn_report","planned","deleted")])
            ]
        })).unwrap();
        assert_eq!(deleted_reports(&reply), BTreeSet::from(["gone"]));
    }
}
