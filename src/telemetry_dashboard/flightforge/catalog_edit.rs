//! Explicit saved-run metadata actions. The caller mounts these only for run managers.
use dioxus::prelude::*;
use gs_sim_core::archive::RunRow;
use serde_json::json;

use super::{Bridge, Library};

#[derive(Clone, Copy, PartialEq)]
enum Action {
    None,
    Edit,
    Delete,
    Kept,
}

#[component]
pub(super) fn RowActions(row: RunRow, bridge: Bridge, library: Signal<Library>) -> Element {
    let mut action = use_signal(|| Action::None);
    match action() {
        Action::Edit => {
            rsx! { EditRun { row, bridge, library, on_close: move |_| action.set(Action::None) } }
        }
        Action::Delete => {
            rsx! { DeleteRun { row, bridge, library, on_close: move |_| action.set(Action::Kept) } }
        }
        Action::None | Action::Kept => rsx! {
            div { class: "gs-btn-row",
                button { class: "gs-btn", r#type: "button", aria_label: "Edit {row.caption()}",
                    onclick: move |_| action.set(Action::Edit), "Edit" }
                button { class: "gs-btn", r#type: "button", aria_label: "Delete {row.caption()}",
                    onmounted: move |event| async move {
                        if *action.peek() == Action::Kept {
                            let _ = event.data().set_focus(true).await;
                        }
                    },
                    onclick: move |_| action.set(Action::Delete), "Delete" }
            }
        },
    }
}

// Discard every private field on the wire. Even a fresh revision cannot protect a
// name that was already changed when this list was read.
async fn read_revision(bridge: Bridge, row: &RunRow) -> Result<u64, String> {
    let value = bridge.call("runs.get", json!({"run":row.run})).await?;
    if value["run"].as_str() != Some(&row.run)
        || value["name"].as_str() != Some(&row.name)
        || value["pinned"].as_bool() != Some(row.pinned)
    {
        return Err("The saved run changed. Refresh runs to edit it.".into());
    }
    value["revision"]
        .as_u64()
        .ok_or_else(|| "The station did not supply the saved run revision.".into())
}

#[component]
fn EditRun(
    row: RunRow,
    bridge: Bridge,
    mut library: Signal<Library>,
    on_close: EventHandler<()>,
) -> Element {
    let saved = row.clone();
    let mut name = use_signal(|| row.name.clone());
    let mut pinned = use_signal(|| row.pinned);
    let revision = use_resource(move || {
        let saved = saved.clone();
        async move { read_revision(bridge, &saved).await }
    });
    let mut busy = use_signal(|| false);
    let mut response = use_signal(|| None::<String>);
    let revision = revision.read();
    let pending = revision.is_none();
    let base = revision
        .as_ref()
        .and_then(|value| value.as_ref().ok())
        .copied();
    let feedback = if busy() {
        Some("Saving changes…".to_owned())
    } else if pending {
        Some("Reading the saved run…".to_owned())
    } else if let Some(Err(reason)) = revision.as_ref() {
        Some(reason.clone())
    } else if name.read().chars().count() > 200 {
        Some("Use a name of 200 characters or fewer.".into())
    } else if name() == row.name && pinned() == row.pinned {
        Some("No changes to save.".into())
    } else {
        None
    };
    let disabled = feedback.is_some();
    let original = row.clone();
    let save = move |_| {
        let Some(revision) = base else { return };
        if busy() || disabled {
            return;
        }
        let mut updated = original.clone();
        let mut params = json!({"run":original.run,"revision":revision});
        let new_name = name();
        if new_name != original.name {
            params["name"] = json!(new_name);
            updated.name = new_name;
        }
        if pinned() != original.pinned {
            updated.pinned = pinned();
            params["pinned"] = json!(updated.pinned);
        }
        busy.set(true);
        response.set(None);
        spawn(async move {
            let reply = bridge.call("runs.update", params).await.and_then(|value| {
                value["revision"]
                    .as_u64()
                    .filter(|next| *next > revision)
                    .ok_or_else(|| "The station did not confirm the saved revision.".to_owned())
            });
            busy.set(false);
            match reply {
                Ok(_) => {
                    {
                        let mut state = library.write();
                        state.revision = state.revision.wrapping_add(1);
                        state.notice = Some("Saved. Refresh runs to update the list order.");
                        if let Some(current) = state.loaded.as_mut().and_then(|list| {
                            list.runs.iter_mut().find(|row| row.run == updated.run)
                        }) {
                            current.name = updated.name;
                            current.pinned = updated.pinned;
                        }
                    }
                    on_close.call(());
                }
                Err(reason) => response.set(Some(reason)),
            }
        });
    };
    rsx! {
        section { class: "gs-card", aria_label: "Edit {row.caption()}",
            label { class: "gs-form-row", "Run name"
                input { r#type: "text", value: "{name}", maxlength: "200", disabled: busy() || base.is_none(),
                    oninput: move |event| name.set(event.value()) }
            }
            div { class: "gs-btn-row",
                button { class: if pinned() { "gs-btn" } else { "gs-btn gs-btn--ghost" }, r#type: "button", aria_pressed: pinned().to_string(),
                    disabled: busy() || base.is_none(), onclick: move |_| pinned.toggle(),
                    if pinned() { span { aria_hidden: "true", "✓" } }
                    "Pinned" }
            }
            if let Some(reason) = response() { p { class: "gs-notice gs-notice--warn", role: "status", "{reason}" } }
            div { class: "gs-btn-row",
                button { class: "gs-btn gs-btn--primary", r#type: "button", disabled, onclick: save, "Save changes" }
                button { class: "gs-btn", r#type: "button", disabled: busy(), onclick: move |_| on_close.call(()), "Close editor" }
            }
            if let Some(reason) = feedback { p { class: "gs-disabled-reason", role: "status", "{reason}" } }
        }
    }
}

fn deletion_confirmed(value: &serde_json::Value, id: &str) -> Result<(), String> {
    if let Some(refused) = value["refused"]
        .as_array()
        .and_then(|reasons| reasons.iter().find(|reason| reason["run"] == id))
    {
        return Err(refused["text"]
            .as_str()
            .unwrap_or("Deletion was refused.")
            .to_owned());
    }
    if value["deleted"]
        .as_array()
        .is_some_and(|deleted| deleted.iter().any(|run| run == id))
    {
        Ok(())
    } else {
        Err("The station did not confirm deletion.".into())
    }
}

fn block_delete_key(event: KeyboardEvent) {
    let key = event.key();
    if key == Key::Enter || key.to_string() == " " {
        event.prevent_default();
        event.stop_propagation();
    }
}

#[component]
fn DeleteRun(
    row: RunRow,
    bridge: Bridge,
    mut library: Signal<Library>,
    on_close: EventHandler<()>,
) -> Element {
    let mut busy = use_signal(|| false);
    let mut reason = use_signal(|| None::<String>);
    let id = row.run.clone();
    let delete = move |_| {
        if busy() {
            return;
        }
        busy.set(true);
        reason.set(None);
        let id = id.clone();
        spawn(async move {
            let reply = bridge
                .call("runs.delete", json!({"runs":[id]}))
                .await
                .and_then(|value| deletion_confirmed(&value, &id));
            match reply {
                Ok(()) => {
                    let mut state = library.write();
                    state.revision = state.revision.wrapping_add(1);
                    state.notice = Some("Run deleted.");
                    if let Some(list) = &mut state.loaded {
                        list.runs.retain(|row| row.run != id);
                    }
                }
                Err(message) => {
                    busy.set(false);
                    reason.set(Some(message));
                }
            }
        });
    };
    rsx! {
        section { class: "gs-card", aria_label: "Delete {row.caption()}",
            onkeydown: move |event| {
                if event.key() == Key::Escape && !busy() {
                    event.prevent_default();
                    event.stop_propagation();
                    on_close.call(());
                }
            },
            h4 { "Delete {row.caption()}?" }
            if let Some(reason) = reason() { p { class: "gs-notice gs-notice--warn", role: "status", "{reason}" } }
            div { class: "gs-btn-row",
                button { class: "gs-btn", r#type: "button", disabled: busy(),
                    onmounted: move |event| async move { let _ = event.data().set_focus(true).await; },
                    onclick: move |_| on_close.call(()), "Keep run" }
                button { class: "gs-btn gs-btn--danger", r#type: "button", disabled: busy(),
                    onkeydown: block_delete_key, onkeyup: block_delete_key, onclick: delete, "Delete run" }
            }
            if busy() { p { class: "gs-disabled-reason", role: "status", "Deleting the run…" } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_confirmation_for_the_selected_run_removes_it() {
        let reply =
            json!({"deleted":["r-second"],"refused":[{"run":"r-first","text":"Kept by station."}]});
        assert_eq!(
            deletion_confirmed(&reply, "r-first").unwrap_err(),
            "Kept by station."
        );
        assert!(deletion_confirmed(&reply, "r-third").is_err());
        assert!(deletion_confirmed(&reply, "r-second").is_ok());
    }
}
