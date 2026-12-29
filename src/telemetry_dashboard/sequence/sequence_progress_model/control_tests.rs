use super::*;
fn envelope(value: Snapshot) -> Envelope {
    Envelope {
        version: 1,
        backend_instance: value.key.backend_instance.clone(),
        reset_epoch: value.key.reset_epoch.clone(),
        cancel_api_version: 1,
        active: vec![],
        terminal: vec![value],
        reporting_error: None,
        result_links: Vec::new(),
        board_display: Default::default(),
        controls: Vec::new(),
    }
}
fn running(revision: u64, outcome: &str) -> Snapshot {
    serde_json::from_value(serde_json::json!({"version":1,"key":{"backend_instance":"11111111111111111111111111111111","reset_epoch":"2222222222222222","run_id":"44444444444444444444444444444444"},"revision":revision,"kind":"nitrogen_test","outcome":outcome,"origin_client":null,"title":"Nitrogen test","message":"Watching","current_step":null,"next_step":null,"steps":[],"observed_age_ms":0,"valid_for_ms":2000,"cancel_allowed":true})).unwrap()
}
fn live(value: Snapshot, pause: bool, resume: bool, reason: &str) -> Envelope {
    let mut header = envelope(value.clone());
    header.terminal.clear();
    header.controls = vec![RunControls {
        key: value.key.clone(),
        pause: Gate {
            allowed: pause,
            reason: (!pause).then(|| reason.into()),
        },
        resume: Gate {
            allowed: resume,
            reason: (!resume).then(|| reason.into()),
        },
        cancel: Gate {
            allowed: true,
            reason: None,
        },
        hold_choice: None,
        release: None,
    }];
    header.active = vec![value];
    header
}
#[test]
fn nitrogen_prompt_dump_keeps_the_modal_until_empty_and_cancel_closes_it() {
    // Dump: the held (paused) run keeps running while it vents, then closes.
    let mut model = Model::default();
    model.set_surface(true);
    let held = running(1, "paused");
    let key = held.key.clone();
    model.accept(0, held, 10, 10).unwrap();
    assert!(model.panels()[0].visible, "the prompt is shown");
    model.accept(0, running(2, "running"), 20, 20).unwrap();
    assert!(
        model.panels()[0].visible,
        "Dump keeps the modal open while venting"
    );
    let mut done = running(3, "passed");
    done.cancel_allowed = false;
    model.accept(0, done, 30, 30).unwrap();
    assert!(
        !model.panels()[0].visible,
        "finished at the zero band: closed"
    );
    // Cancel: the run ends at once and the modal closes.
    let mut model = Model::default();
    model.set_surface(true);
    model.accept(0, running(1, "paused"), 10, 10).unwrap();
    assert_eq!(
        model.request_cancel(&key, 10, true, Some(1)),
        Ok(key.clone())
    );
    let mut cancelled = running(2, "cancelled");
    cancelled.cancel_allowed = false;
    model.accept(0, cancelled, 20, 20).unwrap();
    assert!(
        !model.panels()[0].visible,
        "Cancel returns to the normal screen"
    );
    assert!(!model.panels()[0].cancel_pending);
}
#[test]
fn pause_and_resume_need_live_station_admission_and_clear_on_next_revision() {
    let mut model = Model::default();
    let value = running(1, "running");
    let key = value.key.clone();
    model
        .accept_envelope(0, live(value, true, false, "Already paused"), 10, 10)
        .unwrap();
    assert!(model.can_control(&key, Control::Pause, 10, true));
    assert!(
        !model.can_control(&key, Control::Pause, 10, false),
        "permission"
    );
    assert!(
        !model.can_control(&key, Control::Resume, 10, true),
        "not paused"
    );
    assert!(
        !model.can_control(&key, Control::Pause, 5000, true),
        "stale"
    );
    assert_eq!(
        model.request_control(&key, Control::Pause, 10, true),
        Ok(key.clone())
    );
    assert!(
        !model.can_control(&key, Control::Pause, 10, true),
        "one request at a time"
    );
    model.control_failed(&key);
    assert!(model.can_control(&key, Control::Pause, 10, true));
    model
        .request_control(&key, Control::Pause, 10, true)
        .unwrap();
    let paused = running(2, "paused");
    model
        .accept_envelope(0, live(paused, false, true, "Already paused"), 20, 20)
        .unwrap();
    assert_eq!(model.panels()[0].control_pending, None);
    assert!(model.can_control(&key, Control::Resume, 20, true));
    assert!(!model.can_control(&key, Control::Pause, 20, true));
    assert_eq!(
        model.controls(&key).unwrap().pause.reason.as_deref(),
        Some("Already paused")
    );
    // Without the station's live gate nothing is enabled.
    let mut silent = envelope(running(3, "paused"));
    silent.terminal.clear();
    silent.active = vec![running(3, "paused")];
    model.accept_envelope(0, silent, 30, 30).unwrap();
    assert!(model.controls(&key).is_none());
    assert!(!model.can_control(&key, Control::Resume, 30, true));
    // Old stations omit the field entirely.
    let mut old = serde_json::to_value(live(running(4, "paused"), true, true, "")).unwrap();
    old.as_object_mut().unwrap().remove("controls");
    let old: Envelope = serde_json::from_value(old).unwrap();
    model.accept_envelope(0, old, 40, 40).unwrap();
    assert!(!model.can_control(&key, Control::Resume, 40, true));
}
#[test]
fn controls_for_another_station_or_oversized_reasons_reject_the_envelope() {
    let mut model = Model::default();
    let mut header = live(running(1, "running"), true, false, "x");
    header.controls[0].key.backend_instance = "5".repeat(32);
    assert_eq!(
        model.accept_envelope(0, header, 10, 10),
        Err(Error::Invalid)
    );
    let header = live(running(1, "running"), true, false, &"x".repeat(600));
    assert_eq!(
        model.accept_envelope(0, header, 10, 10),
        Err(Error::Invalid)
    );
}
#[test]
fn cancelled_run_closes_its_live_modal() {
    let mut model = Model::default();
    model.set_surface(true);
    let value = running(1, "paused");
    let key = value.key.clone();
    model
        .accept_envelope(0, live(value, false, true, "Already paused"), 10, 10)
        .unwrap();
    assert!(model.panels()[0].visible);
    model.request_cancel(&key, 10, true, Some(1)).unwrap();
    let mut done = running(2, "cancelled");
    done.cancel_allowed = false;
    let mut header = envelope(done);
    header.controls.clear();
    model.accept_envelope(0, header, 20, 20).unwrap();
    assert!(!model.panels()[0].visible, "cancel auto-closes the modal");
    assert!(model.controls(&key).is_none());
}
#[test]
fn run_controls_parse_with_and_without_the_release_gate() {
    let key = serde_json::json!({"backend_instance":"11111111111111111111111111111111","reset_epoch":"2222222222222222","run_id":"33333333333333333333333333333333"});
    let older: RunControls = serde_json::from_value(serde_json::json!({
        "key": key, "pause": {"allowed": true}, "resume": {"allowed": false}, "cancel": {"allowed": true}
    }))
    .unwrap();
    assert!(older.release.is_none());
    assert!(older.valid());
    let locked: RunControls = serde_json::from_value(serde_json::json!({
        "key": key, "pause": {"allowed": true}, "resume": {"allowed": false}, "cancel": {"allowed": true},
        "release": {"allowed": false, "reason": "Station reason"}
    }))
    .unwrap();
    assert_eq!(
        locked.release,
        Some(Gate {
            allowed: false,
            reason: Some("Station reason".into()),
        })
    );
    assert!(locked.valid());
    let mut long = locked.clone();
    long.release = Some(Gate {
        allowed: false,
        reason: Some("x".repeat(513)),
    });
    assert!(
        !long.valid(),
        "the release reason is bounded like the others"
    );
}
#[test]
fn a_served_release_gate_must_allow_the_release() {
    let mut value = super::tests::run();
    value.kind = Kind::ColdFlow;
    value.title = "Auto Cold Flow".into();
    value.cold_flow_release_allowed = true;
    let key = value.key.clone();
    let with = |release: Option<Gate>| {
        let mut header = live(value.clone(), true, false, "Already running");
        header.controls[0].release = release;
        let mut model = Model::default();
        model.set_surface(true);
        model.accept_envelope(0, header, 10, 10).unwrap();
        model.can_release(&key, 11, true)
    };
    assert!(with(None), "no gate: the run's release flag decides");
    assert!(with(Some(Gate {
        allowed: true,
        reason: None,
    })));
    assert!(!with(Some(Gate {
        allowed: false,
        reason: Some("Station reason".into()),
    })));
}
