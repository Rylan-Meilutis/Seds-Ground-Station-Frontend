#![allow(clippy::missing_const_for_thread_local)]

// frontend/src/telemetry_dashboard/data_chart.rs
//
// Stable chart buckets (artifact-free):
// - Fixed bucket grid in absolute time (epoch-aligned).
// - Historical bucket values NEVER change (only newest bucket is "live").
// - Rendering uses the last N buckets -> stable X ordering, stable per-bucket Y.
//
// Keeps the API:
//   charts_cache_reset_and_ingest(rows)
//   charts_cache_ingest_row(row)
//   charts_cache_get(data_type, width, height) -> ([d;8], y_min, y_max, span_min)
//
// Y-axis:
// - Expand immediately (never clip)
// - Shrink only on explicit refit (charts_cache_request_refit)
// - Padding added around range
//
// Span:
// - Expand immediately
// - Shrink only on refit
//
// IMPORTANT:
// - This intentionally trades “perfect accuracy for late/out-of-order samples”
//   for visual stability: once a bucket is in the past, it is frozen.

use super::types::{TelemetryRow, TelemetryTextId, intern_telemetry_text};
use dioxus::prelude::*;
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use super::{
    HISTORY_MS, telemetry_history_retention_ms, telemetry_row_received_ms, telemetry_view_window_ms,
};

mod cache_api;
pub use cache_api::*;
mod charts_cache;
use charts_cache::*;
mod cached_chart;
use cached_chart::*;
mod chart_build;
mod series;
pub use series::*;
mod canvas;
pub use canvas::*;
mod renderer;
pub use renderer::*;

static SENDER_SPLIT_DATA_TYPES: OnceLock<Mutex<HashSet<TelemetryTextId>>> = OnceLock::new();
static CHART_DRAW_QUEUE: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();
static CHART_DRAW_FLUSH_SCHEDULED: AtomicBool = AtomicBool::new(false);

/// The page was replaced (the webview reloaded its document): the canvas
/// renderer must be installed into the new page, and draws queued for the old
/// page's canvases, with their flush task, went with the old virtual dom.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn reset_for_new_document() {
    CHART_CANVAS_RENDERER_INSTALLED.store(false, Ordering::SeqCst);
    if let Some(queue) = CHART_DRAW_QUEUE.get()
        && let Ok(mut pending) = queue.lock()
    {
        pending.clear();
    }
    CHART_DRAW_FLUSH_SCHEDULED.store(false, Ordering::Release);
}

pub fn configure_sender_split_data_types(data_types: &[String]) {
    let configured = SENDER_SPLIT_DATA_TYPES.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut configured) = configured.lock() {
        *configured = data_types
            .iter()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(intern_telemetry_text)
            .collect();
    }
}

pub fn sender_scoped_chart_key(data_type: &str, sender_id: &str) -> String {
    format!("{data_type}@@{sender_id}")
}

// -------------------------
// Bucket grid configuration
// -------------------------
//
// This is our downsample timebase.
// Smaller = more detail, more points.
// Larger = smoother, fewer points.
//
// 20ms = 50Hz plotted. 40ms = 25Hz plotted. 100ms = 10Hz plotted.
const BUCKET_MS: i64 = 20;
pub const CHART_GRID_LEFT: f64 = 96.0;
pub const CHART_GRID_RIGHT_PAD: f64 = 20.0;
pub const CHART_GRID_TOP: f64 = 20.0;
pub const CHART_GRID_BOTTOM_PAD: f64 = 52.0;
pub const CHART_X_LABEL_LEFT_INSET: f64 = 28.0;
pub const CHART_X_LABEL_BOTTOM: f64 = 14.0;
pub const CHART_Y_LABEL_LEFT: f64 = 10.0;
pub const CHART_Y_LABEL_MAX_WIDTH: f64 = 64.0;

// Only this many most-recent buckets are kept (hard cap besides HISTORY_MS).
// Keep enough to cover the full HISTORY_MS window at BUCKET_MS granularity.
// Only recent buckets are mutable. Older buckets are frozen.
// Allow a few buckets for packet jitter/reordering on slower devices.
const LIVE_BUCKETS_BACK: i64 = 3;
const CURVE_MIN_DELTA_PX: f32 = 0.35;
const RENDER_CHUNK_MS: i64 = 30_000;
const SMOOTHING_MAX_POINTS_PER_SEGMENT: usize = 240;
const TARGET_PIXELS_PER_SAMPLE: f32 = 2.0;
const MIN_RENDER_COLUMNS: f32 = 96.0;

// Avoid zero span
const MIN_SPAN_MS: i64 = 1_000;

// X-span refit tuning (used only when refit_pending=true)
const X_SHRINK_ALPHA: f32 = 0.18;
const X_SHRINK_EPS_MS: i64 = 250;

// Y-range tuning
const Y_SHRINK_ALPHA: f32 = 0.10; // used only during refit_pending
// used only during refit_pending
const Y_PAD_FRAC: f32 = 0.06;
// Preserve microvolt-scale input detail. Relative padding also keeps f32
// endpoints distinct for large values; a fixed millivolt floor hid P6 data.
const Y_MIN_PAD_ABS: f32 = 1e-12;
fn y_resolution(min: f32, max: f32) -> f32 {
    (min.abs().max(max.abs()) * f32::EPSILON * 4.0).max(Y_MIN_PAD_ABS)
}
const CHART_INTEREST_TTL_GENERATIONS: u64 = 50_000;

// ============================================================
// Global cache
// ============================================================

thread_local! {
    static CHARTS_CACHE: RefCell<ChartsCache> = RefCell::new(ChartsCache::new());
    static RESEED_CACHE: RefCell<Option<ChartsCache>> = const { RefCell::new(None) };
}

#[cfg(test)]
mod tests;
