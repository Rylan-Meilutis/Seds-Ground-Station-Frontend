//! Per-command flags the station declares in its action policy
//! (`command_flags`, GroundStation26 `sequences/control_flags.rs`). The
//! generic command code (permissions, button enable, command owner, board
//! abort constraint) asks these flags and never names a command.
//!
//! Which commands carry which flags is the station's decision. Without a
//! declaration (no policy yet, a station that does not send one, or one that
//! names no emergency command) the app uses its built-in table
//! (`telemetry_dashboard::control_flag_fallback`), the same flags the station
//! declares, so an emergency stop always exists and is never locked out.
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::RwLock;

/// One command's flags (all off when the station lists none for it).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct ControlFlags {
    /// The emergency stop: sendable when the policy does not list its
    /// control, and it keeps the legacy emergency authority while the
    /// station does not fence commands by policy epoch.
    pub emergency: bool,
    /// An RRLS sends it without the primary command link.
    pub bypass_proxy: bool,
    /// Disabled while the board-abort snapshot blocks Launch.
    pub blocked_by_board_abort: bool,
    /// A phase step: the board-abort block does not apply while the policy
    /// sets `local_phase_controls`.
    pub phase_step: bool,
    /// The `allowed_commands` entry that grants it, when not its own name.
    pub permission_alias: Option<String>,
}

/// The station's declaration, by command.
pub(crate) type CommandFlags = BTreeMap<String, ControlFlags>;

/// `cmd`'s flags under `declared`: the station's entry (none: all off) when
/// the declaration names an emergency command, else the built-in table.
pub(crate) fn resolve_in(declared: Option<&CommandFlags>, cmd: &str) -> ControlFlags {
    match declared.filter(|flags| flags.values().any(|f| f.emergency)) {
        Some(flags) => flags.get(cmd).cloned().unwrap_or_default(),
        None => crate::telemetry_dashboard::control_flag_fallback(cmd),
    }
}

/// The declaration of the action policy in force, for code that has no
/// policy at hand (account permissions).
static DECLARED: RwLock<Option<CommandFlags>> = RwLock::new(None);

/// Installs the declaration of the action policy now in force.
pub(crate) fn declare(flags: Option<CommandFlags>) {
    if let Ok(mut slot) = DECLARED.write()
        && *slot != flags
    {
        *slot = flags;
    }
}

/// `cmd`'s flags under the action policy now in force.
pub(crate) fn resolve(cmd: &str) -> ControlFlags {
    match DECLARED.read() {
        Ok(slot) => resolve_in(slot.as_ref(), cmd),
        Err(_) => resolve_in(None, cmd),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declaration_without_an_emergency_command_falls_back_to_the_built_in_table() {
        let mut declared = CommandFlags::new();
        declared.insert("Launch".into(), ControlFlags::default());
        let abort = resolve_in(Some(&declared), "Abort");
        assert!(
            abort.emergency && abort.bypass_proxy,
            "never lock out ABORT"
        );
        assert!(resolve_in(Some(&declared), "Launch").blocked_by_board_abort);
    }

    #[test]
    fn a_declaration_with_an_emergency_command_is_the_whole_truth() {
        let mut declared = CommandFlags::new();
        declared.insert(
            "Stop".into(),
            ControlFlags {
                emergency: true,
                ..ControlFlags::default()
            },
        );
        assert!(resolve_in(Some(&declared), "Stop").emergency);
        assert_eq!(
            resolve_in(Some(&declared), "Abort"),
            ControlFlags::default()
        );
        assert_eq!(
            resolve_in(Some(&declared), "Launch"),
            ControlFlags::default()
        );
    }
}
