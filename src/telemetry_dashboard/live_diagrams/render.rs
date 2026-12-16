//! SVG rendering of a topology and its derived state. The element tree is
//! built once per topology; each element reads its own signal
//! (`shown.rs`), so an update re-renders only the elements whose shown value
//! changed and touches only their text and attributes. Flow animation is a
//! CSS dash animation, not a JS loop; it pauses while the page is hidden and
//! stops under `prefers-reduced-motion`.
use super::derive::{EdgeState, Flow, Link, ValveState, format_age, visible};
use super::place::{self, EdgePlace, Layout, Line, NodePlace, ReadingPlace, Slot, ValvePlace};
use super::shown::{EdgeShown, LiveStore, NodeShown, ReadingShown, ValveShown};
use super::topology::{
    Anchor, Edge, EdgeKind, FrameVehicle, Node, NodeKind, Reading, Topology, Valve, ValveKind,
};
use crate::telemetry_dashboard::layout::ThemeConfig;
use crate::telemetry_dashboard::vehicle_geometry::{Geometry, current, vertical};
use dioxus::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Fluid colours: the first three categorical slots of the dashboard's
/// validated palette (CVD-separated as a set, both modes); gas lines are
/// also dashed so colour is never the only cue.
const FLUID_LIGHT: [&str; 3] = ["#2a78d6", "#eb6834", "#1baf7a"];
const FLUID_DARK: [&str; 3] = ["#3987e5", "#d95926", "#199e70"];
const GOOD: &str = "#0ca30c";
const WARNING: &str = "#fab219";
const CRITICAL: &str = "#d03b3b";

pub(crate) const CSS: &str = r#"
/* The same read-only drawing in a recorded session. */
.gs26-recorded-diagram { min-width:0; max-width:100%; overflow-wrap:anywhere; padding:var(--gs-space-2); }
.gs26-recorded-diagram p { margin:var(--gs-space-1) 0 var(--gs-space-2); }
.gs26-recorded-art { max-width:100%; overflow:auto; }
.gs26-recorded-art svg.gs26-pid { display:block; width:100%; max-width:var(--pid-view-width); height:auto; }
/* Larger type needs extra space around the reading's two fixed SVG baselines. */
.gs26-recorded-art .pid-reading-label { transform:translateY(min(0px, calc(11px - 1em))); }
.gs26-recorded-art .pid-reading-value { transform:translateY(calc(max(0px, 1em - 17px) + .2em)); }
.gs26-recorded-values { display:grid; grid-template-columns:repeat(auto-fit,minmax(min(100%,13rem),1fr)); gap:var(--gs-space-2) var(--gs-space-4); margin:var(--gs-space-2) 0 0; }
.gs26-recorded-values dd { margin:0; font-variant-numeric:tabular-nums; font-weight:600; }
.gs26-recorded-values dt { font-size:var(--gs-text-sm); }

.gs26-pid { width:100%; height:auto; max-height:100%; display:block; font-family:inherit; user-select:none; }
.gs26-pid text { fill:var(--pid-text); }
.gs26-pid .pid-frame { fill:none; stroke:var(--pid-border); stroke-dasharray:6 6; }
.gs26-pid .pid-vehicle-body { fill:var(--pid-surface-alt); stroke:var(--pid-text); stroke-width:1.2; stroke-linejoin:round; }
.gs26-pid .pid-vehicle-fins { fill:var(--pid-border-strong); stroke:var(--pid-text); stroke-width:1; stroke-linejoin:round; }
.gs26-pid .pid-vehicle-section { fill:none; stroke:var(--pid-muted); stroke-width:.8; }
.gs26-pid .pid-vehicle-section.highlight { fill:var(--pid-fluid-1); fill-opacity:.55; stroke:var(--pid-text); stroke-width:1.2; }
.gs26-pid .pid-vehicle-separation { stroke:var(--pid-warning-text); stroke-width:1.5; stroke-dasharray:3 2; }
.gs26-pid .pid-frame-label { font-size:13px; fill:var(--pid-muted); letter-spacing:.04em; text-transform:uppercase; }
.gs26-pid .pid-edge { fill:none; stroke-width:6; stroke-linecap:round; stroke-linejoin:round; transition:stroke .3s, opacity .3s; }
.gs26-pid .pid-edge.flow-blocked { opacity:.28; }
.gs26-pid .pid-edge.flow-unknown { stroke:var(--pid-muted) !important; stroke-dasharray:3 9; opacity:.7; }
.gs26-pid .pid-edge.dashed { stroke-dasharray:12 6; }
.gs26-pid .pid-flow { fill:none; stroke-width:3; stroke-linecap:round; stroke:var(--pid-surface); stroke-dasharray:4 18; opacity:0; }
.gs26-pid .pid-flow.on { opacity:.95; animation:gs26-pid-flow 0.9s steps(22) infinite; }
/* steps(22): one view-box unit per step (24 and 16 steps a second), which
   looks the same as linear but repaints a fraction of the frames. */
@keyframes gs26-pid-flow { to { stroke-dashoffset:-22; } }
.gs26-pid .pid-link { fill:none; stroke-width:3; stroke-linecap:round; stroke-linejoin:round; }
.gs26-pid .pid-link.link-up { stroke:var(--pid-text); }
.gs26-pid .pid-link.link-down { stroke:var(--pid-critical); stroke-dasharray:2 8; }
.gs26-pid .pid-link.link-unknown { stroke:var(--pid-muted); stroke-dasharray:2 8; opacity:.6; }
.gs26-pid .pid-link.kind-can { stroke-width:5; }
.gs26-pid .pid-link.kind-radio.link-up { stroke-dasharray:14 6; }
.gs26-pid .pid-link.kind-mechanical { stroke:var(--pid-muted); stroke-width:8; stroke-dasharray:none; opacity:.55; }
.gs26-pid .pid-link-flow { fill:none; stroke-width:3; stroke:var(--pid-good); stroke-dasharray:3 21; opacity:0; }
.gs26-pid .pid-link-flow.on { opacity:.9; animation:gs26-pid-flow 1.4s steps(22) infinite; }
.gs26-pid .pid-edge-label { font-size:11px; fill:var(--pid-muted); }
.gs26-pid .pid-node rect, .gs26-pid .pid-node ellipse, .gs26-pid .pid-node path, .gs26-pid .pid-node circle { fill:var(--pid-surface-alt); stroke:var(--pid-border-strong); stroke-width:2; }
.gs26-pid .pid-node.online-up > .pid-shape { stroke:var(--pid-good); }
.gs26-pid .pid-node.online-down > .pid-shape { stroke:var(--pid-critical); stroke-dasharray:6 4; }
.gs26-pid .pid-node.online-unknown > .pid-shape { stroke:var(--pid-muted); stroke-dasharray:3 5; }
.gs26-pid .pid-node .pid-level { fill:var(--pid-fluid-1); stroke:none; opacity:.55; }
.gs26-pid .pid-node.kind-bus .pid-shape { fill:var(--pid-text); stroke:none; }
.gs26-pid .pid-node.kind-atmosphere .pid-shape { fill:none; stroke-dasharray:4 4; }
.gs26-pid .pid-node.kind-junction .pid-shape { fill:var(--pid-text); stroke:none; }
.gs26-pid .pid-node-label { font-size:14px; font-weight:600; }
.gs26-pid .pid-node-sub { font-size:11px; fill:var(--pid-muted); }
.gs26-pid .pid-node-age { font-size:11px; fill:var(--pid-critical); }
.gs26-pid .pid-valve .pid-body { stroke-width:2.5; stroke:var(--pid-text); fill:var(--pid-surface); transition:fill .25s; }
.gs26-pid .pid-valve.state-open .pid-body { fill:var(--pid-good); stroke:var(--pid-good); }
.gs26-pid .pid-valve.state-closed .pid-body { fill:var(--pid-surface); stroke:var(--pid-text); }
.gs26-pid .pid-valve.state-pending .pid-body { fill:none; stroke:var(--pid-warning); stroke-dasharray:4 3; animation:gs26-pid-pulse 1s ease-in-out infinite; }
.gs26-pid .pid-valve.state-stale .pid-body, .gs26-pid .pid-valve.state-unknown .pid-body { fill:none; stroke:var(--pid-muted); stroke-dasharray:2 3; }
.gs26-pid .pid-valve.state-manual .pid-body { fill:none; stroke:var(--pid-muted); }
@keyframes gs26-pid-pulse { 50% { opacity:.35; } }
.gs26-pid .pid-valve-label { font-size:12px; font-weight:600; }
.gs26-pid .pid-valve-state { font-size:11px; font-weight:700; letter-spacing:.03em; }
.gs26-pid .pid-valve.state-open .pid-valve-state { fill:var(--pid-good); }
.gs26-pid .pid-valve.state-pending .pid-valve-state { fill:var(--pid-warning-text); }
.gs26-pid .pid-valve.state-stale .pid-valve-state, .gs26-pid .pid-valve.state-unknown .pid-valve-state, .gs26-pid .pid-valve.state-manual .pid-valve-state { fill:var(--pid-muted); font-weight:500; }
.gs26-pid .pid-reading-label { font-size:11px; fill:var(--pid-muted); }
.gs26-pid .pid-reading-value { font-size:17px; font-weight:650; font-variant-numeric:tabular-nums; }
.gs26-pid .pid-reading.stale .pid-reading-value, .gs26-pid .pid-reading.missing .pid-reading-value { fill:var(--pid-muted); font-weight:500; }
.gs26-pid .pid-reading.warn .pid-reading-value { fill:var(--pid-warning-text); }
.gs26-pid .pid-reading.lost .pid-reading-value { fill:var(--pid-critical); }
.gs26-pid .pid-reading.assumed .pid-reading-value { font-style:italic; }
.gs26-pid .pid-reading.over-range .pid-reading-value { fill:var(--pid-critical); font-weight:800; }
.gs26-pid-wrap[data-program=true] .gs26-pid .pid-reading-value { font-size:21px; }
.gs26-pid-wrap[data-program=true] .gs26-pid .pid-node-label { font-size:16px; }
/* Hidden page: nothing animates (the browser would still restyle every frame). */
.gs26-pid[data-paused=true] * { animation-play-state:paused !important; }
@media (prefers-reduced-motion: reduce) {
  .gs26-pid .pid-flow.on, .gs26-pid .pid-link-flow.on, .gs26-pid .pid-valve.state-pending .pid-body { animation:none; }
}
"#;

fn hex_luminance(color: &str) -> Option<f32> {
    let hex = color.trim().strip_prefix('#')?;
    let (r, g, b) = match hex.len() {
        6 | 8 => (
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
        ),
        3 => {
            let d = |i: usize| u8::from_str_radix(&hex[i..i + 1], 16).ok().map(|v| v * 17);
            (d(0)?, d(1)?, d(2)?)
        }
        _ => return None,
    };
    Some((0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0)
}

/// Light themes get the light-surface fluid steps; dark themes the dark ones.
pub(crate) fn theme_is_light(theme: &ThemeConfig) -> bool {
    hex_luminance(&theme.app_background)
        .or_else(|| hex_luminance(&theme.panel_background))
        .is_some_and(|l| l > 0.5)
}

pub(crate) fn theme_vars(theme: &ThemeConfig) -> String {
    let fluids = if theme_is_light(theme) {
        FLUID_LIGHT
    } else {
        FLUID_DARK
    };
    let warning_text = if theme_is_light(theme) {
        "#9a6700"
    } else {
        WARNING
    };
    format!(
        "--pid-surface:{};--pid-surface-alt:{};--pid-text:{};--pid-muted:{};--pid-border:{};--pid-border-strong:{};\
         --pid-fluid-1:{};--pid-fluid-2:{};--pid-fluid-3:{};--pid-good:{GOOD};--pid-warning:{WARNING};--pid-warning-text:{warning_text};--pid-critical:{CRITICAL};",
        theme.panel_background,
        theme.panel_background_alt,
        theme.text_primary,
        theme.text_muted,
        theme.border,
        theme.border_strong,
        fluids[0],
        fluids[1],
        fluids[2],
    )
}

fn points(points: &[[f32; 2]]) -> String {
    points
        .iter()
        .map(|[x, y]| format!("{x},{y}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn anchor_attr(anchor: Anchor) -> &'static str {
    match anchor {
        Anchor::Start => "start",
        Anchor::Middle => "middle",
        Anchor::End => "end",
    }
}

/// The inline size of a text drawn at another size than its class's.
fn size_style(size: f32, base: f32) -> String {
    if (size - base).abs() > 0.01 {
        format!("font-size:{size:.1}px;")
    } else {
        String::new()
    }
}

/// One placed line of fixed text (`place.rs`).
fn line_text(line: &Line, program: bool, inside: Option<&str>) -> Element {
    rsx! {
        text { class: line.style.class(), x: "{line.x}", y: "{line.y}", text_anchor: anchor_attr(line.anchor),
            style: size_style(line.size, line.style.size(program)), "data-inside": inside.map(str::to_string),
            "{line.text}"
        }
    }
}

/// Changing text in its reserved slot: always `slot.lines` text elements
/// (unused ones empty), so a longer text never adds or removes elements.
fn slot_text(slot: &Slot, text: &str, program: bool, class: &str) -> (Element, bool) {
    let fitted = place::fit(text, slot);
    let style = size_style(fitted.size, slot.style.size(program));
    let step = slot.step() * fitted.size / slot.size;
    let anchor = anchor_attr(slot.anchor);
    let lines: Vec<String> = (0..slot.lines.max(1))
        .map(|i| fitted.lines.get(i).cloned().unwrap_or_default())
        .collect();
    let element = rsx! {
        for (i, line) in lines.into_iter().enumerate() {
            text { key: "{i}", class: "{class}", x: "{slot.x}", y: "{slot.y + step * i as f32}", text_anchor: anchor,
                style: style.clone(), "data-slot": "{slot.w:.1}", "{line}" }
        }
    };
    (element, fitted.cut)
}

fn fluid_label(topology: &Topology, id: &str) -> String {
    topology
        .fluids
        .iter()
        .find(|f| f.id == id)
        .map(|f| f.label.clone())
        .unwrap_or_else(|| id.to_string())
}

pub(crate) fn edge_title(topology: &Topology, edge: &Edge, state: Option<&EdgeState>) -> String {
    let Some(state) = state else {
        return edge.id.clone();
    };
    if edge.kind != EdgeKind::Pipe {
        let link = match state.link {
            Some(Link::Up) => "up".to_string(),
            Some(Link::Down) => match state.link_age_ms {
                Some(age) => format!("down (last heard {} ago)", format_age(age)),
                None => "down".into(),
            },
            _ => "unknown".into(),
        };
        return format!(
            "{}: {link}",
            edge.label
                .clone()
                .unwrap_or_else(|| edge.id.replace('_', " "))
        );
    }
    let fluids = state
        .fluids
        .iter()
        .map(|f| fluid_label(topology, f))
        .collect::<Vec<_>>()
        .join(" + ");
    let dp = state
        .dp_psi
        .map(|dp| format!(", Δp {dp:.0} psi"))
        .unwrap_or_default();
    match state.flow {
        Flow::Flowing => format!("{fluids} flowing{dp}"),
        Flow::Static => format!("Open path, no pressure difference{dp}"),
        Flow::Blocked => "No flow: a valve on this path is closed".into(),
        Flow::Unknown => {
            "Flow unknown: a valve or pressure on this path is stale or not reported".into()
        }
    }
}

/// An edge: its geometry (as placed, `place.rs`) is fixed; only classes,
/// colours and the title follow `shown`.
#[component]
fn EdgeView(edge: Edge, place: EdgePlace, program: bool, shown: Signal<EdgeShown>) -> Element {
    let pts = points(&place.points);
    match &*shown.read() {
        EdgeShown::Link {
            css,
            animate,
            title,
        } => {
            let kind = format!("{:?}", edge.kind).to_lowercase();
            rsx! {
                g { class: "pid-edge-group", "data-edge": edge.id.clone(),
                    title { "{title}" }
                    polyline { class: "pid-link kind-{kind} {css}", points: pts.clone() }
                    polyline { class: if *animate { "pid-link-flow on" } else { "pid-link-flow" }, points: pts }
                    if let Some(label) = place.label.as_ref() {
                        {line_text(label, program, None)}
                    }
                }
            }
        }
        EdgeShown::Pipe {
            flow,
            stroke,
            dashed,
            second,
            title,
        } => rsx! {
            g { class: "pid-edge-group", "data-edge": edge.id.clone(), "data-flow": flow.css(),
                title { "{title}" }
                polyline {
                    class: format!("pid-edge flow-{}{}", flow.css(), if *dashed { " dashed" } else { "" }),
                    style: "stroke:{stroke};",
                    points: pts.clone(),
                    marker_end: "url(#pid-arrow)",
                }
                if let Some(second) = second {
                    polyline { class: "pid-edge dashed", style: "stroke:{second};stroke-width:3;", points: pts.clone() }
                }
                polyline { class: if *flow == Flow::Flowing { "pid-flow on" } else { "pid-flow" }, points: pts }
            }
        },
    }
}

fn node_shape(node: &Node) -> Element {
    let (x, y, w, h) = (node.x, node.y, node.w, node.h);
    match node.kind {
        NodeKind::Bottle => {
            rsx! { rect { class: "pid-shape", x: "{x}", y: "{y}", width: "{w}", height: "{h}", rx: "{w / 2.6}" } }
        }
        NodeKind::Tank => {
            rsx! { rect { class: "pid-shape", x: "{x}", y: "{y}", width: "{w}", height: "{h}", rx: "{(w / 2.0).min(40.0)}" } }
        }
        NodeKind::Regulator => rsx! {
            circle { class: "pid-shape", cx: "{x + w / 2.0}", cy: "{y + h / 2.0}", r: "{h / 2.0}" }
            path { d: "M{x + w / 2.0 - h / 3.0} {y + h - 6.0} L{x + w / 2.0 + h / 3.0} {y + 6.0}", style: "fill:none;" }
        },
        NodeKind::Junction => {
            rsx! { circle { class: "pid-shape", cx: "{x + w / 2.0}", cy: "{y + h / 2.0}", r: "{w / 2.0}" } }
        }
        NodeKind::Chamber => rsx! {
            path { class: "pid-shape",
                d: "M{x} {y} L{x + w * 0.62} {y} L{x + w * 0.74} {y + h * 0.36} L{x + w} {y + h * 0.06} L{x + w} {y + h * 0.94} L{x + w * 0.74} {y + h * 0.64} L{x + w * 0.62} {y + h} L{x} {y + h} Z" }
        },
        NodeKind::Atmosphere => {
            rsx! { ellipse { class: "pid-shape", cx: "{x + w / 2.0}", cy: "{y + h / 2.0}", rx: "{w / 2.0}", ry: "{h / 2.0}" } }
        }
        NodeKind::Bus => {
            rsx! { rect { class: "pid-shape", x: "{x}", y: "{y}", width: "{w}", height: "{h}", rx: "{h / 2.0}" } }
        }
        NodeKind::LoadCell => rsx! {
            rect { class: "pid-shape", x: "{x}", y: "{y}", width: "{w}", height: "{h}", rx: "4" }
        },
        _ => {
            rsx! { rect { class: "pid-shape", x: "{x}", y: "{y}", width: "{w}", height: "{h}", rx: "8" } }
        }
    }
}

#[component]
fn NodeView(node: Node, place: NodePlace, program: bool, shown: Signal<NodeShown>) -> Element {
    let shown = shown.read();
    let kind = format!("{:?}", node.kind).to_lowercase();
    let level = shown.level_tenths.map(|t| t as f32 / 10.0);
    let (x, y, w, h) = (node.x, node.y, node.w, node.h);
    let title = match &place.full {
        Some(full) => format!("{} ({full})", shown.title),
        None => shown.title.clone(),
    };
    // Text inside the outline is marked for the overlap check.
    let own =
        (!matches!(node.kind, NodeKind::Regulator | NodeKind::Bus)).then_some(node.id.as_str());
    let status = match (&place.status, &shown.status) {
        (Some(slot), Some(text)) => Some(slot_text(slot, text, program, "pid-node-age").0),
        (Some(slot), None) => Some(slot_text(slot, "", program, "pid-node-age").0),
        _ => None,
    };
    rsx! {
        g { class: "pid-node kind-{kind}{shown.online_css}", "data-node": node.id.clone(),
            title { "{title}" }
            {node_shape(&node)}
            if let Some(level) = level {
                rect { class: "pid-level", x: "{x + 4.0}", y: "{y + h - 4.0 - (h - 8.0) * level / 100.0}", width: "{w - 8.0}",
                    height: "{(h - 8.0) * level / 100.0}", rx: "6" }
            }
            if let Some([x1, y1, x2, y2]) = place.decor {
                path { class: "pid-decor", d: "M{x1} {y1} L{x2} {y2}", style: "fill:none;stroke-dasharray:3 3;" }
            }
            for line in place.lines.iter() {
                {line_text(line, program, own)}
            }
            {status}
        }
    }
}

pub(crate) fn valve_state_text(valve: &Valve, state: ValveState) -> String {
    let open = valve.open_text.clone().unwrap_or_else(|| "OPEN".into());
    let closed = valve.closed_text.clone().unwrap_or_else(|| "CLOSED".into());
    let word = |on: bool| if on { open.clone() } else { closed.clone() };
    match state {
        ValveState::Open => word(true),
        ValveState::Closed => word(false),
        ValveState::Pending { to_open, .. } if valve.kind == ValveKind::Qd && !to_open => {
            "RETRACTING / pending".into()
        }
        ValveState::Pending { to_open, .. } => format!("→ {} (pending)", word(to_open)),
        ValveState::Stale { was_open, age_ms } => format!(
            "stale {} (was {})",
            format_age(age_ms),
            word(was_open).to_lowercase()
        ),
        ValveState::Unknown => "unknown".into(),
        ValveState::Manual => "not monitored".into(),
    }
}

#[component]
fn ValveView(valve: Valve, place: ValvePlace, program: bool, shown: Signal<ValveShown>) -> Element {
    let shown = shown.read();
    let (x, y) = (valve.x, valve.y);
    let s = 13.0_f32;
    // Bow-tie: two triangles meeting at the centre, along the pipe.
    let body = if valve.vertical {
        format!(
            "M{} {} L{} {} L{x} {y} Z M{} {} L{} {} L{x} {y} Z",
            x - s,
            y - s,
            x + s,
            y - s,
            x - s,
            y + s,
            x + s,
            y + s
        )
    } else {
        format!(
            "M{} {} L{} {} L{x} {y} Z M{} {} L{} {} L{x} {y} Z",
            x - s,
            y - s,
            x - s,
            y + s,
            x + s,
            y - s,
            x + s,
            y + s
        )
    };
    let text = &shown.text;
    let (state, _) = slot_text(&place.state, text, program, "pid-valve-state");
    rsx! {
        g { class: "pid-valve state-{shown.css}", "data-valve": valve.id.clone(), role: "img",
            "aria-label": format!("{}: {text}", valve.label),
            title { "{valve.label}: {text}" }
            path { class: "pid-body", d: body }
            {line_text(&place.actuator, program, None)}
            for line in place.label.iter() {
                {line_text(line, program, None)}
            }
            {state}
        }
    }
}

#[component]
fn ReadingView(
    reading: Reading,
    place: ReadingPlace,
    program: bool,
    shown: Signal<Option<ReadingShown>>,
) -> Element {
    let shown = shown.read();
    let Some(shown) = shown.as_ref() else {
        return rsx! {};
    };
    let (value, cut) = slot_text(&place.value, &shown.value, program, "pid-reading-value");
    // Shortened text, an over-range reading: the whole story in the tooltip.
    let title = [
        place.full.as_ref().map(|full| full.clone()),
        cut.then(|| shown.value.clone()),
        shown.over_title.map(str::to_string),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    rsx! {
        g { class: shown.class.clone(), "data-reading": reading.id.clone(),
            if !title.is_empty() { title { {title.join(": ")} } }
            {line_text(&place.label, program, None)}
            {value}
        }
    }
}

/// The station's vehicle in a frame, true to scale (vehicle_geometry.rs).
#[component]
fn VehicleView(frame: String, vehicle: FrameVehicle, geometry: Geometry) -> Element {
    let v = &vehicle;
    let s = vertical(
        &geometry,
        f64::from(v.x),
        f64::from(v.y),
        f64::from(v.w),
        f64::from(v.h),
    );
    let name = if geometry.source.rocket.is_empty() {
        "Generic rocket (the station sent no vehicle)".to_string()
    } else {
        geometry.source.rocket.clone()
    };
    let length_ft = geometry.length_m / 0.3048;
    let diameter_in = geometry.diameter_m / 0.0254;
    rsx! {
        g { class: "pid-vehicle", "data-vehicle": frame, "data-vehicle-source": geometry.source.kind.clone(),
            title { "{name}: {geometry.length_m:.2} m ({length_ft:.1} ft) by {geometry.diameter_m * 1000.0:.0} mm ({diameter_in:.1} in), to scale" }
            path { class: "pid-vehicle-fins", d: s.fins }
            path { class: "pid-vehicle-body", d: s.body }
            for (i, (role, label, d)) in s.sections.into_iter().enumerate() {
                path { key: "{i}", class: if v.highlight.contains(&role) { "pid-vehicle-section highlight" } else { "pid-vehicle-section" },
                    "data-role": role, d: d, title { "{label}" } }
            }
            for (i, [x1, y1, x2, y2]) in s.separations.into_iter().enumerate() {
                line { key: "sep{i}", class: "pid-vehicle-separation", x1: "{x1:.1}", y1: "{y1:.1}", x2: "{x2:.1}", y2: "{y2:.1}" }
            }
        }
    }
}

/// Outside full screen and broadcast size the diagram is never drawn below
/// this scale while it can fit the panel's width: a node label (14 view-box
/// units) stays at about 12 px and a value (17) at 14 px. Taller than the
/// panel, it scrolls.
pub(crate) const READABLE_SCALE: f32 = 0.85;

/// Full screen fits the whole diagram to the screen, down to this scale (the
/// smallest text, 11 view-box units, at about 6 px; node labels about 8 px).
/// On a screen too small for that (a phone) it keeps this scale and pans
/// inside the screen instead (`--pid-fit-min-w`/`-h`, mod.rs `PAGE_CSS`).
pub(crate) const FIT_MIN_SCALE: f32 = 0.55;

/// The part of the view box this view draws now: the visible frames and
/// elements (an IGT-only frame counts only in an integrated ground test),
/// padded and kept inside the topology's view box. Empty margins and the
/// columns of another mode take no room on screen.
pub(crate) fn content_box(topology: &Topology, igt: bool) -> [f32; 4] {
    let [vx, vy, vw, vh] = topology.view_box;
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut add = |x: f32, y: f32, w: f32, h: f32| {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x + w);
        y1 = y1.max(y + h);
    };
    for f in topology.frames.iter().filter(|f| visible(f.when, igt)) {
        add(f.x, f.y, f.w, f.h);
    }
    for n in topology.nodes.iter().filter(|n| visible(n.when, igt)) {
        // Labels above (regulators, buses) and the status line below.
        add(n.x, n.y - 24.0, n.w, n.h + 44.0);
    }
    for v in topology.valves.iter().filter(|v| visible(v.when, igt)) {
        add(v.x - 40.0, v.y - 32.0, 80.0, 78.0);
    }
    for e in topology.edges.iter().filter(|e| visible(e.when, igt)) {
        for [x, y] in &e.points {
            add(x - 6.0, y - 6.0, 12.0, 12.0);
        }
    }
    for r in topology.readings.iter().filter(|r| visible(r.when, igt)) {
        let w = (r.label.chars().count() as f32 * 6.5).max(60.0);
        let x = match r.anchor {
            Anchor::Start => r.x,
            Anchor::Middle => r.x - w / 2.0,
            Anchor::End => r.x - w,
        };
        add(x, r.y, w, 36.0);
    }
    if x0 > x1 || y0 > y1 {
        return topology.view_box;
    }
    const PAD: f32 = 8.0;
    let (x0, y0) = ((x0 - PAD).max(vx), (y0 - PAD).max(vy));
    let (x1, y1) = ((x1 + PAD).min(vx + vw), (y1 + PAD).min(vy + vh));
    if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
        return topology.view_box;
    }
    [x0, y0, x1 - x0, y1 - y0]
}

/// The layout of the last (topology, IGT, text size) a [`DiagramSvg`] drew.
type LayoutCache = Rc<RefCell<Option<((Topology, bool, bool), Rc<Layout>)>>>;

/// One diagram, built once per topology: every element reads its own signal
/// in `store`, so a change re-renders only that element. Only a change of the
/// IGT flag (which elements exist, and so the part of the view box drawn)
/// re-renders this component, and only that (or another text size) places
/// the text again (`place.rs`).
/// `vehicle` overrides the station geometry (tests); `None` reads it.
#[component]
pub(crate) fn DiagramSvg(
    topology: Topology,
    store: LiveStore,
    #[props(default)] vehicle: Option<Geometry>,
    /// Broadcast size: larger names and values.
    #[props(default)]
    program: bool,
    /// Extra space in SVG units for enlarged text in a saved drawing.
    #[props(default)]
    vertical_padding: f32,
) -> Element {
    let igt = *store.igt().read();
    let cache: LayoutCache = use_hook(|| Rc::new(RefCell::new(None)));
    let layout = {
        let mut cache = cache.borrow_mut();
        match cache.as_ref() {
            Some(((t, i, p), layout)) if *i == igt && *p == program && *t == topology => {
                layout.clone()
            }
            _ => {
                let layout = Rc::new(Layout::new(&topology, igt, program));
                *cache = Some(((topology.clone(), igt, program), layout.clone()));
                layout
            }
        }
    };
    let [min_x, min_y, width, height] = layout.content_box(&topology, igt);
    let min_y = min_y - vertical_padding;
    let height = height + 2.0 * vertical_padding;
    let readable_h = (height * READABLE_SCALE).round();
    let (fit_w, fit_h) = (
        (width * FIT_MIN_SCALE).round(),
        (height * FIT_MIN_SCALE).round(),
    );
    let paused = *store.paused().read();
    let geometry = if topology.frames.iter().any(|f| f.vehicle.is_some()) {
        Some(vehicle.unwrap_or_else(current))
    } else {
        None
    };
    rsx! {
        svg { class: "gs26-pid", "data-diagram": topology.id.clone(), view_box: "{min_x} {min_y} {width} {height}",
            preserve_aspect_ratio: "xMidYMid meet", role: "img", "aria-label": "{topology.title}",
            "data-paused": paused.to_string(), style: "--pid-view-width:{width}px;--pid-readable-h:{readable_h}px;--pid-fit-min-w:{fit_w}px;--pid-fit-min-h:{fit_h}px;",
            defs {
                marker { id: "pid-arrow", view_box: "0 0 10 10", ref_x: "8", ref_y: "5", marker_width: "4", marker_height: "4", orient: "auto-start-reverse",
                    path { d: "M0 0 L10 5 L0 10 z", style: "fill:var(--pid-muted);" }
                }
            }
            for (frame_key, frame) in crate::telemetry_dashboard::list_keys::keyed(topology.frames.iter().filter(|f| visible(f.when, igt)), |frame| format!("frame-{}", frame.id)) {
                g { key: "{frame_key}",
                    rect { class: "pid-frame", x: "{frame.x}", y: "{frame.y}", width: "{frame.w}", height: "{frame.h}", rx: "14" }
                    if let Some(full) = layout.frame_full.get(&frame.id) { title { "{full}" } }
                    if let Some(line) = layout.frames.get(&frame.id) { {line_text(line, program, None)} }
                    if let (Some(v), Some(g)) = (frame.vehicle.clone(), geometry.clone()) {
                        VehicleView { frame: frame.id.clone(), vehicle: v, geometry: g }
                    }
                }
            }
            for (edge_key, (edge, place, shown)) in crate::telemetry_dashboard::list_keys::keyed(topology.edges.iter().filter(|e| visible(e.when, igt)).filter_map(|e| Some((e, layout.edges.get(&e.id)?, store.edge(&e.id)?))), |(edge, _, _)| format!("edge-{}", edge.id)) {
                EdgeView { key: "{edge_key}", edge: edge.clone(), place: place.clone(), program, shown }
            }
            for (node_key, (node, place, shown)) in crate::telemetry_dashboard::list_keys::keyed(topology.nodes.iter().filter(|n| visible(n.when, igt)).filter_map(|n| Some((n, layout.nodes.get(&n.id)?, store.node(&n.id)?))), |(node, _, _)| format!("node-{}", node.id)) {
                NodeView { key: "{node_key}", node: node.clone(), place: place.clone(), program, shown }
            }
            for (valve_key, (valve, place, shown)) in crate::telemetry_dashboard::list_keys::keyed(topology.valves.iter().filter(|v| visible(v.when, igt)).filter_map(|v| Some((v, layout.valves.get(&v.id)?, store.valve(&v.id)?))), |(valve, _, _)| format!("valve-{}", valve.id)) {
                ValveView { key: "{valve_key}", valve: valve.clone(), place: place.clone(), program, shown }
            }
            for (reading_key, (reading, place, shown)) in crate::telemetry_dashboard::list_keys::keyed(topology.readings.iter().filter(|r| visible(r.when, igt)).filter_map(|r| Some((r, layout.readings.get(&r.id)?, store.reading(&r.id)?))), |(reading, _, _)| format!("reading-{}", reading.id)) {
                ReadingView { key: "{reading_key}", reading: reading.clone(), place: place.clone(), program, shown }
            }
        }
    }
}

/// Legend: fluids (colour and dash), valve states and flow states.
#[component]
pub(crate) fn Legend(topology: Topology) -> Element {
    let swatch = |stroke: String, dash: &str| {
        rsx! { svg { view_box: "0 0 34 10", width: "34", height: "10", "aria-hidden": "true",
            line { x1: "2", y1: "5", x2: "32", y2: "5", style: "stroke:{stroke};stroke-width:5;stroke-linecap:round;stroke-dasharray:{dash};" }
        } }
    };
    rsx! {
        div { class: "gs26-pid-legend", role: "list", "aria-label": "Legend",
            for (fluid_key, fluid) in crate::telemetry_dashboard::list_keys::keyed(topology.fluids.iter(), |fluid| format!("fluid-{}", fluid.id)) {
                span { key: "{fluid_key}", role: "listitem", class: "gs26-pid-legend-item",
                    {swatch(format!("var(--pid-fluid-{})", fluid.slot), if fluid.dashed { "8 4" } else { "none" })}
                    "{fluid.label}"
                }
            }
            if !topology.fluids.is_empty() {
                span { role: "listitem", class: "gs26-pid-legend-item", {swatch("var(--pid-muted)".into(), "3 6")} "Flow unknown or stale" }
                span { role: "listitem", class: "gs26-pid-legend-item", "Moving dashes: flowing (path open and Δp)" }
                span { role: "listitem", class: "gs26-pid-legend-item", "Faded: blocked" }
            }
            if !topology.valves.is_empty() {
                span { role: "listitem", class: "gs26-pid-legend-item", i { class: "gs26-pid-dot", style: "background:var(--pid-good);" } "Valve open (confirmed)" }
                span { role: "listitem", class: "gs26-pid-legend-item", i { class: "gs26-pid-dot", style: "border:2px solid var(--pid-text);" } "Closed (confirmed)" }
                span { role: "listitem", class: "gs26-pid-legend-item", i { class: "gs26-pid-dot", style: "border:2px dashed var(--pid-warning);" } "Commanded, not yet confirmed" }
                span { role: "listitem", class: "gs26-pid-legend-item", i { class: "gs26-pid-dot", style: "border:2px dotted var(--pid-muted);" } "Stale or unknown" }
            }
            if topology.edges.iter().any(|e| e.kind != EdgeKind::Pipe && e.kind != EdgeKind::Mechanical) {
                span { role: "listitem", class: "gs26-pid-legend-item", {swatch("var(--pid-text)".into(), "none")} "Link up" }
                span { role: "listitem", class: "gs26-pid-legend-item", {swatch("var(--pid-critical)".into(), "2 6")} "Link down" }
            }
            span { role: "listitem", class: "gs26-pid-legend-item", "≈ nominal / assumed value" }
        }
    }
}
