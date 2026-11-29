use super::*;

mod store;
pub(in crate::telemetry_dashboard) use store::*;
mod latest;
pub(crate) use latest::*;
mod cache;
pub(crate) use cache::*;

pub(super) type RocketPositionUpdate = (Option<(f64, f64)>, Option<f64>);

// Live telemetry runtime.
//
// This include keeps the high-rate data path out of the dashboard component:
// queue trimming, live/latest caches, chart ingestion, persistence snapshots,
// and the focused unit tests for those behaviors live here.

pub const HISTORY_MS: i64 = 60_000 * 20; // default 20 minutes
// default 20 minutes

// default 20 minutes
pub(super) const DEFAULT_TELEMETRY_RETENTION_MS: u64 = HISTORY_MS as u64;

pub(super) const DEFAULT_TELEMETRY_VIEW_WINDOW_MS: u64 = HISTORY_MS as u64;

pub(super) const MIN_TELEMETRY_HISTORY_MS: u64 = 5 * 60_000;

pub(super) const MAX_TELEMETRY_HISTORY_MS: u64 = 60 * 60_000;

pub(crate) const MIN_TELEMETRY_HISTORY_MINUTES: u64 = MIN_TELEMETRY_HISTORY_MS / 60_000;

pub(crate) const MAX_TELEMETRY_HISTORY_MINUTES: u64 = MAX_TELEMETRY_HISTORY_MS / 60_000;

pub(crate) const TELEMETRY_HISTORY_PRESET_MINUTES: [u64; 5] = [5, 10, 20, 30, 60];

pub(super) const UI_ROW_BUCKET_MS: i64 = 20; // Match chart bucket width in data_chart.rs.
// Match chart bucket width in data_chart.rs.

// Match chart bucket width in data_chart.rs.
pub(super) const STARTUP_SEED_DELAY_MS: u64 = 1_200;

pub(super) const MAX_TELEMETRY_QUEUE: usize = 120_000;

pub(super) const MIN_TELEMETRY_QUEUE: usize = 64;

pub(super) const MAX_TELEMETRY_QUEUE_LATENCY_MS: f64 = 2_000.0;

pub(super) const TELEMETRY_QUEUE_TARGET_LATENCY_MS: f64 = 500.0;

pub(super) const MAX_TELEMETRY_DRAIN_ROWS: usize = 4_096;

#[cfg(test)]
mod latest_telemetry_tests;
