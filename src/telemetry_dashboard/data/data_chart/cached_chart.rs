//! Buckets and one cached chart's ingest and ranges.
use super::*;

#[derive(Clone, Default)]
pub(super) struct Bucket {
    // absolute bucket id (ts_ms / BUCKET_MS)
    pub(super) id: i64,

    pub(super) has: Vec<bool>,
    pub(super) last: Vec<f32>,
    pub(super) min: Vec<f32>,
    pub(super) max: Vec<f32>,
    // ADC over range seen in this bucket: OVR_HIGH / OVR_LOW bits per channel.
    pub(super) ovr: Vec<u8>,
}

pub(super) const OVR_HIGH: u8 = 1;

pub(super) const OVR_LOW: u8 = 2;

impl Bucket {
    pub(super) fn new(id: i64, channels: usize) -> Self {
        Self {
            id,
            has: vec![false; channels],
            last: vec![0.0; channels],
            min: vec![0.0; channels],
            max: vec![0.0; channels],
            ovr: vec![0; channels],
        }
    }

    pub(super) fn merge_ovr(&mut self, other: &Bucket) {
        for (mine, theirs) in self.ovr.iter_mut().zip(&other.ovr) {
            *mine |= *theirs;
        }
    }

    pub(super) fn ensure_channels(&mut self, channels: usize) {
        if self.has.len() >= channels {
            return;
        }
        let add = channels - self.has.len();
        self.has.extend(std::iter::repeat_n(false, add));
        self.last.extend(std::iter::repeat_n(0.0, add));
        self.min.extend(std::iter::repeat_n(0.0, add));
        self.max.extend(std::iter::repeat_n(0.0, add));
        self.ovr.extend(std::iter::repeat_n(0, add));
    }

    pub(super) fn update(&mut self, v: &[Option<f32>], over_range: u32, over_range_low: u32) {
        self.ensure_channels(v.len());
        for ch in 0..v.len() {
            match super::super::over_range::OverRange::from_bits(over_range, over_range_low, ch) {
                Some(super::super::over_range::OverRange::High) => self.ovr[ch] |= OVR_HIGH,
                Some(super::super::over_range::OverRange::Low) => self.ovr[ch] |= OVR_LOW,
                None => {}
            }
        }
        for (ch, val) in v.iter().enumerate() {
            // An over-range value is not a reading, whatever the row carries.
            if super::super::over_range::OverRange::from_bits(over_range, over_range_low, ch)
                .is_some()
            {
                continue;
            }
            if let Some(x) = val {
                if !x.is_finite() {
                    continue;
                }
                if !self.has[ch] {
                    self.has[ch] = true;
                    self.last[ch] = *x;
                    self.min[ch] = *x;
                    self.max[ch] = *x;
                } else {
                    self.last[ch] = *x;
                    self.min[ch] = self.min[ch].min(*x);
                    self.max[ch] = self.max[ch].max(*x);
                }
            }
        }
    }
}

pub(super) struct CachedChart {
    pub(super) accel_filters:
        HashMap<TelemetryTextId, super::super::accel_display_filter::AccelDisplayFilter>,
    /// The display filter's state per sender (docs/backend-api.md, "Data
    /// display filters"); a chart is rebuilt when its filter changes.
    pub(super) display_filters: HashMap<TelemetryTextId, super::super::display_filter::FilterState>,
    pub(super) filter_scratch: Vec<Option<f32>>,
    pub(super) preserve_peaks: bool,
    pub(super) buckets: VecDeque<Bucket>,
    pub(super) newest_bucket_id: i64,
    pub(super) newest_ts: i64,
    pub(super) source_generation: u64,
    pub(super) dirty: bool,
    pub(super) channel_count: usize,

    // cached output
    pub(super) chunks: Rc<Vec<ChartRenderChunk>>,
    pub(super) subset_cache: HashMap<SubsetCacheKey, CachedSubset>,
    pub(super) subset_per_series_cache: HashMap<SubsetCacheKey, CachedSubsetPerSeries>,

    // per-window min/max (raw)
    pub(super) raw_min: f32,
    pub(super) raw_max: f32,

    // per-channel min/max over window
    pub(super) chan_min: Vec<Option<f32>>,
    pub(super) chan_max: Vec<Option<f32>>,

    // displayed (sticky) range
    pub(super) disp_min: f32,
    pub(super) disp_max: f32,

    // displayed span (sticky)
    pub(super) span_min: f32,
    pub(super) prev_span_ms: i64,

    // last size
    pub(super) last_w: f32,
    pub(super) last_h: f32,

    // if true: allow shrink of x-span and y-range until settled
    pub(super) refit_pending: bool,
}

pub(super) fn lod_bucket_ms_for_span(span_ms: i64) -> i64 {
    let levels = [
        (2 * 60_000, BUCKET_MS),
        (5 * 60_000, 50),
        (10 * 60_000, 100),
        (15 * 60_000, 250),
        (18 * 60_000, 250),
        (telemetry_view_window_ms(), 100),
    ];
    for (span_threshold_ms, bucket_ms) in levels {
        if span_ms <= span_threshold_ms {
            return bucket_ms.max(BUCKET_MS);
        }
    }
    BUCKET_MS
}

pub(super) fn render_bucket_ms_for_span(span_ms: i64, plot_width_px: f32) -> i64 {
    let span_bucket_ms = lod_bucket_ms_for_span(span_ms);
    let target_columns = (plot_width_px.max(MIN_RENDER_COLUMNS) / TARGET_PIXELS_PER_SAMPLE)
        .round()
        .max(1.0) as i64;
    let width_bucket_ms =
        ((span_ms.max(BUCKET_MS) + target_columns - 1) / target_columns).max(BUCKET_MS);
    let width_bucket_ms = width_bucket_ms
        .div_euclid(BUCKET_MS)
        .max(1)
        .saturating_mul(BUCKET_MS);
    span_bucket_ms.max(width_bucket_ms)
}

pub(super) fn max_buckets_per_type() -> usize {
    (telemetry_history_retention_ms().max(BUCKET_MS) as usize / BUCKET_MS as usize) + 500
}

impl CachedChart {
    pub(super) fn new() -> Self {
        Self {
            accel_filters: HashMap::new(),
            display_filters: HashMap::new(),
            filter_scratch: Vec::new(),
            preserve_peaks: false,
            buckets: VecDeque::new(),
            newest_bucket_id: 0,
            newest_ts: 0,
            source_generation: 0,
            dirty: true,
            channel_count: 0,
            chunks: Rc::new(Vec::new()),
            subset_cache: HashMap::new(),
            subset_per_series_cache: HashMap::new(),
            raw_min: 0.0,
            raw_max: 1.0,
            chan_min: Vec::new(),
            chan_max: Vec::new(),
            disp_min: 0.0,
            disp_max: 1.0,
            span_min: 0.0,
            prev_span_ms: 0,
            last_w: 0.0,
            last_h: 0.0,
            refit_pending: false,
        }
    }

    #[allow(dead_code)]
    pub(super) fn request_refit(&mut self) {
        self.refit_pending = true;
        self.dirty = true;
    }

    #[cfg(test)]
    pub(super) fn ingest(&mut self, r: &TelemetryRow) {
        self.ingest_filtered(r, None);
    }

    /// One row into the chart, through its display filter when it has one.
    pub(super) fn ingest_filtered(
        &mut self,
        r: &TelemetryRow,
        spec: Option<super::super::display_filter::FilterSpec>,
    ) {
        let screened;
        let (ts, values): (i64, &[Option<f32>]) = if r.data_type == "ACCEL_DATA" {
            self.preserve_peaks = true;
            let filter = self
                .accel_filters
                .entry(r.interned_sender_id())
                .or_default();
            match filter.push(telemetry_row_received_ms(r), r.values.clone()) {
                Some((time, values)) => {
                    screened = values;
                    (time, &screened)
                }
                None => return,
            }
        } else {
            (telemetry_row_received_ms(r), &r.values)
        };
        let Some(spec) = spec else {
            self.ingest_values(ts, values, r.over_range, r.over_range_low);
            return;
        };
        let state = self
            .display_filters
            .entry(r.interned_sender_id())
            .or_insert_with(|| super::super::display_filter::FilterState::new(spec));
        let mut filtered = std::mem::take(&mut self.filter_scratch);
        let (over_range, over_range_low) = (r.over_range, r.over_range_low);
        state.push_into(
            ts,
            values,
            |channel| {
                super::super::over_range::OverRange::from_bits(over_range, over_range_low, channel)
                    .is_some()
            },
            &mut filtered,
        );
        self.ingest_values(ts, &filtered, over_range, over_range_low);
        self.filter_scratch = filtered;
    }

    pub(super) fn ingest_values(
        &mut self,
        ts: i64,
        values: &[Option<f32>],
        over_range: u32,
        over_range_low: u32,
    ) {
        let ch_count = values.len();
        if ch_count > self.channel_count {
            self.ensure_channels(ch_count);
        }
        let bid = ts.div_euclid(BUCKET_MS);

        if self.newest_ts == 0 || ts > self.newest_ts {
            self.newest_ts = ts;
        }
        if self.buckets.is_empty() {
            self.newest_bucket_id = bid;
            self.buckets.push_back(Bucket::new(bid, self.channel_count));
        } else if bid > self.newest_bucket_id {
            // Keep sparse time jumps sparse. Filling every 20 ms bucket before pruning can
            // allocate unbounded memory if a device/backend timestamp jumps far forward.
            self.buckets.push_back(Bucket::new(bid, self.channel_count));
            self.newest_bucket_id = bid;
        }

        // Freeze rule: only allow updating buckets within LIVE_BUCKETS_BACK of newest.
        // This guarantees historical buckets never change.
        let live_min = self.newest_bucket_id.saturating_sub(LIVE_BUCKETS_BACK - 1);

        if bid < live_min {
            // ignore late/out-of-order for stability
            return;
        }

        // find bucket
        if let Some(back) = self.buckets.back_mut() {
            if back.id == bid {
                back.update(values, over_range, over_range_low);
            } else {
                // bid may be within last LIVE_BUCKETS_BACK; scan from back a tiny amount
                for b in self
                    .buckets
                    .iter_mut()
                    .rev()
                    .take(LIVE_BUCKETS_BACK as usize + 2)
                {
                    if b.id == bid {
                        b.update(values, over_range, over_range_low);
                        break;
                    }
                }
            }
        }

        // time prune by the configured retention window using bucket ids
        let oldest_allowed_ts = self
            .newest_ts
            .saturating_sub(telemetry_history_retention_ms());
        let oldest_allowed_bid = oldest_allowed_ts.div_euclid(BUCKET_MS);

        while let Some(front) = self.buckets.front() {
            if front.id < oldest_allowed_bid {
                self.buckets.pop_front();
            } else {
                break;
            }
        }

        while self.buckets.len() > max_buckets_per_type() {
            self.buckets.pop_front();
        }

        self.dirty = true;
    }

    pub(super) fn ensure_channels(&mut self, channels: usize) {
        if self.channel_count >= channels {
            return;
        }
        let add = channels - self.channel_count;
        self.channel_count = channels;
        self.chan_min.extend(std::iter::repeat_n(None, add));
        self.chan_max.extend(std::iter::repeat_n(None, add));
        for b in self.buckets.iter_mut() {
            b.ensure_channels(channels);
        }
        self.dirty = true;
    }

    pub(super) fn stabilize_raw_range(min: &mut f32, max: &mut f32) {
        if !min.is_finite() || !max.is_finite() {
            *min = 0.0;
            *max = 1.0;
            return;
        }
        let range = *max - *min;
        if range.abs() <= y_resolution(*min, *max) {
            let center = *min;
            let pad = if center == 0.0 {
                1e-6
            } else {
                (center.abs() * 0.05).max(Y_MIN_PAD_ABS)
            };
            *min = center - pad;
            *max = center + pad;
        }
    }

    pub(super) fn apply_padding(min: f32, max: f32) -> (f32, f32) {
        let mut lo = min;
        let mut hi = max;
        let r = (hi - lo).abs();
        let pad = (r * Y_PAD_FRAC).max(y_resolution(lo, hi));
        lo -= pad;
        hi += pad;
        (lo, hi)
    }

    pub(super) fn update_display_range(&mut self, raw_min: f32, raw_max: f32) {
        let (raw_min, raw_max) = Self::apply_padding(raw_min, raw_max);

        if !self.disp_min.is_finite()
            || !self.disp_max.is_finite()
            || self.disp_max <= self.disp_min
        {
            self.disp_min = raw_min;
            self.disp_max = raw_max;
            return;
        }

        // expand immediately
        let mut lo = self.disp_min;
        let mut hi = self.disp_max;

        if raw_min < lo {
            lo = raw_min;
        }
        if raw_max > hi {
            hi = raw_max;
        }

        // shrink only during refit
        if self.refit_pending {
            if raw_min > lo {
                lo = lo + (raw_min - lo) * Y_SHRINK_ALPHA;
            }
            if raw_max < hi {
                hi = hi + (raw_max - hi) * Y_SHRINK_ALPHA;
            }
        }

        if hi <= lo {
            hi = lo + y_resolution(lo, hi);
        }

        self.disp_min = lo;
        self.disp_max = hi;
    }

    pub(super) fn view_buckets(
        &self,
        start_bid: i64,
        newest_bid: i64,
        bucket_ms: i64,
    ) -> Vec<Bucket> {
        let effective_bucket_ms = bucket_ms.max(BUCKET_MS);
        let start_ts = start_bid.saturating_mul(BUCKET_MS);
        let newest_ts = newest_bid.saturating_mul(BUCKET_MS);

        if self.preserve_peaks && effective_bucket_ms > BUCKET_MS {
            // Keep first/last and every channel's extrema, in sample order.
            // At most 2 + 2*channels points per render bucket, not an average.
            let mut groups: BTreeMap<i64, Vec<&Bucket>> = BTreeMap::new();
            for bucket in self
                .buckets
                .iter()
                .filter(|b| b.id >= start_bid && b.id <= newest_bid)
            {
                groups
                    .entry(
                        bucket
                            .id
                            .saturating_mul(BUCKET_MS)
                            .div_euclid(effective_bucket_ms),
                    )
                    .or_default()
                    .push(bucket);
            }
            let mut out = Vec::new();
            for (id, group) in groups {
                let mut selected = vec![0, group.len() - 1];
                for ch in 0..self.channel_count {
                    let valid: Vec<_> = group
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| b.has[ch])
                        .collect();
                    if let Some((i, _)) = valid
                        .iter()
                        .min_by(|a, b| a.1.last[ch].total_cmp(&b.1.last[ch]))
                    {
                        selected.push(*i);
                    }
                    if let Some((i, _)) = valid
                        .iter()
                        .max_by(|a, b| a.1.last[ch].total_cmp(&b.1.last[ch]))
                    {
                        selected.push(*i);
                    }
                }
                selected.sort_unstable();
                selected.dedup();
                // Over range anywhere in the group must survive decimation.
                let mut group_ovr = Bucket::new(id, self.channel_count);
                for bucket in &group {
                    group_ovr.merge_ovr(bucket);
                }
                for index in selected {
                    let mut bucket = group[index].clone();
                    bucket.id = id;
                    bucket.merge_ovr(&group_ovr);
                    out.push(bucket);
                }
            }
            return out;
        }

        if effective_bucket_ms <= BUCKET_MS {
            return self
                .buckets
                .iter()
                .filter(|bucket| bucket.id >= start_bid && bucket.id <= newest_bid)
                .cloned()
                .collect();
        }

        let mut out = Vec::new();
        let mut current: Option<Bucket> = None;
        let mut current_id = i64::MIN;

        for bucket in self.buckets.iter() {
            if bucket.id < start_bid || bucket.id > newest_bid {
                continue;
            }

            let bucket_ts = bucket.id.saturating_mul(BUCKET_MS);
            if bucket_ts < start_ts || bucket_ts > newest_ts {
                continue;
            }

            let agg_id = bucket_ts.div_euclid(effective_bucket_ms);
            if current.is_none() || current_id != agg_id {
                if let Some(done) = current.take() {
                    out.push(done);
                }
                current_id = agg_id;
                current = Some(Bucket::new(agg_id, self.channel_count));
            }

            if let Some(agg) = current.as_mut() {
                agg.merge_ovr(bucket);
                for ch in 0..self.channel_count {
                    if !bucket.has[ch] {
                        continue;
                    }
                    let last = bucket.last[ch];
                    let min = bucket.min[ch];
                    let max = bucket.max[ch];
                    if !agg.has[ch] {
                        agg.has[ch] = true;
                        agg.last[ch] = last;
                        agg.min[ch] = min;
                        agg.max[ch] = max;
                    } else {
                        agg.last[ch] = last;
                        agg.min[ch] = agg.min[ch].min(min);
                        agg.max[ch] = agg.max[ch].max(max);
                    }
                }
            }
        }

        if let Some(done) = current.take() {
            out.push(done);
        }

        out
    }
}
