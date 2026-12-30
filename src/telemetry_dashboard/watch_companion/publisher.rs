//! Publishes snapshots to the watch and handles the watch's three message
//! types (none of which reaches a station command; the watch sends its page
//! actions to the GS itself with its watch token). Mounted inside the live dashboard (follows the connected station)
//! and inside the offline preview (demo mode). The app-wide status publisher
//! covers everything before that: the Connect screen, the session check,
//! sign-in and connection failures.
use super::protocol::{Account, Clock, Mode, Station, WatchMessage};
use super::settings::{Editor, WatchSettings};
use super::snapshot::{self, AntennaStatus, Inputs, LosPrediction, PredictedFix};
use super::{PUBLISH_REQUESTED, SYNC_REQUESTED, WATCH_SYNC, bridge, registry, sleep_ms};
use crate::telemetry_dashboard::types::BoardStatusEntry;
use crate::telemetry_dashboard::{
    LaunchClockKind, LaunchClockMsg, NetworkTimeSync, compensated_network_time_ms,
    current_wallclock_ms, latest_telemetry_row, launch_clock_tminus_remaining_ms,
    launch_clock_tplus_elapsed_ms, monotonic_now_ms, telemetry_row_received_ms,
};
use dioxus::prelude::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Foreground pings from the watch keep the fast rate for this long.
const ACTIVE_HOLD_MS: f64 = 30_000.0;
const ACCOUNT_REFRESH_MS: f64 = 60_000.0;
const LOOP_MS: u64 = 500;
/// How often the dashboard publisher checks the direct-link token.
const DIRECT_TICK_MS: f64 = 2_000.0;
/// How often the dashboard publisher checks the watch map tile set.
const MAP_TICK_MS: f64 = 15_000.0;

/// Last antenna status and the monotonic time it arrived, kept so a
/// `no_station` snapshot can still carry the last known targets.
static LAST_ANTENNA: Mutex<Option<(AntennaStatus, f64)>> = Mutex::new(None);

/// Last `GET /api/los_prediction` and the monotonic time it arrived. Polled
/// next to the antenna status so the phone can relay the station's
/// predicted rocket position (`rocket_predicted`) like `/api/watch/status`.
static LAST_LOS: Mutex<Option<(LosPrediction, f64)>> = Mutex::new(None);
/// The phone's latest GPS fix `(lat, lon, monotonic ms)` for the watch map.
static LAST_PHONE_FIX: Mutex<Option<(f64, f64, f64)>> = Mutex::new(None);
/// A phone fix older than this is not sent (the watch drops it at 2 min).
const PHONE_FIX_MAX_AGE_MS: f64 = 120_000.0;

/// Notes the phone's GPS position (None: no fix, or a manual position)
/// for the watch's compass map while the watch has no fix of its own.
pub(crate) fn note_phone_location(fix: Option<(f64, f64)>) {
    let valid = crate::geo_position::valid_position(fix);
    if let Ok(mut slot) = LAST_PHONE_FIX.lock() {
        *slot = valid.map(|(lat, lon)| (lat, lon, monotonic_now_ms()));
    }
}

fn phone_fix(now: f64) -> Option<super::protocol::PhoneFix> {
    let (lat, lon, at) = (*LAST_PHONE_FIX.lock().ok()?)?;
    phone_fix_at(lat, lon, now - at)
}

fn phone_fix_at(lat: f64, lon: f64, age_ms: f64) -> Option<super::protocol::PhoneFix> {
    (age_ms <= PHONE_FIX_MAX_AGE_MS).then(|| super::protocol::PhoneFix {
        lat,
        lon,
        age_ms: age_ms.max(0.0) as i64,
    })
}
/// A prediction older than this is dropped rather than shown frozen.
const PREDICTION_MAX_AGE_MS: f64 = 30_000.0;
/// After this many 404s in a row (a station without the route) the
/// prediction poll slows to `LOS_MISSING_INTERVAL_MS`.
const LOS_MISSING_AFTER: u32 = 3;
const LOS_MISSING_INTERVAL_MS: f64 = 30_000.0;

/// The station's current predicted rocket position, if the last
/// prediction poll is recent and says `predicting`.
fn last_prediction(now: f64) -> Option<PredictedFix> {
    let (status, at) = LAST_LOS.lock().ok()?.clone()?;
    prediction_at(&status, now - at)
}

fn prediction_at(status: &LosPrediction, age_ms: f64) -> Option<PredictedFix> {
    let age_ms = age_ms.max(0.0);
    if age_ms > PREDICTION_MAX_AGE_MS {
        return None;
    }
    status.predicted_fix(age_ms as i64)
}

/// `http_get_json` reports the HTTP status in its error text.
fn is_not_found(err: &str) -> bool {
    err.contains("(404)")
}

/// Prediction poll interval: the antenna interval, slowed down while the
/// station keeps answering 404 (older station).
fn los_interval(antenna_interval: f64, missing: u32) -> f64 {
    if missing >= LOS_MISSING_AFTER {
        antenna_interval.max(LOS_MISSING_INTERVAL_MS)
    } else {
        antenna_interval
    }
}

/// Snapshot sequence shared by every publisher, so the watch never sees it
/// go backwards when the phone moves between the Connect screen and a
/// dashboard (it drops an older seq that arrives right after a newer one).
static SEQ: AtomicU64 = AtomicU64::new(0);

fn next_seq() -> u64 {
    SEQ.fetch_add(1, Ordering::AcqRel) + 1
}

/// Mounted dashboard/demo publishers; while one runs, the status publisher
/// stays quiet.
static SCREEN_PUBLISHERS: AtomicUsize = AtomicUsize::new(0);

/// Counts a dashboard/demo publisher for its lifetime.
struct ScreenPublisher;

impl ScreenPublisher {
    fn mount() -> Self {
        SCREEN_PUBLISHERS.fetch_add(1, Ordering::AcqRel);
        ScreenPublisher
    }
}

impl Drop for ScreenPublisher {
    fn drop(&mut self) {
        SCREEN_PUBLISHERS.fetch_sub(1, Ordering::AcqRel);
        PUBLISH_REQUESTED.store(true, Ordering::Release);
    }
}

fn account_state() -> Account {
    Account {
        signed_in: super::account_key().is_some(),
        sync: WATCH_SYNC.peek().wire(),
    }
}

/// iOS: `WCSession.isReachable` on the phone means the watch app runs
/// (on screen, or kept up for a voice call or search track), so the phone
/// stays live while it is reachable, without waiting for the watch's
/// heartbeat (`Rate::active`). Android: a reachable node is only a watch in
/// range, so the heartbeat's hold decides.
const LIVE_WHILE_REACHABLE: bool = cfg!(target_os = "ios");

#[derive(Default)]
struct Rate {
    active_until: f64,
    last_sent: f64,
    force: bool,
    /// The watch app was reachable at the last loop.
    was_reachable: bool,
    /// The watch said it is in the background (`activity` with
    /// `foreground: false`) since it last became reachable or said hello.
    watch_background: bool,
    /// [`LIVE_WHILE_REACHABLE`] (a field so the tests can set it).
    live_while_reachable: bool,
}

impl Rate {
    /// The watch app just became reachable (it is open): publish live at
    /// once, as for a `hello`. The watch sends `hello` and `activity` only
    /// after it has heard this phone live, because a message from the watch
    /// would otherwise launch a closed phone app (docs/watch-companion.md,
    /// "When the watch wakes the phone app"), so the phone opens
    /// the live exchange itself.
    fn note_link(&mut self, now: f64, reachable: bool) {
        if reachable && !self.was_reachable {
            self.active_until = now + ACTIVE_HOLD_MS;
            self.watch_background = false;
            self.force = true;
        }
        self.was_reachable = reachable;
    }

    /// Handles queued watch messages; only settings edits change state, and
    /// only for a user eligible for watch settings (others are echoed the
    /// defaults without anything being stored).
    fn handle_incoming(&mut self, now: f64, eligible: bool) {
        for raw in bridge::take_incoming(16) {
            match WatchMessage::parse(&raw) {
                Some(WatchMessage::Hello { app, direct }) => {
                    super::watch_app::note(app);
                    if direct == Some(false) {
                        // A reinstalled or reset watch app lost its token.
                        super::provision_needed();
                    }
                    self.active_until = now + ACTIVE_HOLD_MS;
                    self.watch_background = false;
                    self.force = true;
                }
                Some(WatchMessage::Activity {
                    foreground, app, ..
                }) => {
                    super::watch_app::note(app);
                    self.active_until = if foreground {
                        now + ACTIVE_HOLD_MS
                    } else {
                        0.0
                    };
                    self.watch_background = !foreground;
                    self.force = true;
                }
                Some(WatchMessage::Settings { settings }) => {
                    if eligible
                        && let Some(mut edit) =
                            WatchSettings::from_watch_value(settings, &super::current_settings())
                    {
                        edit.updated_by = Editor::Watch;
                        super::apply_edit(edit, Editor::Watch);
                    }
                    // Echo the authoritative copy either way.
                    self.force = true;
                }
                // Tiles go to every paired watch with the map on (also
                // without a signed-in user), so their reports count too.
                Some(WatchMessage::Tiles { set, have }) => super::map_sync::on_report(set, have),
                Some(WatchMessage::SearchShare { sharing }) => {
                    super::search_relay::on_share(sharing);
                    self.force = true;
                }
                Some(WatchMessage::SearchTrack { session_id, points }) => {
                    super::search_relay::on_track(session_id, points);
                    self.force = true;
                }
                // The station refused the watch's direct link: resend or reissue.
                Some(WatchMessage::DirectRejected { reason, seq }) => {
                    super::direct_rejected(&reason, seq);
                }
                None => {}
            }
        }
    }

    /// Publish live (`sendMessage` / urgent) at the foreground rate. Within
    /// [`ACTIVE_HOLD_MS`] of a `hello` or foreground `activity`, and on iOS
    /// also whenever the watch app is reachable and has not said it is in
    /// the background. The watch sends its 15 s heartbeat live only after
    /// hearing this phone live within 10 s (so it never launches a closed
    /// phone app); one phone stall longer than that at a heartbeat used to
    /// end the live exchange for good: the hold ran out, the phone went
    /// quiet, the watch never heard it again and dropped every heartbeat,
    /// and with the application context not delivered (iOS refuses it while
    /// it reports the watch app as not installed, which a development
    /// install often does) the watch showed "Open GS on the phone · no
    /// update for …" next to a phone showing live data.
    fn active(&self, now: f64, link: bridge::LinkState) -> bool {
        link.reachable
            && (now < self.active_until || (self.live_while_reachable && !self.watch_background))
    }

    fn new(force: bool) -> Self {
        Rate {
            force,
            live_while_reachable: LIVE_WHILE_REACHABLE,
            ..Rate::default()
        }
    }

    fn due(&mut self, now: f64, active: bool, settings: &WatchSettings) -> bool {
        let interval = if active {
            settings.power.active_interval_ms()
        } else {
            settings.power.idle_interval_ms()
        } as f64;
        let requested = PUBLISH_REQUESTED.swap(false, Ordering::AcqRel);
        if self.force || requested || now - self.last_sent >= interval {
            self.force = false;
            self.last_sent = now;
            true
        } else {
            false
        }
    }
}

fn publish(snapshot: &super::protocol::Snapshot, urgent: bool) {
    let encode = |snapshot: &super::protocol::Snapshot| {
        let mut value = serde_json::to_value(snapshot).unwrap_or_default();
        super::search_relay::annotate(&mut value);
        serde_json::to_string(&value)
            .ok()
            .filter(|json| json.len() <= super::protocol::MAX_MESSAGE_BYTES)
    };
    // Very many watch actions: send a slimmed copy rather than nothing.
    match encode(snapshot)
        .or_else(|| encode(&snapshot.clone().slimmed()))
        .or_else(|| encode(&snapshot.clone().slimmed_further()))
    {
        Some(json) => bridge::publish(&json, urgent),
        // Never silently: a dropped snapshot leaves the watch saying "no update".
        None => note_oversized(snapshot),
    }
}

/// Logs (once per size class) a snapshot too large for one message even
/// slimmed; the watch then gets nothing from this publish.
fn note_oversized(snapshot: &super::protocol::Snapshot) {
    static LOGGED_KB: AtomicU64 = AtomicU64::new(0);
    let kb = serde_json::to_vec(snapshot).map_or(0, |v| v.len() as u64 / 1024);
    if LOGGED_KB.swap(kb, Ordering::AcqRel) != kb {
        crate::debug_log::append(&format!(
            "[watch] snapshot of {kb} KB ({} actions) exceeds {} KB even slimmed: not sent",
            snapshot.actions.len(),
            super::protocol::MAX_MESSAGE_BYTES / 1024
        ));
    }
}

fn telemetry_sample(dt: &str, sender: Option<&str>, index: usize) -> Option<snapshot::Sample> {
    let row = latest_telemetry_row(dt, sender)?;
    let value = row.values.get(index).copied().flatten()?;
    Some((value as f64, telemetry_row_received_ms(&row)))
}

fn rocket_from_telemetry() -> Option<(f64, f64, Option<f64>, i64)> {
    let at = super::super::vehicle_bindings::gps_indices();
    super::super::vehicle_bindings::gps_types()
        .iter()
        .filter_map(|dt| latest_telemetry_row(dt, None))
        .filter_map(|row| {
            let lat = row.values.get(at.lat).copied().flatten()? as f64;
            let lon = row.values.get(at.lon).copied().flatten()? as f64;
            let alt = row.values.get(at.alt).copied().flatten().map(f64::from);
            Some((lat, lon, alt, telemetry_row_received_ms(&row)))
        })
        .max_by_key(|(.., received)| *received)
}

/// The station's attitude heading, else GPS_NAV's ground course (values 3, 4: north, east).
fn rocket_heading(now_ms: i64) -> Option<(f64, &'static str)> {
    let velocity = latest_telemetry_row("GPS_NAV", None).and_then(|row| {
        let v = |i: usize| row.values.get(i).copied().flatten().map(f64::from);
        Some((v(3)?, v(4)?, telemetry_row_received_ms(&row)))
    });
    snapshot::rocket_heading(
        crate::telemetry_dashboard::latest_rocket_attitude().map(|a| a.heading_deg),
        velocity,
        now_ms,
    )
}

fn newest_telemetry_ms() -> Option<i64> {
    registry::ITEMS
        .iter()
        .filter_map(registry::telemetry_channels)
        .flatten()
        .filter_map(|(dt, sender, _)| {
            latest_telemetry_row(&dt, sender.as_deref()).map(|row| telemetry_row_received_ms(&row))
        })
        .max()
}

fn clock_from(msg: Option<&LaunchClockMsg>, network_now: Option<i64>) -> Option<Clock> {
    let msg = msg?;
    let now = network_now.unwrap_or_else(current_wallclock_ms);
    Some(match msg.kind {
        // Idle: the countdown length the station sends with its idle clock
        // (the header's `T- 00:10`); 0 when it sends none (dashes).
        LaunchClockKind::Idle => Clock {
            kind: "idle",
            ms: msg.duration_ms.filter(|ms| *ms > 0).unwrap_or(0),
        },
        LaunchClockKind::TMinus => Clock {
            kind: "tminus",
            ms: launch_clock_tminus_remaining_ms(msg, now)?,
        },
        LaunchClockKind::TPlus => Clock {
            kind: "tplus",
            ms: launch_clock_tplus_elapsed_ms(msg, Some(now), None)?,
        },
    })
}

fn station(ws_connected: bool) -> Station {
    let status = crate::auth::current_status();
    let telemetry_age_ms =
        newest_telemetry_ms().map(|t| current_wallclock_ms().saturating_sub(t).max(0));
    let base = crate::telemetry_dashboard::UrlConfig::base_http();
    let trust = super::station_trust::station_trust(&base);
    Station {
        name: crate::auth::station_name(),
        role: status.station_role.unwrap_or_else(|| "primary".into()),
        link: station_link(
            ws_connected,
            crate::telemetry_dashboard::DASHBOARD_HAS_CONNECTED.load(Ordering::Relaxed),
        ),
        address: super::phone_status::station_address(&base),
        base: super::phone_status::station_base(&base),
        tls_sha256: trust.tls_sha256,
        skip_tls: trust.skip_tls,
        telemetry_age_ms,
    }
}

/// Dashboard link: the first connection is `connecting`, later outages
/// `reconnecting`.
fn station_link(ws_connected: bool, has_connected: bool) -> &'static str {
    match (ws_connected, has_connected) {
        (true, _) => "connected",
        (false, true) => "reconnecting",
        (false, false) => "connecting",
    }
}

/// Snapshot for the watch while no dashboard is mounted: the phone's
/// connection phase (Connect screen, connecting, sign-in, unreachable) plus
/// the last known targets.
fn no_station_snapshot(
    phase: &super::PhonePhase,
    settings: &WatchSettings,
    account: Account,
    catalog: &super::actions::ActionCatalog,
) -> super::protocol::Snapshot {
    let none = |_: &str, _: Option<&str>, _: usize| None;
    let antenna = LAST_ANTENNA.lock().ok().and_then(|g| g.clone());

    let now = monotonic_now_ms();
    let input = Inputs {
        mode: Mode::NoStation,
        seq: next_seq(),
        now_ms: current_wallclock_ms(),
        station: super::phone_status::station_for_phase(phase),
        account,
        flight_state: "",
        clock: None,
        boards: None,
        telemetry: &none,
        antenna: antenna.as_ref().map(|(s, at)| (s, (now - at) as i64)),
        rocket_from_telemetry: None,
        rocket_heading: None,
        rocket_predicted: last_prediction(now),
        settings,
        catalog,
        policy: None,
        sequence: Default::default(),
        phone_fix: phone_fix(now),
        motor: None,
    };
    snapshot::build(&input)
}

/// Snapshot sent when a dashboard publisher unmounts: the phone left the
/// station (sign-out, switching stations, connection page).
fn publish_no_station() {
    let eligible = super::watch_settings_available();
    let settings = super::effective_settings(eligible);
    // Keep the page actions: the watch may still reach the station itself.
    let catalog = if eligible {
        super::catalog_actions()
    } else {
        super::actions::ActionCatalog::default()
    };
    publish(
        &no_station_snapshot(
            &super::phone_status::phone_phase(),
            &settings,
            account_state(),
            &catalog,
        ),
        false,
    );
}

/// App-wide hook (mounted once at the root on the phone apps): starts the
/// watch session at launch, logs every watch link change, and while no
/// dashboard or demo publisher is mounted keeps the watch told what the
/// phone is doing (choosing a station, connecting to <address>, sign-in
/// needed, unreachable), answering the watch's hello/activity at once.
pub(crate) fn use_status_publisher() {
    // Voice chat relay for a watch that cannot reach the station itself.
    #[cfg(not(target_arch = "wasm32"))]
    use_future(move || async move {
        if super::COMPANION_PLATFORM {
            super::voice_relay::run().await;
        }
    });
    use_future(move || async move {
        if !super::COMPANION_PLATFORM {
            return;
        }
        bridge::start();
        let mut rate = Rate::new(true);
        let mut last_bits = None;
        let mut last_phase = None;
        loop {
            let now = monotonic_now_ms();
            let link = bridge::link_state();
            if link.retrying {
                // Keep the session up while the install state is unconfirmed.
                bridge::start();
            }
            let signed_in = super::account_key().is_some();
            let eligible = super::settings_eligible(super::COMPANION_PLATFORM, link);
            if last_bits != Some((link.bits, signed_in)) {
                last_bits = Some((link.bits, signed_in));
                let line = format!(
                    "[watch] link {} · {}",
                    link.summary(),
                    super::watch_link_diagnostics()
                );
                crate::debug_log::append(&line);
            }
            if SCREEN_PUBLISHERS.load(Ordering::Acquire) == 0 {
                super::direct_check_account();
                let phase = super::phone_status::phone_phase();
                if last_phase.as_ref() != Some(&phase) {
                    last_phase = Some(phase.clone());
                    rate.force = true;
                }
                rate.note_link(now, link.reachable);
                rate.handle_incoming(now, eligible);
                if link.supported && link.paired {
                    let settings = super::effective_settings(eligible);
                    let active = rate.active(now, link);
                    if rate.due(now, active, &settings) {
                        let catalog = if eligible {
                            super::catalog_actions()
                        } else {
                            super::actions::ActionCatalog::default()
                        };
                        publish(
                            &no_station_snapshot(&phase, &settings, account_state(), &catalog),
                            active,
                        );
                    }
                }
            } else {
                // A dashboard publisher owns the watch; resend on return.
                last_phase = None;
            }
            sleep_ms(LOOP_MS).await;
        }
    });
}

/// Hook for the live dashboard: runs for the dashboard's lifetime, so it
/// follows whichever station the phone is connected to and survives
/// full-screen tools (antenna aiming, admin) that replace the main view.
pub(in crate::telemetry_dashboard) fn use_live_publisher(
    flight_state: Signal<String>,
    launch_clock: Signal<Option<LaunchClockMsg>>,
    board_status: Signal<Vec<BoardStatusEntry>>,
    network_time: Signal<Option<NetworkTimeSync>>,
    sequence_status: Option<
        Signal<crate::telemetry_dashboard::sequence_progress_host::StatusObservation>,
    >,
) {
    use_drop(publish_no_station);
    let _mounted = use_hook(|| std::rc::Rc::new(ScreenPublisher::mount()));
    use_future(move || async move {
        bridge::start();
        SYNC_REQUESTED.store(true, Ordering::Release);
        let mut rate = Rate::new(true);
        let mut last_sync = f64::NEG_INFINITY;
        let mut last_direct = f64::NEG_INFINITY;
        let mut last_map = f64::NEG_INFINITY;
        let mut last_map_bits: Option<i32> = None;
        let mut last_antenna_poll = f64::NEG_INFINITY;
        let mut last_los_poll = f64::NEG_INFINITY;
        let mut los_missing = 0u32;
        let mut catalog_retry = super::CatalogRetry::default();
        // A prediction from the previous station must not carry over.
        if let Ok(mut slot) = LAST_LOS.lock() {
            *slot = None;
        }
        let mut was_eligible = false;
        loop {
            let now = monotonic_now_ms();
            let link = bridge::link_state();
            let eligible = super::COMPANION_PLATFORM
                && super::settings_eligible(super::COMPANION_PLATFORM, link);
            if eligible != was_eligible {
                // Became eligible (signed in, watch app installed): sync now.
                // Lost eligibility: resend so the watch drops the settings.
                was_eligible = eligible;
                SYNC_REQUESTED.store(true, Ordering::Release);
                PUBLISH_REQUESTED.store(true, Ordering::Release);
            }
            if catalog_retry.account_changed(super::account_key()) {
                // Another account or station: its list, at once.
                SYNC_REQUESTED.store(true, Ordering::Release);
                PUBLISH_REQUESTED.store(true, Ordering::Release);
            }
            rate.note_link(now, link.reachable);
            rate.handle_incoming(now, eligible);
            if SYNC_REQUESTED.swap(false, Ordering::AcqRel) || now - last_sync >= ACCOUNT_REFRESH_MS
            {
                last_sync = now;
                super::sync_once().await;
                catalog_retry.ran(now, super::refresh_action_catalog().await);
            } else if catalog_retry.due(now) {
                catalog_retry.ran(now, super::refresh_action_catalog().await);
            }
            if now - last_direct >= DIRECT_TICK_MS {
                last_direct = now;
                super::direct_tick(eligible).await;
            }
            if link.supported && link.paired {
                let settings = super::effective_settings(eligible);
                let active = rate.active(now, link);
                let antenna_interval = match (settings.compass_enabled(), active) {
                    (true, true) => settings.power.active_interval_ms().max(1_000) as f64,
                    (true, false) => settings.power.idle_interval_ms().max(10_000) as f64,
                    (false, _) => 30_000.0,
                };
                if now - last_antenna_poll >= antenna_interval {
                    last_antenna_poll = now;
                    if let Ok(status) = crate::telemetry_dashboard::http_get_json::<AntennaStatus>(
                        "/api/antenna/status",
                    )
                    .await
                        && let Ok(mut slot) = LAST_ANTENNA.lock()
                    {
                        *slot = Some((status, monotonic_now_ms()));
                    }
                }
                // The prediction only matters while the rocket is a compass target.
                let wants_prediction = settings.compass_enabled()
                    && settings.compass.targets.iter().any(|t| t == "rocket");
                if wants_prediction
                    && now - last_los_poll >= los_interval(antenna_interval, los_missing)
                {
                    last_los_poll = now;
                    match crate::telemetry_dashboard::http_get_json::<LosPrediction>(
                        "/api/los_prediction",
                    )
                    .await
                    {
                        Ok(status) => {
                            los_missing = 0;
                            if let Ok(mut slot) = LAST_LOS.lock() {
                                *slot = Some((status, monotonic_now_ms()));
                            }
                        }
                        Err(err) if is_not_found(&err) => {
                            los_missing = los_missing.saturating_add(1);
                            if let Ok(mut slot) = LAST_LOS.lock() {
                                *slot = None;
                            }
                        }
                        // Transient failures keep the last answer until it ages out.
                        Err(_) => {}
                    }
                }
                if rate.due(monotonic_now_ms(), active, &settings) {
                    let seq = next_seq();
                    let antenna = LAST_ANTENNA.lock().ok().and_then(|g| g.clone());
                    let view = crate::telemetry_dashboard::mission_phase::StateView::resolve(
                        crate::telemetry_dashboard::mission_phase::MISSION_PHASE
                            .peek()
                            .as_ref(),
                        &flight_state.peek(),
                        &crate::telemetry_dashboard::mission_phase::FLIGHT_STATE_DETAIL.peek(),
                    );
                    let flight = if view.phase.is_some() || view.detail.is_some() {
                        view.text()
                    } else {
                        String::new()
                    };
                    let clock = clock_from(
                        launch_clock.peek().as_ref(),
                        (*network_time.peek()).map(compensated_network_time_ms),
                    );
                    let boards = {
                        let list = board_status.peek();
                        (!list.is_empty())
                            .then(|| (list.iter().filter(|b| b.seen).count(), list.len()))
                    };
                    let telemetry = telemetry_sample;
                    let catalog = if eligible {
                        super::catalog_actions()
                    } else {
                        super::actions::ActionCatalog::default()
                    };
                    let policy = crate::telemetry_dashboard::ACTION_POLICY_SIGNAL
                        .peek()
                        .clone();
                    let input = Inputs {
                        // A local station (demo, replay file) is marked demo on the watch.
                        mode: if crate::telemetry_dashboard::station_link::is_local() {
                            Mode::Demo
                        } else {
                            Mode::Live
                        },
                        seq,
                        now_ms: current_wallclock_ms(),
                        station: station(*crate::telemetry_dashboard::WS_CONNECTED_SIGNAL.peek()),
                        account: account_state(),
                        flight_state: &flight,
                        clock,
                        boards,
                        telemetry: &telemetry,
                        antenna: antenna
                            .as_ref()
                            .map(|(s, at)| (s, (monotonic_now_ms() - at) as i64)),
                        rocket_from_telemetry: rocket_from_telemetry(),
                        rocket_heading: rocket_heading(current_wallclock_ms()),
                        rocket_predicted: last_prediction(monotonic_now_ms()),
                        settings: &settings,
                        catalog: &catalog,
                        policy: Some(&policy),
                        sequence: sequence_status.map_or_else(Default::default, |status| {
                            crate::telemetry_dashboard::actions_tab::observed_indicators(
                                &status.peek(),
                                *crate::telemetry_dashboard::WS_EPOCH.peek(),
                                monotonic_now_ms(),
                            )
                        }),
                        phone_fix: phone_fix(monotonic_now_ms()),
                        motor: crate::telemetry_dashboard::simulator_page::STATUS
                            .peek()
                            .as_ref()
                            .map(|s| s["motor_prediction"]["summary"].clone())
                            .filter(serde_json::Value::is_object),
                    };
                    let snapshot = snapshot::build(&input);
                    super::map_sync::note_targets(&snapshot.targets);
                    publish(&snapshot, active);
                }
                // Also at once when the watch link changes (the app just
                // installed) or the watch reported its tiles, so tiles go
                // out as soon as the watch can take them.
                let link_changed = last_map_bits != Some(link.bits);
                if link_changed
                    || super::map_sync::take_round_request()
                    || now - last_map >= MAP_TICK_MS
                {
                    last_map = now;
                    last_map_bits = Some(link.bits);
                    super::map_sync::tick(link, &settings).await;
                }
            }
            sleep_ms(LOOP_MS).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry_dashboard::watch_companion::PhonePhase;

    /// A failed read of the account's action list is retried after 2 s, 5 s,
    /// 10 s, then every 30 s; an answer ends the retries.
    #[test]
    fn a_failed_action_list_read_is_retried_soon() {
        let mut retry = crate::telemetry_dashboard::watch_companion::CatalogRetry::default();
        assert!(!retry.due(0.0), "nothing to retry before a failure");
        let mut now = 0.0;
        for step in [2_000.0, 5_000.0, 10_000.0, 30_000.0, 30_000.0] {
            retry.ran(now, false);
            assert!(!retry.due(now + step - 1.0));
            assert!(retry.due(now + step));
            now += step;
        }
        retry.ran(now, true);
        assert!(!retry.due(now + 1e9));
        // An account switch drops the old account's retry and asks for a sync.
        assert!(
            !retry.account_changed(Some("a".into())),
            "first account seen"
        );
        retry.ran(now, false);
        assert!(!retry.account_changed(Some("a".into())));
        assert!(retry.due(now + 2_000.0), "same account keeps its retry");
        assert!(retry.account_changed(Some("b".into())));
        assert!(!retry.due(now + 1e9), "no retry carried to the new account");
        assert!(retry.account_changed(None), "signing out is a switch too");
    }

    /// The watch gets the idle clock's countdown length (GroundStation26
    /// sends it with the idle clock), so it shows `T- 00:10` like the header;
    /// an idle clock without one stays 0 (dashes on the watch).
    #[test]
    fn an_idle_clock_carries_the_countdown_length_to_the_watch() {
        let msg = |kind, anchor, duration| LaunchClockMsg {
            kind,
            anchor_timestamp_ms: anchor,
            duration_ms: duration,
        };
        let idle = clock_from(
            Some(&msg(LaunchClockKind::Idle, None, Some(10_000))),
            Some(0),
        )
        .unwrap();
        assert_eq!((idle.kind, idle.ms), ("idle", 10_000));
        assert_eq!(super::super::snapshot::clock_text(&idle), "T- 00:10");
        let bare = clock_from(Some(&msg(LaunchClockKind::Idle, None, None)), Some(0)).unwrap();
        assert_eq!((bare.kind, bare.ms), ("idle", 0));
        assert_eq!(super::super::snapshot::clock_text(&bare), "T- --:--");
        assert_eq!(clock_from(None, Some(0)), None);
        let running = clock_from(
            Some(&msg(LaunchClockKind::TMinus, Some(1_000), Some(10_000))),
            Some(5_000),
        )
        .unwrap();
        assert_eq!(super::super::snapshot::clock_text(&running), "T- 00:06");
    }

    #[test]
    fn the_phone_goes_live_when_the_watch_app_becomes_reachable() {
        let link = |reachable| bridge::LinkState {
            supported: true,
            paired: true,
            installed: true,
            reachable,
            activated: true,
            retrying: false,
            bits: 0,
        };
        let mut rate = Rate::default();
        rate.note_link(0.0, false);
        assert!(!rate.active(0.0, link(false)));
        assert!(!rate.force);
        rate.note_link(1_000.0, true);
        assert!(rate.force, "first live snapshot at once");
        assert!(rate.active(1_000.0, link(true)));
        assert!(rate.active(1_000.0 + ACTIVE_HOLD_MS - 1.0, link(true)));
        // Staying reachable is not a new rising edge.
        rate.force = false;
        rate.note_link(2_000.0, true);
        assert!(!rate.force);
        // Not reachable: never live, whatever the hold says.
        rate.note_link(3_000.0, false);
        assert!(!rate.active(3_000.0, link(false)));
    }

    /// iOS: a reachable watch app keeps the phone live after the hold runs
    /// out (a dropped heartbeat no longer ends the live exchange) until the
    /// watch says it is in the background; Android keeps the hold.
    #[test]
    fn a_reachable_watch_app_keeps_the_phone_live_on_ios() {
        let link = |reachable| bridge::LinkState {
            supported: true,
            paired: true,
            installed: true,
            reachable,
            activated: true,
            retrying: false,
            bits: 0,
        };
        let later = 1_000.0 + ACTIVE_HOLD_MS + 60_000.0;
        let mut ios = Rate {
            live_while_reachable: true,
            ..Rate::default()
        };
        ios.note_link(1_000.0, true);
        assert!(ios.active(later, link(true)), "no heartbeat for 90 s");
        assert!(!ios.active(later, link(false)));
        // The watch went to the background: idle rate until it is back.
        ios.watch_background = true;
        assert!(!ios.active(later, link(true)));
        ios.note_link(later, false);
        ios.note_link(later + 1.0, true);
        assert!(ios.active(later + ACTIVE_HOLD_MS + 5.0, link(true)));
        let mut android = Rate::default();
        android.note_link(1_000.0, true);
        assert!(
            !android.active(later, link(true)),
            "a node in range is not an open app"
        );
        assert_eq!(
            Rate::new(true).live_while_reachable,
            cfg!(target_os = "ios")
        );
    }

    fn signed_out() -> Account {
        Account {
            signed_in: false,
            sync: "local_only",
        }
    }

    #[test]
    fn dashboard_link_distinguishes_first_connection_from_reconnects() {
        assert_eq!(station_link(true, false), "connected");
        assert_eq!(station_link(true, true), "connected");
        assert_eq!(station_link(false, false), "connecting");
        assert_eq!(station_link(false, true), "reconnecting");
    }

    /// The watch must learn what the phone is doing before any station
    /// connection completes, with a sequence that never goes backwards.
    #[test]
    fn connection_state_snapshots_before_the_dashboard() {
        let settings = WatchSettings::default();
        let connecting = no_station_snapshot(
            &PhonePhase::Connecting {
                base: "https://gs.local:3000/".into(),
            },
            &settings,
            signed_out(),
            &super::super::actions::NO_ACTIONS,
        );
        let value = serde_json::to_value(&connecting).unwrap();
        assert_eq!(value["mode"], "no_station");
        assert_eq!(value["station"]["link"], "connecting");
        assert_eq!(value["station"]["address"], "gs.local:3000");
        assert_eq!(value["station"]["base"], "https://gs.local:3000");
        // A station the phone verifies normally: no pin, no skip, and the
        // station block carries no credential of any kind.
        assert_eq!(value["station"]["tls_sha256"], "");
        assert_eq!(value["station"]["skip_tls"], false);
        let mut keys: Vec<&str> = value["station"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "address",
                "base",
                "link",
                "name",
                "role",
                "skip_tls",
                "telemetry_age_ms",
                "tls_sha256"
            ]
        );
        let text = value["station"].to_string().to_ascii_lowercase();
        for secret in ["token", "bearer", "password", "authorization"] {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
        // Pages and settings travel too, so the watch can lay out its pages.
        assert!(!value["pages"].as_array().unwrap().is_empty());
        let sign_in = no_station_snapshot(
            &PhonePhase::SignInRequired {
                base: "https://gs.local:3000".into(),
            },
            &settings,
            signed_out(),
            &super::super::actions::NO_ACTIONS,
        );
        assert_eq!(
            serde_json::to_value(&sign_in).unwrap()["station"]["link"],
            "sign_in"
        );
        assert!(sign_in.seq > connecting.seq);
        let choosing = no_station_snapshot(
            &PhonePhase::ChoosingStation,
            &settings,
            signed_out(),
            &super::super::actions::NO_ACTIONS,
        );
        let value = serde_json::to_value(&choosing).unwrap();
        assert_eq!(value["station"]["link"], "offline");
        assert_eq!(value["station"]["address"], "");
        assert_eq!(value["station"]["base"], "");
        assert!(choosing.seq > sign_in.seq);
    }

    #[test]
    fn prediction_relay_ages_out_and_backs_off_on_missing_route() {
        let status: LosPrediction = serde_json::from_str(
            r#"{"state":"predicting","label":"Predicted: no signal","since_fix_s":12.3,
                "predicted_now":{"lat_deg":31.7591,"lon_deg":-102.039,"alt_msl_m":2190}}"#,
        )
        .unwrap();
        let fix = prediction_at(&status, 1_500.0).unwrap();
        assert_eq!(
            fix.since_fix_ms, 13_800,
            "poll age adds to the time since the fix"
        );
        assert!(prediction_at(&status, PREDICTION_MAX_AGE_MS + 1.0).is_none());
        assert!(is_not_found("Export request failed (404): Not Found"));
        assert!(!is_not_found("HTTP GET /api/los_prediction timed out"));
        assert_eq!(los_interval(1_000.0, LOS_MISSING_AFTER - 1), 1_000.0);
        assert_eq!(
            los_interval(1_000.0, LOS_MISSING_AFTER),
            LOS_MISSING_INTERVAL_MS
        );
        assert_eq!(los_interval(60_000.0, LOS_MISSING_AFTER), 60_000.0);
    }

    #[test]
    fn phone_fix_ages_out() {
        let fix = phone_fix_at(32.99, -106.97, 1_500.4).unwrap();
        assert_eq!((fix.lat, fix.lon, fix.age_ms), (32.99, -106.97, 1_500));
        assert!(phone_fix_at(32.99, -106.97, PHONE_FIX_MAX_AGE_MS).is_some());
        assert!(phone_fix_at(32.99, -106.97, PHONE_FIX_MAX_AGE_MS + 1.0).is_none());
    }

    #[test]
    fn the_watch_never_gets_a_phone_fix_without_a_fix() {
        for fix in [Some((0.0, 0.0)), Some((f64::NAN, 1.0)), None] {
            note_phone_location(fix);
            assert!(phone_fix(monotonic_now_ms()).is_none(), "{fix:?}");
        }
        note_phone_location(Some((42.999_982_9, -78.791_513_3)));
        assert!(phone_fix(monotonic_now_ms()).is_some());
        note_phone_location(None);
    }

    #[test]
    fn screen_publishers_are_counted_for_their_lifetime() {
        let before = SCREEN_PUBLISHERS.load(Ordering::Acquire);
        let mounted = ScreenPublisher::mount();
        assert_eq!(SCREEN_PUBLISHERS.load(Ordering::Acquire), before + 1);
        PUBLISH_REQUESTED.store(false, Ordering::Release);
        drop(mounted);
        assert_eq!(SCREEN_PUBLISHERS.load(Ordering::Acquire), before);
        // The status publisher takes over at once.
        assert!(PUBLISH_REQUESTED.load(Ordering::Acquire));
    }
}
