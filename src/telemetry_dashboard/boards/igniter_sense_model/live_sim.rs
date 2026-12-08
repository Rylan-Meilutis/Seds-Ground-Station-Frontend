//! A minute of simulated live igniter samples on a client whose clock is off
//! the station's: every drawn frame stays "Live measured signal" while the
//! station keeps sending, and turns stale once it stops.
use super::*;

const TICK_MS: u64 = 100;
const START_MS: u64 = 1_770_000_000_000;

/// Deterministic jitter (no RNG dependency).
struct Jitter(u64);
impl Jitter {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % below
    }
}

fn stamped(source_age: f32, stamp: u64) -> Vec<Option<f32>> {
    let mut values: Vec<Option<f32>> = [Some(1.0), Some(source_age), Some(0.0), Some(1.0)]
        .into_iter()
        .chain([4.0, 0.0, 0.0, 0.0, 1.0, 0.0].map(Some))
        .collect();
    values.extend(
        [0_u32, 16, 32, 48]
            .into_iter()
            .map(|shift| Some(((stamp >> shift) & 0xffff) as f32)),
    );
    values
}
fn signal() -> Vec<Option<f32>> {
    [Some(2048.0), Some(1.6504), None]
        .into_iter()
        .chain([4.0, 0.0, 0.0, 0.0, 1.0, 0.0].map(Some))
        .collect()
}

/// Labels drawn every tick for `duration_ms` of station time. The station
/// clock is `skew_ms` ahead of this client's; samples every ~200 ms and
/// `NetworkTime` every second arrive after 5-270 ms; samples stop at
/// `stop_ms`. `station_clock` judges stamps against the estimated station
/// clock (the fix) or, when false, this client's own clock (the old way).
fn run(
    skew_ms: i64,
    duration_ms: u64,
    stop_ms: u64,
    station_clock: bool,
) -> Vec<(u64, &'static str)> {
    let mut jitter = Jitter(7);
    let client = |station: u64| (station as i64 - skew_ms) as u64;
    // In flight: (client arrival, kind, station stamp, source age).
    let mut inflight: Vec<(u64, bool, u64, f32)> = Vec::new();
    let (mut next_sample, mut next_time) = (START_MS, START_MS);
    let mut offset: Option<i64> = None;
    let mut latest: Option<(u64, u64, f32)> = None; // (client receipt, stamp, age)
    let mut frames = Vec::new();
    let mut t = START_MS;
    while t < START_MS + duration_ms {
        if t >= next_sample && t < START_MS.saturating_add(stop_ms) {
            let source_age = 30 + jitter.next(130);
            let arrive = client(t) + 5 + jitter.next(265);
            inflight.push((arrive, true, t - source_age, source_age as f32));
            next_sample = t + 150 + jitter.next(100);
        }
        if t >= next_time {
            inflight.push((client(t) + 5 + jitter.next(150), false, t, 0.0));
            next_time = t + 1_000;
        }
        let now = client(t);
        inflight.sort_by_key(|f| f.0);
        while inflight.first().is_some_and(|f| f.0 <= now) {
            let (arrive, sample, stamp, age) = inflight.remove(0);
            if sample {
                latest = Some((arrive, stamp, age));
            } else {
                offset = Some(arrive as i64 - stamp as i64);
            }
        }
        let judged_station_now = if station_clock {
            (now as i64 - offset.unwrap_or(0)) as u64
        } else {
            now
        };
        let label = latest.map_or("none", |(receipt, stamp, age)| {
            view(
                &stamped(age, stamp),
                &signal(),
                Some(now - receipt),
                Some(judged_station_now),
            )
            .label
        });
        frames.push((t - START_MS, label));
        t += TICK_MS;
    }
    frames
}

#[test]
fn igniter_signal_stays_live_for_a_minute_on_a_skewed_client() {
    for skew in [-400, -150, -60, 0, 60, 150, 400, 3_000] {
        let frames = run(skew, 66_000, u64::MAX, true);
        let bad: Vec<_> = frames
            .iter()
            .filter(|(t, label)| *t >= 1_000 && *label != "Live measured signal")
            .take(5)
            .collect();
        assert!(bad.is_empty(), "skew {skew} ms: {bad:?}");
    }
    // Judged against this client's own clock instead, a client 3 s behind
    // the station sees every sample from the future.
    let old = run(3_000, 66_000, u64::MAX, false);
    assert!(
        old.iter()
            .any(|(_, label)| label.starts_with("Source clock unavailable"))
    );
}

#[test]
fn igniter_signal_turns_stale_once_the_station_stops() {
    let frames = run(150, 30_000, 10_000, true);
    let limit = 10_000 + 270 + super::super::FILL_DATA_STALE_MS + TICK_MS;
    assert!(
        frames
            .iter()
            .filter(|(t, _)| (1_000..10_000).contains(t))
            .all(|(_, label)| *label == "Live measured signal")
    );
    assert!(
        frames
            .iter()
            .filter(|(t, _)| *t >= limit)
            .all(|(_, label)| label.starts_with("Stale")),
        "{:?}",
        frames
            .iter()
            .filter(|(t, _)| *t >= limit)
            .take(3)
            .collect::<Vec<_>>()
    );
}
