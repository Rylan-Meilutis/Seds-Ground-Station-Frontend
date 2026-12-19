//! The Simulator's pictures: the charts on one time axis (the review charts'
//! style, flight_review_view.rs) with the phases as bands and the events as
//! markers, the top-down landing-area map from cached tiles only, and the
//! side profile. Static SVG: light on a phone, nothing fetched but the few
//! tiles the app already keeps.
use super::layout::ThemeConfig;
use super::sim_runs::{self as sr, Units, f};
use crate::telemetry_dashboard::graph_readout::{
    GraphReadout, PlotBox, ReadoutSeries, ReadoutSource, StaticReadout, XFormat, plot_rect,
};
use crate::telemetry_dashboard::graph_zoom::{GraphZoom, use_zoom_view};
use dioxus::prelude::*;
use serde_json::Value;

/// One line of a chart.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SimLine {
    pub label: String,
    pub points: Vec<[f64; 2]>,
    pub color: String,
    pub dashed: bool,
}

/// The y range of the lines (0 included), padded.
fn y_range(lines: &[SimLine], extra: &[f64]) -> (f64, f64) {
    let mut y0 = 0.0f64;
    let mut y1 = f64::MIN;
    for p in lines.iter().flat_map(|l| l.points.iter()) {
        y0 = y0.min(p[1]);
        y1 = y1.max(p[1]);
    }
    for v in extra {
        y1 = y1.max(*v);
    }
    if y1 <= y0 {
        y1 = y0 + 1.0;
    }
    (y0, y1 + (y1 - y0) * 0.04)
}

/// The SVG path of points in the chart box (x in `[x0, x1]`). Only the points inside that
/// range and their neighbours are drawn, so a zoomed chart keeps its detail.
pub(crate) fn polyline(
    points: &[[f64; 2]],
    (x0, x1, y0, y1): (f64, f64, f64, f64),
    w: f64,
    h: f64,
) -> String {
    let inside = |i: usize| points.get(i).is_some_and(|p| p[0] >= x0 && p[0] <= x1);
    let shown: Vec<&[f64; 2]> = points
        .iter()
        .enumerate()
        .filter(|(i, _)| inside(*i) || inside(i + 1) || (*i > 0 && inside(i - 1)))
        .map(|(_, p)| p)
        .collect();
    let mut out = String::new();
    // At most ~2 points per horizontal pixel: a thousand-point series stays light.
    let step = (shown.len() / 1200).max(1);
    for (i, p) in shown.iter().enumerate() {
        if i % step != 0 && i + 1 != shown.len() {
            continue;
        }
        let x = (p[0] - x0) / (x1 - x0) * w;
        let y = h - (p[1] - y0) / (y1 - y0) * h;
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&format!("{x:.1},{y:.1}"));
    }
    out
}

fn axis(v: f64, span: f64) -> String {
    super::flight_review_view::axis_text(v, span)
}

/// A chart: lines over a fixed x range (the shared time axis), the phases as
/// tinted bands and the events as dashed markers. `point_marks` are labelled
/// points (the profile's events); `h_line` a dashed level (a target).
#[component]
pub(crate) fn SimChart(
    title: String,
    unit: String,
    x_label: String,
    x_unit: String,
    x_range: (f64, f64),
    lines: Vec<SimLine>,
    #[props(default)] bands: Vec<(f64, f64, String)>,
    #[props(default)] markers: Vec<(f64, String)>,
    #[props(default)] point_marks: Vec<(f64, f64, String, String)>,
    #[props(default)] h_line: Option<(f64, String)>,
    #[props(default)] empty_text: String,
    theme: ThemeConfig,
) -> Element {
    let (w, h) = (600.0, 190.0);
    let domain = (x_range.0, x_range.1.max(x_range.0 + 1e-6));
    let zoom = use_zoom_view();
    let (x0, x1) = zoom.visible(domain);
    let tick = |v: f64| {
        crate::telemetry_dashboard::graph_zoom::x_label_text(v, (x0, x1), domain, |v| {
            axis(v, domain.1 - domain.0)
        })
    };
    let extra: Vec<f64> = h_line
        .iter()
        .map(|l| l.0)
        .chain(point_marks.iter().map(|p| p.1))
        .collect();
    let (y0, y1) = y_range(&lines, &extra);
    let has_data = lines.iter().any(|l| l.points.len() > 1);
    let bx = |x: f64| ((x - x0) / (x1 - x0) * w).clamp(0.0, w);
    let by = |y: f64| h - (y - y0) / (y1 - y0) * h;
    let band_rects: Vec<(f64, f64, &'static str, String)> = bands
        .iter()
        .filter(|b| b.1 > x0 && b.0 < x1)
        .map(|b| {
            (
                bx(b.0),
                (bx(b.1) - bx(b.0)).max(0.5),
                sr::phase_color(&b.2),
                b.2.clone(),
            )
        })
        .collect();
    let marks: Vec<(f64, String)> = markers
        .iter()
        .filter(|m| m.0 >= x0 && m.0 <= x1)
        .map(|m| (bx(m.0), m.1.clone()))
        .collect();
    let paths: Vec<String> = lines
        .iter()
        .map(|l| polyline(&l.points, (x0, x1, y0, y1), w, h))
        .collect();
    let legend: Vec<(String, String)> = lines
        .iter()
        .filter(|l| !l.points.is_empty())
        .map(|l| {
            let dash = if l.dashed { "dashed" } else { "solid" };
            (l.label.clone(), format!("display:inline-block;width:18px;border-top:3px {dash} {};margin-right:4px;vertical-align:middle;", l.color))
        })
        .collect();
    let readout = ReadoutSource::of(StaticReadout {
        x_label: x_label.clone(),
        x_format: XFormat::from_unit(&x_unit),
        series: lines
            .iter()
            .map(|l| {
                ReadoutSeries::new(l.label.clone(), &unit, &l.color)
                    .with_linear(l.points.iter().map(|p| (p[0], p[1])), (x0, x1, y0, y1))
            })
            .collect(),
    });
    let empty = if empty_text.is_empty() {
        "No data for this chart.".to_string()
    } else {
        empty_text.clone()
    };
    rsx! {
        figure { class: "gs26-sim-chart", "data-sim-chart": "{title}", style: "margin:0;display:grid;gap:4px;min-width:0;",
            figcaption { style: "font-weight:700;font-size:13px;", "{title}" }
            if has_data {
                div { class: "gs26-readout-host", style: "max-width:760px;",
                svg { view_box: "-58 -8 {w + 66.0} {h + 36.0}", width: "100%", role: "img",
                    "aria-label": "{title}: {axis(y0, y1 - y0)} to {axis(y1, y1 - y0)} {unit} over {axis(x0, x1 - x0)} to {axis(x1, x1 - x0)} {x_unit}",
                    style: "display:block;background:{theme.panel_background};border-radius:8px;",
                    {plot_rect(PlotBox::new(0.0, 0.0, w, h))}
                    {zoom.clip(PlotBox::new(0.0, 0.0, w, h))}
                    for (i, (x, bw, color, phase)) in band_rects.iter().enumerate() {
                        rect { key: "b{i}", "data-sim-band": "{phase}", x: "{x:.1}", y: "0", width: "{bw:.1}", height: "{h}", fill: "{color}", fill_opacity: "0.12" }
                    }
                    line { x1: "0", y1: "{h}", x2: "{w}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                    line { x1: "0", y1: "0", x2: "0", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1" }
                    if let Some((level, label)) = h_line.clone() {
                        line { "data-sim-level": "{label}", x1: "0", y1: "{by(level):.1}", x2: "{w}", y2: "{by(level):.1}", stroke: "{theme.warning_text}", stroke_width: "1.5", stroke_dasharray: "8 5" }
                        text { x: "{w - 4.0}", y: "{by(level) - 4.0:.1}", fill: "{theme.warning_text}", font_size: "10", text_anchor: "end", "{label}" }
                    }
                    for (i, (x, label)) in marks.iter().enumerate() {
                        g { key: "m{i}", "data-sim-marker": "{label}",
                            line { x1: "{x:.1}", y1: "0", x2: "{x:.1}", y2: "{h}", stroke: "{theme.text_muted}", stroke_width: "1", stroke_dasharray: "3 3" }
                            text { x: "{x + 3.0:.1}", y: "{10.0 + (i % 5) as f64 * 11.0}", fill: "{theme.text_secondary}", font_size: "10", "{label}" }
                        }
                    }
                    g { clip_path: "{zoom.clip_url()}",
                    for (i, (line, points)) in lines.iter().zip(paths.iter()).enumerate() {
                        polyline { key: "l{i}", "data-sim-line": "{line.label}", points: "{points}", fill: "none", stroke: "{line.color}", stroke_width: "2",
                            stroke_linejoin: "round", stroke_dasharray: if line.dashed { "6 4" } else { "none" } }
                    }
                    }
                    for (i, (x, y, label, kind)) in point_marks.iter().enumerate().filter(|(_, p)| p.0 >= x0 && p.0 <= x1) {
                        g { key: "p{i}", "data-sim-point": "{kind}",
                            circle { cx: "{bx(*x):.1}", cy: "{by(*y):.1}", r: "4", fill: "{sr::phase_color(kind_phase(kind))}", stroke: "{sr::LANDING_CASING}", stroke_width: "1.5" }
                            text { x: "{bx(*x) + 6.0:.1}", y: "{by(*y) - 6.0:.1}", fill: "{theme.text_secondary}", font_size: "10", "{label}" }
                        }
                    }
                    text { x: "0", y: "{h + 16.0}", fill: "{theme.text_muted}", font_size: "11", "{tick(x0)} {x_unit}" }
                    text { x: "{w}", y: "{h + 16.0}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{tick(x1)} {x_unit}" }
                    text { x: "{w / 2.0}", y: "{h + 30.0}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "middle", "{x_label}" }
                    text { x: "-6", y: "10", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{axis(y1, y1 - y0)} {unit}" }
                    text { x: "-6", y: "{h}", fill: "{theme.text_muted}", font_size: "11", text_anchor: "end", "{axis(y0, y1 - y0)}" }
                }
                GraphReadout { source: readout }
                // Charts on the same axis (one run's time charts) zoom and pan together.
                GraphZoom { link: "sim:{x_label}:{x_unit}", label: title.clone(), view: zoom, domain: domain }
                }
                ul { class: "gs26-sim-legend", style: "display:flex;flex-wrap:wrap;gap:4px 12px;margin:0;padding:0;list-style:none;font-size:12px;",
                    for (i, (label, swatch)) in legend.iter().enumerate() {
                        li { key: "k{i}", span { style: "{swatch}" } "{label}" }
                    }
                }
            } else {
                p { "data-sim-chart-empty": "", style: "margin:0;color:{theme.text_muted};font-size:12px;", "{empty}" }
            }
        }
    }
}

/// The phase an event's marker takes its colour from.
fn kind_phase(kind: &str) -> &str {
    match kind {
        "liftoff" | "ignition" | "rail_exit" => "boost",
        "burnout" => "coast",
        "apogee" => "apogee",
        "drogue" => "drogue",
        "main" => "main",
        "landing" => "landed",
        _ => "unknown",
    }
}

// ------------------------------------------------------------------ landing map

/// Whether the theme is dark (its page background's luminance).
fn dark(theme: &ThemeConfig) -> bool {
    let hex = theme.app_background.trim_start_matches('#');
    let channel = |i: usize| {
        u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f64 / 255.0
    };
    if hex.len() < 6 {
        return true;
    }
    0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4) <= 0.5
}

/// The tiles' data URLs from the app's tile cache (never the network): the
/// map runtime's `GS26.cachedTileDataUrls` (static/ground_map/18_cached_tiles.js).
pub(in crate::telemetry_dashboard) async fn cached_tiles(
    tiles: Vec<(u32, u32, u32)>,
) -> Vec<Option<String>> {
    let list = serde_json::to_string(&tiles.iter().map(|t| [t.0, t.1, t.2]).collect::<Vec<_>>())
        .unwrap_or_default();
    let script = format!(
        "const t={list};try{{const g=window.GS26;return g&&g.cachedTileDataUrls?await g.cachedTileDataUrls(t):t.map(()=>null);}}catch(e){{return t.map(()=>null);}}"
    );
    dioxus::document::eval(&script)
        .join::<Vec<Option<String>>>()
        .await
        .unwrap_or_else(|_| vec![None; tiles.len()])
}

/// One run's colour in the pictures (its own, or by phase for a single run).
fn run_color(i: usize) -> &'static str {
    sr::RUN_COLORS[i % sr::RUN_COLORS.len()]
}

/// The top-down landing area: the pad, the landing circle, each run's ground
/// track, its apogee/drogue/main and landing points, its 95 % landing ellipse
/// and (after a radio cut) the loss-of-signal estimate; the drift and its
/// bearing, a wind arrow, a scale bar. Imagery from cached tiles only; where
/// none are cached, the Map's no-tiles base (a themed grid and scale bar).
#[component]
pub(crate) fn LandingMap(
    runs: Vec<Value>,
    circle_m: Option<f64>,
    theme: ThemeConfig,
    units: Units,
) -> Element {
    let pad = runs.first().and_then(sr::pad_of);
    let b = sr::map_bounds(&runs, circle_m);
    let tiles = pad.map(|pad| sr::tiles_for(pad, b)).unwrap_or_default();
    let keys: Vec<(u32, u32, u32)> = tiles.iter().map(|t| (t.z, t.x, t.y)).collect();
    let tile_keys = keys
        .iter()
        .map(|k| format!("{}/{}/{}", k.0, k.1, k.2))
        .collect::<Vec<_>>()
        .join(",");
    // Hooks first, always in the same order.
    let fetched = use_resource(use_reactive!(
        |keys| async move { cached_tiles(keys).await }
    ));
    if pad.is_none() {
        return rsx! { p { style: "margin:0;font-size:13px;", "No trajectory to draw." } };
    }
    let urls: Option<Vec<Option<String>>> = fetched.read().clone();
    let side = b.2 - b.0;
    let sx = |e: f64| e - b.0;
    let sy = |n: f64| b.3 - n;
    let is_dark = dark(&theme);
    let (bg, grid) = if is_dark {
        ("#111827", "#334155")
    } else {
        ("#e7ecf2", "#9aa9bc")
    };
    let (step, step_label) = sr::grid_step(side, units);
    let grid_lines: Vec<(f64, bool)> = {
        let mut v = Vec::new();
        let mut e = (b.0 / step).ceil() * step;
        while e < b.2 {
            v.push((sx(e), true));
            e += step;
        }
        let mut n = (b.1 / step).ceil() * step;
        while n < b.3 {
            v.push((sy(n), false));
            n += step;
        }
        v
    };
    let cached: Vec<(String, f64, f64, f64, f64)> = urls
        .as_ref()
        .map(|u| {
            tiles
                .iter()
                .zip(u.iter())
                .filter_map(|(t, url)| {
                    let url = url.clone()?;
                    Some((
                        url,
                        sx(t.rect.0),
                        sy(t.rect.3),
                        t.rect.2 - t.rect.0,
                        t.rect.3 - t.rect.1,
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let tile_status = match &urls {
        None => "Reading cached imagery…".to_string(),
        Some(_) if cached.is_empty() => "No imagery cached for this area: the grid only. Opening the Map page while online caches it.".to_string(),
        Some(u) => format!("Imagery: {} of {} tiles from this device's cache.", cached.len(), u.len()),
    };
    let tiles_state = match &urls {
        None => "loading",
        Some(_) if cached.is_empty() => "none",
        Some(_) => "cached",
    };
    // Sizes in metres that read as a few pixels on the picture.
    let px = side / 360.0;
    let single = runs.len() == 1;
    let circle = circle_m.filter(|r| *r > 0.0);
    struct Drawn {
        color: String,
        segments: Vec<(String, String)>,
        points: Vec<(f64, f64, String, &'static str, f64, &'static str)>,
        ellipse: Option<(f64, f64, f64, f64, f64)>,
        los: Option<(f64, f64, Option<(f64, f64, f64, f64, f64)>)>,
        name: String,
    }
    let drawn: Vec<Drawn> = runs
        .iter()
        .enumerate()
        .map(|(i, run)| {
            let track = sr::track_en(run);
            let phase_col: Vec<String> = run["result"]["series"]["phase"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|p| p.as_str().unwrap_or("").to_string())
                        .collect()
                })
                .unwrap_or_default();
            let color = run_color(i).to_string();
            // A single run's track by phase (the Map's colours); runs compared by colour.
            let mut parts: Vec<(String, Vec<String>)> = Vec::new();
            for (k, (e, n)) in track.iter().enumerate() {
                let key = if single {
                    phase_col.get(k).cloned().unwrap_or_default()
                } else {
                    String::new()
                };
                let pt = format!("{:.1},{:.1}", sx(*e), sy(*n));
                if parts.last().is_some_and(|(p, _)| *p == key) {
                    if let Some(last) = parts.last_mut() {
                        last.1.push(pt);
                    }
                } else {
                    // A new phase starts where the last one ended.
                    let mut pts: Vec<String> = parts
                        .last()
                        .and_then(|(_, p)| p.last().cloned())
                        .into_iter()
                        .collect();
                    pts.push(pt);
                    parts.push((key, pts));
                }
            }
            let segments: Vec<(String, String)> = parts
                .into_iter()
                .map(|(p, pts)| (p, pts.join(" ")))
                .collect();
            let mut points = Vec::new();
            for e in run["result"]["events"].as_array().into_iter().flatten() {
                let kind = e["kind"].as_str().unwrap_or("");
                if !matches!(kind, "apogee" | "drogue" | "main" | "landing") {
                    continue;
                }
                if let (Some(x), Some(y)) = (f(&e["e_m"]), f(&e["n_m"])) {
                    let label = e["label"].as_str().unwrap_or(kind).to_string();
                    let (kind, radius, fill): (&'static str, f64, &'static str) = match kind {
                        "apogee" => ("apogee", 5.0, sr::phase_color("apogee")),
                        "drogue" => ("drogue", 5.0, sr::phase_color("drogue")),
                        "main" => ("main", 5.0, sr::phase_color("main")),
                        _ => ("landing", 7.0, sr::LANDING_COLOR),
                    };
                    points.push((sx(x), sy(y), label, kind, radius * px, fill));
                }
            }
            let z = &run["result"]["landing_zone"];
            let ellipse = (|| {
                Some((
                    sx(f(&z["center_e_m"])?),
                    sy(f(&z["center_n_m"])?),
                    f(&z["semi_major_m"])?,
                    f(&z["semi_minor_m"])?,
                    f(&z["major_bearing_deg"])?,
                ))
            })();
            let l = &run["result"]["link"]["los"];
            let los = (|| {
                let land = &l["landing"];
                let el = &l["landing_ellipse"];
                let ell = (|| {
                    Some((
                        sx(f(&el["center_e_m"])?),
                        sy(f(&el["center_n_m"])?),
                        f(&el["semi_major_m"])?,
                        f(&el["semi_minor_m"])?,
                        f(&el["major_bearing_deg"])?,
                    ))
                })();
                Some((sx(f(&land["e_m"])?), sy(f(&land["n_m"])?), ell))
            })();
            Drawn {
                color,
                segments,
                points,
                ellipse,
                los,
                name: run["name"].as_str().unwrap_or("").to_string(),
            }
        })
        .collect();
    let wind = runs
        .first()
        .map(|r| r["result"]["wind"].clone())
        .unwrap_or(Value::Null);
    let (ax, ay) = (side * 0.16, side * 0.1);
    let arrow_len = side * 0.07;
    // The arrow points downwind: from (from_deg) to the opposite side.
    let wind_arrow = (|| {
        let speed = f(&wind["speed_mps"])?;
        let from = f(&wind["from_deg"])?;
        let (dx, dy) = (
            (from + 180.0).to_radians().sin(),
            -(from + 180.0).to_radians().cos(),
        );
        let h = arrow_len / 2.0;
        Some((
            speed,
            from,
            (ax - dx * h, ay - dy * h, ax + dx * h, ay + dy * h),
        ))
    })();
    let drift_lines: Vec<String> = runs
        .iter()
        .filter_map(|r| {
            let text = sr::drift_text(r, units)?;
            let inside = match (circle, sr::drift(r)) {
                (Some(c), Some((d, _))) => {
                    if d <= c {
                        ", inside the landing circle"
                    } else {
                        ", OUTSIDE the landing circle"
                    }
                }
                _ => "",
            };
            Some(if single {
                format!("Drift {text}{inside}")
            } else {
                format!("{}: {text}{inside}", r["name"].as_str().unwrap_or(""))
            })
        })
        .collect();
    let fs = side / 34.0;
    rsx! {
        figure { class: "gs26-sim-landing-map", "data-sim-landing-map": "", "data-sim-tiles": "{tiles_state}", "data-sim-tile-keys": "{tile_keys}", style: "margin:0;display:grid;gap:6px;min-width:0;",
            figcaption { style: "font-weight:700;font-size:13px;", "Landing area (top-down)" }
            svg { view_box: "0 0 {side:.1} {side:.1}", width: "100%", role: "img", "aria-label": "Landing area map: the pad, the landing circle, the ground track and the landing",
                style: "max-width:560px;aspect-ratio:1;border-radius:8px;background:{bg};",
                rect { x: "0", y: "0", width: "{side:.1}", height: "{side:.1}", fill: "{bg}" }
                for (i, (x, vertical)) in grid_lines.iter().enumerate() {
                    if *vertical {
                        line { key: "g{i}", x1: "{x:.1}", y1: "0", x2: "{x:.1}", y2: "{side:.1}", stroke: "{grid}", stroke_width: "{px:.2}", stroke_opacity: "0.85" }
                    } else {
                        line { key: "g{i}", x1: "0", y1: "{x:.1}", x2: "{side:.1}", y2: "{x:.1}", stroke: "{grid}", stroke_width: "{px:.2}", stroke_opacity: "0.85" }
                    }
                }
                for (i, (url, x, y, tw, th)) in cached.iter().enumerate() {
                    image { key: "t{i}", "data-sim-tile": "", href: "{url}", x: "{x:.1}", y: "{y:.1}", width: "{tw:.1}", height: "{th:.1}", preserve_aspect_ratio: "none" }
                }
                if let Some(r) = circle {
                    circle { "data-sim-landing-circle": "", cx: "{sx(0.0):.1}", cy: "{sy(0.0):.1}", r: "{r:.1}", fill: "none", stroke: "{theme.warning_text}", stroke_width: "{px * 2.0:.2}", stroke_dasharray: "{px * 8.0:.1} {px * 6.0:.1}" }
                }
                for (i, d) in drawn.iter().enumerate() {
                    g { key: "r{i}", "data-sim-map-run": "{d.name}",
                        if let Some((cx, cy, a, bb, bear)) = d.ellipse {
                            ellipse { "data-sim-ellipse": "", cx: "{cx:.1}", cy: "{cy:.1}", rx: "{a:.1}", ry: "{bb:.1}", transform: "rotate({bear - 90.0:.1} {cx:.1} {cy:.1})",
                                fill: "{sr::LANDING_FILL}", fill_opacity: "0.22", stroke: "{sr::LANDING_COLOR}", stroke_width: "{px * 2.0:.2}", stroke_dasharray: "{px * 6.0:.1} {px * 4.0:.1}" }
                        }
                        for (k, (phase, pts)) in d.segments.iter().enumerate() {
                            polyline { key: "s{k}", "data-sim-track": "{phase}", points: "{pts}", fill: "none",
                                stroke: if single { sr::phase_color(phase).to_string() } else { d.color.clone() }, stroke_width: "{px * 3.0:.2}", stroke_linejoin: "round", stroke_linecap: "round" }
                        }
                        if let Some((lx, ly, ell)) = d.los {
                            if let Some((cx, cy, a, bb, bear)) = ell {
                                ellipse { "data-sim-los-ellipse": "", cx: "{cx:.1}", cy: "{cy:.1}", rx: "{a:.1}", ry: "{bb:.1}", transform: "rotate({bear - 90.0:.1} {cx:.1} {cy:.1})",
                                    fill: "{sr::LOS_COLOR}", fill_opacity: "0.12", stroke: "{sr::LOS_COLOR}", stroke_width: "{px * 1.5:.2}", stroke_dasharray: "{px * 5.0:.1} {px * 4.0:.1}" }
                            }
                            circle { "data-sim-los-landing": "", cx: "{lx:.1}", cy: "{ly:.1}", r: "{px * 6.0:.1}", fill: "{sr::LOS_COLOR}", fill_opacity: "0.85", stroke: "{sr::LANDING_CASING}", stroke_width: "{px * 2.0:.2}" }
                        }
                        for (k, (x, y, label, kind, radius, fill)) in d.points.iter().enumerate() {
                            g { key: "e{k}", "data-sim-map-point": "{kind}",
                                circle { cx: "{x:.1}", cy: "{y:.1}", r: "{radius:.1}", fill: "{fill}",
                                    stroke: "{sr::LANDING_CASING}", stroke_width: "{px * 2.0:.2}" }
                                if single {
                                    text { x: "{x + px * 9.0:.1}", y: "{y + px * 3.0:.1}", font_size: "{fs:.1}", fill: "#f8fafc", stroke: "#0f172a", stroke_width: "{px * 0.8:.2}", "paint-order": "stroke", "{label}" }
                                }
                            }
                        }
                    }
                }
                // The pad.
                g { "data-sim-pad": "",
                    rect { x: "{sx(0.0) - px * 6.0:.1}", y: "{sy(0.0) - px * 6.0:.1}", width: "{px * 12.0:.1}", height: "{px * 12.0:.1}", fill: "#94a3b8", stroke: "{sr::LANDING_CASING}", stroke_width: "{px * 2.0:.2}" }
                    text { x: "{sx(0.0) + px * 9.0:.1}", y: "{sy(0.0) - px * 8.0:.1}", font_size: "{fs:.1}", fill: "#f8fafc", stroke: "#0f172a", stroke_width: "{px * 0.8:.2}", "paint-order": "stroke", "Pad" }
                }
                // North, the wind (pointing downwind) and the scale.
                text { x: "{side - px * 18.0:.1}", y: "{px * 26.0:.1}", font_size: "{fs * 1.2:.1}", fill: "#f8fafc", stroke: "#0f172a", stroke_width: "{px:.2}", "paint-order": "stroke", text_anchor: "middle", "N ↑" }
                if let Some((speed, from, (x1, y1, x2, y2))) = wind_arrow {
                    g { "data-sim-wind": "{from:.0}",
                        line { x1: "{x1:.1}", y1: "{y1:.1}", x2: "{x2:.1}", y2: "{y2:.1}",
                            stroke: "#f8fafc", stroke_width: "{px * 3.0:.2}", marker_end: "url(#gs26-sim-arrow)" }
                        text { x: "{px * 10.0:.1}", y: "{ay + arrow_len * 0.9:.1}", font_size: "{fs * 0.9:.1}", fill: "#f8fafc", stroke: "#0f172a", stroke_width: "{px * 0.8:.2}", "paint-order": "stroke",
                            "wind {units.wind_text(speed)} from {from:.0}°" }
                    }
                }
                defs {
                    marker { id: "gs26-sim-arrow", view_box: "0 0 10 10", ref_x: "5", ref_y: "5", marker_width: "4", marker_height: "4", orient: "auto-start-reverse",
                        path { d: "M0,0 L10,5 L0,10 z", fill: "#f8fafc" }
                    }
                }
                g { "data-sim-scale": "{step_label}",
                    line { x1: "{px * 14.0:.1}", y1: "{side - px * 16.0:.1}", x2: "{px * 14.0 + step:.1}", y2: "{side - px * 16.0:.1}", stroke: "#f8fafc", stroke_width: "{px * 3.0:.2}" }
                    text { x: "{px * 14.0:.1}", y: "{side - px * 22.0:.1}", font_size: "{fs:.1}", fill: "#f8fafc", stroke: "#0f172a", stroke_width: "{px * 0.8:.2}", "paint-order": "stroke", "{step_label}" }
                }
            }
            for (i, line) in drift_lines.iter().enumerate() {
                p { key: "d{i}", "data-sim-drift": "", style: "margin:0;font-size:13px;", "{line}" }
            }
            if !single {
                ul { class: "gs26-sim-legend", style: "display:flex;flex-wrap:wrap;gap:4px 12px;margin:0;padding:0;list-style:none;font-size:12px;",
                    for (i, d) in drawn.iter().enumerate() {
                        li { key: "k{i}", span { style: "display:inline-block;width:18px;border-top:3px solid {d.color};margin-right:4px;vertical-align:middle;" } "{d.name}" }
                    }
                }
            }
            p { "data-sim-tile-status": "{tiles_state}", style: "margin:0;font-size:12px;color:{theme.text_muted};", "{tile_status}" }
        }
    }
}

// ------------------------------------------------------------------ side profile

/// The side profile: height against the distance downrange along the drift,
/// each run's events marked, and the apogee planner's planned ascent (its
/// nominal trajectory) with the target apogee.
#[component]
pub(crate) fn SideProfile(
    runs: Vec<Value>,
    planned: Option<(Value, Option<f64>)>,
    theme: ThemeConfig,
    units: Units,
) -> Element {
    let bearing = runs.first().and_then(sr::drift).map(|d| d.1).unwrap_or(0.0);
    let single = runs.len() == 1;
    let mut lines: Vec<SimLine> = Vec::new();
    for (i, run) in runs.iter().enumerate() {
        let points: Vec<[f64; 2]> = sr::profile(run, bearing)
            .into_iter()
            .map(|p| [units.alt(p[0]), units.alt(p[1])])
            .collect();
        lines.push(SimLine {
            label: if single {
                "Simulated flight".into()
            } else {
                run["name"].as_str().unwrap_or("run").to_string()
            },
            points,
            color: if single {
                theme.info_accent.clone()
            } else {
                run_color(i).to_string()
            },
            dashed: false,
        });
    }
    let mut level = None;
    if let Some((trajectory, target)) = &planned {
        let points: Vec<[f64; 2]> = sr::profile_of_trajectory(trajectory, bearing)
            .into_iter()
            .map(|p| [units.alt(p[0]), units.alt(p[1])])
            .collect();
        if !points.is_empty() {
            lines.push(SimLine {
                label: "Planned ascent (apogee planner, nominal)".into(),
                points,
                color: theme.warning_text.clone(),
                dashed: true,
            });
        }
        level = target.map(|t| (units.alt(t), format!("target apogee {}", units.alt_text(t))));
    }
    let marks: Vec<(f64, f64, String, String)> = if single {
        sr::profile_events(&runs[0], bearing)
            .into_iter()
            .filter(|e| {
                matches!(
                    e.3.as_str(),
                    "burnout" | "apogee" | "drogue" | "main" | "landing"
                )
            })
            .map(|e| (units.alt(e.0), units.alt(e.1), e.2, e.3))
            .collect()
    } else {
        Vec::new()
    };
    let x0 = lines
        .iter()
        .flat_map(|l| l.points.iter())
        .map(|p| p[0])
        .fold(0.0, f64::min);
    let x1 = lines
        .iter()
        .flat_map(|l| l.points.iter())
        .map(|p| p[0])
        .fold(1.0, f64::max);
    rsx! {
        div { "data-sim-profile": "",
            SimChart {
                title: "Side profile".to_string(),
                unit: units.alt_unit().to_string(),
                x_label: format!("Downrange along the drift ({bearing:.0}°)"),
                x_unit: units.alt_unit().to_string(),
                x_range: (x0, x1),
                lines,
                point_marks: marks,
                h_line: level,
                empty_text: "No trajectory (a ground test has none).".to_string(),
                theme: theme.clone(),
            }
        }
    }
}
