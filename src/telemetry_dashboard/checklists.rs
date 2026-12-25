//! GroundStation-owned checklist progress and administrator-managed templates.
mod editor;
pub(in crate::telemetry_dashboard) mod file_details;
mod read_only;

use super::{http_get_json_classified, layout::ThemeConfig, recording_download::ExportOwner};
use dioxus::prelude::*;
use read_only::ReadStatus;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
struct Item {
    id: String,
    text: String,
    checked: bool,
    #[serde(default)]
    complete_on: Option<String>,
    #[serde(default)]
    completion_source: Option<String>,
    completed_by: Option<String>,
    completed_at_ms: Option<i64>,
}
#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
struct Checklist {
    id: String,
    title: String,
    required_before_launch: bool,
    items: Vec<Item>,
}
fn show_file_summary(selected: Option<&Checklist>, editing: bool, current_document: bool) -> bool {
    current_document && !editing && selected.is_some_and(|list| list.required_before_launch)
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
struct Signoff {
    checklist_id: String,
    checklist_title: String,
    signed_by: String,
    signed_at_ms: i64,
    content_digest: String,
    signed_revision: u64,
    invalidated_at_ms: Option<i64>,
    invalidation_reason: Option<String>,
}
#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
struct Document {
    revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signoffs: Option<Vec<Signoff>>,
    enforce_before_launch: bool,
    checklists: Vec<Checklist>,
}
#[derive(Serialize)]
struct Sign {
    checklist_id: String,
    revision: u64,
}
#[derive(Serialize)]
struct Check {
    checklist_id: String,
    item_id: String,
    checked: bool,
}
#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
struct Revision {
    clock: BTreeMap<String, u64>,
    value: serde_json::Value,
}
#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
struct History {
    heads: Vec<Revision>,
}
#[derive(Clone, Default, Deserialize, PartialEq)]
struct SyncStatus {
    enabled: bool,
    ready: bool,
    durability_pending: bool,
    definition_pending: bool,
    error: Option<String>,
    pending_reason: Option<String>,
    conflicts: BTreeMap<String, History>,
    conflict_count: usize,
    qualification_binding_valid: bool,
}
#[derive(Serialize)]
struct Resolve {
    key: String,
    expected: History,
    value: serde_json::Value,
}
fn active_signoff<'a>(document: &'a Document, list: &Checklist) -> Option<&'a Signoff> {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(serde_json::to_vec(list).ok()?);
    let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    document.signoffs.as_ref()?.iter().rev().find(|signature| {
        signature.checklist_id == list.id
            && signature.invalidated_at_ms.is_none()
            && signature.content_digest == digest
    })
}
fn requires_signoff(document: &Document, list: &Checklist) -> bool {
    document.signoffs.is_some() && active_signoff(document, list).is_none()
}
fn read_failure_message(status: u16, body: &str) -> String {
    let reason = match serde_json::from_str::<serde_json::Value>(body) {
        Ok(serde_json::Value::String(text)) => Some(text),
        Ok(serde_json::Value::Object(fields)) => ["error", "message", "reason"]
            .iter()
            .filter_map(|key| fields.get(*key).and_then(|value| value.as_str()))
            .find(|text| !text.trim().is_empty())
            .map(str::to_owned),
        Ok(_) => None,
        Err(_) => Some(body.trim().to_owned()),
    };
    reason
        .filter(|text| !text.trim().is_empty())
        .unwrap_or_else(|| format!("Could not load checklists (HTTP {status})."))
}

fn utc(ms: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000)
        .ok()
        .map(|value| format!("{value} UTC"))
        .unwrap_or_else(|| format!("{ms} UTC milliseconds"))
}
fn concise(text: &str) -> String {
    let mut result = text.chars().take(160).collect::<String>();
    if text.chars().count() > 160 {
        result.push('…');
    }
    result
}
fn version_summary(value: &serde_json::Value) -> String {
    if value.is_null() {
        return "Removed".into();
    }
    if let Some(checked) = value.get("checked").and_then(|value| value.as_bool()) {
        return if checked {
            value
                .get("completed_by")
                .and_then(|value| value.as_str())
                .map(|actor| format!("Complete · {}", concise(actor)))
                .unwrap_or_else(|| "Complete".into())
        } else {
            "Not complete".into()
        };
    }
    if let Some(text) = value
        .get("text")
        .or_else(|| value.get("title"))
        .and_then(|value| value.as_str())
    {
        return concise(text);
    }
    if let Some(enforce) = value
        .get("enforce_before_launch")
        .and_then(|value| value.as_bool())
    {
        return if enforce {
            "Required checks enforced".into()
        } else {
            "Launch enforcement off".into()
        };
    }
    "Checklist version".into()
}
fn conflict_label(key: &str, history: &History) -> String {
    if key == "checklists/policy" {
        return "Launch checklist policy".into();
    }
    let value = history
        .heads
        .iter()
        .map(|head| &head.value)
        .find(|value| !value.is_null());
    if let Some(value) = value {
        let list = value
            .get("list_id")
            .or_else(|| value.get("id"))
            .and_then(|value| value.as_str())
            .unwrap_or("Checklist");
        let item = value
            .get("item_id")
            .or_else(|| value.get("text"))
            .and_then(|value| value.as_str());
        return concise(
            &item
                .map(|item| format!("{list} · {item}"))
                .unwrap_or_else(|| list.into()),
        );
    }
    "Removed checklist".into()
}
fn item_conflicted(sync: &SyncStatus, list: &str, item: &str) -> bool {
    sync.conflicts.iter().any(|(key, history)| {
        key.starts_with("checklists/progress/")
            && history.heads.iter().any(|head| {
                head.value.get("list_id").and_then(|value| value.as_str()) == Some(list)
                    && head.value.get("item_id").and_then(|value| value.as_str()) == Some(item)
            })
    })
}
fn item_complete(sync: &SyncStatus, list: &str, item: &Item) -> bool {
    item.checked && !item_conflicted(sync, list, &item.id)
}
fn id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| "Cannot generate a checklist ID".to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
#[component]
pub(super) fn ChecklistsTab(theme: ThemeConfig) -> Element {
    let stamp = crate::app::session_view::use_access_stamp();
    if crate::auth::can_view_checklists() && stamp.login == crate::auth::login_generation() {
        rsx! { for (login_key, login) in crate::telemetry_dashboard::list_keys::keyed([stamp.login], u64::to_string) {
            ChecklistViews { key: "{login_key}", theme: theme.clone(), login, grants: stamp.grants }
        } }
    } else {
        rsx! {}
    }
}

#[component]
fn ChecklistViews(theme: ThemeConfig, login: u64, grants: u64) -> Element {
    let mut draft = use_signal(|| None::<editor::Draft>);
    let mut last_seen_grants = use_signal(|| grants);
    let previous = *last_seen_grants.peek();
    if previous != grants {
        last_seen_grants.set(grants);
    }
    let scope = super::station_mode_observer::connection_view_key();
    let authorized = login == crate::auth::login_generation() && crate::auth::is_admin();
    let retirement = draft
        .peek()
        .as_ref()
        .and_then(|edit| edit.retirement(grants, &scope));
    if draft.peek().is_some()
        && (!authorized
            || !editor::observed_grants(previous, grants)
            || retirement == Some(editor::Retirement::ConnectionOrPolicy))
    {
        draft.set(None);
    } else if retirement == Some(editor::Retirement::GrantRefresh) {
        if let Some(edit) = draft.write().as_mut() {
            edit.keep_titles();
        }
    }
    rsx! {
        style {{include_str!("checklists.css")}}
        main { class:"gs26-checklists gs26-page",style:"color:{theme.text_primary};--checklist-panel:{theme.panel_background};--checklist-border:{theme.button_border};","aria-label":"Shared checklists",
            for (owner_key, scope) in crate::telemetry_dashboard::list_keys::keyed([scope], |scope| format!("{grants}:{scope}")) {
                ChecklistContents { key: "{owner_key}", login, grants, scope:scope.clone(), draft }
            }
            {editor::view(draft, login)}
        }
    }
}

#[component]
fn ChecklistContents(
    login: u64,
    grants: u64,
    scope: String,
    mut draft: Signal<Option<editor::Draft>>,
) -> Element {
    let requests = super::station_settings_request::use_factory();
    let mut document = use_signal(Document::default);
    let mut read_status = use_signal(|| ReadStatus::Loading);
    let mut document_owner = use_signal(|| None::<Rc<ExportOwner>>);
    let mut document_owner_generation = use_signal(|| 0_u64);
    let loaded = use_memo(move || read_status.read().is_current());
    let mut read_only = use_signal(|| false);
    let mut selected = use_signal(String::new);
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut sync_state = use_signal(SyncStatus::default);
    let auth_status = crate::auth::current_status();
    let can_sign = auth_status.authenticated
        && (auth_status.roles.iter().any(|r| r == "admin")
            || (auth_status.permissions.view_data && auth_status.permissions.sign_checklists));
    let admin = crate::auth::is_admin();
    let read_scope = scope.clone();
    use_future(move || {
        let read_scope = read_scope.clone();
        async move {
            let scope_current = || {
                let access = crate::app::session_view::access_stamp();
                access.login == login
                    && access.grants == grants
                    && login == crate::auth::login_generation()
                    && crate::auth::can_view_checklists()
                    && read_scope == super::station_mode_observer::connection_view_key()
            };
            let mut ticks = 0u64;
            while scope_current() {
                let owner = ExportOwner::capture_observer_selected(|| true);
                let prior_is_current = || {
                    document_owner
                        .read()
                        .as_ref()
                        .is_some_and(|owner| owner.is_current())
                };
                let result = http_get_json_classified::<Document>(
                    "/api/checklists",
                    owner.clone(),
                    Some(super::recording_download::ReadFailureText {
                        http: read_failure_message,
                        invalid_json: None,
                    }),
                )
                .await;
                let read_current =
                    || scope_current() && owner.as_ref().map_or(true, |owner| owner.is_current());
                // A retired read cannot publish a document or erase a later title draft.
                if read_current() {
                    match result {
                        Ok(value) => {
                            if !prior_is_current()
                                || !read_status.read().has_document()
                                || value.revision >= document.read().revision
                            {
                                if !prior_is_current() {
                                    document_owner_generation += 1;
                                    selected.set(String::new());
                                    sync_state.set(SyncStatus::default());
                                }
                                document.set(value);
                                document_owner.set(owner.as_ref().ok().cloned());
                                read_status.set(ReadStatus::Current);
                            }
                        }
                        Err(error) => {
                            if !error.transient {
                                draft.set(None);
                            }
                            let next = read_status.read().after_error(prior_is_current(), error);
                            if !next.has_document() {
                                document_owner.set(None);
                                document.set(Document::default());
                                selected.set(String::new());
                                sync_state.set(SyncStatus::default());
                            }
                            read_status.set(next);
                        }
                    }
                }
                if ticks.is_multiple_of(5)
                    && owner.is_ok()
                    && read_current()
                    && let Ok(value) = http_get_json_classified::<SyncStatus>(
                        "/api/checklists/sync",
                        owner.clone(),
                        None,
                    )
                    .await
                    && read_current()
                    && value != *sync_state.read()
                {
                    sync_state.set(value);
                }
                ticks = ticks.wrapping_add(1);
                #[cfg(target_arch = "wasm32")]
                gloo_timers::future::TimeoutFuture::new(1000).await;
                #[cfg(not(target_arch = "wasm32"))]
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        }
    });
    let current = {
        let snapshot = document.read();
        snapshot
            .checklists
            .iter()
            .find(|c| c.id == *selected.read())
            .or_else(|| snapshot.checklists.first())
            .cloned()
    };
    let current_owner = document_owner
        .read()
        .as_ref()
        .is_some_and(|owner| owner.is_current());
    let status = read_status.read();
    let visible_status = status.for_owner(current_owner);
    let current_document = visible_status.is_current();
    let show_progress = !read_only() && current_document;
    let show_file_details =
        show_file_summary(current.as_ref(), draft.read().is_some(), current_document);

    let signoffs_supported = document.read().signoffs.is_some();
    let missing = document
        .read()
        .checklists
        .iter()
        .filter(|c| {
            c.required_before_launch
                && (c
                    .items
                    .iter()
                    .any(|i| !item_complete(&sync_state.read(), &c.id, i))
                    || requires_signoff(&document.read(), c))
        })
        .count();
    rsx! {
      header {div {h2 {"Checklists"}if show_progress {p {role:"status",if document.read().enforce_before_launch{if missing==0{if signoffs_supported{"Required checklists complete and signed off"}else{"Required checklists complete"}}else{if signoffs_supported{"{missing} required checklists incomplete or unsigned — launch locked"}else{"{missing} required checklists incomplete — launch locked"}}}else{"Shared progress · launch enforcement off"}}}}
       if show_progress && admin && draft.read().is_none(){button {disabled:!*loaded.read(),onclick:move |_|{if login == crate::auth::login_generation() && crate::auth::is_admin() && document_owner.peek().as_ref().is_some_and(|owner|owner.is_current()) {
           draft.set(Some(editor::Draft::open(document.read().clone(), grants, scope.clone(), editor::Controls {requests, document, busy, message, read_status})));
           message.set(String::new());
       }},"Manage checklists"}}
      }
      if current_document && draft.read().is_none() {
       div { class:"gs-btn-row", role:"group", "aria-label":"Checklist view",
        button { class:if !read_only() {"gs-btn gs-btn--primary"} else {"gs-btn gs-btn--ghost"}, "aria-pressed":(!read_only()).to_string(), onclick:move |_| read_only.set(false), "Update progress" }
        button { class:if read_only() {"gs-btn gs-btn--primary"} else {"gs-btn gs-btn--ghost"}, "aria-pressed":read_only().to_string(), onclick:move |_| read_only.set(true), "Read only" }
       }
      }
      if !show_progress {
       {read_only::view(&document.read(), &sync_state.read(), visible_status, selected)}
      } else {
      if !message.read().is_empty(){p {role:"status","{message}"}}
      if sync_state.read().enabled {
       section {class:"gs26-checklist-sync","aria-label":"Paired checklist synchronization",
        div {class:"gs26-checklist-sync-heading",h3 {"Station sync"}span {class:"gs26-checklist-sync-badge",if !sync_state.read().ready{"Preparing"}else if sync_state.read().conflict_count>0{"Review needed"}else if sync_state.read().definition_pending||sync_state.read().durability_pending{"Pending"}else{"Shared"}}}
        if !sync_state.read().ready {p {role:"status","Preparing durable checklists. Checks will be available shortly."}}
        else if sync_state.read().durability_pending {p {role:"status","Saving checklist state. Sequence starts remain locked until storage is ready."}}
        else if sync_state.read().definition_pending {p {role:"status","Template updates are waiting for a complete reviewed version, Idle and cleared qualification. Progress stays editable."}}
        else if !sync_state.read().qualification_binding_valid {p {role:"status","Reset local qualification before using this checklist template for a procedure."}}
        if sync_state.read().definition_pending {
         if let Some(reason)=sync_state.read().pending_reason.as_ref(){
          p {class:"gs26-checklist-sync-note",role:"status","aria-label":"Pending checklist update details","{concise(reason)}"}
         }
        }
        if let Some(error)=sync_state.read().error.as_ref(){p {class:"gs26-checklist-sync-note",role:"status","{concise(error)}"}}
        if sync_state.read().conflict_count>0 {
         p {role:"status",if admin{"Choose the version to keep. Conflicting progress does not count as complete."}else{"An administrator must review conflicting updates before those items can count as complete."}}
         if admin {
          for (key,history) in &sync_state.read().conflicts {
           {let key=key.clone();let expected=Arc::new(history.clone());let label=conflict_label(&key,history);rsx!{
            article {class:"gs26-checklist-conflict",key:"{key}",h4 {"{label}"}
             div {class:"gs26-checklist-versions",
              for (index,head) in history.heads.iter().enumerate(){
               {let key=key.clone();let expected=expected.clone();let value=head.value.clone();let summary=version_summary(&value);let stations=concise(&head.clock.keys().cloned().collect::<Vec<_>>().join(", "));rsx!{
                button {disabled:*busy.read()||!sync_state.read().ready||sync_state.read().durability_pending,onclick:move |_|{
                 let request=Resolve{key:key.clone(),expected:(*expected).clone(),value:value.clone()};busy.set(true);
                 spawn(async move{let result=requests.post::<Resolve,Document>("/api/checklists/resolve",&request).await; if !requests.current(){return;} match result {Ok(value)=>{document.set(value);message.set("Reviewed version saved".into());let sync=requests.get::<SyncStatus>("/api/checklists/sync").await;if !requests.current(){return;}if let Ok(status)=sync{sync_state.set(status);}},Err(error)=>message.set(error)}busy.set(false);});
                },strong {"Use version {index+1}"}span {"{summary}"}small {"{stations}"}}
               }}
              }
             }
            }
           }}
          }
          if sync_state.read().conflict_count>sync_state.read().conflicts.len(){p {class:"gs26-checklist-sync-note","Additional conflicts will appear after these are resolved."}}
         }
        }
       }
      }
      if draft.read().is_none() {
      if document.read().checklists.is_empty(){
       p {class:"gs-empty","No checklists available."}
      }else{
       div {class:"gs26-checklist-layout",
        nav {"aria-label":"Checklists",
         for (list_key, list) in crate::telemetry_dashboard::list_keys::keyed(&document.read().checklists, |list| list.id.to_string()) {
          {let list_id=list.id.clone();let active=current.as_ref().is_some_and(|c|c.id==list.id);let complete=list.items.iter().filter(|i|item_complete(&sync_state.read(),&list.id,i)).count();rsx!{
           button {key:"{list_key}","aria-current":if active{"page"}else{"false"},onclick:move |_|selected.set(list_id.clone()),span {"{list.title}"}small {"{complete}/{list.items.len()}"}if list.required_before_launch{small {"Required"}}}
          }}
         }
        }
        if let Some(list)=current{
         section {h3 {"{list.title}"}
          if list.items.is_empty(){p {"No items in this checklist."}}
          for (item_key, item) in crate::telemetry_dashboard::list_keys::keyed(&list.items, |item| item.id.to_string()) {
           {let list_id=list.id.clone();let item_id=item.id.clone();rsx!{
            label {class:"gs26-checklist-item",key:"{item_key}",
             input {r#type:"checkbox",checked:item_complete(&sync_state.read(),&list.id,item),disabled:*busy.read()||!*loaded.read()||(sync_state.read().enabled&&(!sync_state.read().ready||sync_state.read().durability_pending))||item_conflicted(&sync_state.read(),&list.id,&item.id),onchange:move|event|{
              let request=Check{checklist_id:list_id.clone(),item_id:item_id.clone(),checked:event.checked()};busy.set(true);
              spawn(async move{let result=requests.post::<Check,Document>("/api/checklists/check",&request).await; if !requests.current(){return;} match result {Ok(value)=>{if value.revision>=document.read().revision{document.set(value);}message.set(String::new());},Err(error)=>message.set(error)}busy.set(false);});
             }}
             div {span {"{item.text}"}
              if item.completion_source.as_deref()==Some("automated_sequence"){small {"Test passed · saved automatically"}}
              else if item.completion_source.as_deref()==Some("manual_override"){if let Some(actor)=&item.completed_by{small {"Manual override by {actor}"}}}
              else if let Some(actor)=&item.completed_by{small {"Completed by {actor}"}}
              if item_conflicted(&sync_state.read(),&list.id,&item.id){small {"Conflicting shared updates · administrator review needed"}}
              if !item.checked && item.complete_on.is_some(){small {"Linked test completes this item automatically. A manual check records an override."}}
             }
            }
           }}
          }
          if signoffs_supported {
          section {class:"gs26-checklist-signoff","aria-label":"Checklist sign-off",
           super::settings::info_modal::InfoHeading {
            title:"Sign-off",level:4,
            info:"Complete all items, then an administrator or authorized reviewer must approve this checklist."
           }
           if let Some(signature)=active_signoff(&document.read(), &list) {
            p {{format!("Signed off by {} · {}", signature.signed_by, utc(signature.signed_at_ms))}}
           }else{
            {let list_id=list.id.clone();let complete=!list.items.is_empty()&&list.items.iter().all(|item|item_complete(&sync_state.read(),&list.id,item));rsx!{
             p {if complete {"Awaiting sign-off."}else{"Complete all items for sign-off."}}
             if can_sign {
              button {disabled:*busy.read()||!*loaded.read()||!complete||(sync_state.read().enabled&&(!sync_state.read().ready||sync_state.read().durability_pending||sync_state.read().definition_pending||sync_state.read().conflict_count>0)),onclick:move |_|{
               let request=Sign{checklist_id:list_id.clone(),revision:document.read().revision};busy.set(true);spawn(async move{let result=requests.post::<Sign,Document>("/api/checklists/sign",&request).await; if !requests.current(){return;} match result {Ok(value)=>{document.set(value);message.set("Checklist signed off".into());},Err(error)=>message.set(error)}busy.set(false);});
              },"Sign off checklist"}
             }
            }}
           }
           for signature in document.read().signoffs.iter().flatten().filter(|s|s.checklist_id==list.id&&s.invalidated_at_ms.is_some()) {
            p {class:"gs26-checklist-note",{format!("Previous sign-off by {} at {}; invalidated at {} when the checklist changed.", signature.signed_by, utc(signature.signed_at_ms), utc(signature.invalidated_at_ms.unwrap()))}}
           }
          }
          }else{p {class:"gs26-checklist-note","Sign-off is unavailable with this station version."}}
          p {class:"gs26-checklist-note",{format!("Progress is saved by {} and shared with signed-in devices.", crate::auth::station_name())}}
         }
        }
       }
      }
      }
      }
      {file_details::for_owner(show_file_details.then(|| document_owner_generation()))}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_summary_requires_a_current_unedited_list_with_the_station_flag() {
        let mut list = Checklist {
            title: "Desk inventory".into(),
            ..Default::default()
        };
        assert!(!show_file_summary(None, false, true));
        assert!(!show_file_summary(Some(&list), false, true));
        list.required_before_launch = true;
        assert!(show_file_summary(Some(&list), false, true));
        assert!(!show_file_summary(Some(&list), true, true));
        assert!(!show_file_summary(Some(&list), false, false));
    }

    #[test]
    fn a_saved_file_summary_retires_with_the_document_that_supplied_it() {
        use super::read_only::ReadStatus;
        let selected = Checklist {
            required_before_launch: true,
            ..Default::default()
        };
        let visible = |status: ReadStatus, current_owner| {
            show_file_summary(
                Some(&selected),
                false,
                status.for_owner(current_owner).is_current(),
            )
        };
        assert!(visible(ReadStatus::Current, true));
        assert!(!visible(ReadStatus::Current, false));
        assert!(!visible(ReadStatus::Stale("Offline".into()), true));
    }

    #[test]
    fn checklist_read_errors_show_the_station_reason_or_the_status() {
        let reason = "Sample access refused";
        for body in [
            reason,
            r#""Sample access refused""#,
            r#"{"error":"Sample access refused"}"#,
            r#"{"message":"Sample access refused"}"#,
        ] {
            assert_eq!(read_failure_message(403, body), reason);
        }
        for body in ["", "  ", r#"{"error":""}"#, r#"{"code":503}"#] {
            assert_eq!(
                read_failure_message(503, body),
                "Could not load checklists (HTTP 503)."
            );
        }
    }

    #[test]
    fn legacy_document_does_not_invent_signoff_support_or_a_launch_lock() {
        let document: Document = serde_json::from_str(r#"{"revision":1,"enforce_before_launch":true,"checklists":[{"id":"setup","title":"Setup","required_before_launch":true,"items":[]}]}"#).unwrap();
        assert!(document.signoffs.is_none());
        assert!(!requires_signoff(&document, &document.checklists[0]));
        assert!(
            serde_json::to_value(&document)
                .unwrap()
                .get("signoffs")
                .is_none()
        );
    }
    #[test]
    fn supported_empty_signoffs_still_require_approval() {
        let document: Document = serde_json::from_str(r#"{"revision":1,"enforce_before_launch":true,"signoffs":[],"checklists":[{"id":"setup","title":"Setup","required_before_launch":true,"items":[]}]}"#).unwrap();
        assert!(document.signoffs.is_some());
        assert!(requires_signoff(&document, &document.checklists[0]));
        assert_eq!(
            serde_json::to_value(&document).unwrap()["signoffs"],
            serde_json::json!([])
        );
    }

    #[test]
    fn approval_display_requires_current_content_digest_and_valid_audit() {
        use sha2::Digest;
        let list = Checklist {
            id: "setup".into(),
            title: "Setup".into(),
            items: vec![Item {
                id: "a".into(),
                text: "Inspect".into(),
                checked: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let digest: String = sha2::Sha256::digest(serde_json::to_vec(&list).unwrap())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let mut document = Document {
            checklists: vec![list.clone()],
            signoffs: Some(vec![Signoff {
                checklist_id: "setup".into(),
                signed_by: "reviewer".into(),
                content_digest: digest,
                ..Default::default()
            }]),
            ..Default::default()
        };
        assert!(active_signoff(&document, &list).is_some());
        document.signoffs.as_mut().unwrap()[0].invalidated_at_ms = Some(1);
        assert!(active_signoff(&document, &list).is_none());
        document.signoffs.as_mut().unwrap()[0].invalidated_at_ms = None;
        let mut changed = list.clone();
        changed.title = "Changed".into();
        assert!(active_signoff(&document, &changed).is_none());
    }
    #[test]
    fn reviewed_versions_keep_receipt_and_causal_context() {
        let receipt = serde_json::json!({"list_id":"setup","item_id":"test","checked":true,"completion_source":"automated_sequence","completed_by":"sequence engine","completed_at_ms":123});
        let history = History {
            heads: vec![
                Revision {
                    clock: BTreeMap::from([("rrls".into(), 3)]),
                    value: receipt.clone(),
                },
                Revision {
                    clock: BTreeMap::from([("gs".into(), 4)]),
                    value: serde_json::json!({"list_id":"setup","item_id":"test","checked":false}),
                },
            ],
        };
        let request = Resolve {
            key: "checklists/progress/example".into(),
            expected: history.clone(),
            value: receipt.clone(),
        };
        let wire = serde_json::to_value(request).unwrap();
        assert_eq!(wire["value"], receipt);
        assert_eq!(wire["expected"]["heads"].as_array().unwrap().len(), 2);
        let status = SyncStatus {
            enabled: true,
            ready: true,
            conflict_count: 1,
            conflicts: BTreeMap::from([("checklists/progress/example".into(), history.clone())]),
            ..Default::default()
        };
        assert!(item_conflicted(&status, "setup", "test"));
        let retained = Item {
            id: "test".into(),
            checked: true,
            ..Default::default()
        };
        assert!(
            !item_complete(&status, "setup", &retained),
            "retained local check cannot satisfy a shared progress conflict"
        );
        assert!(item_complete(&SyncStatus::default(), "setup", &retained));
        assert!(!item_conflicted(&status, "setup", "other"));
        assert_eq!(
            conflict_label("checklists/progress/example", &history),
            "setup · test"
        );
        assert!(version_summary(&receipt).contains("sequence engine"));
        assert_eq!(version_summary(&serde_json::Value::Null), "Removed");
    }
    #[test]
    fn conflict_preview_is_bounded_unicode_and_plain_text() {
        let text = "é".repeat(300);
        assert_eq!(concise(&text).chars().count(), 161);
        assert_eq!(
            version_summary(&serde_json::json!({"text":"<button>review</button>"})),
            "<button>review</button>"
        );
    }
}
