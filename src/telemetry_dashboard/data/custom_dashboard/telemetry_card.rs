//! Telemetry cards, pinned telemetry and header pins.
use super::*;

pub(super) fn pinned_details(card: &Card, value: Option<f32>, age_ms: Option<i64>) -> String {
    let value = value
        .map(|value| format!("{value} {}", card.unit))
        .unwrap_or_else(|| "No sample".into());
    let age = age_ms
        .map(|age| format!("received {age} ms ago"))
        .unwrap_or_else(|| "waiting for telemetry".into());
    let sender = if card.sender.is_empty() {
        "any sender"
    } else {
        card.sender.as_str()
    };
    format!(
        "{}: {value}; {age}; source {} / {sender}",
        card.label, card.data_type
    )
}

#[cfg(test)]
mod pinned_size_tests {
    use super::*;
    #[test]
    fn compact_details_preserve_value_source_and_exact_age_without_reserved_digits() {
        let mut card = defaults()[0].clone();
        card.unit = "kg".into();
        card.sender = "DAQ".into();
        let value = -123_456.79_f32;
        let details = pinned_details(&card, Some(value), Some(12345));
        assert!(details.contains(&format!("{value} kg")));
        assert!(details.contains("12345 ms"));
        assert!(details.contains("DAQ"));
        let missing = pinned_details(&card, None, None);
        assert!(missing.contains("No sample"));
        assert!(missing.contains("waiting for telemetry"));
    }
}

/// Reuse Data's configured view policy without changing saved dashboard cards.
/// A Dashboard has no selected Data view: conflicting matches keep its fallback.
pub(super) fn card_minmax_policy(
    layout: &super::super::layout::DataTabLayout,
    card: &Card,
) -> bool {
    if !matches!(card.display.as_str(), "trend" | "number" | "gauge" | "bar") {
        return false;
    }
    let mut policy = None;
    let mut ambiguous = false;
    let matches = |kind: &str, sender: Option<&str>, index: usize| {
        kind == card.data_type
            && index == card.index
            && sender.is_none_or(|sender| !card.sender.is_empty() && sender == card.sender)
    };
    for tab in &layout.tabs {
        let mut visit = |sub: Option<&super::super::layout::DataSubtabSpec>| {
            let inherited = sub
                .and_then(|sub| sub.show_min_max)
                .or(tab.show_min_max)
                .unwrap_or(true);
            let mut admit = |visible: bool| {
                if policy.is_some_and(|previous| previous != visible) {
                    ambiguous = true;
                }
                policy = Some(visible);
            };
            if let Some(items) = sub
                .and_then(|sub| sub.summary_items.as_ref())
                .filter(|items| !items.is_empty())
            {
                for item in items {
                    if matches(&item.data_type, item.sender_id.as_deref(), item.index) {
                        admit(
                            item.show_min_max.unwrap_or(inherited) && item.boolean_labels.is_none(),
                        );
                    }
                }
            } else {
                let kind = sub
                    .and_then(|sub| sub.data_type.as_deref())
                    .unwrap_or(&tab.id);
                let sender = sub.and_then(|sub| sub.sender_id.as_deref());
                let channels = sub
                    .and_then(|sub| sub.channels.as_ref())
                    .unwrap_or(&tab.channels);
                if card.index < channels.len() && matches(kind, sender, card.index) {
                    let boolean = sub
                        .and_then(|sub| sub.boolean_labels.as_ref())
                        .or(tab.boolean_labels.as_ref());
                    let channel_boolean = sub
                        .and_then(|sub| sub.channel_boolean_labels.as_ref())
                        .or(tab.channel_boolean_labels.as_ref())
                        .and_then(|labels| labels.get(card.index));
                    admit(inherited && boolean.is_none() && channel_boolean.is_none());
                }
            }
        };
        if let Some(subtabs) = tab.subtabs.as_ref().filter(|subtabs| !subtabs.is_empty()) {
            for sub in subtabs {
                visit(Some(sub));
            }
        } else {
            visit(None);
        }
    }
    if ambiguous {
        card.display == "trend"
    } else {
        policy.unwrap_or(card.display == "trend")
    }
}

/// Every telemetry card of a section has no sample yet: the section says
/// "Waiting for telemetry" once instead of on each card.
pub(super) fn sources_waiting(sources: &[(String, String)]) -> bool {
    !sources.is_empty()
        && sources.iter().all(|(data_type, sender)| {
            super::super::display_filter::display_latest_row(
                data_type,
                (!sender.is_empty()).then_some(sender.as_str()),
            )
            .is_none()
        })
}

/// The section-level empty state (see `sources_waiting`).
#[component]
pub(super) fn SectionWaiting(sources: Vec<(String, String)>) -> Element {
    let _ = *super::super::TELEMETRY_RENDER_EPOCH.read();
    rsx! {
        if sources_waiting(&sources) {
            p { class: "gs-empty gs26-section-waiting", role: "status", "Waiting for telemetry" }
        }
    }
}

/// DAQ load-cell channels the HTFP live stream (`HTFP_LIVE`, sender `HTFP`)
/// also carries, with their index there (kg1000, kg50). When the DAQ channel
/// has no fresh value the card shows the HTFP's, labelled HTFP.
pub(super) fn htfp_stand_in(data_type: &str, sender: &str) -> Option<usize> {
    match (data_type, sender) {
        ("LOADCELL_WEIGHT_KG", "DAQ") => Some(0),
        ("LOADCELL_50_WEIGHT_KG", "DAQ") => Some(1),
        _ => None,
    }
}

/// The card's own channel counts as live this long after its last value.
const STAND_IN_AFTER_MS: i64 = 2_000;

#[component]
pub(super) fn TelemetryCard(
    card: Card,
    #[props(default)] thrust: bool,
    #[props(default)] aggregate: bool,
    #[props(default = false)] compact: bool,
    #[props(default)] show_min_max: bool,
    /// The telemetry cards of this card's section (data type, sender).
    #[props(default)]
    section_sources: Vec<(String, String)>,
) -> Element {
    // Share Data's ingress-driven render cadence. A per-card200ms sampler
    // delayed live values and discarded intermediate display updates.
    let _ = *super::super::TELEMETRY_RENDER_EPOCH.read();
    // Age labels still advance when no sample arrives; this clock never adds
    // trend points or fabricates telemetry.
    let _ = *super::super::HEADER_CLOCK_TICK.read();
    // As displayed: through the data group's display filter (min/max and
    // the launch capture stay raw extremes).
    let row = super::super::display_filter::display_latest_row(
        &card.data_type,
        if card.sender.is_empty() {
            None
        } else {
            Some(&card.sender)
        },
    );
    // The DAQ channel silent: the HTFP's value for the same cell, if live.
    let now_ms = super::super::current_wallclock_ms();
    let own_live = row.as_ref().is_some_and(|r| {
        now_ms.saturating_sub(r.received_timestamp_ms) <= STAND_IN_AFTER_MS
            && r.values.get(card.index).copied().flatten().is_some_and(f32::is_finite)
    });
    let stand_in = if own_live {
        None
    } else {
        htfp_stand_in(&card.data_type, &card.sender).and_then(|index| {
            let r = super::super::display_filter::display_latest_row("HTFP_LIVE", Some("HTFP"))?;
            r.values.get(index).copied().flatten().filter(|v| v.is_finite())?;
            Some((r, index))
        })
    };
    let (src_type, src_sender, src_index, row) = match stand_in {
        Some((r, index)) => ("HTFP_LIVE".to_string(), "HTFP".to_string(), index, Some(r)),
        None => (card.data_type.clone(), card.sender.clone(), card.index, row),
    };
    let age = row.as_ref().map(|r| {
        super::super::current_wallclock_ms()
            .saturating_sub(r.received_timestamp_ms)
            .max(0)
    });
    // A live over-range channel shows OVR, never a number (the value is null).
    let over_range = if aggregate {
        None
    } else {
        row.as_ref().and_then(|r| r.over_range_at(src_index))
    };
    let live_value = row
        .as_ref()
        .and_then(|r| r.values.get(src_index).copied().flatten())
        .filter(|v| v.is_finite())
        .map(|v| if thrust { v * 9.80665 } else { v });
    let _ = *super::super::FRONTEND_DATA_CLEAR_EPOCH.read();
    let mut samples = if !compact && (aggregate || card.display == "trend") {
        super::super::dashboard_trend_samples(&src_type, &src_sender, src_index, aggregate)
    } else {
        Vec::new()
    };
    if !aggregate {
        super::super::display_filter::apply_to_trend(&src_type, &mut samples);
    }
    if thrust {
        for sample in &mut samples {
            sample.value *= 9.80665;
        }
    }
    let window = if aggregate {
        super::super::dashboard_launch_window()
    } else {
        samples
            .last()
            .map(|last| (last.time.saturating_sub(60_000), last.time))
    };
    let capture = if aggregate {
        card_values::capture_stats(&samples, window)
    } else {
        None
    };
    let value = card_values::display_value(aggregate, live_value, capture);
    let text = value
        .map(|v| {
            if card.display == "state" {
                if v >= 0.5 {
                    "Open / On".into()
                } else {
                    "Closed / Off".into()
                }
            } else {
                format!("{v:.precision$} {}", card.unit, precision = card.precision)
            }
        })
        .unwrap_or_else(|| "—".into());
    let text = over_range.map_or(text, |state| state.text().to_string());
    // Reserve a stable numeric slot so changing digits do not move adjacent pins.
    // Keep full precision; unusually long values remain horizontally scrollable.
    let compact_number = value
        .map(|v| {
            if card.display == "state" {
                text.clone()
            } else {
                format!("{v:.precision$}", precision = card.precision)
            }
        })
        .unwrap_or_else(|| "—".into());
    let compact_number = over_range.map_or(compact_number, |state| state.text().to_string());
    let compact_details = match over_range {
        Some(state) => pinned_details(&card, None, age).replacen("No sample", state.title(), 1),
        None => pinned_details(&card, value, age),
    };
    let compact_stale = age.is_none_or(|age| age > 10000);
    let fraction = value
        .map(|v| ((v - card.min) / (card.max - card.min)).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let geometry = if card.display == "trend" {
        card_values::trend_geometry(&samples, window)
    } else {
        card_values::TrendGeometry::default()
    };
    let has_trend = !geometry.path.is_empty();
    let minmax = if !compact && show_min_max {
        if aggregate {
            capture.map(|stats| (stats.min, stats.max))
        } else {
            super::super::telemetry_channel_minmax(
                &src_type,
                if src_sender.is_empty() {
                    None
                } else {
                    Some(&src_sender)
                },
                src_index,
            )
            .map(|(min, max)| {
                if thrust {
                    (min * 9.80665, max * 9.80665)
                } else {
                    (min, max)
                }
            })
        }
    } else {
        None
    };
    rsx! {div { title:compact.then_some(compact_details.clone()), aria_label:compact.then_some(compact_details.clone()), tabindex:compact.then_some("0"), style: if compact { "display:inline-flex;flex-wrap:nowrap;align-items:baseline;gap:5px;flex:0 1 auto;min-width:0;max-width:100%;" } else { "" },
        strong {class:"gs26-card-label",style:if compact {"min-width:0;max-width:100%;overflow-wrap:anywhere;"}else{""},"{card.label}"}
        div {class:"gs26-card-value",style:if compact {"font-size:13px;display:inline-flex;flex-wrap:nowrap;align-items:baseline;gap:4px;min-width:0;max-width:100%;"} else {"font-size:24px;font-variant-numeric:tabular-nums;"},
            if compact {
                span {class:"gs26-pinned-number",style:if card.display == "state" {"flex:0 1 auto;min-width:0;max-inline-size:18ch;overflow-x:auto;white-space:nowrap;font-variant-numeric:tabular-nums;"} else {"flex:0 0 10ch;inline-size:10ch;min-inline-size:10ch;max-inline-size:10ch;overflow-x:auto;white-space:nowrap;font-variant-numeric:tabular-nums;"},super::super::over_range::ValueText {text:compact_number.clone()}}
                if card.display != "state" && value.is_some() {span {class:"gs26-pinned-unit",style:"flex:0 0 auto;white-space:nowrap;","{card.unit}"}}
            } else {super::super::over_range::ValueText {text:text.clone()}}
        }
        if !compact && value.is_some() && card.display=="bar" {progress {value:fraction as f64,max:1,style:"width:100%;height:20px;"}}
        if !compact && value.is_some() && card.display=="gauge" {div {role:"img","aria-label":text.clone(),style:"width:70px;height:70px;border-radius:50%;background:conic-gradient(#38bdf8 {fraction*360.0}deg,#334155 0);",div {style:"position:relative;top:12px;left:12px;width:46px;height:46px;border-radius:50%;background:#0f172a;"}}}
        if !compact && has_trend && card.display=="trend" {svg {view_box:"0 0 260 60",style:"width:100%;height:60px;",role:"img","aria-label":format!("{} {} history",card.label,if aggregate {"launch"}else{"live 60 second"}),path {d:geometry.path,fill:"none",stroke:"#38bdf8",stroke_width:"2"}
            for (index,(x,y)) in geometry.isolated.iter().enumerate() {circle {key:"point-{index}",cx:"{x}",cy:"{y}",r:"2",fill:"#38bdf8"}}
        }}
        if let Some((min,max)) = minmax {small {style:"display:block;", {format!("{} · Min {min:.precision$} · Max {max:.precision$} {}",if aggregate {"Launch capture"}else{"Data history"},card.unit,precision=card.precision)}}}
        if aggregate && !compact && !has_trend && card.display=="trend" {small {"No samples with known source time in this launch window"}}
        if aggregate && !compact {
            small {class:"gs26-card-capture-time",style:"color:#94a3b8;",
                if let Some(stats)=capture {if let Some((start,_))=window { {format!("Launch capture · last sample +{:.1}s",stats.last.time.saturating_sub(start) as f64/1000.0)} }}
                else {"Launch capture · no source-timed samples"}
            }
        } else if compact {
            if compact_stale {span {class:"gs26-pinned-stale",style:"color:#fbbf24;flex:0 0 auto;font-size:10px;",aria_label:if age.is_some(){"Stale telemetry"}else{"No telemetry"},"●"}}
        } else if age.is_some() || !sources_waiting(&section_sources) {small {class:"gs26-card-freshness",style:format!("color:{};",if age.is_none_or(|a|a>10000){"#fbbf24"}else{"#94a3b8"}),
            if let Some(ms)=age {if ms>10000 {"Stale · "} "{ms/1000}s ago" if !src_sender.is_empty() {" · {src_sender}"}}else{"Waiting for telemetry"}
        }}
    }}
}

#[component]
pub(in crate::telemetry_dashboard) fn PinnedTelemetry(
    #[props(default)] test_fire_mode: bool,
) -> Element {
    let cards = use_context::<Signal<Vec<Card>>>();
    rsx! {
        if cards.read().iter().any(|card| card.pinned) {
            div { style:"grid-column:1 / -1;grid-row:5;display:flex;flex-wrap:wrap;justify-content:flex-start;align-items:start;text-align:left;gap:6px 14px;padding:6px 0;font-size:12px;min-width:0;max-width:100%;",
                "aria-label":"Pinned telemetry",
                for (index, card) in cards.read().iter().enumerate().filter(|(_,card)|card.pinned) {
                    TelemetryCard {key:"pinned-{index}", card:display_card(card.clone(),test_fire_mode), compact:true, thrust:test_fire_mode && card.data_type=="LOADCELL_WEIGHT_KG"}
                }
            }
        }
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn HeaderPinSettings() -> Element {
    let mut cards = use_context::<Signal<Vec<Card>>>();
    let snapshot = cards.read().clone();
    let count = snapshot.iter().filter(|card| card.pinned).count();
    rsx! {section {
        h3 {style:"display:flex;align-items:center;gap:2px;font-size:15px;",
            span {"Pin telemetry to the top bar ({count}/8)"}
            super::super::info_modal::InfoButton { title: "Pinned telemetry".to_string(), body: "Pinned values stay visible beside the clock and status as you switch pages. Set their sources and formatting with ✎ in Layout → Arrange dashboard.".to_string() }
        }
        div {style:"display:flex;gap:8px 16px;flex-wrap:wrap;",
            for (index, card) in snapshot.iter().enumerate().filter(|(_,card)|pinnable(card)) {
                label {
                    input {r#type:"checkbox",checked:card.pinned,disabled:!card.pinned && count>=8,
                        onchange:move |event:Event<FormData>|{let mut all=cards.read().clone();all[index].pinned=event.checked();if valid(&all){save(&all);cards.set(all);}}
                    }
                    " {card.label}"
                }
            }
        }
    }}
}

#[cfg(test)]
mod stand_in_tests {
    #[test]
    fn htfp_stands_in_for_the_daq_load_cells_only() {
        assert_eq!(super::htfp_stand_in("LOADCELL_WEIGHT_KG", "DAQ"), Some(0));
        assert_eq!(super::htfp_stand_in("LOADCELL_50_WEIGHT_KG", "DAQ"), Some(1));
        assert_eq!(super::htfp_stand_in("LOADCELL_WEIGHT_KG", "HTFP"), None);
        assert_eq!(super::htfp_stand_in("OX_TANK_PRESSURE", "VB"), None);
    }
}
