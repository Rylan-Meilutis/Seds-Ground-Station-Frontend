use super::*;
use serde_json::json;

/// A synthetic result in the station's shape (docs/backend-contract.md 5.4).
fn result(id: &str, started: i64, state: &str, label: &str, terminal: bool) -> serde_json::Value {
    json!({
        "version": 1, "id": id, "started_utc_ms": started, "operator": "ui-test",
        "station_mode": "test_fire", "target_kg": 8.0,
        "empty_rule": {"mass_kg": 0.1, "pressure_psi": 5.0, "hold_ms": 10000},
        "state": state, "state_label": label, "terminal": terminal, "reason": null,
        "dump_by": "operator", "aborted_from": null,
        "times_utc_ms": {"closed": started + 2000, "fill_started": started + 4000,
            "full": started + 604000, "dump": started + 904000, "abort": null, "ended": started + 1504000},
        "durations_s": {"fill": 600.0, "hold": 300.0, "dump": 600.0, "total": 1504.0},
        "mass_kg": {"at_fill_start": 0.02, "at_full": 8.01, "at_dump": 7.98, "peak": 8.04, "final": 0.06},
        "pressure_psi": {"at_full": 745.0, "peak": 752.0, "final": 2.0},
        "fill_rate_kg_s": 0.0133, "fill_rate_source": "fill_dump_test_average",
        "dump_rate_kg_s": 0.0132, "warnings": [],
        "capture": {"kind": "fill_dump_test", "key": id},
        "daq_file": "DAQ_FILLDUMP_20261215_120000Z.CSV",
        "preview": [[0.0, 0.0], [600.0, 8.0], [900.0, 8.0], [1500.0, 0.05]]
    })
}

fn render_view(list: List, detail: Option<Detail>) -> String {
    let selected = detail.as_ref().map(|d| d.summary.id.clone());
    let mut dom = VirtualDom::new_with_props(
        |(list, detail, selected): (List, Option<Detail>, Option<String>)| {
            rsx! {
                FillDumpTestsView { list: Some(Ok(list)), detail: detail.map(Ok), selected, on_open: |_| {} }
            }
        },
        (list, detail, selected),
    );
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

fn render_live(value: serde_json::Value) -> String {
    let mut dom = VirtualDom::new_with_props(|value: serde_json::Value| live_card(&value), value);
    dom.rebuild_in_place();
    dioxus::ssr::render(&dom)
}

#[test]
fn durations_and_numbers_read_as_text() {
    assert_eq!(duration_text(None), "—");
    assert_eq!(duration_text(Some(45.4)), "45 s");
    assert_eq!(duration_text(Some(245.0)), "4 min 05 s");
    assert_eq!(duration_text(Some(3720.0)), "1 h 02 min");
    assert_eq!(duration_text(Some(f64::NAN)), "—");
    let s: Summary =
        serde_json::from_value(result("fill_dump_1", 0, "empty", "Empty", true)).unwrap();
    let rows = card_rows(&s);
    assert_eq!(
        rows,
        [
            ("Fill", "10 min 00 s".to_owned()),
            ("Hold", "5 min 00 s".to_owned()),
            ("Dump", "10 min 00 s".to_owned()),
            ("Fill rate", "0.013 kg/s".to_owned()),
            ("Mass at full", "8.01 kg".to_owned()),
            ("Peak pressure", "752 psi".to_owned()),
        ]
    );
    let detail = detail_rows(&s);
    for (label, value) in [
        ("Final mass", "0.06 kg"),
        ("Final pressure", "2 psi"),
        ("Dump opened by", "Open Dump and Vent"),
        ("Operator", "ui-test"),
    ] {
        assert!(
            detail.contains(&(label, value.to_owned())),
            "{label}: {detail:?}"
        );
    }
    // A run that never reached full has dashes, never zeros.
    let failed: Summary =
        serde_json::from_value(json!({"id": "fill_dump_2", "state": "failed"})).unwrap();
    assert!(card_rows(&failed).iter().all(|(_, v)| v == "—"));
}

#[test]
fn saved_tests_are_a_card_grid_in_the_stations_order_with_a_small_chart() {
    let list: List = serde_json::from_value(json!({"version": 1, "tests": [
        result("fill_dump_2000", 2000, "empty", "Empty", true),
        result("fill_dump_1000", 1000, "aborted_recording", "Aborted: recording", false),
    ]}))
    .unwrap();
    let page = render_view(list, None);
    assert!(page.contains("gs26-fill-dump-grid"), "{page}");
    let newer = page.find("data-fill-dump-test=\"fill_dump_2000\"").unwrap();
    let older = page.find("data-fill-dump-test=\"fill_dump_1000\"").unwrap();
    assert!(newer < older, "the station's newest-first order is kept");
    assert!(page.contains("gs-badge gs-badge--ok") && page.contains("gs-badge gs-badge--danger"));
    assert_eq!(page.matches("data-fill-dump-spark").count(), 2);
    assert!(page.contains("Open result"));
    assert!(
        !page.contains("dashed") && !page.contains("dotted"),
        "solid borders only"
    );
    assert!(render_view(List::default(), None).contains("No fill and dump tests saved yet."));
}

#[test]
fn an_opened_result_shows_both_plots_with_markers_and_its_data_links() {
    let mut value = result("fill_dump_5", 1_000, "empty", "Empty", true);
    value["series"] = json!([
        {"t_s": 0, "mass_kg": 0.0, "pressure_psi": 0.0},
        {"t_s": 600, "mass_kg": 8.0, "pressure_psi": 745.0},
        {"t_s": 1500, "mass_kg": 0.05, "pressure_psi": 2.0},
    ]);
    value["links"] = json!({
        "recording_id": "fill_dump_test_20261215", "recording_url": "/api/recordings/fill_dump_test_20261215/file",
        "capture_status": "saved",
        "board_files": [{"board": "HTFP", "file": "HTFP_0001.CSV", "rows": 10, "bytes": 2048,
            "url": "/api/recordings/fill_dump_test_20261215/board_sd/HTFP/HTFP_0001.CSV"}],
        "daq": {"phase": "waiting", "message": "Waiting until SD downloads are allowed", "done": false}
    });
    let detail: Detail = serde_json::from_value(value).unwrap();
    assert_eq!(detail.series.len(), 3);
    let list = List {
        tests: vec![detail.summary.clone()],
    };
    let page = render_view(list, Some(detail));
    assert!(
        page.contains("data-fill-dump-plot=\"kg\"") && page.contains("data-fill-dump-plot=\"psi\""),
        "{page}"
    );
    assert!(
        page.contains("data-fill-dump-marker=\"Full\"")
            && page.contains("data-fill-dump-marker=\"Dump\"")
    );
    assert!(page.contains("Download GS capture"));
    assert!(
        page.contains("HTFP SD file HTFP_0001.CSV")
            && page.contains("data-fill-dump-board-file=\"HTFP\"")
    );
    assert!(page.contains(
        "DAQ file DAQ_FILLDUMP_20261215_120000Z.CSV: Waiting until SD downloads are allowed"
    ));

    // Not saved yet: the station's status, no download button.
    let mut value = result("fill_dump_6", 1_000, "dumping", "Dumping", false);
    value["links"] = json!({"recording_id": null, "capture_status": "recording or not saved yet", "board_files": [], "daq": null});
    let detail: Detail = serde_json::from_value(value).unwrap();
    let page = render_view(
        List {
            tests: vec![detail.summary.clone()],
        },
        Some(detail),
    );
    assert!(
        page.contains("GS capture: recording or not saved yet")
            && !page.contains("Download GS capture")
    );
    assert!(page.contains("not downloaded yet"));
}

#[test]
fn the_live_card_shows_the_stations_prompt_and_unavailable_readings() {
    assert_eq!(
        render_live(json!({"version": 1, "available": true, "active": false})),
        ""
    );
    assert_eq!(render_live(serde_json::Value::Null), "");
    let mut value = result("fill_dump_7", 1_000, "hold_full", "Holding full", false);
    value["prompt"] = json!(
        "Full and holding. Optionally disconnect the fill lines, then press Open Dump and Vent."
    );
    value["warning"] = json!(null);
    value["mass_now_kg"] = json!(8.02);
    value["mass_available"] = json!(true);
    value["pressure_now_psi"] = json!(744.0);
    value["pressure_available"] = json!(true);
    value["state_elapsed_s"] = json!(75);
    value["dump_open"] = json!(false);
    value["vent_open"] = json!(false);
    let page = render_live(value.clone());
    assert!(page.contains("data-fill-dump-live=\"hold_full\""), "{page}");
    assert!(page.contains("Holding full") && page.contains("press Open Dump and Vent"));
    assert!(page.contains("8.02 kg of 8.00 kg") && page.contains("744 psi"));
    assert!(page.contains("1 min 15 s") && page.contains("closed / closed"));
    assert!(!page.contains("gs-notice--warn"));

    value["state"] = json!("dumping");
    value["state_label"] = json!("Dumping");
    value["mass_available"] = json!(false);
    value["warning"] = json!("The dump has run for 20 minutes");
    let page = render_live(value);
    assert!(
        page.contains("unavailable") && page.contains("The dump has run for 20 minutes"),
        "{page}"
    );
}
