//! What an Actions button looks like: its colour role and its state, shared
//! by the phone/web Actions tab and the watch companion (which sends both to
//! the watches), so every client shows a button the same way.
//!
//! * Colour: the station serves a role key per action (`role`, GroundStation
//!   `sequences::control_role`). The colours for each role live in ONE table,
//!   `watch/action-roles.json`, read here and checked against the Apple
//!   (`ActionRoles.swift`) and Wear (`ActionRoles.kt`) copies by
//!   `tile_style_tests.rs`. Each role has an enabled and a disabled (same
//!   hue, dimmed) fill/border/text, for dark and light themes. Abort
//!   (`danger`) is never dimmed. A station that serves no role (built
//!   before it served one) gets the table's per-command role, then the
//!   section's: never plain grey for a known command.
//! * Brightness follows the output's state (the table's `states`,
//!   [`OutputState`], [`state_look`]): open is lit from behind (a bright
//!   fill, a soft inner glow and an outer bloom in the role colour), closed
//!   a clearly dimmer fill of the same colour, unknown that dim fill
//!   greyed with a dashed border (never the open look), disabled dimmer
//!   still and desaturated. Never the border alone. [`card_style`] sets
//!   the colours, actions_tab.css draws them.
//! * State: [`tile_state`] turns the station's control state into the
//!   button's lit/active state and its badge (Complete, Unconfirmed,
//!   Disabled, ...). Abort never gets "Disabled": it is never greyed out or
//!   disabled. The Actions tab and the watch snapshot both call it.
//!
//! Presentation only: nothing here enables, gates or sends a command.
use super::action_sections::ActionSection;
use super::actions_tab::{
    cosmetic_confirmed, cosmetic_output_action, merge_command_feedback, physical_output_action,
};
use super::control_progress::{self, ProgressView};
use crate::telemetry_dashboard::ActionControl;
use crate::telemetry_dashboard::sequence_indicator::Progress;
use once_cell::sync::Lazy;
use serde::Deserialize;
use std::collections::BTreeMap;

/// The shared colour table's source.
pub(in crate::telemetry_dashboard) const ROLE_TABLE_JSON: &str =
    include_str!("../../../watch/action-roles.json");

/// One role's three colours (CSS hex) for one state.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct TileColours {
    pub fill: String,
    pub border: String,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct ThemeColours {
    pub enabled: TileColours,
    pub disabled: TileColours,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct RoleEntry {
    pub role: String,
    #[allow(dead_code)]
    pub label: String,
    /// Border width in px (Abort's is wider: the most prominent tile).
    pub border_width: u8,
    pub dark: ThemeColours,
    pub light: ThemeColours,
}

impl RoleEntry {
    /// The colours a tile shows. Abort (`danger`) never looks disabled: it
    /// stays the most prominent button whatever its state.
    pub fn colours(&self, light: bool, enabled: bool) -> &TileColours {
        let theme = if light { &self.light } else { &self.dark };
        if enabled || self.is_danger() {
            &theme.enabled
        } else {
            &theme.disabled
        }
    }

    pub fn is_danger(&self) -> bool {
        self.role == DANGER
    }
}

/// One value per theme.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct PerTheme<T> {
    pub dark: T,
    pub light: T,
}

impl<T: Copy> PerTheme<T> {
    pub fn get(&self, light: bool) -> T {
        if light { self.light } else { self.dark }
    }
}

/// Open: lit from behind (`states.open`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct OpenLook {
    /// The open fill: the enabled fill mixed this far toward its border.
    pub fill_mix: PerTheme<f64>,
    /// The soft inner glow (border colour) at this alpha.
    pub inner_glow_alpha: PerTheme<f64>,
    /// The outer bloom (border colour) at this alpha.
    pub bloom_alpha: PerTheme<f64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct ClosedLook {
    /// The closed fill: the enabled fill mixed this far toward the page.
    pub dim: PerTheme<f64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct Desaturated {
    /// Mixed this far toward its grey.
    pub desaturate: f64,
}

/// How a button shows its output's state (`watch/action-roles.json` `states`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(in crate::telemetry_dashboard) struct StateLooks {
    pub open: OpenLook,
    pub closed: ClosedLook,
    pub unknown: Desaturated,
    pub disabled: Desaturated,
}

#[derive(Clone, Debug, Deserialize)]
pub(in crate::telemetry_dashboard) struct RoleTable {
    pub states: StateLooks,
    /// Command → role, for a station that serves no role.
    pub command_roles: BTreeMap<String, String>,
    /// Section id → role, for an action the station serves no role for.
    pub section_roles: BTreeMap<String, String>,
    /// Roles shown side by side (one section); the tests require them to
    /// stay distinguishable under colour-vision deficiencies.
    #[cfg_attr(not(test), allow(dead_code))]
    pub neighbours: Vec<Vec<String>>,
    pub roles: Vec<RoleEntry>,
}

pub(in crate::telemetry_dashboard) const DANGER: &str = "danger";
pub(in crate::telemetry_dashboard) const NEUTRAL: &str = "neutral";

pub(in crate::telemetry_dashboard) static ROLE_TABLE: Lazy<RoleTable> = Lazy::new(|| {
    serde_json::from_str(ROLE_TABLE_JSON).expect("watch/action-roles.json must be valid")
});

impl RoleTable {
    pub fn get(&self, role: &str) -> Option<&RoleEntry> {
        self.roles.iter().find(|entry| entry.role == role)
    }

    /// The role a button shows: the station's when this table knows it,
    /// else its command's (`command_roles`, a station that serves none),
    /// else its section's, else `neutral`.
    pub fn resolve(
        &self,
        served: Option<&str>,
        cmd: &str,
        section: Option<ActionSection>,
    ) -> &RoleEntry {
        served
            .and_then(|role| self.get(role.trim()))
            .or_else(|| {
                self.command_roles
                    .get(cmd.trim())
                    .and_then(|role| self.get(role))
            })
            .or_else(|| {
                let section = ActionSection::of(section).id();
                self.section_roles
                    .get(section)
                    .and_then(|role| self.get(role))
            })
            .or_else(|| self.get(NEUTRAL))
            .expect("the role table has a neutral role")
    }
}

/// The role key a button shows ([`RoleTable::resolve`]).
pub(in crate::telemetry_dashboard) fn resolve_role(
    served: Option<&str>,
    cmd: &str,
    section: Option<ActionSection>,
) -> &'static str {
    ROLE_TABLE.resolve(served, cmd, section).role.as_str()
}

/// Whether a theme is light, by its app background (the same rule as the
/// window's `color-scheme` in `apply_window_theme`).
pub(in crate::telemetry_dashboard) fn theme_is_light(app_background: &str) -> bool {
    let hex = app_background.trim().trim_start_matches('#');
    let channel = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|s| u8::from_str_radix(s, 16).ok())
    };
    match (channel(0), channel(2), channel(4)) {
        (Some(r), Some(g), Some(b)) => {
            0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b) > 140.0
        }
        _ => false,
    }
}

/// `#rrggbb` (or `#rgb`) as channels.
pub(in crate::telemetry_dashboard) fn rgb(hex: &str) -> (u8, u8, u8) {
    let hex = hex.trim().trim_start_matches('#');
    let at = |i: usize, len: usize| {
        let v = u8::from_str_radix(hex.get(i * len..i * len + len).unwrap_or("0"), 16).unwrap_or(0);
        if len == 1 { v * 17 } else { v }
    };
    let len = if hex.len() == 3 { 1 } else { 2 };
    (at(0, len), at(1, len), at(2, len))
}

/// `a` mixed `t` of the way toward `b` in sRGB, as `#rrggbb` (the watches
/// use the same rule, WatchCore/Wear `actionMix`).
pub(in crate::telemetry_dashboard) fn mix(a: &str, b: &str, t: f64) -> String {
    let (a, b) = (rgb(a), rgb(b));
    let one = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * t).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        one(a.0, b.0),
        one(a.1, b.1),
        one(a.2, b.2)
    )
}

/// `colour` mixed `t` of the way toward its grey (0.299 R + 0.587 G +
/// 0.114 B), as `#rrggbb` (WatchCore/Wear `actionDesaturate`).
pub(in crate::telemetry_dashboard) fn desaturate(colour: &str, t: f64) -> String {
    let (r, g, b) = rgb(colour);
    let grey = (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)).round() as u8;
    mix(colour, &format!("#{grey:02x}{grey:02x}{grey:02x}"), t)
}

fn rgba(hex: &str, alpha: f64) -> String {
    let (r, g, b) = rgb(hex);
    format!("rgba({r},{g},{b},{alpha})")
}

/// The state of a button's output, which sets its brightness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) enum OutputState {
    /// No output state (a plain command): its role's colours.
    None,
    /// Confirmed on/open, or its sequence runs, paused or completed.
    Open,
    /// Confirmed off/closed, or its sequence idle.
    Closed,
    /// A physical or network output nothing has confirmed.
    Unknown,
}

impl OutputState {
    /// From [`TileState`]: `actuated` and `unconfirmed`.
    pub fn of(actuated: Option<bool>, unconfirmed: bool) -> Self {
        match actuated {
            Some(true) => Self::Open,
            Some(false) => Self::Closed,
            None if unconfirmed => Self::Unknown,
            None => Self::None,
        }
    }

    /// The watch snapshot's `output` key (absent for `None`).
    pub fn key(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Open => Some("open"),
            Self::Closed => Some("closed"),
            Self::Unknown => Some("unknown"),
        }
    }
}

/// One button's colours in one state.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct StateLook {
    pub fill: String,
    pub border: String,
    pub text: String,
    /// Lit from behind: the inner glow and outer bloom in `border`.
    pub glow: bool,
}

/// The one rule for a button's colours (the table's `states`): open is
/// lit from behind from the enabled colours whatever the permissions say
/// (the state shows on a disabled button too), a disabled button that is
/// not open its role's disabled colours desaturated, closed the enabled
/// fill dimmed toward the page, unknown that fill greyed, a plain command
/// its enabled colours. Abort keeps its enabled colours in every state.
pub(in crate::telemetry_dashboard) fn state_look(
    role: &RoleEntry,
    light: bool,
    enabled: bool,
    state: OutputState,
) -> StateLook {
    let looks = &ROLE_TABLE.states;
    let on = role.colours(light, true);
    let plain = |fill: String| StateLook {
        fill,
        border: on.border.clone(),
        text: on.text.clone(),
        glow: false,
    };
    if role.is_danger() {
        return StateLook {
            glow: state == OutputState::Open,
            ..plain(on.fill.clone())
        };
    }
    if state == OutputState::Open {
        return StateLook {
            glow: true,
            ..plain(mix(&on.fill, &on.border, looks.open.fill_mix.get(light)))
        };
    }
    if !enabled {
        let off = role.colours(light, false);
        let t = looks.disabled.desaturate;
        return StateLook {
            fill: desaturate(&off.fill, t),
            border: desaturate(&off.border, t),
            text: desaturate(&off.text, t),
            glow: false,
        };
    }
    let page = if light { "#ffffff" } else { "#000000" };
    let closed = || mix(&on.fill, page, looks.closed.dim.get(light));
    match state {
        OutputState::Closed => plain(closed()),
        OutputState::Unknown => plain(desaturate(&closed(), looks.unknown.desaturate)),
        _ => plain(on.fill.clone()),
    }
}

/// The card's inline colour variables (`.gs26-action-card` in
/// actions_tab.css reads them): its colours for its state ([`state_look`])
/// and the inner glow and outer bloom in its border colour, which the CSS
/// draws only while open (`is-on`) and for Abort's bloom. Always the same
/// properties, so a state change rewrites values, never leaves a stale one.
pub(in crate::telemetry_dashboard) fn card_style(
    role: &RoleEntry,
    light: bool,
    enabled: bool,
    state: OutputState,
) -> String {
    let look = state_look(role, light, enabled, state);
    let open = &ROLE_TABLE.states.open;
    let glow = format!(
        "--gs26-role-glow-inner:{};--gs26-role-glow:{};",
        rgba(&look.border, open.inner_glow_alpha.get(light)),
        rgba(&look.border, open.bloom_alpha.get(light)),
    );
    format!(
        "--gs26-role-fill:{};--gs26-role-border:{};--gs26-role-text:{};--gs26-role-border-width:{}px;{glow}",
        look.fill, look.border, look.text, role.border_width,
    )
}

/// A button's state as every client shows it.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::telemetry_dashboard) struct TileState {
    /// Lit: the output is confirmed on/open, or its sequence runs, paused or
    /// completed. `None`: no confirmed state.
    pub actuated: Option<bool>,
    /// A physical or network output whose state nothing has confirmed.
    pub unconfirmed: bool,
    /// The badge (sequence state, timed-operation state, "Unconfirmed" or
    /// "Disabled"), `None` when the button shows none.
    pub badge: Option<&'static str>,
    /// The sequence's own label, empty when it has none.
    pub sequence_label: &'static str,
    pub(super) progress: Option<ProgressView>,
}

/// The one rule for a button's lit state and badge, from the station's
/// control (`ActionPolicyMsg.controls[]`), its sequence indicator and
/// whether this client just sent it (`sent`: local press feedback, the
/// Actions tab only).
pub(in crate::telemetry_dashboard) fn tile_state(
    cmd: &str,
    enabled: bool,
    control: Option<&ActionControl>,
    sequence: Option<Progress>,
    sent: bool,
) -> TileState {
    let actuated = sequence
        .map(Progress::illuminated)
        .or_else(|| merge_command_feedback(cmd, control.and_then(|c| c.actuated), sent))
        .or_else(|| {
            cosmetic_confirmed(
                cmd,
                control.and_then(|c| c.requested),
                control.and_then(|c| c.actuated),
            )
        });
    let progress = control_progress::view(control.and_then(|c| c.progress.as_ref()));
    let actuated = progress.as_ref().and_then(|p| p.illuminated).or(actuated);
    let unconfirmed = (physical_output_action(cmd) || cosmetic_output_action(cmd))
        && actuated.is_none()
        && progress.is_none();
    let sequence_label = sequence.map(Progress::label).unwrap_or("");
    let sequence_label = progress
        .as_ref()
        .map(|p| p.badge)
        .filter(|_| sequence_label.is_empty())
        .unwrap_or(sequence_label);
    let badge = if !sequence_label.is_empty() {
        Some(sequence_label)
    } else if unconfirmed {
        Some("Unconfirmed")
    } else if !enabled && cmd != "Abort" {
        // Abort is never shown disabled (Rylan, 2026-12-29).
        Some("Disabled")
    } else {
        None
    };
    TileState {
        actuated,
        unconfirmed,
        badge,
        sequence_label,
        progress,
    }
}

#[cfg(test)]
#[path = "tile_style_tests.rs"]
mod tests;
