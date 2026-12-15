//! The canvas renderer bootstrap and the ChartCanvas component.
use super::*;

pub(super) fn chart_canvas_renderer_bootstrap() -> &'static str {
    CHART_CANVAS_RENDERER_BOOTSTRAP.get_or_init(|| {
        format!(
            r##"
                (function() {{
                  if (typeof window.__gs26DrawChartCanvas === "function") return;
                  const chartCanvasCacheRoot = window.__gs26ChartCanvasCache || (window.__gs26ChartCanvasCache = new Map());
                  const pendingDraws = new Map();
                  const scheduledDraws = new Map();
                  const chartCanvasResizeObserver = typeof ResizeObserver === "function"
                    ? new ResizeObserver(entries => {{
                        for (const {{ target }} of entries) {{
                          const cache = chartCanvasCacheRoot.get(target.id);
                          if (cache && cache.latestData) window.__gs26DrawChartCanvas(target.id, cache.latestData);
                        }}
                      }}) : null;
                  window.__gs26DisposeChartCanvas = function(canvasId) {{
                    pendingDraws.delete(canvasId);
                    const scheduled = scheduledDraws.get(canvasId);
                    if (scheduled) {{
                      if (scheduled.raf) cancelAnimationFrame(scheduled.handle);
                      else clearTimeout(scheduled.handle);
                    }}
                    scheduledDraws.delete(canvasId);
                    const cache = chartCanvasCacheRoot.get(canvasId);
                    const el = cache?.element || document.getElementById(canvasId);
                    if (el) {{
                      chartCanvasVisibilityObserver?.unobserve(el);
                      chartCanvasResizeObserver?.unobserve(el);
                      delete el.__gs26ChartCanvasObserved;
                    }}
                    chartCanvasCacheRoot.delete(canvasId);
                  }};
                  document.addEventListener("visibilitychange", () => {{
                    if (document.visibilityState === "hidden") return;
                    for (const [id, cache] of chartCanvasCacheRoot) {{
                      if (cache.latestData) window.__gs26DrawChartCanvas(id, cache.latestData);
                    }}
                  }});
                  const chartCanvasVisibilityObserver = typeof IntersectionObserver === "function"
                    ? new IntersectionObserver((entries) => {{
                        for (const entry of entries) {{
                          const target = entry && entry.target;
                          const canvasId = target && target.id;
                          if (!canvasId) continue;
                          const cache = chartCanvasCacheRoot.get(canvasId);
                          if (!cache) continue;
                          cache.isVisible = !!(entry.isIntersecting && entry.intersectionRatio > 0);
                          if (cache.isVisible && cache.pendingData) {{
                            const pending = cache.pendingData;
                            cache.pendingData = null;
                            if (typeof requestAnimationFrame === "function") {{
                              requestAnimationFrame(() => {{
                                if (typeof window.__gs26DrawChartCanvas === "function") {{
                                  window.__gs26DrawChartCanvas(canvasId, pending);
                                }}
                              }});
                            }} else if (typeof window.__gs26DrawChartCanvas === "function") {{
                              window.__gs26DrawChartCanvas(canvasId, pending);
                            }}
                          }}
                        }}
                      }}, {{ root: null, threshold: 0 }})
                    : null;
                  const ensureChartCanvasObserved = (el) => {{
                    if (!el || el.__gs26ChartCanvasObserved) return;
                    el.__gs26ChartCanvasObserved = true;
                    if (chartCanvasVisibilityObserver) {{
                      chartCanvasVisibilityObserver.observe(el);
                    }}
                    chartCanvasResizeObserver?.observe(el);
                  }};
                  window.__gs26DrawChartCanvas = function(canvasId, data) {{
                    pendingDraws.set(canvasId, data);
                    if (scheduledDraws.has(canvasId)) return;
                    scheduledDraws.set(canvasId, null);
                    const isWindows = /Windows/i.test(navigator.userAgent || navigator.platform || "");
                    const draw = () => {{
                      scheduledDraws.delete(canvasId);
                      const data = pendingDraws.get(canvasId);
                      pendingDraws.delete(canvasId);
                      const el = document.getElementById(canvasId);
                      if (!el || !data) return;
                      ensureChartCanvasObserved(el);

                      const docVisible = !(document && document.visibilityState === "hidden");
                      const rect = el.getBoundingClientRect();
                      const viewportW = Math.max(1, window.innerWidth || document.documentElement?.clientWidth || 0);
                      const viewportH = Math.max(1, window.innerHeight || document.documentElement?.clientHeight || 0);
                      const rectVisible = rect.width > 0
                        && rect.height > 0
                        && rect.bottom > 0
                        && rect.right > 0
                        && rect.top < viewportH
                        && rect.left < viewportW;
                      let cache = chartCanvasCacheRoot.get(canvasId) || {{
                        signature: null,
                        pxW: 0,
                        pxH: 0,
                        gridBuffer: null,
                        path2dCache: new Map(),
                        combinedPathCache: new Map(),
                        isVisible: rectVisible,
                        pendingData: null,
                      }};
                      cache.element = el;
                      cache.latestData = data;
                      cache.isVisible = cache.isVisible !== false && rectVisible;
                      if (!docVisible || !rectVisible || cache.isVisible === false) {{
                        cache.pendingData = data;
                        chartCanvasCacheRoot.set(canvasId, cache);
                        return;
                      }}

                      const cssW = Math.max(1, Math.round(rect.width || data.view_w || 1));
                      const cssH = Math.max(1, Math.round(rect.height || data.view_h || 1));
                      const mobilePlatform = /iPhone|iPad|iPod|Android/i.test(navigator.userAgent || navigator.platform || "");
                      const maxDpr = mobilePlatform ? 2 : 5;
                      const dpr = Math.max(1, Math.min(maxDpr, (window.devicePixelRatio || 1)));
                      const qualityBoost = 1.0;
                      const maxCanvasEdge = 16384;
                      let renderScale = dpr * qualityBoost;
                      if (cssW * renderScale > maxCanvasEdge) {{
                        renderScale = Math.min(renderScale, maxCanvasEdge / Math.max(1, cssW));
                      }}
                      if (cssH * renderScale > maxCanvasEdge) {{
                        renderScale = Math.min(renderScale, maxCanvasEdge / Math.max(1, cssH));
                      }}
                      renderScale = Math.max(1, renderScale);
                      const pxW = Math.max(1, Math.round(cssW * renderScale));
                      const pxH = Math.max(1, Math.round(cssH * renderScale));
                      const viewLow = el.gsTimeLow ?? 0;
                      const viewHigh = el.gsTimeHigh ?? 1;
                      const renderSignature = [
                        data.signature,
                        pxW,
                        pxH,
                        data.grid_left,
                        data.grid_right,
                        data.grid_top,
                        data.grid_bottom, viewLow, viewHigh
                      ].join("|");
                      if (el.__gs26RenderSignature === renderSignature) {{
                        cache.pendingData = null;
                        chartCanvasCacheRoot.set(canvasId, cache);
                        return;
                      }}

                      if (el.width !== pxW) el.width = pxW;
                      if (el.height !== pxH) el.height = pxH;

                      const get2d = (canvas) => {{
                        return canvas.getContext("2d", isWindows
                          ? {{ alpha: true }}
                          : {{ alpha: true, desynchronized: true }});
                      }};
                      const hexToRgb = (color) => {{
                        if (typeof color !== "string") return null;
                        const value = color.trim();
                        const match = /^#([0-9a-f]{{6}})$/i.exec(value);
                        if (!match) return null;
                        const hex = match[1];
                        return {{
                          r: parseInt(hex.slice(0, 2), 16),
                          g: parseInt(hex.slice(2, 4), 16),
                          b: parseInt(hex.slice(4, 6), 16),
                        }};
                      }};
                      const relativeLuma = (color) => {{
                        const rgb = hexToRgb(color);
                        if (!rgb) return 0;
                        return (0.2126 * rgb.r + 0.7152 * rgb.g + 0.0722 * rgb.b) / 255.0;
                      }};
                      const seriesDrawOrder = (data.colors || [])
                        .map((color, index) => ({{
                          index,
                          luma: relativeLuma(color || "")
                        }}))
                        .sort((a, b) => b.luma - a.luma || a.index - b.index)
                        .map((entry) => entry.index);
                      const ctx = get2d(el);
                      if (!ctx) return;
                      function buildPath2d(pathCache, key, path) {{
                        if (!path) return null;
                        if (pathCache && pathCache.has(key)) {{
                          return pathCache.get(key);
                        }}
                        const tokens = path.trim().split(/[ \t\r\n]+/);
                        if (!tokens.length) return null;
                        const p = new Path2D();
                        let mode = "";
                        for (let i = 0; i < tokens.length; ) {{
                          const tok = tokens[i];
                          if (tok === "M" || tok === "L" || tok === "Q") {{
                            mode = tok;
                            i += 1;
                            continue;
                          }}
                          const x = Number(tok);
                          const y = Number(tokens[i + 1]);
                          if (!Number.isFinite(x) || !Number.isFinite(y)) break;
                          if (mode === "M") {{
                            p.moveTo(x, y);
                            mode = "L";
                          }} else if (mode === "Q") {{
                            const cpx = x;
                            const cpy = y;
                            const qx = Number(tokens[i + 2]);
                            const qy = Number(tokens[i + 3]);
                            if (!Number.isFinite(qx) || !Number.isFinite(qy)) break;
                            p.quadraticCurveTo(cpx, cpy, qx, qy);
                            i += 4;
                            continue;
                          }} else {{
                            p.lineTo(x, y);
                          }}
                          i += 2;
                        }}
                        if (pathCache) {{
                          pathCache.set(key, p);
                        }}
                        return p;
                      }}
                      const left = Number.isFinite(data.grid_left) ? data.grid_left : {chart_grid_left};
                      const right = Number.isFinite(data.grid_right) ? data.grid_right : (data.view_w - {chart_grid_right_pad});
                      const top = Number.isFinite(data.grid_top) ? data.grid_top : {chart_grid_top};
                      const bottom = Number.isFinite(data.grid_bottom) ? data.grid_bottom : (data.view_h - {chart_grid_bottom_pad});
                      // Reframe existing sample paths only; the scale and cached grid stay fixed.
                      const clipTimeWindow = (target, sx) => {{
                        target.save();
                        if (viewLow === 0 && viewHigh === 1) return;
                        target.beginPath();
                        target.rect(left * sx, 0, (right - left) * sx, pxH);
                        target.clip();
                        const k = 1 / (viewHigh - viewLow);
                        target.translate(sx * (left - k * (left + viewLow * (right - left))), 0);
                        target.scale(k, 1);
                      }};
                      const drawGrid = (targetCtx, widthPx, heightPx) => {{
                        if (typeof targetCtx.resetTransform === "function") {{
                          targetCtx.resetTransform();
                        }} else {{
                          targetCtx.setTransform(1, 0, 0, 1, 0, 0);
                        }}
                        targetCtx.clearRect(0, 0, widthPx, heightPx);
                        targetCtx.scale(widthPx / data.view_w, heightPx / data.view_h);

                        const gridXStep = (right - left) / 6.0;
                        const gridYStep = (bottom - top) / 6.0;

                        targetCtx.save();
                        targetCtx.fillStyle = "rgba(3, 12, 24, 0.72)";
                        targetCtx.fillRect(left, top, Math.max(1, right - left), Math.max(1, bottom - top));
                        targetCtx.strokeStyle = "rgba(100, 116, 139, 0.72)";
                        targetCtx.lineWidth = 1;
                        for (let i = 1; i <= 5; i += 1) {{
                          const y = top + gridYStep * i;
                          targetCtx.beginPath();
                          targetCtx.moveTo(left, y);
                          targetCtx.lineTo(right, y);
                          targetCtx.stroke();
                        }}
                        for (let i = 1; i <= 5; i += 1) {{
                          const x = left + gridXStep * i;
                          targetCtx.beginPath();
                          targetCtx.moveTo(x, top);
                          targetCtx.lineTo(x, bottom);
                          targetCtx.stroke();
                        }}

                        targetCtx.strokeStyle = "rgba(226, 232, 240, 0.92)";
                        targetCtx.lineWidth = 1.4;
                        targetCtx.beginPath();
                        targetCtx.moveTo(left, top);
                        targetCtx.lineTo(left, bottom);
                        targetCtx.lineTo(right, bottom);
                        targetCtx.lineTo(right, top);
                        targetCtx.closePath();
                        targetCtx.stroke();
                        targetCtx.restore();
                        if (typeof targetCtx.resetTransform === "function") {{
                          targetCtx.resetTransform();
                        }} else {{
                          targetCtx.setTransform(1, 0, 0, 1, 0, 0);
                        }}
                      }};
                      const strokeWithContrast = (ctx2, path2d, color, width, alpha = 1.0) => {{
                        ctx2.save();
                        ctx2.globalAlpha = Math.max(0.12, alpha * 0.42);
                        ctx2.strokeStyle = "rgba(15, 23, 42, 0.88)";
                        ctx2.lineWidth = width + 1.8;
                        ctx2.lineJoin = "round";
                        ctx2.lineCap = "round";
                        ctx2.stroke(path2d);
                        ctx2.restore();

                        ctx2.save();
                        ctx2.globalAlpha = Math.max(0.08, alpha * 0.20);
                        ctx2.strokeStyle = "rgba(248, 250, 252, 0.68)";
                        ctx2.lineWidth = width + 0.9;
                        ctx2.lineJoin = "round";
                        ctx2.lineCap = "round";
                        ctx2.stroke(path2d);
                        ctx2.restore();

                        ctx2.save();
                        ctx2.globalAlpha = alpha;
                        ctx2.strokeStyle = color;
                        ctx2.lineWidth = width;
                        ctx2.lineJoin = "round";
                        ctx2.lineCap = "round";
                        ctx2.stroke(path2d);
                        ctx2.restore();
                      }};
                      const drawChunkDirect = (targetCtx, chunk, scaleX, scaleY, alignOffset) => {{
                        targetCtx.save();
                        targetCtx.translate(chunk.x * scaleX + alignOffset, 0);
                        targetCtx.scale(scaleX, scaleY);
                        targetCtx.imageSmoothingEnabled = false;
                        for (const i of seriesDrawOrder) {{
                          if (i >= chunk.paths.length) continue;
                          const path2d = buildPath2d(cache.path2dCache, `p:${{chunk.id}}:${{chunk.signature}}:${{i}}`, chunk.paths[i]);
                          if (!path2d) continue;
                          strokeWithContrast(targetCtx, path2d, data.colors[i] || "#9ca3af", 2.0, 1.0);
                        }}
                        targetCtx.restore();
                      }};
                      // ADC over range: a shaded band under the lines and a
                      // tick in the series colour at the top (high) or
                      // bottom (low) edge, over the gap in the line.
                      const drawOverRange = (targetCtx, scaleX, scaleY, alignOffset, ticks) => {{
                        if (ticks) {{
                          if (!Array.isArray(data.ovr_marks)) return;
                          for (let i = 0; i < data.ovr_marks.length; i += 1) {{
                            const p = buildPath2d(null, "", data.ovr_marks[i]);
                            if (!p) continue;
                            targetCtx.save();
                            targetCtx.translate(alignOffset, 0);
                            targetCtx.scale(scaleX, scaleY);
                            targetCtx.fillStyle = data.colors[i] || "#9ca3af";
                            targetCtx.fill(p);
                            targetCtx.lineWidth = 1.0;
                            targetCtx.strokeStyle = "#f07c96";
                            targetCtx.stroke(p);
                            targetCtx.restore();
                          }}
                          return;
                        }}
                        const band = data.ovr_band ? buildPath2d(null, "", data.ovr_band) : null;
                        if (!band) return;
                        targetCtx.save();
                        targetCtx.translate(alignOffset, 0);
                        targetCtx.scale(scaleX, scaleY);
                        targetCtx.fillStyle = "rgba(240, 124, 150, 0.16)";
                        targetCtx.fill(band);
                        targetCtx.restore();
                      }};
                      const buildCombinedSeriesPath = (seriesIndex) => {{
                        const key = `c:${{data.signature}}:${{pxW}}:${{pxH}}:${{seriesIndex}}`;
                        if (cache.combinedPathCache && cache.combinedPathCache.has(key)) {{
                          return cache.combinedPathCache.get(key);
                        }}
                        if (!data.combined_paths || seriesIndex >= data.combined_paths.length) {{
                          return null;
                        }}
                        const path = data.combined_paths[seriesIndex];
                        if (!path) {{
                          return null;
                        }}
                        const combined = buildPath2d(
                          cache.path2dCache,
                          key,
                          path
                        );
                        if (!combined) {{
                          return null;
                        }}
                        if (cache.combinedPathCache) {{
                          cache.combinedPathCache.set(key, combined);
                        }}
                        return combined;
                      }};
                      // Grid geometry is independent of incoming sample values.
                      // Reuse its backing canvas while data/path signatures change.
                      const gridSignature = [pxW, pxH, data.view_w, data.view_h,
                        left, right, top, bottom].join("|");
                      const cacheMiss = !cache.gridBuffer || cache.gridSignature !== gridSignature;

                      if (isWindows) {{
                        cache.signature = data.signature;
                        cache.pxW = pxW;
                        cache.pxH = pxH;
                        chartCanvasCacheRoot.set(canvasId, cache);
                        if (typeof ctx.resetTransform === "function") {{
                          ctx.resetTransform();
                        }} else {{
                          ctx.setTransform(1, 0, 0, 1, 0, 0);
                        }}
                        ctx.clearRect(0, 0, el.width, el.height);
                        ctx.imageSmoothingEnabled = false;
                        drawGrid(ctx, pxW, pxH);
                        const scaleX = pxW / data.view_w;
                        const scaleY = pxH / data.view_h;
                        const firstChunk = data.chunks.length ? data.chunks[0] : null;
                        const alignOffset = firstChunk
                          ? Math.round(firstChunk.x * scaleX) - (firstChunk.x * scaleX)
                          : 0;
                        clipTimeWindow(ctx, scaleX);
                        drawOverRange(ctx, scaleX, scaleY, alignOffset, false);
                        let drewCombined = false;
                        for (const i of seriesDrawOrder) {{
                          const combinedPath = buildCombinedSeriesPath(i);
                          if (!combinedPath) continue;
                          ctx.save();
                          ctx.translate(alignOffset, 0);
                          ctx.scale(scaleX, scaleY);
                          strokeWithContrast(ctx, combinedPath, data.colors[i] || "#9ca3af", 2.0, 1.0);
                          ctx.restore();
                          drewCombined = true;
                        }}
                        if (!drewCombined) {{
                          for (const chunk of data.chunks) {{
                            drawChunkDirect(ctx, chunk, scaleX, scaleY, alignOffset);
                          }}
                        }}
                        drawOverRange(ctx, scaleX, scaleY, alignOffset, true);
                        ctx.restore();
                        return;
                      }}

                      if (cacheMiss) {{
                        const gridBuffer = document.createElement("canvas");
                        gridBuffer.width = pxW;
                        gridBuffer.height = pxH;
                        const bctx = get2d(gridBuffer);
                        if (!bctx) return;
                        drawGrid(bctx, gridBuffer.width, gridBuffer.height);

                        cache = {{
                          signature: data.signature,
                          gridSignature,
                          pxW,
                          pxH,
                          gridBuffer,
                          path2dCache: cache.path2dCache || new Map(),
                          combinedPathCache: cache.combinedPathCache || new Map(),
                          isVisible: true,
                          pendingData: null,
                          element: el,
                          latestData: data,
                        }};
                        chartCanvasCacheRoot.set(canvasId, cache);
                      }}

                      if (typeof ctx.resetTransform === "function") {{
                        ctx.resetTransform();
                      }} else {{
                        ctx.setTransform(1, 0, 0, 1, 0, 0);
                      }}
                      ctx.clearRect(0, 0, el.width, el.height);
                      ctx.imageSmoothingEnabled = false;
                      ctx.drawImage(cache.gridBuffer, 0, 0);
                      const scaleX = pxW / data.view_w;
                      const scaleY = pxH / data.view_h;
                      const firstChunk = data.chunks.length ? data.chunks[0] : null;
                      const alignOffset = firstChunk
                        ? Math.round(firstChunk.x * scaleX) - (firstChunk.x * scaleX)
                        : 0;
                      const activePathKeys = new Set();
                      for (const chunk of data.chunks) {{
                        for (let i = 0; i < chunk.paths.length; i += 1) {{
                          if (chunk.paths[i]) activePathKeys.add(`p:${{chunk.id}}:${{chunk.signature}}:${{i}}`);
                        }}
                        for (let i = 0; i < chunk.gap_paths.length; i += 1) {{
                          if (chunk.gap_paths[i]) activePathKeys.add(`g:${{chunk.id}}:${{chunk.signature}}:${{i}}`);
                        }}
                      }}
                      for (const key of cache.path2dCache.keys()) {{
                        if (!activePathKeys.has(key)) {{
                          cache.path2dCache.delete(key);
                        }}
                      }}
                      const activeCombinedKeys = new Set();
                      for (const i of seriesDrawOrder) {{
                        activeCombinedKeys.add(`c:${{data.signature}}:${{pxW}}:${{pxH}}:${{i}}`);
                      }}
                      if (cache.combinedPathCache) {{
                        for (const key of cache.combinedPathCache.keys()) {{
                          if (!activeCombinedKeys.has(key)) {{
                            cache.combinedPathCache.delete(key);
                          }}
                        }}
                      }}
                      clipTimeWindow(ctx, scaleX);
                      drawOverRange(ctx, scaleX, scaleY, alignOffset, false);
                      let drewCombined = false;
                      for (const i of seriesDrawOrder) {{
                        const combinedPath = buildCombinedSeriesPath(i);
                        if (!combinedPath) continue;
                        ctx.save();
                        ctx.translate(alignOffset, 0);
                        ctx.scale(scaleX, scaleY);
                        strokeWithContrast(ctx, combinedPath, data.colors[i] || "#9ca3af", 2.0, 1.0);
                        ctx.restore();
                        drewCombined = true;
                      }}
                      if (!drewCombined) {{
                        for (const chunk of data.chunks) {{
                          drawChunkDirect(ctx, chunk, scaleX, scaleY, alignOffset);
                        }}
                      }}
                      drawOverRange(ctx, scaleX, scaleY, alignOffset, true);
                      ctx.restore();
                      cache.pendingData = null;
                      chartCanvasCacheRoot.set(canvasId, cache);
                      el.__gs26RenderSignature = renderSignature;
                    }};

                    if (typeof requestAnimationFrame === "function") {{
                      scheduledDraws.set(canvasId, {{ handle: requestAnimationFrame(draw), raf: true }});
                    }} else {{
                      scheduledDraws.set(canvasId, {{ handle: setTimeout(draw, 0), raf: false }});
                    }}
                  }};
                  window.__gs26QueueChartCanvasDrawBatch = function(batch) {{
                    if (!Array.isArray(batch) || !batch.length) return;
                    for (const item of batch) {{
                      if (!item || !item.id) continue;
                      window.__gs26DrawChartCanvas(item.id, item.data);
                    }}
                  }};
                }})();
            "##,
            chart_grid_left = CHART_GRID_LEFT,
            chart_grid_right_pad = CHART_GRID_RIGHT_PAD,
            chart_grid_top = CHART_GRID_TOP,
            chart_grid_bottom_pad = CHART_GRID_BOTTOM_PAD,
        )
    })
}

pub fn use_chart_panel_visibility(enabled: bool) -> (String, bool) {
    let panel_id = use_hook(|| {
        format!(
            "gs26-chart-panel-{}",
            NEXT_CANVAS_ID.fetch_add(1, Ordering::Relaxed)
        )
    });
    let _ = enabled;
    (panel_id, true)
}

pub(super) fn ensure_chart_canvas_renderer_installed() {
    if CHART_CANVAS_RENDERER_INSTALLED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        super::super::js_eval(chart_canvas_renderer_bootstrap());
    }
}

#[component]
pub fn ChartCanvas(
    identity_key: String,
    view_w: f64,
    view_h: f64,
    chunks: Rc<Vec<ChartRenderChunk>>,
    grid_left: Option<f64>,
    grid_right: Option<f64>,
    grid_top: Option<f64>,
    grid_bottom: Option<f64>,
    style: String,
) -> Element {
    ensure_chart_canvas_renderer_installed();

    let canvas_id = use_hook(|| {
        format!(
            "gs26-chart-canvas-{}",
            NEXT_CANVAS_ID.fetch_add(1, Ordering::Relaxed)
        )
    });
    let dispose_id = canvas_id.clone();
    use_drop(move || {
        let id = serde_json::to_string(&dispose_id).unwrap_or_default();
        super::super::js_eval(&format!("window.__gs26DisposeChartCanvas?.({id});"));
    });
    let last_draw_signature = use_hook(|| Cell::new(0_u64));

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    identity_key.hash(&mut hasher);
    view_w.to_bits().hash(&mut hasher);
    view_h.to_bits().hash(&mut hasher);
    grid_left.map(f64::to_bits).hash(&mut hasher);
    grid_right.map(f64::to_bits).hash(&mut hasher);
    grid_top.map(f64::to_bits).hash(&mut hasher);
    grid_bottom.map(f64::to_bits).hash(&mut hasher);
    for chunk in chunks.iter() {
        chunk.id.hash(&mut hasher);
        chunk.signature.hash(&mut hasher);
        chunk.x.to_bits().hash(&mut hasher);
        chunk.width.to_bits().hash(&mut hasher);
        chunk.right.to_bits().hash(&mut hasher);
    }
    let render_signature = hasher.finish();

    let (ovr_marks, ovr_band) = build_combined_over_range(chunks.as_slice());
    let payload = CanvasChartPayload {
        view_w,
        view_h,
        combined_paths: build_combined_canvas_paths(chunks.as_slice()),
        ovr_marks,
        ovr_band,
        colors: (0..8).map(series_color).collect(),
        grid_left,
        grid_right,
        grid_top,
        grid_bottom,
        chunks: chunks.as_slice(),
        signature: render_signature,
    };
    let payload_json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
    let id_json = serde_json::to_string(&canvas_id).unwrap_or_else(|_| "\"\"".to_string());
    use_effect(use_reactive!(|(
        render_signature,
        payload_json,
        id_json,
    )| {
        if last_draw_signature.get() == render_signature {
            return;
        }
        queue_chart_canvas_draw(id_json.clone(), payload_json.clone());
        last_draw_signature.set(render_signature);
    }));

    rsx! {
        canvas {
            id: "{canvas_id}",
            width: "{view_w.round() as u32}",
            height: "{view_h.round() as u32}",
            style: "{style}",
        }
    }
}
