//! Building a cached chart's render chunks and subsets.
use super::*;

impl CachedChart {
    pub(super) fn build_if_needed(&mut self, w: f32, h: f32) {
        let size_changed = (self.last_w - w).abs() > 0.5 || (self.last_h - h).abs() > 0.5;
        if !self.dirty && !size_changed {
            return;
        }
        self.subset_cache.clear();
        self.subset_per_series_cache.clear();
        self.last_w = w;
        self.last_h = h;

        if self.buckets.is_empty() {
            self.chunks = Rc::new(Vec::new());
            self.raw_min = 0.0;
            self.raw_max = 1.0;
            self.chan_min = vec![None; self.channel_count];
            self.chan_max = vec![None; self.channel_count];
            self.disp_min = 0.0;
            self.disp_max = 1.0;
            self.span_min = 0.0;
            self.prev_span_ms = 0;
            self.refit_pending = false;
            self.dirty = false;
            return;
        }

        let newest_bid = self.newest_bucket_id;
        let oldest_bid_available = self.buckets.front().map(|b| b.id).unwrap_or(newest_bid);

        // compute actual available span from buckets (in ms)
        let raw_span_ms = ((newest_bid - oldest_bid_available + 1).max(1)) * BUCKET_MS;

        let view_window_ms = telemetry_view_window_ms().max(MIN_SPAN_MS);
        let desired_span_ms = raw_span_ms.clamp(MIN_SPAN_MS, view_window_ms);

        // expand-only span unless refit
        let prev = self.prev_span_ms;
        let mut span_ms = if prev <= 0 || desired_span_ms > prev {
            desired_span_ms
        } else if self.refit_pending {
            let diff = (prev - desired_span_ms) as f32;
            let step = (diff * X_SHRINK_ALPHA).max(1.0);
            let mut next = (prev as f32 - step).round() as i64;
            next = next.max(desired_span_ms);
            if (next - desired_span_ms).abs() <= X_SHRINK_EPS_MS {
                desired_span_ms
            } else {
                next
            }
        } else {
            prev
        };
        span_ms = span_ms.min(view_window_ms);
        self.prev_span_ms = span_ms;
        let plot_width_px = ((w - CHART_GRID_RIGHT_PAD as f32).max(CHART_GRID_LEFT as f32 + 1.0))
            - CHART_GRID_LEFT as f32;
        let lod_bucket_ms = render_bucket_ms_for_span(span_ms, plot_width_px);

        // Determine how many buckets to render from that span (stable)
        let want_buckets = span_ms.div_euclid(BUCKET_MS).max(1);
        let start_bid = newest_bid.saturating_sub(want_buckets - 1);
        let view_buckets = self.view_buckets(start_bid, newest_bid, lod_bucket_ms);
        let start_view_id = start_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);
        let newest_view_id = newest_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);

        // Build window min/max from buckets in [start_bid, newest_bid]
        let mut chan_min: Vec<Option<f32>> = vec![None; self.channel_count];
        let mut chan_max: Vec<Option<f32>> = vec![None; self.channel_count];
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;

        for b in &view_buckets {
            for ch in 0..self.channel_count {
                if b.has[ch] {
                    let v = b.last[ch];
                    min = min.min(v);
                    max = max.max(v);
                    chan_min[ch] = Some(match chan_min[ch] {
                        Some(m) => m.min(v),
                        None => v,
                    });
                    chan_max[ch] = Some(match chan_max[ch] {
                        Some(m) => m.max(v),
                        None => v,
                    });
                }
            }
        }

        Self::stabilize_raw_range(&mut min, &mut max);
        self.raw_min = min;
        self.raw_max = max;
        self.chan_min = chan_min;
        self.chan_max = chan_max;

        self.update_display_range(self.raw_min, self.raw_max);

        // If refit, clear it when close to target
        if self.refit_pending {
            let span_settled = (self.prev_span_ms - desired_span_ms).abs() <= X_SHRINK_EPS_MS;
            let (pmin, pmax) = Self::apply_padding(self.raw_min, self.raw_max);
            let epsilon = ((pmax - pmin).abs() * 0.001).max(y_resolution(pmin, pmax));
            let y_settled =
                (self.disp_min - pmin).abs() < epsilon && (self.disp_max - pmax).abs() < epsilon;
            if span_settled && y_settled {
                self.refit_pending = false;
            }
        }

        // Viewport mapping (match DataTab geometry)
        let left = CHART_GRID_LEFT as f32;
        let right = (w - CHART_GRID_RIGHT_PAD as f32).max(left + 1.0);
        let top = CHART_GRID_TOP as f32;
        let bottom = (h - CHART_GRID_BOTTOM_PAD as f32).max(top + 1.0);

        let pw = right - left;
        let ph = bottom - top;

        let y_min = self.disp_min;
        let y_max = self.disp_max;
        let map_y = |v: f32| -> f32 { bottom - (v - y_min) / (y_max - y_min) * ph };

        let mut chunks = Vec::new();

        let total = (newest_view_id - start_view_id + 1).max(1) as f32;
        let render_chunk_buckets = (RENDER_CHUNK_MS / lod_bucket_ms).max(1);
        let first_chunk_id = start_view_id.div_euclid(render_chunk_buckets);
        let last_chunk_id = newest_view_id.div_euclid(render_chunk_buckets);
        let mut carry_last_bucket_id_drawn: Vec<Option<i64>> = vec![None; self.channel_count];
        let mut carry_last_value_drawn: Vec<Option<f32>> = vec![None; self.channel_count];

        for chunk_id in first_chunk_id..=last_chunk_id {
            let chunk_start_bid = (chunk_id * render_chunk_buckets).max(start_view_id);
            let chunk_end_bid = ((chunk_id + 1) * render_chunk_buckets - 1).min(newest_view_id);
            let chunk_bucket_count = (chunk_end_bid - chunk_start_bid + 1).max(1);
            let chunk_start_x = left + pw * ((chunk_start_bid - start_view_id) as f32 / total);
            let chunk_end_x = left + pw * ((chunk_end_bid - start_view_id + 1) as f32 / total);
            let chunk_width = (chunk_end_x - chunk_start_x).max(1.0);
            let smooth_chunk = !self.preserve_peaks
                && lod_bucket_ms <= 100
                && should_smooth_chunk(chunk_width, chunk_bucket_count);

            let mut paths = vec![String::new(); self.channel_count];
            let mut gap_paths = vec![String::new(); self.channel_count];
            let mut segment_points: Vec<Vec<(f32, f32)>> = vec![Vec::new(); self.channel_count];
            let mut last_bucket_id_drawn: Vec<Option<i64>> = vec![None; self.channel_count];
            let mut last_point_drawn: Vec<Option<(f32, f32)>> = vec![None; self.channel_count];

            let first = view_buckets.partition_point(|b| b.id < chunk_start_bid);
            let end = view_buckets.partition_point(|b| b.id <= chunk_end_bid);
            let mut ovr_marks = OvrMarks::new(self.channel_count, top, bottom);
            for b in &view_buckets[first..end] {
                let has_any = b.has.iter().any(|v| *v) || b.ovr.iter().any(|f| *f != 0);
                if !has_any {
                    continue;
                }

                let rel_bid = b.id - chunk_start_bid;
                let x = chunk_width * ((rel_bid as f32 + 0.5) / chunk_bucket_count as f32);

                for ch in 0..self.channel_count {
                    if b.ovr[ch] != 0 {
                        let mut line = LineState {
                            paths: &mut paths,
                            segment_points: &mut segment_points,
                            last_bucket_id_drawn: &mut last_bucket_id_drawn,
                            last_point_drawn: &mut last_point_drawn,
                            carry_last_bucket_id_drawn: &mut carry_last_bucket_id_drawn,
                            carry_last_value_drawn: &mut carry_last_value_drawn,
                        };
                        line.break_for_over_range(ch, smooth_chunk);
                        ovr_marks.mark(ch, rel_bid, chunk_bucket_count, chunk_width, b.ovr[ch]);
                    }
                    if !b.has[ch] {
                        continue;
                    }
                    if b.ovr[ch] == 0 {
                        ovr_marks.close(ch);
                    }
                    let v = b.last[ch];
                    let y = map_y(v);
                    let prev_bid = last_bucket_id_drawn[ch].or(carry_last_bucket_id_drawn[ch]);
                    if let Some(prev_bid) = prev_bid {
                        let prev_point = last_point_drawn[ch].or_else(|| {
                            carry_last_value_drawn[ch].map(|prev_value| {
                                (
                                    chunk_local_x(
                                        prev_bid,
                                        chunk_start_bid,
                                        chunk_bucket_count,
                                        chunk_width,
                                    ),
                                    map_y(prev_value),
                                )
                            })
                        });
                        bridge_or_mark_gap(
                            &mut paths,
                            &mut gap_paths,
                            &mut segment_points,
                            ch,
                            prev_bid,
                            b.id,
                            prev_point,
                            (x, y),
                            smooth_chunk,
                        );
                    }

                    push_segment_point(&mut segment_points[ch], x, y);
                    last_bucket_id_drawn[ch] = Some(b.id);
                    last_point_drawn[ch] = Some((x, y));
                    carry_last_value_drawn[ch] = Some(v);
                }
            }

            for ch in 0..self.channel_count {
                flush_smoothed_segment(&mut paths[ch], &segment_points[ch], smooth_chunk);
            }

            let (ovr_paths, ovr_band) = ovr_marks.finish();
            if paths.iter().all(|p| p.is_empty())
                && gap_paths.iter().all(|p| p.is_empty())
                && ovr_band.is_empty()
            {
                continue;
            }

            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            chunk_id.hash(&mut hasher);
            paths.hash(&mut hasher);
            gap_paths.hash(&mut hasher);
            ovr_paths.hash(&mut hasher);
            ovr_band.hash(&mut hasher);

            chunks.push(ChartRenderChunk {
                id: chunk_id,
                x: chunk_start_x as f64,
                width: chunk_width as f64,
                right: chunk_end_x as f64,
                paths,
                gap_paths,
                ovr_paths,
                ovr_band,
                signature: hasher.finish(),
                live: chunk_id == last_chunk_id,
            });

            carry_last_bucket_id_drawn = last_bucket_id_drawn;
        }

        self.chunks = Rc::new(chunks);

        self.span_min = span_ms as f32 / 60_000.0;
        self.dirty = false;
    }
}

impl CachedChart {
    pub(super) fn build_subset(
        &mut self,
        channels: &[usize],
        w: f32,
        h: f32,
    ) -> (Rc<Vec<ChartRenderChunk>>, f32, f32, f32) {
        self.build_if_needed(w, h);

        if self.buckets.is_empty() || channels.is_empty() {
            return (Rc::new(Vec::new()), 0.0, 1.0, 0.0);
        }

        let valid_channels = self.normalize_channels(channels);
        if valid_channels.is_empty() {
            return (Rc::new(Vec::new()), 0.0, 1.0, 0.0);
        }

        let cache_key = SubsetCacheKey::new(&valid_channels, w, h);
        if let Some(cached) = self.subset_cache.get(&cache_key) {
            return (
                cached.chunks.clone(),
                cached.y_min,
                cached.y_max,
                cached.span_min,
            );
        }

        let newest_bid = self.newest_bucket_id;
        let span_ms = self
            .prev_span_ms
            .clamp(MIN_SPAN_MS, telemetry_view_window_ms().max(MIN_SPAN_MS));
        let left = CHART_GRID_LEFT as f32;
        let right = (w - CHART_GRID_RIGHT_PAD as f32).max(left + 1.0);
        let top = CHART_GRID_TOP as f32;
        let bottom = (h - CHART_GRID_BOTTOM_PAD as f32).max(top + 1.0);
        let pw = right - left;
        let ph = bottom - top;
        let lod_bucket_ms = render_bucket_ms_for_span(span_ms, pw);
        let want_buckets = span_ms.div_euclid(BUCKET_MS).max(1);
        let start_bid = newest_bid.saturating_sub(want_buckets - 1);
        let view_buckets = self.view_buckets(start_bid, newest_bid, lod_bucket_ms);
        let start_view_id = start_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);
        let newest_view_id = newest_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);

        let mut raw_min = f32::INFINITY;
        let mut raw_max = f32::NEG_INFINITY;
        for b in &view_buckets {
            for &ch in &valid_channels {
                if b.has[ch] {
                    let v = b.last[ch];
                    raw_min = raw_min.min(v);
                    raw_max = raw_max.max(v);
                }
            }
        }

        Self::stabilize_raw_range(&mut raw_min, &mut raw_max);
        let (y_min, y_max) = Self::apply_padding(raw_min, raw_max);
        let map_y = |v: f32| -> f32 { bottom - (v - y_min) / (y_max - y_min) * ph };

        let total = (newest_view_id - start_view_id + 1).max(1) as f32;
        let render_chunk_buckets = (RENDER_CHUNK_MS / lod_bucket_ms).max(1);
        let first_chunk_id = start_view_id.div_euclid(render_chunk_buckets);
        let last_chunk_id = newest_view_id.div_euclid(render_chunk_buckets);
        let mut chunks = Vec::new();
        let mut carry_last_bucket_id_drawn: Vec<Option<i64>> = vec![None; valid_channels.len()];
        let mut carry_last_value_drawn: Vec<Option<f32>> = vec![None; valid_channels.len()];

        for chunk_id in first_chunk_id..=last_chunk_id {
            let chunk_start_bid = (chunk_id * render_chunk_buckets).max(start_view_id);
            let chunk_end_bid = ((chunk_id + 1) * render_chunk_buckets - 1).min(newest_view_id);
            let chunk_bucket_count = (chunk_end_bid - chunk_start_bid + 1).max(1);
            let chunk_start_x = left + pw * ((chunk_start_bid - start_view_id) as f32 / total);
            let chunk_end_x = left + pw * ((chunk_end_bid - start_view_id + 1) as f32 / total);
            let chunk_width = (chunk_end_x - chunk_start_x).max(1.0);
            let smooth_chunk = !self.preserve_peaks
                && lod_bucket_ms <= 100
                && should_smooth_chunk(chunk_width, chunk_bucket_count);

            let mut paths = vec![String::new(); valid_channels.len()];
            let mut gap_paths = vec![String::new(); valid_channels.len()];
            let mut segment_points: Vec<Vec<(f32, f32)>> = vec![Vec::new(); valid_channels.len()];
            let mut last_bucket_id_drawn: Vec<Option<i64>> = vec![None; valid_channels.len()];
            let mut last_point_drawn: Vec<Option<(f32, f32)>> = vec![None; valid_channels.len()];

            let first = view_buckets.partition_point(|b| b.id < chunk_start_bid);
            let end = view_buckets.partition_point(|b| b.id <= chunk_end_bid);
            let mut ovr_marks = OvrMarks::new(valid_channels.len(), top, bottom);
            for b in &view_buckets[first..end] {
                let rel_bid = b.id - chunk_start_bid;
                let x = chunk_width * ((rel_bid as f32 + 0.5) / chunk_bucket_count as f32);

                for (group_idx, &ch) in valid_channels.iter().enumerate() {
                    if b.ovr[ch] != 0 {
                        let mut line = LineState {
                            paths: &mut paths,
                            segment_points: &mut segment_points,
                            last_bucket_id_drawn: &mut last_bucket_id_drawn,
                            last_point_drawn: &mut last_point_drawn,
                            carry_last_bucket_id_drawn: &mut carry_last_bucket_id_drawn,
                            carry_last_value_drawn: &mut carry_last_value_drawn,
                        };
                        line.break_for_over_range(group_idx, smooth_chunk);
                        ovr_marks.mark(
                            group_idx,
                            rel_bid,
                            chunk_bucket_count,
                            chunk_width,
                            b.ovr[ch],
                        );
                    }
                    if !b.has[ch] {
                        continue;
                    }
                    if b.ovr[ch] == 0 {
                        ovr_marks.close(group_idx);
                    }
                    let v = b.last[ch];
                    let y = map_y(v);
                    let prev_bid =
                        last_bucket_id_drawn[group_idx].or(carry_last_bucket_id_drawn[group_idx]);
                    if let Some(prev_bid) = prev_bid {
                        let prev_point = last_point_drawn[group_idx].or_else(|| {
                            carry_last_value_drawn[group_idx].map(|prev_value| {
                                (
                                    chunk_local_x(
                                        prev_bid,
                                        chunk_start_bid,
                                        chunk_bucket_count,
                                        chunk_width,
                                    ),
                                    map_y(prev_value),
                                )
                            })
                        });
                        bridge_or_mark_gap(
                            &mut paths,
                            &mut gap_paths,
                            &mut segment_points,
                            group_idx,
                            prev_bid,
                            b.id,
                            prev_point,
                            (x, y),
                            smooth_chunk,
                        );
                    }

                    push_segment_point(&mut segment_points[group_idx], x, y);
                    last_bucket_id_drawn[group_idx] = Some(b.id);
                    last_point_drawn[group_idx] = Some((x, y));
                    carry_last_value_drawn[group_idx] = Some(v);
                }
            }

            for group_idx in 0..valid_channels.len() {
                flush_smoothed_segment(
                    &mut paths[group_idx],
                    &segment_points[group_idx],
                    smooth_chunk,
                );
            }

            let (ovr_paths, ovr_band) = ovr_marks.finish();
            if paths.iter().all(|p| p.is_empty())
                && gap_paths.iter().all(|p| p.is_empty())
                && ovr_band.is_empty()
            {
                continue;
            }

            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            chunk_id.hash(&mut hasher);
            valid_channels.hash(&mut hasher);
            paths.hash(&mut hasher);
            gap_paths.hash(&mut hasher);
            ovr_paths.hash(&mut hasher);
            ovr_band.hash(&mut hasher);

            chunks.push(ChartRenderChunk {
                id: chunk_id,
                x: chunk_start_x as f64,
                width: chunk_width as f64,
                right: chunk_end_x as f64,
                paths,
                gap_paths,
                ovr_paths,
                ovr_band,
                signature: hasher.finish(),
                live: chunk_id == last_chunk_id,
            });

            carry_last_bucket_id_drawn = last_bucket_id_drawn;
        }

        let cached = CachedSubset {
            chunks: Rc::new(chunks),
            y_min,
            y_max,
            span_min: self.span_min,
        };
        let result = (
            cached.chunks.clone(),
            cached.y_min,
            cached.y_max,
            cached.span_min,
        );
        self.subset_cache.insert(cache_key, cached);
        result
    }

    #[allow(dead_code)]
    pub(super) fn build_subset_per_series(
        &mut self,
        channels: &[usize],
        w: f32,
        h: f32,
    ) -> PerSeriesChartCacheResult {
        self.build_subset_per_series_with_grid(
            channels,
            w,
            h,
            CHART_GRID_LEFT as f32,
            CHART_GRID_RIGHT_PAD as f32,
            CHART_GRID_TOP as f32,
            CHART_GRID_BOTTOM_PAD as f32,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_subset_per_series_with_grid(
        &mut self,
        channels: &[usize],
        w: f32,
        h: f32,
        grid_left: f32,
        grid_right_pad: f32,
        grid_top: f32,
        grid_bottom_pad: f32,
    ) -> PerSeriesChartCacheResult {
        self.build_if_needed(w, h);

        if self.buckets.is_empty() || channels.is_empty() {
            return (Rc::new(Vec::new()), Rc::new(Vec::new()), 0.0);
        }

        let valid_channels = self.normalize_channels(channels);
        if valid_channels.is_empty() {
            return (Rc::new(Vec::new()), Rc::new(Vec::new()), 0.0);
        }

        let cache_key = SubsetCacheKey::new_with_grid(
            &valid_channels,
            w,
            h,
            grid_left,
            grid_right_pad,
            grid_top,
            grid_bottom_pad,
        );
        if let Some(cached) = self.subset_per_series_cache.get(&cache_key) {
            return (
                cached.chunks.clone(),
                cached.series_scales.clone(),
                cached.span_min,
            );
        }

        let newest_bid = self.newest_bucket_id;
        let span_ms = self
            .prev_span_ms
            .clamp(MIN_SPAN_MS, telemetry_view_window_ms().max(MIN_SPAN_MS));
        let left = grid_left.max(0.0);
        let right = (w - grid_right_pad.max(0.0)).max(left + 1.0);
        let top = grid_top.max(0.0);
        let bottom = (h - grid_bottom_pad.max(0.0)).max(top + 1.0);
        let pw = right - left;
        let ph = bottom - top;
        let lod_bucket_ms = render_bucket_ms_for_span(span_ms, pw);
        let want_buckets = span_ms.div_euclid(BUCKET_MS).max(1);
        let start_bid = newest_bid.saturating_sub(want_buckets - 1);
        let view_buckets = self.view_buckets(start_bid, newest_bid, lod_bucket_ms);
        let start_view_id = start_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);
        let newest_view_id = newest_bid
            .saturating_mul(BUCKET_MS)
            .div_euclid(lod_bucket_ms);

        let mut raw_min = f32::INFINITY;
        let mut raw_max = f32::NEG_INFINITY;
        let mut channel_ranges: Vec<Option<(f32, f32)>> = vec![None; valid_channels.len()];

        for b in &view_buckets {
            for (group_idx, &ch) in valid_channels.iter().enumerate() {
                if !b.has[ch] {
                    continue;
                }
                let v = b.last[ch];
                raw_min = raw_min.min(v);
                raw_max = raw_max.max(v);
                channel_ranges[group_idx] = Some(match channel_ranges[group_idx] {
                    Some((min, max)) => (min.min(v), max.max(v)),
                    None => (v, v),
                });
            }
        }

        Self::stabilize_raw_range(&mut raw_min, &mut raw_max);
        let (global_min, global_max) = Self::apply_padding(raw_min, raw_max);
        let zero_ratio = zero_anchor_ratio(global_min, global_max);
        let series_scales: Vec<Option<(f32, f32)>> = channel_ranges
            .iter()
            .map(|range| range.map(|(min, max)| anchored_series_range(min, max, zero_ratio)))
            .collect();

        let total = (newest_view_id - start_view_id + 1).max(1) as f32;
        let render_chunk_buckets = (RENDER_CHUNK_MS / lod_bucket_ms).max(1);
        let first_chunk_id = start_view_id.div_euclid(render_chunk_buckets);
        let last_chunk_id = newest_view_id.div_euclid(render_chunk_buckets);
        let mut chunks = Vec::new();
        let mut carry_last_bucket_id_drawn: Vec<Option<i64>> = vec![None; valid_channels.len()];
        let mut carry_last_value_drawn: Vec<Option<f32>> = vec![None; valid_channels.len()];

        for chunk_id in first_chunk_id..=last_chunk_id {
            let chunk_start_bid = (chunk_id * render_chunk_buckets).max(start_view_id);
            let chunk_end_bid = ((chunk_id + 1) * render_chunk_buckets - 1).min(newest_view_id);
            let chunk_bucket_count = (chunk_end_bid - chunk_start_bid + 1).max(1);
            let chunk_start_x = left + pw * ((chunk_start_bid - start_view_id) as f32 / total);
            let chunk_end_x = left + pw * ((chunk_end_bid - start_view_id + 1) as f32 / total);
            let chunk_width = (chunk_end_x - chunk_start_x).max(1.0);
            let smooth_chunk = !self.preserve_peaks
                && lod_bucket_ms <= 100
                && should_smooth_chunk(chunk_width, chunk_bucket_count);

            let mut paths = vec![String::new(); valid_channels.len()];
            let mut gap_paths = vec![String::new(); valid_channels.len()];
            let mut segment_points: Vec<Vec<(f32, f32)>> = vec![Vec::new(); valid_channels.len()];
            let mut last_bucket_id_drawn: Vec<Option<i64>> = vec![None; valid_channels.len()];
            let mut last_point_drawn: Vec<Option<(f32, f32)>> = vec![None; valid_channels.len()];

            let first = view_buckets.partition_point(|b| b.id < chunk_start_bid);
            let end = view_buckets.partition_point(|b| b.id <= chunk_end_bid);
            let mut ovr_marks = OvrMarks::new(valid_channels.len(), top, bottom);
            for b in &view_buckets[first..end] {
                let rel_bid = b.id - chunk_start_bid;
                let x = chunk_width * ((rel_bid as f32 + 0.5) / chunk_bucket_count as f32);

                for (group_idx, &ch) in valid_channels.iter().enumerate() {
                    if b.ovr[ch] != 0 {
                        let mut line = LineState {
                            paths: &mut paths,
                            segment_points: &mut segment_points,
                            last_bucket_id_drawn: &mut last_bucket_id_drawn,
                            last_point_drawn: &mut last_point_drawn,
                            carry_last_bucket_id_drawn: &mut carry_last_bucket_id_drawn,
                            carry_last_value_drawn: &mut carry_last_value_drawn,
                        };
                        line.break_for_over_range(group_idx, smooth_chunk);
                        ovr_marks.mark(
                            group_idx,
                            rel_bid,
                            chunk_bucket_count,
                            chunk_width,
                            b.ovr[ch],
                        );
                    }
                    if !b.has[ch] {
                        continue;
                    }
                    if b.ovr[ch] == 0 {
                        ovr_marks.close(group_idx);
                    }
                    let v = b.last[ch];
                    let (series_min, series_max) =
                        series_scales[group_idx].unwrap_or((global_min, global_max));
                    let y = bottom - (v - series_min) / (series_max - series_min) * ph;
                    let prev_bid =
                        last_bucket_id_drawn[group_idx].or(carry_last_bucket_id_drawn[group_idx]);
                    if let Some(prev_bid) = prev_bid {
                        let prev_point = last_point_drawn[group_idx].or_else(|| {
                            carry_last_value_drawn[group_idx].map(|prev_value| {
                                (
                                    chunk_local_x(
                                        prev_bid,
                                        chunk_start_bid,
                                        chunk_bucket_count,
                                        chunk_width,
                                    ),
                                    bottom
                                        - (prev_value - series_min) / (series_max - series_min)
                                            * ph,
                                )
                            })
                        });
                        bridge_or_mark_gap(
                            &mut paths,
                            &mut gap_paths,
                            &mut segment_points,
                            group_idx,
                            prev_bid,
                            b.id,
                            prev_point,
                            (x, y),
                            smooth_chunk,
                        );
                    }

                    push_segment_point(&mut segment_points[group_idx], x, y);
                    last_bucket_id_drawn[group_idx] = Some(b.id);
                    last_point_drawn[group_idx] = Some((x, y));
                    carry_last_value_drawn[group_idx] = Some(v);
                }
            }

            for group_idx in 0..valid_channels.len() {
                flush_smoothed_segment(
                    &mut paths[group_idx],
                    &segment_points[group_idx],
                    smooth_chunk,
                );
            }

            let (ovr_paths, ovr_band) = ovr_marks.finish();
            if paths.iter().all(|p| p.is_empty())
                && gap_paths.iter().all(|p| p.is_empty())
                && ovr_band.is_empty()
            {
                continue;
            }

            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            chunk_id.hash(&mut hasher);
            valid_channels.hash(&mut hasher);
            paths.hash(&mut hasher);
            gap_paths.hash(&mut hasher);
            ovr_paths.hash(&mut hasher);
            ovr_band.hash(&mut hasher);

            chunks.push(ChartRenderChunk {
                id: chunk_id,
                x: chunk_start_x as f64,
                width: chunk_width as f64,
                right: chunk_end_x as f64,
                paths,
                gap_paths,
                ovr_paths,
                ovr_band,
                signature: hasher.finish(),
                live: chunk_id == last_chunk_id,
            });

            carry_last_bucket_id_drawn = last_bucket_id_drawn;
        }

        let cached = CachedSubsetPerSeries {
            chunks: Rc::new(chunks),
            series_scales: Rc::new(series_scales),
            span_min: self.span_min,
        };
        let result = (
            cached.chunks.clone(),
            cached.series_scales.clone(),
            cached.span_min,
        );
        self.subset_per_series_cache.insert(cache_key, cached);
        result
    }

    pub(super) fn normalize_channels(&self, channels: &[usize]) -> Vec<usize> {
        channels
            .iter()
            .copied()
            .filter(|idx| *idx < self.channel_count)
            .collect()
    }
}
