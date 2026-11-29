//! Allocation budgets for the hot pure paths that run on every live render:
//! WebSocket telemetry decode, the dashboard trend history query and the
//! trend card's SVG path. A counting allocator (this thread's allocations
//! only, so parallel tests do not interfere) measures each; a budget fails
//! the test when a change makes a path allocate far more than it does now.
//! Run with `--nocapture` to see the counts.
use super::card_values::trend_geometry;
use crate::telemetry_dashboard::dashboard_history::{History, Sample};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

thread_local! {
    static ALLOCS: Cell<u64> = const { Cell::new(0) };
    static BYTES: Cell<u64> = const { Cell::new(0) };
}

// SAFETY: forwards every call to the system allocator unchanged; the
// counters are const-initialized thread locals, which never allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
        let _ = BYTES.try_with(|c| c.set(c.get() + layout.size() as u64));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
        let _ = BYTES.try_with(|c| c.set(c.get() + new_size as u64));
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// Allocations (count, bytes) made on this thread by `f`.
fn measure<T>(f: impl FnOnce() -> T) -> (u64, u64, T) {
    let (a0, b0) = (ALLOCS.with(Cell::get), BYTES.with(Cell::get));
    let out = std::hint::black_box(f());
    (ALLOCS.with(Cell::get) - a0, BYTES.with(Cell::get) - b0, out)
}

/// A minute of one channel at 50 Hz, as the dashboard history keeps it.
fn minute_of_history() -> History<u32> {
    let mut history = History::default();
    for i in 0..3_000_i64 {
        let time = 1_000_000 + i * 20;
        history.record_source(
            7,
            Sample {
                time,
                value: (i as f32 / 25.0).sin() * 100.0,
                segment: 0,
            },
            Some(time),
        );
    }
    history
}

#[test]
fn trend_history_query_allocation_budget() {
    let history = minute_of_history();
    let (allocs, bytes, samples) = measure(|| history.matching_samples(|key| *key == 7, false));
    println!(
        "trend history query: {} samples, {allocs} allocations, {bytes} bytes",
        samples.len()
    );
    assert!(
        samples.len() > 200,
        "a minute of samples: {}",
        samples.len()
    );
    // One growing Vec, not one per 250 ms bucket.
    assert!(allocs <= 8, "trend history query allocated {allocs} times");
}

#[test]
fn trend_path_allocation_budget() {
    let history = minute_of_history();
    let samples = history.matching_samples(|key| *key == 7, false);
    let window = samples.last().map(|last| (last.time - 60_000, last.time));
    let (allocs, bytes, geometry) = measure(|| trend_geometry(&samples, window));
    println!(
        "trend path: {} points, {allocs} allocations, {bytes} bytes",
        samples.len()
    );
    assert!(geometry.path.len() > 1_000);
    // The path is written into one string, not formatted per point.
    assert!(
        allocs <= 16,
        "trend path allocated {allocs} times for {} points",
        samples.len()
    );
}

#[test]
fn telemetry_batch_decode_allocation_budget() {
    // A 50 ms batch at 400 rows/s: 20 rows of three channels.
    let rows: Vec<String> = (0..20)
        .map(|i| format!(r#"{{"timestamp_ms":{},"sender_id":"FC","data_type":"ACCEL_DATA","values":[{i}.5,-1.25,9.81]}}"#, 1_700_000_000_000_i64 + i))
        .collect();
    let payload = format!(r#"{{"ty":"TelemetryBatch","data":[{}]}}"#, rows.join(","));
    let (allocs, bytes, msg) = measure(|| {
        serde_json::from_str::<crate::telemetry_dashboard::WsTelemetryIngressMsg>(&payload)
    });
    println!("telemetry batch decode: 20 rows, {allocs} allocations, {bytes} bytes");
    assert!(msg.is_ok());
    // Per row: data type, sender and values, plus the batch Vec.
    assert!(
        allocs <= 20 * 4 + 8,
        "decode allocated {allocs} times for 20 rows"
    );
}
