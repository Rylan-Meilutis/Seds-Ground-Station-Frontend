//! Recording downloads page, range/clock selection and the system clock settings.
use super::*;
use crate::telemetry_dashboard::recording::recording_picker::{
    Choice, RecordingPicker, recording_label,
};

pub(in crate::telemetry_dashboard) fn input_utc_ms(value: &str) -> Result<i64, String> {
    let format = time::macros::format_description!("[year]-[month]-[day]T[hour]:[minute]");
    let date = time::PrimitiveDateTime::parse(value, format)
        .map_err(|_| "Choose a valid UTC date and time.".to_string())?;
    i64::try_from(date.assume_utc().unix_timestamp_nanos() / 1_000_000).map_err(|e| e.to_string())
}

pub(super) fn range_path(start: &str, end: &str) -> Result<String, String> {
    let start = input_utc_ms(start)?;
    let end = input_utc_ms(end)?;
    if start < 0 || end <= start {
        return Err("End time must be later than start time.".into());
    }
    Ok(format!("/api/recordings/csv?start_ms={start}&end_ms={end}"))
}

#[derive(Clone, Deserialize)]
pub(super) struct ClockStatus {
    pub(super) utc_ms: u64,
    pub(super) network_utc_ms: Option<i64>,
    pub(super) can_set_system_time: bool,
    #[serde(default)]
    pub(super) set_system_time_permission: bool,
    #[serde(default)]
    pub(super) system_time_unavailable_reason: Option<String>,
    /// SEDSnet 6 time base; missing from older backends.
    #[serde(default)]
    pub(super) network_time_base: Option<NetworkTimeBase>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct NetworkTimeBase {
    pub(super) epoch: u16,
    pub(super) newest_seen_epoch: u16,
    pub(super) holding: bool,
    pub(super) steps_allowed: bool,
    pub(super) steps: u32,
    pub(super) last_step: Option<NetworkTimeStep>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct NetworkTimeStep {
    pub(super) delta_ms: i64,
    pub(super) reason: String,
    pub(super) age_ms: u64,
}

pub(super) fn span_text(ms: u64) -> String {
    match ms {
        0..10_000 => format!("{ms} ms"),
        10_000..120_000 => format!("{} s", ms / 1000),
        120_000..7_200_000 => format!("{} min", ms / 60_000),
        _ => format!("{:.1} h", ms as f64 / 3_600_000.0),
    }
}

/// Status lines for the network time base: epoch, step policy, last step.
pub(super) fn time_base_lines(base: &NetworkTimeBase) -> Vec<String> {
    let mut epoch = format!("Time base: epoch {}", base.epoch);
    if base.newest_seen_epoch > base.epoch {
        epoch += &format!(" (re-anchoring to epoch {})", base.newest_seen_epoch);
    }
    if base.holding {
        epoch += ", holding until its source adopts this epoch";
    }
    let policy = if base.steps_allowed {
        "Steps allowed: corrections over 1 s step at once; smaller ones slew at 20 ppm."
    } else {
        "Steps inhibited (Armed through Recovery): every correction slews at 20 ppm."
    };
    let mut lines = vec![epoch, policy.to_string()];
    lines.push(match &base.last_step {
        Some(step) => format!(
            "Last step: {}{} ({}), {} ago; {} steps since start",
            if step.delta_ms < 0 { "-" } else { "+" },
            span_text(step.delta_ms.unsigned_abs()),
            step.reason.replace('_', " "),
            span_text(step.age_ms),
            base.steps
        ),
        None => "No network clock step since start".to_string(),
    });
    lines
}

pub(super) fn utc_label(ms: i128) -> String {
    time::OffsetDateTime::from_unix_timestamp_nanos(ms * 1_000_000)
        .map(|d| format!("{d} (UTC)"))
        .unwrap_or_else(|_| "Unknown".into())
}

pub(super) fn client_now_ms() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64
    }
}

#[component]
pub(super) fn RangeAndClock() -> Element {
    let mut start = use_signal(String::new);
    let mut end = use_signal(String::new);
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    rsx! {
        fieldset {
            legend { "Export a time range from all local recordings" }
            label { "Start (UTC, inclusive) " input { r#type:"datetime-local", value:"{start}", oninput: move |e| start.set(e.value()) } }
            label { "End (UTC, exclusive) " input { r#type:"datetime-local", value:"{end}", oninput: move |e| end.set(e.value()) } }
            button { disabled:busy(), onclick:move |_| {
                match range_path(&start(), &end()) {
                    Err(e) => message.set(e),
                    Ok(path) => { let owner=match ExportOwner::capture(){Ok(owner)=>owner,Err(error)=>{message.set(error);return;}}; busy.set(true); spawn(async move {
                        let result=download_csv_path_owned(&path, "telemetry-range.csv",owner.clone()).await;
                        if owner.is_current(){message.set(result.unwrap_or_else(|error|format!("Export failed: {error}")));} busy.set(false);
                    }); }
                }
            }, "Download date-range CSV" }
            p { "Automatically searches saved database contents. Old data recorded with a wrong clock remains under its original timestamp; use a session download below if needed." }
        }
        p { role: "status", "{message}" }
    }
}

#[component]
pub fn SystemClockSettings() -> Element {
    let settings_owner = super::super::station_settings_request::use_factory();
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut clock = use_signal(|| None::<ClockStatus>);
    let mut refresh = use_signal(|| 0u32);
    let mut confirmed = use_signal(|| false);
    let mut manual = use_signal(String::new);
    use_effect(move || {
        let _ = refresh();
        spawn(async move {
            match settings_owner.get::<ClockStatus>("/api/system/time").await {
                Ok(c) => clock.set(Some(c)),
                Err(_) if !settings_owner.current() => (),
                Err(e) => message.set(format!("Could not read station clock: {e}")),
            }
        });
    });
    let can_set = clock.read().as_ref().is_some_and(|c| c.can_set_system_time);
    let has_network = clock
        .read()
        .as_ref()
        .is_some_and(|c| c.network_utc_ms.is_some());
    let mut sync = move |body: serde_json::Value| {
        let from = clock.peek().as_ref().map_or_else(
            || "the station's current clock".to_string(),
            |c| format!("OS clock {}", utc_label(c.utc_ms as i128)),
        );
        let to = match body["utc_ms"].as_i64() {
            Some(ms) => format!("OS and network clock {}", utc_label(ms as i128)),
            None => "OS clock set to the current network UTC".to_string(),
        };
        busy.set(true);
        spawn(async move {
            let Some(asked) =
                crate::telemetry_dashboard::setting_confirm::ask("station_clocks", from, to).await
            else {
                busy.set(false);
                return;
            };
            match settings_owner
                .post::<_, ClockStatus>("/api/system/time", &body)
                .await
            {
                Ok(c) => {
                    asked.record();
                    clock.set(Some(c));
                    confirmed.set(false);
                    message.set("OS clock updated immediately. Network UTC source accepted; network time steps to it if over 1 s off while steps are allowed, otherwise slews.".into());
                }
                Err(_) if !settings_owner.current() => return,
                Err(e) => message.set(format!("Clock update failed: {e}")),
            }
            busy.set(false);
        });
    };
    rsx! {
           section { class: "system-clock-settings",
               h3 { "Station system date/time" }
               if let Some(c) = clock.read().as_ref() {
                   p { "OS: {utc_label(c.utc_ms as i128)}" }
                   if let Some(network) = c.network_utc_ms { p { "Network: {utc_label(network as i128)}" } }
                   if let Some(base) = &c.network_time_base {
                       for line in time_base_lines(base) { p { "{line}" } }
                   }
               }
               button { disabled:busy(), onclick:move |_| refresh += 1, "Refresh time and permission" }
               if can_set {
                   p { "OS updates immediately. Network time steps to a correction over 1 s while steps are allowed (Startup/Idle); otherwise it slews." }
                   crate::telemetry_dashboard::RememberedDetails {
                       section_id: "export.clock_sync_help",
                       summary: rsx! { "About clock synchronization" },
                       p { "A network correction over 1 s steps the network clock at once and starts a new time-base epoch while steps are allowed (Startup/Idle); smaller corrections, and every correction from Armed through Recovery, slew at 20 ppm. Monotonic timers are preserved. NTP settings remain unchanged. A large OS clock change may require signing in again." }
                   }
                   label { input { r#type:"checkbox", checked:confirmed(), onchange:move |e| confirmed.set(e.checked()) } "Change this station’s system clock" }
                   button { disabled:busy() || !confirmed(), onclick:move |_| sync(serde_json::json!({"source":"client","utc_ms":client_now_ms()})), "Set OS + network from this device" }
                   button { disabled:busy() || !confirmed() || !has_network, onclick:move |_| sync(serde_json::json!({"source":"network"})), "Set OS from current network UTC" }
                   label { "Set date/time (UTC) " input { r#type:"datetime-local", value:"{manual}", oninput:move |e| manual.set(e.value()) } }
                   button { disabled:busy() || !confirmed(), onclick:move |_| {
                       match input_utc_ms(&manual()) { Ok(ms)=>sync(serde_json::json!({"source":"client","utc_ms":ms})), Err(_) if !settings_owner.current() => (),
    Err(e) =>message.set(e) }
                   }, "Set selected date/time" }
               } else if let Some(c) = clock.read().as_ref() {
                   if !c.set_system_time_permission { p { "Set System Date/Time permission is required." } }
                   else if let Some(reason) = &c.system_time_unavailable_reason { p { "{reason}" } }
                   else { p { "OS clock updates are unavailable on this host." } }
               }
           }
           p { role:"status", "{message}" }
       }
}

const RECORDING_LAYOUT_CSS: &str = "
[data-recording-downloads] {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--gs-space-3);
}
[data-recording-downloads] .gs26-recording-export-buttons {
    display: flex;
    flex-wrap: wrap;
}
[data-recording-downloads] .gs26-recording-export-buttons > button {
    width: auto;
    max-width: 100%;
}
[data-recording-downloads] .gs26-recording-export-buttons > .gs26-picker-trigger {
    height: auto !important;
    white-space: normal;
    line-height: 1.4 !important;
    overflow-wrap: anywhere;
    overflow: visible;
    text-overflow: clip;
}
[data-recording-downloads] > .gs-card {
    justify-self: start;
    max-inline-size: 100%;
    grid-template-columns: minmax(0, 1fr);
}
[data-recording-downloads] .gs26-recording-export-buttons ~ p { margin: 0; }
[data-saved-reports-link] > button {
    justify-self: start;
    width: auto;
    max-width: 100%;
    height: auto !important;
    line-height: 1.4 !important;
    white-space: normal;
}
";

#[component]
pub fn RecordingDownloads(theme: ThemeConfig, on_open_reports: EventHandler<()>) -> Element {
    let mut recordings = use_signal(Vec::<Recording>::new);
    let mut list_unavailable = use_signal(|| false);
    let mut selected = use_signal(String::new);
    let mut status = use_signal(String::new);
    let mut loading = use_signal(|| false);
    let mut downloading = use_signal(|| false);
    let mut refresh = use_signal(|| 0u32);
    let mut selection_epoch = use_signal(|| 1u64);
    let mut list_owner = use_signal(|| None::<std::rc::Rc<ExportOwner>>);
    let mut query_epoch = use_signal(|| 1u64);
    let mut clear_selection = move || {
        downloading.set(false);
        selection_epoch.set(selection_epoch.with_peek(|epoch| epoch.saturating_add(1)));
        selected.set(String::new());
        recordings.set(Vec::new());
        list_unavailable.set(true);
    };
    // The recording open in the saved-data replay (never live data).
    let replay_page = use_context::<crate::telemetry_dashboard::replay::workspace::Navigation>();
    let open_replay = use_callback(move |id: String| {
        if !list_owner
            .peek()
            .as_ref()
            .is_some_and(|owner| owner.is_current())
        {
            status.set("Refresh the list to open a recording.".to_owned());
            return;
        }
        let title = recordings
            .peek()
            .iter()
            .find(|row| row.id == id)
            .and_then(|row| row.label.clone())
            .unwrap_or_else(|| id.clone());
        replay_page.open(id, title);
    });
    let mut reviewing = use_signal(|| None::<String>);
    use_future(move || async move {
        loop {
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(200).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            let retired = list_owner
                .peek()
                .as_ref()
                .is_some_and(|owner| !owner.is_current());
            if retired {
                list_owner.set(None);
                query_epoch.set(query_epoch.with_peek(|epoch| epoch.saturating_add(1)));
                loading.set(false);
                clear_selection();
                status.set("Station or login changed. Refresh recordings before exporting.".into());
            }
        }
    });
    use_effect(move || {
        let _ = refresh();
        // Check the original owner before advancing the query. Otherwise a
        // fast retry could adopt an earlier account's selection on a 503.
        if list_owner.peek().as_ref().is_some_and(|o| !o.is_current()) {
            clear_selection();
        }
        let expected_query = (*query_epoch.peek()).saturating_add(1);
        query_epoch.set(expected_query);
        let owner = match ExportOwner::capture_selected(move || {
            expected_query != u64::MAX
                && query_epoch
                    .try_peek()
                    .is_ok_and(|epoch| *epoch == expected_query)
        }) {
            Ok(owner) => owner,
            Err(error) => {
                list_owner.set(None);
                loading.set(false);
                clear_selection();
                status.set(error);
                return;
            }
        };
        list_owner.set(Some(owner.clone()));
        list_unavailable.set(false);
        loading.set(true);
        spawn(async move {
            let result = saved_json_classified::<Vec<Recording>>(
                "/api/recordings",
                owner.clone(),
                Some(ReadFailureText {
                    http: super::super::station_settings_request::archive_read_error,
                    invalid_json: Some("The recording list is unreadable."),
                }),
            )
            .await;
            if !owner.is_current() {
                return;
            }
            let (replacement, error) = recording_refresh(result);
            if let Some(next) = replacement {
                let choice = choose_recording(&next, &selected.read());
                if choice != selected() {
                    downloading.set(false);
                    selection_epoch.set(selection_epoch().saturating_add(1));
                }
                selected.set(choice);
                recordings.set(next);
            }
            list_unavailable.set(error.is_some());
            status.set(error.map_or_else(String::new, |reason| {
                format!("Could not load recordings. {reason}")
            }));
            loading.set(false);
        });
    });
    rsx! {
        section { "data-recording-downloads": "",
            style { {RECORDING_LAYOUT_CSS} }
            h2 { "Data Export" }
            section { class: "gs-card", aria_label: "Recording selection",
                header { class: "gs-section-header", h3 { "1. Choose a recording" } }
                crate::telemetry_dashboard::RememberedDetails { section_id: "export.whats_included", class:"gs-info", summary: rsx! {"What's included"},
                    div {
                        p { "Available in Test Fire, HITL, Integrated ground test and normal mode. The station records all the time into a rolling store; launches, aborts and every station sequence are also saved as protected event captures. Pick any of them below." }
                        p { class:"gs26-igt-export-note", "Integrated ground test recordings: the full CSV ends with a data_provenance column. simulated marks replayed flight data (SIM_SAMPLE rows, and FC flight states while the FC replayed); real marks board data; ground_station marks station rows. Other recordings keep the usual columns." }
                        p { "Full recording CSV includes every saved row with source identity, receive/source timestamps, values and payload bytes. Select channels and a formatter below to focus the export. A rolling segment that is still being written exports the rows committed so far; event captures are complete once listed." }
                    }
                }
                div { class:"gs26-recording-export-buttons gs-btn-row",
                    RecordingPicker { id:"recording-picker-export", label:"Recording to download",
                        selected:selected(), recordings:recordings(), clearable:true, disabled:loading() || downloading(), unavailable:list_unavailable(),
                        onchoice:move |choice| {
                            if let Choice::Recording(next) = choice
                                && next != selected()
                                && !loading()
                                && list_owner.peek().as_ref().is_some_and(|o| o.is_current())
                                && choose_recording(&recordings.peek(), &next) == next
                            {
                                downloading.set(false); selection_epoch.set(selection_epoch().saturating_add(1)); selected.set(next);
                            }
                        }
                    }
                    button { class:"gs-btn gs-btn--ghost", disabled:loading() || downloading(), onclick:move |_| refresh += 1,
                        if loading() { "Refreshing…" } else { "Refresh recordings" }
                    }
                    button { class:"gs-btn", disabled:loading() || selected.read().is_empty() || downloading(), onclick:move |_| {
                        let id = selected();
                        let original_id = id.clone();
                        let original_epoch = selection_epoch();
                        let owner = match ExportOwner::capture_selected(move || {
                            original_epoch != u64::MAX
                                && selection_epoch.try_peek().is_ok_and(|epoch| *epoch == original_epoch)
                                && selected.try_peek().is_ok_and(|current| *current == original_id)
                        }) { Ok(owner) => owner, Err(error) => { status.set(error); return; } };
                        downloading.set(true);
                        status.set("Downloading CSV…".into());
                        spawn(async move {
                            let path = download_path(&id);
                            let result = match path { Ok(path) => download_csv_path_owned(&path, &format!("{}.csv", id.trim_end_matches(".db")), owner.clone()).await, Err(error) => Err(error) };
                            if owner.is_current() { status.set(result.unwrap_or_else(|error| format!("Download failed: {error}"))); downloading.set(false); }
                        });
                    }, if downloading() { "Downloading…" } else { "Download full recording CSV" } }
                    button { class:"gs-btn gs-btn--ghost", disabled: loading() || selected.read().is_empty(), onclick: move |_| open_replay.call(selected()), "Replay selected recording" }
                }
                p { role:"status", style:"overflow-wrap:anywhere;", "{status}" }
            }
            if !selected.read().is_empty() {
                div {key:"recording-tools-{selected}-{selection_epoch}",
                    super::super::report_studio::ReportStudio {
                        recording: selected(),
                        display_name: recording_label(&recordings.read(), &selected.read()),
                    }
                    section { aria_label: "SD files and diagnostics",
                        header { class: "gs-section-header", h3 { "SD files and diagnostics" } }
                        super::super::sd_recording_import::SDRecordingImport {recording:selected(),onimport:move |id:String| {if id != selected() {downloading.set(false);selection_epoch.set(selection_epoch().saturating_add(1));selected.set(id);}refresh+=1;}}
                        recording_diagnostics_view::RecordedDiagnostics {recording:selected()}
                    }
                }
            } else { p { class: "gs-empty", "Select a recording first, then choose the data to export." } }
            if let Some(id) = reviewing() {
                super::super::flight_review_view::RecordingReviewPanel { key: "{id}", theme: theme.clone(), recording: id.clone(), on_close: move |_| reviewing.set(None) }
            }
            super::super::recording_store_view::RecordingStorePanel { theme: theme.clone(), on_select: move |id: String| {
                if id != selected() { downloading.set(false); selection_epoch.set(selection_epoch().saturating_add(1)); selected.set(id); }
                refresh += 1;
            }, on_deleted: move |ids:Vec<String>| {
                if ids.contains(&selected()) {
                    downloading.set(false);
                    selection_epoch.set(selection_epoch().saturating_add(1));
                    selected.set(String::new());
                }
                if reviewing().is_some_and(|id|ids.contains(&id)) {reviewing.set(None);}
                replay_page.forget_deleted(&ids);
                refresh+=1;
            }, on_replay: move |id: String| open_replay.call(id), on_review: move |id: String| reviewing.set(Some(id)) }
            if crate::auth::can_view_data() {
                section { class:"gs-card", aria_label:"Burn reports", "data-saved-reports-link":"",
                    header { class:"gs-section-header", h3 { "Burn reports" } }
                    p { class:"gs-lead", "Find saved reports by date in Motor & flight." }
                    button { r#type:"button", class:"gs-btn gs-btn--ghost", onclick:move |_|on_open_reports.call(()), "Open reports" }
                }
            }
            super::super::fire_archive_view::FireArchivePanel { theme: theme.clone() }
            section { class: "gs-card", aria_label: "Other exports",
                header { class: "gs-section-header", h3 { "Other exports" } }
                RecoveryHistoryExport {}
                ChecklistExport {}
                crate::telemetry_dashboard::RememberedDetails { section_id: "export.legacy_csv", summary: rsx! { "Legacy CSV / clock settings" }, RangeAndClock {} }
            }
        }
    }
}

#[component]
pub(super) fn ChecklistExport() -> Element {
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    rsx! { section {
        h4 { "Checklists" }
        div {class:"gs26-checklist-file-exports",style:"display:flex;gap:8px;flex-wrap:wrap;",
            for (path, file, label) in [("/api/checklists/export", "checklists.json", "Export checklists"), ("/api/checklists/export.csv", "checklist-signoffs.csv", "Export sign-offs CSV")] {
                button {disabled:busy(),onclick:move |_| {
                    let owner=match ExportOwner::capture(){Ok(owner)=>owner,Err(error)=>{message.set(error);return;}};
                    busy.set(true);
                    spawn(async move {
                        let result=download_csv_path_owned(path,file,owner.clone()).await;
                        if owner.is_current(){message.set(result.unwrap_or_else(|error|format!("Export failed: {error}")));}
                        busy.set(false);
                    });
                }, "{label}"}
            }
        }
        if !message.read().is_empty() {p {role:"status", "{message}"}}
    }}
}

/// Recovery history belongs with recording exports, never in the global header.
#[component]
pub(super) fn RecoveryHistoryExport() -> Element {
    let mut busy = use_signal(|| false);
    let mut message = use_signal(String::new);
    rsx! { section { class:"gs26-recovery-export",
        h4 { "Recovery history" }
        div { style:"display:flex;gap:8px;flex-wrap:wrap;",
            for kind in ["json", "csv"] {
                button { disabled:busy(), onclick:move |_| {
                    let owner=match ExportOwner::capture(){Ok(owner)=>owner,Err(error)=>{message.set(error);return;}};
                    busy.set(true);
                    spawn(async move {
                        let result=download_csv_path_owned(&format!("/api/recovery/export.{kind}"), &format!("launch-recovery-history.{kind}"),owner.clone()).await;
                        if owner.is_current(){message.set(result.unwrap_or_else(|error|format!("Export failed: {error}")));}
                        busy.set(false);
                    });
                }, "Export recovery {kind}" }
            }
        }
        if !message.read().is_empty() { p {role:"status", "{message}"} }
    }}
}
