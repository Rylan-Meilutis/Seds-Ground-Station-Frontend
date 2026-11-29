//! Topology caches, styles and the graph layout.
use super::*;

pub(super) fn topology_cache_hash(snapshot: &NetworkTopologyMsg, vertical_layout: bool) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    vertical_layout.hash(&mut hasher);
    for node in &snapshot.nodes {
        node.id.hash(&mut hasher);
        node.label.hash(&mut hasher);
        node.kind.hash(&mut hasher);
        node.status.hash(&mut hasher);
        node.sender_id.hash(&mut hasher);
        node.endpoints.hash(&mut hasher);
    }
    for link in &snapshot.links {
        link.source.hash(&mut hasher);
        link.target.hash(&mut hasher);
        link.status.hash(&mut hasher);
        link.label.hash(&mut hasher);
    }
    hasher.finish()
}

pub(super) fn topology_derived_cached(
    snapshot: &NetworkTopologyMsg,
    vertical_layout: bool,
    cache_hash: u64,
) -> TopologyDerived {
    let cached_layout = if let Ok(cache) = TOPOLOGY_DERIVED_CACHE.lock()
        && let Some((cached_hash, derived)) = cache.as_ref()
        && *cached_hash == cache_hash
    {
        Some(derived.clone())
    } else {
        None
    };

    let visible_node_ids = cached_layout
        .as_ref()
        .map(|derived| derived.visible_node_ids.clone())
        .unwrap_or_else(|| {
            snapshot
                .nodes
                .iter()
                .filter(|node| {
                    !matches!(
                        node.kind,
                        NetworkTopologyNodeKind::Endpoint | NetworkTopologyNodeKind::Side
                    )
                })
                .map(|node| node.id.clone())
                .collect::<HashSet<_>>()
        });
    let graph_nodes = snapshot
        .nodes
        .iter()
        .filter(|node| visible_node_ids.contains(&node.id))
        .cloned()
        .collect::<Vec<_>>();
    let graph_links = collapse_visible_links(&snapshot.nodes, &snapshot.links, &visible_node_ids);

    let layout_derived = if let Some(cached_layout) = cached_layout {
        cached_layout
    } else {
        let graph_layout = compute_graph_layout(&graph_nodes, &graph_links, vertical_layout);
        let router_placement = graph_nodes
            .iter()
            .find(|node| node.kind == NetworkTopologyNodeKind::Router)
            .and_then(|node| graph_layout.placements.get(&node.id).copied());
        let graph_bounds = graph_layout
            .placements
            .values()
            .fold(None::<(i32, i32, i32, i32)>, |acc, placement| {
                let left = placement.x - placement.size / 2;
                let right = placement.x + placement.size / 2;
                let top = placement.y - placement.size / 2;
                let bottom = placement.y + placement.size / 2;
                match acc {
                    Some((min_x, max_x, min_y, max_y)) => Some((
                        min_x.min(left),
                        max_x.max(right),
                        min_y.min(top),
                        max_y.max(bottom),
                    )),
                    None => Some((left, right, top, bottom)),
                }
            })
            .unwrap_or((0, graph_layout.width, 0, graph_layout.height));
        let (bound_min_x, bound_max_x, bound_min_y, bound_max_y) = graph_bounds;
        let render_width = (bound_max_x - bound_min_x).max(1);
        let render_height = (bound_max_y - bound_min_y).max(1);
        let render_placements = graph_layout
            .placements
            .iter()
            .map(|(id, placement)| {
                (
                    id.clone(),
                    NodePlacement {
                        x: placement.x - bound_min_x,
                        y: placement.y - bound_min_y,
                        size: placement.size,
                    },
                )
            })
            .collect::<HashMap<_, _>>();
        let viewport_focus = router_placement.map(|router| {
            let router_radius = router.size / 2;
            GraphViewportFocus {
                center_x: router.x - bound_min_x,
                center_y: router.y - bound_min_y,
                min_x: 0,
                max_x: bound_max_x - bound_min_x,
                min_y: 0,
                max_y: bound_max_y - bound_min_y,
                left_extent: (router.x - bound_min_x).max(router_radius),
                right_extent: (bound_max_x - router.x).max(router_radius),
                top_extent: (router.y - bound_min_y).max(router_radius),
                bottom_extent: (bound_max_y - router.y).max(router_radius),
            }
        });
        let node_labels = snapshot
            .nodes
            .iter()
            .map(|node| (node.id.clone(), node.label.clone()))
            .collect::<HashMap<_, _>>();
        let neighbor_labels_by_id = graph_nodes
            .iter()
            .map(|node| {
                (
                    node.id.clone(),
                    neighbor_labels_for_node(node, &graph_links, &node_labels),
                )
            })
            .collect::<HashMap<_, _>>();

        let layout_derived = TopologyLayoutDerived {
            visible_node_ids,
            render_placements,
            node_labels,
            neighbor_labels_by_id,
            render_width,
            render_height,
            viewport_focus,
        };
        if let Ok(mut cache) = TOPOLOGY_DERIVED_CACHE.lock() {
            *cache = Some((cache_hash, layout_derived.clone()));
        }
        layout_derived
    };

    TopologyDerived {
        graph_nodes,
        graph_links,
        render_placements: layout_derived.render_placements,
        node_labels: layout_derived.node_labels,
        neighbor_labels_by_id: layout_derived.neighbor_labels_by_id,
        render_width: layout_derived.render_width,
        render_height: layout_derived.render_height,
        viewport_focus: layout_derived.viewport_focus,
    }
}

pub(super) fn packet_stats_cache_hash(nodes: &[NetworkTopologyNode]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for node in nodes {
        node.id.hash(&mut hasher);
        node.sender_id.hash(&mut hasher);
        node.stats.hash(&mut hasher);
    }
    hasher.finish()
}

pub(super) fn packet_stats_by_node_cached(
    nodes: &[NetworkTopologyNode],
    topology_hash: u64,
) -> HashMap<String, NodePacketStats> {
    let packet_hash = packet_stats_cache_hash(nodes);
    if let Ok(cache) = TOPOLOGY_PACKET_STATS_CACHE.lock()
        && let Some((cached_topology_hash, cached_packet_hash, stats)) = cache.as_ref()
        && *cached_topology_hash == topology_hash
        && *cached_packet_hash == packet_hash
    {
        return stats.clone();
    }

    let stats = packet_stats_by_node(nodes);
    if let Ok(mut cache) = TOPOLOGY_PACKET_STATS_CACHE.lock() {
        *cache = Some((topology_hash, packet_hash, stats.clone()));
    }
    stats
}

pub(super) fn link_style(
    status: NetworkTopologyStatus,
) -> (&'static str, &'static str, &'static str) {
    match status {
        NetworkTopologyStatus::Online => ("#38bdf8", "#67e8f9", ""),
        NetworkTopologyStatus::Offline => ("#ef4444", "#fca5a5", "8 8"),
        NetworkTopologyStatus::Simulated => ("#38bdf8", "#67e8f9", ""),
    }
}

pub(super) fn link_color(link: &NetworkTopologyLink, default: &'static str) -> &'static str {
    let _ = link;
    default
}

pub(super) fn node_style(
    theme: &ThemeConfig,
    status: NetworkTopologyStatus,
) -> (
    &'static str,
    String,
    &'static str,
    String,
    &'static str,
    &'static str,
) {
    match status {
        NetworkTopologyStatus::Online => (
            "#22c55e",
            format!(
                "radial-gradient(circle at 30% 30%, #14532d 0%, {} 72%)",
                theme.panel_background
            ),
            "#dcfce7",
            "rgba(34, 197, 94, 0.18)".to_string(),
            "#bbf7d0",
            "Online",
        ),
        NetworkTopologyStatus::Offline => (
            "#ef4444",
            format!(
                "radial-gradient(circle at 30% 30%, #4c0519 0%, {} 72%)",
                theme.panel_background
            ),
            "#fee2e2",
            "rgba(239, 68, 68, 0.18)".to_string(),
            "#fecaca",
            "Offline",
        ),
        NetworkTopologyStatus::Simulated => (
            "#22c55e",
            format!(
                "radial-gradient(circle at 30% 30%, #14532d 0%, {} 72%)",
                theme.panel_background
            ),
            "#dcfce7",
            "rgba(34, 197, 94, 0.18)".to_string(),
            "#bbf7d0",
            "Online",
        ),
    }
}

pub(super) fn node_size(kind: NetworkTopologyNodeKind) -> i32 {
    match kind {
        NetworkTopologyNodeKind::Router => 220,
        NetworkTopologyNodeKind::Side => 144,
        NetworkTopologyNodeKind::Board => 164,
        NetworkTopologyNodeKind::Endpoint => 120,
    }
}

pub(super) fn estimated_label_lines(node: &NetworkTopologyNode) -> i32 {
    let chars_per_line = match node.kind {
        NetworkTopologyNodeKind::Router => 18,
        NetworkTopologyNodeKind::Side => 14,
        NetworkTopologyNodeKind::Board => 13,
        NetworkTopologyNodeKind::Endpoint => 12,
    };
    let mut lines = 1_i32;
    let mut current = 0_i32;
    for word in node.label.split_whitespace() {
        let word_len = word.chars().count() as i32;
        if current == 0 {
            current = word_len;
            continue;
        }
        if current + 1 + word_len > chars_per_line {
            lines += 1;
            current = word_len;
        } else {
            current += 1 + word_len;
        }
    }
    lines.max(1)
}

pub(super) fn node_diameter(node: &NetworkTopologyNode) -> i32 {
    let base = node_size(node.kind);
    let extra_label_height = (estimated_label_lines(node) - 2).max(0) * 18;
    let endpoint_extra = if node.endpoints.is_empty() { 0 } else { 10 };
    let sender_extra = if node.sender_id.is_some() { 0 } else { 6 };
    base + extra_label_height + endpoint_extra + sender_extra
}

pub(super) fn stack_height(nodes: &[&NetworkTopologyNode], node_gap: i32) -> i32 {
    if nodes.is_empty() {
        return 0;
    }
    nodes.iter().map(|node| node_diameter(node)).sum::<i32>() + node_gap * (nodes.len() as i32 - 1)
}

pub(super) fn collapse_visible_links(
    nodes: &[NetworkTopologyNode],
    links: &[NetworkTopologyLink],
    visible_node_ids: &HashSet<String>,
) -> Vec<NetworkTopologyLink> {
    // Collapse only observed paths through hidden side/endpoint nodes. Never
    // connect an isolated board to a guessed gateway or the local router.
    let hidden = nodes
        .iter()
        .filter(|node| !visible_node_ids.contains(&node.id))
        .map(|node| node.id.clone())
        .collect::<HashSet<_>>();
    let mut collapsed = BTreeMap::<(String, String), NetworkTopologyLink>::new();
    for source in visible_node_ids {
        let mut queue = std::collections::VecDeque::from([(
            source.clone(),
            NetworkTopologyStatus::Online,
            None::<String>,
        )]);
        let mut visited = HashSet::from([source.clone()]);
        while let Some((current, path_status, path_label)) = queue.pop_front() {
            for link in links {
                let other = if link.source == current {
                    &link.target
                } else if link.target == current {
                    &link.source
                } else {
                    continue;
                };
                if !visited.insert(other.clone()) {
                    continue;
                }
                let status = if path_status == NetworkTopologyStatus::Offline
                    || link.status == NetworkTopologyStatus::Offline
                {
                    NetworkTopologyStatus::Offline
                } else {
                    path_status.merged(link.status)
                };
                let label = path_label.clone().or_else(|| link.label.clone());
                if visible_node_ids.contains(other) {
                    let key = ordered_link_key(source.clone(), other.clone());
                    collapsed.entry(key.clone()).or_insert(NetworkTopologyLink {
                        source: key.0,
                        target: key.1,
                        label,
                        status,
                    });
                } else if hidden.contains(other) {
                    queue.push_back((other.clone(), status, label));
                }
            }
        }
    }
    collapsed.into_values().collect()
}

pub(super) fn ordered_link_key(a: String, b: String) -> (String, String) {
    if a < b { (a, b) } else { (b, a) }
}

pub(super) fn compute_graph_layout(
    nodes: &[NetworkTopologyNode],
    links: &[NetworkTopologyLink],
    vertical_layout: bool,
) -> GraphLayout {
    let layer_gap = 320_i32;
    let node_gap = 40_i32;
    let margin_x = 160_i32;
    let margin_y = 120_i32;

    if nodes.is_empty() {
        return GraphLayout {
            width: GRAPH_MIN_WIDTH,
            height: GRAPH_MIN_HEIGHT,
            placements: HashMap::new(),
        };
    }

    let mut adjacency = link_adjacency_map(links);
    for node in nodes {
        adjacency.entry(node.id.clone()).or_default();
    }

    let root_id = nodes
        .iter()
        .find(|node| node.kind == NetworkTopologyNodeKind::Router)
        .map(|node| node.id.clone())
        .unwrap_or_else(|| nodes[0].id.clone());

    let mut layer_map = HashMap::<String, usize>::new();
    let mut first_hop_by_node = HashMap::<String, Option<String>>::new();
    let mut queue = std::collections::VecDeque::<String>::new();
    layer_map.insert(root_id.clone(), 0);
    first_hop_by_node.insert(root_id.clone(), None);
    queue.push_back(root_id.clone());

    while let Some(node_id) = queue.pop_front() {
        let current_layer = layer_map.get(&node_id).copied().unwrap_or(0);
        let current_first_hop = first_hop_by_node.get(&node_id).cloned().unwrap_or(None);
        if let Some(neighbors) = adjacency.get(&node_id) {
            for neighbor in neighbors {
                if layer_map.contains_key(neighbor) {
                    continue;
                }
                let next_layer = current_layer + 1;
                let next_first_hop = if node_id == root_id {
                    Some(neighbor.clone())
                } else {
                    current_first_hop.clone()
                };
                layer_map.insert(neighbor.clone(), next_layer);
                first_hop_by_node.insert(neighbor.clone(), next_first_hop);
                queue.push_back(neighbor.clone());
            }
        }
    }

    let mut extra_roots = nodes
        .iter()
        .filter(|node| !layer_map.contains_key(&node.id))
        .map(|node| node.id.clone())
        .collect::<Vec<_>>();
    extra_roots.sort();

    for (branch_idx, id) in extra_roots.drain(..).enumerate() {
        // An earlier detached root may already have visited this component.
        // Reseeding every board flattens its observed chain and changes branch
        // assignment when telemetry arrives in a different order.
        if layer_map.contains_key(&id) {
            continue;
        }
        let synthetic_root = format!("__detached_{branch_idx}_{}", id);
        let start_layer = 1;
        layer_map.insert(id.clone(), start_layer);
        first_hop_by_node.insert(id.clone(), Some(synthetic_root.clone()));
        queue.push_back(id.clone());
        while let Some(node_id) = queue.pop_front() {
            let current_layer = layer_map.get(&node_id).copied().unwrap_or(start_layer);
            let current_first_hop = first_hop_by_node
                .get(&node_id)
                .cloned()
                .unwrap_or(Some(synthetic_root.clone()));
            if let Some(neighbors) = adjacency.get(&node_id) {
                for neighbor in neighbors {
                    if layer_map.contains_key(neighbor) {
                        continue;
                    }
                    layer_map.insert(neighbor.clone(), current_layer + 1);
                    first_hop_by_node.insert(neighbor.clone(), current_first_hop.clone());
                    queue.push_back(neighbor.clone());
                }
            }
        }
    }

    let mut branch_roots = first_hop_by_node
        .values()
        .filter_map(|value| value.clone())
        .collect::<Vec<_>>();
    branch_roots.sort();
    branch_roots.dedup();
    let mut branch_index_by_node = HashMap::<String, usize>::new();

    for (branch_idx, branch_root) in branch_roots.iter().enumerate() {
        for node in nodes {
            if first_hop_by_node
                .get(&node.id)
                .and_then(|value| value.as_ref())
                == Some(branch_root)
            {
                branch_index_by_node.insert(node.id.clone(), branch_idx);
            }
        }
    }

    let max_layer = layer_map.values().copied().max().unwrap_or(0);
    let mut layers = vec![Vec::<&NetworkTopologyNode>::new(); max_layer + 1];
    for node in nodes {
        let layer = layer_map.get(&node.id).copied().unwrap_or(0);
        layers[layer].push(node);
    }

    for layer_nodes in &mut layers {
        layer_nodes.sort_by(|a, b| {
            let kind_rank = |kind: NetworkTopologyNodeKind| match kind {
                NetworkTopologyNodeKind::Router => 0,
                NetworkTopologyNodeKind::Side => 1,
                NetworkTopologyNodeKind::Board => 2,
                NetworkTopologyNodeKind::Endpoint => 3,
            };
            kind_rank(a.kind)
                .cmp(&kind_rank(b.kind))
                .then_with(|| a.label.cmp(&b.label))
        });
    }

    let branch_count = branch_roots.len().max(1) as i32;
    let max_branch_stack_height = layers
        .iter()
        .map(|layer_nodes| {
            let mut counts = HashMap::<Option<usize>, Vec<&NetworkTopologyNode>>::new();
            for node in layer_nodes {
                let branch = branch_index_by_node.get(&node.id).copied();
                counts.entry(branch).or_default().push(*node);
            }
            counts
                .values()
                .map(|branch_nodes| stack_height(branch_nodes, node_gap))
                .max()
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0)
        .max(220);
    let branch_gap = max_branch_stack_height + 96;
    let content_height = ((branch_count - 1).max(0) * branch_gap) + max_branch_stack_height + 120;
    let total_height = (content_height + margin_y * 2).max(GRAPH_MIN_HEIGHT);
    let mut placements = HashMap::<String, NodePlacement>::new();
    let graph_center_y = total_height / 2;
    let branch_center_offset = (branch_count - 1) as f32 / 2.0;

    for (layer_idx, layer_nodes) in layers.iter().enumerate() {
        if layer_nodes.is_empty() {
            continue;
        }

        let mut by_branch = HashMap::<Option<usize>, Vec<&NetworkTopologyNode>>::new();
        for node in layer_nodes {
            let branch = if node.id == root_id {
                None
            } else {
                branch_index_by_node.get(&node.id).copied()
            };
            by_branch.entry(branch).or_default().push(*node);
        }

        let mut branch_keys = by_branch.keys().copied().collect::<Vec<_>>();
        branch_keys.sort_by(|a, b| match (a, b) {
            (Some(x), Some(y)) => x.cmp(y),
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });

        for branch_key in branch_keys {
            let Some(branch_nodes) = by_branch.get_mut(&branch_key) else {
                continue;
            };
            branch_nodes.sort_by(|a, b| a.label.cmp(&b.label));
            let branch_center_y = match branch_key {
                Some(branch_idx) => {
                    graph_center_y
                        + ((branch_idx as f32 - branch_center_offset) * branch_gap as f32) as i32
                }
                None => graph_center_y,
            };
            let stack_height = stack_height(branch_nodes, node_gap);
            let mut cursor_y = branch_center_y - (stack_height / 2);

            for node in branch_nodes.iter() {
                let size = node_diameter(node);
                let layer_axis = margin_x + layer_idx as i32 * layer_gap;
                let stack_axis = cursor_y + (size / 2);
                let (x, y) = if vertical_layout {
                    (stack_axis, layer_axis)
                } else {
                    (layer_axis, stack_axis)
                };
                placements.insert(node.id.clone(), NodePlacement { x, y, size });
                cursor_y += size + node_gap;
            }
        }
    }

    let rightmost = placements
        .values()
        .map(|placement| placement.x + placement.size / 2)
        .max()
        .unwrap_or(GRAPH_MIN_WIDTH - margin_x);
    let bottommost = placements
        .values()
        .map(|placement| placement.y + placement.size / 2)
        .max()
        .unwrap_or(GRAPH_MIN_HEIGHT - margin_y);
    let width = (rightmost + margin_x).max(GRAPH_MIN_WIDTH);
    let height = (bottommost + margin_y).max(GRAPH_MIN_HEIGHT);

    GraphLayout {
        width,
        height,
        placements,
    }
}
