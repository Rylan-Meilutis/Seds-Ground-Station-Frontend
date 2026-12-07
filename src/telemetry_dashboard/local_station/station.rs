//! A [`Session`] served as a station: the live dashboard connects to it
//! through [`super::super::station_link`] exactly as it connects to a Ground
//! Station. It answers the HTTP routes the dashboard reads
//! ([`LocalStation::request`]) and produces the WebSocket frames a station
//! pushes ([`LocalStation::frames`]): telemetry batches as the playback clock
//! passes each row, flight state, board status, network time, warnings and
//! command acknowledgements, all in the station's own JSON.
//!
//! Nothing a control does leaves the device. A command or a write gets an
//! answer from here: in demo mode "acknowledged; nothing was sent", in a
//! replay "read-only; not sent".
use super::super::station_link::Reply;
use super::maxima::FlightMaxima;
use super::{Session, Source};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

mod wire;
pub(crate) use wire::*;
mod frames;
mod mode_profiles;
mod queries;
mod requests;

/// Telemetry history `GET /api/recent` returns, as the station's display history.
const RECENT_MS: i64 = 10 * 60_000;
const RECENT_MAX_ROWS: usize = 12_000;
/// The demo station counts down this long from Launch to ignition (T-0).
const DEMO_COUNTDOWN_MS: i64 = 10_000;

/// The station's T clock at one playback position. The `LaunchClock` frames,
/// `GET /api/launch_clock` and the playback bar all read it, so the header
/// and the bar show the same time at every speed, after a seek and paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TClock {
    /// No countdown has started.
    Idle,
    /// Counting down: milliseconds left to T-0.
    Minus(i64),
    /// From T-0: milliseconds elapsed.
    Plus(i64),
}

/// The current flight's maxima, folded in as playback passes its rows.
struct MaximaTrack {
    /// Unbounded position of the flight's T-0 (`None`: no flight yet).
    zero: Option<i64>,
    /// Rows up to this unbounded position are folded in.
    upto: i64,
    maxima: FlightMaxima,
}

/// Playback position on the session's own time axis (sample `t_ms`).
#[derive(Clone, Copy, Debug)]
struct Clock {
    /// Wall-clock time (ms) at `anchor_pos`.
    anchor_wall: i64,
    /// Unbounded position at `anchor_wall`; a demo wraps it into its loop.
    anchor_pos: i64,
    speed: f64,
    paused: bool,
}

impl Clock {
    fn position(&self, wall: i64) -> i64 {
        if self.paused {
            self.anchor_pos
        } else {
            self.anchor_pos + ((wall - self.anchor_wall) as f64 * self.speed) as i64
        }
    }
    /// Wall-clock stamp of position `pos` (rows are stamped as if received now).
    fn wall_of(&self, pos: i64) -> i64 {
        self.anchor_wall + ((pos - self.anchor_pos) as f64 / self.speed) as i64
    }
}

/// What the offline entry shows about playback.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Playback {
    /// Position on the session's time axis, wrapped into the demo loop.
    pub position: i64,
    pub start: i64,
    pub end: i64,
    pub speed: f64,
    pub paused: bool,
    pub state: String,
}

pub(crate) struct LocalStation {
    pub session: Session,
    clock: Cell<Clock>,
    /// Unbounded position up to which rows were pushed.
    pushed_to: Cell<i64>,
    last_state: RefCell<String>,
    last_phase: Cell<Option<&'static str>>,
    last_status_wall: Cell<i64>,
    outbox: RefCell<VecDeque<String>>,
    /// The `LaunchClock` and `FlightMaxima` last pushed: a frame goes out
    /// whenever they change (every tick while the clock runs, never paused).
    sent_clock: RefCell<Option<Value>>,
    sent_maxima: RefCell<Option<FlightMaxima>>,
    maxima: RefCell<Option<MaximaTrack>>,
    next_notification: Cell<u64>,
    /// GET routes this station did not serve ("Not available offline"), for
    /// the offline browser tests (`window.__gs26LocalMisses` in the browser).
    misses: RefCell<std::collections::BTreeSet<String>>,
}

impl LocalStation {
    /// A station serving `session`, playing from `start_pos` at `now_wall`.
    pub(crate) fn new(session: Session, now_wall: i64) -> Self {
        let start = match session.source {
            Source::Demo => super::demo::OPEN_AT_MS,
            Source::Replay { .. } => session.start_ms(),
        };
        let clock = Clock {
            anchor_wall: now_wall,
            anchor_pos: start,
            speed: 1.0,
            paused: false,
        };
        Self {
            session,
            clock: Cell::new(clock),
            pushed_to: Cell::new(start),
            last_state: RefCell::new(String::new()),
            last_phase: Cell::new(None),
            last_status_wall: Cell::new(i64::MIN),
            outbox: RefCell::new(VecDeque::new()),
            sent_clock: RefCell::new(None),
            sent_maxima: RefCell::new(None),
            maxima: RefCell::new(None),
            next_notification: Cell::new(1),
            misses: RefCell::new(Default::default()),
        }
    }

    /// Nothing happened before this position: the demo's first pass or the
    /// recording's first row (history never reaches into earlier loops).
    fn origin(&self) -> i64 {
        if self.looped() {
            -1
        } else {
            self.session.start_ms() - 1
        }
    }

    fn looped(&self) -> bool {
        self.session.is_demo()
    }
    fn loop_len(&self) -> i64 {
        super::demo::LOOP_MS
    }
    /// Unbounded position at `wall`; a replay stops at its last row.
    fn position(&self, wall: i64) -> i64 {
        let pos = self.clock.get().position(wall);
        if self.looped() {
            pos
        } else {
            pos.min(self.session.end_ms())
        }
    }
    /// A position on the session's own axis.
    fn wrap(&self, pos: i64) -> i64 {
        if self.looped() {
            pos.rem_euclid(self.loop_len())
        } else {
            pos
        }
    }

    pub(crate) fn playback(&self, wall: i64) -> Playback {
        let clock = self.clock.get();
        let (start, end) = if self.looped() {
            (0, self.loop_len())
        } else {
            (self.session.start_ms(), self.session.end_ms())
        };
        let position = self.wrap(self.position(wall));
        Playback {
            position,
            start,
            end,
            speed: clock.speed,
            paused: clock.paused || (!self.looped() && position >= end),
            state: self.session.state_at(position),
        }
    }

    /// Changes speed or pauses without a jump: rows keep arriving in order.
    pub(crate) fn set_speed(&self, speed: f64, paused: bool, wall: i64) {
        let pos = self.position(wall);
        self.clock.set(Clock {
            anchor_wall: wall,
            anchor_pos: pos,
            speed: speed.clamp(0.1, 100.0),
            paused,
        });
    }

    /// The page went hidden: the playback clock stops where it is, so nothing
    /// is simulated or pushed until [`Self::resume_shown`] and the session
    /// carries on from there (no burst of rows on return). Returns whether
    /// it was running (an operator's pause is left alone).
    pub(crate) fn hold_hidden(&self, wall: i64) -> bool {
        let clock = self.clock.get();
        if clock.paused {
            return false;
        }
        self.set_speed(clock.speed, true, wall);
        true
    }

    /// The page shows again after [`Self::hold_hidden`] returned true.
    pub(crate) fn resume_shown(&self, wall: i64) {
        let clock = self.clock.get();
        self.set_speed(clock.speed, false, wall);
    }

    /// Moves playback to `position` (session axis). The dashboard reconnects
    /// and reseeds its history up to the new position.
    pub(crate) fn seek(&self, position: i64, wall: i64) {
        let mut clock = self.clock.get();
        let base = if self.looped() {
            self.position(wall).div_euclid(self.loop_len()) * self.loop_len()
        } else {
            0
        };
        let pos = base + position;
        clock.anchor_pos = pos;
        clock.anchor_wall = wall;
        self.clock.set(clock);
        self.pushed_to.set(pos);
        self.maxima.borrow_mut().take();
        self.connected();
    }

    /// A dashboard (re)connected: its next frames carry the state, T clock
    /// and maxima again instead of only what changed.
    pub(crate) fn connected(&self) {
        self.last_state.borrow_mut().clear();
        self.last_status_wall.set(i64::MIN);
        self.sent_clock.borrow_mut().take();
        self.sent_maxima.borrow_mut().take();
    }
}
