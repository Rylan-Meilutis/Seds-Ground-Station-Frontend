//! Station-owned saved data. This grant is independent of Actions.
//! Collect a selection without changing the active download, replay or comparison.
use super::{
    WS_CONNECTED_SIGNAL, WS_EPOCH,
    recording_download::{self, ExportOwner},
    settings_access,
};
use crate::app::session_view::{AccessStamp, access_stamp};
use dioxus::prelude::*;
use model::Item;
use std::{collections::BTreeSet, rc::Rc, sync::atomic::Ordering};

mod dialog;
mod model;
mod plan_view;
pub(super) use dialog::ReviewDialog;
pub(super) use model::Kind;
pub(super) use model::MAX_ITEMS;

const STYLE: &str = include_str!("saved_data.css");
const PREVIEW: &str = "/api/data/delete/preview";
const DELETE: &str = "/api/data/delete";

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Recording => "recording",
            Self::FireArchive => "fire_archive",
            Self::SimRun => "sim_run",
        }
    }
}

// Require the actual setting for this station and account, even for administrators.
// A missing route, duplicated grant or an older station never enables deletion.
fn advertised(access: &settings_access::Access) -> bool {
    let mut entries = access
        .settings
        .iter()
        .filter(|setting| setting.id == "delete_saved_data");
    entries
        .next()
        .is_some_and(|setting| setting.editable && setting.section == "flight")
        && entries.next().is_none()
}

// All panels in a window share a station session. A negative recheck invalidates
// every earlier grant, including checks that have not yet finished. A retry
// starts new read-only checks without restoring an earlier selection.
static INVALIDATED: GlobalSignal<u64> = Signal::global(|| 0);
static RETRY: GlobalSignal<u64> = Signal::global(|| 0);

#[derive(Clone, Copy, PartialEq)]
enum Unavailable {
    Denied,
    Unconfirmed,
}

impl Unavailable {
    fn message(self) -> &'static str {
        match self {
            Self::Denied => "The station has not granted permission to delete saved data.",
            Self::Unconfirmed => "The station could not confirm permission to delete saved data.",
        }
    }
}

// The no-redirect transport prefixes each HTTP refusal with its status. Only
// that prefix is authoritative. Do not interpret or show text from the body.
fn access_refused(message: &str) -> bool {
    message.starts_with("HTTP 401:") || message.starts_with("HTTP 403:")
}

async fn check_access(owner: Rc<ExportOwner>) -> Result<(), Unavailable> {
    let read = recording_download::saved_json_classified::<settings_access::Access>(
        settings_access::PATH,
        owner.clone(),
        Some(recording_download::ReadFailureText {
            http: |status, _| format!("HTTP {status}:"),
            invalid_json: Some("Invalid settings list"),
        }),
    );
    let grant =
        super::station_settings_request::bounded(async { read.await.map_err(|e| e.message) }).await;
    match grant {
        Ok(access) if owner.is_current() && advertised(&access) => Ok(()),
        Ok(_) => Err(Unavailable::Denied),
        Err(message) if access_refused(&message) => Err(Unavailable::Denied),
        Err(_) => Err(Unavailable::Unconfirmed),
    }
}

fn invalidate_grants() {
    let next = (*INVALIDATED.peek()).wrapping_add(1);
    *INVALIDATED.write() = next;
}

// A station can withdraw just this grant without changing the public
// session or the socket. Bind pending reads and reviews to that change too.
#[derive(Clone, PartialEq)]
struct Account {
    socket: u64,
    identity: String,
    access: AccessStamp,
}

fn account() -> Option<Account> {
    (*WS_CONNECTED_SIGNAL.read() && crate::auth::can_view_data()).then(|| Account {
        socket: *WS_EPOCH.read(),
        identity: settings_access::identity(),
        access: access_stamp(),
    })
}

struct Grant {
    epoch: u64,
    account: Account,
    owner: Rc<ExportOwner>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Controls {
    kind: Kind,
    collection: dioxus::core::ScopeId,
    grant: Signal<Option<Grant>>,
    selected: Signal<BTreeSet<String>>,
    unavailable: Signal<Option<Unavailable>>,
    review: Signal<Vec<Item>>,
    turn: Signal<u64>,
}

pub(super) fn use_controls(kind: Kind) -> Controls {
    let lifetime = recording_download::use_export_lifetime();
    let mut grant = use_signal(|| None);
    let mut selected = use_signal(BTreeSet::new);
    let mut unavailable = use_signal(|| None);
    let mut review = use_signal(Vec::new);
    let mut turn = use_signal(|| 0u64);
    let identity = use_memo(account);
    use_effect(move || {
        let current = identity();
        let _retry = *RETRY.read();
        let epoch = *INVALIDATED.peek();
        let tick = (*turn.peek()).wrapping_add(1);
        turn.set(tick);
        grant.set(None);
        unavailable.set(None);
        selected.set(BTreeSet::new());
        review.set(Vec::new());
        let Some(original) = current else { return };
        let alive = lifetime.clone();
        let Ok(owner) =
            ExportOwner::capture_ordinary_selected(move || alive.load(Ordering::Acquire))
        else {
            return;
        };
        spawn(async move {
            let access = check_access(owner.clone()).await;
            if *turn.peek() != tick
                || *INVALIDATED.peek() != epoch
                || account().as_ref() != Some(&original)
                || !owner.is_current()
            {
                return;
            }
            match access {
                Ok(()) => grant.set(Some(Grant {
                    epoch,
                    account: original,
                    owner,
                })),
                Err(reason) => {
                    // A second collection can discover a change while the first is
                    // still mounted or awaiting its earlier access response.
                    invalidate_grants();
                    if reason == Unavailable::Unconfirmed {
                        unavailable.set(Some(reason));
                    }
                }
            }
        });
    });
    Controls {
        kind,
        collection: dioxus::core::current_scope_id(),
        grant,
        unavailable,
        selected,
        review,
        turn,
    }
}

impl Controls {
    fn owner(self) -> Option<Rc<ExportOwner>> {
        let original = self.grant.read();
        let grant = original.as_ref()?;
        (grant.epoch == *INVALIDATED.read()
            && account().as_ref() == Some(&grant.account)
            && grant.owner.is_current())
        .then(|| grant.owner.clone())
    }

    pub(super) fn allowed(self) -> bool {
        self.owner().is_some()
    }
    pub(super) fn busy(self) -> bool {
        !self.review.read().is_empty()
    }

    pub(super) fn open(mut self, ids: Vec<String>) {
        if !self.allowed() || self.busy() {
            return;
        }
        let items = ids
            .into_iter()
            .map(|id| Item {
                kind: self.kind,
                id,
            })
            .collect();
        let Ok(body) = model::DeleteRequest::new(items, model::Flags::default()) else {
            return;
        };
        // Capture the invoking button before the busy state disables it.
        super::js_eval(
            "document.activeElement?.closest('button')?.setAttribute('data-delete-return','')",
        );
        self.advance();
        self.review.set(body.items);
    }

    fn advance(&mut self) {
        let next = (*self.turn.peek()).wrapping_add(1);
        self.turn.set(next);
    }

    fn revoke(mut self, reason: Unavailable) {
        invalidate_grants();
        self.grant.set(None);
        self.selected.set(BTreeSet::new());
        self.unavailable.set(Some(reason));
        self.close();
    }

    fn retry(mut self) {
        if self.unavailable.peek().is_none() || account().is_none() {
            return;
        }
        self.unavailable.set(None);
        let next = (*RETRY.peek()).wrapping_add(1);
        *RETRY.write() = next;
    }

    fn close(mut self) {
        self.advance();
        self.review.set(Vec::new());
    }

    fn current(self, turn: u64) -> bool {
        self.turn.try_peek().is_ok_and(|id| *id == turn) && self.allowed() && self.busy()
    }

    fn track_focus() {
        super::js_eval(include_str!("selection_focus.js"));
    }

    fn choose(mut self, id: &str, wanted: bool) {
        if !self.allowed() || self.busy() || id.trim().is_empty() {
            return;
        }
        let mut chosen = self.selected.write();
        if !wanted {
            chosen.remove(id);
        } else if chosen.len() < MAX_ITEMS {
            chosen.insert(id.to_owned());
        }
    }

    /// A row's checkbox has no relationship to the picker used for exporting.
    pub(super) fn row(self, id: &str, name: &str, unavailable: bool) -> Element {
        if !self.allowed() || id.trim().is_empty() {
            return rsx! {};
        }
        let kind = self.kind.key();
        let label = if name.trim().is_empty() { id } else { name };
        let disabled = unavailable || self.busy();
        let checked = self.selected.read().contains(id);
        let at_limit = !checked && self.selected.read().len() >= MAX_ITEMS;
        let checkbox = id.to_owned();
        let target = checkbox.clone();
        rsx! {
            div { class:"gs-btn-row gs26-delete-item", "data-delete-kind":kind,
                onfocusin:move |_|Self::track_focus(),
                label {
                    input {r#type:"checkbox", "data-delete-pick":"{id}", checked,
                        disabled:disabled||at_limit,aria_label:"Select {label} for deletion",
                        onchange:move|ev|self.choose(&checkbox,ev.checked())}
                    "Select"
                }
                button {class:"gs-btn gs-btn--ghost",r#type:"button",disabled,
                    "data-delete-item":"{id}",aria_label:"Delete {label}",aria_haspopup:"dialog",
                    onclick:move |_|self.open(vec![target.clone()]), "Delete" }
            }
        }
    }

    /// Keep the action bound to the currently listed IDs. Never silently drop an
    /// unreachable member and submit a different selection.
    pub(super) fn toolbar(mut self, available: BTreeSet<String>, unavailable: bool) -> Element {
        if !self.allowed() || available.is_empty() && self.selected.read().is_empty() {
            return rsx! {};
        }
        let kind = self.kind.key();
        let ids = self.selected.read().clone();
        let count = ids.len();
        let changed = !ids.is_subset(&available);
        let busy = self.busy() || unavailable;
        rsx! {
            style { {STYLE} }
            div { class:"gs-btn-row gs26-delete-selection", "data-delete-kind":kind,
                onfocusin:move |_|Self::track_focus(),
                if changed {
                    p {role:"status","The list changed. Clear the selection and choose the records again."}
                }
                if count>=MAX_ITEMS {p {role:"status","Select up to {MAX_ITEMS} records at a time."}}
                button {class:"gs-btn gs-btn--ghost",r#type:"button",disabled:busy||changed||count==0,
                    "data-delete-selected":"",aria_haspopup:"dialog",
                    onclick:move |_|self.open(ids.iter().cloned().collect()),
                    if count==0 {"Delete selected"} else {"Delete selected ({count})"}
                }
                if count>0 {
                    button {class:"gs-btn gs-btn--ghost",r#type:"button",disabled:busy,
                        onclick:move |_|self.selected.set(BTreeSet::new()),"Clear selection"}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_direct_auth_refusal_is_treated_as_a_denied_delete() {
        for failure in ["HTTP 401:", "HTTP 403: denied"] {
            assert!(access_refused(failure));
        }
        for failure in [
            "HTTP 4030: invalid",
            "HTTP 409: HTTP 403: nested",
            "Settings request timed out",
            "decode failed at line 1",
            "HTTP 500: not authorized",
        ] {
            assert!(!access_refused(failure));
        }
    }

    #[test]
    fn one_current_station_grant_is_required() {
        let yes = json!({"section":"flight","id":"delete_saved_data","editable":true});
        let advertised_by =
            |settings| advertised(&serde_json::from_value(json!({"settings":settings})).unwrap());
        assert!(advertised_by(vec![yes.clone()]));
        for entries in [
            vec![],
            vec![yes.clone(), yes],
            vec![json!({"section":"flight","id":"delete_saved_data","editable":false})],
            vec![json!({"section":"flight","id":"other","editable":true})],
            vec![json!({"section":"other","id":"delete_saved_data","editable":true})],
        ] {
            assert!(!advertised_by(entries));
        }
    }
}
