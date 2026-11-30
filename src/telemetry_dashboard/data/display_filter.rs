//! Data display filters: what the Data tab (charts, readouts, sensor
//! overviews) and the dashboard's telemetry cards show for each data group.
//!
//! One filter applies per telemetry source (`data_type`), resolved in this
//! order (docs/backend-api.md, "Data display filters"):
//!
//! 1. this device's choice for the data group that shows the source
//!    (Settings → Client → Data → Data Display Filters), when one is saved;
//! 2. the station's filter from `/api/layout`: the most specific of the
//!    summary item / chart series, chart group, subtab and tab
//!    `display_filter`, else `data_tab.default_display_filter`.
//!
//! A source shown by more than one group takes the first group's choice in
//! layout order. A disabled filter or `raw` shows the data unfiltered.
//!
//! Filters are presentation only: raw telemetry, the latest-value store
//! every other part of the app reads (alerts, gates, calibration, exports),
//! recordings and min/max extremes are never filtered. A source without a
//! filter costs one atomic load per batch on the live path.
use super::layout::{DataDisplayFilter, DataDisplayFilterKind, DataTabLayout, DataTabSpec};
use super::types::{TelemetryRow, TelemetryTextId, intern_telemetry_text};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// A gap longer than this (or time running backwards by more) starts the
/// filter afresh: separate acquisition sessions are never blended.
const GAP_MS: i64 = 5_000;
/// Bound on a windowed filter's samples per channel (memory, not accuracy:
/// 4096 samples covers 4 s at 1 kHz).
const MAX_WINDOW_SAMPLES: usize = 4_096;

/// Parameter defaults when neither this device nor the station gives one.
pub(in crate::telemetry_dashboard) fn param_fallback(param: &str) -> f32 {
    match param {
        "window_ms" => 500.0,
        "cutoff_hz" => 8.0,
        "alpha" => 0.25,
        "deadband" => 0.1,
        _ => 10.0,
    }
}

/// One resolved, valid filter. `None` (no spec) means unfiltered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FilterSpec {
    TimeAverage { window_ms: i64 },
    LowPass { cutoff_hz: f32 },
    HighPass { cutoff_hz: f32 },
    ExponentialAverage { alpha: f32 },
    Median { window_ms: i64 },
    MinMax { window_ms: i64 },
    Deadband { deadband: f32 },
    RateLimit { max_rate_per_sec: f32 },
}

impl FilterSpec {
    /// The filter a layout or settings entry describes; `None` for raw or
    /// disabled. Missing or invalid parameters take [`param_fallback`].
    pub(crate) fn from_layout(filter: &DataDisplayFilter) -> Option<Self> {
        if !filter.enabled {
            return None;
        }
        let positive = |value: Option<f32>, param: &str| {
            value
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or_else(|| param_fallback(param))
        };
        let non_negative = |value: Option<f32>, param: &str| {
            value
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or_else(|| param_fallback(param))
        };
        let window = || {
            filter
                .window_ms
                .filter(|w| *w > 0)
                .map_or(param_fallback("window_ms") as i64, |w| {
                    w.min(i64::MAX as u64) as i64
                })
        };
        Some(match filter.kind {
            DataDisplayFilterKind::Raw => return None,
            DataDisplayFilterKind::TimeAverage => Self::TimeAverage {
                window_ms: window(),
            },
            DataDisplayFilterKind::LowPass => Self::LowPass {
                cutoff_hz: positive(filter.cutoff_hz, "cutoff_hz"),
            },
            DataDisplayFilterKind::HighPass => Self::HighPass {
                cutoff_hz: positive(filter.cutoff_hz, "cutoff_hz"),
            },
            DataDisplayFilterKind::ExponentialAverage => Self::ExponentialAverage {
                alpha: positive(filter.alpha, "alpha").min(1.0),
            },
            DataDisplayFilterKind::Median => Self::Median {
                window_ms: window(),
            },
            DataDisplayFilterKind::MinMax => Self::MinMax {
                window_ms: window(),
            },
            DataDisplayFilterKind::Deadband => Self::Deadband {
                deadband: non_negative(filter.deadband, "deadband"),
            },
            DataDisplayFilterKind::RateLimit => Self::RateLimit {
                max_rate_per_sec: non_negative(filter.max_rate_per_sec, "max_rate_per_sec"),
            },
        })
    }
}

/// The layout kind for a settings key (`"low_pass"`), as in the layout JSON.
pub(in crate::telemetry_dashboard) fn kind_from_key(key: &str) -> Option<DataDisplayFilterKind> {
    serde_json::from_value(serde_json::Value::String(key.to_string())).ok()
}

// ------------------------------------------------------------------
// Filter state
// ------------------------------------------------------------------

#[derive(Default, Clone)]
struct Channel {
    last_t: Option<i64>,
    y: f32,
    x_prev: f32,
    window: VecDeque<(i64, f32)>,
}

impl Channel {
    fn step(&mut self, spec: FilterSpec, t: i64, x: f32, scratch: &mut Vec<f32>) -> f32 {
        let dt_ms = match self.last_t {
            Some(previous) if t < previous - GAP_MS || t - previous > GAP_MS => {
                *self = Self::default();
                None
            }
            // Slightly out of order: no time passes.
            Some(previous) => Some((t - previous).max(0)),
            None => None,
        };
        self.last_t = Some(self.last_t.map_or(t, |previous| previous.max(t)));
        let now = self.last_t.unwrap_or(t);
        let Some(dt_ms) = dt_ms else {
            // First sample (or after a gap): the value itself; a high-pass
            // has no change to show yet.
            self.window.clear();
            self.window.push_back((now, x));
            self.x_prev = x;
            self.y = if matches!(spec, FilterSpec::HighPass { .. }) {
                0.0
            } else {
                x
            };
            return self.y;
        };
        let dt = dt_ms as f32 / 1000.0;
        self.y = match spec {
            FilterSpec::LowPass { cutoff_hz } => {
                // Exact first-order response: a sparse stream reads its value.
                let a = 1.0 - (-dt * std::f32::consts::TAU * cutoff_hz).exp();
                self.y + a * (x - self.y)
            }
            FilterSpec::HighPass { cutoff_hz } => {
                let k = (-dt * std::f32::consts::TAU * cutoff_hz).exp();
                k * (self.y + x - self.x_prev)
            }
            FilterSpec::ExponentialAverage { alpha } => self.y + alpha * (x - self.y),
            FilterSpec::Deadband { deadband } => {
                if (x - self.y).abs() > deadband {
                    x
                } else {
                    self.y
                }
            }
            FilterSpec::RateLimit { max_rate_per_sec } => {
                let step = max_rate_per_sec * dt;
                self.y + (x - self.y).clamp(-step, step)
            }
            FilterSpec::TimeAverage { window_ms }
            | FilterSpec::Median { window_ms }
            | FilterSpec::MinMax { window_ms } => {
                self.window.push_back((now, x));
                while self.window.len() > MAX_WINDOW_SAMPLES
                    || self
                        .window
                        .front()
                        .is_some_and(|(at, _)| *at <= now.saturating_sub(window_ms))
                {
                    self.window.pop_front();
                }
                // The newest sample is always in its own window.
                let values = self.window.iter().map(|(_, v)| *v);
                match spec {
                    FilterSpec::TimeAverage { .. } => {
                        values.clone().sum::<f32>() / self.window.len() as f32
                    }
                    FilterSpec::MinMax { .. } => {
                        let (lo, hi) = values
                            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
                                (lo.min(v), hi.max(v))
                            });
                        (lo + hi) / 2.0
                    }
                    _ => {
                        scratch.clear();
                        scratch.extend(values);
                        let mid = scratch.len() / 2;
                        let (_, median, _) = scratch.select_nth_unstable_by(mid, f32::total_cmp);
                        *median
                    }
                }
            }
        };
        self.x_prev = x;
        self.y
    }
}

/// One stream's filter (one data type from one sender), every channel.
#[derive(Clone)]
pub(crate) struct FilterState {
    spec: FilterSpec,
    channels: Vec<Channel>,
    scratch: Vec<f32>,
}

impl FilterState {
    pub(crate) fn new(spec: FilterSpec) -> Self {
        Self {
            spec,
            channels: Vec::new(),
            scratch: Vec::new(),
        }
    }

    /// Filters one row's values into `out` (reused: no allocation once it
    /// has grown). Missing, non-finite and over-range (`skip`) channels pass
    /// through unchanged and leave the channel's filter as it was.
    pub(crate) fn push_into(
        &mut self,
        t: i64,
        values: &[Option<f32>],
        skip: impl Fn(usize) -> bool,
        out: &mut Vec<Option<f32>>,
    ) {
        if self.channels.len() < values.len() {
            self.channels.resize_with(values.len(), Channel::default);
        }
        out.clear();
        for (index, value) in values.iter().enumerate() {
            out.push(match value {
                Some(x) if x.is_finite() && !skip(index) => {
                    Some(self.channels[index].step(self.spec, t, *x, &mut self.scratch))
                }
                other => *other,
            });
        }
    }

    /// A single-channel series (time, value) filtered in place.
    pub(crate) fn filter_series(spec: FilterSpec, samples: &mut [(i64, f32)]) {
        let mut channel = Channel::default();
        let mut scratch = Vec::new();
        for (t, value) in samples.iter_mut() {
            if value.is_finite() {
                *value = channel.step(spec, *t, *value, &mut scratch);
            }
        }
    }
}

// ------------------------------------------------------------------
// Resolution
// ------------------------------------------------------------------

/// The filter each telemetry source is displayed with (sources without a
/// filter are absent). `client` is this device's choice for a data group,
/// `None` for the station's default. Pure: the precedence lives here.
pub(in crate::telemetry_dashboard) fn resolve_filters(
    layout: &DataTabLayout,
    client: impl Fn(&DataTabSpec) -> Option<DataDisplayFilter>,
) -> HashMap<String, FilterSpec> {
    let mut chosen: HashMap<String, Option<FilterSpec>> = HashMap::new();
    let mut station: HashMap<String, Option<FilterSpec>> = HashMap::new();
    for tab in &layout.tabs {
        let client = client(tab);
        for (source, filter) in group_sources(layout, tab) {
            if let Some(client) = client.as_ref() {
                chosen
                    .entry(source.clone())
                    .or_insert_with(|| FilterSpec::from_layout(client));
            }
            station
                .entry(source)
                .or_insert_with(|| filter.and_then(FilterSpec::from_layout));
        }
    }
    for (source, spec) in station {
        chosen.entry(source).or_insert(spec);
    }
    chosen
        .into_iter()
        .filter_map(|(source, spec)| spec.map(|spec| (source, spec)))
        .collect()
}

/// Every source one data group displays, with the station filter that
/// applies to it there (most specific level first).
fn group_sources<'a>(
    layout: &'a DataTabLayout,
    tab: &'a DataTabSpec,
) -> Vec<(String, Option<&'a DataDisplayFilter>)> {
    let mut out = Vec::new();
    let default = layout.default_display_filter.as_ref();
    let add_groups = |out: &mut Vec<(String, Option<&'a DataDisplayFilter>)>,
                      groups: Option<&'a Vec<super::layout::DataChartGroup>>,
                      inherited: Option<&'a DataDisplayFilter>| {
        for group in groups.into_iter().flatten() {
            let group_filter = group.display_filter.as_ref().or(inherited);
            if let Some(data_type) = group.data_type.as_ref() {
                out.push((data_type.clone(), group_filter));
            }
            for series in group.chart_series.iter().flatten() {
                out.push((
                    series.data_type.clone(),
                    series.display_filter.as_ref().or(group_filter),
                ));
            }
        }
    };
    let tab_filter = tab.display_filter.as_ref().or(default);
    match tab.subtabs.as_ref().filter(|subtabs| !subtabs.is_empty()) {
        Some(subtabs) => {
            for sub in subtabs {
                let sub_filter = sub.display_filter.as_ref().or(tab_filter);
                out.push((
                    sub.data_type.clone().unwrap_or_else(|| tab.id.clone()),
                    sub_filter,
                ));
                for item in sub.summary_items.iter().flatten() {
                    out.push((
                        item.data_type.clone(),
                        item.display_filter.as_ref().or(sub_filter),
                    ));
                }
                add_groups(
                    &mut out,
                    sub.chart_groups.as_ref().or(tab.chart_groups.as_ref()),
                    sub_filter,
                );
            }
        }
        None => {
            out.push((tab.id.clone(), tab_filter));
            add_groups(&mut out, tab.chart_groups.as_ref(), tab_filter);
        }
    }
    out.retain(|(source, _)| !source.is_empty());
    out
}

// ------------------------------------------------------------------
// The installed filters and the filtered latest values
// ------------------------------------------------------------------

type Specs = Arc<HashMap<TelemetryTextId, FilterSpec>>;

struct LatestFiltered {
    state: FilterState,
    /// Receipt time of the last row fed; a display reads the filtered
    /// values only while they belong to the row the latest store holds.
    input_ms: i64,
    values: Vec<Option<f32>>,
}

#[derive(Default)]
struct Runtime {
    layout: Option<DataTabLayout>,
    specs: Specs,
    latest: HashMap<(TelemetryTextId, TelemetryTextId), LatestFiltered>,
}

static RUNTIME: Mutex<Option<Runtime>> = Mutex::new(None);
/// Bumped whenever the installed filters change; caches compare it.
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// Any source filtered at all (the live path's only cost otherwise).
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn with_runtime<R>(f: impl FnOnce(&mut Runtime) -> R) -> Option<R> {
    let mut slot = RUNTIME.lock().ok()?;
    Some(f(slot.get_or_insert_with(Runtime::default)))
}

/// Generation of the installed filters (0: never installed).
pub(crate) fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

/// The installed filters by data type.
pub(crate) fn specs() -> Specs {
    with_runtime(|runtime| runtime.specs.clone()).unwrap_or_default()
}

/// The filter a data type is displayed with.
pub(crate) fn spec_for(data_type: &str) -> Option<FilterSpec> {
    if !ACTIVE.load(Ordering::Acquire) {
        return None;
    }
    let id = intern_telemetry_text(data_type);
    with_runtime(|runtime| runtime.specs.get(&id).copied()).flatten()
}

/// Installs the station layout's filters with this device's saved choices.
/// Called when the layout changes; cheap when nothing changed.
pub(in crate::telemetry_dashboard) fn install_layout(layout: &DataTabLayout) {
    let unchanged = with_runtime(|runtime| runtime.layout.as_ref() == Some(layout));
    if unchanged == Some(true) {
        return;
    }
    let _ = with_runtime(|runtime| runtime.layout = Some(layout.clone()));
    reload_client_choices();
}

/// Re-reads this device's choices (Settings → Client → Data) and applies
/// them: changed sources redraw from their history, live, without reload.
pub(in crate::telemetry_dashboard) fn reload_client_choices() {
    let Some(Some(layout)) = with_runtime(|runtime| runtime.layout.clone()) else {
        return;
    };
    let rows = crate::telemetry_dashboard::dashboard_settings::data_filter_rows_for(&layout);
    let resolved = resolve_filters(&layout, |tab| {
        rows.iter()
            .find(|row| row.id == tab.id)
            .and_then(crate::telemetry_dashboard::settings::data_filter_settings::client_filter)
    });
    let specs: HashMap<TelemetryTextId, FilterSpec> = resolved
        .into_iter()
        .map(|(source, spec)| (intern_telemetry_text(&source), spec))
        .collect();
    let changed = with_runtime(|runtime| {
        let changed = changed_types(&runtime.specs, &specs);
        if changed.is_empty() {
            return changed;
        }
        runtime.specs = Arc::new(specs);
        runtime
            .latest
            .retain(|(data_type, _), _| !changed.contains(data_type));
        ACTIVE.store(!runtime.specs.is_empty(), Ordering::Release);
        changed
    })
    .unwrap_or_default();
    if changed.is_empty() {
        return;
    }
    GENERATION.fetch_add(1, Ordering::AcqRel);
    prime_latest(&changed);
    crate::telemetry_dashboard::runtime_pump::mark_live_dashboard_data_dirty();
}

fn changed_types(
    old: &HashMap<TelemetryTextId, FilterSpec>,
    new: &HashMap<TelemetryTextId, FilterSpec>,
) -> HashSet<TelemetryTextId> {
    old.iter()
        .filter(|(id, spec)| new.get(id) != Some(spec))
        .map(|(id, _)| *id)
        .chain(
            new.iter()
                .filter(|(id, spec)| old.get(id) != Some(spec))
                .map(|(id, _)| *id),
        )
        .collect()
}

/// Restarts the changed sources' latest-value filters from the kept chart
/// history, so a readout shows the new filter at once, even with no stream.
fn prime_latest(changed: &HashSet<TelemetryTextId>) {
    let history = super::data_chart::charts_cache_history_rows(changed);
    let mut latest = Vec::new();
    for data_type in changed {
        let name = super::types::resolve_telemetry_text(*data_type);
        for row in super::latest_telemetry_rows_of_type(&name) {
            latest.push(row);
        }
    }
    let newest: HashSet<(TelemetryTextId, TelemetryTextId, i64)> = history
        .iter()
        .rev()
        .fold(HashMap::new(), |mut newest, row| {
            newest
                .entry((row.interned_data_type_id(), row.interned_sender_id()))
                .or_insert(row.received_timestamp_ms);
            newest
        })
        .into_iter()
        .map(|((data_type, sender), at)| (data_type, sender, at))
        .collect();
    // The newest kept row of a stream is the latest row itself: feed that
    // one from the latest store, with its real receipt time.
    let prior = history.iter().filter(|row| {
        !newest.contains(&(
            row.interned_data_type_id(),
            row.interned_sender_id(),
            row.received_timestamp_ms,
        ))
    });
    let _ = with_runtime(|runtime| {
        for row in prior.chain(latest.iter()) {
            feed(runtime, row);
        }
    });
}

fn feed(runtime: &mut Runtime, row: &TelemetryRow) {
    let data_type = row.interned_data_type_id();
    let Some(spec) = runtime.specs.get(&data_type).copied() else {
        return;
    };
    let key = (data_type, row.interned_sender_id());
    let entry = runtime.latest.entry(key).or_insert_with(|| LatestFiltered {
        state: FilterState::new(spec),
        input_ms: 0,
        values: Vec::new(),
    });
    let at = super::telemetry_row_received_ms(row);
    let over_range = row.over_range;
    let over_range_low = row.over_range_low;
    entry.state.push_into(
        at,
        &row.values,
        |channel| {
            super::over_range::OverRange::from_bits(over_range, over_range_low, channel).is_some()
        },
        &mut entry.values,
    );
    entry.input_ms = at;
}

/// Live rows, as the latest store takes them (same order).
pub(in crate::telemetry_dashboard) fn observe_live_rows(rows: &[TelemetryRow]) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let _ = with_runtime(|runtime| {
        for row in rows {
            feed(runtime, row);
        }
    });
}

/// A snapshot replaced the latest store: restart the filters from it.
pub(in crate::telemetry_dashboard) fn reseed_latest(rows: &[TelemetryRow]) {
    let _ = with_runtime(|runtime| {
        runtime.latest.clear();
        if runtime.specs.is_empty() {
            return;
        }
        let mut ordered: Vec<&TelemetryRow> = rows
            .iter()
            .filter(|row| runtime.specs.contains_key(&row.interned_data_type_id()))
            .collect();
        ordered.sort_by_key(|row| super::telemetry_row_received_ms(row));
        for row in ordered {
            feed(runtime, row);
        }
    });
}

/// `row` (the latest row of its stream, from the latest store) as a
/// display shows it: its values filtered when its source has a filter.
/// Unchanged when there is none, or the filter has not seen this row.
pub(crate) fn apply_to_latest(row: &mut TelemetryRow) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let key = (row.interned_data_type_id(), row.interned_sender_id());
    let at = super::telemetry_row_received_ms(row);
    let _ = with_runtime(|runtime| {
        if let Some(filtered) = runtime.latest.get(&key)
            && filtered.input_ms == at
            && filtered.values.len() == row.values.len()
        {
            row.values.clone_from(&filtered.values);
        }
    });
}

/// The latest row of a stream as the Data tab and dashboard show it.
pub(crate) fn display_latest_row(data_type: &str, sender_id: Option<&str>) -> Option<TelemetryRow> {
    let mut row = super::latest_telemetry_row(data_type, sender_id)?;
    apply_to_latest(&mut row);
    Some(row)
}

/// One channel of the latest row as the Data tab and dashboard show it
/// (an over-range channel stays over range).
pub(crate) fn display_reading(
    data_type: &str,
    sender_id: Option<&str>,
    index: usize,
) -> super::over_range::Reading {
    let reading = super::latest_telemetry_reading(data_type, sender_id, index);
    if !matches!(reading, super::over_range::Reading::Value(_)) || spec_for(data_type).is_none() {
        return reading;
    }
    match display_latest_row(data_type, sender_id)
        .and_then(|row| row.values.get(index).copied().flatten())
    {
        Some(value) => super::over_range::Reading::Value(value),
        None => reading,
    }
}

/// A dashboard trend (one channel over the last minute) as displayed.
/// Each continuity segment is filtered on its own.
pub(crate) fn apply_to_trend(data_type: &str, samples: &mut [super::dashboard_history::Sample]) {
    let Some(spec) = spec_for(data_type) else {
        return;
    };
    let mut start = 0;
    while start < samples.len() {
        let segment = samples[start].segment;
        let end = samples[start..]
            .iter()
            .position(|sample| sample.segment != segment)
            .map_or(samples.len(), |offset| start + offset);
        let mut series: Vec<(i64, f32)> = samples[start..end]
            .iter()
            .map(|sample| (sample.time, sample.value))
            .collect();
        FilterState::filter_series(spec, &mut series);
        for (sample, (_, value)) in samples[start..end].iter_mut().zip(series) {
            sample.value = value;
        }
        start = end;
    }
}

/// Serializes tests that install filters (the installed set is global).
#[cfg(test)]
pub(crate) static TEST_GUARD: Mutex<()> = Mutex::new(());

/// Installs these filters as if resolved from a layout.
#[cfg(test)]
pub(crate) fn install_specs_for_tests(specs: &[(&str, FilterSpec)]) {
    let specs: HashMap<TelemetryTextId, FilterSpec> = specs
        .iter()
        .map(|(source, spec)| (intern_telemetry_text(source), *spec))
        .collect();
    let _ = with_runtime(|runtime| {
        ACTIVE.store(!specs.is_empty(), Ordering::Release);
        runtime.specs = Arc::new(specs);
        runtime.latest.clear();
    });
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

#[cfg(test)]
#[path = "display_filter_tests.rs"]
mod tests;
