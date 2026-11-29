//! Graph view set-up and pointer/touch drag handlers.
use super::*;

pub(super) fn graph_view_setup_signature(
    fullscreen: bool,
    viewport_id: &str,
    surface_id: &str,
    canvas_id: &str,
    render_width: i32,
    render_height: i32,
    viewport_focus: Option<GraphViewportFocus>,
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    fullscreen.hash(&mut hasher);
    viewport_id.hash(&mut hasher);
    surface_id.hash(&mut hasher);
    canvas_id.hash(&mut hasher);
    render_width.hash(&mut hasher);
    render_height.hash(&mut hasher);
    viewport_focus
        .map(|focus| {
            (
                focus.center_x,
                focus.center_y,
                focus.min_x,
                focus.max_x,
                focus.min_y,
                focus.max_y,
                focus.left_extent,
                focus.right_extent,
                focus.top_extent,
                focus.bottom_extent,
            )
        })
        .hash(&mut hasher);
    hasher.finish()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn install_drag_handlers(
    _fullscreen: bool,
    viewport_id: &str,
    surface_id: &str,
    canvas_id: &str,
    graph_width: i32,
    graph_height: i32,
    viewport_focus: Option<GraphViewportFocus>,
    force_fit: bool,
) {
    js_eval(&format!(
        r#"
        (function() {{
          const viewport = document.getElementById({viewport_id:?});
          const surface = document.getElementById({surface_id:?});
          const canvas = document.getElementById({canvas_id:?});
          if (!viewport || !surface || !canvas) return;
          const state = window.__gs26NetworkGraphState || {{
            scale: 1.0,
            drag: null,
            suppressNextClick: false,
            pointers: new Map(),
            pinchDistance: null,
            pinchScale: 1.0,
            pendingPanX: 0,
            pendingPanY: 0,
            panFrame: null,
            canvasLeft: 0,
            canvasTop: 0,
            padLeft: 0,
            padRight: 0,
            padTop: 0,
            padBottom: 0,
            autoFitted: false,
            userInteracted: false,
            resizeObserver: null,
            resizeObserverTarget: null,
            viewportWidth: 0,
            viewportHeight: 0,
            listenersInstalled: false,
          }};
          if (state.surface && state.surface !== surface) {{
            state.cancelGesture?.();
          }}
          state.layoutRevision = (state.layoutRevision || 0) + 1;
          const layoutRevision = state.layoutRevision;
          state.viewport = viewport;
          state.surface = surface;
          state.canvas = canvas;
          state.graphWidth = {graph_width};
          state.graphHeight = {graph_height};
          state.focusKey = {viewport_focus_key:?};
          window.__gs26NetworkGraphState = state;

          const setCursor = (value) => {{
            state.viewport.style.cursor = value;
          }};

          const isMouseLikePointer = (evt) => {{
            const pointerType = String(evt.pointerType || "");
            return pointerType === "" || pointerType === "mouse";
          }};

          const pointerIsMouseLike = (pointer) => {{
            const pointerType = String(pointer && pointer.pointerType || "");
            return pointerType === "" || pointerType === "mouse";
          }};

          const pointerDragFriction = (evt) => {{
            return isMouseLikePointer(evt) ? 1.0 : {touch_drag_friction};
          }};

          const storedPointerDragFriction = (pointer) => {{
            return pointerIsMouseLike(pointer) ? 1.0 : {touch_drag_friction};
          }};

          const withinSurface = (target) => {{
            return target === state.surface || state.surface.contains(target);
          }};
          const isInteractiveNodeTarget = (target) => {{
            return !!(
              target &&
              typeof target.closest === "function" &&
              (target.closest("[data-network-node='true']") ||
               target.closest("[data-network-panel='true']") ||
               target.closest("button"))
            );
          }};

          const clamp = (value, min, max) => Math.max(min, Math.min(max, value));
          const distance = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);
          const fitScale = () => {{
            const marginX = Math.min(72, Math.max({fit_margin_px}, state.viewport.clientWidth * 0.06));
            const marginY = Math.min(72, Math.max({fit_margin_px}, state.viewport.clientHeight * 0.06));
            const availW = Math.max(state.viewport.clientWidth - marginX * 2, 240);
            const availH = Math.max(state.viewport.clientHeight - marginY * 2, 240);
            return clamp(Math.min(availW / state.graphWidth, availH / state.graphHeight) * 0.98, {zoom_min}, {zoom_max});
          }};
          const refreshSurfaceFrame = () => {{
            // A Dioxus geometry update replaces the inline canvas style. Keep
            // its transform in sync with the operator's preserved camera.
            state.canvas.style.transform = `scale(${{state.scale}})`;
            const scaledWidth = Math.round(state.graphWidth * state.scale);
            const scaledHeight = Math.round(state.graphHeight * state.scale);
            const fitPadX = Math.max({fit_margin_px}, Math.round((state.viewport.clientWidth - scaledWidth) / 2));
            const fitPadY = Math.max({fit_margin_px}, Math.round((state.viewport.clientHeight - scaledHeight) / 2));
            const panPadX = Math.max(fitPadX, Math.round(state.viewport.clientWidth * 0.58));
            const panPadY = Math.max(fitPadY, Math.round(state.viewport.clientHeight * 0.58));
            state.padLeft = panPadX;
            state.padRight = panPadX;
            state.padTop = panPadY;
            state.padBottom = panPadY;
            state.surface.style.width = `${{scaledWidth + state.padLeft + state.padRight}}px`;
            state.surface.style.height = `${{scaledHeight + state.padTop + state.padBottom}}px`;
            state.surface.style.minWidth = state.surface.style.width;
            state.surface.style.minHeight = state.surface.style.height;
            state.canvasLeft = Math.round(state.padLeft);
            state.canvasTop = Math.round(state.padTop);
            state.canvas.style.left = `${{state.canvasLeft}}px`;
            state.canvas.style.top = `${{state.canvasTop}}px`;
          }};
          const setViewportScroll = (left, top) => {{
            const maxLeft = Math.max(0, state.viewport.scrollWidth - state.viewport.clientWidth);
            const maxTop = Math.max(0, state.viewport.scrollHeight - state.viewport.clientHeight);
            state.viewport.scrollLeft = clamp(left, 0, maxLeft);
            state.viewport.scrollTop = clamp(top, 0, maxTop);
          }};
          const captureViewportAnchor = () => {{
            const localX = state.viewport.clientWidth / 2;
            const localY = state.viewport.clientHeight / 2;
            return {{
              contentX: (state.viewport.scrollLeft + localX - state.canvasLeft) / state.scale,
              contentY: (state.viewport.scrollTop + localY - state.canvasTop) / state.scale,
              localX,
              localY,
            }};
          }};
          const restoreViewportAnchor = (anchor) => {{
            if (!anchor) return;
            setViewportScroll(
              anchor.contentX * state.scale + state.canvasLeft - anchor.localX,
              anchor.contentY * state.scale + state.canvasTop - anchor.localY,
            );
          }};
          const flushPendingPan = () => {{
            if (state.panFrame != null) {{
              window.cancelAnimationFrame(state.panFrame);
            }}
            state.panFrame = null;
            if (state.pendingPanX === 0 && state.pendingPanY === 0) return;
            state.viewport.scrollLeft += state.pendingPanX;
            state.viewport.scrollTop += state.pendingPanY;
            state.pendingPanX = 0;
            state.pendingPanY = 0;
          }};
          const schedulePan = (dx, dy) => {{
            state.pendingPanX += dx;
            state.pendingPanY += dy;
            if (state.panFrame != null) return;
            state.panFrame = window.requestAnimationFrame(() => {{
              flushPendingPan();
            }});
          }};
          const centerGraph = () => {{
            const scaledWidth = Math.round(state.graphWidth * state.scale);
            const scaledHeight = Math.round(state.graphHeight * state.scale);
            setViewportScroll(
              state.padLeft + Math.round((scaledWidth - state.viewport.clientWidth) / 2),
              state.padTop + Math.round((scaledHeight - state.viewport.clientHeight) / 2),
            );
          }};
          const applyScale = (nextScale, clientX, clientY) => {{
            flushPendingPan();
            const scale = clamp(nextScale, {zoom_min}, {zoom_max});
            const rect = state.viewport.getBoundingClientRect();
            const localX = clientX - rect.left;
            const localY = clientY - rect.top;
            const contentX = (state.viewport.scrollLeft + localX - state.canvasLeft) / state.scale;
            const contentY = (state.viewport.scrollTop + localY - state.canvasTop) / state.scale;
            state.scale = scale;
            state.userInteracted = true;
            state.canvas.style.transform = `scale(${{scale}})`;
            refreshSurfaceFrame();
            setViewportScroll(
              contentX * scale + state.canvasLeft - localX,
              contentY * scale + state.canvasTop - localY,
            );
          }};

          const zoomFromWheel = (evt) => {{
            const delta = Number(evt.deltaY || 0);
            if (!Number.isFinite(delta) || Math.abs(delta) < 0.01) return;
            const intensity = evt.ctrlKey ? 0.0035 : 0.0018;
            const nextScale = state.scale * Math.exp(-delta * intensity);
            applyScale(nextScale, evt.clientX, evt.clientY);
          }};

          window.__gs26NetworkGraphZoomDelta = (delta) => {{
            const rect = state.viewport.getBoundingClientRect();
            applyScale(state.scale + delta, rect.left + rect.width / 2, rect.top + rect.height / 2);
          }};

          window.__gs26NetworkGraphZoomReset = () => {{
            state.scale = fitScale();
            state.autoFitted = true;
            state.userInteracted = false;
            state.canvas.style.transform = `scale(${{state.scale}})`;
            refreshSurfaceFrame();
            centerGraph();
          }};

          window.__gs26NetworkGraphRefresh = () => {{
            const anchor = captureViewportAnchor();
            refreshSurfaceFrame();
            restoreViewportAnchor(anchor);
          }};
          const fitAndCenterGraph = () => {{
            state.viewport.scrollLeft = 0;
            state.viewport.scrollTop = 0;
            state.scale = fitScale();
            state.autoFitted = true;
            state.canvas.style.transform = `scale(${{state.scale}})`;
            refreshSurfaceFrame();
            centerGraph();
            window.requestAnimationFrame(() => {{
              if (!state.viewport.isConnected || state.layoutRevision !== layoutRevision || state.userInteracted) return;
              refreshSurfaceFrame();
              centerGraph();
              window.requestAnimationFrame(() => {{
                if (!state.viewport.isConnected || state.layoutRevision !== layoutRevision || state.userInteracted) return;
                refreshSurfaceFrame();
                centerGraph();
              }});
            }});
          }};

          const handleViewportResize = () => {{
            const nextWidth = Math.max(0, state.viewport.clientWidth || 0);
            const nextHeight = Math.max(0, state.viewport.clientHeight || 0);
            const changed = nextWidth !== state.viewportWidth || nextHeight !== state.viewportHeight;
            state.viewportWidth = nextWidth;
            state.viewportHeight = nextHeight;
            if (!changed || nextWidth <= 0 || nextHeight <= 0) return;
            if (!state.userInteracted || !state.autoFitted) {{
              fitAndCenterGraph();
            }} else if (typeof window.__gs26NetworkGraphRefresh === "function") {{
              window.__gs26NetworkGraphRefresh();
            }}
          }};

          state.handleViewportResize = handleViewportResize;
          if (typeof window.ResizeObserver === "function") {{
            if (!state.resizeObserver) {{
              state.resizeObserver = new window.ResizeObserver(() => {{
                state.handleViewportResize();
              }});
            }}
            if (state.resizeObserverTarget !== state.viewport) {{
              if (state.resizeObserverTarget) {{
                try {{
                  state.resizeObserver.unobserve(state.resizeObserverTarget);
                }} catch (_err) {{}}
              }}
              state.resizeObserver.observe(state.viewport);
              state.resizeObserverTarget = state.viewport;
            }}
          }}

          if ({force_fit}) {{
            fitAndCenterGraph();
            window.requestAnimationFrame(() => {{
              if (typeof window.__gs26NetworkGraphRefresh === "function") {{
                window.__gs26NetworkGraphRefresh();
              }}
            }});
          }} else if (typeof window.__gs26NetworkGraphRefresh === "function") {{
            window.__gs26NetworkGraphRefresh();
          }}
          if (state.listenersInstalled) return;
          state.listenersInstalled = true;

          const controller = new AbortController();
          const listen = (target, name, callback, options = {{}}) => {{
            target.addEventListener(name, callback, {{...options, signal: controller.signal}});
          }};
          state.cancelGesture = () => {{
            flushPendingPan();
            const pointerIds = [...state.pointers.keys()];
            state.pointers.clear();
            for (const pointerId of pointerIds) {{
              try {{ state.surface.releasePointerCapture(pointerId); }} catch (_err) {{}}
            }}
            state.drag = null;
            state.pinchDistance = null;
            state.suppressNextClick = false;
            setCursor("grab");
          }};
          state.dispose = () => {{
            state.cancelGesture();
            controller.abort();
            state.resizeObserver?.disconnect();
            if (window.__gs26NetworkGraphState === state) {{
              delete window.__gs26NetworkGraphState;
              delete window.__gs26NetworkGraphZoomDelta;
              delete window.__gs26NetworkGraphZoomReset;
              delete window.__gs26NetworkGraphRefresh;
            }}
          }};
          listen(window, "resize", () => state.handleViewportResize());
          listen(window, "blur", () => state.cancelGesture());
          listen(window, "pointercancel", () => state.cancelGesture());
          listen(document, "lostpointercapture", (evt) => {{
            if (state.pointers.has(evt.pointerId)) state.cancelGesture();
          }});
          listen(document, "visibilitychange", () => {{
            if (document.hidden) state.cancelGesture();
          }});

          listen(document, "wheel", (evt) => {{
            if (!withinSurface(evt.target)) return;
            if (isInteractiveNodeTarget(evt.target)) {{
              return;
            }}
            zoomFromWheel(evt);
            evt.preventDefault();
          }}, {{ passive: false }});

          listen(document, "pointerdown", (evt) => {{
            if (!withinSurface(evt.target)) return;
            if (isMouseLikePointer(evt) && evt.button !== 0) return;
            if (isInteractiveNodeTarget(evt.target)) {{
              return;
            }}
            state.pointers.set(evt.pointerId, {{ x: evt.clientX, y: evt.clientY, pointerType: String(evt.pointerType || "") }});
            state.suppressNextClick = false;
            if (state.pointers.size === 1) {{
              state.drag = {{
                x: evt.clientX,
                y: evt.clientY,
                moved: false,
                friction: pointerDragFriction(evt),
              }};
            }} else if (state.pointers.size === 2) {{
              const [a, b] = Array.from(state.pointers.values());
              flushPendingPan();
              state.drag = null;
              state.pinchDistance = distance(a, b);
              state.pinchScale = state.scale;
              state.userInteracted = true;
            }}
            try {{
              state.surface.setPointerCapture(evt.pointerId);
            }} catch (_err) {{}}
            setCursor("grabbing");
          }});

          listen(window, "pointermove", (evt) => {{
            if (!state.pointers.has(evt.pointerId)) return;
            const previousPointer = state.pointers.get(evt.pointerId) || null;
            state.pointers.set(evt.pointerId, {{
              x: evt.clientX,
              y: evt.clientY,
              pointerType: String((previousPointer && previousPointer.pointerType) || evt.pointerType || ""),
            }});
            if (state.pointers.size >= 2) {{
              const [a, b] = Array.from(state.pointers.values());
              const nextDistance = distance(a, b);
              if (state.pinchDistance && nextDistance > 0) {{
                const centerX = (a.x + b.x) / 2;
                const centerY = (a.y + b.y) / 2;
                applyScale(state.pinchScale * (nextDistance / state.pinchDistance), centerX, centerY);
                state.suppressNextClick = true;
              }}
              evt.preventDefault();
              return;
            }}
            if (!state.drag) return;
            const dx = state.drag.x - evt.clientX;
            const dy = state.drag.y - evt.clientY;
            const friction = Number.isFinite(state.drag.friction) ? state.drag.friction : pointerDragFriction(evt);
            schedulePan(dx * friction, dy * friction);
            state.userInteracted = true;
            state.drag = {{
              x: evt.clientX,
              y: evt.clientY,
              moved: state.drag.moved || Math.abs(dx) > 2 || Math.abs(dy) > 2,
              friction,
            }};
            evt.preventDefault();
          }}, {{ passive: false }});

          listen(window, "pointerup", (evt) => {{
            if (!state.pointers.has(evt.pointerId)) return;
            const dragged = !!(state.drag && state.drag.moved);
            state.suppressNextClick = state.suppressNextClick || dragged;
            state.pointers.delete(evt.pointerId);
            if (state.pointers.size === 1) {{
              const [remaining] = Array.from(state.pointers.values());
              state.drag = {{
                x: remaining.x,
                y: remaining.y,
                moved: true,
                friction: storedPointerDragFriction(remaining),
              }};
              state.pinchDistance = null;
              state.pinchScale = state.scale;
            }} else if (state.pointers.size === 0) {{
              state.drag = null;
              state.pinchDistance = null;
              state.pinchScale = state.scale;
            }}
            setCursor("grab");
            try {{
              state.surface.releasePointerCapture(evt.pointerId);
            }} catch (_err) {{}}
          }});

          listen(document, "click", (evt) => {{
            if (!withinSurface(evt.target)) return;
            if (!state.suppressNextClick) return;
            state.suppressNextClick = false;
            evt.preventDefault();
            evt.stopPropagation();
          }}, {{capture: true}});
        }})();
        "#,
        viewport_id = viewport_id,
        surface_id = surface_id,
        canvas_id = canvas_id,
        zoom_min = ZOOM_MIN,
        zoom_max = ZOOM_MAX,
        touch_drag_friction = TOUCH_DRAG_FRICTION,
        fit_margin_px = GRAPH_FIT_MARGIN_PX,
        graph_width = graph_width,
        graph_height = graph_height,
        force_fit = if force_fit { "true" } else { "false" },
        viewport_focus_key = viewport_focus
            .map(|focus| format!(
                "{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
                focus.center_x,
                focus.center_y,
                focus.min_x,
                focus.max_x,
                focus.min_y,
                focus.max_y,
                focus.left_extent,
                focus.right_extent,
                focus.top_extent,
                focus.bottom_extent
            ))
            .unwrap_or_default(),
    ));
}
