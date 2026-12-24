use super::*;

#[test]
fn detached_observed_chain_keeps_its_layers_when_node_order_changes() {
    let node = |id: &str, kind: &str| -> NetworkTopologyNode {
        serde_json::from_value(serde_json::json!({
            "id":id,"label":id,"kind":kind,"status":"online","group":"board",
            "sender_id":id,"detail":null
        }))
        .unwrap()
    };
    let mut nodes = vec![
        node("gs", "router"),
        node("a", "board"),
        node("b", "board"),
        node("c", "board"),
    ];
    let links = [("a", "b"), ("b", "c")].map(|(source, target)| NetworkTopologyLink {
        source: source.into(),
        target: target.into(),
        label: None,
        status: NetworkTopologyStatus::Online,
    });
    let first = compute_graph_layout(&nodes, &links, false);
    assert!(first.placements["a"].x < first.placements["b"].x);
    assert!(first.placements["b"].x < first.placements["c"].x);
    nodes.reverse();
    let reordered = compute_graph_layout(&nodes, &links, false);
    for node in &nodes {
        let a = first.placements[&node.id];
        let b = reordered.placements[&node.id];
        assert_eq!((a.x, a.y, a.size), (b.x, b.y, b.size));
    }
}

#[test]
fn age_labels_distinguish_unknown_and_recent_boards() {
    assert_eq!(format_seen_age(None), "Never observed");
    assert_eq!(format_seen_age(Some(0)), "Seen 0s ago");
    assert_eq!(format_seen_age(Some(12_000)), "Seen 12s ago");
    assert_eq!(format_seen_age(Some(65_000)), "Seen 1m 5s ago");
    assert_eq!(format_seen_age(Some(3_660_000)), "Seen 1h 1m ago");
    assert_eq!(format_seen_age(Some(90_000_000)), "Seen 1d 1h ago");
}

#[test]
fn graph_uses_observed_edges_and_updates_when_link_state_changes() {
    let node = |id: &str, kind: &str| -> NetworkTopologyNode {
        serde_json::from_value(serde_json::json!({
            "id":id,"label":id,"kind":kind,"status":"online","group":"board",
            "sender_id":id,"detail":null
        }))
        .unwrap()
    };
    let nodes = vec![
        node("gs", "router"),
        node("rrls", "board"),
        node("rf", "board"),
        node("fc", "board"),
    ];
    let visible = nodes.iter().map(|n| n.id.clone()).collect();
    let mut snapshot = NetworkTopologyMsg {
        nodes: nodes.clone(),
        links: vec![NetworkTopologyLink {
            source: "gs".into(),
            target: "rrls".into(),
            label: Some("standby".into()),
            status: NetworkTopologyStatus::Online,
        }],
        ..NetworkTopologyMsg::default()
    };
    let edges = collapse_visible_links(&nodes, &snapshot.links, &visible);
    assert_eq!(edges.len(), 1); // Isolated RF/FC get no fabricated edge.
    assert_eq!(edges[0].label.as_deref(), Some("standby"));
    let before = topology_cache_hash(&snapshot, false);
    snapshot.links[0].status = NetworkTopologyStatus::Offline;
    assert_ne!(before, topology_cache_hash(&snapshot, false));
    let before = topology_cache_hash(&snapshot, false);
    snapshot.links[0].label = Some("relay".into());
    assert_ne!(before, topology_cache_hash(&snapshot, false));
    snapshot.links.push(NetworkTopologyLink {
        source: "rrls".into(),
        target: "rf".into(),
        label: Some("relay".into()),
        status: NetworkTopologyStatus::Online,
    });
    let edges = collapse_visible_links(&nodes, &snapshot.links, &visible);
    assert_eq!(edges.len(), 2);
    assert!(!edges.iter().any(|l| l.source == "gs" && l.target == "rf"));
}

#[test]
fn topology_timing_survives_cached_layout_and_old_servers() {
    let mut node: NetworkTopologyNode = serde_json::from_str(
        r#"{"id":"board_vb","label":"Valve","kind":"board","status":"offline","group":"board","sender_id":"VB","detail":null}"#,
    ).unwrap();
    assert_eq!(node.current_age_ms(1000), None);
    node.age_ms = Some(12_000);
    node.last_seen_ms = Some(100);
    node.received_mono_ms = 1000;
    assert_eq!(node.clone().current_age_ms(3000), Some(14_000));
    assert_eq!(node.current_age_ms(900), Some(12_000));
    assert!(
        serde_json::to_value(&node)
            .unwrap()
            .get("received_mono_ms")
            .is_none()
    );
}

#[test]
fn graph_animations_pause_while_the_page_is_hidden() {
    let source = include_str!("../network_topology_tab.rs");
    assert!(source.contains("[data-animations-paused=true] * {\n                animation-play-state: paused !important;"));
    assert!(source.contains("\"data-animations-paused\": \"{animations_paused}\","));
    assert!(source.contains("animations_paused.set(true);\n                crate::telemetry_dashboard::live_diagrams::pace::until_visible().await;\n                animations_paused.set(false);"));
}
