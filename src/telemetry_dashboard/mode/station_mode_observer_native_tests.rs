//! The mode observer over a minute of simulated time: the Settings line and the
//! execution-domain banner stay "Current" for every frame while the station
//! answers (pushed status, a missed push, HTTP polls, a slow poll), and turn
//! unverified only once the last answer's `valid_for_ms` has really run out.
use super::*;
use station_mode_observer::{Round, displayed_current, tick};
use std::sync::{Arc, atomic::AtomicBool};

const PATH: &str = "/api/station-modes";
const TICK_MS: f64 = 100.;
/// `status_push::wait` for a live pushed path: a change, else this recheck.
const PUSH_RECHECK_MS: f64 = 3_000.;
/// The observer's HTTP interval.
const POLL_MS: f64 = 2_000.;

fn child(name: &str) -> bool {
    let exact = format!("telemetry_dashboard::mode::station_mode_observer_native_tests::{name}");
    if std::env::var("GS_MODE_OBSERVER_CHILD").as_deref() == Ok(&exact) {
        return true;
    }
    let root = std::env::temp_dir().join(format!(
        "gs-mode-observer-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &exact, "--nocapture"])
        .env("GS_MODE_OBSERVER_CHILD", &exact)
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .current_dir(&root)
        .output()
        .unwrap();
    std::fs::remove_dir_all(root).unwrap();
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
    false
}

/// What the station serves: HITL with live outputs, valid for 10 s, no client
/// epoch fencing (GroundStation26 today).
fn hitl(revision: u32) -> station_mode_contract::Snapshot {
    let mut raw = serde_json::to_value(station_mode_contract::tests::example_snapshot()).unwrap();
    raw["valid_for_ms"] = 10_000.into();
    raw["epoch_fencing_supported"] = false.into();
    raw["revision"] = format!("rev-{revision}").into();
    raw["current"] = serde_json::json!({"id":"hitl-live","mode_id":"hitl",
        "label":"HITL · live outputs","simulation":false,"output_domain":"Live outputs"});
    raw["modes"] = serde_json::json!([{"id":"hitl","label":"HITL"}]);
    raw["options"] = serde_json::json!([]);
    station_mode_contract::Snapshot::decode(raw).unwrap()
}

/// The simulated station link and clock around the production observer steps.
struct Sim {
    dom: VirtualDom,
    alive: Arc<AtomicBool>,
    now: f64,
    /// (time, displayed as current) for every drawn frame.
    frames: Vec<(f64, Option<bool>)>,
    /// `started` of the last admitted answer.
    last_answer: f64,
}

impl Sim {
    fn new(base: &str) -> Self {
        assert!(crate::app_visibility::page_visible());
        let sim = Self {
            dom: incoming_epoch_native_tests::dom(base),
            alive: Arc::new(AtomicBool::new(true)),
            now: 1_000.,
            frames: Vec::new(),
            last_answer: f64::NAN,
        };
        sim.set_clock();
        sim.dom
            .in_scope(ScopeId::ROOT, || status_push::note_epoch(*WS_EPOCH.peek()));
        sim
    }
    fn set_clock(&self) {
        SIMULATED_MONOTONIC_MS.with(|c| c.set(Some(self.now)));
    }
    /// Any socket frame (the station sends one at least every second).
    fn activity(&self) {
        LAST_WS_ACTIVITY_MONO_MS.store(self.now as i64, std::sync::atomic::Ordering::Relaxed);
    }
    fn frame(&mut self, ty: &str, data: serde_json::Value) {
        self.activity();
        let text = serde_json::json!({"ty": ty, "data": data}).to_string();
        let epoch = self.dom.in_scope(ScopeId::ROOT, || *WS_EPOCH.peek());
        assert!(
            self.dom
                .in_scope(ScopeId::ROOT, || status_push::handle_message(&text, epoch))
        );
    }
    fn push_snapshot(&mut self, pushed: Option<&station_mode_contract::Snapshot>) {
        let paths: Vec<&str> = pushed.map_or_else(Vec::new, |_| vec![PATH]);
        let resources: Vec<serde_json::Value> = pushed
            .map(|s| serde_json::json!({"path": PATH, "status": 200, "body": s}))
            .into_iter()
            .collect();
        self.frame(
            "ResourceSnapshot",
            serde_json::json!({"version": 1, "paths": paths, "resources": resources}),
        );
    }
    fn push(&mut self, snapshot: &station_mode_contract::Snapshot) {
        self.frame(
            "Resource",
            serde_json::json!({"path": PATH, "status": 200, "body": snapshot}),
        );
    }
    /// Records what a redraw now shows (the banner and Settings line read
    /// `OBSERVED` judged at `CLOCK`).
    fn draw(&mut self) {
        let shown = self.dom.in_scope(ScopeId::ROOT, displayed_current);
        self.frames.push((self.now, shown));
    }
    /// Advances simulated time by one observer tick.
    fn step(&mut self) {
        self.now += TICK_MS;
        self.set_clock();
        let now = self.now;
        self.dom.in_scope(ScopeId::ROOT, || tick(now));
        self.draw();
    }
    /// Starts one production observer round and runs its request.
    async fn request(&mut self) -> Option<(Round, Result<serde_json::Value, String>)> {
        let alive = self.alive.clone();
        let round = self.dom.in_scope(ScopeId::ROOT, || Round::begin(alive))?;
        let mut request = self
            .dom
            .in_scope(ScopeId::ROOT, || Box::pin(round.request()));
        let result = incoming_epoch_native_tests::in_dom(&self.dom, request.as_mut()).await;
        Some((round, result))
    }
    fn finish(&mut self, round: Round, started: f64, result: Result<serde_json::Value, String>) {
        let ok = result.is_ok();
        self.dom.in_scope(ScopeId::ROOT, || round.finish(result));
        if ok {
            self.last_answer = started;
        }
        self.draw();
    }
    /// A round answered at once (a pushed read, or a fast HTTP reply).
    async fn round(&mut self) -> bool {
        let started = self.now;
        match self.request().await {
            Some((round, result)) => {
                self.finish(round, started, result);
                true
            }
            None => false,
        }
    }
    fn unverified_frames(&self, from: f64, to: f64) -> Vec<f64> {
        self.frames
            .iter()
            .filter(|(t, shown)| *t >= from && *t < to && *shown != Some(true))
            .map(|(t, _)| *t)
            .collect()
    }
}

/// Runs the pushed phase until `until`: the station answers by push, the
/// observer rereads on each delivered change or every 3 s. `deliver` decides
/// whether a change the station sends at a given time reaches the client.
async fn pushed_phase(sim: &mut Sim, until: f64, changes: &[(f64, bool)], silent_from: f64) {
    let mut revision = 1;
    let mut next_read = sim.now;
    let mut next_frame = sim.now;
    while sim.now < until {
        if sim.now >= next_frame && sim.now < silent_from {
            sim.activity();
            next_frame += 1_000.;
        }
        if let Some((_, delivered)) = changes
            .iter()
            .find(|(at, _)| (sim.now - at).abs() < TICK_MS / 2.)
        {
            revision += 1;
            if *delivered {
                sim.push(&hitl(revision));
                next_read = sim.now;
            }
        }
        if sim.now >= next_read {
            sim.round().await;
            // A live socket rechecks every 3 s; a silent one every poll interval.
            let silent = sim.now >= silent_from;
            next_read = sim.now + if silent { POLL_MS } else { PUSH_RECHECK_MS };
        }
        sim.step();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn mode_line_stays_current_for_a_minute_of_pushes_and_polls() {
    if !child("mode_line_stays_current_for_a_minute_of_pushes_and_polls") {
        return;
    }
    let server = incoming_epoch_native_tests::Server::new();
    server.set(&hitl(1));
    let mut sim = Sim::new(&server.base);
    sim.push_snapshot(Some(&hitl(1)));
    let start = sim.now;
    // Pushed for 35 s: changes at +5 s and +20 s arrive, the one at +11 s is
    // lost, so only the 3 s recheck refreshes until the next one.
    let changes = [
        (start + 5_000., true),
        (start + 11_000., false),
        (start + 20_000., true),
    ];
    pushed_phase(&mut sim, start + 35_000., &changes, f64::INFINITY).await;
    assert!(
        sim.last_answer > start + 30_000.,
        "pushed reads were admitted"
    );

    // Then HTTP: the station stops pushing this status and the observer polls
    // every 2 s; one poll takes 4 s to answer.
    sim.push_snapshot(None);
    let http_start = sim.now;
    let slow_at = http_start + 8_000.;
    let mut next_poll = sim.now;
    let mut slow_done = false;
    while sim.now < start + 66_000. {
        if sim.now >= next_poll {
            if !slow_done && sim.now >= slow_at {
                slow_done = true;
                let started = sim.now;
                let (round, result) = sim.request().await.expect("HTTP round");
                for _ in 0..40 {
                    sim.activity();
                    sim.step();
                }
                sim.finish(round, started, result);
            } else {
                assert!(sim.round().await, "HTTP round");
            }
            next_poll = sim.now + POLL_MS;
        }
        sim.activity();
        sim.step();
    }
    assert!(slow_done);
    assert!(
        sim.last_answer > start + 60_000.,
        "HTTP polls were admitted"
    );
    assert!(sim.frames.len() > 600, "{} frames", sim.frames.len());
    let bad = sim.unverified_frames(start, f64::INFINITY);
    assert!(bad.is_empty(), "unverified frames at {bad:?}");
}

#[tokio::test(flavor = "current_thread")]
async fn mode_line_turns_unverified_when_the_station_really_stops() {
    if !child("mode_line_turns_unverified_when_the_station_really_stops") {
        return;
    }
    let server = incoming_epoch_native_tests::Server::new();
    let mut sim = Sim::new(&server.base);
    sim.push_snapshot(Some(&hitl(1)));
    let start = sim.now;
    // The station answers for 12 s, then goes silent (no frames, no pushes)
    // while the socket stays open; the client keeps trying every 2 s.
    let silent_from = start + 12_000.;
    pushed_phase(&mut sim, start + 40_000., &[], silent_from).await;
    let expiry = sim.last_answer + 10_000.;
    // A read of the pushed value still counts while the connection is not yet
    // silent for `STALL_MS`; after that every read is skipped.
    assert!(
        sim.last_answer <= silent_from + status_push::STALL_MS
            && sim.last_answer > silent_from - PUSH_RECHECK_MS - TICK_MS,
        "last answer {} before silence at {silent_from}",
        sim.last_answer
    );
    let early = sim.unverified_frames(start, expiry);
    assert!(
        early.is_empty(),
        "unverified while the last answer was still valid: {early:?}"
    );
    let after: Vec<_> = sim.frames.iter().filter(|(t, _)| *t > expiry).collect();
    assert!(!after.is_empty());
    assert!(
        after.iter().all(|(_, shown)| *shown == Some(false)),
        "still shown as current after the status went stale"
    );
    assert!(
        after[0].0 <= expiry + TICK_MS,
        "turned unverified at {} for expiry {expiry}",
        after[0].0
    );
}
