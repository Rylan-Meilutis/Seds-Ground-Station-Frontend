//! Lock-screen live status (docs/live-activity.md): an iOS Live Activity
//! (lock screen and Dynamic Island) or an Android ongoing notification with
//! the flight state, the T-clock, whether an abort is active and the few
//! readings the station names in its layout (`live_summary`).
//!
//! The app updates it itself while it runs (no push server: the station is
//! on a local network). By default it runs whenever the app is connected to
//! a station (or only during an operation, per the user's choice in
//! Settings), and ends when the phone leaves the station, the operation ends
//! (in that mode) or the station stays unreachable for
//! [`DISCONNECTED_END_MS`]. iOS starts a Live Activity only while the app is
//! in the foreground, so starting on connect has it on the lock screen
//! before the phone is locked; an activity left over from an earlier run is
//! adopted, not ended.
//!
//! [`build`] and [`Throttle`] are pure and unit tested; [`use_live_activity`]
//! gathers the inputs on the dashboard and hands JSON to [`native`].
use super::LaunchClockMsg;
use super::mission_phase::Phase;
use crate::telemetry_dashboard::sleep_ms;
use dioxus::prelude::*;
use serde::Serialize;

mod native;
mod settings;
pub(in crate::telemetry_dashboard) use settings::{LiveActivitySettingsCard, card_available};

/// Phone platforms with a lock-screen live status.
pub(crate) const SUPPORTED_PLATFORM: bool = cfg!(any(target_os = "ios", target_os = "android"));

/// How often the dashboard re-evaluates the status.
const LOOP_MS: u64 = 1_000;
/// Two updates of the state, clock or abort are at least this far apart.
const MIN_INTERVAL_MS: f64 = 1_000.0;
/// Readings alone refresh the status at most this often (iOS budgets
/// Live Activity updates; the T-clock ticks by itself).
const READINGS_INTERVAL_MS: f64 = 15_000.0;
/// Resent at least this often so the stale date moves on.
const HEARTBEAT_MS: f64 = 60_000.0;
/// The system greys the status out when the app sent nothing this long
/// (iOS `staleDate`): the app stopped or lost the station.
const STALE_AFTER_S: u32 = 180;
/// A reading older than this shows as "--".
const READING_MAX_AGE_MS: i64 = 120_000;
/// Unreachable this long: the status ends.
const DISCONNECTED_END_MS: f64 = 300_000.0;
/// A countdown target that moved less than this is the same target.
const CLOCK_TOLERANCE_MS: i64 = 1_500;

/// When the live status runs (Settings, saved on this device).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// While connected to a station during an operation: fill, launch, in
    /// flight or landed, a running T-clock, or an active abort. On iOS an
    /// operation that begins while the app is in the background shows only
    /// once the app is opened.
    Auto,
    /// Whenever the app is connected to a station (the default).
    Connected,
    Off,
}

const MODE_KEY: &str = "gs_live_activity_mode";

impl Mode {
    pub(crate) const ALL: [Mode; 3] = [Mode::Connected, Mode::Auto, Mode::Off];

    fn key(self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::Connected => "connected",
            Mode::Off => "off",
        }
    }

    fn from_key(key: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|mode| mode.key() == key.trim())
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Mode::Auto => "During operations",
            Mode::Connected => "While connected",
            Mode::Off => "Off",
        }
    }
}

/// Before anything is chosen: on connect, so iOS (which starts a Live
/// Activity only while the app is in the foreground) has it running before
/// the phone is locked and an operation begins.
pub(crate) const DEFAULT_MODE: Mode = Mode::Connected;

fn load_mode() -> Mode {
    super::persist::get_string(MODE_KEY)
        .and_then(|raw| Mode::from_key(&raw))
        .unwrap_or(DEFAULT_MODE)
}

pub(crate) static LIVE_ACTIVITY_MODE: GlobalSignal<Mode> = Signal::global(load_mode);

pub(crate) fn set_mode(mode: Mode) {
    super::persist::set_string(MODE_KEY, mode.key());
    *LIVE_ACTIVITY_MODE.write() = mode;
}

/// The T-clock as the native side draws it. A running clock carries its T-0
/// on this device's clock (`target_ms`, Unix ms) so the system ticks it
/// without updates; a held or idle clock carries only its text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LiveClock {
    /// `tminus`, `tplus` or `idle`.
    pub kind: &'static str,
    pub target_ms: Option<i64>,
    pub text: String,
}

impl LiveClock {
    fn idle() -> LiveClock {
        LiveClock {
            kind: "idle",
            target_ms: None,
            text: String::new(),
        }
    }

    fn same_as(&self, other: &LiveClock) -> bool {
        self.kind == other.kind
            && match (self.target_ms, other.target_ms) {
                (Some(a), Some(b)) => (a - b).abs() < CLOCK_TOLERANCE_MS,
                (None, None) => self.text == other.text,
                _ => false,
            }
    }
}

/// The station's launch clock as a [`LiveClock`]. `network_now` is the
/// station-synchronized time the dashboard's own clock uses, `device_now`
/// this device's wall clock: the remaining or elapsed time is measured on
/// the first and the T-0 placed on the second.
pub(crate) fn live_clock(
    msg: Option<&LaunchClockMsg>,
    network_now: i64,
    device_now: i64,
) -> LiveClock {
    use super::LaunchClockKind;
    let Some(msg) = msg else {
        return LiveClock::idle();
    };
    let running = msg.anchor_timestamp_ms.is_some();
    match msg.kind {
        LaunchClockKind::Idle => LiveClock::idle(),
        LaunchClockKind::TMinus => {
            let Some(remaining) = super::launch_clock_tminus_remaining_ms(msg, network_now) else {
                return LiveClock::idle();
            };
            LiveClock {
                kind: "tminus",
                target_ms: running.then(|| device_now.saturating_add(remaining)),
                text: super::tclock::format_tclock(true, remaining.max(0).unsigned_abs(), 0),
            }
        }
        LaunchClockKind::TPlus => {
            let Some(elapsed) = super::launch_clock_tplus_elapsed_ms(msg, Some(network_now), None)
            else {
                return LiveClock::idle();
            };
            LiveClock {
                kind: "tplus",
                target_ms: running.then(|| device_now.saturating_sub(elapsed)),
                text: super::tclock::format_tclock(false, elapsed.max(0).unsigned_abs(), 0),
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Reading {
    pub label: String,
    pub value: String,
    pub unit: String,
}

/// What the native side shows (`assets`: the Swift `Payload`, Kotlin
/// `LiveStatusBridge`). Small: a handful of short strings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LiveStatus {
    pub station: String,
    /// The operator state ("In flight · Descent").
    pub title: String,
    pub clock: LiveClock,
    /// Set while an abort is active: what aborted.
    pub abort: Option<String>,
    /// `connected` or `reconnecting`.
    pub link: &'static str,
    pub readings: Vec<Reading>,
    pub stale_after_s: u32,
}

impl LiveStatus {
    /// Everything but the readings: changes here are sent at once.
    fn same_headline(&self, other: &LiveStatus) -> bool {
        self.station == other.station
            && self.title == other.title
            && self.abort == other.abort
            && self.link == other.link
            && self.clock.same_as(&other.clock)
    }
}

pub(crate) struct Inputs<'a> {
    pub mode: Mode,
    pub station: String,
    pub phase: Option<Phase>,
    /// The operator state text; empty when the station has not said.
    pub state_text: &'a str,
    /// The station reports the flight aborted.
    pub aborted: bool,
    /// Boards with an active (not dismissed) abort, by label.
    pub aborted_boards: &'a [String],
    pub clock: LiveClock,
    pub connected: bool,
    pub readings: Vec<Reading>,
}

/// Whether an operation is under way (the [`Mode::Auto`] rule).
pub(crate) fn operation_active(phase: Option<Phase>, clock: &LiveClock, abort: bool) -> bool {
    abort
        || clock.kind != "idle"
        || matches!(
            phase,
            Some(Phase::Fill | Phase::Launch | Phase::InFlight | Phase::Landed)
        )
}

fn abort_text(aborted: bool, boards: &[String]) -> Option<String> {
    let mut boards = boards.iter().map(|b| b.trim()).filter(|b| !b.is_empty());
    match (boards.next(), aborted) {
        (Some(first), _) => {
            let more = boards.count();
            Some(if more == 0 {
                format!("Abort: {first}")
            } else {
                format!("Abort: {first} +{more}")
            })
        }
        (None, true) => Some("Aborted".to_string()),
        (None, false) => None,
    }
}

/// The status to show, or None when none should run.
pub(crate) fn build(input: &Inputs<'_>) -> Option<LiveStatus> {
    let abort = abort_text(input.aborted, input.aborted_boards);
    let wanted = match input.mode {
        Mode::Off => false,
        Mode::Connected => true,
        Mode::Auto => operation_active(input.phase, &input.clock, abort.is_some()),
    };
    if !wanted {
        return None;
    }
    let title = match input.state_text.trim() {
        "" => "Connected".to_string(),
        text => text.to_string(),
    };
    Some(LiveStatus {
        station: input.station.clone(),
        title,
        clock: input.clock.clone(),
        abort,
        link: if input.connected {
            "connected"
        } else {
            "reconnecting"
        },
        readings: input.readings.clone(),
        stale_after_s: STALE_AFTER_S,
    })
}

/// One reading's text: the value with the station's decimals, or "--" when
/// there is none or it is older than [`READING_MAX_AGE_MS`].
pub(crate) fn reading_value(sample: Option<(f64, i64)>, decimals: u8, now_ms: i64) -> String {
    match sample {
        Some((value, at))
            if value.is_finite() && now_ms.saturating_sub(at) <= READING_MAX_AGE_MS =>
        {
            let text = format!("{value:.prec$}", prec = usize::from(decimals.min(6)));
            // Avoid "-0".
            if text
                .trim_start_matches('-')
                .chars()
                .all(|c| c == '0' || c == '.')
            {
                text.trim_start_matches('-').to_string()
            } else {
                text
            }
        }
        _ => "--".to_string(),
    }
}

/// The layout's `live_summary` readings from the newest telemetry: each the
/// newest finite value among its channels.
fn readings(now_ms: i64) -> Vec<Reading> {
    super::vehicle_bindings::live_summary()
        .into_iter()
        .map(|item| {
            let newest = item
                .channels
                .iter()
                .filter_map(|c| {
                    let row = super::latest_telemetry_row(&c.data_type, c.sender_id.as_deref())?;
                    let value = row.values.get(c.index).copied().flatten().map(f64::from)?;
                    value
                        .is_finite()
                        .then(|| (value, super::telemetry_row_received_ms(&row)))
                })
                .max_by_key(|(_, at)| *at);
            Reading {
                label: item.label,
                value: reading_value(newest, item.decimals, now_ms),
                unit: item.unit,
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    Update(LiveStatus),
    End,
}

/// Decides when to start, update and end, so the native side sees state
/// changes at once and readings at a sensible rate.
///
/// A status left over from an earlier run of the app (iOS keeps a Live
/// Activity after the app quits) is not ended up front: the first update
/// adopts it (the native side updates a running one for the same station),
/// and only a first step that wants none ends it.
#[derive(Default)]
pub(crate) struct Throttle {
    sent: Option<LiveStatus>,
    sent_at: f64,
    readings_at: f64,
    /// Something was decided since the dashboard opened (left-overs dealt with).
    settled: bool,
}

impl Throttle {
    pub(crate) fn step(&mut self, now: f64, wanted: Option<LiveStatus>) -> Option<Action> {
        let first = !std::mem::replace(&mut self.settled, true);
        let Some(next) = wanted else {
            let ended = self.sent.take().is_some();
            return (ended || first).then_some(Action::End);
        };
        let send = match &self.sent {
            None => true,
            Some(sent) if !sent.same_headline(&next) => now - self.sent_at >= MIN_INTERVAL_MS,
            Some(sent) if sent.readings != next.readings => {
                now - self.readings_at >= READINGS_INTERVAL_MS
            }
            Some(_) => now - self.sent_at >= HEARTBEAT_MS,
        };
        if !send {
            return None;
        }
        self.sent = Some(next.clone());
        self.sent_at = now;
        self.readings_at = now;
        Some(Action::Update(next))
    }

    /// The native side refused (no permission yet, app in the background on
    /// iOS when starting): try again on a later tick.
    pub(crate) fn rejected(&mut self) {
        self.sent = None;
    }

    #[cfg(test)]
    pub(crate) fn running(&self) -> bool {
        self.sent.is_some()
    }
}

fn apply(throttle: &mut Throttle, action: Action) {
    match action {
        Action::Update(status) => {
            let accepted = serde_json::to_string(&status).is_ok_and(|json| native::update(&json));
            if !accepted {
                throttle.rejected();
            }
        }
        Action::End => native::end(),
    }
}

/// Hook for the live dashboard: keeps the lock-screen status for its
/// lifetime and ends it when the dashboard goes (sign-out, another station).
pub(in crate::telemetry_dashboard) fn use_live_activity(
    flight_state: Signal<String>,
    launch_clock: Signal<Option<LaunchClockMsg>>,
    network_time: Signal<Option<super::NetworkTimeSync>>,
) {
    use_drop(|| {
        if SUPPORTED_PLATFORM {
            native::end();
        }
    });
    use_future(move || async move {
        if !SUPPORTED_PLATFORM {
            return;
        }
        // A status left over from an earlier run is adopted by the first
        // update or ended by the first step that wants none (Throttle).
        let mut throttle = Throttle::default();
        let mut disconnected_since: Option<f64> = None;
        loop {
            let now = super::monotonic_now_ms();
            let device_now = super::current_wallclock_ms();
            let connected = *super::WS_CONNECTED_SIGNAL.peek();
            disconnected_since = if connected {
                None
            } else {
                disconnected_since.or(Some(now))
            };
            let gone = disconnected_since.is_some_and(|since| now - since >= DISCONNECTED_END_MS);
            let mode = *LIVE_ACTIVITY_MODE.peek();
            let wanted = if gone || mode == Mode::Off || super::station_link::is_local() {
                None
            } else {
                let view = super::mission_phase::current_state(&flight_state.peek());
                let state_text = if view.phase.is_some() || view.detail.is_some() {
                    view.text()
                } else {
                    String::new()
                };
                let network_now = (*network_time.peek())
                    .map(super::compensated_network_time_ms)
                    .unwrap_or(device_now);
                let boards: Vec<String> = super::BOARD_ABORT_SIGNAL
                    .peek()
                    .visible_active_errors(&super::DISMISSED_BOARD_ABORTS.peek())
                    .into_iter()
                    .map(|error| {
                        if error.board_label.trim().is_empty() {
                            error.board
                        } else {
                            error.board_label
                        }
                    })
                    .collect();
                build(&Inputs {
                    mode,
                    station: crate::auth::station_name(),
                    phase: view.phase,
                    state_text: &state_text,
                    aborted: view.aborted,
                    aborted_boards: &boards,
                    clock: live_clock(launch_clock.peek().as_ref(), network_now, device_now),
                    connected,
                    readings: readings(device_now),
                })
            };
            if let Some(action) = throttle.step(now, wanted) {
                apply(&mut throttle, action);
            }
            sleep_ms(LOOP_MS).await;
        }
    });
}

#[cfg(test)]
mod tests;
