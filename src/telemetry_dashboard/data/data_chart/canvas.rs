//! Render chunks, over-range marks and canvas payloads.
use super::*;

pub(super) static NEXT_CANVAS_ID: AtomicU64 = AtomicU64::new(1);

pub(super) static CHART_CANVAS_RENDERER_INSTALLED: AtomicBool = AtomicBool::new(false);

pub(super) static CHART_CANVAS_RENDERER_BOOTSTRAP: OnceLock<String> = OnceLock::new();

pub(super) static INTERPOLATED_GAP_THRESHOLD_MS: AtomicU64 = AtomicU64::new(HISTORY_MS as u64);

pub fn set_interpolated_gap_threshold_ms(value_ms: u64) {
    INTERPOLATED_GAP_THRESHOLD_MS.store(value_ms.clamp(0, HISTORY_MS as u64), Ordering::Relaxed);
}

pub(super) fn should_smooth_chunk(chunk_width: f32, chunk_bucket_count: i64) -> bool {
    if chunk_width < 220.0 {
        return false;
    }

    let estimated_visible_points = (chunk_width / TARGET_PIXELS_PER_SAMPLE).ceil() as i64;
    chunk_bucket_count <= SMOOTHING_MAX_POINTS_PER_SEGMENT as i64
        || estimated_visible_points <= SMOOTHING_MAX_POINTS_PER_SEGMENT as i64
}

pub(super) fn flush_smoothed_segment(path: &mut String, points: &[(f32, f32)], smooth: bool) {
    flush_curve_segment_with_limit(path, points, smooth, SMOOTHING_MAX_POINTS_PER_SEGMENT);
}

pub(super) fn push_segment_point(points: &mut Vec<(f32, f32)>, x: f32, y: f32) {
    push_curve_point_with_delta(points, x, y, CURVE_MIN_DELTA_PX);
}

pub(super) fn chunk_local_x(
    bucket_id: i64,
    chunk_start_bid: i64,
    chunk_bucket_count: i64,
    chunk_width: f32,
) -> f32 {
    chunk_width * (((bucket_id - chunk_start_bid) as f32 + 0.5) / chunk_bucket_count as f32)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn bridge_or_mark_gap(
    _paths: &mut [String],
    _gap_paths: &mut [String],
    segment_points: &mut [Vec<(f32, f32)>],
    idx: usize,
    prev_bid: i64,
    current_bid: i64,
    prev_point: Option<(f32, f32)>,
    _current_point: (f32, f32),
    _smooth_chunk: bool,
) {
    if segment_points[idx].is_empty()
        && let Some((prev_x, prev_y)) = prev_point
    {
        push_segment_point(&mut segment_points[idx], prev_x, prev_y);
    }

    let gap_buckets = current_bid - prev_bid;
    if gap_buckets <= 1 {
        return;
    }
    let gap_ms = (gap_buckets as u64).saturating_mul(BUCKET_MS as u64);
    if gap_ms <= INTERPOLATED_GAP_THRESHOLD_MS.load(Ordering::Relaxed) {}
}

#[derive(Clone, PartialEq, Serialize)]
pub struct ChartRenderChunk {
    pub id: i64,
    pub x: f64,
    pub width: f64,
    pub right: f64,
    pub paths: Vec<String>,
    pub gap_paths: Vec<String>,
    /// Per series: filled ticks at the plot's top (high) or bottom (low)
    /// edge where the channel was ADC over range. Chunk-local x.
    pub ovr_paths: Vec<String>,
    /// Shaded over-range spans across the plot height, any series.
    pub ovr_band: String,
    pub signature: u64,
    pub live: bool,
}

/// The line drawing state of a chunk's series, so an over-range bucket can
/// end the line: the plot must show a gap there, never bridge the last valid
/// sample to the next one.
pub(super) struct LineState<'a> {
    pub(super) paths: &'a mut [String],
    pub(super) segment_points: &'a mut [Vec<(f32, f32)>],
    pub(super) last_bucket_id_drawn: &'a mut [Option<i64>],
    pub(super) last_point_drawn: &'a mut [Option<(f32, f32)>],
    pub(super) carry_last_bucket_id_drawn: &'a mut [Option<i64>],
    pub(super) carry_last_value_drawn: &'a mut [Option<f32>],
}

impl LineState<'_> {
    pub(super) fn break_for_over_range(&mut self, series: usize, smooth: bool) {
        flush_smoothed_segment(
            &mut self.paths[series],
            &self.segment_points[series],
            smooth,
        );
        self.segment_points[series].clear();
        self.last_bucket_id_drawn[series] = None;
        self.last_point_drawn[series] = None;
        self.carry_last_bucket_id_drawn[series] = None;
        self.carry_last_value_drawn[series] = None;
    }
}

pub(super) const OVR_TICK_PX: f32 = 6.0;

pub(super) const OVR_MIN_WIDTH_PX: f32 = 2.0;

/// Builds a chunk's over-range ticks (per series) and band, merging adjacent
/// buckets into one span.
pub(super) struct OvrMarks {
    pub(super) top: f32,
    pub(super) bottom: f32,
    pub(super) ticks: Vec<String>,
    pub(super) open: Vec<Option<(f32, f32, u8)>>,
    pub(super) band: String,
    pub(super) band_open: Option<(f32, f32)>,
}

pub(super) fn push_rect(path: &mut String, x0: f32, x1: f32, y0: f32, y1: f32) {
    path.push_str(&format!(
        "M {x0:.2} {y0:.2} L {x1:.2} {y0:.2} L {x1:.2} {y1:.2} L {x0:.2} {y1:.2} L {x0:.2} {y0:.2} "
    ));
}

impl OvrMarks {
    pub(super) fn new(series: usize, top: f32, bottom: f32) -> Self {
        Self {
            top,
            bottom,
            ticks: vec![String::new(); series],
            open: vec![None; series],
            band: String::new(),
            band_open: None,
        }
    }

    pub(super) fn mark(
        &mut self,
        series: usize,
        rel_bid: i64,
        bucket_count: i64,
        chunk_width: f32,
        flags: u8,
    ) {
        let count = bucket_count.max(1) as f32;
        let mut x0 = chunk_width * (rel_bid as f32 / count);
        let mut x1 = chunk_width * ((rel_bid + 1) as f32 / count);
        if x1 - x0 < OVR_MIN_WIDTH_PX {
            let mid = (x0 + x1) * 0.5;
            x0 = mid - OVR_MIN_WIDTH_PX * 0.5;
            x1 = mid + OVR_MIN_WIDTH_PX * 0.5;
        }
        match &mut self.open[series] {
            // Rows between over-range buckets leave empty buckets; the span
            // stays open until the series draws a valid sample again.
            Some((_, end, open_flags)) if *open_flags == flags => *end = end.max(x1),
            open => {
                let previous = open.replace((x0, x1, flags));
                if let Some(span) = previous {
                    self.flush_tick(series, span);
                }
            }
        }
        match &mut self.band_open {
            Some((_, end)) => *end = end.max(x1),
            open => {
                if let Some((a, b)) = open.replace((x0, x1)) {
                    push_rect(&mut self.band, a, b, self.top, self.bottom);
                }
            }
        }
    }

    /// The series drew a valid sample: its over-range span (and the band,
    /// once no series is over range) ends here.
    pub(super) fn close(&mut self, series: usize) {
        if let Some(span) = self.open[series].take() {
            self.flush_tick(series, span);
        }
        if self.open.iter().all(Option::is_none)
            && let Some((a, b)) = self.band_open.take()
        {
            push_rect(&mut self.band, a, b, self.top, self.bottom);
        }
    }

    pub(super) fn flush_tick(&mut self, series: usize, (x0, x1, flags): (f32, f32, u8)) {
        let (top, bottom) = (self.top, self.bottom);
        if flags & OVR_HIGH != 0 {
            push_rect(&mut self.ticks[series], x0, x1, top, top + OVR_TICK_PX);
        }
        if flags & OVR_LOW != 0 {
            push_rect(
                &mut self.ticks[series],
                x0,
                x1,
                bottom - OVR_TICK_PX,
                bottom,
            );
        }
    }

    pub(super) fn finish(mut self) -> (Vec<String>, String) {
        for series in 0..self.open.len() {
            if let Some(span) = self.open[series].take() {
                self.flush_tick(series, span);
            }
        }
        if let Some((a, b)) = self.band_open.take() {
            push_rect(&mut self.band, a, b, self.top, self.bottom);
        }
        (self.ticks, self.band)
    }
}

pub(super) type ChartChunkList = Rc<Vec<ChartRenderChunk>>;

pub(super) type SeriesScaleRange = Option<(f32, f32)>;

pub(super) type SeriesScaleList = Rc<Vec<SeriesScaleRange>>;

pub(super) type PerSeriesChartCacheResult = (ChartChunkList, SeriesScaleList, f32);

#[derive(Serialize)]
pub(super) struct CanvasChartPayload<'a> {
    pub(super) view_w: f64,
    pub(super) view_h: f64,
    pub(super) chunks: &'a [ChartRenderChunk],
    pub(super) combined_paths: Vec<String>,
    pub(super) ovr_marks: Vec<String>,
    pub(super) ovr_band: String,
    pub(super) colors: Vec<&'static str>,
    pub(super) grid_left: Option<f64>,
    pub(super) grid_right: Option<f64>,
    pub(super) grid_top: Option<f64>,
    pub(super) grid_bottom: Option<f64>,
    pub(super) signature: u64,
}

pub(super) fn first_path_move_x(path: &str) -> Option<f64> {
    let mut tokens = path.split_ascii_whitespace();
    while let Some(token) = tokens.next() {
        if token == "M" {
            return tokens.next()?.parse::<f64>().ok();
        }
    }
    None
}

pub(super) fn append_translated_path(
    target: &mut String,
    path: &str,
    offset_x: f64,
    continue_from_previous: bool,
) -> bool {
    let mut tokens = path.split_ascii_whitespace().peekable();
    let mut mode = "";
    let mut first_move = true;
    let mut wrote_any = false;

    while let Some(token) = tokens.next() {
        match token {
            "M" | "L" | "Q" => {
                mode = token;
            }
            _ => match mode {
                "M" | "L" => {
                    let Ok(x) = token.parse::<f64>() else {
                        break;
                    };
                    let Some(y_token) = tokens.next() else {
                        break;
                    };
                    let Ok(y) = y_token.parse::<f64>() else {
                        break;
                    };
                    let command = if mode == "M" && first_move && continue_from_previous {
                        "L"
                    } else {
                        mode
                    };
                    target.push_str(&format!("{command} {:.2} {:.2} ", x + offset_x, y));
                    first_move = false;
                    wrote_any = true;
                }
                "Q" => {
                    let Ok(cpx) = token.parse::<f64>() else {
                        break;
                    };
                    let Some(cpy_token) = tokens.next() else {
                        break;
                    };
                    let Ok(cpy) = cpy_token.parse::<f64>() else {
                        break;
                    };
                    let Some(x_token) = tokens.next() else {
                        break;
                    };
                    let Ok(x) = x_token.parse::<f64>() else {
                        break;
                    };
                    let Some(y_token) = tokens.next() else {
                        break;
                    };
                    let Ok(y) = y_token.parse::<f64>() else {
                        break;
                    };
                    target.push_str(&format!(
                        "Q {:.2} {:.2} {:.2} {:.2} ",
                        cpx + offset_x,
                        cpy,
                        x + offset_x,
                        y
                    ));
                    wrote_any = true;
                }
                _ => break,
            },
        }
    }

    wrote_any
}

pub(super) fn build_combined_canvas_paths(chunks: &[ChartRenderChunk]) -> Vec<String> {
    let series_count = chunks
        .iter()
        .map(|chunk| chunk.paths.len())
        .max()
        .unwrap_or(0);
    let mut combined_paths = vec![String::new(); series_count];

    for chunk in chunks {
        let offset_x = chunk.x;
        for (series_index, path) in chunk.paths.iter().enumerate() {
            if path.trim().is_empty() {
                continue;
            }
            let continue_from_previous = !combined_paths[series_index].is_empty()
                && first_path_move_x(path).is_some_and(|x| x <= 0.001);
            append_translated_path(
                &mut combined_paths[series_index],
                path,
                offset_x,
                continue_from_previous,
            );
        }
    }

    combined_paths
}

/// Over-range ticks per series and the shaded band, in chart coordinates.
pub(super) fn build_combined_over_range(chunks: &[ChartRenderChunk]) -> (Vec<String>, String) {
    let series_count = chunks
        .iter()
        .map(|chunk| chunk.ovr_paths.len())
        .max()
        .unwrap_or(0);
    let mut marks = vec![String::new(); series_count];
    let mut band = String::new();
    for chunk in chunks {
        for (series_index, path) in chunk.ovr_paths.iter().enumerate() {
            if !path.trim().is_empty() {
                append_translated_path(&mut marks[series_index], path, chunk.x, false);
            }
        }
        if !chunk.ovr_band.trim().is_empty() {
            append_translated_path(&mut band, &chunk.ovr_band, chunk.x, false);
        }
    }
    (marks, band)
}

pub(super) fn queue_chart_canvas_draw(canvas_id_json: String, payload_json: String) {
    let queue = CHART_DRAW_QUEUE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut pending) = queue.lock() {
        pending.push((canvas_id_json, payload_json));
    }
    if CHART_DRAW_FLUSH_SCHEDULED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    // The queue/latch are global, so its task must outlive a chart component.
    // A tab/state change could cancel a component-owned task during the yield,
    // leaving FLUSH_SCHEDULED true and every future chart draw stuck until reload.
    dioxus::core::spawn_forever(async move {
        #[cfg(target_arch = "wasm32")]
        gloo_timers::future::TimeoutFuture::new(0).await;

        #[cfg(not(target_arch = "wasm32"))]
        tokio::time::sleep(std::time::Duration::from_millis(0)).await;

        CHART_DRAW_FLUSH_SCHEDULED.store(false, Ordering::Release);
        let queued = CHART_DRAW_QUEUE
            .get()
            .and_then(|queue| {
                queue
                    .lock()
                    .ok()
                    .map(|mut pending| std::mem::take(&mut *pending))
            })
            .unwrap_or_default();
        if queued.is_empty() {
            return;
        }

        let mut batch_json = String::from("[");
        for (index, (canvas_id_json, payload_json)) in queued.iter().enumerate() {
            if index > 0 {
                batch_json.push(',');
            }
            batch_json.push_str("{\"id\":");
            batch_json.push_str(canvas_id_json);
            batch_json.push_str(",\"data\":");
            batch_json.push_str(payload_json);
            batch_json.push('}');
        }
        batch_json.push(']');
        super::super::js_eval(&format!(
            r#"
                (function() {{
                  try {{
                    if (typeof window.__gs26QueueChartCanvasDrawBatch === "function") {{
                      window.__gs26QueueChartCanvasDrawBatch({batch_json});
                    }} else if (typeof window.__gs26DrawChartCanvas === "function") {{
                      const batch = {batch_json};
                      for (const item of batch) {{
                        if (item && item.id) {{
                          window.__gs26DrawChartCanvas(item.id, item.data);
                        }}
                      }}
                    }}
                  }} catch (e) {{
                    console.warn("chart canvas batch draw failed", e);
                  }}
                }})();
            "#,
        ));
    });
}
