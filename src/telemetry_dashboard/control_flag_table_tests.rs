//! Equivalence table for the command decisions on the Abort and Launch path:
//! every command x every relevant state (station role, account, primary
//! proxy, policy, board abort, epoch fencing), recorded from the code as it
//! was before the station declared per-command flags
//! (`tests/fixtures/control-flags/before-table.json`). The table must stay
//! identical: same commands allowed, same controls disabled, same reasons.
//!
//! Since A8 the expected table is the recorded one with ABORT enabled in
//! every button-enable row (ABORT is never disabled); see [`recorded`].
use super::*;
use crate::auth::{CommandProxyStatus, Permissions, SessionStatus};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Every command a station mode serves, the app-side names (close toggles,
/// local commands, permission names) and one the station never declared.
pub(super) const VOCABULARY: &[&str] = &[
    "Abort",
    "Launch",
    "GroundStationLaunch",
    "AdvanceFlightState",
    "RewindFlightState",
    "Dump",
    "NormallyOpen",
    "Pilot",
    "Igniter",
    "IgniterSequence",
    "RetractPlumbing",
    "Nitrogen",
    "NitrogenClose",
    "Nitrous",
    "NitrousClose",
    "StartFill",
    "PauseFill",
    "CancelFill",
    "ContinueFillSequence",
    "NitrogenTest",
    "ValveSelfTest",
    "Turbocharge",
    "StartFillDumpTest",
    "OpenDumpForTest",
    "Postinit",
    "ResetSim",
    "ToggleButtonInterlock",
    "ToggleGroundStationControl",
    "ToggleLaunchInterlock",
    "TogglePlumbingDelayInterlock",
    "ToggleChecklistInterlock",
    "ToggleSupplyInterlock",
    "ToggleBoardStateProofInterlock",
    "TogglePhysicalLaunchMode",
    "ToggleAvBayUnderglow",
    "ToggleFlightBuzzer",
    "ResetLaunchLatch",
    "ResetFlightState",
    "ResetTClock",
    "RadioModemCheck",
    "DeployParachute",
    "ExpandParachute",
    "ReinitSensors",
    "ReinitBarometer",
    "ReinitIMU",
    "DisableIMU",
    "KalmanStop",
    "KalmanReset",
    "KalmanStart",
    "FcSdRetry",
    "IgtEnter",
    "IgtExit",
    "IgtThrust",
    "FirmwareUpdate",
    "RecoverStation",
    "StreamControl",
    "NeverDeclaredCommand",
];

fn fixture_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("control-flags")
        .join("before-table.json")
}

// ---- accounts, roles and primary-proxy states -------------------------------

fn accounts() -> Vec<(&'static str, Vec<String>, Permissions, Vec<String>)> {
    let send = Permissions {
        send_commands: true,
        view_data: true,
        ..Default::default()
    };
    let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    vec![
        ("admin", names(&["admin"]), Permissions::default(), vec![]),
        ("operator_all", vec![], send.clone(), vec![]),
        (
            "operator_valves",
            vec![],
            send.clone(),
            names(&["Nitrogen", "Nitrous", "Pilot"]),
        ),
        (
            "operator_close_names",
            vec![],
            send.clone(),
            names(&["NitrogenClose", "NitrousClose"]),
        ),
        (
            "operator_abort_only",
            vec![],
            send.clone(),
            names(&["Abort"]),
        ),
        (
            "operator_launch",
            vec![],
            send,
            names(&["Launch", "GroundStationLaunch", "AdvanceFlightState"]),
        ),
        (
            "viewer",
            vec![],
            Permissions {
                view_data: true,
                ..Default::default()
            },
            vec![],
        ),
    ]
}

fn proxies() -> Vec<(&'static str, Option<CommandProxyStatus>)> {
    let all: Vec<String> = VOCABULARY.iter().map(|s| s.to_string()).collect();
    let ready = CommandProxyStatus {
        supported: true,
        paired: true,
        connected: true,
        available: true,
        ..Default::default()
    };
    vec![
        ("absent", None),
        ("unpaired", Some(CommandProxyStatus::default())),
        (
            "ready_all",
            Some(CommandProxyStatus {
                supported_commands: all.clone(),
                ..ready.clone()
            }),
        ),
        ("ready_none", Some(ready.clone())),
        (
            "unavailable_all",
            Some(CommandProxyStatus {
                available: false,
                supported_commands: all,
                reason: "link down".into(),
                ..ready.clone()
            }),
        ),
        (
            "takeover",
            Some(CommandProxyStatus {
                takeover: true,
                takeover_commands: vec![
                    "DeployParachute".into(),
                    "ExpandParachute".into(),
                    "ToggleFlightBuzzer".into(),
                ],
                ..ready
            }),
        ),
    ]
}

fn statuses() -> Vec<(String, SessionStatus)> {
    let mut out = Vec::new();
    for (role_name, role) in [
        ("none", None),
        ("primary", Some("primary")),
        ("rrls", Some("rrls")),
    ] {
        let proxy_list = if role == Some("rrls") {
            proxies()
        } else {
            vec![("absent", None)]
        };
        for (account, roles, permissions, allowed) in accounts() {
            for (proxy_name, proxy) in &proxy_list {
                out.push((
                    format!("{role_name}/{account}/{proxy_name}"),
                    SessionStatus {
                        authenticated: true,
                        roles: roles.clone(),
                        permissions: permissions.clone(),
                        allowed_commands: allowed.clone(),
                        station_role: role.map(str::to_string),
                        command_proxy: proxy.clone(),
                        ..Default::default()
                    },
                ));
            }
        }
    }
    out
}

/// The RRLS clock reset also depends on a process-wide probe other tests set;
/// that branch is not part of this change, so it is left out on the RRLS.
fn permission_skipped(status: &SessionStatus, cmd: &str) -> bool {
    status.station_role.as_deref() == Some("rrls") && cmd == "ResetTClock"
}

// ---- policies ---------------------------------------------------------------

fn control(cmd: &str, enabled: bool, fence: EpochFence) -> Value {
    json!({
        "cmd": cmd,
        "enabled": enabled,
        "blink": if enabled { "slow" } else { "none" },
        "actuated": null,
        "epoch_fence": match fence { EpochFence::Ordinary => "ordinary", EpochFence::EmergencyStop => "emergency_stop" },
    })
}

fn policy_value(software: bool, local_phase: bool, controls: impl Iterator<Item = Value>) -> Value {
    json!({
        "key_enabled": true,
        "software_buttons_enabled": software,
        "local_phase_controls": local_phase,
        "controls": controls.collect::<Vec<_>>(),
    })
}

fn policies() -> Vec<(&'static str, Value)> {
    let every = |enabled: bool, fence: EpochFence| {
        VOCABULARY
            .iter()
            .map(move |cmd| control(cmd, enabled, fence))
    };
    vec![
        ("default_locked", Value::Null),
        (
            "all_enabled",
            policy_value(true, false, every(true, EpochFence::Ordinary)),
        ),
        (
            "all_disabled",
            policy_value(true, false, every(false, EpochFence::Ordinary)),
        ),
        (
            "software_off_all_enabled",
            policy_value(false, false, every(true, EpochFence::Ordinary)),
        ),
        (
            "software_off_emergency_fence",
            policy_value(false, false, every(true, EpochFence::EmergencyStop)),
        ),
        (
            "abort_absent",
            policy_value(
                true,
                false,
                VOCABULARY
                    .iter()
                    .filter(|cmd| **cmd != "Abort")
                    .map(|cmd| control(cmd, true, EpochFence::Ordinary)),
            ),
        ),
        ("empty", policy_value(true, false, std::iter::empty())),
        (
            "empty_software_off",
            policy_value(false, false, std::iter::empty()),
        ),
    ]
}

/// The policy as the app holds it: the default before any policy arrived,
/// else the station's document.
pub(super) fn decode_policy(value: &Value) -> ActionPolicyMsg {
    if value.is_null() {
        ActionPolicyMsg::default_locked()
    } else {
        serde_json::from_value(value.clone()).expect("policy decodes")
    }
}

fn board_abort_states() -> Vec<(&'static str, BoardAbortSnapshot)> {
    let snapshot = |value: Value| serde_json::from_value::<BoardAbortSnapshot>(value).unwrap();
    let error = |blocking: bool| {
        json!({"source":"board_abort:VB","board":"VB","board_label":"Valve Board",
            "timestamp_ms":1,"message":"m","launch_blocking":blocking})
    };
    vec![
        ("clear", BoardAbortSnapshot::default()),
        (
            "abort_blocking",
            snapshot(json!({"version":1,"active_errors":[error(true)]})),
        ),
        (
            "abort_absent_board",
            snapshot(json!({"version":1,"active_errors":[error(false)]})),
        ),
        (
            "two_boards_abort",
            snapshot(json!({"version":1,"active_errors":[error(true),
                {"source":"board_abort:FC","board":"FC","board_label":"Flight Computer",
                 "timestamp_ms":2,"message":"m"}]})),
        ),
        (
            "history_error",
            snapshot(json!({"version":1,"history_error":"disk unreadable"})),
        ),
        (
            "history_error_blank",
            snapshot(json!({"version":1,"history_error":" "})),
        ),
        (
            "history_error_hitl",
            snapshot(json!({"version":1,"history_error":"disk","history_blocks_launch":false})),
        ),
        (
            "missing_state",
            snapshot(json!({"version":1,"missing_required_state":["FC","VB"]})),
        ),
        (
            "retraction_closed",
            snapshot(json!({"version":1,"retraction":{"configured":true,"allowed":false}})),
        ),
        (
            "retraction_open",
            snapshot(json!({"version":1,"retraction":{"configured":true,"allowed":true}})),
        ),
    ]
}

// ---- the table --------------------------------------------------------------

fn allowed(cmds: impl Iterator<Item = &'static str>) -> Value {
    json!(cmds.collect::<Vec<_>>())
}

/// Where the decisions take each command's flags from.
pub(super) enum Inputs {
    /// No declaration: a station that sends no `command_flags` (and the
    /// policy before one arrives); the app's built-in table.
    Undeclared,
    /// The station's declaration, as its action policy serves it (contract
    /// fixture `action-policy/get`).
    Station(Value),
    /// A declaration naming no emergency command: ignored, so ABORT is never
    /// locked out.
    WithoutEmergency,
    /// Any other declaration (hostile or partial ones in the hardening runs).
    Declared(Value),
}

impl Inputs {
    fn declaration(&self) -> Option<Value> {
        match self {
            Self::Undeclared => None,
            Self::Station(flags) => Some(flags.clone()),
            Self::WithoutEmergency => Some(json!({"Pilot": {"bypass_proxy": true}})),
            Self::Declared(flags) => Some(flags.clone()),
        }
    }
    fn policy(&self, value: &Value) -> ActionPolicyMsg {
        let mut value = value.clone();
        if let (Some(flags), Some(object)) = (self.declaration(), value.as_object_mut()) {
            object.insert("command_flags".into(), flags);
        }
        decode_policy(&value)
    }
    fn flags(&self, cmd: &str) -> crate::control_flags::ControlFlags {
        let declared = self
            .declaration()
            .and_then(|flags| serde_json::from_value(flags).ok());
        crate::control_flags::resolve_in(declared.as_ref(), cmd)
    }
    fn can_send(&self, status: &SessionStatus, cmd: &str) -> bool {
        crate::auth::can_send_command_with_flags(status, cmd, &self.flags(cmd))
    }
    fn authority(
        &self,
        policy: &ActionPolicyMsg,
        required: bool,
        observed: bool,
        cmd: &str,
    ) -> String {
        let emergency = policy.command_flags(cmd).emergency;
        format!(
            "{:?}",
            command_owner::authority_kind(required, observed, emergency)
        )
    }
}

pub(super) fn table(inputs: &Inputs) -> Value {
    // can_send_command: station role x account x primary proxy.
    let mut permissions = BTreeMap::new();
    for (name, status) in statuses() {
        permissions.insert(
            name,
            allowed(
                VOCABULARY.iter().copied().filter(|cmd| {
                    !permission_skipped(&status, cmd) && inputs.can_send(&status, cmd)
                }),
            ),
        );
    }

    // Button enable: policy x RRLS x epoch fencing.
    let mut enabled = BTreeMap::new();
    for (name, value) in policies() {
        let policy = inputs.policy(&value);
        for rrls in [false, true] {
            for fencing in [false, true] {
                enabled.insert(
                    format!("{name}/rrls={rrls}/fencing={fencing}"),
                    allowed(VOCABULARY.iter().copied().filter(|cmd| {
                        action_policy_control_enabled_for(&policy, cmd, rrls, fencing)
                    })),
                );
            }
        }
    }

    // Board abort: snapshot x local phase controls -> disabled controls,
    // their blink and the reason line.
    let mut board_abort = BTreeMap::new();
    for (name, snapshot) in board_abort_states() {
        for local_phase in [false, true] {
            let value = policy_value(
                true,
                local_phase,
                VOCABULARY
                    .iter()
                    .map(|cmd| control(cmd, true, EpochFence::Ordinary)),
            );
            let mut policy = inputs.policy(&value);
            snapshot.constrain_launch_policy(&mut policy);
            let disabled: Vec<_> = policy
                .controls
                .iter()
                .filter(|c| !c.enabled)
                .map(|c| json!({"cmd": c.cmd, "blink": format!("{:?}", c.blink)}))
                .collect();
            let still_blinking = policy
                .controls
                .iter()
                .filter(|c| c.enabled && c.blink != BlinkMode::Slow)
                .count();
            board_abort.insert(
                format!("{name}/local_phase={local_phase}"),
                json!({
                    "disabled": disabled,
                    "enabled_with_changed_blink": still_blinking,
                    "reason": snapshot.launch_message(),
                }),
            );
        }
    }

    // Command owner authority: fencing x observed emergency classification.
    let mut authority = BTreeMap::new();
    let policy = inputs.policy(&policy_value(
        true,
        false,
        VOCABULARY
            .iter()
            .map(|cmd| control(cmd, true, EpochFence::Ordinary)),
    ));
    for required in [false, true] {
        for observed in [false, true] {
            let mut kinds: BTreeMap<String, Vec<&str>> = BTreeMap::new();
            for cmd in VOCABULARY {
                kinds
                    .entry(inputs.authority(&policy, required, observed, cmd))
                    .or_default()
                    .push(cmd);
            }
            authority.insert(
                format!("required={required}/observed={observed}"),
                json!(kinds),
            );
        }
    }

    json!({
        "can_send_command": permissions,
        "control_enabled": enabled,
        "board_abort_launch_constraint": board_abort,
        "command_owner_authority": authority,
    })
}

fn recorded_before() -> Value {
    let text = std::fs::read_to_string(fixture_path()).expect("before-table fixture");
    serde_json::from_str(&text).expect("before-table fixture is JSON")
}

/// The recorded table with the one intended change (Rylan, A8): ABORT is
/// never disabled, so it is enabled in every `control_enabled` row (before:
/// disabled when the policy's control said so or software controls were
/// off). Every other decision is exactly the recorded one.
pub(super) fn recorded() -> Value {
    let mut table = recorded_before();
    for row in table["control_enabled"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        let list = row.as_array_mut().unwrap();
        if !list.iter().any(|cmd| cmd == "Abort") {
            list.insert(0, json!("Abort"));
        }
    }
    table
}

fn station_declaration() -> Value {
    let flags = crate::backend_contract::fixture("action-policy/get")["command_flags"].clone();
    assert!(flags.is_object(), "the station declares command_flags");
    flags
}

#[test]
fn control_flag_table_matches_the_recorded_before_table() {
    // The fixture is the code before control flags; it is no longer
    // regenerated (`recorded` applies the one intended change to it).
    let now = table(&Inputs::Undeclared);
    assert_eq!(now, recorded(), "a command decision changed without flags");
}

#[test]
fn the_stations_declared_flags_give_the_recorded_before_table() {
    assert_eq!(
        table(&Inputs::Station(station_declaration())),
        recorded(),
        "a command decision changed with the station's flags"
    );
}

#[test]
fn a_declaration_without_an_emergency_command_gives_the_recorded_before_table() {
    assert_eq!(table(&Inputs::WithoutEmergency), recorded());
}

#[test]
fn the_websocket_policy_frame_declares_the_same_flags() {
    let frame = crate::backend_contract::fixture("websocket/action-policy");
    assert_eq!(frame["data"]["command_flags"], station_declaration());
}

#[test]
fn the_launch_capture_window_is_the_layouts_else_the_mode_values_used_before() {
    let mut value = crate::backend_contract::fixture("replay-export/flight")["layout"].clone();
    let window = |value: &Value| {
        serde_json::from_value::<layout::LayoutConfig>(value.clone())
            .expect("layout decodes")
            .launch_capture_window_ms()
    };
    value
        .as_object_mut()
        .unwrap()
        .remove("launch_capture_window_ms");
    value["test_fire_mode"] = json!(true);
    assert_eq!(window(&value), 30_000);
    value["test_fire_mode"] = json!(false);
    assert_eq!(window(&value), 600_000);
    value["launch_capture_window_ms"] = json!(45_000);
    assert_eq!(window(&value), 45_000);
}

/// The station's declaration changed by `edit`.
fn edited(edit: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Value {
    let mut flags = station_declaration();
    edit(flags.as_object_mut().unwrap());
    flags
}

#[test]
fn hostile_or_partial_declarations_give_the_recorded_before_table() {
    let cases = [
        (
            "another emergency command beside Abort",
            edited(|f| {
                f.insert(
                    "Stop".into(),
                    json!({"emergency": true, "bypass_proxy": true}),
                );
            }),
        ),
        (
            "another emergency command, Abort dropped",
            edited(|f| {
                f.remove("Abort");
                f.insert(
                    "Stop".into(),
                    json!({"emergency": true, "bypass_proxy": true}),
                );
            }),
        ),
        (
            "Abort demoted",
            edited(|f| {
                f.insert("Abort".into(), json!({"emergency": true}));
            }),
        ),
        (
            "Launch given the emergency powers",
            edited(|f| {
                f.insert(
                    "Launch".into(),
                    json!({"emergency": true, "bypass_proxy": true, "blocked_by_board_abort": true}),
                );
            }),
        ),
        (
            "Launch blocks omitted",
            edited(|f| {
                f.remove("Launch");
                f.remove("GroundStationLaunch");
                f.insert("AdvanceFlightState".into(), json!({"phase_step": true}));
            }),
        ),
        (
            "phase-step exemption given to Launch",
            edited(|f| {
                f.insert(
                    "Launch".into(),
                    json!({"blocked_by_board_abort": true, "phase_step": true}),
                );
            }),
        ),
        (
            "permission aliases granted",
            edited(|f| {
                f.insert("Dump".into(), json!({"permission_alias": "Pilot"}));
                f.insert(
                    "GroundStationLaunch".into(),
                    json!({"blocked_by_board_abort": true, "permission_alias": "Launch"}),
                );
            }),
        ),
        (
            "Abort given the board-abort block",
            edited(|f| {
                f.insert(
                    "Abort".into(),
                    json!({"emergency": true, "bypass_proxy": true, "blocked_by_board_abort": true}),
                );
            }),
        ),
        (
            "board-abort block added to valves and close toggles",
            edited(|f| {
                for cmd in ["Dump", "NormallyOpen", "Pilot", "Nitrogen", "Nitrous"] {
                    f.insert(cmd.into(), json!({"blocked_by_board_abort": true}));
                }
                f.insert(
                    "NitrogenClose".into(),
                    json!({"blocked_by_board_abort": true, "permission_alias": "Nitrogen"}),
                );
                f.insert(
                    "NitrousClose".into(),
                    json!({"blocked_by_board_abort": true, "permission_alias": "Nitrous"}),
                );
            }),
        ),
        (
            "close toggles omitted",
            edited(|f| {
                f.remove("NitrogenClose");
                f.remove("NitrousClose");
            }),
        ),
        (
            "close-toggle aliases stripped",
            edited(|f| {
                f.insert("NitrogenClose".into(), json!({}));
                f.insert("NitrousClose".into(), json!({}));
            }),
        ),
        (
            "Abort stripped of its flags",
            edited(|f| {
                f.insert("Abort".into(), json!({}));
            }),
        ),
        (
            "phase-step exemption removed",
            edited(|f| {
                f.insert(
                    "AdvanceFlightState".into(),
                    json!({"blocked_by_board_abort": true}),
                );
                f.insert(
                    "RewindFlightState".into(),
                    json!({"blocked_by_board_abort": true}),
                );
            }),
        ),
        (
            "only Abort declared",
            json!({"Abort": {"emergency": true, "bypass_proxy": true}}),
        ),
        ("empty declaration", json!({})),
        ("malformed declaration", json!({"Abort": true})),
        ("not an object", json!(["Abort"])),
    ];
    let before = recorded();
    for (name, flags) in cases {
        assert_eq!(table(&Inputs::Declared(flags)), before, "{name}");
    }
}

#[test]
fn a_malformed_declaration_does_not_reject_the_policy() {
    let policy: ActionPolicyMsg = serde_json::from_value(json!({
        "key_enabled": true,
        "controls": [],
        "command_flags": {"Abort": true},
    }))
    .expect("the policy still decodes");
    assert!(policy.command_flags.is_none());
    assert!(policy.command_flags("Abort").emergency);
    assert!(action_policy_control_enabled_for(
        &policy, "Abort", false, false
    ));
}

#[test]
fn a_declaration_may_add_the_board_abort_block_only_to_an_unknown_command() {
    let mut policy = decode_policy(&policy_value(
        true,
        false,
        ["Launch", "Dump", "FutureCommand"]
            .iter()
            .map(|cmd| control(cmd, true, EpochFence::Ordinary)),
    ));
    policy.command_flags = serde_json::from_value(edited(|f| {
        f.insert("Dump".into(), json!({"blocked_by_board_abort": true}));
        f.insert(
            "FutureCommand".into(),
            json!({"blocked_by_board_abort": true}),
        );
    }))
    .ok();
    let (_, snapshot) = board_abort_states()
        .into_iter()
        .find(|(name, _)| *name == "abort_blocking")
        .unwrap();
    snapshot.constrain_launch_policy(&mut policy);
    let enabled: Vec<_> = policy
        .controls
        .iter()
        .filter(|c| c.enabled)
        .map(|c| c.cmd.as_str())
        .collect();
    assert_eq!(
        enabled,
        ["Dump"],
        "a known command keeps its built-in flags"
    );
}

#[test]
fn abort_is_never_disabled_by_a_hostile_policy() {
    let mut value = policy_value(
        false,
        false,
        VOCABULARY
            .iter()
            .map(|cmd| control(cmd, false, EpochFence::Ordinary)),
    );
    value["controls"][0]["disabled_reason"] = json!("Station says no");
    value["command_flags"] = edited(|f| {
        f.insert("Abort".into(), json!({"blocked_by_board_abort": true}));
    });
    for (name, snapshot) in board_abort_states() {
        let mut policy = decode_policy(&value);
        snapshot.constrain_launch_policy(&mut policy);
        let abort = action_control(&policy, "Abort").unwrap();
        assert!(abort.enabled, "{name}: the control stays enabled");
        assert_eq!(abort.disabled_reason.as_deref(), Some("Station says no"));
        for rrls in [false, true] {
            for fencing in [false, true] {
                assert!(
                    action_policy_control_enabled_for(&policy, "Abort", rrls, fencing),
                    "{name} rrls={rrls} fencing={fencing}"
                );
            }
        }
        assert!(
            policy
                .controls
                .iter()
                .filter(|c| c.cmd != "Abort")
                .all(|c| !c.enabled),
            "{name}: other controls stay as the station sent them"
        );
    }
}

#[test]
fn every_dashboard_policy_signal_write_keeps_abort_enabled() {
    // The RRLS poll and the post-send resync store `/api/action_policy`
    // unconstrained; they, and every other writer, go through
    // `set_action_policy`, which keeps the emergency control enabled.
    let mut value = policy_value(
        false,
        false,
        VOCABULARY
            .iter()
            .map(|cmd| control(cmd, false, EpochFence::Ordinary)),
    );
    value["controls"][0]["disabled_reason"] = json!("Station says no");
    let mut declared = value.clone();
    declared["command_flags"] = edited(|f| {
        f.insert("Abort".into(), json!({"blocked_by_board_abort": true}));
    });
    let mut dom = VirtualDom::new(|| rsx! {});
    dom.rebuild_in_place();
    dom.in_scope(ScopeId::ROOT, || {
        for (name, value) in [
            ("no declaration", &value),
            ("hostile declaration", &declared),
        ] {
            let mut signal = Signal::new(ActionPolicyMsg::default_locked());
            set_action_policy(&mut signal, decode_policy(value));
            let policy = signal.read();
            let abort = action_control(&policy, "Abort").unwrap();
            assert!(abort.enabled, "{name}: the stored control stays enabled");
            assert_eq!(abort.disabled_reason.as_deref(), Some("Station says no"));
            assert!(
                policy
                    .controls
                    .iter()
                    .filter(|c| c.cmd != "Abort")
                    .all(|c| !c.enabled),
                "{name}: other controls stay as the station sent them"
            );
        }
    });
    // The source guard is `policy_write_guard_tests`.
}
