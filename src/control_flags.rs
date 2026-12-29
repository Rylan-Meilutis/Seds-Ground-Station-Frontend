//! Per-command flags the station declares in its action policy
//! (`command_flags`, GroundStation26 `sequences/control_flags.rs`). The
//! generic command code (permissions, button enable, command owner, board
//! abort constraint) asks these flags and never names a command.
//!
//! The app's built-in table (`telemetry_dashboard::control_flag_fallback`,
//! the same flags the station declares) bounds every declaration (see
//! [`resolve_in`]): a declaration may add restrictions and drop aliases but
//! never grant a power or remove a restriction, so the emergency stop always
//! exists and is never locked out. Without a usable declaration (no policy
//! yet, a station that does not send one, a malformed one, or one that does
//! not mark the emergency stop) the built-in table alone applies.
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

/// `cmd`'s flags under `declared`. The built-in table bounds a declaration:
///
/// - powers (`emergency`, `bypass_proxy`, `phase_step`) are the built-in
///   table's: a declaration can neither give them to another command nor take
///   them from the emergency stop, so ABORT is never locked out or demoted and
///   no other command gains its powers;
/// - `blocked_by_board_abort` is the built-in table's OR the declaration's: a
///   declaration may add the block, never remove it;
/// - `permission_alias` is the declared one only where the built-in table has
///   the same alias: a declaration may drop an alias, never grant a new one.
///
/// A declaration that does not mark the built-in emergency command
/// `emergency` is ignored (the built-in table alone).
pub(crate) fn resolve_in(declared: Option<&CommandFlags>, cmd: &str) -> ControlFlags {
    let built_in = crate::telemetry_dashboard::control_flag_fallback(cmd);
    let Some(flags) = declared.filter(|flags| usable(flags)) else {
        return built_in;
    };
    let entry = flags.get(cmd).cloned().unwrap_or_default();
    ControlFlags {
        emergency: built_in.emergency,
        bypass_proxy: built_in.bypass_proxy,
        phase_step: built_in.phase_step,
        blocked_by_board_abort: built_in.blocked_by_board_abort || entry.blocked_by_board_abort,
        permission_alias: entry
            .permission_alias
            .filter(|alias| built_in.permission_alias.as_ref() == Some(alias)),
    }
}

/// Whether a declaration marks every built-in emergency command `emergency`.
fn usable(flags: &CommandFlags) -> bool {
    crate::telemetry_dashboard::control_flag_emergency_commands()
        .iter()
        .all(|cmd| flags.get(*cmd).is_some_and(|f| f.emergency))
}

/// What a declaration asks for that [`resolve_in`] does not grant, one line
/// per command (logged once when the declaration is installed).
pub(crate) fn refused(flags: &CommandFlags) -> Vec<String> {
    if !usable(flags) {
        return vec!["declaration does not mark the emergency stop; built-in table used".into()];
    }
    flags
        .iter()
        .filter_map(|(cmd, asked)| {
            let built_in = crate::telemetry_dashboard::control_flag_fallback(cmd);
            let mut refused = Vec::new();
            for (name, asked, allowed) in [
                ("emergency", asked.emergency, built_in.emergency),
                ("bypass_proxy", asked.bypass_proxy, built_in.bypass_proxy),
                ("phase_step", asked.phase_step, built_in.phase_step),
            ] {
                if asked && !allowed {
                    refused.push(name.to_string());
                }
            }
            if let Some(alias) = &asked.permission_alias
                && built_in.permission_alias.as_ref() != Some(alias)
            {
                refused.push(format!("permission_alias={alias}"));
            }
            (!refused.is_empty()).then(|| format!("{cmd}: {}", refused.join(", ")))
        })
        .collect()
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
/// which have no policy at hand. Safe as a process-wide value: every power
/// it can affect is bounded by the built-in table ([`resolve_in`]), so a
/// stale, missing or foreign declaration can only drop a permission alias,
/// never grant more than the built-in table or lock out ABORT.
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

    fn flags(emergency: bool, bypass_proxy: bool) -> ControlFlags {
        ControlFlags {
            emergency,
            bypass_proxy,
            ..ControlFlags::default()
        }
    }

    #[test]
    fn a_declaration_without_the_emergency_stop_is_ignored() {
        let mut declared = CommandFlags::new();
        declared.insert("Stop".into(), flags(true, true));
        let abort = resolve_in(Some(&declared), "Abort");
        assert!(
            abort.emergency && abort.bypass_proxy,
            "never lock out ABORT"
        );
        assert_eq!(resolve_in(Some(&declared), "Stop"), ControlFlags::default());
        assert!(resolve_in(Some(&declared), "Launch").blocked_by_board_abort);
        assert_eq!(refused(&declared).len(), 1);
    }

    #[test]
    fn powers_are_never_granted_beyond_the_built_in_table() {
        let mut declared = CommandFlags::new();
        declared.insert("Abort".into(), flags(true, false));
        declared.insert("Launch".into(), flags(true, true));
        declared.insert(
            "Dump".into(),
            ControlFlags {
                permission_alias: Some("Pilot".into()),
                phase_step: true,
                ..ControlFlags::default()
            },
        );
        let abort = resolve_in(Some(&declared), "Abort");
        assert!(
            abort.emergency && abort.bypass_proxy,
            "the floor keeps bypass_proxy"
        );
        let launch = resolve_in(Some(&declared), "Launch");
        assert!(!launch.emergency && !launch.bypass_proxy);
        assert!(launch.blocked_by_board_abort, "a block cannot be removed");
        assert_eq!(resolve_in(Some(&declared), "Dump"), ControlFlags::default());
        assert_eq!(
            resolve_in(Some(&declared), "NitrogenClose").permission_alias,
            None
        );
        let lines = refused(&declared);
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("Launch: emergency, bypass_proxy")),
            "{lines:?}"
        );
        assert!(
            lines.iter().any(|l| l.contains("permission_alias=Pilot")),
            "{lines:?}"
        );
    }

    #[test]
    fn a_declaration_may_add_a_board_abort_block() {
        let mut declared = CommandFlags::new();
        declared.insert("Abort".into(), flags(true, true));
        declared.insert(
            "Postinit".into(),
            ControlFlags {
                blocked_by_board_abort: true,
                ..ControlFlags::default()
            },
        );
        assert!(resolve_in(Some(&declared), "Postinit").blocked_by_board_abort);
        assert!(refused(&declared).is_empty());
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
