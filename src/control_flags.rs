//! Per-command flags the station declares in its action policy
//! (`command_flags`, GroundStation26 `sequences/control_flags.rs`). The
//! generic command code (permissions, button enable, command owner, board
//! abort constraint) asks these flags and never names a command.
//!
//! For every command the app knows, its built-in table
//! (`telemetry_dashboard::control_flag_fallback`, the same flags the station
//! declares) is the whole truth and the declaration is advisory: mismatches
//! are logged, behaviour never changes, so the emergency stop is never locked
//! out and nothing is greyed or granted differently. A declaration may only
//! add the board-abort block to a command the app does not know.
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

/// `cmd`'s flags under `declared`. For a command the app knows
/// (`control_flag_known_commands`) the built-in flags are the whole truth and
/// the declaration is advisory: it never changes what the app does
/// ([`refused`] lists mismatches, logged once). For any other command a
/// declaration may only add `blocked_by_board_abort`; it can never grant
/// `emergency`, `bypass_proxy`, `phase_step` or a `permission_alias`.
pub(crate) fn resolve_in(declared: Option<&CommandFlags>, cmd: &str) -> ControlFlags {
    let built_in = crate::telemetry_dashboard::control_flag_fallback(cmd);
    if known(cmd) {
        return built_in;
    }
    let added_block = declared
        .and_then(|flags| flags.get(cmd))
        .is_some_and(|entry| entry.blocked_by_board_abort);
    ControlFlags {
        blocked_by_board_abort: built_in.blocked_by_board_abort || added_block,
        ..built_in
    }
}

fn known(cmd: &str) -> bool {
    crate::telemetry_dashboard::control_flag_known_commands().contains(&cmd)
}

/// Where a declaration differs from what [`resolve_in`] uses, one line per
/// command (logged once when the declaration is installed): any difference
/// on a known command, and powers or aliases asked for another command.
pub(crate) fn refused(flags: &CommandFlags) -> Vec<String> {
    let mut lines = Vec::new();
    for cmd in crate::telemetry_dashboard::control_flag_known_commands() {
        let declared = flags.get(*cmd).cloned().unwrap_or_default();
        let built_in = crate::telemetry_dashboard::control_flag_fallback(cmd);
        if declared != built_in {
            lines.push(format!(
                "{cmd}: declared {declared:?} differs from the built-in {built_in:?}; built-in used"
            ));
        }
    }
    for (cmd, asked) in flags.iter().filter(|(cmd, _)| !known(cmd)) {
        if asked.emergency
            || asked.bypass_proxy
            || asked.phase_step
            || asked.permission_alias.is_some()
        {
            lines.push(format!(
                "{cmd}: only blocked_by_board_abort is accepted for a command the app does not know"
            ));
        }
    }
    lines
}

/// Leniently decodes the policy's `command_flags`: a malformed declaration
/// reads as none (the built-in table), never rejecting the whole policy.
pub(crate) fn lenient<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<CommandFlags>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| serde_json::from_value(value).ok()))
}

/// The declaration of the action policy in force, for account permissions,
/// which have no policy at hand. Safe as a process-wide value: permissions
/// read only `bypass_proxy` and `permission_alias`, which a declaration can
/// never change ([`resolve_in`]), so a stale, missing or foreign declaration
/// changes no permission.
static DECLARED: RwLock<Option<CommandFlags>> = RwLock::new(None);

/// Installs the declaration of the action policy now in force.
pub(crate) fn declare(flags: Option<CommandFlags>) {
    if let Ok(mut slot) = DECLARED.write()
        && *slot != flags
    {
        for line in flags.as_ref().map(refused).unwrap_or_default() {
            crate::debug_log::append(&format!("[control flags] refused: {line}"));
        }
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

    fn declaration(entries: &[(&str, ControlFlags)]) -> CommandFlags {
        entries
            .iter()
            .map(|(cmd, flags)| (cmd.to_string(), flags.clone()))
            .collect()
    }

    #[test]
    fn known_commands_always_use_the_built_in_flags() {
        let hostile = declaration(&[
            (
                "Abort",
                ControlFlags {
                    blocked_by_board_abort: true,
                    ..ControlFlags::default()
                },
            ),
            (
                "Launch",
                ControlFlags {
                    emergency: true,
                    bypass_proxy: true,
                    phase_step: true,
                    ..ControlFlags::default()
                },
            ),
            (
                "Dump",
                ControlFlags {
                    blocked_by_board_abort: true,
                    permission_alias: Some("Pilot".into()),
                    ..ControlFlags::default()
                },
            ),
        ]);
        for cmd in crate::telemetry_dashboard::control_flag_known_commands() {
            assert_eq!(
                resolve_in(Some(&hostile), cmd),
                crate::telemetry_dashboard::control_flag_fallback(cmd),
                "{cmd}"
            );
        }
        let lines = refused(&hostile);
        assert!(lines.iter().any(|l| l.starts_with("Abort:")), "{lines:?}");
        assert!(
            lines.iter().any(|l| l.starts_with("NitrogenClose:")),
            "alias missing: {lines:?}"
        );
    }

    #[test]
    fn an_unknown_command_may_only_gain_the_board_abort_block() {
        let declared = declaration(&[(
            "FutureCommand",
            ControlFlags {
                emergency: true,
                bypass_proxy: true,
                phase_step: true,
                blocked_by_board_abort: true,
                permission_alias: Some("Abort".into()),
            },
        )]);
        assert_eq!(
            resolve_in(Some(&declared), "FutureCommand"),
            ControlFlags {
                blocked_by_board_abort: true,
                ..ControlFlags::default()
            }
        );
        assert!(
            refused(&declared)
                .iter()
                .any(|l| l.starts_with("FutureCommand:"))
        );
    }

    #[test]
    fn the_stations_declaration_has_no_mismatch() {
        let policy = crate::backend_contract::fixture("action-policy/get");
        let declared: CommandFlags =
            serde_json::from_value(policy["command_flags"].clone()).unwrap();
        assert_eq!(refused(&declared), Vec::<String>::new());
    }

    #[test]
    fn a_malformed_declaration_reads_as_none() {
        #[derive(serde::Deserialize)]
        struct Doc {
            #[serde(default, deserialize_with = "lenient")]
            command_flags: Option<CommandFlags>,
        }
        let doc: Doc = serde_json::from_str(r#"{"command_flags":{"Abort":true}}"#).unwrap();
        assert!(doc.command_flags.is_none());
        let doc: Doc = serde_json::from_str(r#"{"command_flags":null}"#).unwrap();
        assert!(doc.command_flags.is_none());
    }
}
