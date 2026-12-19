//! The Replay landing page and its replacement-recording dialog share one saved catalogue.
use super::{CSS, Flights, Recording, Row, Store, catalogue, js_eval};
use crate::auth;
use crate::telemetry_dashboard::{
    FRONTEND_NETWORK_METRICS_STATE, HEADER_CLOCK_TICK, PREFERRED_CLOCK_24H, UrlConfig, WS_EPOCH,
    recording_download::{
        ExportOwner, ReadFailureText, saved_json_classified, use_export_lifetime,
    },
    station_settings_request::archive_read_error,
};
use dioxus::prelude::*;
use serde::de::DeserializeOwned;
use std::{
    cmp::Reverse,
    collections::BTreeMap,
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
};
use time::Date;

static NEXT_PICKER: AtomicUsize = AtomicUsize::new(1);

struct SavedRow {
    row: Row,
    kind: &'static str,
}

fn saved_days(
    records: &[Recording],
    store: Option<&Store>,
    search: &str,
) -> BTreeMap<Reverse<Option<Date>>, Vec<SavedRow>> {
    // An index entry proves that this ID is selectable. Store metadata can enrich it,
    // but a store-only ID or alternate source must never create a choice.
    let records: Vec<_> = records
        .iter()
        .filter(|r| {
            !r.active
                && !r.id.trim().is_empty()
                && matches!(r.kind.as_deref(), Some("capture" | "legacy"))
        })
        .cloned()
        .collect();
    let by_id: BTreeMap<_, _> = records.iter().map(|r| (r.id.as_str(), r)).collect();
    let groups = catalogue::folders(&records, &Flights::default(), store, "", false);
    let query = search.trim().to_lowercase();
    let mut days = BTreeMap::new();
    for (day, kinds) in groups.into_values().flatten() {
        for row in kinds.into_values().flatten() {
            let record = by_id[row.id.as_str()];
            let kind = match row.kind {
                catalogue::Kind::TestFire => "Test fire",
                catalogue::Kind::Hitl => "HITL run",
                catalogue::Kind::Fill => "Fill",
                catalogue::Kind::Manual => "Manual recording",
                catalogue::Kind::Other => {
                    match (record.kind.as_deref(), record.event_type.as_deref()) {
                        (Some("legacy"), _) => "Legacy recording",
                        (_, Some("launch")) => "Flight capture",
                        (_, Some("fire")) => "Fire capture",
                        (_, Some("last_five_minutes")) => "Last 5 minutes",
                        _ => "Saved capture",
                    }
                }
            };
            if query.is_empty()
                || row.title.to_lowercase().contains(&query)
                || kind.to_lowercase().contains(&query)
                || row.id.to_lowercase().contains(&query)
            {
                days.entry(day)
                    .or_insert_with(Vec::new)
                    .push(SavedRow { row, kind });
            }
        }
    }
    for rows in days.values_mut() {
        rows.sort_by(|a, b| {
            b.row
                .time
                .cmp(&a.row.time)
                .then_with(|| a.row.title.cmp(&b.row.title))
                .then_with(|| a.row.id.cmp(&b.row.id))
        });
    }
    days
}

const REPLAY_CSS: &str = r#"
.gs26-replay-saved { color:var(--gs-text); background:var(--gs-surface); line-height:1.4; overflow-wrap:anywhere; }
section.gs26-replay-saved { box-sizing:border-box; padding:var(--gs-space-3,12px); min-width:0; border:1px solid var(--gs-line); border-radius:var(--gs-radius); }
.gs26-replay-saved .gs26-picker-head, .gs26-replay-saved .gs26-replay-search, .gs26-replay-saved li {
    display:flex; align-items:center; justify-content:space-between; flex-wrap:wrap; gap:var(--gs-space-2,8px);
}
.gs26-replay-saved :is(h2,h3,ol,p) { margin:0; }
.gs26-replay-saved .gs26-replay-search { margin-block:.5em; }
.gs26-replay-saved .gs26-replay-search input.gs-input[type=search] {
    flex:1 1 10em; box-sizing:border-box; width:100% !important; min-width:0; min-height:44px; font:inherit;
}
.gs26-replay-saved .gs26-picker-results { padding:.25rem; }
.gs26-replay-saved ol { list-style:none; padding:0; }
.gs26-replay-saved li { border-top:1px solid var(--gs-line); padding-block:.5em; }
.gs26-replay-saved li > div { display:grid; flex:1 1 11em; min-width:0; }
.gs26-replay-saved li span { color:var(--gs-text-muted); }
.gs26-replay-saved button.gs-btn { height:auto !important; min-height:44px; max-width:100%; font-size:inherit !important; line-height:1.4 !important; white-space:normal; overflow-wrap:anywhere; }
"#;

#[component]
pub(in crate::telemetry_dashboard) fn SavedRecordingPicker(
    on_select: EventHandler<(String, String)>,
    on_cancel: EventHandler<()>,
    on_open_file: EventHandler<dioxus::html::FileData>,
    can_cancel: bool,
) -> Element {
    let id = use_hook(|| NEXT_PICKER.fetch_add(1, Ordering::Relaxed));
    let mut search = use_signal(String::new);
    // Reopen just the station list on a new principal/station/grant. Keep credentials out
    // of DOM keys, and keep the search field and the user's focus mounted.
    let binding = use_memo(|| {
        let _ = *HEADER_CLOCK_TICK.read();
        let disconnects = FRONTEND_NETWORK_METRICS_STATE
            .lock()
            .ok()
            .map(|m| m.ws_disconnects_total);
        (
            auth::request_identity(),
            auth::can_view_data(),
            UrlConfig::base_http(),
            UrlConfig::_skip_tls_verify(),
            *WS_EPOCH.read(),
            disconnects,
        )
    });
    let generation = use_memo(move || {
        let _binding = binding.read();
        NEXT_PICKER.fetch_add(1, Ordering::Relaxed)
    });
    let allowed = binding.read().1;
    let content = rsx! {
        div { class:"gs26-picker-head", h2 { id:"r1-picker-heading-{id}", "Saved recordings" }
            if can_cancel {
                button { r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_|on_cancel.call(()), "Close" }
            }
        }
        div { class:"gs26-replay-search",
            input { class:"gs-input", r#type:"search", aria_label:"Search recordings", placeholder:"Search",
                value:"{search}", oninput:move |event| search.set(event.value()) }
            crate::telemetry_dashboard::replay::workspace::OpenFile { on_open:on_open_file }
        }
        div { class:"gs26-picker-results",
            if allowed {
                for (owner_key, _) in crate::telemetry_dashboard::list_keys::keyed([generation()], |n|n.to_string()) {
                    StationRows { key:"{owner_key}", search:search(), on_select }
                }
            } else {
                p { role:"status", "Permission to view saved recordings is required." }
            }
        }
    };
    rsx! {
        style { "{CSS}{REPLAY_CSS}" }
        if can_cancel {
            dialog { id:"r1-picker-{id}", class:"gs26-info-dialog gs26-recording-picker gs26-replay-saved",
                "data-replay-picker":"", aria_labelledby:"r1-picker-heading-{id}", aria_modal:true,
                onmounted:move |_|js_eval(&format!("(()=>{{const d=document.getElementById('r1-picker-{id}');if(d&&!d.open){{d.showModal();d.querySelector('input')?.focus()}}}})()")),
                oncancel:move |ev|{ev.prevent_default();on_cancel.call(())},
                onkeydown:move |ev| if ev.key()==Key::Escape {ev.prevent_default();ev.stop_propagation();on_cancel.call(());},
                {content}
            }
        } else {
            section { class:"gs26-recording-picker gs26-replay-saved", "data-replay-picker":"",
                aria_labelledby:"r1-picker-heading-{id}", {content} }
        }
    }
}

async fn get<T: DeserializeOwned>(
    owner: Result<Rc<ExportOwner>, String>,
    path: &'static str,
) -> Result<T, String> {
    saved_json_classified(
        path,
        owner?,
        Some(ReadFailureText {
            http: archive_read_error,
            invalid_json: Some("The station’s recording list could not be read."),
        }),
    )
    .await
    .map_err(|e| e.message)
}

#[component]
fn StationRows(search: String, on_select: EventHandler<(String, String)>) -> Element {
    let lifetime = use_export_lifetime();
    let owner = use_hook(move || {
        ExportOwner::capture_observer_selected(move || {
            lifetime.load(Ordering::Acquire) && auth::can_view_data()
        })
    });
    let mut records = use_resource({
        let owner = owner.clone();
        move || get::<Vec<Recording>>(owner.clone(), "/api/recordings")
    });
    let mut store = use_resource({
        let owner = owner.clone();
        move || get::<Store>(owner.clone(), "/api/recordings/store")
    });
    let choose = use_callback({
        let owner = owner.clone();
        move |selection| {
            if owner.as_ref().is_ok_and(|o| o.is_current()) && auth::can_view_data() {
                on_select.call(selection);
            }
        }
    });
    if !owner.as_ref().is_ok_and(|o| o.is_current()) {
        return rsx! { p { role:"status", "The station or access to recordings changed." } };
    }
    let index = records.read();
    let records = match index.as_ref() {
        None => return rsx! { p {role:"status","Loading recordings…"} },
        Some(Err(error)) => {
            return rsx! {
                p {role:"status","{error}"}
                button {r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_|{records.restart();store.restart();}, "Retry"}
            };
        }
        Some(Ok(rows)) => rows,
    };
    let metadata = store.read();
    let days = saved_days(
        records,
        metadata.as_ref().and_then(|v| v.as_ref().ok()),
        &search,
    );
    if days.is_empty() {
        return rsx! {p {role:"status", if search.trim().is_empty() {"No saved recordings."} else {"No matching recordings."}}};
    }
    let clock24 = *PREFERRED_CLOCK_24H.read();
    rsx! {
        for (date_key, (day, rows)) in crate::telemetry_dashboard::list_keys::keyed(days, |(day,_)|format!("{:?}",day.0)) {
            {let date = day.0.map(|d|d.to_string()).unwrap_or_else(||"Date unknown".into());
            rsx! {section { key:"{date_key}", aria_label:"{date}", h3 { "{date}" } ol {
                for (record_key, item) in crate::telemetry_dashboard::list_keys::keyed(rows, |item|item.row.id.clone()) {
                    {let row = item.row;
                    let time = row.time_line(clock24);
                    let choice = (row.id.clone(), row.title.clone());
                    rsx! {li { key:"{record_key}",
                        div { strong { "{row.title}" }
                            span {
                                if let Some((stamp, duration)) = time.rsplit_once(" · ") {
                                    "{stamp} · "
                                    span { class:"gs26-r1-duration", "{duration}" }
                                } else {
                                    "{time}"
                                }
                                " · {item.kind}"
                            }
                            if row.detail.contains(" · ") { span { "{row.detail}" } }
                        }
                        button { r#type:"button", class:"gs-btn gs-btn--ghost", "data-replay-pick":"{row.id}",
                            aria_label:"Open {row.title} · {time}", onclick:move |_|choose.call(choice.clone()), "Open" }
                    }}}
                }
            }}}}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn record(id: &str, kind: Option<&str>, event: &str, stamp: i64) -> Recording {
        Recording {
            id: id.into(),
            kind: kind.map(str::to_owned),
            event_type: Some(event.into()),
            start_ms: Some(stamp),
            ..Default::default()
        }
    }

    #[test]
    fn replay_picker_requires_an_explicit_closed_saved_index_row() {
        let stamp = 1_700_000_000_000;
        let mut active = record("current", Some("capture"), "launch", stamp);
        active.active = true;
        let records = [
            record(
                "protected-five-minutes",
                Some("capture"),
                "manual",
                stamp + 20,
            ),
            record("old-saved-session", Some("legacy"), "", stamp),
            active,
            record("inactive-ring", Some("rolling"), "manual", stamp),
            record("attachment", Some("attachment"), "launch", stamp),
            record("looks-saved", None, "manual", stamp),
            record("new-kind", Some("unknown"), "launch", stamp),
            record("", Some("capture"), "manual", stamp),
        ];
        let store: Store = serde_json::from_value(json!({"groups":[{"captures":[
            {"id":"protected-five-minutes", "label":"Shelf snapshot","event_type":"manual",
             "attachments":[{"id":"attachment"}]},
            {"id":"store-only","label":"Another notebook"},
            {"id":"inactive-ring","label":"Kept-looking label","event_type":"manual"}]}]}))
        .unwrap();
        let choices: Vec<_> = saved_days(&records, Some(&store), "")
            .into_values()
            .flatten()
            .map(|r| (r.row.id, r.row.title))
            .collect();
        assert_eq!(
            choices,
            [
                (
                    "protected-five-minutes".to_owned(),
                    "Shelf snapshot".to_owned()
                ),
                (
                    "old-saved-session".to_owned(),
                    "old-saved-session".to_owned()
                )
            ]
        );
        assert!(saved_days(&records, Some(&store), "Kept-looking").is_empty());
    }

    #[test]
    fn replay_picker_searches_names_and_types_and_orders_days_and_kinds_together() {
        let start = 1_700_000_000_000;
        let mut a = record("a", Some("capture"), "launch", start);
        a.label = Some("North shelf".into());
        let records = [
            a,
            record("b", Some("capture"), "hitl", start + 1),
            record("c", Some("capture"), "test_fire", start + 86_400_000),
            record("d", Some("legacy"), "", start - 1),
            record("e", Some("capture"), "last_five_minutes", start + 2),
        ];
        let days = saved_days(&records, None, "");
        assert_eq!(days.len(), 2);
        let ids = |s: &str| {
            saved_days(&records, None, s)
                .into_values()
                .flatten()
                .map(|item| item.row.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(""), ["c", "e", "b", "a", "d"]);
        assert_eq!(ids("5 minutes"), ["e"]);
        assert_eq!(ids("flight capture"), ["a"]);
        assert_eq!(ids("nOrTh ShELf"), ["a"]);
        assert_eq!(ids("hitl"), ["b"]);
        assert_eq!(ids("TEst fire"), ["c"]);
        assert_eq!(ids("legacy"), ["d"]);
        assert!(ids("absent").is_empty());
    }
}
