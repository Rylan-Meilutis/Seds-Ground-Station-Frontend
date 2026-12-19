use super::super::View;
use super::*;
use crate::telemetry_dashboard::replay::saved_replay::{Sample, frame_at};
use serde_json::json;

fn ctx() -> ReplayContext {
    serde_json::from_value(json!({"recording":"desk archive","recorded_mode":"desk","mode_source":"manifest",
        "start_ms":1000,"end_ms":6000,
        "series":[{"data_type":"DESK_LIGHT","sender_id":"Desk"},{"data_type":"DESK_DIAL","sender_id":"Desk"}],
        "diagram_catalog":{"origin":"capture","diagrams":[{"schema":1,"id":"desk","title":"Desk display",
            "view_box":[0,0,100,100],"stale_ms":1500,
            "readings":[{"id":"level","label":"Desk brightness","x":4,"y":7,"unit":"lx","precision":0,
                "value":{"telemetry":"DESK_LIGHT"}}],
            "valves":[{"id":"tap","label":"Garden tap","kind":"solenoid","x":30,"y":30,
                "state":{"telemetry":"DESK_DIAL","sender":"Desk"},"open_text":"Raised","closed_text":"Lowered"}]}]}}))
        .unwrap()
}

fn observation(ty: &str, sender: &str, stamp: i64, value: Option<f32>) -> Sample {
    Sample {
        timestamp_ms: stamp,
        data_type: ty.into(),
        sender_id: sender.into(),
        values: vec![value],
        ..Default::default()
    }
}

fn draw(
    view: View,
    frame: Frame,
    context: ReplayContext,
    overlay: Value,
    labels: Labels,
) -> String {
    draw_profile(view, frame, context, overlay, labels, "desk")
}

fn draw_profile(
    view: View,
    frame: Frame,
    context: ReplayContext,
    overlay: Value,
    labels: Labels,
    profile: &str,
) -> String {
    let mut dom = VirtualDom::new_with_props(
        Observations,
        ObservationsProps {
            view,
            context,
            profile: profile.into(),
            frame,
            labels,
            overlay,
        },
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn historical_states_rewind_and_expire_without_showing_the_last_position() {
    let mut first = observation("DESK_DIAL", "Desk", 1000, Some(0.));
    first.valid_until_ms = Some(2000);
    let samples = [first, observation("DESK_DIAL", "Desk", 3000, Some(1.))];
    let render = |at| {
        draw(
            View::Valves,
            frame_at(&[], &samples, at),
            ctx(),
            Value::Null,
            Labels::new(),
        )
    };
    let current = render(3000);
    assert!(
        current.contains("Garden tap")
            && current.contains("Raised")
            && !current.contains("<button")
    );
    assert!(render(2000).contains("Lowered"));
    let expired = render(2001);
    assert!(expired.contains("Sample expired") && !expired.contains("Lowered"));
    assert!(render(999).contains("Position not recorded"));
    assert!(render(4700).contains("stale"));
}

#[test]
fn unqualified_sensor_names_cannot_pick_a_sender_and_zero_is_a_reading() {
    let first = observation("DESK_LIGHT", "Desk", 1000, Some(0.));
    let mut frame = frame_at(&[], &[first], 1000);
    let markup = draw(
        View::Sensors,
        frame.clone(),
        ctx(),
        Value::Null,
        Labels::new(),
    );
    assert!(markup.contains("0 lx") && markup.contains("Layout saved with the recording"));
    frame.ambiguous_types.insert("DESK_LIGHT".into());
    let markup = draw(View::Sensors, frame, ctx(), Value::Null, Labels::new());
    assert!(markup.contains("Recorded source is ambiguous") && !markup.contains("0 lx"));
    let frame = frame_at(&[], &[observation("DESK_LIGHT", "Desk", 1500, None)], 1500);
    assert!(
        draw(View::Sensors, frame, ctx(), Value::Null, Labels::new())
            .contains("No sample at this time")
    );
}

#[test]
fn labelled_channels_work_without_a_diagram_and_keep_literal_markup_as_text() {
    let mut context = ctx();
    context.diagram_catalog = Some(diagrams::Catalog::default());
    let mut sample = observation("DESK_LIGHT", "Desk", 1000, None);
    sample.over_range = 1;
    let labels = BTreeMap::from([(
        "DESK_LIGHT".to_owned(),
        ("Desk light".to_owned(), vec!["<em>Meter</em>".into()]),
    )]);
    let markup = draw(
        View::Sensors,
        frame_at(&[], &[sample], 1000),
        context,
        Value::Null,
        labels,
    );
    // Dioxus SSR uses decimal character references. Both spellings display the same label.
    assert!(
        markup.contains("<dt>&#60;em&#62;Meter&#60;/em&#62;</dt>")
            || markup.contains("<dt>&lt;em&gt;Meter&lt;/em&gt;</dt>"),
        "the archived channel label must be escaped text inside its own term: {markup}"
    );
    assert!(!markup.contains("<em>Meter</em>"));
    assert!(markup.contains(r#"data-replay-reading-state="over-range""#));
    assert!(markup.contains(r#"class="gs-ovr""#) && markup.contains(">OVR</span>"));
}

#[test]
fn graphs_draw_separate_samples_and_move_the_cursor_on_the_recorded_axis() {
    let overlay = json!({"series":[{"label":"Desk light","unit":"lx","simulated":true,"points":[[1000,0],[2000,null],[4000,8]]}]});
    let graph = |at| {
        draw(
            View::Graphs,
            frame_at(&[], &[], at),
            ctx(),
            overlay.clone(),
            Labels::new(),
        )
    };
    let early = graph(1000);
    assert!(early.contains("SIMULATED") && early.contains("0 lx"));
    // The only button is each graph's Reset zoom, hidden until the graph is zoomed.
    assert_eq!(
        early.matches("<button").count(),
        early.matches("gs26-zoom-reset").count()
    );
    assert!(early.contains("gs26-zoom-reset") && early.contains("hidden"));
    assert!(early.contains("data-replay-chart-cursor=\"1000\""));
    let gap = graph(2000);
    assert!(
        gap.contains("No sample at this time") && gap.contains("data-replay-chart-cursor=\"2000\"")
    );
    assert!(graph(4000).contains("8 lx"));
}

#[test]
fn hitl_choice_changes_only_overview_and_sample_origin_follows_the_sample_time() {
    let drawing = |id: &str, label: &str| {
        json!({
            "schema":1,"id":id,"title":id,"view_box":[0,0,100,100],"stale_ms":3000,
            "readings":[{"id":"level","label":label,"x":4,"y":7,
                "value":{"telemetry":"DESK_LIGHT","sender":"Desk"}}],
            "valves":[{"id":"tap","label":format!("{label} tap"),"kind":"solenoid","x":30,"y":30,
                "state":{"telemetry":"DESK_DIAL","sender":"Desk"}}]
        })
    };
    let mut context: ReplayContext = serde_json::from_value(json!({
        "hitl":true,"recorded_mode":"desk","view_options":["desk","bench"],
        "view_profiles":[{"id":"desk"},{"id":"bench","split_bodies":true}],
        "mode_timeline":[{"from_ms":500,"mode":"desk"},{"from_ms":1000,"mode":"bench","igt_active":true}],
        "diagram_catalog":{"origin":"capture","diagrams":[drawing("desk","Desk meter"),drawing("bench","Bench meter")]}
    })).unwrap();
    let render = |context: &ReplayContext, view, profile, at, stamp| {
        let samples = [
            observation("DESK_LIGHT", "Desk", stamp, Some(2.)),
            observation("DESK_DIAL", "Desk", stamp, Some(1.)),
        ];
        draw_profile(
            view,
            frame_at(&[], &samples, at),
            context.clone(),
            Value::Null,
            Labels::new(),
            profile,
        )
    };
    let overview = render(&context, View::Overview, "bench", 700, 650);
    assert!(overview.contains("<dt>Bench meter</dt>") && !overview.contains("<dt>Desk meter</dt>"));
    assert!(render(&context, View::Overview, "absent", 700, 650).contains("<dt>Desk meter</dt>"));
    context.default_view = "desk".into();
    assert!(render(&context, View::Overview, "", 1200, 1100).contains("<dt>Bench meter</dt>"));
    for (view, desk, bench) in [
        (View::Sensors, "Desk meter", "Bench meter"),
        (View::Valves, "Desk meter tap", "Bench meter tap"),
    ] {
        for profile in ["bench", "desk"] {
            let early = render(&context, view.clone(), profile, 700, 650);
            assert!(
                early.contains(desk) && !early.contains(bench) && !early.contains("Stand (real)")
            );
            let held = render(&context, view.clone(), profile, 1200, 650);
            assert!(held.contains(bench) && !held.contains(desk) && !held.contains("Stand (real)"));
            let later = render(&context, view.clone(), profile, 1200, 1100);
            assert!(later.contains(bench) && later.contains("Stand (real)"));
        }
    }
    context.hitl = false;
    assert!(render(&context, View::Overview, "bench", 700, 650).contains("<dt>Desk meter</dt>"));
}

#[test]
fn timeline_templates_require_a_recorded_mode_at_the_cursor() {
    let mut context: ReplayContext = serde_json::from_value(json!({
        "recorded_mode":"normal","mode_source":"inferred","start_ms":500,"end_ms":1500,
        "mode_timeline":[{"from_ms":1000,"mode":"normal"},{"from_ms":1000,"mode":"desk"},
            {"from_ms":2100,"mode":"flight"},{"from_ms":1300,"mode":" "}]
    }))
    .unwrap();
    assert_eq!(recorded_mode_at(&context, 999), (None, false));
    assert_eq!(recorded_mode_at(&context, 1200), (Some("desk"), false));
    assert_eq!(recorded_mode_at(&context, 1450), (None, false));
    assert!(!has_drawings(&context));
    context.end_ms = Some(2200);
    assert!(has_drawings(&context));
    let at = |t| catalog_at(&context, recorded_mode_at(&context, t).0);
    assert!(at(2100).views.iter().any(|v| v.id == "flight"));
    assert!(at(999).views.is_empty());
    context.mode_timeline.clear();
    assert_eq!(recorded_mode_at(&context, 2200), (None, false));
    assert!(!has_drawings(&context));
}

#[test]
fn unmatched_archived_drawings_do_not_supply_arbitrary_reading_bindings() {
    let mut context = ctx();
    context.recorded_mode = "unknown".into();
    let mut catalog = context.diagram_catalog.take().unwrap();
    let mut other = catalog.views[0].clone();
    other.id = "other".into();
    std::rc::Rc::make_mut(&mut catalog.views).push(other);
    context.diagram_catalog = Some(catalog);
    let markup = draw(
        View::Sensors,
        frame_at(
            &[],
            &[observation("DESK_LIGHT", "Desk", 1000, Some(7.))],
            1000,
        ),
        context,
        Value::Null,
        Labels::from([(
            "DESK_LIGHT".into(),
            ("Notebook".into(), vec!["Shelf meter".into()]),
        )]),
    );
    assert!(
        markup.contains("Shelf meter")
            && markup.contains(">7</span>")
            && !markup.contains("Desk brightness")
    );
}

#[test]
fn a_supported_hitl_drawing_can_be_browsed_when_the_recorded_mode_is_only_inferred() {
    let mut ctx: ReplayContext =
        serde_json::from_value(json!({"hitl":true,"recorded_mode":"normal",
        "mode_source":"inferred","view_options":["flight"]}))
        .unwrap();
    assert!(supports_alternate_drawing(&ctx));
    assert!(!has_drawings(&ctx));
    let view = |ctx: &ReplayContext, kind, selected| {
        draw_profile(
            kind,
            frame_at(&[], &[], 10),
            ctx.clone(),
            Value::Null,
            Labels::new(),
            selected,
        )
    };
    assert!(view(&ctx, View::Overview, "flight").contains("App mode template"));
    assert!(view(&ctx, View::Overview, "unlisted").contains("Diagram unavailable"));
    ctx.default_view = "flight".into();
    assert!(view(&ctx, View::Overview, "").contains("App mode template"));
    ctx.recorded_mode = "hitl".into();
    ctx.mode_source = "manifest".into();
    assert_eq!(recorded_mode_at(&ctx, 10).0, Some("hitl"));
    assert_eq!(drawing_choice(&ctx, 10, ""), Some("flight"));
    ctx.view_options.push("hitl".into());
    assert_eq!(drawing_choice(&ctx, 10, ""), Some("hitl"));
    assert!(view(&ctx, View::Valves, "flight").contains("No recorded valve labels"));
    ctx.diagram_catalog = Some(diagrams::Catalog::default());
    assert!(!supports_alternate_drawing(&ctx));
    assert!(view(&ctx, View::Overview, "flight").contains("Diagram unavailable"));
}

#[test]
fn membership_with_no_health_receipt_never_claims_a_healthy_board() {
    let mut context = ctx();
    context.diagram_catalog = Some(diagrams::Catalog::read(
        &json!({"diagrams":[{"schema":1,"id":"desk","title":"Desk display","view_box":[0,0,100,100],"stale_ms":500,
        "readings":[{"id":"member","x":10,"y":10,"label":"Desk link","value":{"board":"Desk"},
                     "format":"bool","true_text":"Healthy","false_text":"Offline"}]}]}),
        "capture",
    ));
    let mut row = observation("REC_NETWORK_STATE", "Library", 1000, None);
    row.diagnostic = Some(
        json!({"topology_valid":true,"topology_encoding":"node-table-v1",
        "nodes":[0],"node_table":[{"sender":"Desk"}]}),
    );
    for (at, label) in [
        (1100, "Seen in recording"),
        (1600, "Seen in recording (stale)"),
    ] {
        let html = draw(
            View::Sensors,
            frame_at(&[], std::slice::from_ref(&row), at),
            context.clone(),
            Value::Null,
            Labels::new(),
        );
        assert!(html.contains(label) && !html.contains("Healthy"));
    }
}
