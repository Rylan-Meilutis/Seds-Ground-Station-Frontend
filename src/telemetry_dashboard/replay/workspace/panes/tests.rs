use super::{
    Choice, View,
    geometry::{self, Rect},
    model::*,
};

fn choice(view: View, reason: Option<&str>) -> Choice {
    Choice {
        view,
        label: "Invented label".into(),
        unavailable: reason.map(str::to_owned),
    }
}

#[test]
fn the_canvas_controls_pane_and_divider_dimensions_even_with_mixed_text_sizes() {
    let rect = Rect {
        x: 12.,
        y: 8.,
        w: 36.,
        h: 24.,
    };
    assert_eq!(rect.css(48., 32.), "left:25%;top:25%;width:75%;height:75%");
    let bar = Rect {
        x: 31.,
        y: 0.,
        w: 1.,
        h: 20.,
    };
    assert_eq!(
        bar.css(64., 20.),
        "left:48.4375%;top:0%;width:1.5625%;height:100%"
    );
}

#[test]
fn first_use_respects_available_views_and_recording_priority() {
    let unavailable = choice(View::Flight, Some("No recorded track."));
    let camera = choice(View::Camera("camera:desk".into()), None);
    let graph = choice(View::Graphs, None);
    let flight = choice(View::Flight, None);
    let overview = choice(View::Overview, None);
    assert_eq!(
        Library::first(&[unavailable.clone(), overview.clone()])
            .layout
            .tree
            .leaves()[0]
            .1,
        &View::Overview
    );
    assert_eq!(
        Library::first(&[
            flight.clone(),
            overview.clone(),
            camera.clone(),
            graph.clone()
        ])
        .selection,
        Selection::Preset(0)
    );
    assert_eq!(
        Library::first(&[camera, graph, flight, overview]).selection,
        Selection::Preset(1)
    );
    assert_eq!(
        Library::first(&[unavailable]).selection,
        Selection::Preset(2)
    );
}

#[test]
fn splitting_nested_panes_and_removing_parents_keeps_sibling_identities() {
    let mut layout = preset_layout(0, &[]);
    let third = layout.tree.split(2, Axis::Across, View::Sensors).unwrap();
    let fourth = layout.tree.split(third, Axis::Down, View::Valves).unwrap();
    assert_eq!(
        layout.tree.leaves().iter().map(|v| v.0).collect::<Vec<_>>(),
        [1, 2, third, fourth]
    );
    let (parent, axis, _, _) = layout.tree.parent(fourth).unwrap();
    assert_eq!(axis, Axis::Down);
    layout.tree.resize(parent, 65);
    assert_eq!(
        layout.tree.parent(third),
        Some((parent, Axis::Down, 65, true))
    );
    assert_eq!(layout.tree.remove(third), Some(fourth));
    assert_eq!(layout.tree.remove(2), Some(fourth));
    assert_eq!(
        layout.tree.leaves(),
        vec![(1, &View::Flight), (fourth, &View::Valves)]
    );
    assert_eq!(layout.tree.remove(1), Some(fourth));
    assert_eq!(layout.tree.remove(fourth), None);
}

#[test]
fn complete_saved_layout_round_trip_is_independent_of_the_next_archive_and_other_devices() {
    let items = [
        choice(View::Camera("program:desk".into()), None),
        choice(View::Camera("camera:shelf".into()), None),
        choice(View::Graphs, None),
    ];
    let mut library = Library::first(&items);
    let mut draft = library.layout.clone();
    let (divider, _, _, _) = draft.tree.parent(1).unwrap();
    draft.tree.resize(divider, 65);
    draft.phone = Phone::Swipe;
    draft.page(1);
    library.save_named("Shelf review", draft);
    let raw = serde_json::to_string(&library).unwrap();
    assert!(!raw.contains("Invented label"));
    let mut restored = Library::decode(&raw).unwrap();
    assert_eq!(restored, library);
    restored.choose(Selection::Preset(2), &[]);
    restored.choose(Selection::Named("Shelf review".into()), &[]);
    assert_eq!(restored, library);
    assert_eq!(restored.layout.selected, 2);
    assert_eq!(
        restored.layout.tree.leaves()[1].1,
        &View::Camera("camera:shelf".into())
    );
    assert!(Library::first(&[]).named.is_empty());
}

#[test]
fn malformed_ids_media_references_and_truncated_preferences_are_rejected() {
    let library = Library::first(&[]);
    let raw = serde_json::to_string(&library).unwrap();
    assert!(Library::decode(&raw[..raw.len() / 2]).is_none());
    let mut bad = library.clone();
    bad.layout.selected = 200;
    assert!(Library::decode(&serde_json::to_string(&bad).unwrap()).is_none());
    let mut bad = library;
    bad.layout.tree.set_view(
        1,
        View::Camera("camera:https://example.invalid/file".into()),
    );
    assert!(Library::decode(&serde_json::to_string(&bad).unwrap()).is_none());
    let mut bad = preset_layout(0, &[]);
    if let Node::Split { first, second, .. } = &mut bad.tree {
        *second = first.clone();
    }
    let mut library = Library::first(&[]);
    library.layout = bad;
    assert!(Library::decode(&serde_json::to_string(&library).unwrap()).is_none());
}

#[test]
fn desktop_constraints_apply_to_nested_children_and_do_not_overwrite_preferred_fractions() {
    let mut layout = preset_layout(2, &[]);
    let right = layout.tree.split(1, Axis::Across, View::Sensors).unwrap();
    layout
        .tree
        .split(right, Axis::Across, View::Overview)
        .unwrap();
    let (divider, _, _, _) = layout.tree.parent(1).unwrap();
    layout.tree.resize(divider, 90);
    let mut leaves = Vec::new();
    let mut bars = Vec::new();
    geometry::place(
        &layout.tree,
        &Default::default(),
        Rect {
            x: 0.,
            y: 0.,
            w: 64.,
            h: 25.,
        },
        &mut leaves,
        &mut bars,
    );
    assert!(leaves.iter().all(|(_, box_)| box_.w >= 15. - 1e-9));
    assert!(bars[0].percent <= bars[0].max && bars[0].percent < 90);
    assert_eq!(layout.tree.parent(1).unwrap().2, 90);
}

#[test]
fn enlarged_terrain_keeps_its_attribution_and_sibling_inside_the_canvas() {
    let tree = Node::Split {
        id: 3,
        axis: Axis::Down,
        percent: 40,
        first: Box::new(Node::Pane {
            id: 1,
            view: View::Flight,
        }),
        second: Box::new(Node::Pane {
            id: 2,
            view: View::Sensors,
        }),
    };
    let rectangles = |heights| {
        let (_, minimum) = geometry::minimum(&tree, &heights);
        let height = minimum.max(32.);
        let mut panes = Vec::new();
        let mut dividers = Vec::new();
        geometry::place(
            &tree,
            &heights,
            Rect {
                w: 64.,
                h: height,
                ..Rect::default()
            },
            &mut panes,
            &mut dividers,
        );
        (height, panes[0].1, panes[1].1, dividers[0].rect)
    };
    let (normal, before, _, _) = rectangles(Default::default());
    assert_eq!(normal, 32.);
    assert!((before.h - (normal - geometry::GUTTER) * 0.4).abs() < 1e-9);
    // A size from a pane previously displaying terrain must not constrain its replacement.
    let (enlarged, map, sensors, divider) = rectangles([(1, 24.), (2, 40.)].into());
    assert!((enlarged - 34. - geometry::GUTTER).abs() < 1e-9);
    assert!((map.h - 24.).abs() < 1e-9);
    assert!((divider.y - map.h).abs() < 1e-9 && (sensors.y - divider.y - divider.h).abs() < 1e-9);
    assert!((sensors.y + sensors.h - enlarged).abs() < 1e-9 && sensors.h >= 10. - 1e-9);
    assert_eq!(rectangles(Default::default()).1.h, before.h);
}

#[test]
fn camera_visibility_keeps_other_ids_and_never_selects_a_denied_role() {
    let camera = View::Camera("camera:desk".into());
    let other = View::Camera("program:mix".into());
    let choices = [
        choice(View::Sensors, None),
        choice(camera.clone(), None),
        choice(other.clone(), Some("Unavailable")),
    ];
    let mut layout = preset_layout(2, &choices);
    let initial = layout.clone();
    layout.set_camera("program:mix", true, &choices);
    assert_eq!(layout, initial);
    layout.set_camera("camera:desk", true, &choices);
    let added = layout.selected;
    assert_eq!(
        layout.tree.leaves(),
        [(1, &View::Sensors), (added, &camera)]
    );
    layout.set_camera("camera:desk", true, &choices);
    assert_eq!(layout.tree.leaves().len(), 2);
    layout.tree.split(added, Axis::Down, camera.clone());
    layout.set_camera("camera:desk", false, &choices);
    assert_eq!(layout.selected, 1);
    assert_eq!(layout.tree.leaves(), [(1, &View::Sensors)]);
    layout.tree.set_view(1, camera);
    layout.set_camera("camera:desk", false, &choices);
    assert_eq!(layout.tree.leaves(), [(1, &View::Sensors)]);
}

#[test]
fn showing_a_collapsed_preset_feed_uses_its_existing_pane() {
    let choices = [
        choice(View::Camera("camera:desk".into()), None),
        choice(View::Camera("camera:shelf".into()), None),
        choice(View::Camera("camera:extra".into()), None),
        choice(View::Graphs, None),
    ];
    let mut layout = preset_layout(1, &choices);
    layout.set_camera("camera:extra", true, &choices);
    assert!(!layout.secondary_camera_shown);
    let before = layout.tree.clone();
    layout.set_camera("camera:shelf", true, &choices);
    assert_eq!(layout.tree, before);
    assert_eq!(layout.selected, 2);
    assert!(layout.secondary_camera_shown);
}
