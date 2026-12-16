//! Read-only panes evaluated on the recording's own timeline.
mod graphs;
mod readings;
use super::super::{
    diagrams,
    saved_replay::{Frame, ReplayContext},
};
use crate::telemetry_dashboard::app_shell_theme;
use dioxus::prelude::*;
use serde_json::Value;
use std::collections::BTreeMap;

type Labels = BTreeMap<String, (String, Vec<String>)>;

/// A different HITL view selects a drawing. The archived samples and mode remain the same.
fn drawing(ctx: &ReplayContext, profile: &str, at: i64) -> (String, bool) {
    let span = ctx
        .mode_timeline
        .iter()
        .enumerate()
        .filter(|(_, span)| span.from_ms <= at)
        .max_by_key(|(i, span)| (span.from_ms, *i))
        .map(|(_, span)| span);
    let recorded = span
        .filter(|s| !s.mode.trim().is_empty())
        .map_or(ctx.recorded_mode.as_str(), |s| s.mode.as_str());
    let mode = if ctx.hitl && ctx.view_ids().iter().any(|p| p == profile) {
        profile
    } else {
        recorded
    };
    let preferred = match mode {
        "normal" | "flight" => "flight",
        "integrated_ground_test" => "ground_test",
        other => other,
    };
    let igt = span.map_or(
        ctx.mode_timeline.is_empty()
            && ctx.mode_source != "inferred"
            && ctx.recorded_mode == "integrated_ground_test",
        |s| s.igt_active,
    );
    (preferred.to_string(), igt)
}

#[component]
pub(super) fn Observations(
    view: super::View,
    context: ReplayContext,
    profile: String,
    frame: Frame,
    labels: BTreeMap<String, (String, Vec<String>)>,
    overlay: Value,
) -> Element {
    let (preferred, igt) = drawing(&context, &profile, frame.at_ms);
    let body = match view {
        super::View::Overview => {
            let catalog = diagrams::saved_catalog(&context);
            rsx! {
                for (diagram_key, _) in crate::telemetry_dashboard::list_keys::keyed([&preferred], |id|format!("{}-{id}",context.recording)) {
                    diagrams::Panel {key:"{diagram_key}",catalog:catalog.clone(),frame:frame.clone(),theme:app_shell_theme(),igt,preferred:preferred.clone()}
                }
            }
        }
        super::View::Sensors | super::View::Valves => {
            let valves = matches!(view, super::View::Valves);
            let catalog = diagrams::saved_catalog(&context);
            let rows = readings::rows(
                &context, &profile, &frame, &labels, &catalog, &preferred, igt, valves,
            );
            rsx! {
                if rows.is_empty() {
                    p {class:"gs-empty",role:"status",
                        if valves {"No recorded valve labels are available."} else {"No recorded sensor labels are available."}
                    }
                } else {
                    if rows.iter().any(|r|r.row_id.starts_with("layout-")) {
                        small {class:"gs26-replay-layout-origin","{catalog.origin}"}
                    }
                    dl {class:"gs26-replay-observation-values",
                        for (sample_key, row) in crate::telemetry_dashboard::list_keys::keyed(rows, |row|row.row_id.clone()) {
                            div {key:"{sample_key}","data-replay-reading-state":row.quality,
                                dt {"{row.label}"}
                                dd {span {class:if valves {
                                    if row.quality=="recorded" {"gs-badge gs-badge--info"} else {"gs-badge gs-badge--warn"}
                                } else if row.quality=="over-range" {"gs-ovr"} else {""},
                                title:row.over_range.map(|o|o.title()),"{row.text}"}
                                    if !row.detail.is_empty() {small {"{row.detail}"}}
                                }
                            }
                        }
                    }
                }
            }
        }
        super::View::Graphs => rsx! { graphs::RecordedGraphs {
            overlay, start_ms:context.start_ms, end_ms:context.end_ms, at_ms:frame.at_ms
        } },
        _ => return rsx! {},
    };
    let kind = match view {
        super::View::Overview => "overview",
        super::View::Sensors => "sensors",
        super::View::Valves => "valves",
        _ => "graphs",
    };
    rsx! {
        section {class:"gs26-replay-observations","data-replay-observations":kind,
            style { {include_str!("observations/panes.css")} }
            {body}
        }
    }
}

#[cfg(test)]
mod tests;
