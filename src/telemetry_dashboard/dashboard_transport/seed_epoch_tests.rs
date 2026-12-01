//! The reseed watcher's epoch driver against a model of the owner rotation
//! seen in the iPhone log: a reseed captures its owner, an owner change
//! (WebSocket reconnect, clock reset, display clear) retires it and clears
//! the display while its clock read is in flight, and only a current owner
//! may apply rows.
use super::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The station's history and the dashboard's display, plus the owner
/// revision every reseed is fenced by.
#[derive(Default)]
struct Model {
    station: Vec<i64>,
    display: RefCell<Vec<i64>>,
    owner: Cell<u64>,
    seeds: Cell<u32>,
    applies: Cell<u32>,
    /// Rotate the owner during the clock read of these seed calls (1-based).
    rotate_during: RefCell<Vec<u32>>,
    /// Also request a newer epoch when rotating (a reconnect that bumps).
    bump_epoch_on_rotate: Cell<bool>,
    epoch: Cell<u64>,
}

impl Model {
    fn new(rows: usize) -> Rc<Self> {
        Rc::new(Self {
            station: (0..rows as i64).collect(),
            epoch: Cell::new(1),
            ..Default::default()
        })
    }
    /// The owner change: retires in-flight reseeds and clears the display
    /// (telemetry_reseed_continuity::retire_display).
    fn rotate(&self) {
        self.owner.set(self.owner.get() + 1);
        self.display.borrow_mut().clear();
        if self.bump_epoch_on_rotate.get() {
            self.epoch.set(self.epoch.get() + 1);
        }
    }
    /// seed_from_db: capture owner, read the clock (await), check the owner,
    /// then fetch and apply the station's rows.
    async fn seed(self: Rc<Self>) -> Result<(), SeedError> {
        let call = self.seeds.get() + 1;
        self.seeds.set(call);
        let owner = self.owner.get();
        tokio::task::yield_now().await; // /api/system/time in flight
        if self.rotate_during.borrow().contains(&call) {
            self.rotate();
        }
        if self.owner.get() != owner {
            return Err(SeedError::Superseded);
        }
        tokio::task::yield_now().await; // /api/recent
        *self.display.borrow_mut() = self.station.clone();
        self.applies.set(self.applies.get() + 1);
        Ok(())
    }
}

fn run<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(future)
}

/// Drives one epoch the way the watcher does.
async fn drive(
    model: &Rc<Model>,
    epoch: u64,
    waits: &Rc<RefCell<Vec<u64>>>,
    jitter: f64,
) -> EpochOutcome {
    let seed_model = model.clone();
    let epoch_model = model.clone();
    let waits = waits.clone();
    run_seed_epoch(
        epoch,
        move || seed_model.clone().seed(),
        move || epoch_model.epoch.get(),
        || true,
        move |delay| {
            waits.borrow_mut().push(delay);
            async {}
        },
        move || jitter,
    )
    .await
}

#[test]
fn owner_rotation_mid_reseed_without_a_new_epoch_still_completes_the_history() {
    // The case behind "Original reseed owner retired during clock read" with
    // no newer epoch queued (e.g. epoch=8 / epoch=6 in the log: a WebSocket
    // supervisor respawn rotated the owner and bumped nothing).
    let model = Model::new(2_400);
    model.display.borrow_mut().extend([1, 2, 3]); // rows already shown
    model.rotate_during.borrow_mut().push(1);
    let waits = Rc::new(RefCell::new(Vec::new()));
    let outcome = run(drive(&model, 1, &waits, 0.5));
    assert_eq!(outcome, EpochOutcome::Completed);
    assert_eq!(*model.display.borrow(), model.station, "history complete");
    assert_eq!(model.seeds.get(), 2, "superseded once, re-run once");
    assert_eq!(model.applies.get(), 1, "the retired reseed applied nothing");
    assert!(
        waits.borrow().is_empty(),
        "supersession re-runs without waiting"
    );
}

#[test]
fn before_the_fix_the_same_rotation_left_a_gap() {
    // The old seed_from_db reported a superseded reseed as success whenever
    // rows were already shown ("keeping existing history"), and the watcher
    // stopped. The owner change had cleared the display, so it stayed empty
    // until something else requested a reseed: lost data, not a false error.
    let model = Model::new(2_400);
    model.display.borrow_mut().extend([1, 2, 3]);
    model.rotate_during.borrow_mut().push(1);
    let seed_model = model.clone();
    let epoch_model = model.clone();
    let outcome = run(run_seed_epoch(
        1,
        move || {
            let model = seed_model.clone();
            async move {
                match model.seed().await {
                    Err(SeedError::Superseded) => Ok(()), // legacy mapping
                    other => other,
                }
            }
        },
        move || epoch_model.epoch.get(),
        || true,
        |_| async {},
        || 0.5,
    ));
    assert_eq!(outcome, EpochOutcome::Completed);
    assert!(model.display.borrow().is_empty(), "the gap the fix closes");
}

#[test]
fn a_rotation_that_requests_a_newer_epoch_hands_over_and_the_newest_completes() {
    let model = Model::new(500);
    model.rotate_during.borrow_mut().push(1);
    model.bump_epoch_on_rotate.set(true);
    let waits = Rc::new(RefCell::new(Vec::new()));
    let first = run(drive(&model, 1, &waits, 0.5));
    assert_eq!(first, EpochOutcome::Replaced, "no retry of the stale epoch");
    assert_eq!(model.seeds.get(), 1);
    assert_eq!(model.applies.get(), 0);
    // The watcher picks up the newest epoch next.
    let newest = model.epoch.get();
    assert_eq!(newest, 2);
    let second = run(drive(&model, newest, &waits, 0.5));
    assert_eq!(second, EpochOutcome::Completed);
    assert_eq!(*model.display.borrow(), model.station);
    assert!(waits.borrow().is_empty());
}

#[test]
fn rotations_on_several_attempts_still_end_with_the_full_history() {
    let model = Model::new(12_000);
    model.rotate_during.borrow_mut().extend([1, 2, 3]);
    let waits = Rc::new(RefCell::new(Vec::new()));
    assert_eq!(run(drive(&model, 1, &waits, 0.0)), EpochOutcome::Completed);
    assert_eq!(model.seeds.get(), 4);
    assert_eq!(model.applies.get(), 1);
    assert_eq!(model.display.borrow().len(), 12_000);
}

#[test]
fn real_failures_back_off_with_jitter_then_give_up_for_this_epoch() {
    let attempts = Rc::new(Cell::new(0u32));
    let waits = Rc::new(RefCell::new(Vec::new()));
    let (count, recorded) = (attempts.clone(), waits.clone());
    let outcome = run(run_seed_epoch(
        4,
        move || {
            count.set(count.get() + 1);
            async {
                Err(SeedError::Failed(
                    "telemetry reseed failed: GET /api/recent: could not connect, network unreachable".into(),
                ))
            }
        },
        || 4,
        || true,
        move |delay| {
            recorded.borrow_mut().push(delay);
            async {}
        },
        || 0.0,
    ));
    assert!(matches!(outcome, EpochOutcome::Failed(ref e) if e.contains("network unreachable")));
    assert_eq!(attempts.get(), RESEED_ATTEMPTS);
    // Lowest jitter draw: half of 1 s, then half of 2 s.
    assert_eq!(*waits.borrow(), vec![500, 1_000]);
}

#[test]
fn retry_delays_stay_inside_their_jitter_range_and_under_the_cap() {
    for jitter in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let waits = Rc::new(RefCell::new(Vec::new()));
        let recorded = waits.clone();
        run(run_seed_epoch(
            1,
            || async { Err(SeedError::Failed("x".into())) },
            || 1,
            || true,
            move |delay| {
                recorded.borrow_mut().push(delay);
                async {}
            },
            move || jitter,
        ));
        let waits = waits.borrow();
        assert!((500..=1_000).contains(&waits[0]), "{waits:?}");
        assert!((1_000..=2_000).contains(&waits[1]), "{waits:?}");
        assert!(waits.iter().all(|w| *w <= RESEED_RETRY_CAP_MS));
    }
}

#[test]
fn a_newer_epoch_requested_during_the_retry_wait_takes_over() {
    let epoch = Rc::new(Cell::new(1u64));
    let (bump, read) = (epoch.clone(), epoch.clone());
    let outcome = run(run_seed_epoch(
        1,
        || async { Err(SeedError::Failed("timed out".into())) },
        move || read.get(),
        || true,
        move |_| {
            bump.set(2);
            async {}
        },
        || 0.5,
    ));
    assert_eq!(outcome, EpochOutcome::Replaced);
}

#[test]
fn endless_owner_churn_is_bounded_and_reported() {
    let calls = Rc::new(Cell::new(0u32));
    let count = calls.clone();
    let outcome = run(run_seed_epoch(
        1,
        move || {
            count.set(count.get() + 1);
            async { Err(SeedError::Superseded) }
        },
        || 1,
        || true,
        |_| async {},
        || 0.5,
    ));
    assert!(matches!(outcome, EpochOutcome::Failed(ref e) if e.contains("superseded")));
    assert_eq!(
        calls.get(),
        (RESEED_SUPERSEDED_RETRIES + 1) * RESEED_ATTEMPTS
    );
}

#[test]
fn unmount_stops_without_retrying() {
    let outcome = run(run_seed_epoch(
        1,
        || async { Err(SeedError::Superseded) },
        || 1,
        || false,
        |_| async {},
        || 0.5,
    ));
    assert_eq!(outcome, EpochOutcome::Stopped);
}
