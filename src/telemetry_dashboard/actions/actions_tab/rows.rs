//! Card classes, cosmetic/physical output feedback and action rows.
use super::*;

pub(in crate::telemetry_dashboard) fn cosmetic_output_action(cmd: &str) -> bool {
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
pub(in crate::telemetry_dashboard) fn cosmetic_confirmed(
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

pub(in crate::telemetry_dashboard) fn physical_output_action(cmd: &str) -> bool {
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

pub(in crate::telemetry_dashboard) fn merge_command_feedback(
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
/// grid itself (`.gs26-action-pack`) keeps the same column width on every
/// row, the last one included (a lone last card is not stretched). Group labels stay out of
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

/// `packed_items` with one key per card: the command, and its count if a
/// layout lists it more than once.
pub(super) fn keyed_items<'a>(rows: &[ActionLayoutRow<'a>]) -> Vec<(String, PackedItem<'a>)> {
    let mut seen = std::collections::HashMap::<&str, usize>::new();
    packed_items(rows)
        .into_iter()
        .map(|item| {
            let name = match item {
                PackedItem::Action(action) => action.cmd.as_str(),
                PackedItem::ColdFlow => "cold-flow panel",
            };
            let count = seen.entry(name).or_default();
            *count += 1;
            (format!("{name}#{count}"), item)
        })
        .collect()
}

/// The card's classes: one card for every action. Its colours come from its
/// role (`tile_style::card_style`); `danger` (Abort) adds the most prominent
/// variant.
pub(in crate::telemetry_dashboard) fn action_card_class(
    danger: bool,
    state: super::super::tile_style::OutputState,
    pending: bool,
) -> String {
    use super::super::tile_style::OutputState;
    let mut class = String::from("gs26-action-card");
    if danger {
        class.push_str(" is-danger");
    }
    // A confirmed On output shows as on whatever the permissions or gates
    // say; a confirmed Off or unknown output never looks on.
    class.push_str(match state {
        OutputState::Open => " is-on",
        OutputState::Closed => " is-off",
        OutputState::Unknown => " is-unknown",
        OutputState::None => "",
    });
    if pending {
        class.push_str(" is-pending");
    }
    class
}

#[cfg(test)]
mod card_class_tests {
    use super::*;
    #[test]
    fn danger_and_state_classes() {
        use super::super::super::tile_style::OutputState;
        assert_eq!(
            action_card_class(false, OutputState::None, false),
            "gs26-action-card"
        );
        assert_eq!(
            action_card_class(true, OutputState::Open, true),
            "gs26-action-card is-danger is-on is-pending"
        );
        assert_eq!(
            action_card_class(false, OutputState::Closed, false),
            "gs26-action-card is-off"
        );
        assert_eq!(
            action_card_class(false, OutputState::Unknown, false),
            "gs26-action-card is-unknown"
        );
    }
}
