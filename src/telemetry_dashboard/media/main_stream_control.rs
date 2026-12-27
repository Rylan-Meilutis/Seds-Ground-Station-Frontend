//! Publication of the station's main audience feed is an explicit manager action.
use super::neutral_request_owner;
use crate::telemetry_dashboard::{list_keys, remembered_details};
use dioxus::prelude::*;
use serde::Deserialize;

const PATH: &str = "/api/studio/main-stream";

#[derive(Clone, PartialEq, Deserialize)]
struct Change {
    revision: u64,
    live: bool,
    by: String,
    at_ms: i64,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Status {
    live: bool,
    instance_id: String,
    revision: u64,
    last_change: Option<Change>,
}

#[component]
pub(super) fn MainStreamControl() -> Element {
    let owner = neutral_request_owner::use_factory();
    let mut status = use_signal(|| None::<Status>);
    let mut confirm = use_signal(|| None::<Status>);
    let mut error = use_signal(String::new);
    let mut station_detail = use_signal(|| None::<String>);
    let mut pending = use_signal(|| false);
    let mut loaded = use_signal(|| false);
    let mut generation = use_signal(|| 0_u64);
    use_future(move || {
        owner.run(async move {
            loop {
                let request_generation = *generation.peek();
                let result = owner.get::<Status>(PATH).await;
                if owner.current() && !pending() && *generation.peek() == request_generation {
                    loaded.set(true);
                    match result {
                        Ok(snapshot) => {
                            if confirm
                                .peek()
                                .as_ref()
                                .is_some_and(|before| before != &snapshot)
                            {
                                confirm.set(None);
                            }
                            status.set(Some(snapshot));
                        }
                        Err(_) => {
                            status.set(None);
                            confirm.set(None);
                        }
                    }
                }
                #[cfg(target_arch = "wasm32")]
                gloo_timers::future::TimeoutFuture::new(3000).await;
                #[cfg(not(target_arch = "wasm32"))]
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            }
        })
    });
    if !owner.current() {
        return neutral_request_owner::retired_notice();
    }
    let mut submit = move |before: Status| {
        if pending() || !owner.current() || status.peek().as_ref() != Some(&before) {
            return;
        }
        confirm.set(None);
        pending.set(true);
        generation.with_mut(|n| *n = n.wrapping_add(1));
        error.set(String::new());
        station_detail.set(None);
        let request = serde_json::json!({"live":!before.live,"expected_revision":before.revision,"expected_instance":before.instance_id});
        owner.spawn(async move {
            match owner.post::<_, Status>(PATH, &request).await {
                Ok(updated) => status.set(Some(updated)),
                Err(reason) => {
                    status.set(None);
                    station_detail.set(super::obs_source::supplied_station_reason(&reason));
                    error.set("The station did not confirm the change.".to_string());
                }
            }
            pending.set(false);
        });
    };
    let current = status();
    let current_live = current.as_ref().is_some_and(|s| s.live);
    rsx! {
        section { class:"gs-card", "data-main-stream":"", "aria-label":"Main stream",
            h3 { "Main stream" }
            if let Some(snapshot) = current {
                p { role:"status", if snapshot.live { "Live" } else { "Stopped" } }
                if let Some(ref last) = snapshot.last_change {
                    {let stamp=crate::telemetry_dashboard::format_timestamp_ms_local_datetime(last.at_ms);let verb=if last.live {"Started"} else {"Stopped"};rsx!{
                        p { "{verb} by {last.by} · {stamp}" }
                    }}
                }
                if let Some(before) = confirm() {
                    {let label=if before.live {"Stop main stream"} else {"Start main stream"};rsx!{
                        div { role:"alertdialog", "aria-label":"{label}?", class:"gs-card",
                            p { if before.live {"Viewers will see the waiting screen."} else {"Viewers will see the programme."} }
                            div { class:"gs-btn-row",
                                button { r#type:"button", class:"gs-btn gs-btn--ghost", autofocus:true, onmounted: move |event| async move { let _ = event.data().set_focus(true).await; }, onclick:move |_|confirm.set(None),"Cancel" }
                                button { r#type:"button", class:"gs-btn gs-btn--primary", onclick:move |_|submit(before.clone()),"{label}" }
                            }
                        }
                    }}
                } else {
                    button { r#type:"button", class:"gs-btn gs-btn--primary", disabled:pending(), onclick:move |_|{error.set(String::new());station_detail.set(None);confirm.set(Some(snapshot.clone()));},
                        if current_live {"Stop main stream"} else {"Start main stream"}
                    }
                }
            } else {
                p { role:"status", if loaded() {"Main stream status unavailable."} else {"Loading main stream…"} }
            }
            if pending() { p { role:"status", class:"gs-disabled-reason", "Waiting for the station…" } }
            if status.read().is_some() { StreamHistory { revision: status.read().as_ref().map_or(0, |s| s.revision) } }
            if !error().is_empty() {
                p { role:"alert", "{error}" }
                if let Some(reason) = station_detail() {
                    crate::telemetry_dashboard::info_modal::InfoButton { title:"Station response",body:reason,full_size:true }
                }
            }
        }
    }
}

#[component]
fn StreamHistory(revision: u64) -> Element {
    const SECTION: &str = "stream-manager.main-stream-history";
    let open = remembered_details::is_open(SECTION, false);
    rsx! {
        button { class:"gs-btn gs-btn--ghost", aria_expanded:open.to_string(), onclick:move |_| remembered_details::save(SECTION, !open),
            if open { "Hide stream history" } else { "Stream history" }
        }
        if open {
            // A new journal revision returns the open history to its latest page.
            for (history_key, _) in list_keys::keyed([revision], u64::to_string) {
                HistoryPage { key:"{history_key}" }
            }
        }
    }
}

#[component]
fn HistoryPage() -> Element {
    let owner = neutral_request_owner::use_factory();
    let mut before = use_signal(|| None::<u64>);
    let results = use_resource(move || {
        let path = match before() {
            Some(boundary) => format!("{PATH}/history?before={boundary}"),
            None => format!("{PATH}/history"),
        };
        owner.get::<Vec<Change>>(&path)
    });
    match &*results.read() {
        Some(Ok(changes)) if changes.is_empty() => rsx! {
            p {role:"status","No stream changes recorded."}
            if before().is_some() {button {class:"gs-btn gs-btn--ghost",onclick:move |_|before.set(None),"Latest changes"}}
        },
        Some(Ok(changes)) => {
            let next = changes
                .last()
                .map(|c| c.revision)
                .filter(|_| changes.len() == 100);
            rsx! {
                ul { aria_label:"Stream history",
                    for (row_key, change) in list_keys::keyed(changes, |change| change.revision.to_string()) {
                        li { key:"{row_key}",
                            {
                                let verb = if change.live { "Started" } else { "Stopped" };
                                let stamp = crate::telemetry_dashboard::format_timestamp_ms_local_datetime(change.at_ms);
                                format!("{verb} by {} · {stamp}", change.by)
                            }
                        }
                    }
                }
                if let Some(boundary)=next {button {class:"gs-btn gs-btn--ghost",onclick:move |_|before.set(Some(boundary)),"Older changes"}}
                if before().is_some() {button {class:"gs-btn gs-btn--ghost",onclick:move |_|before.set(None),"Latest changes"}}
            }
        }
        Some(Err(_)) => rsx! {p {role:"status","Stream history unavailable."}},
        None => rsx! {p {role:"status","Loading stream history…"}},
    }
}
