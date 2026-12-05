//! Card classes, cosmetic/physical output feedback and action rows.
use super::*;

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

/// One cell of a section's packed grid.
#[derive(Clone, Copy)]
pub(super) enum PackedItem<'a> {
    Action(&'a ActionSpec),
    ColdFlow,
}

/// A section's controls as ONE continuous grid, in the station's order:
/// a group change, a row or spacer hint and the Cold Flow start never start
/// a new row (each did, leaving an empty cell beside a lone button). The
/// grid itself (`.gs26-action-pack`) stretches the items of its last row
/// across the full width, for any column count. Group labels stay out of
/// the grid: the GSE sequence heading and panel lead their section (that
/// group sorts first), every other group has no label.
pub(super) fn packed_items<'a>(rows: &[ActionLayoutRow<'a>]) -> Vec<PackedItem<'a>> {
    let mut items = Vec::new();
    for row in rows {
        match row {
            ActionLayoutRow::Items(row) => items.extend(row.iter().filter_map(|item| match item {
                ActionRowItem::Action(action) => Some(PackedItem::Action(*action)),
                ActionRowItem::Spacer => None,
            })),
            ActionLayoutRow::ColdFlow => items.push(PackedItem::ColdFlow),
            ActionLayoutRow::Heading(_) | ActionLayoutRow::Spacer => {}
        }
    }
    items
}

/// The card's classes: one card for every action. The station's colour for
/// an action selects only the danger variant (a red colour); it never tints
/// the card otherwise.
pub(in crate::telemetry_dashboard) fn action_card_class(
    station_bg: &str,
    enabled: bool,
    actuated: Option<bool>,
    pending: bool,
) -> String {
    let mut class = String::from("gs26-action-card");
    if is_red(station_bg) {
        class.push_str(" is-danger");
    }
    // A confirmed On output shows as on whatever the permissions or gates
    // say; a confirmed Off or unknown output never looks on.
    let _ = enabled;
    if actuated == Some(true) {
        class.push_str(" is-on");
    }
    if pending {
        class.push_str(" is-pending");
    }
    class
}

/// A clearly red colour (#rgb or #rrggbb): hue within 20° of red, saturated.
pub(in crate::telemetry_dashboard) fn is_red(colour: &str) -> bool {
    let hex = colour.trim().trim_start_matches('#');
    let channel = |s: &str| u8::from_str_radix(s, 16).ok().map(f64::from);
    let (r, g, b) = match hex.len() {
        6 => match (
            channel(&hex[0..2]),
            channel(&hex[2..4]),
            channel(&hex[4..6]),
        ) {
            (Some(r), Some(g), Some(b)) => (r, g, b),
            _ => return false,
        },
        3 => {
            let one = |i: usize| channel(&hex[i..i + 1]).map(|v| v * 17.0);
            match (one(0), one(1), one(2)) {
                (Some(r), Some(g), Some(b)) => (r, g, b),
                _ => return false,
            }
        }
        _ => return false,
    };
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max <= 0.0 || (max - min) / max < 0.45 || max != r {
        return false;
    }
    // Hue in degrees, red at 0.
    let hue = 60.0 * ((g - b) / (max - min));
    hue.abs() <= 20.0 || hue >= 340.0
}

#[cfg(test)]
mod card_class_tests {
    use super::*;
    #[test]
    fn only_red_station_colours_become_the_danger_variant() {
        for red in ["#b91c1c", "#ef4444", "#f00", "#7f1d1d"] {
            assert!(is_red(red), "{red}");
        }
        for other in [
            "#7c4a1e", "#6b21a8", "#1f2937", "#f59e0b", "#2563eb", "", "red", "#zzz",
        ] {
            assert!(!is_red(other), "{other}");
        }
        assert_eq!(
            action_card_class("#1f2937", true, None, false),
            "gs26-action-card"
        );
        assert_eq!(
            action_card_class("#b91c1c", true, Some(true), true),
            "gs26-action-card is-danger is-on is-pending"
        );
    }
}
