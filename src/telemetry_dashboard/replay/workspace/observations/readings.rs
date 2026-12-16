use super::super::super::saved_replay::{Frame, ReplayContext, Sample, origin_label};
use super::{Labels, diagrams};
use crate::telemetry_dashboard::dashboard_messages::format_timestamp_ms_clock;
use crate::telemetry_dashboard::{
    live_diagrams::{derive, render::valve_state_text, topology::Binding},
    over_range::OverRange,
};
use std::collections::BTreeSet;

pub(super) struct Row {
    pub row_id: String,
    pub label: String,
    pub text: String,
    pub quality: &'static str,
    pub detail: String,
    pub over_range: Option<OverRange>,
}

fn sample<'a>(
    frame: &'a Frame,
    binding: &Binding,
) -> Result<Option<&'a Sample>, (&'static str, &'static str)> {
    let Some(ty) = &binding.telemetry else {
        return Ok(None);
    };
    if binding.sender.is_none() && frame.ambiguous_types.contains(ty) {
        return Err(("ambiguous", "Recorded source is ambiguous"));
    }
    let mut candidates = frame.latest.values().filter(|s| {
        &s.data_type == ty
            && binding
                .sender
                .as_ref()
                .is_none_or(|sender| sender == &s.sender_id)
    });
    let row = candidates.next();
    if candidates.next().is_some() {
        return Err(("ambiguous", "Recorded source is ambiguous"));
    }
    if let Some(row) = row {
        if row.timestamp_ms > frame.at_ms {
            return Err(("gap", "No sample at this time"));
        }
        if row.valid_until_ms.is_some_and(|end| end < frame.at_ms) {
            return Err(("stale", "Sample expired"));
        }
    }
    Ok(row)
}

fn description(ctx: &ReplayContext, frame: &Frame, row: &Sample) -> String {
    let (mode, _) = super::recorded_mode_at(ctx, row.timestamp_ms);
    let mut pieces = vec![
        row.sender_id.clone(),
        origin_label(
            ctx,
            mode.unwrap_or_default(),
            &row.sender_id,
            &row.data_type,
        ),
    ];
    if row.timestamp_ms <= frame.at_ms {
        pieces.push(format!(
            "Sampled {}",
            format_timestamp_ms_clock(row.timestamp_ms).replace(' ', "\u{a0}")
        ));
    }
    pieces.retain(|p| !p.trim().is_empty());
    pieces.join(" · ")
}

pub(super) fn rows(
    ctx: &ReplayContext,
    frame: &Frame,
    labels: &Labels,
    catalog: &diagrams::Catalog,
    preferred: &str,
    igt: bool,
    valves: bool,
) -> Vec<Row> {
    let input = diagrams::frame::Observations { frame, igt };
    let view = catalog
        .views
        .iter()
        .find(|v| v.id == preferred)
        .or_else(|| match catalog.views.as_slice() {
            [only] => Some(only),
            _ => None,
        });
    let mut result = Vec::new();
    let mut drawn = BTreeSet::new();
    if let Some(view) = view {
        let mut add = |id: &str,
                       label: &str,
                       binding: Option<&Binding>,
                       text: String,
                       quality: &'static str| {
            let mut row = Row {
                row_id: format!("layout-{id}"),
                label: label.to_string(),
                text,
                quality,
                detail: String::new(),
                over_range: None,
            };
            if let Some(b) = binding {
                if let Some(ty) = &b.telemetry {
                    drawn.insert((ty.clone(), b.sender.clone(), b.index));
                }
                match sample(frame, b) {
                    Ok(Some(s)) => {
                        row.detail = description(ctx, frame, s);
                        if row.quality == "over-range" {
                            row.over_range =
                                OverRange::from_bits(s.over_range, s.over_range_low, b.index);
                        }
                    }
                    Err((kind, reason)) => {
                        row.quality = kind;
                        row.text = reason.into();
                    }
                    _ => {}
                }
            }
            result.push(row);
        };
        if valves {
            for v in view.valves.iter().filter(|v| derive::visible(v.when, igt)) {
                let state = derive::valve_state(v, &input, view.stale_ms);
                let (text, quality) = match state {
                    derive::ValveState::Open | derive::ValveState::Closed => {
                        (valve_state_text(v, state), "recorded")
                    }
                    derive::ValveState::Stale { .. } => (valve_state_text(v, state), "stale"),
                    _ => ("Position not recorded at this time".into(), "gap"),
                };
                add(&v.id, &v.label, v.state.as_ref(), text, quality);
            }
        } else {
            for r in view
                .readings
                .iter()
                .filter(|r| derive::visible(r.when, igt))
            {
                let state = derive::reading_state(r, &input, view.stale_ms);
                let membership = r
                    .value
                    .board
                    .as_deref()
                    .and_then(|id| input.board_report(id))
                    .is_some_and(|(_, presence, _)| presence);
                let (text, quality) = if state.missing {
                    ("No sample at this time".into(), "gap")
                } else if membership && state.stale {
                    ("Seen in recording (stale)".into(), "stale")
                } else if membership {
                    ("Seen in recording".into(), "recorded")
                } else if state.stale {
                    (state.text, "stale")
                } else if state.over_range {
                    (state.text, "over-range")
                } else {
                    (state.text, "recorded")
                };
                add(&r.id, &r.label, Some(&r.value), text, quality);
            }
            for b in view.valves.iter().filter_map(|v| v.state.as_ref()) {
                if let Some(ty) = &b.telemetry {
                    drawn.insert((ty.clone(), b.sender.clone(), b.index));
                }
            }
        }
    }
    if valves {
        return result;
    }
    let mut seen = BTreeSet::new();
    // Other named sensor channels from the saved data layout may have no diagram binding.
    for series in &ctx.series {
        let Some((group, channels)) = labels.get(&series.data_type) else {
            continue;
        };
        let key = (series.data_type.clone(), series.sender_id.clone());
        if !seen.insert(key.clone()) {
            continue;
        }
        let recorded = frame
            .latest
            .get(&key)
            .filter(|s| s.timestamp_ms <= frame.at_ms);
        for (index, channel) in channels.iter().enumerate() {
            if drawn.contains(&(key.0.clone(), Some(key.1.clone()), index))
                || drawn.contains(&(key.0.clone(), None, index))
            {
                continue;
            }
            let label = if channel.trim().is_empty() {
                if channels.len() == 1 && !group.trim().is_empty() {
                    group.clone()
                } else {
                    continue;
                }
            } else {
                channel.clone()
            };
            let (text, quality) = match recorded {
                None => ("No sample at this time".into(), "gap"),
                Some(s) if s.valid_until_ms.is_some_and(|end| end < frame.at_ms) => {
                    ("Sample expired".into(), "stale")
                }
                Some(s) => match OverRange::from_bits(s.over_range, s.over_range_low, index) {
                    Some(over) => (over.text().into(), "over-range"),
                    None => match s
                        .values
                        .get(index)
                        .copied()
                        .flatten()
                        .filter(|v| v.is_finite())
                    {
                        Some(value) => (value.to_string(), "recorded"),
                        None => ("No sample at this time".into(), "gap"),
                    },
                },
            };
            result.push(Row {
                row_id: format!("series-{}-{}-{}-{index}", key.0.len(), key.0, key.1),
                label,
                text,
                quality,
                over_range: recorded
                    .and_then(|s| OverRange::from_bits(s.over_range, s.over_range_low, index))
                    .filter(|_| quality == "over-range"),
                detail: recorded
                    .map_or_else(|| series.sender_id.clone(), |s| description(ctx, frame, s)),
            });
        }
    }
    result
}
