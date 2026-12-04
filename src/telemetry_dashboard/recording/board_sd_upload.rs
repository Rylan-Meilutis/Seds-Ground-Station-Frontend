//! Board SD files uploaded with no recording id (GroundStation26
//! docs/integration/external-board-sd-format.md): any board's files (DAQ,
//! FC, external boards such as the HTFP) are matched by the station to the
//! fire capture they overlap. The panel shows each file's match, lets the
//! operator choose when several fires or none fit, and lets administrators
//! issue board data upload tokens for unattended clients.
use super::neutral_request_owner;
use super::recording_download::{ExportOwner, eval_owned};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

pub(crate) const UPLOADS_PATH: &str = "/api/board_sd/uploads";
pub(crate) const TOKENS_PATH: &str = "/api/admin/upload-tokens";
static INPUT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// A capture a file can belong to.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct CaptureRef {
    pub id: Option<String>,
    pub event_type: String,
    pub label: String,
    pub window_start_ms: i64,
    pub window_end_ms: i64,
    pub overlap_ms: i64,
    pub covers_file: bool,
    pub open: bool,
    pub burn_report_id: Option<String>,
}

/// The station's answer to one file.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct UploadResult {
    /// `matched`, `lead_up`, `pending`, `ambiguous`, `no_capture`, `invalid`
    /// (or `error` for a transport failure in this panel).
    pub status: String,
    pub upload_id: Option<String>,
    pub file: String,
    pub board: Option<String>,
    pub bytes: u64,
    pub data_from_ms: Option<i64>,
    pub data_to_ms: Option<i64>,
    pub rows: u64,
    pub already: bool,
    pub capture: Option<CaptureRef>,
    pub matched_by: Option<String>,
    pub candidates: Vec<CaptureRef>,
    pub message: String,
}

/// A file waiting on the station for its capture or an operator's choice.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Waiting {
    pub upload_id: String,
    pub file: String,
    pub board: String,
    pub bytes: u64,
    pub data_from_ms: i64,
    pub data_to_ms: i64,
    pub rows: u64,
    pub uploaded_ms: i64,
    pub uploaded_by: Option<String>,
    pub status: String,
    pub message: String,
    pub candidates: Vec<CaptureRef>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct WaitingList {
    pub uploads: Vec<Waiting>,
    pub max_bytes: u64,
    pub max_waiting: usize,
    pub boards: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct UploadToken {
    pub id: String,
    pub label: String,
    pub issuer: String,
    pub created_ms: i64,
    pub expires_at_ms: i64,
    pub permissions: Vec<String>,
    /// The device a token issued by pairing belongs to (Settings › Ground
    /// Station › Pairing › Pair extra hardware); None for one issued by hand.
    pub paired: Option<PairedDevice>,
}

/// GroundStation26 docs/integration/device-pairing.md.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct PairedDevice {
    pub kind: String,
    pub device_name: String,
    pub device_id: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct IssuedUploadToken {
    pub id: String,
    pub token: String,
    pub label: String,
    pub expires_at_ms: i64,
    pub permissions: Vec<String>,
}

#[derive(Serialize)]
struct IssueRequest {
    label: String,
    ttl_hours: u32,
}

#[derive(Serialize)]
struct AttachRequest {
    capture: String,
}

/// One line for a file's result: what happened and where it went.
pub(crate) fn result_line(r: &UploadResult) -> String {
    let board = r.board.clone().unwrap_or_default();
    let what = match r.status.as_str() {
        "matched" if r.already => "already attached".to_string(),
        "matched" => match r.matched_by.as_deref() {
            Some("operator") => "attached (your choice)".to_string(),
            _ => "matched to its fire".to_string(),
        },
        "lead_up" => "supplied a lead-up".to_string(),
        "pending" => "waiting: the fire capture is still recording".to_string(),
        "ambiguous" => format!("{} fires fit: choose one", r.candidates.len()),
        "no_capture" => "no fire capture covers it: choose one".to_string(),
        "invalid" => "not accepted".to_string(),
        other => format!("upload failed ({other})"),
    };
    let target = r
        .capture
        .as_ref()
        .filter(|_| r.status == "matched" || r.status == "lead_up")
        .map(|c| format!(" → {}", capture_label(c)))
        .unwrap_or_default();
    if board.is_empty() {
        format!("{}: {what}{target}", r.file)
    } else {
        format!("{} ({board}): {what}{target}", r.file)
    }
}

pub(crate) fn capture_label(c: &CaptureRef) -> String {
    let when = super::recording_store_view::utc_label(c.window_start_ms);
    let fit = if c.covers_file {
        "holds the whole file"
    } else if c.overlap_ms >= 0 {
        "overlaps part of the file"
    } else {
        "does not overlap the file"
    };
    format!("{} ({}, from {when}; {fit})", c.label, c.event_type)
}

/// A token this close to its expiry is marked (warn tone).
pub(crate) const TOKEN_EXPIRY_WARN_MS: i64 = 7 * 24 * 3_600_000;

/// How a token's expiry reads in the list: `ok`, `soon` (within 7 days) or
/// `expired`, and the text.
pub(crate) fn token_expiry(expires_at_ms: i64, now_ms: i64) -> (&'static str, String) {
    let left = expires_at_ms - now_ms;
    let when = super::recording_store_view::utc_label(expires_at_ms);
    if left <= 0 {
        ("expired", format!("expired {when}"))
    } else if left <= TOKEN_EXPIRY_WARN_MS {
        // Rounded to the nearest unit: 2 d 23 h reads "3 d".
        let span = if left >= 86_400_000 {
            format!("{} d", (left + 43_200_000) / 86_400_000)
        } else if left >= 3_600_000 {
            format!("{} h", (left + 1_800_000) / 3_600_000)
        } else {
            format!("{} min", ((left + 30_000) / 60_000).max(1))
        };
        ("soon", format!("expires in {span} ({when})"))
    } else {
        ("ok", format!("expires {when}"))
    }
}

/// The capture choices a waiting file or result offers (saved captures only).
fn choices(candidates: &[CaptureRef]) -> Vec<(String, String)> {
    candidates
        .iter()
        .filter_map(|c| Some((c.id.clone()?, capture_label(c))))
        .collect()
}

#[component]
pub(crate) fn BoardSdUpload(on_change: EventHandler<()>) -> Element {
    let input_id = use_hook(|| INPUT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let authority = neutral_request_owner::use_factory();
    let mut results = use_signal(Vec::<UploadResult>::new);
    let mut waiting = use_signal(WaitingList::default);
    let mut busy = use_signal(|| false);
    let mut status = use_signal(String::new);
    let mut chosen = use_signal(std::collections::BTreeMap::<String, String>::new);
    let mut refresh = use_signal(|| 0u32);
    // Sent here from the administration settings: open and show the tokens.
    use_effect(move || {
        if !*crate::telemetry_dashboard::settings_navigation::BOARD_DATA_TOKENS_PENDING.read() {
            return;
        }
        *crate::telemetry_dashboard::settings_navigation::BOARD_DATA_TOKENS_PENDING.write() = false;
        dioxus::document::eval(&format!(
            "const d=document.getElementById('board-sd-upload-{input_id}');if(d){{d.open=true;requestAnimationFrame(()=>(d.querySelector('[data-upload-token-admin]')||d).scrollIntoView({{block:'start',behavior:'smooth'}}));}}"
        ));
    });
    use_effect(move || {
        let _ = refresh();
        authority.spawn(async move {
            match authority.get::<WaitingList>(UPLOADS_PATH).await {
                Ok(list) => waiting.set(list),
                Err(error) => status.set(format!("Could not list waiting board SD files: {error}")),
            }
        });
    });
    let mut attach = move |upload_id: String, capture: String| {
        busy.set(true);
        authority.spawn(async move {
            let path = format!("{UPLOADS_PATH}/{upload_id}/attach");
            match authority
                .post::<_, UploadResult>(&path, &AttachRequest { capture })
                .await
            {
                Ok(result) => {
                    status.set(result.message.clone());
                    let mut list = results.peek().clone();
                    list.retain(|r| r.upload_id.as_deref() != Some(upload_id.as_str()));
                    list.push(result);
                    results.set(list);
                    on_change.call(());
                }
                Err(error) => status.set(format!("Could not attach: {error}")),
            }
            busy.set(false);
            refresh += 1;
        });
    };
    let drop_waiting = move |upload_id: String| {
        let owner = match ExportOwner::capture() {
            Ok(owner) => owner,
            Err(error) => {
                status.set(error);
                return;
            }
        };
        let url = format!(
            "{}{UPLOADS_PATH}/{upload_id}",
            owner.base().trim_end_matches('/')
        );
        let script = format!(
            "{}\n{}\nreturn await GSSDImport.runOwned((check,onRetire)=>GSBoardSdUpload.request('DELETE',{},{},null,check,onRetire));",
            include_str!("../../../station_ui/sd-recording-upload.js"),
            include_str!("../../../station_ui/board-sd-upload.js"),
            serde_json::to_string(&url).unwrap_or_default(),
            serde_json::to_string(&owner.token()).unwrap_or_default(),
        );
        busy.set(true);
        spawn(async move {
            let result = eval_owned(&script, owner.clone()).await;
            if owner.is_current() {
                status.set(match result {
                    Ok(_) => "Dropped the waiting file.".into(),
                    Err(error) => format!("Could not drop: {error}"),
                });
            }
            busy.set(false);
            refresh += 1;
        });
    };
    let upload = move |_| {
        let owner = match ExportOwner::capture() {
            Ok(owner) => owner,
            Err(error) => {
                status.set(error);
                return;
            }
        };
        let script = format!(
            "{}\n{}\nreturn await GSSDImport.runOwned((check,onRetire)=>GSBoardSdUpload.uploadAll(document.getElementById('board-sd-files-{input_id}'),{},{},check,onRetire));",
            include_str!("../../../station_ui/sd-recording-upload.js"),
            include_str!("../../../station_ui/board-sd-upload.js"),
            serde_json::to_string(owner.base().trim_end_matches('/')).unwrap_or_default(),
            serde_json::to_string(&owner.token()).unwrap_or_default(),
        );
        busy.set(true);
        status.set("Uploading and matching…".into());
        spawn(async move {
            let result = eval_owned(&script, owner.clone()).await.and_then(|text| {
                serde_json::from_str::<Vec<UploadResult>>(&text).map_err(|e| e.to_string())
            });
            if owner.is_current() {
                match result {
                    Ok(list) => {
                        let matched = list.iter().filter(|r| r.status == "matched").count();
                        status.set(format!(
                            "{} file(s) uploaded: {matched} matched to a fire.",
                            list.len()
                        ));
                        results.set(list);
                        on_change.call(());
                    }
                    Err(error) => status.set(format!("Upload failed: {error}")),
                }
            }
            busy.set(false);
            refresh += 1;
        });
    };
    let current = waiting.read().clone();
    let max = super::recording_store_view::size_label(current.max_bytes);
    let boards = current.boards.join(", ");
    rsx! {
        crate::telemetry_dashboard::RememberedDetails { section_id: "recording.board_sd_upload.{input_id}", id: "board-sd-upload-{input_id}", class: "gs-info gs26-board-sd-upload", "data-board-sd-upload": "", summary: rsx! { "Upload board SD files (matched to the fire automatically)" },
            p { "Choose any board's SD files ({boards}): the DAQ launch file (it carries the Valve Board PT), FC files, HTFP launch files. The station matches each file to the fire capture its network-UTC rows overlap, merges it, and recomputes that fire's burn report (thrust, impulse, tank and chamber pressure). No recording needs to be selected. Up to {max} per file." }
            div { style: "display:flex;gap:8px;flex-wrap:wrap;align-items:end;",
                label { "Board SD files "
                    input { id: "board-sd-files-{input_id}", r#type: "file", multiple: true, accept: ".csv,.CSV", disabled: busy() }
                }
                button { "data-board-sd-upload-go": "", disabled: busy(), onclick: upload, if busy() { "Uploading…" } else { "Upload and match" } }
            }
            if !status.read().is_empty() { p { role: "status", "{status}" } }
            if !results.read().is_empty() {
                ul { "aria-label": "Upload results", class: "gs26-board-sd-results",
                    for (i, r) in results.read().iter().enumerate() {
                        li { key: "{i}-{r.file}", "data-upload-status": "{r.status}",
                            strong { "{result_line(r)}" }
                            if !r.message.is_empty() { div { "{r.message}" } }
                            if let Some(id) = r.capture.as_ref().and_then(|c| c.burn_report_id.clone()).filter(|_| r.status == "matched") {
                                div { "Burn report {id} is recomputed with it." }
                            }
                        }
                    }
                }
            }
            if !current.uploads.is_empty() {
                h4 { "Waiting on the station ({current.uploads.len()} of at most {current.max_waiting})" }
                ul { "aria-label": "Waiting board SD files", style: "list-style:none;padding:0;display:flex;flex-direction:column;gap:6px;",
                    for w in current.uploads.iter() {
                        li { key: "{w.upload_id}", "data-waiting-status": "{w.status}",
                            strong { "{w.file} ({w.board})" }
                            " · {w.rows} rows · {super::recording_store_view::utc_label(w.data_from_ms)}"
                            div { "{w.message}" }
                            if w.status != "pending" {
                                {
                                    let options = choices(&w.candidates);
                                    let id = w.upload_id.clone();
                                    let selected = chosen.read().get(&id).cloned().or_else(|| options.first().map(|o| o.0.clone())).unwrap_or_default();
                                    rsx! {
                                        div { style: "display:flex;gap:6px;flex-wrap:wrap;align-items:end;",
                                            if options.is_empty() {
                                                span { "No saved capture to choose: save a manual capture covering this time first." }
                                            } else {
                                                label { "Fire capture "
                                                    select { "aria-label": "Capture for {w.file}", value: "{selected}", onchange: { let id = id.clone(); move |e: Event<FormData>| { chosen.write().insert(id.clone(), e.value()); } },
                                                        for (value, text) in options.iter() {
                                                            option { key: "{value}", value: "{value}", selected: *value == selected, "{text}" }
                                                        }
                                                    }
                                                }
                                                button { disabled: busy() || selected.is_empty(), onclick: { let id = id.clone(); let selected = selected.clone(); move |_| attach(id.clone(), selected.clone()) }, "Attach to this capture" }
                                            }
                                            button { disabled: busy(), onclick: { let id = id.clone(); let mut drop_waiting = drop_waiting; move |_| drop_waiting(id.clone()) }, "Drop" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if crate::auth::is_admin() {
                UploadTokenAdmin {}
            }
        }
    }
}

/// Board data upload tokens: who issued each, its expiry mark and Revoke.
/// Shared by the token administration below and the paired devices list
/// (settings/device_pairing.rs).
#[component]
pub(crate) fn UploadTokenList(
    tokens: Vec<UploadToken>,
    aria_label: String,
    empty: String,
    /// After a revoke: Ok, or the error to show. The owner reloads the list.
    on_revoked: EventHandler<Result<(), String>>,
) -> Element {
    let authority = neutral_request_owner::use_factory();
    let now = crate::telemetry_dashboard::current_wallclock_ms();
    rsx! {
        if tokens.is_empty() {
            p { "{empty}" }
        } else {
            ul { "aria-label": "{aria_label}",
                for t in tokens.iter() {
                    {
                        let (expiry, expiry_text) = token_expiry(t.expires_at_ms, now);
                        rsx! {
                            li { key: "{t.id}", "data-token-expiry": expiry, "data-token-paired": t.paired.is_some(), style: "margin:4px 0;line-height:2;",
                                span { "{t.label} · by {t.issuer} · " }
                                match expiry {
                                    "expired" => rsx! { span { class: "gs-badge gs-badge--danger", style: "vertical-align:middle;", "Expired" } " {expiry_text}" },
                                    "soon" => rsx! { span { class: "gs-badge gs-badge--warn", style: "vertical-align:middle;", "Expires soon" } " {expiry_text}" },
                                    _ => rsx! { span { "{expiry_text}" } },
                                }
                                button { r#type: "button", "aria-label": "Revoke {t.label}", onclick: { let id = t.id.clone(); move |_| {
                                    let path = format!("{TOKENS_PATH}/{id}/revoke");
                                    authority.spawn(async move {
                                        let result = authority.post::<_, serde_json::Value>(&path, &serde_json::json!({})).await;
                                        on_revoked.call(result.map(|_| ()));
                                    });
                                } }, "Revoke" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn UploadTokenAdmin() -> Element {
    let authority = neutral_request_owner::use_factory();
    let mut tokens = use_signal(Vec::<UploadToken>::new);
    let mut issued = use_signal(|| None::<IssuedUploadToken>);
    let mut message = use_signal(String::new);
    let mut label = use_signal(|| "HTFP UI".to_string());
    let mut ttl = use_signal(|| "720".to_string());
    let mut refresh = use_signal(|| 0u32);
    use_effect(move || {
        let _ = refresh();
        authority.spawn(async move {
            match authority.get::<Vec<UploadToken>>(TOKENS_PATH).await {
                Ok(list) => tokens.set(list),
                Err(error) => message.set(format!("Could not list upload tokens: {error}")),
            }
        });
    });
    rsx! {
        section { "data-upload-token-admin": "", style: "margin-top:8px;",
            h4 { "Board data upload tokens" }
            p { "For an unattended board client such as the HTFP UI, which streams its live data and uploads its launch file by itself. A token holds only the permission upload_board_data: it can upload board SD files and read their match, and stream HTFP live ingest batches and read that stream's status; nothing else (no viewing, no commands). It is shown once." }
            div { style: "display:flex;gap:8px;flex-wrap:wrap;align-items:end;",
                label { "Label " input { value: "{label}", maxlength: "80", oninput: move |e| label.set(e.value()) } }
                label { "Valid (hours) " crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { quiet: true, integer: true, min: "1", max: "8760", value: "{ttl}", oninput: move |raw: String| ttl.set(raw) } }
                button { r#type: "button", onclick: move |_| {
                    let Ok(ttl_hours) = ttl.peek().trim().parse::<u32>() else { message.set("Valid hours must be a whole number (1–8760).".into()); return; };
                    let request = IssueRequest { label: label.peek().trim().to_string(), ttl_hours };
                    authority.spawn(async move {
                        match authority.post::<_, IssuedUploadToken>(TOKENS_PATH, &request).await {
                            Ok(token) => { message.set(String::new()); issued.set(Some(token)); refresh += 1; }
                            Err(error) => message.set(format!("Could not issue a token: {error}")),
                        }
                    });
                }, "Issue upload token" }
            }
            if let Some(token) = issued.read().clone() {
                div { role: "status", style: "padding:8px;border:1px dashed currentColor;border-radius:8px;",
                    p { "Token for “{token.label}” (copy it now; it is not shown again):" }
                    input { readonly: true, value: "{token.token}", "aria-label": "New board data upload token", style: "width:100%;font-family:monospace;" }
                    button { r#type: "button", onclick: move |_| issued.set(None), "Done" }
                }
            }
            if !message.read().is_empty() { p { role: "status", "{message}" } }
            UploadTokenList { tokens: tokens.read().clone(), aria_label: "Board data upload tokens", empty: "No upload tokens.",
                on_revoked: move |result: Result<(), String>| {
                    match result {
                        Ok(()) => message.set("Upload token revoked.".into()),
                        Err(error) => message.set(format!("Could not revoke: {error}")),
                    }
                    refresh += 1;
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_near_or_past_expiry_are_marked() {
        let now = 1_767_225_600_000;
        let day = 86_400_000;
        assert_eq!(token_expiry(now + 30 * day, now).0, "ok");
        let (kind, text) = token_expiry(now + 3 * day - 60_000, now);
        assert_eq!(kind, "soon");
        assert!(text.starts_with("expires in 3 d"), "{text}");
        assert_eq!(token_expiry(now + 7 * day, now).0, "soon");
        assert!(
            token_expiry(now + 80 * 60_000, now)
                .1
                .starts_with("expires in 1 h")
        );
        let (kind, text) = token_expiry(now - 1, now);
        assert_eq!(kind, "expired");
        assert!(text.starts_with("expired "), "{text}");
    }

    #[test]
    fn result_lines_say_where_each_file_went() {
        let fire = CaptureRef {
            id: Some("event.launch.fire.db".into()),
            event_type: "launch".into(),
            label: "Launch".into(),
            covers_file: true,
            burn_report_id: Some("launch.fire".into()),
            ..Default::default()
        };
        let matched = UploadResult {
            status: "matched".into(),
            file: "HTFP_LAUNCH_0001.CSV".into(),
            board: Some("HTFP".into()),
            capture: Some(fire.clone()),
            matched_by: Some("utc_window".into()),
            ..Default::default()
        };
        let line = result_line(&matched);
        assert!(
            line.starts_with("HTFP_LAUNCH_0001.CSV (HTFP): matched to its fire → Launch (launch")
        );
        assert!(line.contains("holds the whole file"));
        let ambiguous = UploadResult {
            status: "ambiguous".into(),
            file: "DAQ_LAUNCH_0003.CSV".into(),
            candidates: vec![fire.clone(), fire.clone()],
            ..Default::default()
        };
        assert_eq!(
            result_line(&ambiguous),
            "DAQ_LAUNCH_0003.CSV: 2 fires fit: choose one"
        );
        let pending = UploadResult {
            status: "pending".into(),
            file: "x.CSV".into(),
            capture: Some(CaptureRef {
                open: true,
                ..fire.clone()
            }),
            ..Default::default()
        };
        assert!(result_line(&pending).contains("still recording"));
        assert_eq!(
            choices(&[fire, CaptureRef::default()]),
            vec![(
                "event.launch.fire.db".into(),
                capture_label(&ambiguous.candidates[0])
            )],
            "an open capture (no id) is never a choice"
        );
    }
}
