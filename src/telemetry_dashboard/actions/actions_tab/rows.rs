//! Button styles, cosmetic/physical output feedback and action rows.
use super::*;

pub(in crate::telemetry_dashboard) fn btn_style(
    border: &str,
    bg: &str,
    fg: &str,
    enabled: bool,
    blink: BlinkMode,
    actuated: Option<bool>,
    illuminate_enabled: bool,
) -> String {
    let cursor = if enabled { "pointer" } else { "not-allowed" };
    let pointer_events = if enabled { "auto" } else { "none" };
    // A confirmed Off state takes precedence over an available-action glow.
    let actuated_active = actuated.unwrap_or(enabled && illuminate_enabled);
    let recommended = enabled && blink != BlinkMode::None;
    let opacity = if recommended || actuated_active {
        "1.0"
    } else if !enabled {
        "0.72"
    } else {
        "0.62"
    };
    let filter = if actuated_active || recommended {
        "none"
    } else if !enabled {
        "grayscale(0.72) brightness(0.78)"
    } else {
        "saturate(0.58) brightness(0.82)"
    };
    let box_shadow = if recommended || actuated_active {
        "0 10px 25px rgba(0,0,0,0.25)"
    } else if !enabled {
        "none"
    } else {
        "0 4px 12px rgba(0,0,0,0.16)"
    };
    let animation = action_animation_style(enabled, blink, actuated);
    let ready_glow =
        if actuated == Some(true) || (enabled && illuminate_enabled && actuated.is_none()) {
            format!("box-shadow:0 0 14px {border};")
        } else {
            String::new()
        };
    format!(
        "padding:0.35rem 0.65rem; border-radius:0.75rem; cursor:{cursor}; opacity:{opacity}; filter:{filter}; width:100%; min-width:0; height:auto; min-height:2.75rem; flex-shrink:0; box-sizing:border-box; \
         display:flex; align-items:center; justify-content:space-between; gap:0.4rem; flex-wrap:wrap; text-align:left; border:1px solid {border}; background:{bg}; color:{fg}; \
         font-weight:800; box-shadow:{box_shadow}; touch-action:manipulation; pointer-events:{pointer_events}; {animation} {ready_glow}"
    )
}

pub(super) fn cosmetic_output_action(cmd: &str) -> bool {
    matches!(cmd, "ToggleAvBayUnderglow" | "ToggleFlightBuzzer")
}

pub(super) fn cosmetic_requested(
    cmd: &str,
    requested: Option<bool>,
    legacy_actuated: Option<bool>,
) -> Option<bool> {
    cosmetic_output_action(cmd)
        .then_some(requested.or(legacy_actuated))
        .flatten()
}

/// A backend that reports `requested` sends `actuated` only once the network
/// carries that request. Older backends sent their stored request as
/// `actuated`, which is never network feedback.
pub(super) fn cosmetic_confirmed(
    cmd: &str,
    requested: Option<bool>,
    actuated: Option<bool>,
) -> Option<bool> {
    if !cosmetic_output_action(cmd) {
        return None;
    }
    requested
        .zip(actuated)
        .and_then(|(requested, actuated)| (requested == actuated).then_some(actuated))
}

/// Underglow and buzzer are SEDSnet network variables with no owner board:
/// (secondary line, badge). Plain "Unconfirmed" until the network carries the
/// request; the backend note says when no network value was seen at all.
pub(super) fn cosmetic_network_labels<'a>(
    confirmed: bool,
    network_note: Option<&'a str>,
) -> (&'a str, &'static str) {
    match (
        confirmed,
        network_note.map(str::trim).filter(|note| !note.is_empty()),
    ) {
        (true, _) => ("Confirmed", "Unconfirmed"),
        (false, Some(note)) => (note, "Unconfirmed"),
        (false, None) => ("Unconfirmed", "Unconfirmed"),
    }
}

pub(super) fn physical_output_action(cmd: &str) -> bool {
    matches!(
        cmd,
        "Dump"
            | "NormallyOpen"
            | "Nitrogen"
            | "NitrogenClose"
            | "Nitrous"
            | "NitrousClose"
            | "Pilot"
            | "Igniter"
            | "RetractPlumbing"
    )
}

pub(super) fn merge_command_feedback(
    cmd: &str,
    observed: Option<bool>,
    sent: bool,
) -> Option<bool> {
    // Neither legacy desired-as-actuated nor local send feedback proves owner state.
    if cosmetic_output_action(cmd) {
        return None;
    }
    if physical_output_action(cmd) {
        return observed;
    }
    observed.or(sent.then_some(true))
}

pub(super) fn merged_actuated(cmd: &str, control_actuated: Option<bool>) -> Option<bool> {
    let local_active = command_feedback_active(cmd);
    merge_command_feedback(cmd, control_actuated, local_active)
}

#[derive(Clone, Copy)]
pub(super) enum ActionRowItem<'a> {
    Action(&'a ActionSpec),
    Spacer,
}

pub(super) enum ActionLayoutRow<'a> {
    Heading(&'a str),
    Items(Vec<ActionRowItem<'a>>),
    Spacer,
    ColdFlow,
}

pub(super) fn flush_action_row<'a>(
    rows: &mut Vec<ActionLayoutRow<'a>>,
    current_row: &mut Vec<ActionRowItem<'a>>,
) {
    if !current_row.is_empty() {
        rows.push(ActionLayoutRow::Items(std::mem::take(current_row)));
    }
}

pub(super) fn build_action_rows<'a>(actions: &'a [&'a ActionSpec]) -> Vec<ActionLayoutRow<'a>> {
    let mut rows = Vec::new();
    let mut current_row = Vec::new();
    let mut previous_group = "";
    let mut cold_flow_inserted = false;

    for action in actions {
        if !action.group.is_empty() && action.group != previous_group {
            flush_action_row(&mut rows, &mut current_row);
            rows.push(ActionLayoutRow::Heading(&action.group));
            previous_group = &action.group;
        }
        if action.new_row_before || action.spacer_row_before {
            flush_action_row(&mut rows, &mut current_row);
        }
        if action.spacer_row_before {
            rows.push(ActionLayoutRow::Spacer);
        }
        if action.spacer_before && !current_row.is_empty() {
            current_row.push(ActionRowItem::Spacer);
        }

        current_row.push(ActionRowItem::Action(action));

        if action.spacer_after {
            current_row.push(ActionRowItem::Spacer);
        }
        if action.cmd == "ValveSelfTest" && !cold_flow_inserted {
            flush_action_row(&mut rows, &mut current_row);
            rows.push(ActionLayoutRow::ColdFlow);
            cold_flow_inserted = true;
        }
        if action.new_row_after || action.spacer_row_after {
            flush_action_row(&mut rows, &mut current_row);
        }
        if action.spacer_row_after {
            rows.push(ActionLayoutRow::Spacer);
        }
    }

    flush_action_row(&mut rows, &mut current_row);
    rows
}
