//! Recovery search: the runtime (status, recorder, outbox, map overlay) and
//! the Map tab panel. See `recovery_search` for the model and the privacy
//! rules it enforces.
use super::igt_view::ConfirmDialog;
use super::layout::ThemeConfig;
use super::recovery_search::{self as model, *};
use super::recovery_search_native as native;
use crate::telemetry_dashboard::sleep_ms;
use dioxus::prelude::*;
use serde_json::{Value, json};
use std::sync::Mutex;

pub(crate) static STATUS: GlobalSignal<Option<Status>> = Signal::global(|| None);
/// "Draw my own track on this map only": recorded here, never sent.
pub(crate) static LOCAL_ON: GlobalSignal<bool> = Signal::global(|| false);

/// What the panel shows about this device.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DeviceView {
    pub sharing: bool,
    pub pending: usize,
    pub dropped: u64,
    pub uploaded: u64,
    pub last_error: Option<String>,
    pub local_points: usize,
    pub local_distance_m: f64,
    pub has_fix: bool,
    pub watch_pending: usize,
    /// Recording with the app in the background (`model::background_note`).
    pub background_note: Option<&'static str>,
}

pub(crate) static DEVICE: GlobalSignal<DeviceView> = Signal::global(DeviceView::default);

struct Runtime {
    outbox: Option<Outbox>,
    dirty: bool,
    thinner: Thinner,
    local: LocalTrack,
    last_overlay: String,
    last_overlay_ms: i64,
    /// The native background recorder is running (asked for by this loop).
    background: bool,
    background_asserted_ms: i64,
    last_native_fix_ms: i64,
}

static RUNTIME: Mutex<Runtime> = Mutex::new(Runtime {
    outbox: None,
    dirty: false,
    thinner: Thinner::new(),
    local: LocalTrack {
        points: std::collections::VecDeque::new(),
    },
    last_overlay: String::new(),
    last_overlay_ms: 0,
    background: false,
    background_asserted_ms: 0,
    last_native_fix_ms: 0,
});

/// The browser's own fix (web builds), with its accuracy and time.
static WEB_FIX: Mutex<Option<(f64, f64, Option<f64>, i64)>> = Mutex::new(None);

fn now_ms() -> i64 {
    super::current_wallclock_ms()
}

/// Station and account the buffer belongs to (None: anonymous).
fn owner() -> Option<(String, String)> {
    let session = crate::auth::current_session()?;
    if session.session.anonymous {
        return None;
    }
    let user = session.session.username.clone().filter(|u| !u.is_empty())?;
    Some((format!("{}|{}", super::UrlConfig::base_http(), user), user))
}

fn device_id() -> String {
    if let Some(id) = super::persist::get_string(DEVICE_ID_KEY).filter(|id| !id.is_empty()) {
        return id;
    }
    let mut random = [0u8; 16];
    let _ = getrandom::fill(&mut random);
    let id = new_device_id(u128::from_le_bytes(random));
    super::persist::set_string(DEVICE_ID_KEY, &id);
    id
}

fn platform_name() -> &'static str {
    match super::proximity_lock::platform() {
        super::proximity_lock::Platform::Ios => "ios",
        super::proximity_lock::Platform::Android => "android",
        super::proximity_lock::Platform::Web => "web",
        super::proximity_lock::Platform::Desktop => "desktop",
        super::proximity_lock::Platform::Watch => "watch",
    }
}

fn device_name(user: &str) -> String {
    super::proximity_lock::default_device_name(user, super::proximity_lock::platform())
}

/// The outbox of the current station and account, loaded from storage.
fn with_outbox<R>(f: impl FnOnce(&mut Outbox, &mut Runtime) -> R) -> Option<R> {
    let (key, _) = owner()?;
    let mut rt = RUNTIME.lock().ok()?;
    if rt.outbox.as_ref().is_none_or(|o| o.owner != key) {
        let stored = super::persist::get_string(OUTBOX_KEY)
            .and_then(|raw| Outbox::parse(&raw))
            .filter(|o| o.owner == key);
        rt.outbox = Some(stored.unwrap_or_else(|| Outbox::new(&key, &device_id())));
        rt.dirty = true;
    }
    let mut outbox = rt.outbox.take()?;
    let result = f(&mut outbox, &mut rt);
    rt.outbox = Some(outbox);
    Some(result)
}

fn save_outbox(force: bool) {
    let raw = {
        let Ok(mut rt) = RUNTIME.lock() else { return };
        if !(rt.dirty || force) {
            return;
        }
        rt.dirty = false;
        rt.outbox
            .as_ref()
            .and_then(|o| serde_json::to_string(o).ok())
    };
    if let Some(raw) = raw {
        super::persist::set_string(OUTBOX_KEY, &raw);
    }
}

fn publish_view(has_fix: bool, background_note: Option<&'static str>) {
    let view = with_outbox(|o, rt| DeviceView {
        sharing: o.armed(),
        pending: o.pending.len(),
        dropped: o.dropped,
        uploaded: o.uploaded,
        last_error: o.last_error.clone(),
        local_points: rt.local.points.len(),
        local_distance_m: rt.local.distance_m(),
        has_fix,
        watch_pending: super::watch_companion::search_relay::pending(),
        background_note,
    })
    .unwrap_or_default();
    if *DEVICE.peek() != view {
        *DEVICE.write() = view;
    }
}

/// The overlay call, re-sent on change and every 30 s (the map may load later).
fn publish_overlays() {
    let status = STATUS.peek().clone();
    let Ok(mut rt) = RUNTIME.lock() else { return };
    let local = if *LOCAL_ON.peek() {
        local_overlay(&rt.local)
    } else {
        None
    };
    let js = overlays_js(&overlays(status.as_ref(), local));
    let now = now_ms();
    if js != rt.last_overlay || now - rt.last_overlay_ms >= 30_000 {
        rt.last_overlay = js.clone();
        rt.last_overlay_ms = now;
        drop(rt);
        super::js_eval(&js);
    }
}

fn status_path() -> String {
    let id = with_outbox(|o, _| o.device_id.clone()).unwrap_or_default();
    if id.is_empty() {
        STATUS_PATH.to_owned()
    } else {
        format!("{STATUS_PATH}?device_id={id}")
    }
}

pub(crate) fn apply_status(status: Status) {
    let resend_opt_out = with_outbox(|o, rt| {
        let before = o.armed();
        o.reconcile(&status);
        if before != o.armed() {
            rt.dirty = true;
            rt.thinner.reset();
        }
        o.opt_out_due(&status)
    })
    .unwrap_or(false);
    if resend_opt_out {
        spawn(async move {
            let _ = send_opt_in(false, false).await;
        });
    }
    *STATUS.write() = Some(status);
}

async fn refresh() {
    if let Ok(status) = super::http_get_json::<Status>(&status_path()).await {
        apply_status(status);
    }
}

async fn send_opt_in(sharing: bool, delete_my_track: bool) -> Result<OptInReply, String> {
    let (_, user) = owner().ok_or("Sign in to share a search track.")?;
    let request = OptInRequest {
        device_id: with_outbox(|o, _| o.device_id.clone()).unwrap_or_else(device_id),
        device_name: device_name(&user),
        platform: platform_name().into(),
        sharing,
        delete_my_track,
    };
    // With this device's sweep width (Settings > Map) when it starts sharing.
    let request = super::searched_area::OptInWithWidth::new(
        request,
        *super::searched_area_view::SETTING.peek(),
    );
    super::http_post_json::<_, OptInReply>(OPT_IN_PATH, &request).await
}

/// "Share my searched area during recovery" was turned on: shares at once
/// when a search is running (the user's own tap; a location prompt may
/// follow), else the runtime opts in when one starts.
pub(super) fn setting_turned_on() {
    let running = STATUS.peek().as_ref().is_some_and(|s| s.active);
    let armed = with_outbox(|o, _| o.armed()).unwrap_or(false);
    if running && !armed && owner().is_some() {
        spawn(async move {
            let _ = start_sharing().await;
        });
    }
}

/// The setting was turned off: stops sharing at once.
pub(super) fn setting_turned_off() {
    if with_outbox(|o, _| o.armed()).unwrap_or(false) {
        spawn(async move {
            let _ = stop_sharing(false).await;
        });
    }
}

/// The sweep width changed: a sharing device tells the station.
pub(super) fn sweep_changed() {
    if with_outbox(|o, _| o.armed()).unwrap_or(false) {
        spawn(async move {
            let _ = send_opt_in(true, false).await;
        });
    }
}

/// The setting's automatic opt-in (`searched_area::auto_opt_in_due`), tried
/// at most every `AUTO_RETRY_MS`.
fn auto_share(now: i64, last_try: &mut i64) {
    if now - *last_try < super::searched_area::AUTO_RETRY_MS {
        return;
    }
    let setting = *super::searched_area_view::SETTING.peek();
    let access = *super::searched_area_view::ACCESS.peek();
    let signed_in = owner().is_some();
    let due = with_outbox(|o, _| {
        super::searched_area::auto_opt_in_due(setting, access, signed_in, STATUS.peek().as_ref(), o)
    })
    .unwrap_or(false);
    if due {
        *last_try = now;
        spawn(async move {
            let _ = start_sharing().await;
        });
    }
}

/// The user's explicit opt-in: arms only after the station accepted it.
async fn start_sharing() -> Result<(), String> {
    // "While using" location, asked from this tap (never "Always").
    native::request_permission_if_needed();
    let reply = send_opt_in(true, false).await?;
    match (
        reply.sharing,
        reply.session_id.as_deref(),
        reply.opt_in_id.as_deref(),
    ) {
        (true, Some(session), Some(id)) => {
            with_outbox(|o, rt| {
                o.arm(session, id, reply.max_seq);
                rt.dirty = true;
                rt.thinner.reset();
            });
            save_outbox(true);
            Ok(())
        }
        _ => Err("The station did not accept the opt-in.".into()),
    }
}

/// Stops at once on this device (nothing more is recorded or sent), then
/// tells the station; an offline opt-out is resent when the station is back.
async fn stop_sharing(delete_my_track: bool) -> Result<(), String> {
    with_outbox(|o, rt| {
        o.opted_out_session = o.session_id.clone();
        o.disarm();
        rt.dirty = true;
    });
    stop_background();
    save_outbox(true);
    let reply = send_opt_in(false, delete_my_track).await;
    if reply.is_ok() {
        with_outbox(|o, rt| {
            o.opted_out_session = None;
            rt.dirty = true;
        });
        save_outbox(true);
    }
    refresh().await;
    reply.map(|_| ())
}

/// This device's current fix: the dashboard's location (not a manually
/// entered one), or the browser's own on the web.
fn current_fix(user_gps: Option<(f64, f64)>, manual: bool) -> Option<(f64, f64, Option<f64>, i64)> {
    if let Some(fix) = WEB_FIX.lock().ok().and_then(|f| *f)
        && now_ms() - fix.3 < 60_000
    {
        return Some(fix);
    }
    if manual {
        return None;
    }
    crate::geo_position::valid_position(user_gps).map(|(lat, lon)| (lat, lon, None, now_ms()))
}

/// Stops the native background recorder (if this loop started it) and
/// drops anything it still held.
fn stop_background() {
    let was = RUNTIME
        .lock()
        .map(|mut rt| std::mem::replace(&mut rt.background, false))
        .unwrap_or(false);
    if was {
        native::set_running(false);
        let _ = native::take();
    }
}

/// Starts or stops the native background recorder to match the gate
/// (`model::background_recording`); while it should run, asks again every
/// 30 s (a start refused by the OS is retried; a running one ignores it).
fn follow_background(want: bool, now: i64) {
    if !want {
        stop_background();
        return;
    }
    let start = RUNTIME
        .lock()
        .map(|mut rt| {
            let due = !rt.background || now - rt.background_asserted_ms >= 30_000;
            if due {
                rt.background = true;
                rt.background_asserted_ms = now;
            }
            due
        })
        .unwrap_or(false);
    if start {
        native::set_running(true);
    }
}

async fn upload_once() {
    let Some(batch) = with_outbox(|o, _| o.batch(now_ms())).flatten() else {
        return;
    };
    let reply = super::http_post_json::<_, UploadReply>(TRACK_PATH, &batch).await;
    with_outbox(|o, rt| {
        match &reply {
            Ok(_) => o.sent(&batch),
            Err(error) => {
                o.failed(&batch, error, now_ms());
            }
        }
        rt.dirty = true;
    });
    save_outbox(false);
}

/// Mounted once in the dashboard: polls the station's search status, records
/// this device's track while it shares (or draws it locally), uploads the
/// buffer, relays a watch's track, and publishes the map overlay.
#[component]
pub(in crate::telemetry_dashboard) fn RecoverySearchRuntime(
    user_gps: Signal<Option<(f64, f64)>>,
    user_location_manual: Signal<bool>,
) -> Element {
    use_future(move || async move {
        let mut last_poll = 0i64;
        let mut last_save = 0i64;
        let mut last_auto = 0i64;
        loop {
            let now = now_ms();
            let busy = STATUS
                .peek()
                .as_ref()
                .is_some_and(|s| s.active || s.accepting_uploads)
                || *LOCAL_ON.peek()
                || with_outbox(|o, _| !o.pending.is_empty()).unwrap_or(false);
            if now - last_poll >= if busy { 5_000 } else { 20_000 } {
                last_poll = now;
                refresh().await;
            }
            auto_share(now, &mut last_auto);
            let fix = current_fix(*user_gps.peek(), *user_location_manual.peek());
            let mode = with_outbox(|o, _| model::mode(STATUS.peek().as_ref(), o, *LOCAL_ON.peek()))
                .unwrap_or(if *LOCAL_ON.peek() {
                    Mode::LocalOnly
                } else {
                    Mode::Off
                });
            // "Stop sharing" pressed outside the app (Android notification).
            if native::take_stop_request() && mode == Mode::Sharing {
                spawn(async move {
                    let _ = stop_sharing(false).await;
                });
            }
            // Background recording: only while sharing, where the platform
            // can, with the OS permission (docs/proximity-lock.md).
            let permission = if mode == Mode::Sharing && native::SUPPORTED {
                native::permission()
            } else {
                super::proximity_lock::Permission::NotDetermined
            };
            let background = model::background_recording(mode, native::SUPPORTED, permission);
            follow_background(background, now);
            // While the native recorder runs, its fixes (with their own times
            // and accuracy, also those taken in the background) replace the
            // dashboard's; both take the same path into the outbox.
            let fixes: Vec<RawFix> = if background {
                native::take()
            } else {
                fix.into_iter().collect()
            };
            if mode != Mode::Off && !fixes.is_empty() {
                with_outbox(|o, rt| {
                    if background {
                        rt.last_native_fix_ms = now;
                    }
                    let local = if *LOCAL_ON.peek() {
                        Some(&mut rt.local)
                    } else {
                        None
                    };
                    if model::record_fixes(mode, o, &mut rt.thinner, local, &fixes) {
                        rt.dirty = true;
                    }
                });
            }
            let native_fresh = background
                && RUNTIME
                    .lock()
                    .is_ok_and(|rt| now - rt.last_native_fix_ms < 60_000);
            super::watch_companion::search_relay::relay_once().await;
            upload_once().await;
            if now - last_save >= 5_000 {
                last_save = now;
                save_outbox(false);
            }
            publish_view(
                fix.is_some() || native_fresh,
                model::background_note(mode, native::SUPPORTED, permission),
            );
            publish_overlays();
            sleep_ms(1_000).await;
        }
    });
    use_drop(stop_background);
    let sharing = DEVICE.read().sharing;
    let recording = sharing || *LOCAL_ON.read();
    rsx! {
        super::searched_area_view::SearchedAreaRuntime {}
        if sharing {
            super::searched_area_view::SharingIndicator {}
        }
        if recording {
            WebLocation {}
        }
    }
}

/// The browser's location while this device records (web builds only: the
/// prompt follows the user's own choice to share or draw a track).
#[component]
fn WebLocation() -> Element {
    #[cfg(target_arch = "wasm32")]
    {
        use_future(move || async move {
            let mut script = document::eval(
                r#"
                if ('geolocation' in navigator) {
                    const id = navigator.geolocation.watchPosition(
                        p => dioxus.send({lat:p.coords.latitude, lon:p.coords.longitude, acc:p.coords.accuracy, t:p.timestamp}),
                        () => {}, {enableHighAccuracy:true, maximumAge:5000, timeout:30000});
                    window.__gs26SearchStop = () => navigator.geolocation.clearWatch(id);
                }
                "#,
            );
            while let Ok(m) = script.recv::<Value>().await {
                if let (Some(lat), Some(lon)) = (m["lat"].as_f64(), m["lon"].as_f64())
                    && let Ok(mut slot) = WEB_FIX.lock()
                {
                    *slot = Some((
                        lat,
                        lon,
                        m["acc"].as_f64(),
                        m["t"].as_f64().map_or_else(now_ms, |t| t as i64),
                    ));
                }
            }
        });
        use_drop(|| {
            document::eval("window.__gs26SearchStop?.(); delete window.__gs26SearchStop;");
            if let Ok(mut slot) = WEB_FIX.lock() {
                *slot = None;
            }
        });
    }
    rsx! {}
}

// ---------------------------------------------------------------------------
// Panel

fn pct_text(status: &Status) -> String {
    match status.stats.percent_covered {
        Some(p) => format!("{p:.1}%"),
        None => "—".into(),
    }
}

/// The predicted landing area: the loss-of-signal prediction's ellipse, else
/// the newest flight plan's dispersion ellipse.
async fn predicted_area() -> Result<(Vec<[f64; 2]>, &'static str, String), String> {
    if let Ok(los) = super::http_get_json::<Value>(LOS_PATH).await
        && let Some(polygon) = los_landing_polygon(&los)
    {
        return Ok((
            polygon,
            "los_prediction",
            "Predicted landing area (no signal)".into(),
        ));
    }
    let plans = super::http_get_json::<Value>(FLIGHT_PLANS_PATH)
        .await
        .map_err(|_| "No prediction is available.".to_string())?;
    let id = plans["plans"]
        .as_array()
        .and_then(|p| p.first())
        .and_then(|p| p["id"].as_str())
        .ok_or("No flight plan has a landing area.")?;
    let plan = super::http_get_json::<Value>(&format!("{FLIGHT_PLANS_PATH}/{id}")).await?;
    let polygon =
        plan_landing_polygon(&plan).ok_or("The newest flight plan has no landing area.")?;
    let label = plan["label"].as_str().map_or_else(
        || "Flight plan landing area".to_string(),
        |l| format!("Flight plan: {l}"),
    );
    Ok((polygon, "flight_plan", label))
}

/// A settings write with the panel's owner: bound to its station and sign-in,
/// and allowed to write (an observer owner is refused by `put_captured`).
async fn operator_put(
    factory: super::station_settings_request::Factory,
    body: Value,
) -> Result<Status, String> {
    let owner = factory.capture();
    super::station_settings_request::put_captured::<_, Status>(SETTINGS_PATH, &body, owner).await
}

/// The sheet's element id (the map's search button names it in `aria-controls`).
pub(in crate::telemetry_dashboard) const SHEET_ID: &str = "gs26-map-search-sheet";

/// Focus the sheet's first control when it opens.
const FOCUS_FIRST_JS: &str = "setTimeout(function(){var s=document.getElementById('gs26-map-search-sheet');if(!s)return;var e=Array.from(s.querySelectorAll('button,input,select,textarea')).find(function(e){return !e.disabled&&e.getClientRects().length>0;});if(e)e.focus({preventScroll:true});},0);";
/// Focus back on the map's search button when it closes.
const RETURN_FOCUS_JS: &str = "setTimeout(function(){var b=document.querySelector('[data-map-search-button]');if(b)b.focus({preventScroll:true});},0);";

/// What the map's search button and chip say about the search.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::telemetry_dashboard) struct Summary {
    /// "on", "stopped" (a session that still takes late uploads) or "off".
    pub state: &'static str,
    /// "Covered 42.5%" once the search has a session.
    pub covered: Option<String>,
    /// This device sends its track.
    pub sharing: bool,
}

impl Summary {
    pub fn read() -> Self {
        Self::of(STATUS.read().as_ref(), DEVICE.read().sharing)
    }

    pub fn of(status: Option<&Status>, sharing: bool) -> Self {
        let active = status.is_some_and(|s| s.active);
        let has_session = status.is_some_and(|s| s.session_id.is_some());
        Self {
            state: if active {
                "on"
            } else if has_session {
                "stopped"
            } else {
                "off"
            },
            covered: status.filter(|s| s.session_id.is_some()).map(pct_text),
            sharing,
        }
    }

    /// The small chip over the map: only while a search runs or this device shares.
    pub fn chip_text(&self) -> Option<String> {
        if self.state != "on" && !self.sharing {
            return None;
        }
        let mut text = if self.state == "on" {
            "Search on".to_owned()
        } else {
            "Search".to_owned()
        };
        if let Some(covered) = &self.covered {
            text.push_str(&format!(" · {covered}"));
        }
        if self.sharing {
            text = format!("● Sharing · {text}");
        }
        Some(text)
    }

    /// The map button's accessible name.
    pub fn button_label(&self) -> String {
        match self.state {
            "on" => "Recovery search (on)".to_owned(),
            "stopped" => "Recovery search (stopped)".to_owned(),
            _ => "Recovery search".to_owned(),
        }
    }
}

/// The recovery search's controls, in a sheet over the map opened from the map's search button
/// (or its chip while a search runs): a bottom sheet on a phone, a popover beside the map's
/// buttons on wider screens, like the Layers sheet. It stays mounted while closed (hidden), so a
/// request in flight, the last note and a typed swath width survive closing it; the confirm
/// dialogs sit outside the sheet so they cover the page as before.
#[component]
pub(in crate::telemetry_dashboard) fn RecoverySearchPanel(
    theme: ThemeConfig,
    open: bool,
    on_close: EventHandler<()>,
) -> Element {
    let factory = super::station_settings_request::use_factory();
    let status = STATUS.read().clone();
    let device = DEVICE.read().clone();
    let local_on = *LOCAL_ON.read();
    let mut confirm_share = use_signal(|| false);
    let mut confirm_clear = use_signal(|| None::<super::searched_area::ClearTarget>);
    let mut delete_mine = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut note = use_signal(|| None::<(bool, String)>);
    let mut swath = use_signal(String::new);
    use_effect(use_reactive!(|open| {
        if open {
            super::js_eval(FOCUS_FIRST_JS);
        }
    }));
    let close = move || {
        on_close.call(());
        super::js_eval(RETURN_FOCUS_JS);
    };
    let session = crate::auth::current_status();
    let can_operate = session.authenticated
        && !session.anonymous
        && (session.permissions.send_commands || crate::auth::is_admin());
    // What the station says this user may clear: their own area, and (an
    // administrator) anyone's or all of it.
    let can_clear_own = status.as_ref().is_some_and(|s| s.can_clear_own);
    let can_clear_all = status.as_ref().is_some_and(|s| s.can_clear_all);
    let link = status.as_ref().and_then(|s| s.primary_link.clone());
    let signed_in = owner().is_some();
    let active = status.as_ref().is_some_and(|s| s.active);
    let has_session = status.as_ref().is_some_and(|s| s.session_id.is_some());
    let mut run = move |work: std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<String, String>>>,
    >| {
        busy.set(true);
        spawn(async move {
            let result = work.await;
            busy.set(false);
            note.set(Some(match result {
                Ok(text) => (true, text),
                Err(e) => (false, super::igt::refusal(&e)),
            }));
        });
    };
    rsx! {
        if open {
            div { class: "gs26-map-layers-backdrop", "data-map-search-backdrop": "", onclick: move |_| close() }
        }
        div {
            id: SHEET_ID,
            class: "gs26-map-layers-sheet gs26-map-search-sheet",
            role: "dialog",
            "aria-modal": "true",
            "aria-labelledby": "gs26-map-search-title",
            "data-map-search-sheet": if open { "open" } else { "closed" },
            hidden: !open,
            onkeydown: move |event: KeyboardEvent| match event.key() {
                Key::Escape => {
                    event.prevent_default();
                    close();
                }
                Key::Tab => {
                    event.prevent_default();
                    super::board_recovery_panel::cycle_modal_focus(SHEET_ID, event.modifiers().contains(Modifiers::SHIFT));
                }
                _ => {}
            },
            section { "data-recovery-search": if active { "active" } else { "off" },
                style: "color:{theme.text_primary};font-size:0.8rem;display:grid;gap:8px;min-width:0;",
                div { class: "gs26-map-layers-head",
                    h2 { id: "gs26-map-search-title", "Recovery search" }
                    button { r#type: "button", class: "gs26-map-layers-close", "data-map-search-close": "",
                        "aria-label": "Close recovery search", title: "Close",
                        onclick: move |_| close(),
                        "×"
                    }
                }
                div { style: "display:flex;flex-wrap:wrap;align-items:center;gap:6px 12px;min-width:0;",
                    if active {
                        span { "data-search-state": "on", style: "padding:1px 8px;border-radius:999px;background:#14532d;color:#bbf7d0;font-weight:800;", "ON" }
                    } else if has_session {
                        span { "data-search-state": "stopped", style: "color:{theme.text_muted};", "Stopped" }
                    } else {
                        span { "data-search-state": "off", style: "color:{theme.text_muted};", "Off" }
                    }
                    if let Some(s) = status.as_ref().filter(|s| s.session_id.is_some()) {
                        span { "data-search-percent": "{pct_text(s)}", style: "font-weight:800;", "Covered {pct_text(s)}" }
                        span { style: "color:{theme.text_muted};", "Swath {s.settings.swath_width_m:.0} m · {s.stats.sharing} sharing · {s.stats.searchers} searchers" }
                    }
                    if device.sharing {
                        span { "data-search-sharing": "true", role: "status",
                            style: "padding:2px 8px;border-radius:999px;background:#7f1d1d;color:#fecaca;font-weight:800;",
                            "● Sharing your location track"
                        }
                    }
                }
                div { style: "display:grid;gap:8px;min-width:0;",
                    // This device: sharing (opt-in), or a local-only track.
                    div { style: "display:flex;flex-wrap:wrap;gap:6px 10px;align-items:center;",
                        if device.sharing {
                            span { "Your position goes to the station about every 5 m while the search is on. " }
                            if let Some(note) = device.background_note {
                                span { "data-search-background": "", style: "color:{theme.text_muted};", "{note} " }
                            }
                            if device.pending > 0 {
                                span { "data-search-pending": "{device.pending}", style: "color:#fbbf24;font-weight:700;", "{device.pending} fixes waiting for signal" }
                            }
                            label { style: "display:inline-flex;gap:4px;align-items:center;",
                                input { r#type: "checkbox", checked: delete_mine(), onchange: move |e| delete_mine.set(e.checked()) }
                                "also delete my uploaded track"
                            }
                            button { r#type: "button", "data-search-stop-sharing": "", disabled: busy(),
                                style: "padding:4px 10px;border-radius:999px;border:1px solid #ef4444;background:#7f1d1d;color:#fff;font-weight:800;cursor:pointer;",
                                onclick: move |_| {
                                    let delete = delete_mine();
                                    run(Box::pin(async move { stop_sharing(delete).await.map(|_| "You stopped sharing. Nothing more is sent.".to_string()) }));
                                },
                                "Stop sharing"
                            }
                        } else if active && signed_in {
                            button { r#type: "button", "data-search-share": "", disabled: busy(),
                                style: "padding:4px 10px;border-radius:999px;border:1px solid {theme.button_border};background:{theme.button_background};color:{theme.button_text};font-weight:700;cursor:pointer;",
                                onclick: move |_| confirm_share.set(true),
                                "Share my track for this search…"
                            }
                        } else if active {
                            span { style: "color:{theme.text_muted};", "Sign in to share your track." }
                        }
                        label { style: "display:inline-flex;gap:4px;align-items:center;",
                            input { r#type: "checkbox", "data-search-local": "", checked: local_on,
                                onchange: move |e| { *LOCAL_ON.write() = e.checked(); }
                            }
                            "Draw my track on this map only"
                        }
                        if local_on {
                            span { style: "color:{theme.text_muted};", "{device.local_points} fixes · {device.local_distance_m:.0} m" }
                            button { r#type: "button", style: "padding:2px 8px;border-radius:999px;border:1px solid {theme.button_border};background:none;color:inherit;cursor:pointer;",
                                onclick: move |_| { if let Ok(mut rt) = RUNTIME.lock() { rt.local = LocalTrack::default(); rt.thinner.reset(); } },
                                "Clear"
                            }
                        }
                        if (device.sharing || local_on) && !device.has_fix {
                            span { style: "color:#fbbf24;", "Waiting for this device's location…" }
                        }
                        if device.watch_pending > 0 {
                            span { style: "color:{theme.text_muted};", "Watch: {device.watch_pending} fixes to relay" }
                        }
                    }
                    if let Some(s) = status.as_ref().filter(|s| s.session_id.is_some()) {
                        div { style: "display:flex;flex-wrap:wrap;gap:4px 14px;color:{theme.text_muted};",
                            match s.target.as_ref() {
                                Some(t) => rsx! { span { "Area: {t.label.clone().unwrap_or_else(|| \"predicted landing area\".into())} ({source_label(&t.source)})" } },
                                None => rsx! { span { "No predicted landing area set: only the searched area is shown." } },
                            }
                            if let Some(t) = s.stats.target_m2 {
                                span { "{area_text(s.stats.covered_in_target_m2.unwrap_or(0.0))} of {area_text(t)} searched" }
                            }
                            span { "Swept {area_text(s.stats.swath_m2)} · walked {s.stats.distance_m / 1000.0:.2} km" }
                            if !s.active && s.accepting_uploads {
                                span { "Late uploads from devices that were out of signal are still merged." }
                            }
                        }
                        super::searched_area_view::SearchedAreaLegend { theme: theme.clone(), can_clear_all,
                            on_clear: move |(id, username): (String, String)| {
                                confirm_clear.set(Some(super::searched_area::ClearTarget::User { id, username }));
                            },
                        }
                        if let Some(link) = link.as_ref() {
                            span { "data-search-primary-link": if link.linked { "linked" } else { "offline" },
                                style: "color:{theme.text_muted};",
                                {primary_link_text(link)}
                            }
                        }
                        if can_clear_own || can_clear_all {
                            div { style: "display:flex;flex-wrap:wrap;gap:6px;align-items:center;",
                                if can_clear_own {
                                    button { r#type: "button", "data-search-clear-own": "", disabled: busy(),
                                        style: "padding:4px 10px;border-radius:999px;border:1px solid {theme.error_border};background:none;color:{theme.error_text};cursor:pointer;",
                                        onclick: move |_| confirm_clear.set(Some(super::searched_area::ClearTarget::Own)),
                                        "Clear my searched area…"
                                    }
                                }
                                if can_clear_all {
                                    button { r#type: "button", "data-search-clear": "", disabled: busy(),
                                        style: "padding:4px 10px;border-radius:999px;border:1px solid {theme.error_border};background:none;color:{theme.error_text};cursor:pointer;",
                                        onclick: move |_| confirm_clear.set(Some(super::searched_area::ClearTarget::All)),
                                        "Clear all…"
                                    }
                                }
                            }
                        }
                        if !s.searchers.is_empty() {
                            ul { "data-search-searchers": "{s.searchers.len()}", style: "margin:0;padding:0;list-style:none;display:flex;flex-wrap:wrap;gap:4px 12px;",
                                for searcher in s.searchers.iter().cloned() {
                                    li { key: "{searcher.id}", style: "display:inline-flex;gap:4px;align-items:center;",
                                        span { style: "width:10px;height:10px;border-radius:50%;background:{searcher.color};display:inline-block;" }
                                        "{searcher.name} · {searcher.distance_m:.0} m"
                                        if searcher.sharing { span { style: "color:#4ade80;", " · sharing" } }
                                    }
                                }
                            }
                        }
                    }
                    if can_operate {
                        div { style: "display:flex;flex-wrap:wrap;gap:6px;align-items:center;",
                            if active {
                                button { r#type: "button", "data-search-stop": "", disabled: busy(),
                                    style: "padding:4px 10px;border-radius:999px;border:1px solid {theme.warning_border};background:{theme.warning_background};color:{theme.warning_text};cursor:pointer;",
                                    onclick: move |_| run(Box::pin(async move {
                                        let s = super::http_post_json::<_, Status>(STOP_PATH, &json!({})).await?;
                                        apply_status(s);
                                        Ok("Search stopped. Devices stop sharing.".to_string())
                                    })),
                                    "Stop search"
                                }
                            } else {
                                button { r#type: "button", "data-search-start": "", disabled: busy(),
                                    style: "padding:4px 10px;border-radius:999px;border:1px solid {theme.button_border};background:{theme.button_background};color:{theme.button_text};cursor:pointer;",
                                    onclick: move |_| run(Box::pin(async move {
                                        let s = super::http_post_json::<_, Status>(START_PATH, &json!({})).await?;
                                        apply_status(s);
                                        Ok("Search started. Searchers can opt in to share their track.".to_string())
                                    })),
                                    "Start search"
                                }
                            }
                            crate::telemetry_dashboard::settings::form_controls::NumberWithUnit {
                                min: "2",
                                max: "500",
                                step: "1",
                                placeholder: "swath m",
                                aria_label: "Swath width (m)",
                                input_style: "width:6em;",
                                value: "{swath}",
                                oninput: move |raw: String| swath.set(raw),
                            }
                            button { r#type: "button", disabled: busy() || swath().trim().is_empty(),
                                style: "padding:4px 10px;border-radius:999px;border:1px solid {theme.button_border};background:none;color:inherit;cursor:pointer;",
                                onclick: move |_| {
                                    let text = swath();
                                    run(Box::pin(async move {
                                        let width = parse_swath(&text)?;
                                        apply_status(operator_put(factory, json!({"swath_width_m": width})).await?);
                                        Ok(format!("Swath width set to {width:.0} m."))
                                    }));
                                },
                                "Set swath"
                            }
                            button { r#type: "button", "data-search-use-prediction": "", disabled: busy(),
                                style: "padding:4px 10px;border-radius:999px;border:1px solid {theme.button_border};background:none;color:inherit;cursor:pointer;",
                                onclick: move |_| run(Box::pin(async move {
                                    let (polygon, source, label) = predicted_area().await?;
                                    apply_status(operator_put(factory, json!({"target": {"polygon": polygon, "source": source, "label": label}})).await?);
                                    Ok(format!("Search area set from the {}.", source_label(source)))
                                })),
                                "Use predicted landing area"
                            }
                            if status.as_ref().is_some_and(|s| s.target.is_some()) {
                                button { r#type: "button", disabled: busy(),
                                    style: "padding:4px 10px;border-radius:999px;border:1px solid {theme.button_border};background:none;color:inherit;cursor:pointer;",
                                    onclick: move |_| run(Box::pin(async move {
                                        apply_status(operator_put(factory, json!({"target": null})).await?);
                                        Ok("Search area removed.".to_string())
                                    })),
                                    "Remove area"
                                }
                            }
                        }
                    }
                    if let Some((ok, text)) = note() {
                        div { role: "status", style: if ok { "color:#4ade80;" } else { "color:#f87171;" }, "{text}" }
                    }
                }
            }
        }
        if confirm_share() {
            ConfirmDialog { id: "gs26-search-share".to_string(), title: "Share your track for this search?".to_string(),
                lines: vec![
                    "While this recovery search is on, this device sends its GPS position to the station about every 5 m (and every 30 s when still).".to_string(),
                    "Everyone signed in to the station sees your track and name on the search map.".to_string(),
                    "If you lose signal, positions wait on this device and are sent when you are back in range.".to_string(),
                    "Sharing stops when you press Stop sharing or the search ends. The station keeps the track only for this search; an administrator can delete it, and you can delete yours.".to_string(),
                ],
                confirm_label: "Share my track".to_string(), busy: busy(),
                on_cancel: move |_| confirm_share.set(false),
                on_confirm: move |_| {
                    confirm_share.set(false);
                    run(Box::pin(async move { start_sharing().await.map(|_| "Sharing your track for this search.".to_string()) }));
                },
            }
        }
        if let Some(target) = confirm_clear() {
            ConfirmDialog { id: "gs26-search-clear".to_string(), title: target.title(),
                lines: target.lines(),
                confirm_label: target.confirm_label(), busy: busy(),
                on_cancel: move |_| confirm_clear.set(None),
                on_confirm: move |_| {
                    confirm_clear.set(None);
                    let target = target.clone();
                    run(Box::pin(clear_searched_area(target)));
                },
            }
        }
    }
}

/// "Through the RRLS: …": where this station's search comes from and what
/// still waits for the primary.
fn primary_link_text(link: &super::recovery_search::PrimaryLink) -> String {
    let waiting = link.waiting_fixes + link.waiting_clears;
    let state = match (link.linked, link.following) {
        (true, true) => "Through the RRLS: the primary runs this search",
        (true, false) => "Through the RRLS: linked to the primary",
        (false, _) => "Through the RRLS: the primary is unreachable, this station carries on",
    };
    if waiting > 0 {
        format!("{state} · {waiting} changes waiting for the primary")
    } else {
        state.to_owned()
    }
}

/// Clears with an owner captured at the tap, so a reconnect before it does
/// not retire the request. While the station is unreachable nothing is sent
/// (or queued): the user is told to reconnect and the button stays usable.
async fn clear_searched_area(target: super::searched_area::ClearTarget) -> Result<String, String> {
    if !*crate::telemetry_dashboard::WS_CONNECTED_SIGNAL.peek() {
        return Err(super::searched_area::RECONNECT_TO_CLEAR.to_owned());
    }
    let own = STATUS.peek().as_ref().and_then(|s| s.own_user_id.clone());
    let path = target
        .path(own.as_deref())
        .ok_or("Reload the recovery search and try again.")?;
    let status = super::http_delete_json::<Status>(&path).await?;
    apply_status(status);
    refresh().await;
    Ok(target.done())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(status: Option<Status>, device: DeviceView) -> String {
        render_sheet(status, device, true)
    }

    fn render_sheet(status: Option<Status>, device: DeviceView, open: bool) -> String {
        #[derive(Props, Clone, PartialEq)]
        struct AppProps {
            open: bool,
        }
        fn app(props: AppProps) -> Element {
            rsx! { RecoverySearchPanel { theme: ThemeConfig::default(), open: props.open, on_close: |_| {} } }
        }
        let mut dom = VirtualDom::new_with_props(app, AppProps { open });
        dom.in_scope(ScopeId::ROOT, || {
            *STATUS.write() = status;
            *DEVICE.write() = device;
        });
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    }

    fn active() -> Status {
        serde_json::from_value(json!({
            "active": true, "session_id": "rs-1", "accepting_uploads": true,
            "settings": {"swath_width_m": 30.0},
            "target": {"polygon": [[1, 1], [1, 2], [2, 2]], "source": "los_prediction", "label": "95% landing area"},
            "stats": {"percent_covered": 42.5, "target_m2": 250000.0, "covered_in_target_m2": 106250.0, "swath_m2": 180000.0, "searchers": 2, "sharing": 1, "points": 10, "distance_m": 1200.0},
            "searchers": [{"id": "a", "name": "Ada's iPhone", "color": "#0ea5e9", "sharing": true, "points": 5, "distance_m": 600.0}],
            "overlay": {"kind": "search_coverage"}
        }))
        .unwrap()
    }

    #[test]
    fn the_clear_buttons_follow_what_the_station_allows() {
        let mut viewer = active();
        viewer.can_clear_own = true;
        let html = render(Some(viewer), DeviceView::default());
        assert!(html.contains("data-search-clear-own") && !html.contains("data-search-clear=\"\""));
        let mut admin = active();
        admin.can_clear_all = true;
        let html = render(Some(admin), DeviceView::default());
        assert!(html.contains("data-search-clear=") && !html.contains("data-search-clear-own"));
        let html = render(Some(active()), DeviceView::default());
        assert!(
            !html.contains("data-search-clear"),
            "nothing of theirs, not an admin"
        );
        let mut relay = active();
        relay.primary_link = Some(super::super::recovery_search::PrimaryLink {
            linked: false,
            following: true,
            waiting_fixes: 3,
            waiting_clears: 1,
        });
        let html = render(Some(relay), DeviceView::default());
        assert!(html.contains("data-search-primary-link=\"offline\""));
        assert!(html.contains("4 changes waiting for the primary"), "{html}");
    }

    #[test]
    fn the_panel_shows_mode_coverage_and_the_sharing_indicator() {
        let off = render(None, DeviceView::default());
        assert!(off.contains("data-search-state=\"off\"") && !off.contains("data-search-sharing"));
        let on = render(Some(active()), DeviceView::default());
        assert!(on.contains("data-search-state=\"on\""));
        assert!(on.contains("Covered 42.5%"), "{on}");
        assert!(on.contains("Ada&#39;s iPhone") || on.contains("Ada's iPhone"));
        assert!(on.contains("loss-of-signal prediction"));
        assert!(
            !on.contains("data-search-sharing"),
            "not sharing until the user opts in"
        );
        let sharing = render(
            Some(active()),
            DeviceView {
                sharing: true,
                pending: 3,
                ..DeviceView::default()
            },
        );
        assert!(sharing.contains("data-search-sharing=\"true\""));
        assert!(sharing.contains("Stop sharing"));
        assert!(sharing.contains("3 fixes waiting for signal"));
        assert!(sharing.contains("Draw my track on this map only"));
        assert!(!sharing.contains("data-search-background"));
        let note = model::background_note(
            Mode::Sharing,
            true,
            super::super::proximity_lock::Permission::Foreground,
        );
        let background = render(
            Some(active()),
            DeviceView {
                sharing: true,
                background_note: note,
                ..DeviceView::default()
            },
        );
        assert!(background.contains("data-search-background"));
        assert!(background.contains("in the background until you stop sharing or the search ends"));
    }

    #[test]
    fn the_controls_are_a_sheet_over_the_map_not_a_card() {
        // Closed: still mounted (a request in flight finishes) but hidden, with no backdrop.
        let closed = render_sheet(Some(active()), DeviceView::default(), false);
        assert!(
            closed.contains("data-map-search-sheet=\"closed\""),
            "{closed}"
        );
        assert!(closed.contains("hidden"), "{closed}");
        assert!(!closed.contains("data-map-search-backdrop"));
        // Open: a labelled modal dialog with a close button and the same controls as before.
        let open = render_sheet(Some(active()), DeviceView::default(), true);
        assert!(open.contains("data-map-search-sheet=\"open\""));
        assert!(open.contains("role=\"dialog\"") && open.contains("aria-modal=\"true\""));
        assert!(open.contains("aria-labelledby=\"gs26-map-search-title\""));
        assert!(
            open.contains("data-map-search-close")
                && open.contains("aria-label=\"Close recovery search\"")
        );
        assert!(open.contains("data-map-search-backdrop"));
        assert!(open.contains("id=\"gs26-map-search-sheet\""));
        // Not the old full-width card: "Recovery search" is only the sheet's heading, and no
        // card margin.
        assert_eq!(open.matches("Recovery search").count(), 1, "{open}");
        assert!(
            open.contains("<h2 id=\"gs26-map-search-title\">Recovery search</h2>"),
            "{open}"
        );
        assert!(!open.contains("margin:0 8px"));
    }

    #[test]
    fn the_map_chip_and_button_follow_the_search() {
        let off = Summary::of(None, false);
        assert_eq!(off.state, "off");
        assert_eq!(off.chip_text(), None, "no chip while no search runs");
        assert_eq!(off.button_label(), "Recovery search");
        let on = Summary::of(Some(&active()), false);
        assert_eq!(on.state, "on");
        assert_eq!(on.chip_text().as_deref(), Some("Search on · 42.5%"));
        assert_eq!(on.button_label(), "Recovery search (on)");
        let sharing = Summary::of(Some(&active()), true);
        assert_eq!(
            sharing.chip_text().as_deref(),
            Some("● Sharing · Search on · 42.5%")
        );
        let mut stopped = active();
        stopped.active = false;
        let stopped = Summary::of(Some(&stopped), false);
        assert_eq!(stopped.state, "stopped");
        assert_eq!(
            stopped.chip_text(),
            None,
            "a stopped search keeps only the button"
        );
        assert_eq!(stopped.button_label(), "Recovery search (stopped)");
    }
}
