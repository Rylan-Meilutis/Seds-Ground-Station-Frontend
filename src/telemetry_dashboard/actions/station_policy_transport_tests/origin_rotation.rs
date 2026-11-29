//! Action, form and emergency origin rotation.
use super::*;

pub(super) fn exact_header<'a>(request: &'a str, name: &str) -> Option<&'a str> {
    request
        .split("\r\n\r\n")
        .next()?
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim())
}

pub(super) async fn origin_mode(
    dom: &VirtualDom,
    server: &Server,
    epoch: &str,
    form: Option<&str>,
) {
    let mut snapshot = dashboard::station_mode_contract::tests::example_snapshot();
    snapshot.policy_epoch = Some(epoch.into());
    let mut raw = serde_json::to_value(snapshot).unwrap();
    raw["control_origin_required"] = true.into();
    raw["control_origin"] = form.map_or(serde_json::Value::Null, |v| v.into());
    *server.mode.lock().unwrap() = raw;
    dashboard::incoming_epoch_native_tests::mode_get(dom).await;
}

pub(super) fn origin_controls(dom: &VirtualDom, epoch: &str, origin: Option<&str>, closed: bool) {
    let mut data = fresh_policy();
    if closed {
        data["key_enabled"] = false.into();
        data["software_buttons_enabled"] = false.into();
    }
    for control in data["controls"].as_array_mut().unwrap() {
        control["control_origin"] = origin.map_or(serde_json::Value::Null, |v| v.into());
    }
    dashboard::incoming_epoch_native_tests::receive_action_policy(dom, Some(epoch), data);
}

#[tokio::test(flavor = "current_thread")]
async fn actual_action_origin_rotation_same_epoch_retires_queue_and_proxy_without_form_fallback() {
    if !child(
        module_path!(),
        "actual_action_origin_rotation_same_epoch_retires_queue_and_proxy_without_form_fallback",
    ) {
        return;
    }
    let server = Server::new();
    let dom = dom(&server.base);
    origin_mode(&dom, &server, "same-applied-epoch", None).await;
    origin_controls(&dom, "same-applied-epoch", Some("opaque-control-A"), false);
    let old = dom
        .in_scope(ScopeId::ROOT, || CommandOwner::capture("StartFill"))
        .unwrap();
    let queued = dom
        .in_scope(ScopeId::ROOT, || QueuedCommand::capture(old.clone()))
        .unwrap();
    let original_wire = queued.wire.clone();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&original_wire).unwrap()["control_origin"],
        "opaque-control-A"
    );
    // A command's per-control origin is valid even with no generic form origin.
    assert!(
        dom.in_scope(ScopeId::ROOT, || {
            dashboard::recording_download::ExportOwner::capture_ordinary_selected(|| true)
        })
        .is_err()
    );
    let mut pending = Box::pin(post_primary(&old));
    origin_controls(&dom, "same-applied-epoch", Some("opaque-control-B"), false);
    assert!(!dom.in_scope(ScopeId::ROOT, || queued.owner.is_current()));
    assert_eq!(
        queued.wire, original_wire,
        "No replacement token may be written into an old queued packet"
    );
    assert!(in_dom(&dom, pending.as_mut()).await.is_err());
    assert!(server.rows.lock().unwrap().is_empty());
    let fresh = dom
        .in_scope(ScopeId::ROOT, || CommandOwner::capture("StartFill"))
        .unwrap();
    let mut send = Box::pin(post_primary(&fresh));
    in_dom(&dom, send.as_mut()).await.unwrap();
    let rows = server.rows.lock().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(
        rows[0]
            .to_ascii_lowercase()
            .contains("x-station-control-origin: opaque-control-b\r\n")
    );
    assert_eq!(
        exact_header(&rows[0], "X-Station-Control-Origin"),
        Some("opaque-control-B")
    );
    assert!(
        rows[0]
            .to_ascii_lowercase()
            .contains("x-station-policy-epoch: same-applied-epoch\r\n")
    );
    assert!(rows[0].ends_with("\"StartFill\""));
    drop(rows);
    origin_controls(&dom, "same-applied-epoch", None, false);
    assert!(
        dom.in_scope(ScopeId::ROOT, || CommandOwner::capture("StartFill"))
            .is_err(),
        "Sticky required origin cannot fall back to an untagged command"
    );
    assert_eq!(server.rows.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn actual_form_origin_rotation_before_first_poll_drops_old_body_and_sends_fresh_origin() {
    if !child(
        module_path!(),
        "actual_form_origin_rotation_before_first_poll_drops_old_body_and_sends_fresh_origin",
    ) {
        return;
    }
    let server = Server::new();
    let dom = dom(&server.base);
    origin_mode(&dom, &server, "same-form-epoch", Some("opaque-form-A")).await;
    let mut old = dom.in_scope(ScopeId::ROOT, || {
        let owner =
            dashboard::recording_download::ExportOwner::capture_ordinary_selected(|| true).unwrap();
        Box::pin(dashboard::station_settings_request::post_captured::<
            _,
            serde_json::Value,
        >(
            "/api/gse/config",
            &serde_json::json!({"target":7}),
            Ok(owner),
        ))
    });
    origin_mode(&dom, &server, "same-form-epoch", Some("opaque-form-B")).await;
    assert!(in_dom(&dom, old.as_mut()).await.is_err());
    assert!(server.rows.lock().unwrap().is_empty());
    let mut fresh = dom.in_scope(ScopeId::ROOT, || {
        let owner =
            dashboard::recording_download::ExportOwner::capture_ordinary_selected(|| true).unwrap();
        Box::pin(dashboard::station_settings_request::post_captured::<
            _,
            serde_json::Value,
        >(
            "/api/gse/config",
            &serde_json::json!({"target":8}),
            Ok(owner),
        ))
    });
    in_dom(&dom, fresh.as_mut()).await.unwrap();
    let rows = server.rows.lock().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(
        rows[0]
            .to_ascii_lowercase()
            .contains("x-station-control-origin: opaque-form-b\r\n")
    );
    assert_eq!(
        exact_header(&rows[0], "X-Station-Control-Origin"),
        Some("opaque-form-B")
    );
    assert!(rows[0].ends_with("{\"target\":8}"));
}

#[tokio::test(flavor = "current_thread")]
async fn actual_emergency_origin_survives_ordinary_close_but_not_same_mode_recovery_rotation() {
    if !child(
        module_path!(),
        "actual_emergency_origin_survives_ordinary_close_but_not_same_mode_recovery_rotation",
    ) {
        return;
    }
    let server = Server::new();
    let dom = dom(&server.base);
    origin_mode(&dom, &server, "stop-applied-epoch", None).await;
    origin_controls(
        &dom,
        "stop-applied-epoch",
        Some("opaque-stop-before-recovery"),
        false,
    );
    let old = dom
        .in_scope(ScopeId::ROOT, || CommandOwner::capture("Abort"))
        .unwrap();
    // Actual owned ModeGET closes ordinary admissions at the SAME applied epoch.
    {
        let mut raw = server.mode.lock().unwrap();
        raw["admissions_open"] = false.into();
    }
    dashboard::incoming_epoch_native_tests::mode_get(&dom).await;
    origin_controls(
        &dom,
        "stop-applied-epoch",
        Some("opaque-stop-before-recovery"),
        true,
    );
    assert!(dom.in_scope(ScopeId::ROOT, || old.is_current()));
    assert!(
        dom.in_scope(ScopeId::ROOT, || dashboard::action_policy_control_enabled(
            &dashboard::ACTION_POLICY_SIGNAL.read(),
            "Abort"
        ))
    );
    assert!(
        dom.in_scope(ScopeId::ROOT, || CommandOwner::capture("StartFill"))
            .is_err()
    );
    let during_close = dom
        .in_scope(ScopeId::ROOT, || CommandOwner::capture("Abort"))
        .unwrap();
    let wire = dom
        .in_scope(ScopeId::ROOT, || during_close.wire_message())
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&wire).unwrap()["control_origin"],
        "opaque-stop-before-recovery"
    );
    origin_controls(
        &dom,
        "stop-applied-epoch",
        Some("opaque-stop-after-recovery"),
        true,
    );
    assert!(!dom.in_scope(ScopeId::ROOT, || old.is_current()));
    assert!(!dom.in_scope(ScopeId::ROOT, || during_close.is_current()));
    let fresh = dom
        .in_scope(ScopeId::ROOT, || CommandOwner::capture("Abort"))
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(
            &dom.in_scope(ScopeId::ROOT, || fresh.wire_message())
                .unwrap()
        )
        .unwrap()["control_origin"],
        "opaque-stop-after-recovery"
    );
    assert!(server.rows.lock().unwrap().is_empty());
}
