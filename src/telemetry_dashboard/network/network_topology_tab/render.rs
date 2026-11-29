//! Endpoint rows, link and node rendering.
use super::*;

pub(crate) fn collect_endpoint_rows(
    nodes: &[NetworkTopologyNode],
    links: &[NetworkTopologyLink],
) -> Vec<(String, Vec<String>)> {
    let mut by_endpoint = BTreeMap::<String, Vec<String>>::new();
    let adjacency = link_adjacency_map(links);

    for node in nodes {
        for endpoint in &node.endpoints {
            if let Some(owner) = endpoint_owner_label(node, endpoint) {
                by_endpoint
                    .entry(endpoint.clone())
                    .or_default()
                    .push(owner.clone());
            }
        }

        if node.kind != NetworkTopologyNodeKind::Endpoint {
            continue;
        }

        let endpoint_name = node
            .endpoints
            .first()
            .cloned()
            .unwrap_or_else(|| node.label.clone());
        for owner in endpoint_route_owners(node, nodes, &adjacency, &endpoint_name) {
            by_endpoint
                .entry(endpoint_name.clone())
                .or_default()
                .push(owner);
        }
    }

    by_endpoint
        .into_iter()
        .map(|(endpoint, mut owners)| {
            owners.sort();
            owners.dedup();
            (endpoint, owners)
        })
        .collect()
}

pub(super) fn endpoint_route_owners(
    endpoint_node: &NetworkTopologyNode,
    nodes: &[NetworkTopologyNode],
    adjacency: &HashMap<String, Vec<String>>,
    endpoint_name: &str,
) -> Vec<String> {
    let mut owners = Vec::new();
    let mut queue = std::collections::VecDeque::<String>::new();
    let mut visited = HashSet::<String>::new();
    visited.insert(endpoint_node.id.clone());

    if let Some(neighbors) = adjacency.get(&endpoint_node.id) {
        for neighbor in neighbors {
            queue.push_back(neighbor.clone());
        }
    }

    while let Some(current) = queue.pop_front() {
        if !visited.insert(current.clone()) {
            continue;
        }
        let Some(node) = nodes.iter().find(|node| node.id == current) else {
            continue;
        };
        if let Some(owner) = endpoint_owner_label(node, endpoint_name) {
            owners.push(owner);
            continue;
        }
        if let Some(neighbors) = adjacency.get(&current) {
            for neighbor in neighbors {
                if !visited.contains(neighbor) {
                    queue.push_back(neighbor.clone());
                }
            }
        }
    }

    owners.sort();
    owners.dedup();
    owners
}

pub(super) fn endpoint_owner_label(
    node: &NetworkTopologyNode,
    endpoint_name: &str,
) -> Option<String> {
    match node.kind {
        NetworkTopologyNodeKind::Router | NetworkTopologyNodeKind::Board
            if node
                .endpoints
                .iter()
                .any(|endpoint| endpoint == endpoint_name) =>
        {
            Some(node.label.clone())
        }
        NetworkTopologyNodeKind::Endpoint | NetworkTopologyNodeKind::Side => None,
        _ => None,
    }
}

pub(super) fn render_link(
    link: &NetworkTopologyLink,
    node_labels: &HashMap<String, String>,
    placements: &HashMap<String, NodePlacement>,
    flow_animation_enabled: bool,
) -> Element {
    let Some(source) = placement_for(&link.source, placements) else {
        return rsx! { g {} };
    };
    let Some(target) = placement_for(&link.target, placements) else {
        return rsx! { g {} };
    };
    let (stroke, glow, dash) = link_style(link.status);
    let stroke = link_color(link, stroke);
    let glow = link_color(link, glow);
    let source_label = node_label(&link.source, node_labels);
    let target_label = node_label(&link.target, node_labels);
    let animated = flow_animation_enabled && !matches!(link.status, NetworkTopologyStatus::Offline);
    let dx = (target.x - source.x) as f32;
    let dy = (target.y - source.y) as f32;
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let ux = dx / len;
    let uy = dy / len;
    let nx = -dy / len;
    let ny = dx / len;
    let source_clearance = (source.size as f32 / 2.0 + GRAPH_LINK_NODE_CLEARANCE).min(len / 2.0);
    let target_clearance = (target.size as f32 / 2.0 + GRAPH_LINK_NODE_CLEARANCE).min(len / 2.0);
    let link_x1 = source.x as f32 + ux * source_clearance;
    let link_y1 = source.y as f32 + uy * source_clearance;
    let link_x2 = target.x as f32 - ux * target_clearance;
    let link_y2 = target.y as f32 - uy * target_clearance;
    let lane_offset = if len < 220.0 { 2.2 } else { 2.4 };
    let lane1_x1 = link_x1 + nx * lane_offset;
    let lane1_y1 = link_y1 + ny * lane_offset;
    let lane1_x2 = link_x2 + nx * lane_offset;
    let lane1_y2 = link_y2 + ny * lane_offset;
    let lane2_x1 = link_x1 - nx * lane_offset;
    let lane2_y1 = link_y1 - ny * lane_offset;
    let lane2_x2 = link_x2 - nx * lane_offset;
    let lane2_y2 = link_y2 - ny * lane_offset;
    let upload_color = match link.status {
        NetworkTopologyStatus::Online => "#38bdf8",
        NetworkTopologyStatus::Offline => "#ef4444",
        NetworkTopologyStatus::Simulated => "#8b5cf6",
    };
    let download_color = match link.status {
        NetworkTopologyStatus::Online => "#22c55e",
        NetworkTopologyStatus::Offline => "#f87171",
        NetworkTopologyStatus::Simulated => "#c084fc",
    };
    let upload_dur = if matches!(link.status, NetworkTopologyStatus::Simulated) {
        "1.6s"
    } else {
        "1.1s"
    };
    let download_dur = if matches!(link.status, NetworkTopologyStatus::Simulated) {
        "1.8s"
    } else {
        "1.25s"
    };
    let lane_dash = if matches!(link.status, NetworkTopologyStatus::Simulated) {
        "12 16"
    } else {
        "10 18"
    };
    let tooltip = format!(
        "{source_label} -> {target_label}: upload lane\n{target_label} -> {source_label}: download lane"
    );

    rsx! {
        g {
            if !animated {
                line {
                    x1: "{link_x1}",
                    y1: "{link_y1}",
                    x2: "{link_x2}",
                    y2: "{link_y2}",
                    stroke: "{glow}",
                    stroke_width: "10",
                    stroke_opacity: "0.15",
                    stroke_linecap: "round",
                }
            }
            if !animated {
                line {
                    x1: "{link_x1}",
                    y1: "{link_y1}",
                    x2: "{link_x2}",
                    y2: "{link_y2}",
                    stroke: "{stroke}",
                    stroke_width: "3",
                    stroke_dasharray: "{dash}",
                    stroke_linecap: "round",
                }
            }
            if animated {
                g {
                    line {
                        x1: "{link_x1}",
                        y1: "{link_y1}",
                        x2: "{link_x2}",
                        y2: "{link_y2}",
                        stroke: "{glow}",
                        stroke_width: "8.5",
                        stroke_opacity: "0.12",
                        stroke_linecap: "round",
                    }
                    line {
                        x1: "{link_x1}",
                        y1: "{link_y1}",
                        x2: "{link_x2}",
                        y2: "{link_y2}",
                        stroke: "{GRAPH_LINK_CHANNEL_COLOR}",
                        stroke_width: "6",
                        stroke_opacity: "1.0",
                        stroke_linecap: "round",
                    }
                    line {
                        x1: "{lane1_x1}",
                        y1: "{lane1_y1}",
                        x2: "{lane1_x2}",
                        y2: "{lane1_y2}",
                        stroke: "{upload_color}",
                        stroke_width: "2.5",
                        stroke_dasharray: "{lane_dash}",
                        stroke_dashoffset: "0",
                        stroke_linecap: "round",
                        stroke_opacity: "0.92",
                        style: "animation:gs26-network-flow-forward {upload_dur} linear infinite;"
                    }
                    line {
                        x1: "{lane2_x1}",
                        y1: "{lane2_y1}",
                        x2: "{lane2_x2}",
                        y2: "{lane2_y2}",
                        stroke: "{download_color}",
                        stroke_width: "2.5",
                        stroke_dasharray: "{lane_dash}",
                        stroke_dashoffset: "-28",
                        stroke_linecap: "round",
                        stroke_opacity: "0.92",
                        style: "animation:gs26-network-flow-reverse {download_dur} linear infinite;"
                    }
                }
            }
            title { "{tooltip}" }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_node(
    theme: &ThemeConfig,
    node: &NetworkTopologyNode,
    neighbor_labels: Option<&Vec<String>>,
    placements: &HashMap<String, NodePlacement>,
    graph_width: i32,
    packet_stats: Option<&NodePacketStats>,
    packet_pulse_serial: Option<u64>,
    expanded_node_id: Signal<Option<String>>,
) -> Element {
    let Some(placement) = placement_for(&node.id, placements) else {
        return rsx! { div {} };
    };
    let (ring, bg, fg, chip_bg, chip_fg, status_label) = node_style(theme, node.status);
    let neighbors = neighbor_labels.cloned().unwrap_or_default();
    let is_expanded = expanded_node_id
        .read()
        .as_ref()
        .map(|id| id == &node.id)
        .unwrap_or(false);
    let kind = match node.kind {
        NetworkTopologyNodeKind::Router => "Router",
        NetworkTopologyNodeKind::Endpoint => "Endpoint",
        NetworkTopologyNodeKind::Side => "Side",
        NetworkTopologyNodeKind::Board => "Board",
    };
    let outline = if is_expanded {
        "3px solid rgba(255,255,255,0.18)"
    } else {
        "none"
    };
    let panel_left = if placement.x > (graph_width / 2) {
        "auto"
    } else {
        "calc(100% + 14px)"
    };
    let panel_right = if placement.x > (graph_width / 2) {
        "calc(100% + 14px)"
    } else {
        "auto"
    };
    let node_z_index = if is_expanded { "20" } else { "2" };
    let packet_count_label = packet_stats.map(|stats| format_packet_count(stats.total_packets()));
    let age_label = format_seen_age(node.current_age_ms(super::super::monotonic_now_ms() as i64));
    let last_seen = node
        .last_seen_ms
        .and_then(|timestamp| i64::try_from(timestamp).ok())
        .map(super::super::format_timestamp_ms_clock)
        .unwrap_or_else(|| "Never observed".to_string());

    rsx! {
        div {
            "data-network-node": "true",
            style: "position:absolute; left:{placement.x}px; top:{placement.y}px; width:{placement.size}px; height:{placement.size}px; transform:translate(-50%, -50%); \
                    border-radius:999px; border:2px solid {ring}; background:{bg}; color:{fg}; box-shadow:0 24px 50px rgba(2, 6, 23, 0.48); \
                    display:flex; flex-direction:column; align-items:center; justify-content:center; text-align:center; padding:14px; gap:6px; cursor:pointer; \
                    outline:{outline}; z-index:{node_z_index};",
            onclick: {
                let node_id = node.id.clone();
                let mut expanded_node_id = expanded_node_id;
                move |_| {
                    let next = match expanded_node_id.read().as_ref() {
                        Some(current) if current == &node_id => None,
                        _ => Some(node_id.clone()),
                    };
                    expanded_node_id.set(next);
                }
            },
            if let Some(serial) = packet_pulse_serial {
                div {
                    key: "packet-pulse-{node.id}-{serial}",
                    style: "position:absolute; inset:-18px; border-radius:999px; border:3px solid rgba(125, 211, 252, 0); box-shadow:0 0 8px rgba(56, 189, 248, 0), inset 0 0 6px rgba(14, 165, 233, 0); transform-origin:center; animation:gs26-network-node-packet-pulse 3.2s linear both; pointer-events:none;",
                }
            }
            div { style: "font-size:0.95rem; font-weight:800; line-height:1.1;", "{node.label}" }
            if let Some(sender_id) = &node.sender_id {
                div { style: "font-size:0.72rem; color:#93c5fd; text-transform:uppercase; letter-spacing:0.08em;", "{sender_id}" }
            } else {
                div { style: "font-size:0.72rem; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.08em;", "{kind}" }
            }
            span {
                style: "padding:2px 8px; border-radius:999px; background:{chip_bg}; color:{chip_fg}; font-size:0.7rem; font-weight:700;",
                "{status_label}"
            }
            div { style: "font-size:0.65rem; color:{theme.text_muted}; line-height:1.2;", "{age_label}" }
            div {
                style: "font-size:0.68rem; color:{theme.text_muted}; max-width:100%; line-height:1.2;",
                if let Some(packet_count_label) = packet_count_label.as_ref() {
                    "{packet_count_label} packet(s)"
                } else if node.endpoints.is_empty() {
                    "Tap for details"
                } else {
                    "{node.endpoints.len()} endpoint(s)"
                }
            }
            if is_expanded {
                div {
                    "data-network-panel": "true",
                    style: "position:absolute; left:{panel_left}; right:{panel_right}; top:50%; transform:translateY(-50%); width:240px; padding:12px 14px; border-radius:14px; \
                            border:1px solid {theme.border}; background:{theme.panel_background}; box-shadow:0 20px 40px rgba(2, 6, 23, 0.55); z-index:4; text-align:left;",
                    div { style: "font-size:0.73rem; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.08em;", "{kind} details" }
                    div { style: "font-size:0.95rem; color:{theme.text_primary}; font-weight:700; margin:4px 0 10px 0;", "{node.label}" }
                    div { style: "font-size:0.8rem; color:{theme.text_secondary}; margin-bottom:8px;", "Last seen: {last_seen}" }
                    div { style: "font-size:0.8rem; color:{theme.text_secondary}; margin-bottom:12px;", "{age_label}" }
                    div { style: "font-size:0.73rem; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.08em; margin-bottom:8px;", "Packet stats" }
                    if let Some(stats) = packet_stats {
                        div { style: "display:flex; flex-direction:column; gap:6px; margin-bottom:12px;",
                            div {
                                style: "display:flex; justify-content:space-between; gap:10px; padding:6px 8px; border-radius:10px; border:1px solid {theme.border_soft}; background:{theme.panel_background_alt}; color:{theme.text_secondary}; font-size:0.8rem;",
                                span { "Network TX" }
                                span { style: "font-family:var(--gs-font-mono); color:{theme.text_primary};", "{format_packet_count(stats.packets_sent)} pkt / {format_byte_count(stats.bytes_sent)}" }
                            }
                            div {
                                style: "display:flex; justify-content:space-between; gap:10px; padding:6px 8px; border-radius:10px; border:1px solid {theme.border_soft}; background:{theme.panel_background_alt}; color:{theme.text_secondary}; font-size:0.8rem;",
                                span { "Network RX" }
                                span { style: "font-family:var(--gs-font-mono); color:{theme.text_primary};", "{format_packet_count(stats.packets_received)} pkt / {format_byte_count(stats.bytes_received)}" }
                            }
                        }
                    } else {
                        div { style: "font-size:0.82rem; color:{theme.text_muted}; margin-bottom:12px;", "No packets seen for this node sender yet." }
                    }
                    div { style: "font-size:0.73rem; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.08em; margin-bottom:8px;", "Known connections" }
                    if neighbors.is_empty() {
                        div { style: "font-size:0.82rem; color:{theme.text_muted}; margin-bottom:12px;", "No active links." }
                    } else {
                        div { style: "display:flex; flex-wrap:wrap; gap:6px; margin-bottom:12px;",
                            for neighbor in neighbors.iter() {
                                span {
                                    style: "padding:4px 8px; border-radius:999px; background:{theme.panel_background_alt}; border:1px solid {theme.border_soft}; color:{theme.text_secondary}; font-size:0.72rem;",
                                    "{neighbor}"
                                }
                            }
                        }
                    }
                    div { style: "font-size:0.73rem; color:{theme.text_muted}; text-transform:uppercase; letter-spacing:0.08em; margin-bottom:8px;", "Endpoints" }
                    if node.endpoints.is_empty() {
                        div { style: "font-size:0.82rem; color:{theme.text_muted};", "No discovered endpoints for this node." }
                    } else {
                        div { style: "display:flex; flex-direction:column; gap:6px; max-height:240px; overflow-y:auto; padding-right:4px;",
                            for endpoint in node.endpoints.iter() {
                                div {
                                    style: "padding:6px 8px; border-radius:10px; border:1px solid {theme.border_soft}; background:{theme.panel_background_alt}; color:{theme.text_secondary}; font-size:0.8rem;",
                                    "{endpoint}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn format_seen_age(age_ms: Option<u64>) -> String {
    let Some(age_ms) = age_ms else {
        return "Never observed".to_string();
    };
    let seconds = age_ms / 1_000;
    let age = if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3_600 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else if seconds < 86_400 {
        format!("{}h {}m", seconds / 3_600, (seconds % 3_600) / 60)
    } else {
        format!("{}d {}h", seconds / 86_400, (seconds % 86_400) / 3_600)
    };
    format!("Seen {age} ago")
}

pub(super) fn placement_for(
    id: &str,
    placements: &HashMap<String, NodePlacement>,
) -> Option<NodePlacement> {
    placements.get(id).copied()
}

pub(super) fn packet_stats_by_node(
    nodes: &[NetworkTopologyNode],
) -> HashMap<String, NodePacketStats> {
    nodes
        .iter()
        .filter_map(|node| {
            node.sender_id.as_ref()?;
            let stats = node.stats?;
            Some((
                node.id.clone(),
                NodePacketStats {
                    packets_sent: stats.packets_sent,
                    packets_received: stats.packets_received,
                    bytes_sent: stats.bytes_sent,
                    bytes_received: stats.bytes_received,
                },
            ))
        })
        .collect()
}

pub(super) fn node_packet_pulse_serials(
    nodes: &[NetworkTopologyNode],
    packet_stats: &HashMap<String, NodePacketStats>,
    animations_enabled: bool,
) -> HashMap<String, u64> {
    let node_ids = nodes
        .iter()
        .map(|node| node.id.clone())
        .collect::<HashSet<_>>();
    let now = current_millis();
    let mut active = HashMap::new();

    let Ok(mut pulses) = NODE_PACKET_PULSES.lock() else {
        return active;
    };

    pulses.retain(|id, _| node_ids.contains(id));
    for node in nodes {
        let count = packet_stats
            .get(&node.id)
            .map(NodePacketStats::total_packets)
            .unwrap_or(0);
        let pulse = pulses.entry(node.id.clone()).or_default();
        if count > pulse.last_count {
            if animations_enabled && now >= pulse.active_until_ms {
                pulse.serial = pulse.serial.saturating_add(1);
                pulse.active_until_ms = now.saturating_add(PACKET_PULSE_MS);
                pulse.last_count = count;
            } else if !animations_enabled {
                pulse.last_count = count;
                pulse.active_until_ms = 0;
            }
        }
        if animations_enabled && now < pulse.active_until_ms {
            active.insert(node.id.clone(), pulse.serial);
        }
    }

    active
}

pub(super) fn current_millis() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now().max(0.0) as u64
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0)
    }
}

pub(super) fn format_packet_count(total: u64) -> String {
    if total >= 1_000_000 {
        format!("{:.1}M", total as f64 / 1_000_000.0)
    } else if total >= 10_000 {
        format!("{:.1}k", total as f64 / 1_000.0)
    } else {
        total.to_string()
    }
}

pub(super) fn format_byte_count(total: u64) -> String {
    if total >= 1_000_000_000 {
        format!("{:.1} GB", total as f64 / 1_000_000_000.0)
    } else if total >= 1_000_000 {
        format!("{:.1} MB", total as f64 / 1_000_000.0)
    } else if total >= 1_000 {
        format!("{:.1} kB", total as f64 / 1_000.0)
    } else {
        format!("{total} B")
    }
}

pub(super) fn node_label(id: &str, node_labels: &HashMap<String, String>) -> String {
    node_labels
        .get(id)
        .cloned()
        .unwrap_or_else(|| id.to_string())
}

pub(super) fn neighbor_labels_for_node(
    node: &NetworkTopologyNode,
    links: &[NetworkTopologyLink],
    node_labels: &HashMap<String, String>,
) -> Vec<String> {
    let mut labels = Vec::new();
    for link in links {
        let other = if link.source == node.id {
            Some(link.target.as_str())
        } else if link.target == node.id {
            Some(link.source.as_str())
        } else {
            None
        };
        if let Some(other) = other {
            labels.push(node_label(other, node_labels));
        }
    }
    labels.sort();
    labels.dedup();
    if labels.len() > 4 {
        let remaining = labels.len() - 4;
        labels.truncate(4);
        labels.push(format!("+{remaining} more"));
    }
    labels
}
