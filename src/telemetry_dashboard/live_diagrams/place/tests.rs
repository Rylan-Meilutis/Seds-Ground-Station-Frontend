//! The placement keeps every text of every bundled view clear of lines,
//! shapes and other text, at both text sizes and with and without the IGT
//! elements; the exported model (`tests/fixtures/live-diagrams/layout-model.json`)
//! is what the node and browser overlap checks read.
use super::*;
use crate::telemetry_dashboard::live_diagrams::topology::{self, BUNDLED};

/// The views and variants the model holds: each bundled view at the
/// dashboard's and the broadcast text size, and with the IGT elements where
/// the view has any.
pub(crate) fn variants() -> Vec<(Topology, bool, bool)> {
    let mut out = Vec::new();
    for (_, text) in BUNDLED {
        let t = topology::parse(text).unwrap();
        let has_igt = t.frames.iter().any(|f| f.when.is_some())
            || t.nodes.iter().any(|n| n.when.is_some())
            || t.readings.iter().any(|r| r.when.is_some());
        for igt in if has_igt {
            vec![false, true]
        } else {
            vec![false]
        } {
            for program in [false, true] {
                out.push((t.clone(), igt, program));
            }
        }
    }
    out
}

#[test]
fn no_text_of_a_bundled_view_meets_a_line_a_shape_or_other_text() {
    let mut all = Vec::new();
    for (t, igt, program) in variants() {
        for c in Layout::new(&t, igt, program).conflicts(0.25) {
            all.push(format!("{} (igt {igt}, broadcast {program}): {c}", t.id));
        }
    }
    assert!(
        all.is_empty(),
        "{} overlaps:\n{}",
        all.len(),
        all.join("\n")
    );
}

const MODEL_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/live-diagrams/layout-model.json"
);

/// Rounded to a tenth: the file is reviewed as a diff.
fn rounded(value: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::Number(n) => n
            .as_f64()
            .map(|f| {
                let r = (f * 10.0).round() / 10.0;
                if r.fract() == 0.0 {
                    Value::from(r as i64)
                } else {
                    Value::from(r)
                }
            })
            .unwrap_or(Value::Number(n)),
        Value::Array(a) => Value::Array(a.into_iter().map(rounded).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, rounded(v))).collect()),
        other => other,
    }
}

/// Equal but for float noise between platforms.
fn same(a: &serde_json::Value, b: &serde_json::Value, path: &str) -> Result<(), String> {
    use serde_json::Value;
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0));
            if (x - y).abs() <= 0.15 {
                Ok(())
            } else {
                Err(format!("{path}: {x} != {y}"))
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x
            .iter()
            .zip(y)
            .enumerate()
            .try_for_each(|(i, (x, y))| same(x, y, &format!("{path}[{i}]"))),
        (Value::Object(x), Value::Object(y)) if x.len() == y.len() => {
            x.iter().try_for_each(|(k, v)| {
                y.get(k)
                    .ok_or_else(|| format!("{path}.{k} missing"))
                    .and_then(|w| same(v, w, &format!("{path}.{k}")))
            })
        }
        _ if a == b => Ok(()),
        _ => Err(format!("{path}: {a} != {b}")),
    }
}

/// The node test (`tests/live-diagram-layout.test.mjs`) checks this file
/// with its own overlap rules; it must be what the client places.
/// `GS26_UPDATE_LAYOUT_MODEL=1 cargo test place::tests` rewrites it.
#[test]
fn the_exported_layout_model_is_what_the_client_places() {
    let models: Vec<Model> = variants()
        .into_iter()
        .map(|(t, igt, program)| Layout::new(&t, igt, program).model(&t, igt, program))
        .collect();
    let value = rounded(serde_json::to_value(&models).unwrap());
    if std::env::var_os("GS26_UPDATE_LAYOUT_MODEL").is_some() {
        let mut text = serde_json::to_string(&value).unwrap();
        text.push('\n');
        std::fs::write(MODEL_PATH, text).unwrap();
    }
    let saved: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(MODEL_PATH).unwrap_or_else(|_| "null".into()),
    )
    .unwrap();
    if let Err(at) = same(&value, &saved, "models") {
        panic!(
            "{MODEL_PATH} is out of date ({at}); rewrite it with GS26_UPDATE_LAYOUT_MODEL=1 cargo test place::tests"
        );
    }
}

#[test]
fn a_changing_text_wraps_then_shrinks_then_shortens_with_the_full_text_kept() {
    let slot = Slot {
        x: 0.0,
        y: 0.0,
        anchor: Anchor::Middle,
        style: Style::Status,
        size: 11.0,
        w: text_width("not heard for", Style::Status, 11.0),
        lines: 2,
    };
    let fitted = fit("no report", &slot);
    assert_eq!(fitted.lines, ["no report"]);
    assert!(!fitted.changed && !fitted.cut);
    let fitted = fit("not heard for 12 min", &slot);
    assert_eq!(fitted.lines, ["not heard for", "12 min"]);
    assert_eq!(fitted.size, 11.0);
    let one = Slot {
        lines: 1,
        w: text_width("not heard for 1 s", Style::Status, 11.0) * 0.9,
        ..slot.clone()
    };
    let fitted = fit("not heard for 1 s", &one);
    assert!(
        fitted.size < 11.0 && fitted.size >= 9.0 && !fitted.cut,
        "{fitted:?}"
    );
    let fitted = fit(
        "a station summary far longer than any room it could get",
        &one,
    );
    assert!(fitted.cut && fitted.lines[0].ends_with('…'), "{fitted:?}");
    assert!(text_width(&fitted.lines[0], Style::Status, fitted.size) <= one.w);
}

/// Rylan's build-44 report: link lines through "no report", the vent's
/// actuator letter on the frame heading, bottle text across the outline,
/// RF's status into "GPS satellites", the igniter-current label at the motor.
#[test]
fn the_reported_flight_overlaps_are_gone() {
    let t = topology::parse(topology::bundled_text("flight")).unwrap();
    let layout = Layout::new(&t, false, false);
    // No board's status line is on the umbilical or the fill box's border
    // (the board row sits on it): they go above the boards.
    let umbilical = &layout.edges["gs_fill"].points;
    for id in ["ab", "gw", "daq", "vb"] {
        let status = layout.nodes[id].status.as_ref().unwrap().rect();
        assert!(
            !umbilical
                .windows(2)
                .any(|s| seg_hits_rect(s[0], s[1], &status.grow(1.5))),
            "{id}: {umbilical:?} {status:?}"
        );
        let board = t.nodes.iter().find(|n| n.id == id).unwrap();
        assert!(status.y1 < board.y, "{id} above its board");
    }
    // The vent's letter is not on the vehicle frame's heading.
    let heading = layout.frames["vehicle"].rect();
    assert!(!layout.valves["vent"].actuator.rect().hits(&heading));
    // The N2O bottle's text wraps inside the bottle.
    let bottle = &layout.nodes["n2o_bottle"];
    assert!(bottle.lines.len() >= 3, "{:?}", bottle.lines);
    let outline = node_outline(t.nodes.iter().find(|n| n.id == "n2o_bottle").unwrap());
    for l in &bottle.lines {
        assert!(rect_inside_poly(&l.rect(), &outline), "{l:?}");
    }
    // The igniter current label stops short of the motor.
    let chamber = t.nodes.iter().find(|n| n.id == "chamber").unwrap();
    assert!(layout.readings["igniter_current"].label.rect().x1 < chamber.x);
    // RF's status is clear of the GPS readings under it.
    let rf = layout.nodes["rf"].status.as_ref().unwrap().rect();
    for id in ["gps_sats", "gps_state"] {
        assert!(!layout.readings[id].label.rect().hits(&rf), "{id}");
    }
}

#[test]
fn placing_a_view_is_cheap() {
    let t = topology::parse(topology::bundled_text("flight")).unwrap();
    let start = std::time::Instant::now();
    for _ in 0..5 {
        std::hint::black_box(Layout::new(&t, false, false));
    }
    let each = start.elapsed() / 5;
    // Debug build; release (and wasm) are several times faster.
    assert!(each.as_millis() < 400, "{each:?} per layout");
}

/// Node names keep the dashboard's size (the readable floor of
/// `tests/overview-scale-browser.mjs` is set by them; broadcast size may come
/// down to it) and are never shortened.
#[test]
fn node_names_are_never_drawn_smaller() {
    for (t, igt, program) in variants() {
        let layout = Layout::new(&t, igt, program);
        for (id, place) in &layout.nodes {
            for l in place.lines.iter() {
                assert!(!l.text.contains('…'), "{}: {id} {l:?}", t.id);
                if l.style == Style::NodeLabel {
                    assert!(
                        l.size >= Style::NodeLabel.size(false),
                        "{}: {id} {l:?}",
                        t.id
                    );
                }
            }
        }
    }
}
