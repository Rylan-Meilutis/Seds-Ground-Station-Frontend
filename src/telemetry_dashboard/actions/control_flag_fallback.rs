//! The command flags the app uses when the station declares none
//! (`crate::control_flags`): before the first action policy arrives, and
//! from a station that does not send `command_flags`. Application layer: the
//! one place the app names these commands for its generic command code. It
//! equals the station's declaration (test below), so either gives the same
//! buttons, permissions and reasons.
use crate::control_flags::ControlFlags;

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
    }
}
