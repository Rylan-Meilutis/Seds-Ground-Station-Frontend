//! Read-only panes evaluated on the recording's own timeline.
mod graphs;
mod readings;
use super::super::{
    diagrams,
    saved_replay::{Frame, ReplayContext},
};
use crate::telemetry_dashboard::app_shell_theme;
use dioxus::prelude::*;
pub(super) use graphs::has_recorded_graphs;
use serde_json::Value;
use std::collections::BTreeMap;

type Labels = BTreeMap<String, (String, Vec<String>)>;

fn known_mode(mode: &str) -> Option<&str> {
    let mode = mode.trim();
    (!mode.is_empty() && mode != "unknown").then_some(mode)
}

pub(super) fn recorded_mode_at(ctx: &ReplayContext, at: i64) -> (Option<&str>, bool) {
    if ctx.mode_timeline.is_empty() {
        if ctx.mode_source == "inferred" {
            return (None, false);
        }
        let mode = known_mode(&ctx.recorded_mode);
        return (mode, mode == Some("integrated_ground_test"));
    }
    ctx.mode_timeline
        .iter()
        .enumerate()
        .filter(|(_, span)| span.from_ms <= at)
        .max_by_key(|(i, span)| (span.from_ms, *i))
        .map_or((None, false), |(_, span)| {
            (known_mode(&span.mode), span.igt_active)
        })
}

fn drawing_id(mode: &str) -> &str {
    match mode {
        "normal" | "flight" => "flight",
        "integrated_ground_test" => "ground_test",
        other => other,
    }
}

fn saved_drawings(ctx: &ReplayContext) -> Option<&diagrams::Catalog> {
    // A portable file can attach its saved outline to an app template. Its
    // outline stays with the file, but the template follows the recorded mode.
    ctx.diagram_catalog
        .as_ref()
        .filter(|c| c.origin != diagrams::Catalog::APP_TEMPLATE)
}

fn catalog_at(ctx: &ReplayContext, mode: Option<&str>) -> diagrams::Catalog {
    if let Some(catalog) = saved_drawings(ctx) {
        return catalog.clone();
    }
    if let Some(cached) = ctx.diagram_catalog.as_ref()
        && !cached.views.is_empty()
        && mode == Some(ctx.recorded_mode.as_str())
    {
        return cached.clone();
    }
    let mut template = mode
        .map(diagrams::Catalog::app_template)
        .unwrap_or_default();
    template.geometry = ctx
        .diagram_catalog
        .as_ref()
        .and_then(|c| c.geometry.clone());
    template
}

pub(super) fn has_drawings(ctx: &ReplayContext) -> bool {
    if let Some(catalog) = saved_drawings(ctx) {
        return !catalog.views.is_empty();
    }
    let start = ctx.start_ms.unwrap_or(i64::MIN);
    let end = ctx.end_ms.unwrap_or(i64::MAX);
    if !catalog_at(ctx, recorded_mode_at(ctx, start).0)
        .views
        .is_empty()
    {
        return true;
    }
    // Only modes active within the recording can supply a template. Equal
    // timestamps resolve to the last archived span, as they do during a seek.
    let modes: BTreeMap<_, _> = ctx
        .mode_timeline
        .iter()
        .filter(|span| start < span.from_ms && span.from_ms <= end)
        .map(|span| (span.from_ms, known_mode(&span.mode)))
        .collect();
    modes
        .values()
        .any(|&mode| !catalog_at(ctx, mode).views.is_empty())
}

pub(super) fn supports_alternate_drawing(ctx: &ReplayContext) -> bool {
    ctx.hitl
        && saved_drawings(ctx).is_none()
        && ctx
            .view_ids()
            .iter()
            .any(|id| !diagrams::Catalog::app_template(id).views.is_empty())
}

/// Resolve the Overview drawing independently from the origin of any sample.
pub(super) fn drawing_choice<'a>(
    ctx: &'a ReplayContext,
    at: i64,
    explicit: &'a str,
) -> Option<&'a str> {
    let recorded = recorded_mode_at(ctx, at).0;
    if !ctx.hitl {
        return recorded;
    }
    let choices = ctx.view_ids();
    let offered = |id: &str| !id.is_empty() && choices.iter().any(|v| v == id);
    if offered(explicit) {
        Some(explicit)
    } else if (recorded.is_none() || (recorded == Some("hitl") && !offered("hitl")))
        && offered(&ctx.default_view)
    {
        Some(ctx.default_view.as_str())
    } else {
        recorded
    }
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
    let (recorded, igt) = recorded_mode_at(&context, frame.at_ms);
    let body = match view {
        super::View::Overview => {
            let chosen = drawing_choice(&context, frame.at_ms, &profile);
            let preferred = drawing_id(chosen.unwrap_or_default()).to_owned();
            let catalog = catalog_at(&context, chosen);
            rsx! {
                for (diagram_key, _) in crate::telemetry_dashboard::list_keys::keyed([&preferred], |id|format!("{}-{id}",context.recording)) {
                    diagrams::Panel {key:"{diagram_key}",catalog:catalog.clone(),frame:frame.clone(),theme:app_shell_theme(),igt,preferred:preferred.clone()}
                }
            }
        }
        super::View::Sensors | super::View::Valves => {
            let valves = matches!(view, super::View::Valves);
            let catalog = catalog_at(&context, recorded);
            let rows = readings::rows(
                &context,
                &frame,
                &labels,
                &catalog,
                drawing_id(recorded.unwrap_or_default()),
                igt,
                valves,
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
            {body}
        }
    }
}

#[cfg(test)]
mod tests;
