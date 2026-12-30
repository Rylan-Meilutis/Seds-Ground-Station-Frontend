//! Watch actions. The phone never sends a command for the watch: it only
//! decides which actions the watch may show and reports their enable state
//! from the live action policy. The Actions page always lists every action
//! of the station's Actions tab that may go on a watch: those the GS lists
//! for this account in `GET /api/watch/actions` can be pressed, the others
//! (not signed in, no permission) are shown disabled with the reason
//! (`with_layout`). The dashboard highlights and items-page buttons carry
//! only actions the account may send. The watch sends a press itself, to
//! the GS's ordinary `POST /api/command`, with its scoped watch token, so
//! the station still decides every press.
use super::protocol::{ActionState, Page};
use super::settings::WatchSettings;
use crate::telemetry_dashboard::ActionPolicyMsg;
use crate::telemetry_dashboard::action_sections::{ActionSection, OperatingMode};
use crate::telemetry_dashboard::layout::ActionConfirm;
use serde::Deserialize;
use std::collections::BTreeMap;

pub const CATALOG_ENDPOINT: &str = "/api/watch/actions";
/// Most commands one watch token carries (GS `auth::MAX_WATCH_COMMANDS`).
pub const MAX_TOKEN_COMMANDS: usize = 64;

/// Launch- and pyro-class commands. The GS already leaves them out of the
/// watch catalog; the phone refuses them as well unless the GS explicitly
/// marks the entry `watch_safe`.
pub const LAUNCH_AND_PYRO: &[&str] = &[
    "Launch",
    "GroundStationLaunch",
    "ResetLaunchLatch",
    "TogglePhysicalLaunchMode",
    "ToggleLaunchInterlock",
    "Igniter",
    "IgniterSequence",
    "DeployParachute",
    "ExpandParachute",
];

/// Commands the GS keeps off the watch for other reasons (their own
/// confirmation flow in the full app). With the Testing section (HITL bench
/// controls) and [`LAUNCH_AND_PYRO`] this mirrors GS `watch::excluded_reason`,
/// so a signed-out phone, which has no catalog, lists the same set.
pub const FULL_APP_ONLY: &[&str] = &["RecoverStation", "IgtEnter", "IgtThrust", "RadioRejectTest"];

/// Reason on an action the phone cannot send for lack of a named account.
pub const REASON_SIGN_IN: &str = "Sign in on the phone";
/// Reason on an action the station does not let this account send.
pub const REASON_NO_PERMISSION: &str = "Not permitted for your account";
/// Reason while the station's list for this account has not arrived yet.
pub const REASON_LOADING: &str = "Checking your permissions";
/// Reason on every action while the phone has no station connection.
pub const REASON_NO_STATION: &str = "Station not connected";

/// One entry of `GET /api/watch/actions`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct CatalogAction {
    pub cmd: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub section: Option<String>,
    /// The station's label for `section` (the watch's Actions header).
    #[serde(default)]
    pub section_label: Option<String>,
    /// The button's colour role (GS `sequences::control_role`); absent
    /// from an older station: the section's role.
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub abort: bool,
    #[serde(default)]
    pub watch_safe: bool,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub reason: Option<String>,
    /// The layout's confirmation text for this command, if it has one.
    #[serde(default)]
    pub confirm: Option<ActionConfirm>,
    /// Phone-side: shown but not sendable from this account, with the
    /// reason (`with_layout`). Never read from the GS reply.
    #[serde(skip)]
    pub unavailable: Option<String>,
}

/// One button of the station's served Actions tab (`layout.actions_tab`).
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutAction {
    pub cmd: String,
    pub label: String,
    pub section: Option<ActionSection>,
    pub section_label: Option<String>,
    pub role: Option<String>,
    pub confirm: Option<ActionConfirm>,
}

impl LayoutAction {
    pub fn from_spec(spec: &crate::telemetry_dashboard::layout::ActionSpec) -> Self {
        Self {
            cmd: spec.cmd.clone(),
            label: spec.label.clone(),
            section: spec.section,
            section_label: spec.section_label.clone(),
            role: spec.role.clone(),
            confirm: spec.confirm.clone(),
        }
    }
}

/// Never on the watch, whatever the account may do (GS `excluded_reason`).
pub fn never_on_watch(cmd: &str, section: Option<ActionSection>) -> bool {
    LAUNCH_AND_PYRO.contains(&cmd)
        || FULL_APP_ONLY.contains(&cmd)
        || section == Some(ActionSection::Testing)
}

/// What the phone knows about the account's watch actions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Access<'a> {
    /// No named account: the station lists no actions.
    SignedOut,
    /// Signed in; the station's list has not arrived yet. `may_abort`: the
    /// phone's own session status says this account may send Abort (false
    /// while that status is not known either).
    Loading { may_abort: bool },
    /// The station's list for this account.
    Listed(&'a ActionCatalog),
}

/// The Actions page's full list: every watch-eligible button of the
/// station's Actions tab (`layout`, in its order), the ones `access` lists
/// sendable and the rest shown disabled with the reason (Abort excepted: it
/// is there when sendable, and while the list is loading with that reason
/// for a pressable button, never disabled), then anything the
/// station lists that its layout does not. Excluded and Launch/pyro-class
/// commands never appear. The GS's `excluded` list and dashboard defaults
/// carry over.
pub fn with_layout(access: Access<'_>, layout: &[LayoutAction]) -> ActionCatalog {
    let listed = match access {
        Access::Listed(catalog) => catalog.clone(),
        _ => ActionCatalog::default(),
    };
    let reason = match access {
        Access::SignedOut => REASON_SIGN_IN,
        Access::Loading { .. } => REASON_LOADING,
        Access::Listed(_) => REASON_NO_PERMISSION,
    };
    let mut actions: Vec<CatalogAction> = Vec::new();
    for entry in layout {
        if actions.iter().any(|a| a.cmd == entry.cmd)
            || !super::settings::command_name_valid(&entry.cmd)
        {
            continue;
        }
        if let Some(sendable) = listed.actions.iter().find(|a| a.cmd == entry.cmd) {
            actions.push(sendable.clone());
            continue;
        }
        // Abort is never shown disabled. Signed out or not permitted, the
        // watch does not get it at all. While a signed-in account's list is
        // still loading it is sent with that reason only if the phone's own
        // session says the account may send Abort: the watch keeps it red
        // and pressable, and its press says "ABORT not sent: Checking your
        // permissions". Not known or not allowed: hidden.
        if entry.cmd == "Abort" && !matches!(access, Access::Loading { may_abort: true })
            || never_on_watch(&entry.cmd, entry.section)
            || listed.excluded.iter().any(|e| e.cmd == entry.cmd)
        {
            continue;
        }
        actions.push(CatalogAction {
            cmd: entry.cmd.clone(),
            label: display_label(&entry.cmd, &entry.label),
            section: entry
                .section
                .and_then(|s| serde_json::to_value(s).ok())
                .and_then(|v| v.as_str().map(str::to_owned)),
            section_label: entry.section_label.clone(),
            role: entry.role.clone(),
            abort: entry.cmd == "Abort",
            confirm: entry.confirm.clone(),
            unavailable: Some(reason.to_owned()),
            ..CatalogAction::default()
        });
    }
    for sendable in &listed.actions {
        if !actions.iter().any(|a| a.cmd == sendable.cmd) {
            actions.push(sendable.clone());
        }
    }
    ActionCatalog {
        actions,
        excluded: listed.excluded,
        dashboard: listed.dashboard,
    }
}

impl CatalogAction {
    /// The section's label: the station's, else this client's fallback.
    pub fn section_title(&self) -> String {
        self.section_label
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| self.action_section().label().to_owned())
    }

    /// The Actions-tab section (unknown or missing: Other).
    pub fn action_section(&self) -> ActionSection {
        self.section
            .as_deref()
            .and_then(|s| serde_json::from_value(serde_json::Value::String(s.to_owned())).ok())
            .unwrap_or(ActionSection::Other)
    }
}

/// The station's default watch dashboard highlights.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct DashboardDefault {
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub actions: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ExcludedAction {
    pub cmd: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ActionCatalog {
    #[serde(default)]
    pub actions: Vec<CatalogAction>,
    #[serde(default)]
    pub excluded: Vec<ExcludedAction>,
    /// Absent (older station): no default highlights.
    #[serde(default)]
    pub dashboard: DashboardDefault,
}

/// No watch actions (tests and the offline preview).
#[cfg(test)]
pub static NO_ACTIONS: ActionCatalog = ActionCatalog {
    actions: Vec::new(),
    excluded: Vec::new(),
    dashboard: DashboardDefault {
        items: Vec::new(),
        actions: Vec::new(),
    },
};

impl ActionCatalog {
    /// Entries the watch may carry: the GS list minus Launch/pyro without an
    /// explicit watch-safe mark. A missing label (or one that is just the
    /// command name) becomes the readable form of the command name
    /// ([`display_label`]), never the raw identifier.
    pub fn sanitized(mut self) -> Self {
        self.actions
            .retain(|a| super::settings::command_name_valid(&a.cmd) && allowed_class(a));
        for a in &mut self.actions {
            a.label = display_label(&a.cmd, &a.label);
        }
        self
    }

    /// Grouped like the phone's Actions tab for `mode`: sections in
    /// `action_sections::arrange` order (Safety first), the station's order
    /// within a section. An entry without the station's section label gets
    /// the one the mode profile serves (`section_labels`).
    pub fn arranged(mut self, mode: &OperatingMode) -> Self {
        for a in &mut self.actions {
            if a.section_label
                .as_deref()
                .is_none_or(|l| l.trim().is_empty())
            {
                a.section_label = Some(mode.profile.section_label(a.action_section()));
            }
        }
        let present: std::collections::BTreeSet<ActionSection> = self
            .actions
            .iter()
            .map(CatalogAction::action_section)
            .collect();
        let order = crate::telemetry_dashboard::action_sections::arrange(mode, &present);
        let rank = |a: &CatalogAction| {
            let section = a.action_section();
            order
                .iter()
                .position(|(s, _)| *s == section)
                .unwrap_or(order.len())
        };
        self.actions.sort_by_key(rank);
        self
    }

    #[cfg(test)]
    pub fn find(&self, cmd: &str) -> Option<&CatalogAction> {
        self.actions.iter().find(|a| a.cmd == cmd)
    }
}

pub fn allowed_class(action: &CatalogAction) -> bool {
    action.watch_safe || !LAUNCH_AND_PYRO.contains(&action.cmd.as_str())
}

/// The page's configured actions that `catalog` offers, in the page's
/// order, at most `max`. An action the account may not run, that this
/// station mode does not have, or that is Launch/pyro class is dropped
/// (only the Actions page shows unavailable actions).
pub fn permitted<'a>(
    page_actions: &[String],
    catalog: &'a [CatalogAction],
    max: usize,
) -> Vec<&'a CatalogAction> {
    let mut out: Vec<&CatalogAction> = Vec::new();
    for cmd in page_actions {
        if out.len() == max {
            break;
        }
        if let Some(entry) = catalog.iter().find(|a| &a.cmd == cmd)
            && allowed_class(entry)
            && entry.unavailable.is_none()
            && !out.iter().any(|a| a.cmd == entry.cmd)
        {
            out.push(entry);
        }
    }
    out
}

/// Commands the watch token must carry: every sendable action the enabled
/// pages show, deduplicated in page order (an action shown disabled because
/// the account may not send it is never asked for).
pub fn token_commands(settings: &WatchSettings, catalog: &ActionCatalog) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for page in super::protocol::resolved_pages(settings, catalog) {
        for action in page.actions {
            if action.unavailable.is_none()
                && !out.contains(&action.cmd)
                && out.len() < MAX_TOKEN_COMMANDS
            {
                out.push(action.cmd);
            }
        }
    }
    out
}

/// The GS action policy's state for one command, as the watch shows it.
/// Abort is always pressable: the GS admits a manual Abort under every
/// policy.
pub fn state_from_policy(cmd: &str, policy: &ActionPolicyMsg) -> ActionState {
    if cmd == "Abort" {
        return ActionState {
            enabled: true,
            ..ActionState::default()
        };
    }
    let control = policy.controls.iter().find(|c| c.cmd == cmd);
    let enabled = policy.software_buttons_enabled && control.is_some_and(|c| c.enabled);
    // A press the station wants confirmed with its own dialog (`confirm`):
    // the watch cannot send that confirmation, so the press waits for the app.
    if let Some(confirm) = control.and_then(|c| c.confirm.as_ref()).filter(|_| enabled) {
        return ActionState {
            enabled: false,
            reason: Some(needs_app_confirmation(&confirm.title)),
            ..ActionState::default()
        };
    }
    let reason = (!enabled).then(|| {
        control
            .and_then(|c| c.disabled_reason.clone())
            .unwrap_or_else(|| {
                if control.is_none() {
                    "Not available in this station mode.".to_string()
                } else {
                    "Software controls are disabled by GroundStation.".to_string()
                }
            })
    });
    ActionState {
        enabled,
        reason,
        ..ActionState::default()
    }
}

/// Reason on an action the station asks to confirm in its own dialog (the
/// action policy's `confirm`), which only the app shows.
pub fn needs_app_confirmation(title: &str) -> String {
    let title = title.trim();
    if title.is_empty() {
        "Confirm in the app".into()
    } else {
        format!("{title} Confirm in the app")
    }
}

/// Enable state of every action on `pages`. An action the account may not
/// send is disabled with its reason (never Abort: `with_layout` leaves an
/// Abort the account may not send out, and one still loading stays enabled
/// with the reason).
/// Without a policy, `station_connected` picks the reason.
#[cfg(test)]
pub fn states(
    pages: &[Page],
    policy: Option<&ActionPolicyMsg>,
    station_connected: bool,
) -> BTreeMap<String, ActionState> {
    states_with(pages, policy, station_connected, &|_| None)
}

/// [`states`] with each button's lit state and badge from the one rule the
/// Actions tab uses (`actions::tile_style::tile_state`), given the GSE
/// sequence indicators (`sequence`, by command) the phone shows.
pub(in crate::telemetry_dashboard) fn states_with(
    pages: &[Page],
    policy: Option<&ActionPolicyMsg>,
    station_connected: bool,
    sequence: &dyn Fn(&str) -> Option<crate::telemetry_dashboard::sequence_indicator::Progress>,
) -> BTreeMap<String, ActionState> {
    pages
        .iter()
        .flat_map(|p| p.actions.iter())
        .map(|a| {
            let disabled = |reason: String| ActionState {
                enabled: false,
                reason: Some(reason),
                ..ActionState::default()
            };
            let mut state = match policy {
                // Abort is never disabled: the watch shows its `unavailable`
                // reason on a pressable button (`notSent`).
                _ if a.abort && a.unavailable.is_some() => ActionState {
                    enabled: true,
                    reason: a.unavailable.clone(),
                    ..ActionState::default()
                },
                _ if a.unavailable.is_some() => disabled(a.unavailable.clone().unwrap_or_default()),
                Some(policy) => state_from_policy(&a.cmd, policy),
                None if a.abort => ActionState {
                    enabled: true,
                    ..ActionState::default()
                },
                None if !station_connected => disabled(REASON_NO_STATION.into()),
                None => disabled("Waiting for the station's action policy.".into()),
            };
            let control = policy.and_then(|p| p.controls.iter().find(|c| c.cmd == a.cmd));
            let tile = crate::telemetry_dashboard::tile_style::tile_state(
                &a.cmd,
                state.enabled,
                control,
                sequence(&a.cmd),
                false,
            );
            state.active = tile.actuated == Some(true);
            state.output = crate::telemetry_dashboard::tile_style::OutputState::of(
                tile.actuated,
                tile.unconfirmed,
            )
            .key();
            state.badge = tile.badge.map(str::to_owned);
            (a.cmd.clone(), state)
        })
        .collect()
}

/// The name an action shows: the station's label, else (no label, or one
/// that is just the command name) the command name made readable
/// ([`humanize_command`]). The watches apply the same rule
/// (`watch/test-vectors.json` `action_label`), so a station that leaves a
/// label out never puts a raw identifier on a button.
pub fn display_label(cmd: &str, label: &str) -> String {
    let label = label.trim();
    if !label.is_empty() && label != cmd {
        return label.to_string();
    }
    let readable = humanize_command(cmd);
    if readable.is_empty() {
        cmd.to_string()
    } else {
        readable
    }
}

/// `ContinueFillSequence` -> `Continue fill`, `ReinitIMU` -> `Reinit IMU`:
/// words split at case changes (an acronym stays one word), `_` and `-`;
/// the first word capitalised, later ones lower case unless all capitals; a
/// trailing "Sequence" dropped when two or more words remain. A name that
/// already has spaces is returned trimmed.
pub fn humanize_command(cmd: &str) -> String {
    let cmd = cmd.trim();
    if cmd.contains(char::is_whitespace) {
        return cmd.to_string();
    }
    let chars: Vec<char> = cmd.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '_' || ch == '-' {
            if !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            continue;
        }
        let prev = cur.chars().last().filter(|_| ch.is_uppercase());
        let next_lower = chars.get(i + 1).is_some_and(|c| c.is_lowercase());
        if prev.is_some_and(|p| {
            p.is_lowercase() || p.is_ascii_digit() || (p.is_uppercase() && next_lower)
        }) {
            words.push(std::mem::take(&mut cur));
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    if words.len() >= 3
        && words
            .last()
            .is_some_and(|w| w.eq_ignore_ascii_case("sequence"))
    {
        words.pop();
    }
    words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let acronym = w.chars().any(char::is_alphabetic) && !w.chars().any(char::is_lowercase);
            if i == 0 {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            } else if acronym {
                w.clone()
            } else {
                w.to_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Same `action_label` vectors as the Swift and Kotlin watch cores.
    #[test]
    fn display_labels_match_the_watch_vectors() {
        let raw = include_str!("../../../watch/test-vectors.json");
        let vectors: serde_json::Value = serde_json::from_str(raw).unwrap();
        let cases = vectors["action_label"].as_array().unwrap();
        assert!(cases.len() >= 10);
        for c in cases {
            let (cmd, label, text) = (
                c["cmd"].as_str().unwrap(),
                c["label"].as_str().unwrap(),
                c["text"].as_str().unwrap(),
            );
            assert_eq!(display_label(cmd, label), text, "{cmd} / {label:?}");
        }
        // The station's catalog without a label: never the raw identifier.
        let catalog = ActionCatalog {
            actions: vec![CatalogAction {
                cmd: "ContinueFillSequence".into(),
                section: Some("sequences".into()),
                ..CatalogAction::default()
            }],
            ..ActionCatalog::default()
        }
        .sanitized();
        assert_eq!(catalog.actions[0].label, "Continue fill");
    }
    use crate::telemetry_dashboard::ActionControl;
    use crate::telemetry_dashboard::watch_companion::protocol::resolved_pages;

    fn entry(cmd: &str) -> CatalogAction {
        CatalogAction {
            cmd: cmd.into(),
            label: format!("{cmd} label"),
            enabled: true,
            ..CatalogAction::default()
        }
    }

    fn control(cmd: &str, enabled: bool, reason: Option<&str>) -> ActionControl {
        serde_json::from_value(serde_json::json!({
            "cmd": cmd, "enabled": enabled, "blink": "none", "actuated": null,
            "disabled_reason": reason,
        }))
        .unwrap()
    }

    #[test]
    fn only_permitted_actions_reach_the_watch() {
        let catalog = vec![entry("Abort"), entry("Dump"), entry("ToggleFlightBuzzer")];
        let actions: Vec<String> = ["Nitrogen", "Dump", "Abort", "ToggleFlightBuzzer"]
            .map(String::from)
            .to_vec();
        // Nitrogen is not offered to this account; at most two survive.
        let ok: Vec<_> = permitted(&actions, &catalog, 2)
            .iter()
            .map(|a| a.cmd.as_str())
            .collect();
        assert_eq!(ok, vec!["Dump", "Abort"]);
        // No catalog (station without the endpoint, not fetched yet): none.
        assert!(permitted(&actions, &[], 2).is_empty());
    }

    #[test]
    fn launch_and_pyro_need_an_explicit_watch_safe_mark() {
        let mut launch = entry("Launch");
        let mut igniter = entry("Igniter");
        let catalog = ActionCatalog {
            actions: vec![launch.clone(), igniter.clone(), entry("Abort")],
            ..ActionCatalog::default()
        }
        .sanitized();
        assert_eq!(catalog.actions.len(), 1);
        let page = vec!["Launch".to_string(), "Igniter".to_string()];
        assert!(permitted(&page, &[launch.clone(), igniter.clone()], 2).is_empty());
        launch.watch_safe = true;
        igniter.watch_safe = true;
        assert_eq!(permitted(&page, &[launch, igniter], 2).len(), 2);
    }

    fn catalog_of(actions: Vec<CatalogAction>) -> ActionCatalog {
        ActionCatalog {
            actions,
            ..ActionCatalog::default()
        }
    }

    #[test]
    fn pages_carry_permitted_actions_and_the_token_their_union() {
        let mut s = WatchSettings::default();
        s.toggle_page("actions");
        s.toggle_page_action("flight", "Abort");
        s.toggle_page_action("flight", "Dump");
        s.toggle_page_action("propulsion", "Dump");
        s.toggle_page_action("propulsion", "Nitrogen");
        s.toggle_page_action("health", "ToggleFlightBuzzer");
        s.toggle_page("health");
        let catalog = catalog_of(vec![
            entry("Abort"),
            entry("Dump"),
            entry("ToggleFlightBuzzer"),
        ]);
        let pages = resolved_pages(&s, &catalog);
        let flight = pages.iter().find(|p| p.id == "flight").unwrap();
        assert_eq!(flight.actions.len(), 2);
        assert!(flight.actions[0].abort && !flight.actions[1].abort);
        assert_eq!(flight.actions[1].label, "Dump label");
        let propulsion = pages.iter().find(|p| p.id == "propulsion").unwrap();
        assert_eq!(
            propulsion
                .actions
                .iter()
                .map(|a| a.cmd.as_str())
                .collect::<Vec<_>>(),
            vec!["Dump"]
        );
        // Disabled pages add nothing; duplicates collapse.
        assert_eq!(token_commands(&s, &catalog), vec!["Abort", "Dump"]);
        // Default settings: the Actions page carries every offered action.
        assert_eq!(
            token_commands(&WatchSettings::default(), &catalog),
            vec!["Abort", "Dump", "ToggleFlightBuzzer"]
        );
        let defaults = resolved_pages(&WatchSettings::default(), &catalog);
        let actions_page = defaults.iter().find(|p| p.id == "actions").unwrap();
        assert_eq!(actions_page.actions.len(), 3);
        assert!(
            defaults
                .iter()
                .filter(|p| p.kind == "items")
                .all(|p| p.actions.is_empty())
        );
    }

    #[test]
    fn arranged_groups_by_the_actions_tab_sections() {
        let with = |cmd: &str, section: &str| CatalogAction {
            section: Some(section.into()),
            ..entry(cmd)
        };
        let catalog = catalog_of(vec![
            with("Dump", "fill_system"),
            with("ReinitSensors", "flight_computer"),
            with("Nitrogen", "fill_system"),
            with("Abort", "safety"),
            with("Mystery", "not_a_section"),
            with("StartSequence", "sequences"),
        ]);
        let cmds = |c: &ActionCatalog| c.actions.iter().map(|a| a.cmd.clone()).collect::<Vec<_>>();
        // Normal: Safety, Launch, FC, Fill system, then Other.
        assert_eq!(
            cmds(&catalog.clone().arranged(&OperatingMode::new(
                "normal",
                crate::telemetry_dashboard::mode_profile::test_support::served("normal")
            ))),
            vec![
                "Abort",
                "StartSequence",
                "ReinitSensors",
                "Dump",
                "Nitrogen",
                "Mystery"
            ]
        );
        // Test fire: the fill system before the flight computer.
        assert_eq!(
            cmds(&catalog.arranged(&OperatingMode::new(
                "test_fire",
                crate::telemetry_dashboard::mode_profile::test_support::served("test_fire")
            ))),
            vec![
                "Abort",
                "StartSequence",
                "Dump",
                "Nitrogen",
                "ReinitSensors",
                "Mystery"
            ]
        );
    }

    #[test]
    fn dashboard_uses_the_station_defaults_until_the_user_arranges_it() {
        let mut catalog = catalog_of(vec![entry("Abort"), entry("Dump"), entry("Vent")]);
        catalog.dashboard = DashboardDefault {
            items: vec![
                "altitude".into(),
                "not_an_item".into(),
                "tank_pressure".into(),
            ],
            actions: vec!["Abort".into(), "Launch".into()],
        };
        let mut s = WatchSettings::default();
        let dash = |s: &WatchSettings| {
            resolved_pages(s, &catalog)
                .into_iter()
                .find(|p| p.id == "dashboard")
                .unwrap()
        };
        let page = dash(&s);
        assert_eq!(page.kind, "dashboard");
        assert_eq!(page.items, vec!["altitude", "tank_pressure"]);
        assert_eq!(
            page.actions
                .iter()
                .map(|a| a.cmd.as_str())
                .collect::<Vec<_>>(),
            vec!["Abort"]
        );
        // The user's own highlights replace the defaults, capped at six actions.
        s.toggle_page_item("dashboard", "velocity");
        for cmd in ["Vent", "Dump", "Abort", "A1", "A2", "A3", "A4"] {
            s.toggle_page_action("dashboard", cmd);
        }
        assert_eq!(s.page_setting("dashboard").unwrap().actions.len(), 6);
        let page = dash(&s);
        assert_eq!(page.items, vec!["velocity"]);
        assert_eq!(
            page.actions
                .iter()
                .map(|a| a.cmd.as_str())
                .collect::<Vec<_>>(),
            vec!["Vent", "Dump", "Abort"]
        );
        // Removing the last highlight returns to the defaults; the dashboard
        // cannot be turned off.
        s.toggle_page_item("dashboard", "velocity");
        assert!(s.page_setting("dashboard").unwrap().items.is_empty());
        s.toggle_page("dashboard");
        assert!(s.page_setting("dashboard").unwrap().enabled);
    }

    #[test]
    fn actions_page_actions_carry_confirm_text_and_sections() {
        let confirm = ActionConfirm {
            title: "Stop?".into(),
            message: "Stops the filter.".into(),
            button: "Stop".into(),
        };
        let catalog = catalog_of(vec![
            CatalogAction {
                section: Some("flight_computer".into()),
                section_label: Some("FC (served)".into()),
                confirm: Some(confirm.clone()),
                ..entry("KalmanStop")
            },
            CatalogAction {
                section: Some("recovery".into()),
                ..entry("ResetTClock")
            },
            entry("Abort"),
        ]);
        let pages = resolved_pages(&WatchSettings::default(), &catalog);
        let page = pages.iter().find(|p| p.id == "actions").unwrap();
        assert_eq!(page.actions[0].confirm.as_ref(), Some(&confirm));
        // The station's label wins; without one, the client's fallback.
        assert_eq!(page.actions[0].section.as_deref(), Some("FC (served)"));
        // The phone's own confirmation copy covers commands it confirms itself.
        assert_eq!(
            page.actions[1].confirm.as_ref().unwrap().button,
            "Confirm reset"
        );
        assert_eq!(page.actions[2].section.as_deref(), Some("Other"));
        assert!(page.actions[2].confirm.is_none());
    }

    #[test]
    fn states_follow_the_policy_and_abort_is_always_enabled() {
        let mut s = WatchSettings::default();
        s.toggle_page_action("flight", "Abort");
        s.toggle_page_action("flight", "Dump");
        s.toggle_page_action("trajectory", "ToggleFlightBuzzer");
        let catalog = catalog_of(vec![
            entry("Abort"),
            entry("Dump"),
            entry("ToggleFlightBuzzer"),
        ]);
        let pages = resolved_pages(&s, &catalog);
        let mut policy = ActionPolicyMsg::default_locked();
        policy.controls = vec![
            control("Abort", false, None),
            control("Dump", false, Some("Fill in progress.")),
            control("ToggleFlightBuzzer", true, None),
        ];
        let states = states(&pages, Some(&policy), true);
        assert!(states["Abort"].enabled);
        assert_eq!(
            states["Dump"],
            ActionState {
                enabled: false,
                reason: Some("Fill in progress.".into()),
                active: false,
                // Nothing confirmed the valve's position.
                badge: Some("Unconfirmed".into()),
                output: Some("unknown"),
            }
        );
        assert!(states["ToggleFlightBuzzer"].enabled);
        policy.software_buttons_enabled = false;
        let states = super::states(&pages, Some(&policy), true);
        assert!(states["Abort"].enabled);
        assert!(!states["ToggleFlightBuzzer"].enabled);
        let unknown = super::states(&pages, None, true);
        assert!(unknown["Abort"].enabled && !unknown["Dump"].enabled);
    }

    #[test]
    fn a_press_the_station_wants_confirmed_waits_for_the_app() {
        let mut s = WatchSettings::default();
        s.toggle_page_action("flight", "Dump");
        let catalog = catalog_of(vec![entry("Dump")]);
        let pages = resolved_pages(&s, &catalog);
        let mut policy = ActionPolicyMsg::default_locked();
        policy.software_buttons_enabled = true;
        policy.controls = vec![
            serde_json::from_value(serde_json::json!({
                "cmd": "Dump", "enabled": true, "blink": "none", "actuated": false,
                "confirm": {"id": "x", "title": "Open with relief off?", "message": "m", "button": "Open"}
            }))
            .unwrap(),
        ];
        let state = &states(&pages, Some(&policy), true)["Dump"];
        assert!(!state.enabled);
        assert_eq!(
            state.reason.as_deref(),
            Some("Open with relief off? Confirm in the app")
        );
        policy.controls[0].confirm = None;
        assert!(states(&pages, Some(&policy), true)["Dump"].enabled);
    }

    fn layout_of(cmds: &[(&str, Option<ActionSection>)]) -> Vec<LayoutAction> {
        cmds.iter()
            .map(|(cmd, section)| LayoutAction {
                cmd: (*cmd).into(),
                label: format!("{cmd} button"),
                section: *section,
                section_label: None,
                role: None,
                confirm: None,
            })
            .collect()
    }

    fn actions_page(s: &WatchSettings, catalog: &ActionCatalog) -> Vec<(String, Option<String>)> {
        resolved_pages(s, catalog)
            .into_iter()
            .find(|p| p.id == "actions")
            .expect("the Actions tab is always there")
            .actions
            .into_iter()
            .map(|a| (a.cmd, a.unavailable))
            .collect()
    }

    #[test]
    fn the_actions_tab_is_there_signed_out_with_every_action_disabled_and_why() {
        let layout = layout_of(&[
            ("Abort", Some(ActionSection::Safety)),
            ("Launch", Some(ActionSection::Safety)),
            ("Dump", Some(ActionSection::FillSystem)),
            ("HitlBench", Some(ActionSection::Testing)),
            ("RecoverStation", None),
        ]);
        let merged = with_layout(Access::SignedOut, &layout);
        let s = WatchSettings::default();
        // Launch/pyro, bench and full-app-only commands never appear.
        assert_eq!(
            actions_page(&s, &merged),
            vec![("Dump".into(), Some(REASON_SIGN_IN.into()))],
            "Abort is never sent to the watch disabled: hidden until sendable"
        );
        let pages = resolved_pages(&s, &merged);
        // Disabled with the reason; nothing goes into the token.
        let state = states(&pages, None, true);
        assert!(!state.contains_key("Abort"));
        assert_eq!(state["Dump"].reason.as_deref(), Some(REASON_SIGN_IN));
        assert!(token_commands(&s, &merged).is_empty());
        // Dashboard and card buttons carry only what the account may send.
        assert!(
            pages
                .iter()
                .filter(|p| p.id != "actions")
                .all(|p| p.actions.is_empty())
        );
        // Nothing known yet (no layout, no list): the tab is still there, empty.
        assert!(actions_page(&s, &with_layout(Access::SignedOut, &[])).is_empty());
        // While signed in and loading, the reason says so.
        let loading = with_layout(Access::Loading { may_abort: true }, &layout);
        // Abort is pressable meanwhile: the watch says "ABORT not sent:
        // Checking your permissions" on a press, never a disabled button.
        assert_eq!(
            actions_page(&s, &loading),
            vec![
                ("Abort".into(), Some(REASON_LOADING.into())),
                ("Dump".into(), Some(REASON_LOADING.into())),
            ]
        );
        let loading_state = states(&resolved_pages(&s, &loading), None, true);
        assert!(loading_state["Abort"].enabled);
        assert_eq!(
            loading_state["Abort"].reason.as_deref(),
            Some(REASON_LOADING)
        );
        assert!(!loading_state["Dump"].enabled);
        assert!(token_commands(&s, &loading).is_empty());
        // A viewer-only account (or a session status not known yet) while
        // loading: no Abort on the watch at all.
        let viewer = with_layout(Access::Loading { may_abort: false }, &layout);
        assert_eq!(
            actions_page(&s, &viewer),
            vec![("Dump".into(), Some(REASON_LOADING.into()))]
        );
        assert!(!states(&resolved_pages(&s, &viewer), None, true).contains_key("Abort"));
    }

    #[test]
    fn a_signed_in_account_sends_what_it_may_and_sees_the_rest_disabled() {
        let layout = layout_of(&[
            ("Abort", Some(ActionSection::Safety)),
            ("Dump", Some(ActionSection::FillSystem)),
            ("Vent", Some(ActionSection::FillSystem)),
            ("Odd", Some(ActionSection::FillSystem)),
        ]);
        let listed = ActionCatalog {
            actions: vec![entry("Abort"), entry("Dump"), entry("StationOnly")],
            excluded: vec![ExcludedAction {
                cmd: "Odd".into(),
                reason: "Needs the full app.".into(),
            }],
            ..ActionCatalog::default()
        };
        let merged = with_layout(Access::Listed(&listed), &layout);
        let mut s = WatchSettings::default();
        assert_eq!(
            actions_page(&s, &merged),
            vec![
                ("Abort".into(), None),
                ("Dump".into(), None),
                ("Vent".into(), Some(REASON_NO_PERMISSION.into())),
                ("StationOnly".into(), None),
            ]
        );
        assert_eq!(
            token_commands(&s, &merged),
            vec!["Abort", "Dump", "StationOnly"]
        );
        let pages = resolved_pages(&s, &merged);
        let policy = ActionPolicyMsg::default_locked();
        let state = states(&pages, Some(&policy), true);
        assert!(state["Abort"].enabled);
        assert_eq!(state["Vent"].reason.as_deref(), Some(REASON_NO_PERMISSION));
        // An account the station does not list Abort for never sees it.
        let no_abort = ActionCatalog {
            actions: vec![entry("Dump")],
            ..listed.clone()
        };
        assert_eq!(
            actions_page(&s, &with_layout(Access::Listed(&no_abort), &layout)),
            vec![
                ("Dump".into(), None),
                ("Vent".into(), Some(REASON_NO_PERMISSION.into())),
            ]
        );
        // No station: the policy is unknown and the reason says why.
        let state = states(&pages, None, false);
        assert!(state["Abort"].enabled);
        assert_eq!(state["Dump"].reason.as_deref(), Some(REASON_NO_STATION));
        // Hiding is opt-out: hidden ones leave the tab (and the token), and a
        // command the station adds later shows up without any change.
        s.set_action_hidden("Dump", true);
        s.set_action_hidden("Vent", true);
        assert_eq!(
            actions_page(&s, &merged),
            vec![("Abort".into(), None), ("StationOnly".into(), None)]
        );
        assert_eq!(token_commands(&s, &merged), vec!["Abort", "StationOnly"]);
        let mut later = listed.clone();
        later.actions.push(entry("NewThing"));
        let merged = with_layout(Access::Listed(&later), &layout);
        assert!(
            actions_page(&s, &merged)
                .iter()
                .any(|(c, _)| c == "NewThing")
        );
        // The catalog's Actions page lists hidden ones too (the hide list).
        let all: Vec<String> =
            crate::telemetry_dashboard::watch_companion::protocol::catalog(&merged)
                .pages
                .into_iter()
                .find(|p| p.id == "actions")
                .unwrap()
                .actions
                .into_iter()
                .map(|a| a.cmd)
                .collect();
        assert_eq!(
            all,
            vec!["Abort", "Dump", "Vent", "StationOnly", "NewThing"]
        );
        // The user can still switch the whole tab off.
        s.toggle_page("actions");
        assert!(
            resolved_pages(&s, &merged)
                .iter()
                .all(|p| p.id != "actions")
        );
    }

    /// Contract fixture `watch/action-labels`: every label a watch can show
    /// decodes as catalog entries, each section has the station's label,
    /// and this client's fallback labels are the station's.
    #[test]
    fn the_stations_watch_labels_decode_and_match_the_fallbacks() {
        let fixture = crate::backend_contract::fixture("watch/action-labels");
        let actions: Vec<CatalogAction> =
            serde_json::from_value(fixture["actions"].clone()).unwrap();
        assert!(actions.len() >= 20);
        let labels: BTreeMap<ActionSection, String> = fixture["section_labels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                (
                    serde_json::from_value(l["section"].clone()).unwrap(),
                    l["label"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        for section in ActionSection::ALL {
            assert_eq!(
                labels.get(&section).map(String::as_str),
                Some(section.label())
            );
        }
        for a in &actions {
            assert_eq!(display_label(&a.cmd, &a.label), a.label, "{}", a.cmd);
            assert_ne!(a.action_section(), ActionSection::Other, "{}", a.cmd);
            assert!(
                !never_on_watch(&a.cmd, Some(a.action_section())),
                "{}",
                a.cmd
            );
        }
    }

    #[test]
    fn catalog_parses_the_gs_reply() {
        let raw = r#"{"actions":[{"cmd":"Abort","label":"Abort","section":"safety","abort":true,"watch_safe":false,"enabled":true},
            {"cmd":"Dump","label":"","section":"fill_system","abort":false,"watch_safe":false,"enabled":false,"reason":"Fill."}],
            "excluded":[{"cmd":"Launch","reason":"Launch-class actions are not offered on the watch."}],"max_per_page":2,
            "dashboard":{"items":["altitude"],"actions":["Abort"]}}"#;
        let catalog = serde_json::from_str::<ActionCatalog>(raw)
            .unwrap()
            .sanitized();
        assert_eq!(catalog.actions.len(), 2);
        assert_eq!(catalog.find("Dump").unwrap().label, "Dump");
        assert_eq!(catalog.excluded[0].cmd, "Launch");
        assert_eq!(catalog.dashboard.actions, vec!["Abort"]);
        // An older station without `dashboard` or `confirm`.
        let old =
            serde_json::from_str::<ActionCatalog>(r#"{"actions":[{"cmd":"Abort"}]}"#).unwrap();
        assert_eq!(old.dashboard, DashboardDefault::default());
        assert!(old.actions[0].confirm.is_none());
    }
}
