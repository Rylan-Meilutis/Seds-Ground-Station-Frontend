//! The graph readout of the live data charts: the sample nearest to a place
//! in a chart's window, read from the buckets the chart is drawn from.
//! Read only: a lookup never builds, refits or marks a chart.
use super::*;
use crate::telemetry_dashboard::graph_readout::{
    ReadoutHit, ReadoutRow, duration_text, number_text,
};

/// One line of a live chart, as the chart group draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveReadoutSeries {
    /// The chart cache key (data type, or data type and sender).
    pub chart_key: String,
    pub channel: usize,
    pub label: String,
    /// The station's formatter prefix and suffix (`" psi"`): the unit.
    pub prefix: String,
    pub suffix: String,
    pub color: String,
    /// The series' own vertical scale, or the group's shared one.
    pub scale: (f32, f32),
}

/// A chart group's readout: its lines and where its plot sits in the drawing
/// (the cursor's marker area spans the drawing's full height).
#[derive(Clone, Debug, PartialEq)]
pub struct LiveReadout {
    pub series: Vec<LiveReadoutSeries>,
    pub view_h: f64,
    pub pad_top: f64,
    pub pad_bottom: f64,
}

/// A chart's sample nearest to a window fraction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LiveSample {
    /// Time of the sample's bucket before the chart's newest bucket (ms, ≤ 0).
    pub offset_ms: i64,
    pub value: f32,
    /// The sample's place in the chart window (0 oldest .. 1 newest).
    pub fx: f64,
}

impl CachedChart {
    /// The newest bucket at or before `fx` of the window and the nearest one
    /// after it that holds a reading of `channel`, whichever is nearer.
    /// Over-range buckets are not readings and are skipped.
    pub(crate) fn readout_sample(&self, channel: usize, fx: f64) -> Option<LiveSample> {
        if self.buckets.is_empty() || channel >= self.channel_count || !fx.is_finite() {
            return None;
        }
        let newest = self.newest_bucket_id;
        let span_ms = self
            .prev_span_ms
            .clamp(MIN_SPAN_MS, telemetry_view_window_ms().max(MIN_SPAN_MS));
        let want = span_ms.div_euclid(BUCKET_MS).max(1);
        let start = newest.saturating_sub(want - 1);
        let target = start as f64 + fx.clamp(0.0, 1.0) * want as f64 - 0.5;
        let readable = |b: &Bucket| {
            b.id >= start
                && b.id <= newest
                && b.has.get(channel).copied().unwrap_or(false)
                && b.ovr.get(channel).copied().unwrap_or(0) == 0
                && b.last.get(channel).is_some_and(|v| v.is_finite())
        };
        let split = self.buckets.partition_point(|b| (b.id as f64) < target);
        let before = self
            .buckets
            .range(..split)
            .rev()
            .take_while(|b| b.id >= start)
            .find(|b| readable(b));
        let after = self
            .buckets
            .range(split..)
            .take_while(|b| b.id <= newest)
            .find(|b| readable(b));
        let bucket = match (before, after) {
            (Some(a), Some(b)) => {
                if (b.id as f64 - target) < (target - a.id as f64) {
                    b
                } else {
                    a
                }
            }
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => return None,
        };
        Some(LiveSample {
            offset_ms: (bucket.id - newest).saturating_mul(BUCKET_MS),
            value: bucket.last[channel],
            fx: (bucket.id - start) as f64 / want as f64 + 0.5 / want as f64,
        })
    }
}

/// The nearest sample of each `(chart key, channel)` at a window fraction;
/// `None` for a chart without a reading in its window.
pub(crate) fn charts_cache_readout(series: &[(String, usize)], fx: f64) -> Vec<Option<LiveSample>> {
    CHARTS_CACHE.with(|cache| {
        let Ok(cache) = cache.try_borrow() else {
            return vec![None; series.len()];
        };
        series
            .iter()
            .map(|(key, channel)| {
                cache
                    .charts
                    .get(&ChartSeriesKey::from_query(key))
                    .and_then(|chart| chart.readout_sample(*channel, fx))
            })
            .collect()
    })
}

/// Network time (ms) at the right edge of the newest of these charts' windows: where a chart
/// group's time axis reads 0, so a zoomed view (graph_zoom.rs) keeps its times as samples
/// arrive. `None` before any chart holds a sample.
pub(crate) fn charts_cache_window_end_ms<'a>(
    keys: impl IntoIterator<Item = &'a str>,
) -> Option<i64> {
    CHARTS_CACHE.with(|cache| {
        let cache = cache.try_borrow().ok()?;
        keys.into_iter()
            .filter_map(|key| cache.charts.get(&ChartSeriesKey::from_query(key)))
            .filter(|chart| !chart.buckets.is_empty())
            .map(|chart| chart.newest_bucket_id.saturating_mul(BUCKET_MS))
            .max()
    })
}

impl LiveReadout {
    /// Network time (ms) at the right edge of this group's window.
    pub(crate) fn window_end_ms(&self) -> Option<i64> {
        charts_cache_window_end_ms(self.series.iter().map(|s| s.chart_key.as_str()))
    }

    pub(crate) fn hit(&self, fx: f64) -> Option<ReadoutHit> {
        let keys: Vec<(String, usize)> = self
            .series
            .iter()
            .map(|s| (s.chart_key.clone(), s.channel))
            .collect();
        let samples = charts_cache_readout(&keys, fx);
        self.hit_from(&samples, fx)
    }

    /// The pop-up for samples already looked up (one per series).
    pub(crate) fn hit_from(&self, samples: &[Option<LiveSample>], fx: f64) -> Option<ReadoutHit> {
        let snapped = samples.iter().flatten().min_by(|a, b| {
            (a.fx - fx)
                .abs()
                .partial_cmp(&(b.fx - fx).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })?;
        let x = duration_text(snapped.offset_ms as f64 / 1000.0);
        let inner_h = (self.view_h - self.pad_top - self.pad_bottom).max(1.0);
        let rows = self
            .series
            .iter()
            .zip(samples)
            .filter_map(|(series, sample)| {
                let sample = sample.as_ref()?;
                if (sample.fx - snapped.fx).abs() > 0.04 {
                    return None;
                }
                let (low, high) = series.scale;
                let span = if high > low {
                    f64::from(high - low)
                } else {
                    1.0
                };
                let level = ((f64::from(sample.value) - f64::from(low)) / span).clamp(0.0, 1.0);
                let at = duration_text(sample.offset_ms as f64 / 1000.0);
                Some(ReadoutRow {
                    label: series.label.clone(),
                    value: format!(
                        "{}{}{}",
                        series.prefix,
                        number_text(f64::from(sample.value)),
                        series.suffix
                    ),
                    color: series.color.clone(),
                    fx: sample.fx,
                    fy: (self.pad_top + (1.0 - level) * inner_h) / self.view_h.max(1.0),
                    at: (at != x).then_some(at),
                })
            })
            .collect();
        Some(ReadoutHit {
            x_label: "Time from window end".to_string(),
            x,
            fx: snapped.fx,
            rows,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One second of samples: channel 0 every bucket (value = bucket index),
    /// channel 1 every tenth bucket, and an over-range bucket at index 25.
    fn chart() -> CachedChart {
        let mut chart = CachedChart::new();
        for i in 0..50_i64 {
            let sparse = (i % 10 == 0).then_some(100.0 + i as f32);
            let over_range = if i == 25 { 1 } else { 0 };
            chart.ingest_values(
                100_000 + i * BUCKET_MS,
                &[Some(i as f32), sparse],
                over_range,
                0,
            );
        }
        chart.prev_span_ms = 50 * BUCKET_MS;
        chart
    }

    #[test]
    fn a_live_lookup_snaps_to_the_nearest_bucket_with_a_reading() {
        let chart = chart();
        let newest = chart.readout_sample(0, 1.0).expect("a sample");
        assert_eq!((newest.offset_ms, newest.value), (0, 49.0));
        let oldest = chart.readout_sample(0, 0.0).expect("a sample");
        assert_eq!((oldest.offset_ms, oldest.value), (-49 * BUCKET_MS, 0.0));
        let middle = chart.readout_sample(0, 10.5 / 50.0).expect("a sample");
        assert_eq!(middle.value, 10.0);
        assert!((middle.fx - 10.5 / 50.0).abs() < 1e-9);
        // The over-range bucket is not a reading: its neighbour is shown.
        let over = chart.readout_sample(0, 25.5 / 50.0).expect("a sample");
        assert!(over.value == 24.0 || over.value == 26.0, "{over:?}");
        // A sparse channel shows its own nearest reading.
        let sparse = chart.readout_sample(1, 13.5 / 50.0).expect("a sample");
        assert_eq!((sparse.value, sparse.offset_ms), (110.0, -39 * BUCKET_MS));
        assert_eq!(chart.readout_sample(5, 0.5), None);
    }

    #[test]
    fn a_live_lookup_never_rebuilds_the_chart() {
        let mut chart = chart();
        chart.dirty = false;
        let before = chart.chunks.clone();
        let _ = chart.readout_sample(0, 0.5);
        assert!(!chart.dirty);
        assert!(Rc::ptr_eq(&before, &chart.chunks));
    }

    #[test]
    fn the_live_pop_up_shows_the_station_unit_and_drops_far_series() {
        let readout = LiveReadout {
            series: vec![
                LiveReadoutSeries {
                    chart_key: "A".into(),
                    channel: 0,
                    label: "Tank".into(),
                    prefix: String::new(),
                    suffix: " psi".into(),
                    color: "red".into(),
                    scale: (0.0, 100.0),
                },
                LiveReadoutSeries {
                    chart_key: "B".into(),
                    channel: 0,
                    label: "Far".into(),
                    prefix: String::new(),
                    suffix: String::new(),
                    color: "blue".into(),
                    scale: (0.0, 1.0),
                },
            ],
            view_h: 200.0,
            pad_top: 20.0,
            pad_bottom: 80.0,
        };
        let samples = [
            Some(LiveSample {
                offset_ms: -1240,
                value: 50.0,
                fx: 0.5,
            }),
            Some(LiveSample {
                offset_ms: -40,
                value: 1.0,
                fx: 0.98,
            }),
        ];
        let hit = readout.hit_from(&samples, 0.51).expect("a sample");
        assert_eq!(hit.x, "−1.24 s");
        assert_eq!(hit.x_label, "Time from window end");
        assert_eq!(hit.rows.len(), 1);
        assert_eq!(hit.rows[0].value, "50 psi");
        // Halfway up a plot 100 px tall that starts 20 px down a 200 px drawing.
        assert!((hit.rows[0].fy - 0.35).abs() < 1e-9);
        assert_eq!(readout.hit_from(&[None, None], 0.5), None);
    }
}
