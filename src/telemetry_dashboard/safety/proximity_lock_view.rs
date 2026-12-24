//! Proximity lock presentation and the device reporter
//! (docs/proximity-lock.md). See `proximity_lock` for the model.
//!
//! No permanent badge: a problem (no pad set, no GPS fix, permission off,
//! reports not arriving, inside the geofence, lock active or overridden) is a
//! one-shot toast when it starts, from the reporter loop (which runs whether
//! or not anything renders). The status, the override and the station's
//! settings live in Settings > Ground Station > Safety, this device's choices
//! in Settings > Client > Account; a blocked control says why itself (the
//! station's disabled reason).
use super::igt_view::ConfirmDialog;
use super::layout::ThemeConfig;
use super::proximity_lock::{self as model, *};
use super::proximity_native::{self as native, Background, Fence};
use crate::telemetry_dashboard::location::location_diag;
use crate::telemetry_dashboard::sleep_ms;
use dioxus::prelude::*;
use std::sync::Mutex;

/// What this device last decided, for the Settings line and the banner.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OwnView {
    pub participation: Participation,
    pub permission: Permission,
    pub result: Option<Result<bool, Unknown>>,
    pub reference: ReferencePoint,
    pub background: bool,
    pub last_error: Option<String>,
    /// This device takes part but has had no current fix for
    /// [`model::OWN_FIX_WARN_AFTER_MS`]: the station sees it as unknown,
    /// which only warns, so the app says so ([`own_location_warning`]).
    pub location_warning: bool,
}

impl Default for OwnView {
    fn default() -> Self {
        Self {
            participation: Participation::StationOff,
            permission: Permission::NotDetermined,
            result: None,
            reference: ReferencePoint::None,
            background: false,
            last_error: None,
            location_warning: false,
        }
    }
}

pub(crate) static OWN: GlobalSignal<OwnView> = Signal::global(OwnView::default);

/// The fix and permission from the browser or desktop location (non-mobile).
static FOREGROUND_FIX: Mutex<Option<OwnFix>> = Mutex::new(None);

static FOREGROUND_PERMISSION: Mutex<Permission> = Mutex::new(Permission::NotDetermined);

#[cfg(not(target_os = "android"))]
fn set_foreground(fix: Option<OwnFix>, permission: Permission) {
    if let Ok(mut slot) = FOREGROUND_PERMISSION.lock() {
        *slot = permission;
    }
    if let Some(fix) = fix
        && let Ok(mut slot) = FOREGROUND_FIX.lock()
    {
        *slot = Some(fix);
    }
}

// ---------------------------------------------------------------------------
// Local preferences

fn account_key() -> Option<(String, String)> {
    let session = crate::auth::current_session()?;
    if session.session.anonymous {
        return None;
    }
    let user = session.session.username.clone().filter(|u| !u.is_empty())?;
    Some((format!("{}|{}", super::UrlConfig::base_http(), user), user))
}

fn load_prefs() -> Prefs {
    Prefs::parse(&super::persist::get_string(PREFS_KEY).unwrap_or_default())
}

fn edit_prefs(key: &str, f: impl FnOnce(&mut AccountPrefs)) {
    let mut prefs = load_prefs();
    let mut account = prefs.account(key);
    f(&mut account);
    prefs.accounts.insert(key.to_owned(), account);
    if let Ok(raw) = serde_json::to_string(&prefs) {
        super::persist::set_string(PREFS_KEY, &raw);
    }
    PREFS_REVISION.with_mut(|r| *r += 1);
}

/// Bumped on every local preference change so views re-read them.
static PREFS_REVISION: GlobalSignal<u64> = Signal::global(|| 0);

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

/// This device's name as the proximity lock shows it; the station's
/// settings audit rows name the device with it too.
pub(crate) fn this_device_name() -> String {
    match account_key() {
        Some((key, user)) => device_name(&load_prefs().account(&key), &user),
        None => default_device_name("", platform()),
    }
}

fn device_name(prefs: &AccountPrefs, user: &str) -> String {
    prefs
        .device_name
        .clone()
        .filter(|n| valid_device_name(n))
        .unwrap_or_else(|| default_device_name(user, platform()))
}

fn current_permission() -> Permission {
    if native::NATIVE_MOBILE {
        native::permission()
    } else {
        FOREGROUND_PERMISSION
            .lock()
            .map(|p| *p)
            .unwrap_or(Permission::NotDetermined)
    }
}

/// The fix and its source, for the app's log.
fn current_fix_with_source() -> (Option<OwnFix>, &'static str) {
    if native::NATIVE_MOBILE {
        match native::own_fix_with_source() {
            Some((fix, source)) => (Some(fix), source),
            None => (None, "native location"),
        }
    } else {
        let source = if cfg!(target_arch = "wasm32") {
            "browser geolocation"
        } else {
            "desktop location"
        };
        (FOREGROUND_FIX.lock().ok().and_then(|f| *f), source)
    }
}

/// Why background location is on or off (the app's log).
fn background_reason(
    native_mobile: bool,
    participation: Participation,
    permission: Permission,
    station_heard_age_ms: Option<i64>,
) -> String {
    if !native_mobile {
        return "no background location on this platform".into();
    }
    let heard = match station_heard_age_ms {
        Some(age) => format!("station heard {} s ago", age / 1000),
        None => "station not heard".into(),
    };
    format!("{participation:?}, permission {permission:?}, {heard}")
}

// ---------------------------------------------------------------------------
// Runtime: status poll, location source and reporter

/// Mounted once in the dashboard. Reads the station's status, keeps this
/// device's location source running while it participates, and reports.
#[component]
pub(in crate::telemetry_dashboard) fn ProximityRuntime() -> Element {
    // The status also arrives on the websocket; this covers a station that
    // was reached before the socket and keeps it fresh.
    use_future(move || async move {
        loop {
            if let Ok(status) = super::http_get_json::<Status>(STATUS_PATH).await {
                model::apply_status(status);
            }
            super::status_push::wait(STATUS_PATH, 30_000).await;
        }
    });
    use_future(move || async move { reporter().await });
    // The reporter stops with this component (signed out, left the
    // dashboard): so does the background location it asked for.
    use_drop(|| native::set_background(Background::Off));
    let own = OWN.read().clone();
    // The browser or desktop prompts as soon as location is first read, so
    // that waits until the user has read the explanation and agreed.
    let foreground_source =
        !native::NATIVE_MOBILE && own.participation.participating() && explained();
    rsx! {
        location_diag::LocationDiagnostics {}
        if foreground_source {
            ForegroundLocation {}
        }
    }
}

/// The desktop and browser location source, only while participating.
#[component]
fn ForegroundLocation() -> Element {
    #[cfg(target_arch = "wasm32")]
    {
        use_future(move || async move {
            let mut script = document::eval(&format!(
                "const REFRESH_MS = {};{}",
                model::FOREGROUND_FIX_REFRESH_MS,
                r#"
                if (!('geolocation' in navigator)) { dioxus.send({ok:false, code:0}); }
                else {
                    const ok = p => dioxus.send({ok:true, lat:p.coords.latitude, lon:p.coords.longitude, acc:p.coords.accuracy, t:p.timestamp});
                    const err = e => dioxus.send({ok:false, code:e.code});
                    const id = navigator.geolocation.watchPosition(ok, err,
                        {enableHighAccuracy:true, maximumAge:10000, timeout:30000});
                    // A watch reports only movement: on a device that stays put the
                    // fix would age past OWN_FIX_FRESH_MS and the station would see
                    // "cannot tell" (which does not block) every 5 min. Ask for a
                    // fresh fix every minute so it never ages out while location works.
                    const refresh = setInterval(() => navigator.geolocation.getCurrentPosition(ok, err,
                        {enableHighAccuracy:true, maximumAge:0, timeout:30000}), REFRESH_MS);
                    window.__gs26ProximityStop = () => { navigator.geolocation.clearWatch(id); clearInterval(refresh); };
                }
                "#
            ));
            while let Ok(message) = script.recv::<serde_json::Value>().await {
                if message["ok"].as_bool() == Some(true) {
                    let fix = OwnFix {
                        lat: message["lat"].as_f64().unwrap_or(f64::NAN),
                        lon: message["lon"].as_f64().unwrap_or(f64::NAN),
                        accuracy_m: message["acc"].as_f64(),
                        at_ms: message["t"]
                            .as_f64()
                            .map_or_else(super::current_wallclock_ms, |t| t as i64),
                    };
                    set_foreground(Some(fix), Permission::Foreground);
                } else {
                    // 1 PERMISSION_DENIED, 2 POSITION_UNAVAILABLE, 3 TIMEOUT, 0 no API.
                    let code = message["code"].as_i64().unwrap_or(-1);
                    crate::debug_log::event(
                        "location",
                        &format!("web-error:{code}"),
                        crate::debug_log::Every::Ms(60_000),
                        &format!(
                            "proximity lock: browser geolocation error {}",
                            match code {
                                1 => "permission denied (1)",
                                2 => "position unavailable (2)",
                                3 => "timeout (3)",
                                0 => "no Geolocation API (0)",
                                _ => "unknown",
                            }
                        ),
                    );
                    let permission = match message["code"].as_i64() {
                        Some(1) => Permission::Denied,
                        Some(0) => Permission::Unsupported,
                        _ => *FOREGROUND_PERMISSION.lock().unwrap(),
                    };
                    set_foreground(None, permission);
                }
            }
        });
        use_drop(|| {
            document::eval("window.__gs26ProximityStop?.(); delete window.__gs26ProximityStop;");
        });
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    use_future(move || async move {
        loop {
            match super::gps::one_shot_location(std::time::Duration::from_secs(10)).await {
                Ok(fix) => set_foreground(
                    Some(OwnFix {
                        lat: fix.latitude,
                        lon: fix.longitude,
                        accuracy_m: fix.accuracy_m,
                        at_ms: super::current_wallclock_ms(),
                    }),
                    Permission::Foreground,
                ),
                Err(error) => {
                    crate::debug_log::event(
                        "location",
                        "desktop-error",
                        crate::debug_log::Every::Ms(60_000),
                        &format!("proximity lock: desktop location failed: {error}"),
                    );
                    let lower = error.to_lowercase();
                    let permission = if lower.contains("denied") || lower.contains("restricted") {
                        Permission::Denied
                    } else if lower.contains("cannot share") || lower.contains("unsupported") {
                        Permission::Unsupported
                    } else {
                        *FOREGROUND_PERMISSION.lock().unwrap()
                    };
                    set_foreground(None, permission);
                }
            }
            sleep_ms(15_000).await;
        }
    });
    rsx! {}
}

struct Reporter {
    previous: Option<bool>,
    last_sent: Option<(Report, i64)>,
    seq: u64,
    /// What the native layer was last told; `None` until the first tick,
    /// which always applies its decision.
    background: Option<Background>,
    retry_after_ms: i64,
    /// Since when this participating device has had no current fix.
    no_fix_since_ms: Option<i64>,
}

/// The reporting loop: evaluates every second, sends on change and every
/// heartbeat. Runs only while the app does: nothing relaunches a closed app
/// to run it (docs/proximity-lock.md, "In the background").
async fn reporter() {
    let mut r = Reporter {
        previous: None,
        last_sent: None,
        seq: 0,
        background: None,
        retry_after_ms: 0,
        no_fix_since_ms: None,
    };
    loop {
        tick(&mut r).await;
        sleep_ms(1000).await;
    }
}

async fn tick(r: &mut Reporter) {
    let now = super::current_wallclock_ms();
    let status = PROXIMITY_STATUS.peek().clone();
    let settings = status
        .as_ref()
        .map(|s| s.settings.clone())
        .unwrap_or_default();
    let account = account_key();
    let prefs = account
        .as_ref()
        .map(|(key, _)| load_prefs().account(key))
        .unwrap_or_default();
    let permission = current_permission();
    let participation = Participation::of(
        settings.enabled,
        account.is_some(),
        prefs.opted_out,
        permission,
    );
    let reference = choose_reference(status.as_ref().and_then(|s| s.pad));
    let (fix, source) = if participation.participating() {
        current_fix_with_source()
    } else {
        (None, "")
    };
    if participation.participating() {
        location_diag::note_source("proximity lock", source, fix.is_some());
        if let Some(f) = fix
            && now.saturating_sub(f.at_ms) > model::OWN_FIX_FRESH_MS
        {
            location_diag::note_stale("proximity lock", source, now.saturating_sub(f.at_ms));
        }
    }
    let geofence = Geofence::of(&settings);
    let result = participation
        .participating()
        .then(|| model::evaluate(&geofence, r.previous, fix, reference, now));
    r.no_fix_since_ms = no_fix_since(r.no_fix_since_ms, result, now);
    if let Some(Ok(inside)) = result {
        r.previous = Some(inside);
    } else if !participation.participating() {
        r.previous = None;
    }
    // Background operation follows participation; the fence follows the
    // reference. Location keeps running without a reference (see
    // `Background::Location`).
    let want = background_want(
        native::NATIVE_MOBILE,
        participation,
        permission,
        model::status_heard_age_ms(now),
        reference,
        &geofence,
    );
    if !r.background.is_some_and(|b| b.same_as(&want, 25.0)) {
        if native::NATIVE_MOBILE {
            location_diag::note_background(
                !matches!(want, Background::Off),
                &background_reason(
                    native::NATIVE_MOBILE,
                    participation,
                    permission,
                    model::status_heard_age_ms(now),
                ),
            );
        }
        native::set_background(want);
        r.background = Some(want);
    }
    let background = background_capable(platform(), permission);
    let mut error = OWN.peek().last_error.clone();
    if let Some((_, user)) = account.as_ref().filter(|_| participation.reports())
        && now >= r.retry_after_ms
    {
        let next = build_report(
            &device_id(),
            &device_name(&prefs, user),
            platform(),
            participation,
            result,
            fix,
            reference,
            background,
            r.seq + 1,
            now,
        );
        let interval = if next.participating {
            HEARTBEAT_MS
        } else {
            300_000
        };
        if report_due_every(
            r.last_sent.as_ref().map(|(rep, at)| (rep, *at)),
            &next,
            now,
            interval,
        ) {
            r.seq += 1;
            match super::http_post_json::<_, Status>(REPORT_PATH, &next).await {
                Ok(status) => {
                    model::apply_status(status);
                    r.last_sent = Some((next, now));
                    error = None;
                }
                Err(e) => {
                    r.retry_after_ms = now + 5_000;
                    error = Some(super::igt::refusal(&e));
                }
            }
        }
    } else if !participation.reports() {
        r.last_sent = None;
        error = None;
    }
    let view = OwnView {
        participation,
        permission,
        result,
        reference,
        background,
        last_error: error,
        location_warning: r
            .no_fix_since_ms
            .is_some_and(|since| now.saturating_sub(since) >= model::OWN_FIX_WARN_AFTER_MS),
    };
    if *OWN.peek() != view {
        *OWN.write() = view;
    }
}

/// Background location stops once the station has not answered for this
/// long: the reports cannot reach it, so keeping the phone awake for them
/// only costs battery (docs/proximity-lock.md, "In the background").
pub(crate) const STATION_SILENT_STOP_MS: i64 = 30 * 60_000;

/// What the native layer should keep running: location while this phone
/// takes part with a granted permission (the station has the lock on, the
/// user is signed in and has not opted out) and the station has answered
/// recently, with the pad for the accuracy choice when there is one.
/// Otherwise nothing: no location, so iOS suspends the app in the
/// background and Android stops the foreground service.
fn background_want(
    native_mobile: bool,
    participation: Participation,
    permission: Permission,
    station_heard_age_ms: Option<i64>,
    reference: ReferencePoint,
    geofence: &Geofence,
) -> Background {
    let station_answering = station_heard_age_ms.is_some_and(|age| age < STATION_SILENT_STOP_MS);
    let running = native_mobile
        && station_answering
        && participation == Participation::Participating
        && matches!(permission, Permission::Foreground | Permission::Background);
    if !running {
        return Background::Off;
    }
    Background::Location(reference.point().map(|p| Fence {
        lat: p.lat,
        lon: p.lon,
        radius_m: (geofence.radius_m + geofence.exit_margin_m).max(100.0),
    }))
}

/// [`report_due`] with a heartbeat interval: opted-out devices need none
/// (they are never unknown), so they repeat only every few minutes.
fn report_due_every(
    last: Option<(&Report, i64)>,
    next: &Report,
    now_ms: i64,
    interval_ms: i64,
) -> bool {
    match last {
        Some((_, at)) if now_ms.saturating_sub(at) < interval_ms => {
            model::report_due(last.map(|(r, _)| (r, now_ms)), next, now_ms)
        }
        _ => true,
    }
}

// ---------------------------------------------------------------------------
// Banners

const CSS: &str = r#"
.gs26-prox-ask{margin:6px 8px;padding:10px 12px;border-radius:10px;border:1px solid var(--gs-info-line,#2563eb);display:grid;gap:8px}
"#;

/// This device's location request while its answer is pending (it must
/// explain what is sent before the prompt), and the warning while this
/// device takes part without a current location fix (the station then sees
/// it as unknown, which only warns: the lock does not block because of it,
/// so it must not pass silently). Nothing else about the lock is shown
/// proactively: a refused command says why where it was tried.
#[component]
pub(in crate::telemetry_dashboard) fn ProximityBanner() -> Element {
    let own = OWN.read().clone();
    let warning = own_location_warning(&own);
    rsx! {
        if show_ask(&own, explained()) {
            style { {CSS} }
            PermissionAsk { own }
        } else if let Some(text) = warning {
            p { role: "status", class: "gs-notice gs-notice--warn", "data-proximity-own-stale": "", style: "margin:6px 8px;", "{text}" }
        }
    }
}

/// When this participating device's own fix went missing or out of date
/// (`None` while it has a current one): the start of the run of "no fix"
/// evaluations, kept until a current fix returns.
fn no_fix_since(
    since: Option<i64>,
    result: Option<Result<bool, Unknown>>,
    now: i64,
) -> Option<i64> {
    match result {
        Some(Err(Unknown::NoFix)) => Some(since.unwrap_or(now)),
        _ => None,
    }
}

/// The warning while this device takes part without a current fix. Stale is
/// warn only (the station's default `stale_policy: warn`): this device is
/// shown as unknown everywhere and the lock does not block because of it.
pub(crate) fn own_location_warning(own: &OwnView) -> Option<String> {
    (own.location_warning && own.participation == Participation::Participating).then(|| {
        "Proximity lock: this device has no current location fix, so the station cannot tell whether you are near the pad. \
         It only warns about unknown devices and does not block: stay clear of the pad until location returns."
            .to_owned()
    })
}

/// Ask (with the explanation) while the first permission answer is pending,
/// and once more on a phone for background ("Always") location.
fn show_ask(own: &OwnView, explained: bool) -> bool {
    match own.participation {
        Participation::AwaitingPermission => native::NATIVE_MOBILE || !explained,
        Participation::Participating => {
            native::NATIVE_MOBILE && own.permission == Permission::Foreground && !explained
        }
        _ => false,
    }
}

fn explained() -> bool {
    let _ = PREFS_REVISION.read();
    account_key().is_some_and(|(key, _)| load_prefs().account(&key).explained)
}

/// The station's request for this device's location, with what is sent.
#[component]
fn PermissionAsk(own: OwnView) -> Element {
    let radius = PROXIMITY_STATUS
        .read()
        .as_ref()
        .map_or(150, |s| s.settings.radius_m);
    let upgrade = own.permission == Permission::Foreground;
    let ask = move |_| {
        // The background explanation is shown once; the first request leads
        // to it on a phone once "while in use" is granted.
        if (upgrade || !native::NATIVE_MOBILE)
            && let Some((key, _)) = account_key()
        {
            edit_prefs(&key, |p| p.explained = true);
        }
        // Phones: the OS prompt. Elsewhere the browser or desktop prompts
        // when the location source starts, which `explained` now allows.
        native::request_permission(native::NATIVE_MOBILE);
    };
    let decline = move |_| {
        if let Some((key, _)) = account_key() {
            edit_prefs(&key, |p| {
                p.explained = true;
                if !upgrade {
                    p.opted_out = true;
                }
            });
        }
    };
    rsx! {
        section { class: "gs26-prox-ask", "data-proximity-ask": "", role: "dialog", "aria-label": "Proximity lock location request",
            strong { "This station uses a personnel proximity lock" }
            p { style: "margin:0;",
                "While someone is within {radius} m of the pad, the station refuses arming and filling. "
                "This device works out on the device whether you are within that distance and sends the station only "
                "\"in range\" or \"out of range\". Your location never leaves this device."
            }
            p { style: "margin:0;",
                if upgrade {
                    "Allow location \"Always\" / \"All the time\" so it keeps reporting while the app is in the background; otherwise it reports only while open."
                } else {
                    "{platform_note(platform())} You can opt out at any time in Settings > Client > Account; denying location counts as opting out."
                }
            }
            div { style: "display:flex;gap:8px;flex-wrap:wrap;",
                button { r#type: "button", class: "gs-btn gs-btn--primary", "data-proximity-allow": "", onclick: ask,
                    if upgrade { "Allow in the background" } else { "Allow location" }
                }
                button { r#type: "button", class: "gs-btn", onclick: decline,
                    if upgrade { "Only while open" } else { "Opt out on this device" }
                }
            }
        }
    }
}

/// What the status line says about the lock as a whole.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum LockState {
    /// The station has not sent a status (or does not have the lock).
    Unavailable,
    Off,
    Active(String),
    Overridden(OverrideView),
    Warning(String),
    Clear,
}

impl LockState {
    pub(crate) fn of(status: Option<&Status>) -> Self {
        let Some(status) = status else {
            return Self::Unavailable;
        };
        if !status.settings.enabled {
            Self::Off
        } else if status.active {
            Self::Active(
                status
                    .reason
                    .clone()
                    .unwrap_or_else(|| "Proximity lock active".into()),
            )
        } else if let Some(o) = status.override_view.clone() {
            Self::Overridden(o)
        } else if let Some(warning) = status.warning.clone() {
            Self::Warning(warning)
        } else {
            Self::Clear
        }
    }

    pub(crate) fn key(&self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::Off => "off",
            Self::Active(_) => "active",
            Self::Overridden(_) => "override",
            Self::Warning(_) => "warning",
            Self::Clear => "clear",
        }
    }
}

/// Settings > Ground Station > Safety: the lock's live status, always shown
/// there: on / off / active / overridden, the pad, who is in range, unknown
/// or ignored, what the station refuses and always allows (its lists), the
/// override (anyone with command permission starts or ends it),
/// the per-device ignore for a stuck or crashed device, and every device.
#[component]
pub(in crate::telemetry_dashboard) fn ProximityStatusPanel() -> Element {
    let status = PROXIMITY_STATUS.read().clone();
    let state = LockState::of(status.as_ref());
    let admin = crate::auth::is_admin();
    // Starting and ending the override or a device ignore needs command
    // permission (the station checks it too); confirmations are unchanged.
    let can_command = crate::auth::current_status().permissions.send_commands;
    let enabled = status.as_ref().is_some_and(|s| s.settings.enabled);
    let pad = status.as_ref().and_then(|s| s.pad);
    let radius = status.as_ref().map_or(0, |s| s.settings.radius_m);
    let (in_range, unknown, ignorable, ignored, devices, lists, condition) = match status.as_ref() {
        Some(s) if enabled => (
            s.names(DeviceState::InRange),
            s.names(DeviceState::Unknown),
            s.devices
                .iter()
                .filter(|d| {
                    d.ignored.is_none()
                        && matches!(d.state, DeviceState::InRange | DeviceState::Unknown)
                })
                .cloned()
                .collect::<Vec<_>>(),
            s.devices
                .iter()
                .filter(|d| d.ignored.is_some())
                .cloned()
                .collect::<Vec<_>>(),
            s.devices.clone(),
            command_lists_text(s),
            s.condition,
        ),
        _ => Default::default(),
    };
    let summary = status
        .as_ref()
        .filter(|_| enabled)
        .map(|s| s.summary.clone())
        .filter(|s| !s.is_empty());
    let overridden = matches!(state, LockState::Overridden(_));
    rsx! {
        section { "aria-label": "Proximity lock status", "data-proximity-status": "", "data-proximity-state": state.key(), style: "display:grid;gap:8px;min-width:0;",
            super::info_modal::InfoHeading { title: "Proximity lock".to_string(),
                info: "While the lock is on, devices that take part tell the station only whether they are within the radius of the pad. While one is, the station refuses the commands it gates and always runs the ones it allows; a blocked button says why. Without a pad the station only warns: distance can't be checked.\n\nAnyone with command permission can override the lock for a few minutes (the pad team filling on purpose) or ignore one stuck device. Both are confirmed, logged with their name, shown here to everyone and end by themselves.".to_string() }
            match state.clone() {
                LockState::Unavailable => rsx! { p { role: "status", class: "gs26-station-note", "This station has not reported a proximity lock status." } },
                LockState::Off => rsx! { p { role: "status", style: "margin:0;", strong { "Off. " } "The station does not check who is near the pad." } },
                LockState::Active(reason) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;", strong { "{reason}." } } },
                LockState::Overridden(o) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;",
                    strong { "Overridden " } "by {o.by} ({remaining_text(o.expires_ms, super::current_wallclock_ms())} left): {o.reason}." } },
                LockState::Warning(warning) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;", "{warning}." } },
                LockState::Clear => rsx! { p { role: "status", style: "margin:0;", strong { "On. " } "Nobody is reported within {radius} m of the pad." } },
            }
            if status.is_some() {
                PadLine { pad, admin }
            }
            if let Some(summary) = summary {
                p { class: "gs26-station-note", "data-proximity-summary": "", "{summary}" }
            }
            if !in_range.is_empty() {
                p { style: "margin:0;", "data-proximity-in-range": "", strong { "In range: " } "{in_range.join(\", \")}" }
            }
            if !unknown.is_empty() {
                p { style: "margin:0;", "data-proximity-unknown": "", strong { "Unknown (not reporting): " } "{unknown.join(\", \")}" }
            }
            for device in ignored {
                IgnoredDevice { device, can_end: can_command }
            }
            for line in lists {
                p { class: "gs26-station-note", "data-proximity-commands": "", "{line}" }
            }
            if overridden && can_command {
                EndOverride {}
            } else if can_command && condition {
                StartOverride {}
            }
            if can_command && !ignorable.is_empty() {
                IgnoreDevice { devices: ignorable }
            }
            if !devices.is_empty() {
                crate::telemetry_dashboard::RememberedDetails { section_id: "safety.proximity.devices", "data-proximity-device-list": "", summary: rsx! { "Devices ({devices.len()})" },
                    DeviceTable { devices, admin }
                }
            }
        }
    }
}

/// Whether the pad (the lock's centre) is set, and where to set it.
#[component]
fn PadLine(pad: Option<Pad>, admin: bool) -> Element {
    rsx! {
        div { "data-proximity-pad": if pad.is_some() { "set" } else { "unset" }, style: "display:flex;flex-wrap:wrap;gap:8px;align-items:center;",
            if let Some(p) = pad {
                span { strong { "Pad: " } {crate::geo_position::format_lat_lon(Some((p.lat_deg, p.lon_deg)), 5)} }
            } else {
                span { strong { "Pad: " } "not set. Warning only: distance can't be checked, so devices near the pad are not detected and nothing is refused for proximity." }
            }
            if admin {
                button { r#type: "button", class: "gs-btn", "data-proximity-set-pad": "",
                    onclick: move |_| super::settings_navigation::open_station_positions(),
                    if pad.is_some() { "Change in Station locations" } else { "Set in Station locations" }
                }
            } else if pad.is_none() {
                span { class: "gs26-station-note", "An administrator sets it in {super::settings_navigation::STATION_LOCATIONS_PATH}." }
            }
        }
    }
}

/// One ignored device: who ignored it, why, the time left, and End.
#[component]
fn IgnoredDevice(device: DeviceView, can_end: bool) -> Element {
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let Some(ignore) = device.ignored.clone() else {
        return rsx! {};
    };
    let id = device.id.clone();
    rsx! {
        div { style: "display:flex;flex-wrap:wrap;gap:8px;align-items:center;", "data-proximity-ignored": "{device.name}",
            span { strong { "Ignored: " } "{device.name} by {ignore.by} ({remaining_text(ignore.expires_ms, super::current_wallclock_ms())} left): {ignore.reason}" }
            if can_end {
                button { r#type: "button", class: "gs-btn", disabled: busy(), "data-proximity-end-ignore": "",
                    onclick: move |_| {
                        let id = id.clone();
                        busy.set(true);
                        spawn(async move {
                            let reply = super::http_post_json::<_, Status>(IGNORE_END_PATH, &serde_json::json!({"id": id})).await;
                            busy.set(false);
                            match reply {
                                Ok(status) => model::apply_status(status),
                                Err(e) => message.set(Some(format!("Not ended: {}", super::igt::refusal(&e)))),
                            }
                        });
                    },
                    "Count it again"
                }
            }
        }
        if let Some(text) = message() { p { role: "status", style: "margin:0;", "{text}" } }
    }
}

/// Ignore one stuck, crashed or forgotten device for a while (command
/// permission, confirmed, logged, shown to everyone, ends by itself).
#[component]
fn IgnoreDevice(devices: Vec<DeviceView>) -> Element {
    let mut chosen = use_signal(|| devices.first().map(|d| d.id.clone()).unwrap_or_default());
    let mut minutes = use_signal(|| "10".to_string());
    let mut reason = use_signal(String::new);
    let mut open = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    // The chosen device, or the first one when it left the list.
    let picked = devices
        .iter()
        .find(|d| d.id == *chosen.read())
        .or_else(|| devices.first())
        .map(|d| (d.id.clone(), d.name.clone()))
        .unwrap_or_default();
    let parsed = minutes
        .read()
        .trim()
        .parse::<u32>()
        .map_err(|_| "Minutes must be a number.".to_string())
        .and_then(|m| validate_ignore(&picked.0, m, &reason.read()));
    let name = picked.1.clone();
    rsx! {
        div { style: "display:flex;flex-wrap:wrap;gap:8px;align-items:end;", "data-proximity-ignore": "",
            label { style: "display:grid;gap:2px;", "Device"
                select { value: "{picked.0}", onchange: move |e| chosen.set(e.value()),
                    for device in devices.iter() {
                        option { value: "{device.id}", selected: device.id == picked.0, "{device.name}" }
                    }
                }
            }
            label { style: "display:grid;gap:2px;", "Minutes (1–30)"
                crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "1", max: "30", integer: true, value: "{minutes}", input_style: "width:6ch;", oninput: move |raw: String| minutes.set(raw) }
            }
            label { style: "display:grid;gap:2px;flex:1;min-width:16ch;", "Reason"
                input { r#type: "text", value: "{reason}", placeholder: "phone crashed in the trailer", oninput: move |e| reason.set(e.value()) }
            }
            button { r#type: "button", class: "gs-btn", "data-proximity-ignore-start": "", disabled: parsed.is_err() || busy(),
                onclick: move |_| open.set(true), "Ignore this device…" }
        }
        if let Some(text) = message() { p { role: "status", style: "margin:0;", "{text}" } }
        if open() && let Ok(request) = parsed.clone() {
            ConfirmDialog { id: "gs26-proximity-ignore", title: format!("Ignore {name}?"),
                lines: vec![
                    format!("For {} minutes the station ignores {name}: it does not block or warn whatever it reports. Every other device still counts.", request.minutes),
                    "Use it for a device that is stuck, crashed or left near the pad, after checking that nobody is there. It is logged with your name and reason, shown to everyone, and ends by itself.".to_string(),
                ],
                confirm_label: "Ignore".to_string(), busy: busy(),
                on_cancel: move |_| open.set(false),
                on_confirm: move |_| {
                    let request = request.clone();
                    busy.set(true);
                    spawn(async move {
                        let reply = super::http_post_json::<_, Status>(IGNORE_PATH, &request).await;
                        busy.set(false);
                        open.set(false);
                        match reply {
                            Ok(status) => { model::apply_status(status); message.set(Some("Device ignored.".into())); }
                            Err(e) => message.set(Some(format!("Not ignored: {}", super::igt::refusal(&e)))),
                        }
                    });
                },
            }
        }
    }
}

#[component]
fn StartOverride() -> Element {
    let mut open = use_signal(|| false);
    let mut minutes = use_signal(|| "10".to_string());
    let mut reason = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let parsed = minutes
        .read()
        .trim()
        .parse::<u32>()
        .map_err(|_| "Minutes must be a number.".to_string())
        .and_then(|m| validate_override(m, &reason.read()));
    rsx! {
        div { style: "display:flex;flex-wrap:wrap;gap:8px;align-items:end;",
            label { style: "display:grid;gap:2px;", "Override minutes (1–30)"
                crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "1", max: "30", integer: true, value: "{minutes}", input_style: "width:6ch;", oninput: move |raw: String| minutes.set(raw) }
            }
            label { style: "display:grid;gap:2px;flex:1;min-width:16ch;", "Reason"
                input { r#type: "text", value: "{reason}", placeholder: "pad team filling on purpose", oninput: move |e| reason.set(e.value()) }
            }
            button { r#type: "button", class: "gs-btn", "data-proximity-override": "", disabled: parsed.is_err() || busy(),
                onclick: move |_| open.set(true), "Override proximity lock…" }
        }
        if let Err(problem) = parsed.as_ref() && !reason.read().is_empty() {
            p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;", "{problem}" }
        }
        if let Some(text) = message() { p { role: "status", style: "margin:0;", "{text}" } }
        if open() && let Ok(request) = parsed.clone() {
            ConfirmDialog { id: "gs26-proximity-override", title: "Override the proximity lock?".to_string(),
                lines: vec![
                    format!("For {} minutes, arming and pressurizing are allowed with people within the lockout radius.", request.minutes),
                    "Use it only when the people near the rocket are meant to be there (the pad team filling). It is logged with your name and reason, shown on every view, and ends by itself.".to_string(),
                ],
                confirm_label: "Override".to_string(), busy: busy(),
                on_cancel: move |_| open.set(false),
                on_confirm: move |_| {
                    let request = request.clone();
                    busy.set(true);
                    spawn(async move {
                        let reply = super::http_post_json::<_, Status>(OVERRIDE_PATH, &request).await;
                        busy.set(false);
                        open.set(false);
                        match reply {
                            Ok(status) => { model::apply_status(status); message.set(Some("Override active.".into())); }
                            Err(e) => message.set(Some(format!("Override refused: {}", super::igt::refusal(&e)))),
                        }
                    });
                },
            }
        }
    }
}

#[component]
fn EndOverride() -> Element {
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    rsx! {
        button { r#type: "button", class: "gs-btn gs-btn--primary", disabled: busy(), "data-proximity-end-override": "",
            onclick: move |_| {
                busy.set(true);
                spawn(async move {
                    let reply = super::http_post_json::<_, Status>(OVERRIDE_END_PATH, &serde_json::json!({})).await;
                    busy.set(false);
                    match reply {
                        Ok(status) => model::apply_status(status),
                        Err(e) => message.set(Some(format!("Not ended: {}", super::igt::refusal(&e)))),
                    }
                });
            },
            "End override now"
        }
        if let Some(text) = message() { p { role: "status", style: "margin:0;", "{text}" } }
    }
}

// ---------------------------------------------------------------------------
// Settings

/// Behind the (i) of "This device".
const USER_INFO: &str = "When the station turns the lock on, this device takes part unless you opt out here. It works out on the device whether you are within the lockout radius of the pad and sends the station only in range / out of range. Your location is never sent.\n\nThese choices are stored on this device for your account.";

fn permission_text(permission: Permission) -> &'static str {
    match permission {
        Permission::NotDetermined => "Not asked yet",
        Permission::Denied => "Denied (counts as opting out)",
        Permission::Foreground => "While the app is open",
        Permission::Background => "Always (background)",
        Permission::Unsupported => "No location on this device",
    }
}

/// Settings > Account, "This device": participation,
/// permission, and what this device reports. Stored on this device only.
#[component]
pub(in crate::telemetry_dashboard) fn ProximityUserSettings() -> Element {
    let _ = PREFS_REVISION.read();
    let status = PROXIMITY_STATUS.read().clone();
    // Bumped when an opt-out change is cancelled, to redraw the box.
    let mut participation_redraw = use_signal(|| 0u64);
    let own = OWN.read().clone();
    let Some((key, user)) = account_key() else {
        return rsx! { section { "data-proximity-user": "", style: "display:grid;gap:10px;min-width:0;",
            super::info_modal::InfoHeading { title: "This device".to_string(), info: USER_INFO.to_string() }
            p { class: "gs26-station-note", "Sign in to take part in the proximity lock." }
        } };
    };
    let prefs = load_prefs().account(&key);
    let name = device_name(&prefs, &user);
    let mut draft = use_signal(|| name.clone());
    let enabled = status.as_ref().is_some_and(|s| s.settings.enabled);
    let state = own_state_text(own.participation, own.result, own.reference);
    let key_toggle = key.clone();
    let key_name = key.clone();
    rsx! {
        section { "data-proximity-user": "", style: "display:grid;gap:10px;min-width:0;",
            super::info_modal::InfoHeading { title: "This device".to_string(), info: USER_INFO.to_string() }
            if !enabled {
                p { role: "status", class: "gs-notice", style: "margin:0;", "The station has the proximity lock off. Nothing is sent." }
            }
            label { style: "display:flex;gap:8px;align-items:center;font-weight:700;",
                for (redraw_key, _) in crate::telemetry_dashboard::list_keys::keyed([participation_redraw()], |r| format!("participate-{r}")) { input { key: "{redraw_key}", r#type: "checkbox", "data-proximity-participate": "", checked: !prefs.opted_out,
                    onchange: { let key_toggle = key_toggle.clone(); move |e: Event<FormData>| {
                        let on = e.checked();
                        let key_toggle = key_toggle.clone();
                        let state = |on: bool| if on { "Takes part" } else { "Opted out" };
                        spawn(async move {
                            let Some(asked) = super::setting_confirm::ask("proximity_participation", state(!on), state(on)).await else {
                                *participation_redraw.write() += 1;
                                return;
                            };
                            edit_prefs(&key_toggle, |p| p.opted_out = !on);
                            asked.record();
                        });
                    } },
                } }
                "Take part on this device"
            }
            dl { style: "display:grid;grid-template-columns:max-content minmax(0,1fr);gap:4px 12px;margin:0;",
                dt { style: "font-weight:700;", "Location permission" }
                dd { style: "margin:0;", "data-proximity-permission": "", "{permission_text(own.permission)}" }
                // With the lock off the notice above already says it; show it once.
                if enabled || own.participation != Participation::StationOff {
                    dt { style: "font-weight:700;", "Your device reports" }
                    dd { style: "margin:0;", "data-proximity-own": "", "{state}" }
                }
                dt { style: "font-weight:700;", "Background" }
                dd { style: "margin:0;", "{platform_note(platform())}" }
            }
            if own.permission == Permission::Denied {
                p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;",
                    "Location permission is denied for this app, so this device does not take part (the same as opting out). Allow location in the system settings to take part."
                }
            }
            if native::NATIVE_MOBILE && !prefs.opted_out {
                div { style: "display:flex;gap:8px;flex-wrap:wrap;",
                    if matches!(own.permission, Permission::NotDetermined | Permission::Foreground) {
                        button { r#type: "button", class: "gs-btn", onclick: move |_| native::request_permission(true),
                            if own.permission == Permission::Foreground { "Allow in the background" } else { "Allow location" }
                        }
                    }
                    button { r#type: "button", class: "gs-btn", onclick: move |_| native::open_settings(), "Open system settings" }
                }
            }
            label { style: "display:grid;gap:2px;font-weight:700;", "Device name shown to the station"
                div { style: "display:flex;gap:8px;flex-wrap:wrap;",
                    input { r#type: "text", maxlength: "48", value: "{draft}", oninput: move |e| draft.set(e.value()) }
                    button { r#type: "button", class: "gs-btn", disabled: !valid_device_name(&draft.read()) || *draft.read() == name,
                        onclick: { let key_name = key_name.clone(); let name = name.clone(); move |_| {
                            let next = draft.peek().trim().to_owned();
                            let (key_name, from) = (key_name.clone(), name.clone());
                            spawn(async move {
                                let Some(asked) = super::setting_confirm::ask("app:account.device_name", from, next.clone()).await else { return; };
                                edit_prefs(&key_name, |p| p.device_name = Some(next));
                                asked.record();
                            });
                        } },
                        "Save name"
                    }
                }
            }
            if let Some(error) = own.last_error.clone() {
                p { role: "alert", class: "gs-notice gs-notice--danger", style: "margin:0;", "Last report failed: {error}" }
            }
        }
    }
}

/// Settings > Ground Station > Safety: the lock's settings for
/// administrators, read-only for everyone else.
#[component]
pub(in crate::telemetry_dashboard) fn ProximityAdminSettings(theme: ThemeConfig) -> Element {
    // A write owner bound to this view's station and sign-in, as the other
    // station settings use; an observer owner cannot carry a write.
    let factory = super::station_settings_request::use_factory();
    let status = PROXIMITY_STATUS.read().clone();
    let admin = crate::auth::is_admin();
    let current = status
        .as_ref()
        .map(|s| s.settings.clone())
        .unwrap_or_default();
    let gateable = status
        .as_ref()
        .map(|s| s.gateable_commands.clone())
        .unwrap_or_default();
    let mut draft = use_signal(|| current.clone());
    let mut seen = use_signal(|| current.clone());
    if *seen.peek() != current {
        // The station changed (another admin, or our save): follow it.
        seen.set(current.clone());
        draft.set(current.clone());
    }
    let mut busy = use_signal(|| false);
    let mut result = use_signal(|| None::<(bool, String)>);
    // Fields whose typed text is not a usable value yet; Discard drops their drafts.
    let field_errors =
        use_signal(crate::telemetry_dashboard::settings::numeric_draft::NumberFormErrors::new);
    let mut discards = use_signal(|| 0_u64);
    let next = draft();
    let update = SettingsUpdate::between(&current, &next);
    let valid = validate_settings(&next);
    let form_problem =
        crate::telemetry_dashboard::settings::numeric_draft::form_problem(&field_errors.read());
    rsx! {
        section { "data-proximity-admin": "", style: "display:grid;gap:10px;min-width:0;",
            super::info_modal::InfoHeading { title: "Proximity lock settings".to_string(),
                info: "Optional. When on, devices that take part tell the station only whether they are within the radius of the pad (set in Station locations); while one is, the station refuses the gated commands. The station decides which commands are gated and which always run. Users may opt out on their own devices.".to_string() }
            fieldset { disabled: !admin || busy(), style: "display:grid;gap:8px;border:1px solid {theme.border};border-radius:10px;padding:10px;",
                legend { if admin { "Settings" } else { "Settings (administrator only)" } }
                label { style: "display:flex;gap:8px;align-items:center;font-weight:700;",
                    input { r#type: "checkbox", "data-proximity-enabled": "", checked: next.enabled, onchange: move |e| draft.with_mut(|d| d.enabled = e.checked()) }
                    "Proximity lock on"
                }
                div { style: "display:flex;flex-wrap:wrap;gap:12px;",
                    label { style: "display:grid;gap:2px;", "Radius (25–2000 m)"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "25", max: "2000", integer: true, data_field: "proximity-radius", aria_label: "Radius (25–2000 m)", value: "{next.radius_m}", input_style: "width:9ch;", form: field_errors, reset: discards(),
                            oncommit: move |v: Option<f64>| if let Some(v) = v { draft.with_mut(|d| d.radius_m = v as u32) } }
                    }
                    label { style: "display:grid;gap:2px;", "Exit margin (5–500 m)"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "5", max: "500", integer: true, aria_label: "Exit margin (5–500 m)", value: "{next.exit_margin_m}", input_style: "width:8ch;", form: field_errors, reset: discards(),
                            oncommit: move |v: Option<f64>| if let Some(v) = v { draft.with_mut(|d| d.exit_margin_m = v as u32) } }
                    }
                    label { style: "display:grid;gap:2px;", "Heartbeat timeout (30–600 s)"
                        crate::telemetry_dashboard::settings::form_controls::NumberWithUnit { min: "30", max: "600", integer: true, aria_label: "Heartbeat timeout (30–600 s)", value: "{next.heartbeat_timeout_s}", input_style: "width:8ch;", form: field_errors, reset: discards(),
                            oncommit: move |v: Option<f64>| if let Some(v) = v { draft.with_mut(|d| d.heartbeat_timeout_s = v as u32) } }
                    }
                }
                div { role: "group", "aria-label": "Blocked actions", style: "display:flex;flex-wrap:wrap;gap:12px;",
                    span { style: "font-weight:700;", "Block:" }
                    label { input { r#type: "checkbox", checked: next.blocks.arming, onchange: move |e| draft.with_mut(|d| d.blocks.arming = e.checked()) } " Arming" }
                    label { input { r#type: "checkbox", checked: next.blocks.fill, onchange: move |e| draft.with_mut(|d| d.blocks.fill = e.checked()) } " Fill sequences" }
                    label { input { r#type: "checkbox", checked: next.blocks.launch, onchange: move |e| draft.with_mut(|d| d.blocks.launch = e.checked()) } " Launch and ignition" }
                }
                if !gateable.is_empty() {
                    div { role: "group", "aria-label": "Exempt commands", "data-proximity-exempt": "", style: "display:flex;flex-wrap:wrap;gap:12px;",
                        span { style: "font-weight:700;", "Always allow (exempt):" }
                        for name in gateable.clone() {
                            label { key: "{name}",
                                input { r#type: "checkbox", "data-exempt": "{name}", checked: next.exempt_commands.contains(&name),
                                    onchange: {
                                        let name = name.clone();
                                        move |e: Event<FormData>| {
                                            let on = e.checked();
                                            let name = name.clone();
                                            draft.with_mut(|d| set_exempt(&mut d.exempt_commands, &name, on));
                                        }
                                    }
                                }
                                " {name}"
                            }
                        }
                        small { style: "flex-basis:100%;opacity:0.8;", "The station's safing commands always run and are not listed." }
                    }
                }
                label { style: "display:flex;gap:8px;align-items:center;",
                    input { r#type: "checkbox", "data-proximity-auto-pause": "", checked: next.auto_pause_fill, onchange: move |e| draft.with_mut(|d| d.auto_pause_fill = e.checked()) }
                    "Pause a running fill or supercharge automatically when a device reports it is in range (never resumes by itself)"
                }
                div { role: "radiogroup", "aria-label": "Devices that stop reporting", style: "display:grid;gap:4px;",
                    span { style: "font-weight:700;", "A participating device that stops reporting:" }
                    label { input { r#type: "radio", name: "gs26-proximity-stale", checked: next.stale_policy == StalePolicy::Warn,
                        onchange: move |_| draft.with_mut(|d| d.stale_policy = StalePolicy::Warn) }
                        " Warns (recommended): listed prominently, does not block. A phone that dies or loses signal does not stop the operation." }
                    label { input { r#type: "radio", name: "gs26-proximity-stale", checked: next.stale_policy == StalePolicy::Block,
                        onchange: move |_| draft.with_mut(|d| d.stale_policy = StalePolicy::Block) }
                        " Blocks (safest): treated as in range until it reports again or an administrator removes it." }
                }
                if let Some(problem) = form_problem.clone().or_else(|| valid.as_ref().err().cloned()) {
                    p { role: "status", class: "gs-notice gs-notice--warn", style: "margin:0;", "{problem}" }
                }
                if admin {
                    div { style: "display:flex;gap:8px;",
                        button { r#type: "button", class: "gs-btn gs-btn--primary", disabled: update.is_empty() || valid.is_err() || form_problem.is_some() || busy(),
                            onclick: { let current = current.clone(); let next = next.clone(); move |_| {
                                result.set(None);
                                // Asks in the settings confirmation (Cancel first, no keyboard confirm).
                                let from = summary_line(&current);
                                let to = settings_confirm_lines(&current, &next).join(" ");
                                let body = SettingsUpdate::between(&seen.peek(), &draft.peek());
                                let owner = factory.capture();
                                busy.set(true);
                                spawn(async move {
                                    let Some(asked) = super::setting_confirm::ask("proximity_settings", from, to).await else {
                                        busy.set(false);
                                        return;
                                    };
                                    let reply = super::station_settings_request::put_captured::<_, Status>(SETTINGS_PATH, &body, owner).await;
                                    busy.set(false);
                                    match reply {
                                        Ok(status) => { asked.record(); model::apply_status(status); result.set(Some((true, "Proximity lock settings saved.".into()))); }
                                        Err(e) => result.set(Some((false, format!("Not saved: {}", super::igt::refusal(&e))))),
                                    }
                                });
                            } }, "Save…" }
                        button { r#type: "button", class: "gs-btn", disabled: (update.is_empty() && form_problem.is_none()) || busy(),
                            onclick: { let current = current.clone(); move |_| { draft.set(current.clone()); discards += 1; } }, "Discard" }
                    }
                }
            }
            if let Some((ok, text)) = result() {
                p { role: if ok { "status" } else { "alert" }, class: if ok { "gs-notice" } else { "gs-notice gs-notice--danger" }, style: "margin:0;", "{text}" }
            }
        }
    }
}

/// The saved settings in one line, as the confirmation's old value.
fn summary_line(current: &Settings) -> String {
    format!(
        "Lock {}, radius {} m",
        if current.enabled { "on" } else { "off" },
        current.radius_m
    )
}

pub(crate) fn settings_confirm_lines(current: &Settings, next: &Settings) -> Vec<String> {
    let mut lines = Vec::new();
    if current.enabled != next.enabled {
        lines.push(if next.enabled {
            format!("Turn the lock ON: while a device is within {} m of the pad, the station refuses the gated commands. Every signed-in device takes part unless its user opts out.", next.radius_m)
        } else {
            "Turn the lock OFF: nothing is refused for proximity, device states are forgotten and any override ends.".into()
        });
    }
    if current.radius_m != next.radius_m {
        lines.push(format!(
            "Radius {} m -> {} m.",
            current.radius_m, next.radius_m
        ));
    }
    if current.exit_margin_m != next.exit_margin_m {
        lines.push(format!(
            "Exit margin {} m -> {} m.",
            current.exit_margin_m, next.exit_margin_m
        ));
    }
    if current.blocks != next.blocks {
        let on = |b: bool| if b { "blocked" } else { "allowed" };
        lines.push(format!(
            "Arming {}, fill sequences {}, launch/ignition {}. Manual valve commands always run.",
            on(next.blocks.arming),
            on(next.blocks.fill),
            on(next.blocks.launch)
        ));
    }
    if current.stale_policy != next.stale_policy {
        lines.push(match next.stale_policy {
            StalePolicy::Warn => "Devices that stop reporting only warn.".into(),
            StalePolicy::Block => {
                "Devices that stop reporting BLOCK until they report again or are removed.".into()
            }
        });
    }
    if current.heartbeat_timeout_s != next.heartbeat_timeout_s {
        lines.push(format!(
            "Heartbeat timeout {} s -> {} s.",
            current.heartbeat_timeout_s, next.heartbeat_timeout_s
        ));
    }
    if current.exempt_commands != next.exempt_commands {
        lines.push(if next.exempt_commands.is_empty() {
            "No exemptions: every gateable command is refused while the lock is active.".into()
        } else {
            format!("Always allowed: {}.", next.exempt_commands.join(", "))
        });
    }
    if current.auto_pause_fill != next.auto_pause_fill {
        lines.push(if next.auto_pause_fill {
            "A device in range pauses a running fill or supercharge automatically.".into()
        } else {
            "A device in range no longer pauses a running fill automatically (it is only warned about).".into()
        });
    }
    lines.push("The change is logged with your name.".into());
    lines
}

fn state_label(state: DeviceState) -> &'static str {
    match state {
        DeviceState::InRange => "in range",
        DeviceState::OutOfRange => "out of range",
        DeviceState::Unknown => "unknown",
        DeviceState::OptedOut => "not participating",
    }
}

#[component]
fn DeviceTable(devices: Vec<DeviceView>, admin: bool) -> Element {
    let mut message = use_signal(|| None::<String>);
    rsx! {
        table { "data-proximity-devices": "", style: "border-collapse:collapse;width:100%;font-size:14px;",
            thead { tr { th { style: "text-align:left;", "Device" } th { style: "text-align:left;", "Account" } th { style: "text-align:left;", "State" } th {} } }
            tbody {
                for device in devices {
                    tr { key: "{device.id}", "data-state": state_label(device.state),
                        td { "{device.name}" }
                        td { "{device.user}" }
                        td {
                            "{state_label(device.state)}"
                            if device.state == DeviceState::OptedOut && device.opt_out == Some(OptOut::PermissionDenied) { " (location denied)" }
                            if device.participating_in_background() { " · background" }
                            if let Some(reason) = device.unknown_reason.as_ref().filter(|_| device.state == DeviceState::Unknown) {
                                span { "data-proximity-unknown-reason": "", style: "display:block;font-size:12px;opacity:.85;", "{reason}" }
                            }
                        }
                        td {
                            if admin && device.state == DeviceState::Unknown {
                                button { r#type: "button", class: "gs-btn", onclick: {
                                    let id = device.id.clone();
                                    move |_| {
                                        let id = id.clone();
                                        spawn(async move {
                                            match super::http_post_json::<_, Status>(DISMISS_PATH, &serde_json::json!({"id": id})).await {
                                                Ok(status) => model::apply_status(status),
                                                Err(e) => message.set(Some(super::igt::refusal(&e))),
                                            }
                                        });
                                    }
                                }, "Remove" }
                            }
                        }
                    }
                }
            }
        }
        if let Some(text) = message() { p { role: "alert", style: "margin:0;", "{text}" } }
    }
}

/// Adds or removes one exemption, keeping the station's order otherwise.
pub(crate) fn set_exempt(list: &mut Vec<String>, name: &str, on: bool) {
    if on {
        if !list.iter().any(|n| n == name) {
            list.push(name.to_owned());
        }
    } else {
        list.retain(|n| n != name);
    }
}

impl DeviceView {
    fn participating_in_background(&self) -> bool {
        self.background && self.state != DeviceState::OptedOut
    }
}

#[cfg(test)]
mod tests;
