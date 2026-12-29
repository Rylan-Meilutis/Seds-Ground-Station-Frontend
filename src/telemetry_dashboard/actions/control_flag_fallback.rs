//! The app's built-in command flags (`crate::control_flags`). Application
//! layer: the one place the app names these commands for its generic command
//! code. They apply alone without a usable declaration (before the first
//! action policy, a station that sends no `command_flags`) and bound every
//! declaration otherwise (powers capped, the board-abort block floored). They
//! equal the station's declaration (test below), so either gives the same
//! buttons, permissions and reasons.
use crate::control_flags::ControlFlags;

/// The emergency stop(s): a usable declaration must mark them `emergency`.
pub(crate) const EMERGENCY_COMMANDS: &[&str] = &["Abort"];

pub(crate) fn fallback(cmd: &str) -> ControlFlags {
    match cmd {
        "Abort" => ControlFlags {
            emergency: true,
            bypass_proxy: true,
            ..ControlFlags::default()
        },
        "Launch" | "GroundStationLaunch" => ControlFlags {
            blocked_by_board_abort: true,
            ..ControlFlags::default()
        },
        "AdvanceFlightState" | "RewindFlightState" => ControlFlags {
            blocked_by_board_abort: true,
            phase_step: true,
            ..ControlFlags::default()
        },
        "NitrogenClose" => ControlFlags {
            permission_alias: Some("Nitrogen".into()),
            ..ControlFlags::default()
        },
        "NitrousClose" => ControlFlags {
            permission_alias: Some("Nitrous".into()),
            ..ControlFlags::default()
        },
        _ => ControlFlags::default(),
    }
}

#[cfg(test)]
mod tests {
    use crate::control_flags::{CommandFlags, ControlFlags};

    #[test]
    fn the_built_in_table_equals_the_stations_declaration() {
        let policy = crate::backend_contract::fixture("action-policy/get");
        let declared: CommandFlags =
            serde_json::from_value(policy["command_flags"].clone()).expect("command_flags");
        for (cmd, flags) in &declared {
            assert_eq!(&super::fallback(cmd), flags, "{cmd}");
        }
        for cmd in crate::telemetry_dashboard::control_flag_table_tests::VOCABULARY {
            assert_eq!(
                super::fallback(cmd),
                declared.get(*cmd).cloned().unwrap_or_default(),
                "{cmd}"
            );
        }
        assert_ne!(super::fallback("Abort"), ControlFlags::default());
        for cmd in super::EMERGENCY_COMMANDS {
            assert!(super::fallback(cmd).emergency, "{cmd}");
        }
    }
}
