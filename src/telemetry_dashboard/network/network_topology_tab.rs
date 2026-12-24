use dioxus::prelude::*;
use dioxus_signals::Signal;
use once_cell::sync::Lazy;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Mutex;

const GRAPH_VIEWPORT_ID: &str = "network-topology-viewport";
const GRAPH_SURFACE_ID: &str = "network-topology-surface";
const GRAPH_CANVAS_ID: &str = "network-topology-canvas";
const GRAPH_VIEWPORT_FULLSCREEN_ID: &str = "network-topology-viewport-fullscreen";
const GRAPH_SURFACE_FULLSCREEN_ID: &str = "network-topology-surface-fullscreen";
const GRAPH_CANVAS_FULLSCREEN_ID: &str = "network-topology-canvas-fullscreen";

use super::layout::{NetworkTabLayout, ThemeConfig};
use super::types::{
    NetworkTopologyLink, NetworkTopologyMsg, NetworkTopologyNode, NetworkTopologyNodeKind,
    NetworkTopologyStatus,
};
use super::{js_eval, translate_text};

mod drag;
use drag::*;
mod render;
pub(crate) use render::*;
mod graph_layout;
use graph_layout::*;

#[derive(Clone, Copy)]
struct NodePlacement {
    x: i32,
    y: i32,
    size: i32,
}

#[derive(Clone)]
struct GraphLayout {
    width: i32,
    height: i32,
    placements: HashMap<String, NodePlacement>,
}

#[derive(Clone, Copy)]
struct GraphViewportFocus {
    center_x: i32,
    center_y: i32,
    min_x: i32,
    max_x: i32,
    min_y: i32,
    max_y: i32,
    left_extent: i32,
    right_extent: i32,
    top_extent: i32,
    bottom_extent: i32,
}

#[derive(Clone, Copy, Default)]
struct NodePacketPulse {
    last_count: u64,
    active_until_ms: u64,
    serial: u64,
}

#[derive(Clone)]
struct NodePacketStats {
    packets_sent: u64,
    packets_received: u64,
    bytes_sent: u64,
    bytes_received: u64,
}

impl NodePacketStats {
    fn total_packets(&self) -> u64 {
        self.packets_sent.saturating_add(self.packets_received)
    }
}

#[derive(Clone)]
struct TopologyDerived {
    graph_nodes: Vec<NetworkTopologyNode>,
    graph_links: Vec<NetworkTopologyLink>,
    render_placements: HashMap<String, NodePlacement>,
    node_labels: HashMap<String, String>,
    neighbor_labels_by_id: HashMap<String, Vec<String>>,
    render_width: i32,
    render_height: i32,
    viewport_focus: Option<GraphViewportFocus>,
}

#[derive(Clone)]
struct TopologyLayoutDerived {
    visible_node_ids: HashSet<String>,
    render_placements: HashMap<String, NodePlacement>,
    node_labels: HashMap<String, String>,
    neighbor_labels_by_id: HashMap<String, Vec<String>>,
    render_width: i32,
    render_height: i32,
    viewport_focus: Option<GraphViewportFocus>,
}

static NODE_PACKET_PULSES: Lazy<Mutex<HashMap<String, NodePacketPulse>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));
static TOPOLOGY_DERIVED_CACHE: Lazy<Mutex<Option<(u64, TopologyLayoutDerived)>>> =
    Lazy::new(|| Mutex::new(None));
type TopologyPacketStatsCacheEntry = (u64, u64, HashMap<String, NodePacketStats>);
static TOPOLOGY_PACKET_STATS_CACHE: Lazy<Mutex<Option<TopologyPacketStatsCacheEntry>>> =
    Lazy::new(|| Mutex::new(None));

const GRAPH_MIN_WIDTH: i32 = 1080;
const GRAPH_MIN_HEIGHT: i32 = 720;
const EMBEDDED_GRAPH_MIN_HEIGHT: i32 = 520;
const PACKET_PULSE_MS: u64 = 3_400;
const ZOOM_MIN: f32 = 0.12;
const ZOOM_MAX: f32 = 2.2;
const ZOOM_STEP: f32 = 0.2;
const TOUCH_DRAG_FRICTION: f32 = 1.0;
const GRAPH_FIT_MARGIN_PX: i32 = 36;
const GRAPH_LINK_CHANNEL_COLOR: &str = "#243447";
const GRAPH_LINK_NODE_CLEARANCE: f32 = 7.0;

fn graph_viewport_style(
    theme: &ThemeConfig,
    min_height_px: i32,
    max_height: Option<&str>,
    fullscreen: bool,
) -> String {
    let size_constraints = if fullscreen {
        "flex:1; min-height:0;".to_string()
    } else {
        let mut style = "flex:1 1 auto; min-height:0; max-height:100%;".to_string();
        if let Some(max_height) = max_height {
            style.push_str(&format!(" max-height:{max_height};"));
        }
        let _ = min_height_px;
        style
    };
    format!(
        "{size_constraints} border:1px solid {border}; border-radius:20px; background:radial-gradient(circle at top, {panel_alt} 0%, {panel} 45%, {app} 100%); overflow:auto; cursor:grab; user-select:none; touch-action:none; -webkit-overflow-scrolling:touch; overscroll-behavior:contain; scrollbar-width:none; -ms-overflow-style:none; box-shadow:0 24px 60px rgba(0,0,0,0.45);",
        border = theme.border,
        panel_alt = theme.panel_background_alt,
        panel = theme.panel_background,
        app = theme.app_background,
    )
}

fn link_adjacency_map(links: &[NetworkTopologyLink]) -> HashMap<String, Vec<String>> {
    let mut adjacency = HashMap::<String, Vec<String>>::new();
    for link in links {
        adjacency
            .entry(link.source.clone())
            .or_default()
            .push(link.target.clone());
        adjacency
            .entry(link.target.clone())
            .or_default()
            .push(link.source.clone());
    }
    adjacency
}

#[component]
pub fn NetworkTopologyTab(
    topology: Signal<NetworkTopologyMsg>,
    ws_connected: bool,
    layout: NetworkTabLayout,
    flow_animation_enabled: bool,
    vertical_layout: bool,
    theme: ThemeConfig,
) -> Element {
    use_drop(|| {
        js_eval("window.__gs26NetworkGraphState?.dispose?.();");
    });
    let snapshot = topology.read();
    // Advance age labels between topology updates without rebuilding layout.
    let mut age_tick = use_signal(|| 0_u64);
    // The link flow and packet pulse CSS animations stop while the page is
    // hidden: a running one restyles the graph every frame the webview draws,
    // and the native apps' webviews may keep drawing a page the app reports
    // hidden (docs/hidden-page.md).
    let mut animations_paused = use_signal(|| false);
    use_future(move || async move {
        loop {
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(1_000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            // Hidden, the animations pause and the labels wait, with no timer
            // in the browser, until the page shows; then they update at once.
            if !super::dashboard_page_visible() {
                animations_paused.set(true);
                crate::telemetry_dashboard::live_diagrams::pace::until_visible().await;
                animations_paused.set(false);
            }
            let next = age_tick.peek().wrapping_add(1);
            age_tick.set(next);
        }
    });
    let _age_tick = *age_tick.read();
    let animations_paused = *animations_paused.read();
    let expanded_node_id = use_signal(|| None::<String>);
    let mut is_fullscreen = use_signal(|| false);
    let title = layout
        .title
        .unwrap_or_else(|| "Network Topology".to_string());
    let topology_hash = topology_cache_hash(&snapshot, vertical_layout);
    let derived = topology_derived_cached(&snapshot, vertical_layout, topology_hash);
    let packet_stats = packet_stats_by_node_cached(&derived.graph_nodes, topology_hash);
    let packet_pulses =
        node_packet_pulse_serials(&derived.graph_nodes, &packet_stats, flow_animation_enabled);
    let viewport_id = if *is_fullscreen.read() {
        GRAPH_VIEWPORT_FULLSCREEN_ID
    } else {
        GRAPH_VIEWPORT_ID
    };
    let surface_id = if *is_fullscreen.read() {
        GRAPH_SURFACE_FULLSCREEN_ID
    } else {
        GRAPH_SURFACE_ID
    };
    let canvas_id = if *is_fullscreen.read() {
        GRAPH_CANVAS_FULLSCREEN_ID
    } else {
        GRAPH_CANVAS_ID
    };
    let last_view_setup_signature = use_signal(|| None::<u64>);
    let last_view_setup_fullscreen = use_signal(|| None::<bool>);

    {
        let is_fullscreen = is_fullscreen;
        let mut last_view_setup_signature = last_view_setup_signature;
        let mut last_view_setup_fullscreen = last_view_setup_fullscreen;
        use_effect(move || {
            let fullscreen = *is_fullscreen.read();
            let viewport_id = if fullscreen {
                GRAPH_VIEWPORT_FULLSCREEN_ID
            } else {
                GRAPH_VIEWPORT_ID
            };
            let surface_id = if fullscreen {
                GRAPH_SURFACE_FULLSCREEN_ID
            } else {
                GRAPH_SURFACE_ID
            };
            let canvas_id = if fullscreen {
                GRAPH_CANVAS_FULLSCREEN_ID
            } else {
                GRAPH_CANVAS_ID
            };
            let next_signature = graph_view_setup_signature(
                fullscreen,
                viewport_id,
                surface_id,
                canvas_id,
                derived.render_width,
                derived.render_height,
                derived.viewport_focus,
            );
            let previous = *last_view_setup_signature.read();
            let previous_fullscreen = *last_view_setup_fullscreen.read();
            if previous == Some(next_signature) {
                return;
            }
            last_view_setup_signature.set(Some(next_signature));
            last_view_setup_fullscreen.set(Some(fullscreen));
            install_drag_handlers(
                fullscreen,
                viewport_id,
                surface_id,
                canvas_id,
                derived.render_width,
                derived.render_height,
                derived.viewport_focus,
                previous.is_none() || previous_fullscreen != Some(fullscreen),
            );
        });
    }

    let fullscreen_state = *is_fullscreen.read();

    let on_toggle_fullscreen = move |_| {
        let next = !*is_fullscreen.read();
        is_fullscreen.set(next);
    };

    rsx! {
        style {
            {r#"
            #network-topology-viewport::-webkit-scrollbar,
            #network-topology-viewport-fullscreen::-webkit-scrollbar {
                display: none;
                width: 0;
                height: 0;
            }
            @keyframes gs26-network-node-packet-pulse {
                0% {
                    opacity: 0;
                    transform: scale(0.88);
                    border-color: rgba(125, 211, 252, 0.1);
                    box-shadow: 0 0 10px rgba(56, 189, 248, 0.08), inset 0 0 8px rgba(14, 165, 233, 0.06);
                }
                24% {
                    opacity: 0.9;
                    transform: scale(1.02);
                    border-color: rgba(125, 211, 252, 0.95);
                    box-shadow: 0 0 44px rgba(56, 189, 248, 0.48), inset 0 0 24px rgba(14, 165, 233, 0.24);
                }
                100% {
                    opacity: 0;
                    transform: scale(1.48);
                    border-color: rgba(125, 211, 252, 0);
                    box-shadow: 0 0 8px rgba(56, 189, 248, 0), inset 0 0 6px rgba(14, 165, 233, 0);
                }
            }
            [data-animations-paused=true] * {
                animation-play-state: paused !important;
            }
            @keyframes gs26-network-flow-forward {
                from {
                    stroke-dashoffset: 0;
                }
                to {
                    stroke-dashoffset: -28;
                }
            }
            @keyframes gs26-network-flow-reverse {
                from {
                    stroke-dashoffset: -28;
                }
                to {
                    stroke-dashoffset: 0;
                }
            }
            "#}
        }
        if *is_fullscreen.read() {
            div {
                key: "network-fullscreen-{fullscreen_state}",
                style: "position:fixed; inset:0; z-index:9999; padding:16px; background:{theme.overlay_background}; display:flex; flex-direction:column; gap:12px;",
                div {
                    style: "display:flex; align-items:center; gap:12px; flex-wrap:wrap; justify-content:space-between;",
                    h2 { style: "margin:0; color:{theme.main_tab_accents.get(\"network-topology\").map(String::as_str).unwrap_or(theme.info_accent.as_str())};", "{title}" }
                    div {
                        style: "display:flex; align-items:center; gap:10px; color:{theme.text_secondary}; flex-wrap:wrap;",
                        button {
                            style: zoom_button_style(&theme),
                            onclick: move |_| graph_zoom_delta(-ZOOM_STEP),
                            "{translate_text(\"Zoom Out\")}"
                        }
                        button {
                            style: zoom_button_style(&theme),
                            onclick: move |_| graph_zoom_reset(),
                            "{translate_text(\"Reset\")}"
                        }
                        button {
                            style: zoom_button_style(&theme),
                            onclick: move |_| graph_zoom_delta(ZOOM_STEP),
                            "{translate_text(\"Zoom In\")}"
                        }
                        button {
                            style: "padding:6px 12px; border-radius:999px; border:1px solid {theme.info_accent}; background:{theme.info_background}; color:{theme.info_text}; font-size:0.85rem; cursor:pointer;",
                            onclick: on_toggle_fullscreen,
                            "{translate_text(\"Exit full screen\")}"
                        }
                    }
                }
                p {
                    style: "margin:0; color:{theme.text_muted}; font-size:0.95rem;",
                    if !ws_connected {
                        "{translate_text(\"Disconnected from Ground Station. Topology snapshot is frozen.\")}"
                    } else {
                        "{translate_text(\"Topology graph is built from Ground Station topology and live node/link status.\")}"
                    }
                }
                div {
                    style: "{graph_viewport_style(&theme, EMBEDDED_GRAPH_MIN_HEIGHT, None, true)}",
                    id: "{viewport_id}",
                    {render_graph_surface(&theme, surface_id, canvas_id, derived.render_width, derived.render_height, &derived.graph_links, &derived.graph_nodes, &derived.node_labels, &derived.neighbor_labels_by_id, &derived.render_placements, &packet_stats, &packet_pulses, flow_animation_enabled, animations_paused, expanded_node_id)}
                }
            }
        } else {
            div {
                key: "network-embedded-{fullscreen_state}",
                style: "display:flex; flex:1 1 auto; flex-direction:column; gap:12px; width:100%; height:100%; max-height:100%; min-height:0; box-sizing:border-box; overflow:hidden; padding:10px 14px 14px 14px;",
                div { class: "gs26-info-heading",
                    h2 { style: "color:{theme.text_primary};", "{title}" }
                    crate::telemetry_dashboard::settings::info_modal::InfoButton {
                        title: title.clone(),
                        body: format!(
                            "{}\n\n{}",
                            translate_text("Router graph is built from the Ground Station RAN topology and live board/link status."),
                            translate_text("Pinch or drag to navigate"),
                        ),
                    }
                }
                if !ws_connected {
                    p { class: "gs-notice gs-notice--warn",
                        "{translate_text(\"Disconnected from Ground Station. Topology snapshot is frozen.\")}"
                    }
                }
                div {
                    class: "gs-btn-row",
                    style: "color:{theme.text_secondary};",
                    button {
                        style: zoom_button_style(&theme),
                        onclick: move |_| graph_zoom_delta(-ZOOM_STEP),
                        "{translate_text(\"Zoom Out\")}"
                    }
                    button {
                        style: zoom_button_style(&theme),
                        onclick: move |_| graph_zoom_reset(),
                        "{translate_text(\"Reset\")}"
                    }
                    button {
                        style: zoom_button_style(&theme),
                        onclick: move |_| graph_zoom_delta(ZOOM_STEP),
                        "{translate_text(\"Zoom In\")}"
                    }
                    button {
                        class: "gs26-network-fullscreen",
                        style: "padding:6px 10px; border-radius:10px; border:1px solid {theme.info_accent}; background:{theme.info_background}; color:{theme.info_text}; font-size:0.82rem; cursor:pointer;",
                        onclick: on_toggle_fullscreen,
                        "{translate_text(\"Full screen\")}"
                    }
                }

                div {
                    id: "{viewport_id}",
                    style: "padding:8px; {graph_viewport_style(&theme, EMBEDDED_GRAPH_MIN_HEIGHT, None, false)}",
                    {render_graph_surface(&theme, surface_id, canvas_id, derived.render_width, derived.render_height, &derived.graph_links, &derived.graph_nodes, &derived.node_labels, &derived.neighbor_labels_by_id, &derived.render_placements, &packet_stats, &packet_pulses, flow_animation_enabled, animations_paused, expanded_node_id)}
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_graph_surface(
    theme: &ThemeConfig,
    surface_id: &str,
    canvas_id: &str,
    render_width: i32,
    render_height: i32,
    graph_links: &[NetworkTopologyLink],
    graph_nodes: &[NetworkTopologyNode],
    node_labels: &HashMap<String, String>,
    neighbor_labels_by_id: &HashMap<String, Vec<String>>,
    render_placements: &HashMap<String, NodePlacement>,
    packet_stats: &HashMap<String, NodePacketStats>,
    packet_pulses: &HashMap<String, u64>,
    flow_animation_enabled: bool,
    animations_paused: bool,
    expanded_node_id: Signal<Option<String>>,
) -> Element {
    rsx! {
        div {
            id: "{surface_id}",
            "data-animations-paused": "{animations_paused}",
            style: "position:relative; width:{render_width}px; height:{render_height}px; min-width:{render_width}px; min-height:{render_height}px;",
            div {
                id: "{canvas_id}",
                style: "position:absolute; inset:0 auto auto 0; width:{render_width}px; height:{render_height}px; transform:scale(1); transform-origin:top left; isolation:isolate;",
                svg {
                    width: "{render_width}",
                    height: "{render_height}",
                    view_box: "0 0 {render_width} {render_height}",
                    style: "position:absolute; inset:0; overflow:visible; z-index:0; pointer-events:none;",
                    for link in graph_links.iter() {
                        {render_link(link, node_labels, render_placements, flow_animation_enabled)}
                    }
                }

                for node in graph_nodes.iter() {
                    {render_node(
                        theme,
                        node,
                        neighbor_labels_by_id.get(&node.id),
                        render_placements,
                        render_width,
                        packet_stats.get(&node.id),
                        packet_pulses.get(&node.id).copied(),
                        expanded_node_id,
                    )}
                }
            }
        }
    }
}

fn zoom_button_style(theme: &ThemeConfig) -> String {
    format!(
        "height:auto!important; line-height:1.4!important; padding:6px 10px; border-radius:10px; border:1px solid {}; background:{}; color:{}; font-size:0.82rem; cursor:pointer;",
        theme.button_border, theme.button_background, theme.button_text
    )
}

fn graph_zoom_delta(delta: f32) {
    js_eval(&format!(
        r#"
        (function() {{
          if (typeof window.__gs26NetworkGraphZoomDelta === "function") {{
            window.__gs26NetworkGraphZoomDelta({delta});
          }}
        }})();
        "#
    ));
}

fn graph_zoom_reset() {
    js_eval(
        r#"
        (function() {
          if (typeof window.__gs26NetworkGraphZoomReset === "function") {
            window.__gs26NetworkGraphZoomReset();
          }
        })();
        "#,
    );
}

#[cfg(test)]
mod timing_tests;
