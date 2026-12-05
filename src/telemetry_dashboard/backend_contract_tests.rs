//! Decodes the backend's contract fixtures (see `crate::backend_contract`)
//! with the dashboard's real wire types and checks the fields the UI acts on.
use super::station_mode_contract::{Accepted, Challenge, Confirmation, Snapshot, applied_by};
use super::*;
use crate::backend_contract::{decode, fixture};
use serde_json::Value;

fn snapshot(name: &str) -> Snapshot {
    Snapshot::decode(fixture(name))
        .unwrap_or_else(|e| panic!("the UI rejects backend fixture {name}: {e}"))
}

/// The prepare/confirm round trip the settings page runs, on real backend
/// replies. A challenge without `"version": 2` fails here, as it failed in
/// the app with "Unsupported mode challenge".
#[test]
fn station_mode_review_and_switch_decode_with_the_ui_contract() {
    let before = snapshot("station-modes/snapshot");
    assert!(
        before.change_supported && before.permissions.can_change,
        "operator may change mode"
    );
    assert!(before.options.iter().all(|o| o.restarts()));
    let current = before.current.clone().expect("current mode");
    assert_eq!(current.mode_id, "normal");
    assert!(
        before.reason("hitl", 0.0, 1.0).is_none(),
        "HITL is offered: {:?}",
        before.reason("hitl", 0.0, 1.0)
    );

    for (name, target, in_process) in [
        ("station-modes/prepare-in-process", "hitl", true),
        ("station-modes/prepare-restart", "testing-simulation", false),
    ] {
        let challenge: Challenge = serde_json::from_value(fixture(name))
            .unwrap_or_else(|e| panic!("Unsupported mode challenge ({name}): {e}"));
        let binding = before
            .binding(target)
            .expect("binding for an offered target");
        assert!(
            challenge.matches(&binding),
            "{name} does not match the snapshot it reviews"
        );
        assert_eq!(challenge.current, current);
        assert_eq!(challenge.target, *before.option(target).unwrap());
        assert_eq!(challenge.target.switches_in_process(), in_process);
        assert!(challenge.fresh(0.0, 1.0));
        // The station issues no phrase: nothing is typed and nothing is echoed.
        assert_eq!(
            challenge.required_confirmation, None,
            "{name} asks the operator to type"
        );
        assert_eq!(challenge.echo(), "");
    }

    // The receipt answers the third review (the one confirmed).
    let accepted: Accepted = decode("station-modes/confirm-accepted");
    let mut confirmed = fixture("station-modes/prepare-in-process");
    for (key, value) in [
        ("ticket", "fixture-ticket-3"),
        ("transition_id", "switch-fixture-3"),
    ] {
        confirmed[key] = Value::from(value);
    }
    let challenge: Challenge = serde_json::from_value(confirmed).unwrap();
    let request = Confirmation {
        binding: challenge.binding.clone(),
        ticket: challenge.ticket.clone(),
        transition_id: challenge.transition_id.clone(),
        confirmation: challenge.echo(),
    };
    assert!(
        accepted.matches(&request),
        "confirmation receipt does not match its request"
    );

    let after = snapshot("station-modes/snapshot-after-switch");
    assert!(
        applied_by(&request, &challenge.target, &after, 0.0, 1.0),
        "the switch reads back as applied"
    );
}

/// The same round trip on a review captured from a running station:
/// FirmwareSimulator `test-full-network.py --ui-contract` writes each switch's
/// `snapshot.json`, `prepare.json`, `confirm.json` and `after.json` to
/// `contract-live/<label>/` and runs this test with
/// `GS_LIVE_STATION_MODE_DIR` pointing there. Without it there is nothing to
/// decode and the test returns.
#[test]
fn live_station_mode_switch_decodes_with_the_ui_contract() {
    let Some(dir) = std::env::var_os("GS_LIVE_STATION_MODE_DIR").map(std::path::PathBuf::from)
    else {
        return;
    };
    let read = |name: &str| -> Option<Value> {
        let path = dir.join(format!("{name}.json"));
        let text = std::fs::read_to_string(&path).ok()?;
        Some(
            serde_json::from_str(&text)
                .unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display())),
        )
    };
    let before = Snapshot::decode(read("snapshot").expect("snapshot.json"))
        .unwrap_or_else(|e| panic!("the UI rejects the live mode snapshot: {e}"));
    let challenge: Challenge = serde_json::from_value(read("prepare").expect("prepare.json"))
        .unwrap_or_else(|e| panic!("Unsupported mode challenge (live): {e}"));
    let binding = before
        .binding(&challenge.binding.target_id)
        .expect("the live snapshot offers the reviewed target");
    assert!(
        challenge.matches(&binding),
        "the live challenge does not match the snapshot it reviews"
    );
    assert!(challenge.fresh(0.0, 1.0));
    let Some(receipt) = read("confirm") else {
        return;
    };
    let accepted: Accepted = serde_json::from_value(receipt)
        .unwrap_or_else(|e| panic!("the UI rejects the live confirmation receipt: {e}"));
    let request = Confirmation {
        binding: challenge.binding.clone(),
        ticket: challenge.ticket.clone(),
        transition_id: challenge.transition_id.clone(),
        confirmation: challenge.required_confirmation.clone().unwrap_or_default(),
    };
    assert!(
        accepted.matches(&request),
        "the live receipt does not match its request"
    );
    let after = Snapshot::decode(read("after").expect("after.json"))
        .unwrap_or_else(|e| panic!("the UI rejects the live snapshot after the switch: {e}"));
    assert!(
        applied_by(&request, &challenge.target, &after, 0.0, 1.0),
        "the live switch does not read back as applied"
    );
}

#[test]
fn station_mode_changed_frame_decodes_as_a_websocket_message() {
    let message: WsInMsg = decode("websocket/station-mode-changed");
    let WsInMsg::StationModeChanged(change) = message else {
        panic!("not StationModeChanged: {message:?}");
    };
    assert_eq!(change.mode.as_deref(), Some("hitl"));
    assert_eq!(change.label.as_deref(), Some("HITL"));
    let epoch = change.policy_epoch.expect("policy_epoch");
    assert_eq!(
        Some(epoch),
        snapshot("station-modes/snapshot-after-switch").policy_epoch
    );
    assert!(change.layout_revision.is_some());
}

#[test]
fn operating_mode_status_names_the_mode() {
    let mode = fixture("station-mode/status");
    assert_eq!(
        super::station_mode::description(&mode, false),
        "Operating mode: Normal"
    );
    assert_eq!(
        super::station_mode::description(&mode, true),
        "RRLS observer · Primary operating mode: Normal · Live operations remain read-only"
    );
}

#[test]
fn flight_state_frames_show_the_network_state_with_its_detail() {
    let message: WsInMsg = decode("websocket/flight-state-in-flight");
    let WsInMsg::FlightState(frame) = message else {
        panic!("not FlightState: {message:?}");
    };
    let view = mission_phase::StateView::resolve(None, &frame.state, &frame.detail);
    assert_eq!(view.phase, Some(mission_phase::Phase::InFlight));
    assert_eq!(view.text(), "In flight · Descent");
    let (state, detail) =
        decode::<mission_phase::FlightStateReply>("flight-state/get-fill").into_parts();
    let view = mission_phase::StateView::resolve(None, &state, &detail.expect("station object"));
    assert_eq!(view.text(), "Fill · Nitrous fill");
}

/// An idle station sends the countdown length with its clock, and the header
/// shows it (`T- 00:10`) instead of dashes.
#[test]
fn an_idle_station_clock_shows_its_countdown_length() {
    let clock: LaunchClockMsg = decode("launch-clock/get-idle");
    assert_eq!(clock.kind, LaunchClockKind::Idle);
    assert_eq!(clock.anchor_timestamp_ms, None);
    assert_eq!(clock.duration_ms, Some(10_000));
    assert_eq!(
        dashboard_settings::launch_clock_display(Some(&clock), Some(1_000), None, false),
        ("T-", "00:10".to_string())
    );
}

#[test]
fn board_recovery_rows_carry_the_fc_reset_and_station_reasons() {
    for name in [
        "board-recovery/status-viewer",
        "board-recovery/status-operator",
    ] {
        let status: board_recovery_model::Status = decode(name);
        let raw = fixture(name);
        for row in raw["boards"].as_array().unwrap() {
            for key in [
                "blocked_reasons",
                "reset_startup_any_state_blocked_reason",
                "reset_fc_startup_warning",
                "fc_phase",
            ] {
                assert!(row.get(key).is_some(), "{name} {} lacks {key}", row["id"]);
            }
            assert!(row["capabilities"].get("reset_startup_any_state").is_some());
        }
        // Recover station: the station's latch state, decoded; hidden while not latched.
        let station = status.station_recovery.as_ref().expect("station_recovery");
        assert!(!station.latched && !station.available, "{name}");
        assert!(station.view().is_none(), "{name}");
        assert_eq!(station.target_state_label, "Startup");
        let fc = status.board("FC").expect("FC row");
        // Only the FC offers the reset; here it is refused with the station's reason.
        assert!(status.fc_reset_advertised(fc));
        let reason = status.fc_reset_reason(fc).expect("refused in the fixture");
        assert_eq!(
            Some(reason.as_str()),
            raw["boards"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["id"] == "FC")
                .unwrap()["reset_startup_any_state_blocked_reason"]
                .as_str()
        );
        for board in status.boards.iter().filter(|board| board.id != "FC") {
            assert!(
                !status.fc_reset_advertised(board),
                "{} must not offer the FC reset",
                board.id
            );
        }
        // A query refusal is shown in the station's words.
        let ab = status.board("AB").unwrap();
        if let Some(reason) = status.query_reason(ab) {
            assert_eq!(
                Some(reason.as_str()),
                ab.blocked_reasons
                    .query
                    .as_deref()
                    .or(Some(reason.as_str()))
            );
        }
    }
}

#[test]
fn board_recovery_status_decodes_and_validates() {
    for (name, user) in [
        ("board-recovery/status-viewer", "viewer"),
        ("board-recovery/status-operator", "operator"),
    ] {
        let status: board_recovery_model::Status = decode(name);
        assert!(status.valid(), "{name} fails the UI's identity checks");
        assert_eq!(status.principal.username.as_deref(), Some(user));
        assert_eq!(status.mode_capability.current, "normal");
        assert!(
            status
                .mode_capability
                .supported_modes
                .iter()
                .any(|m| m == "hitl")
        );
        let ids: Vec<_> = status.boards.iter().map(|b| b.id.as_str()).collect();
        for id in ["FC", "AB", "VB"] {
            assert!(ids.contains(&id), "{name} lists {id}: {ids:?}");
        }
        // Raw keys the lenient (all-default) type would otherwise hide.
        let raw = fixture(name);
        for key in [
            "version",
            "backend_instance",
            "principal",
            "reset_epoch",
            "boards",
            "permissions",
            "mode_capability",
        ] {
            assert!(raw.get(key).is_some(), "{name} lacks {key}");
        }
        for key in [
            "id",
            "label",
            "network",
            "capabilities",
            "output_readback",
            "state_label",
            "recovery_required",
        ] {
            assert!(
                raw["boards"][0].get(key).is_some(),
                "{name} boards lack {key}"
            );
        }
    }
}

#[test]
fn action_policy_carries_network_notes_for_network_outputs() {
    let policy: ActionPolicyMsg = decode("action-policy/get");
    let WsInMsg::ActionPolicy(frame) = decode::<WsInMsg>("websocket/action-policy") else {
        panic!("websocket/action-policy is not an ActionPolicy frame");
    };
    // The websocket fixture carries a QD retraction the station sent and the
    // actuator has not yet reported.
    let qd = frame
        .controls
        .iter()
        .find(|c| c.cmd == "RetractPlumbing")
        .expect("QD control");
    let progress = qd.progress.as_ref().expect("QD retraction progress");
    assert_eq!(progress.state, super::ControlProgressState::Running);
    assert!(!progress.confirmed);
    assert_eq!(progress.remaining_ms, Some(31_000));
    assert!(
        frame
            .controls
            .iter()
            .filter(|c| c.cmd != "RetractPlumbing")
            .all(|c| c.progress.is_none())
    );
    for (name, policy) in [
        ("action-policy/get", policy),
        ("websocket/action-policy", frame),
    ] {
        assert!(!policy.controls.is_empty(), "{name}");
        let underglow = policy
            .controls
            .iter()
            .find(|c| c.cmd == "ToggleAvBayUnderglow")
            .unwrap_or_else(|| panic!("{name} lists the underglow output"));
        assert_eq!(
            underglow.network_note.as_deref(),
            Some("Waiting for network confirmation"),
            "{name}"
        );
        assert_eq!(underglow.requested, Some(true), "{name}");
        assert_eq!(underglow.actuated, None, "{name}");
        assert!(policy.controls.iter().any(|c| c.cmd == "Abort"), "{name}");
        assert!(
            policy
                .controls
                .iter()
                .filter(|c| c.cmd != "ToggleAvBayUnderglow" && c.cmd != "ToggleFlightBuzzer")
                .all(|c| c.network_note.is_none()),
            "{name}"
        );
    }
}

#[test]
fn alert_history_and_acknowledgement_decode() {
    let alerts: Vec<AlertDto> = decode("alerts/list");
    assert_eq!(alerts.len(), 2, "cleared events are not listed");
    assert_eq!(alerts[0].severity, "error");
    assert_eq!(alerts[1].severity, "warning");
    assert!(
        alerts[0].timestamp_ms > alerts[1].timestamp_ms,
        "newest first"
    );
    assert!(
        alerts
            .iter()
            .all(|a| !a.message.is_empty() && a.condition.is_none())
    );

    let ack: AlertAckStateMsg = decode("alerts/ack");
    assert_eq!(ack.warning_ack_timestamp_ms, alerts[1].timestamp_ms);
    assert_eq!(ack.error_ack_timestamp_ms, alerts[0].timestamp_ms);
    assert!(
        ack.history_cleared_through_ms > 0,
        "the clear point is sent, not defaulted"
    );
    assert!(
        fixture("alerts/ack")
            .get("history_cleared_through_ms")
            .is_some()
    );
    assert!(
        alerts
            .iter()
            .all(|a| a.timestamp_ms > ack.history_cleared_through_ms)
    );

    let WsInMsg::AlertAckState(frame) = decode::<WsInMsg>("websocket/alert-ack-state") else {
        panic!("websocket/alert-ack-state is not an AlertAckState frame");
    };
    assert_eq!(frame, ack);
}

#[test]
fn radio_link_stats_use_the_ui_field_names() {
    let status: radio_link_stats::LinkStatsStatus = decode("radio/link-stats");
    let raw = fixture("radio/link-stats");
    for key in [
        "available",
        "read_allowed",
        "blocked_reason",
        "running",
        "poll_period_s",
        "last_read",
        "reads",
        "host_last_5_min",
    ] {
        assert!(raw.get(key).is_some(), "radio/link-stats lacks {key}");
    }
    let read = &raw["last_read"];
    for key in [
        "unix_ms",
        "trigger",
        "outcome",
        "summary",
        "identity",
        "counters",
        "signal",
        "damaged_vs_lost",
        "raw",
        "radio_hold_ms",
        "data_mode",
    ] {
        assert!(read.get(key).is_some(), "link-stats reads lack {key}");
    }
    for key in [
        "local_rssi",
        "local_noise",
        "packets_since_report",
        "rx_errors",
        "corrected_packets",
    ] {
        assert!(
            read["counters"].get(key).is_some(),
            "modem counters lack {key}"
        );
    }
    for key in ["margin", "margin_db_sik_scale", "rssi_dbm_sik_scale"] {
        assert!(read["signal"].get(key).is_some(), "signal lacks {key}");
    }
    for key in [
        "air_received",
        "air_damaged_dropped",
        "air_corrected",
        "host_frames_good",
        "host_damaged",
        "reliable_retries",
        "damaged_percent",
    ] {
        assert!(
            read["damaged_vs_lost"].get(key).is_some(),
            "damaged_vs_lost lacks {key}"
        );
    }
    for key in [
        "span_ms",
        "good_frames",
        "crc_failures",
        "crc_failure_percent",
        "radio_rx_packets",
        "radio_tx_packets",
        "radio_tx_retries",
        "retry_percent",
    ] {
        assert!(
            raw["host_last_5_min"].get(key).is_some(),
            "host counters lack {key}"
        );
    }
    assert!(status.available && status.read_allowed);
    let last = status.last_read.as_ref().unwrap();
    assert_eq!(
        radio_link_stats::outcome_label(last),
        "Modem statistics read"
    );
    assert!(
        radio_link_stats::signal_line(last)
            .unwrap()
            .starts_with("RSSI 176")
    );
    assert!(
        radio_link_stats::damaged_line(last.damaged_vs_lost.as_ref().unwrap())
            .contains("dropped 5 damaged")
    );
    assert!(
        radio_link_stats::host_line(status.host_last_5_min.as_ref().unwrap())
            .contains("430 good frames")
    );
}

#[test]
fn radio_modem_status_uses_the_ui_field_names() {
    let status: radio_modem_health::ModemStatus = decode("radio/modem");
    // Every field is optional in the UI type, so check the names it reads.
    let raw = fixture("radio/modem");
    for key in [
        "available",
        "profile_name",
        "opt_in_profile",
        "rolled_out_all_nodes",
        "configured_mode",
        "running",
        "reconfiguration_allowed",
        "blocked_reason",
        "needs_attention",
        "report",
        "rf_board",
        "receive_quality",
    ] {
        assert!(raw.get(key).is_some(), "radio/modem lacks {key}");
    }
    for key in [
        "outcome",
        "summary",
        "trigger",
        "identity",
        "registers",
        "warnings",
        "eeprom_saved",
        "data_mode",
    ] {
        assert!(
            raw["report"].get(key).is_some(),
            "radio/modem report lacks {key}"
        );
    }
    for key in ["number", "name", "observed", "expected", "policy", "status"] {
        assert!(
            raw["report"]["registers"][0].get(key).is_some(),
            "modem register rows lack {key}"
        );
    }
    for key in ["good_frames_last_minute", "crc_failures_last_minute"] {
        assert!(
            raw["receive_quality"].get(key).is_some(),
            "receive_quality lacks {key}"
        );
    }
    assert!(status.available && status.configured_mode == "fix");
    assert_eq!(
        radio_modem_health::outcome_label(&status),
        "Radio modem settings match the profile"
    );
    let report = status.report.as_ref().unwrap();
    assert_eq!(report.registers[0].name.as_deref(), Some("GLOBAL_RETRIES"));
    assert_eq!(report.registers[0].policy, "fix");
    let rf = status.rf_board.as_ref().expect("rf_board");
    for key in [
        "outcome",
        "summary",
        "pending",
        "needs_attention",
        "eeprom_saved",
        "forwarding_entries",
        "max_data",
    ] {
        assert!(raw["rf_board"].get(key).is_some(), "rf_board lacks {key}");
    }
    assert_eq!(rf.outcome, "matched");
    assert_eq!(
        status
            .receive_quality
            .as_ref()
            .unwrap()
            .good_frames_last_minute,
        120
    );
}

/// No UI code reads `/api/network_diagnostics` yet; this pins the shape of
/// its `radio_tx_budget` for the first consumer.
#[test]
fn radio_tx_budget_shape_is_known() {
    let budget = fixture("network-diagnostics/radio-tx-budget");
    for key in [
        "pending_bytes",
        "pending_control_bytes",
        "pending_ordinary_bytes",
        "parked_frames",
        "parked_bytes",
        "control_limit_bytes",
        "ordinary_limit_bytes",
        "refusals",
    ] {
        assert!(
            budget[key].is_u64() || budget[key].is_object(),
            "radio_tx_budget lacks {key}: {budget}"
        );
    }
    assert!(
        budget["refusals"]
            .as_object()
            .unwrap()
            .values()
            .all(Value::is_u64)
    );
}

/// The "Igniter fired" information notice: the live `Notification` frame pops
/// up (and auto-dismisses like every live popup); the same entry seeds the
/// Notification Center from `GET /api/notifications`.
#[test]
fn igniter_fired_notification_frame_and_route_decode() {
    let WsInMsg::Notification(notice) = decode::<WsInMsg>("websocket/notification-igniter-fired")
    else {
        panic!("not a Notification frame");
    };
    assert_eq!(
        notice.message,
        "Igniter fired: current rose to 5.9 A (estimated)"
    );
    assert!(!notice.persistent);
    assert_eq!((notice.action_label, notice.action_cmd), (None, None));
    let list: Vec<PersistentNotification> = decode("notifications/igniter-fired");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].message, notice.message);
}

/// The FC's Kalman filter status: the `FcEstimator` frame after it started at
/// T+0.3 s shows "running" with that start, and the route decodes too.
#[test]
fn fc_estimator_frame_and_route_decode_into_the_launch_notice() {
    let WsInMsg::FcEstimator(view) = decode::<WsInMsg>("websocket/fc-estimator") else {
        panic!("not an FcEstimator frame");
    };
    assert_eq!(view.state, "running");
    assert_eq!(view.phase.as_deref(), Some("converged"));
    assert_eq!(view.started_t_plus_ms, Some(289));
    assert_eq!(view.running_for_ms, Some(2_261));
    assert!(view.launch_seen && view.expected);
    assert_eq!(view.baro_mode.as_deref(), Some("tracking"));
    let n = fc_estimator_notice::notice(&view).expect("shown after Launch");
    assert_eq!(n.title, "FC estimator: running (converged)");
    assert_eq!(
        n.body,
        "Kalman filter started at T+0.3 s · running for 0:02 · Baro ref 1003.2 hPa · drift -0.8 hPa · tracking"
    );
    let idle: fc_estimator_notice::FcEstimatorView = decode("fc-estimator/get");
    assert_eq!(idle.state, "unknown");
    assert_eq!(
        fc_estimator_notice::notice(&idle),
        None,
        "nothing on the pad"
    );
}

/// The station's link health (NetworkTopology `link_health`) decodes with
/// the dashboard's types and reaches the live diagrams' `link:<id>`
/// bindings: every link the shipped flight view binds is served.
#[test]
fn link_health_decodes_and_covers_the_diagram_bindings() {
    use super::types::{LinkHealthState, NetworkTopologyMsg};
    let mut raw = fixture("network-topology/link-health");
    raw["generated_ms"] = 0.into();
    let msg: NetworkTopologyMsg = serde_json::from_value(raw).expect("NetworkTopology");
    let link = |id: &str| {
        msg.link_health
            .iter()
            .find(|l| l.id == id)
            .unwrap_or_else(|| panic!("link {id}"))
    };
    assert_eq!(link("fill").state, LinkHealthState::Fresh);
    assert_eq!(link("fill").stale_after_ms, Some(3_000));
    assert!(link("av_bay").summary.contains("via RRLS"));
    assert_eq!(link("rrls").summary, "relaying both ways");
    assert_eq!(link("rrls_relay").age_ms, None);
    let flight = super::live_diagrams::topology::bundled_text("flight");
    for id in ["fill", "av_bay", "rrls", "rrls_relay"] {
        assert!(flight.contains(&format!("\"link:{id}\"")), "{id}");
    }
}

/// The FC's card in the network health section: the station describes its
/// Kalman line (Disabled / Armed / Running, the FC state and who started it)
/// and the card renders it as given.
#[test]
fn fc_health_card_carries_the_kalman_line() {
    let row: super::types::NetworkBoardHealthEntry = decode("network-diagnostics/fc-health-card");
    assert_eq!(row.sender_id, "FC");
    let kalman = row
        .health_lines
        .iter()
        .find(|line| line.key == "kalman")
        .expect("Kalman line");
    assert_eq!(
        (
            kalman.name.as_str(),
            kalman.badge.as_str(),
            kalman.tone.as_str()
        ),
        ("Kalman", "Running", "healthy")
    );
    assert!(
        kalman.value.contains("Launch") && kalman.value.contains("station Launch"),
        "{}",
        kalman.value
    );
}

/// Recovery search: the station's replies decode with the UI's types, the
/// opt-in arms the outbox, uploads are acknowledged, and the refusals a
/// device must stop on are classified as such.
#[test]
fn recovery_search_replies_decode_and_drive_the_outbox() {
    use recovery_search::{Failure, OptInReply, Outbox, Status, UploadReply, classify};
    let status: Status = decode("recovery-search/status");
    assert!(status.active && status.accepting_uploads);
    assert_eq!(status.overlay["kind"], "search_coverage");
    assert!(
        status
            .stats
            .percent_covered
            .is_some_and(|p| p > 0.0 && p < 100.0)
    );
    // Two users: the viewer (session width) and the lead (own 20 m width).
    assert_eq!(status.searchers.len(), 2);
    assert_eq!(
        status.target.as_ref().map(|t| t.source.as_str()),
        Some("los_prediction")
    );
    let kinds: Vec<&str> = status.overlay["areas"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["kind"].as_str())
        .collect();
    assert!(kinds.contains(&"uncovered") && !kinds.contains(&"search_swath"));
    // The searched ground is the separate, merged `searched_area` layer.
    let area: super::recovery::searched_area::SearchedArea =
        decode("recovery-search/searched-area");
    assert_eq!(area.overlay["id"], "searched_area");
    assert_eq!(area.users.len(), 2);
    assert!(area.users.iter().any(|u| u.swath_width_m == vec![20.0]));
    // The viewer may clear their own area (their legend entry), not all of it.
    assert!(status.can_clear_own && !status.can_clear_all);
    let own = status.own_user_id.clone().expect("own user id");
    assert!(
        area.users
            .iter()
            .any(|u| u.id == own && u.username == "viewer")
    );
    use super::recovery::searched_area::ClearTarget;
    assert_eq!(
        ClearTarget::Own.path(Some(&own)),
        Some(format!("/api/recovery_search/tracks?user={own}"))
    );
    assert_eq!(status.primary_link, None, "not an RRLS");
    let opt: OptInReply = decode("recovery-search/opt-in");
    let mut outbox = Outbox::new("gs|viewer", &opt.device_id);
    outbox.arm(
        opt.session_id.as_deref().unwrap(),
        opt.opt_in_id.as_deref().unwrap(),
        opt.max_seq,
    );
    // Reloaded with the station's view of this device: still sharing.
    outbox.reconcile(&status);
    assert!(outbox.armed());
    let accepted: UploadReply = decode("recovery-search/track-accepted");
    assert_eq!((accepted.accepted, accepted.max_seq), (25, Some(25)));
    let duplicate: UploadReply = decode("recovery-search/track-duplicate");
    assert_eq!((duplicate.accepted, duplicate.duplicates), (0, 25));
    let refused = format!(
        "HTTP 403: {}",
        fixture("recovery-search/refused-not-opted-in")
    );
    assert_eq!(classify(&refused), Failure::Refused);
    let stopped: Status = decode("recovery-search/stopped");
    assert!(
        !stopped.active && stopped.accepting_uploads,
        "late uploads still merge after a stop"
    );
    let cleared_own: Status = decode("recovery-search/cleared-own");
    assert!(
        cleared_own.stats.points > 0,
        "only the viewer's own track went"
    );
    assert!(!cleared_own.can_clear_own);
    let cleared: Status = decode("recovery-search/cleared");
    assert_eq!(cleared.stats.points, 0);
    assert!(cleared.can_clear_all, "an administrator clears all of it");
    let started: Status = decode("recovery-search/started");
    assert!(started.active && started.searchers.is_empty());
    assert!(
        !started.can_clear_all && !started.can_clear_own,
        "starting the search grants no clear"
    );
    // Operator-only and admin-only refusals carry a code and a message.
    for name in [
        "recovery-search/refused-start-viewer",
        "recovery-search/refused-clear-viewer",
        "recovery-search/refused-clear-other-user",
    ] {
        let refusal = fixture(name);
        assert_eq!(refusal["code"], "forbidden", "{name}");
        assert!(
            igt::refusal(&format!("HTTP 403: {refusal}")).len() > 10,
            "{name}"
        );
    }
}

/// The proximity lock status, on real backend replies: the gated / allowed
/// lists come from the station, an ignored device carries who and why, and
/// without a pad the lock is active with that reason.
#[test]
fn proximity_status_decodes_with_the_stations_lists() {
    use super::proximity_lock::{DeviceState, Status};
    let active: Status = serde_json::from_value(fixture("proximity/status-active"))
        .expect("the UI decodes the proximity status");
    assert!(active.active && active.pad.is_some());
    assert!(!active.blocked_commands.is_empty());
    assert!(!active.allowed_commands.is_empty());
    assert!(!active.gateable_commands.is_empty());
    for allowed in &active.allowed_commands {
        assert!(!active.blocked_commands.contains(allowed), "{allowed}");
    }
    assert_eq!(active.counts.in_range, 1);
    let ignored: Status = serde_json::from_value(fixture("proximity/ignore")).unwrap();
    assert!(!ignored.active, "the only device in range is ignored");
    let device = ignored
        .devices
        .iter()
        .find(|d| d.ignored.is_some())
        .expect("an ignored device");
    assert_eq!(device.state, DeviceState::InRange);
    assert_eq!(ignored.counts.ignored, 1);
    let no_pad: Status = serde_json::from_value(fixture("proximity/status-no-pad")).unwrap();
    // No pad only warns: distance cannot be checked, nothing is refused.
    assert!(!no_pad.active && !no_pad.condition && no_pad.pad.is_none());
    assert!(
        no_pad
            .warning
            .as_deref()
            .is_some_and(|w| w.contains("distance cannot be checked"))
    );
}

#[test]
fn board_sd_upload_replies_decode_with_the_upload_panel_types() {
    use super::recording::board_sd_upload::{
        IssuedUploadToken, UploadResult, UploadToken, WaitingList, result_line,
    };
    let matched: UploadResult = decode("board-sd/upload-matched");
    assert_eq!(matched.status, "matched");
    assert_eq!(matched.board.as_deref(), Some("HTFP"));
    let capture = matched.capture.clone().expect("the fire it went to");
    assert!(capture.id.is_some() && capture.covers_file && !capture.open);
    assert!(capture.burn_report_id.is_some());
    assert!(result_line(&matched).contains("matched to its fire"));
    let again: UploadResult = decode("board-sd/upload-already");
    assert!(again.already && again.status == "matched");
    let none: UploadResult = decode("board-sd/upload-no-capture");
    assert_eq!(none.status, "no_capture");
    assert!(!none.candidates.is_empty() && none.candidates.iter().all(|c| c.id.is_some()));
    let invalid: UploadResult = decode("board-sd/upload-invalid");
    assert_eq!(invalid.status, "invalid");
    assert!(!invalid.message.is_empty());
    let waiting: WaitingList = decode("board-sd/uploads");
    assert_eq!(waiting.uploads.len(), 1);
    assert_eq!(waiting.uploads[0].status, "no_capture");
    assert!(waiting.boards.iter().any(|b| b == "HTFP"));
    assert!(waiting.max_bytes > 0 && waiting.max_waiting > 0);
    let issued: IssuedUploadToken = decode("board-sd/upload-token-issued");
    assert!(issued.token.starts_with("gsu1."));
    assert_eq!(issued.permissions, vec!["upload_board_data".to_string()]);
    let tokens: Vec<UploadToken> = decode("board-sd/upload-tokens");
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].label, "HTFP UI");
    assert!(tokens[0].paired.is_none(), "issued by hand");
}

/// Pair extra hardware (GroundStation26 docs/integration/device-pairing.md):
/// the panel's kinds, code and states, the paired devices list, and the
/// device's claim and refusals (the HTFP UI's side, checked for shape).
#[test]
fn device_pairing_decodes_with_the_panel_types() {
    use super::recording::board_sd_upload::UploadToken;
    use super::settings::device_pairing::{CodeStatus, CreatedCode, DeviceKind};
    let kinds: Vec<DeviceKind> = decode("pairing/device-kinds");
    let htfp = kinds
        .iter()
        .find(|k| k.kind == "HTFP")
        .expect("the HTFP kind");
    assert_eq!(htfp.permissions, vec!["upload_board_data".to_string()]);
    assert!(!htfp.label.is_empty() && !htfp.description.is_empty());
    assert!(htfp.instructions.contains("HTFP UI"));
    let created: CreatedCode = decode("pairing/device-code-created");
    assert_eq!(created.code.len(), 9);
    assert_eq!(created.code.as_bytes()[4], b'-');
    assert_eq!(created.kind, "HTFP");
    assert!(created.expires_in_ms > 0 && created.ttl_hours == 8760);
    assert_eq!(created.instructions, htfp.instructions);
    let waiting: CodeStatus = decode("pairing/device-code-waiting");
    assert_eq!(waiting.state, "waiting");
    assert_eq!(waiting.id, created.id);
    assert!(waiting.device_name.is_none());
    let claimed: CodeStatus = decode("pairing/device-code-claimed");
    assert_eq!(claimed.state, "claimed");
    assert_eq!(claimed.device_name.as_deref(), Some("HTFP test stand"));
    assert!(claimed.claimed_at_ms.is_some() && claimed.token_id.is_some());
    let cancelled: CodeStatus = decode("pairing/device-code-cancelled");
    assert_eq!(cancelled.state, "cancelled");
    assert!(cancelled.reason.is_some());
    let paired: Vec<UploadToken> = decode("pairing/paired-upload-tokens");
    assert_eq!(paired.len(), 1);
    let device = paired[0].paired.clone().expect("a paired token");
    assert_eq!(device.kind, "HTFP");
    assert_eq!(device.device_name, "HTFP test stand");
    assert_eq!(paired[0].label, "HTFP: HTFP test stand");
    assert_eq!(Some(paired[0].id.clone()), claimed.token_id);
    // The device's side.
    let request = fixture("pairing/claim-request");
    for field in ["code", "kind", "device_name", "device_id"] {
        assert!(request[field].is_string(), "{field}");
    }
    let ok = fixture("pairing/claim-ok");
    assert!(ok["token"].as_str().unwrap().starts_with("gsu1."));
    assert_eq!(ok["token_id"], paired[0].id.as_str());
    assert_eq!(ok["kind"], "HTFP");
    assert!(ok["station_id"].is_string() && ok["station_name"].is_string());
    assert!(ok["http_port"].is_u64() && ok["expires_at_ms"].is_i64());
    assert!(ok["https_port"].is_null() || ok["https_port"].is_u64());
    assert!(ok["tls_cert_sha256"].is_null() || ok["tls_cert_sha256"].is_string());
    let invalid = fixture("pairing/claim-invalid");
    assert_eq!(invalid["status"], "error");
    assert_eq!(invalid["code"], "pairing_code_invalid");
    let limited = fixture("pairing/claim-rate-limited");
    assert_eq!(limited["code"], "rate_limited");
    assert!(limited["retry_after_ms"].is_u64());
}

/// Live and the burn report carry one tank-source shape (GroundStation26
/// `tank_source.rs`): the live ingest's `tank_pressure_source` decodes as the
/// burn report's, with the same health values.
#[test]
fn the_live_and_burn_report_tank_sources_share_one_shape() {
    use super::flight::burn_report_view::TankSource;
    let status = fixture("integration/htfp-live-status");
    let live: TankSource = serde_json::from_value(status["tank_pressure_source"].clone()).unwrap();
    let health = [
        "healthy",
        "absent",
        "disabled_at_source",
        "sensor_fault",
        "railed",
        "floating",
        "flat",
    ];
    assert!(["valve_board", "htfp", "none"].contains(&live.source.as_str()));
    assert!(health.contains(&live.valve_board.as_str()) && health.contains(&live.htfp.as_str()));
    assert!(status["tank_pressure_source"]["tank_pt_suspect"].is_boolean());
    let summary = fixture("replay-bundle/review/fire-burn-summary");
    let text = summary.to_string();
    assert!(text.contains("\"tank_pressure_source\"") && !text.contains("\"tank_source\""));
}

/// The chamber source has the tank source's shape (GroundStation26
/// `chamber_source.rs`): the live `chamber_pressure_source` decodes as the
/// burn report's, with the documented health values.
#[test]
fn the_live_and_burn_report_chamber_sources_share_one_shape() {
    use super::flight::burn_report_view::ChamberSource;
    let health = [
        "healthy",
        "absent",
        "not_installed",
        "disabled_at_source",
        "no_signal",
        "over_range",
        "invalid",
    ];
    for name in [
        "integration/htfp-live-status",
        "integration/htfp-live-reply-chamber",
    ] {
        let reply = fixture(name);
        let live: ChamberSource =
            serde_json::from_value(reply["chamber_pressure_source"].clone()).unwrap();
        assert!(
            ["daq", "htfp", "none"].contains(&live.source.as_str()),
            "{name}"
        );
        assert!(health.contains(&live.daq.as_str()) && health.contains(&live.htfp.as_str()));
        assert!(reply["chamber_pressure_source"]["chamber_pt_suspect"].is_boolean());
        assert!(reply["chamber_pressure_source"]["daq_present"].is_boolean());
    }
    let summary = fixture("replay-bundle/review/fire-burn-summary");
    let text = summary.to_string();
    assert!(
        text.contains("\"chamber_pressure_source\"")
            && text.contains("\"chamber_secondary_curve\"")
    );
}
