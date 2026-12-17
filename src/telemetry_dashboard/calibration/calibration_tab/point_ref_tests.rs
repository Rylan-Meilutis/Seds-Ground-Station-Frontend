//! Points keep the zero they were captured against (point_ref.rs): zero
//! changes move only `zero_raw`, the refit and the Fit card use each point
//! moved to the current zero.
use super::calibration_capture::ReadingUnit;
use super::{
    CalibrationFile, SelectedCalibrationPoint, eval_fit_key, fit_residual, fit_root,
    local_refit_channel, mapped_raw, plotted_point, points_zero, rezero_shift_label,
    set_zero_raw_by_key, upsert_point_by_key,
};

const M: f32 = 14693.906;
const ZERO: f32 = 0.0023790319;

/// The Pi's KG50 channel as `GET /api/calibration` served it on 17 Dec
/// (station 474e9dad): no `zero_changed_ms`, no point references.
fn pi_file() -> CalibrationFile {
    serde_json::from_value(serde_json::json!({
        "version": 2, "kg50_input": "p6_differential",
        "extra_channels": {"kg50": {
            "linear": {"m": 14693.906, "b": -28.686523}, "zero_raw": 0.0023790319,
            "points": [
                {"expected": 24.005638, "raw": 0.0036034803},
                {"expected": 25.139618, "raw": 0.0036043602},
                {"expected": 22.871656, "raw": 0.0035247714},
                {"expected": 18.335733, "raw": 0.0032226066},
                {"expected": 13.799809, "raw": 0.0029090384},
                {"expected": 2.46, "raw": 0.0021049397}
            ],
            "fit": {"type": "linear", "a": null, "b": null, "c": null, "d": null, "e": null, "x0": null},
            "fitted_mcp_vref_v": 2.4, "zero_changed_ms": null
        }}
    }))
    .unwrap()
}

fn slope(cfg: &CalibrationFile) -> f32 {
    cfg.channels["kg50"].linear.m.unwrap()
}

fn drift(cfg: &CalibrationFile) -> f32 {
    points_zero(cfg, "kg50").unwrap().drift
}

#[test]
fn the_pi_file_refits_at_its_calibration_slope_and_keeps_its_drift() {
    let mut cfg = pi_file();
    assert!((fit_root(&cfg.channels["kg50"]).unwrap() - 0.0019522735).abs() < 1e-9);
    assert!((drift(&cfg) - 6.2707).abs() < 1e-3);
    local_refit_channel(&mut cfg, "kg50", "linear").unwrap();
    assert!((slope(&cfg) - M).abs() < 0.05, "{}", slope(&cfg));
    // A refit of the same points does not hide the drift ...
    assert!((drift(&cfg) - 6.2707).abs() < 2e-3, "{}", drift(&cfg));
    // ... and a second refit gives the same line.
    let first = slope(&cfg);
    local_refit_channel(&mut cfg, "kg50", "linear").unwrap();
    assert!((slope(&cfg) - first).abs() < 1e-2);
    // The card's banner and note still name it.
    let label = rezero_shift_label(&cfg, "kg50", ReadingUnit::Millivolts, 6, "kg", |_| {
        String::new()
    });
    assert!(label.unwrap().contains("6.27"));
}

#[test]
fn automatic_zeros_and_rezeros_in_any_order_keep_the_refit_slope() {
    let mut cfg = pi_file();
    // A tare before fill (+0.8 kg), a re-zero (-0.3 kg), another tare: the
    // station moves only the zero each time.
    for step in [0.8_f32, -0.3, 0.5] {
        let zero = cfg.channels["kg50"].zero_raw.unwrap() + step / M;
        cfg.channels.get_mut("kg50").unwrap().zero_raw = Some(zero);
        let mut refit = cfg.clone();
        local_refit_channel(&mut refit, "kg50", "linear").unwrap();
        assert!((slope(&refit) - M).abs() < 0.1, "{}", slope(&refit));
        assert!(eval_fit_key(&refit, "kg50", zero).unwrap().abs() < 1e-3);
    }
    assert!(
        (drift(&cfg) - (6.2707 + 1.0)).abs() < 2e-3,
        "{}",
        drift(&cfg)
    );
}

#[test]
fn points_captured_at_the_current_zero_bring_the_drift_down() {
    let mut cfg = pi_file();
    // Recalibrate at the current zero: each point replaced at its load.
    for (i, kg) in [
        24.005638_f32,
        25.139618,
        22.871656,
        18.335733,
        13.799809,
        2.46,
    ]
    .iter()
    .enumerate()
    {
        upsert_point_by_key(&mut cfg, "kg50", *kg, ZERO + kg / M, false);
        assert_eq!(cfg.channels["kg50"].points[i].zero_raw_ref, Some(ZERO));
    }
    assert!(drift(&cfg).abs() < 1e-3, "{}", drift(&cfg));
    assert!(
        rezero_shift_label(&cfg, "kg50", ReadingUnit::Volts, 6, "kg", |_| String::new()).is_none()
    );
    local_refit_channel(&mut cfg, "kg50", "linear").unwrap();
    assert!((slope(&cfg) - M).abs() < 0.5);
}

#[test]
fn legacy_and_new_points_refit_together() {
    let mut cfg = pi_file();
    upsert_point_by_key(&mut cfg, "kg50", 30.0, ZERO + 30.0 / M, false);
    let channel = &cfg.channels["kg50"];
    let root = 0.0019522735_f32;
    assert!(
        channel.points[..6]
            .iter()
            .all(|p| (p.zero_raw_ref.unwrap() - root).abs() < 1e-9)
    );
    assert_eq!(mapped_raw(channel, &channel.points[6]), ZERO + 30.0 / M);
    local_refit_channel(&mut cfg, "kg50", "linear").unwrap();
    assert!((slope(&cfg) - M).abs() < 5.0, "{}", slope(&cfg));
}

#[test]
fn a_zero_capture_moves_points_with_it_only_when_the_regression_is_kept() {
    let mut kept = pi_file();
    set_zero_raw_by_key(&mut kept, "kg50", ZERO + 1.0 / M, true);
    let mut fresh = pi_file();
    set_zero_raw_by_key(&mut fresh, "kg50", ZERO + 1.0 / M, false);
    let at = SelectedCalibrationPoint::Weighted(4);
    let before = plotted_point(&pi_file(), "kg50", at, 0.0029090384, 13.799809).0;
    let moved = plotted_point(&kept, "kg50", at, 0.0029090384, 13.799809).0;
    let still = plotted_point(&fresh, "kg50", at, 0.0029090384, 13.799809).0;
    assert!((moved - before - 1.0 / M).abs() < 1e-9);
    assert!((still - before).abs() < 1e-9);
    // Kept: the fit and the points move together, the refit keeps the slope.
    local_refit_channel(&mut kept, "kg50", "linear").unwrap();
    assert!((slope(&kept) - M).abs() < 0.1);
}

#[test]
fn a_polynomial_card_draws_points_on_its_live_curve() {
    let mut cfg: CalibrationFile = serde_json::from_value(serde_json::json!({
        "extra_channels": {"ch1": {
            "fit": {"type": "poly2", "a": 2.0, "b": 250.0, "c": -125.0},
            "linear": {"m": 250.0, "b": -125.0}, "zero_raw": 0.52,
            "points": [{"expected": 50.0, "raw": 0.698}, {"expected": 200.0, "raw": 1.29}]
        }}
    }))
    .unwrap();
    let at = SelectedCalibrationPoint::Weighted(0);
    let (x, y) = plotted_point(&cfg, "ch1", at, 0.698, 50.0);
    // Moved from the curve's root (0.498016) to the zero.
    assert!((x - (0.698 + 0.52 - 0.498_016)).abs() < 1e-5, "{x}");
    let residual = fit_residual(&cfg, "ch1", at, 0.698, 50.0).unwrap();
    assert!((eval_fit_key(&cfg, "ch1", x).unwrap() - y - residual).abs() < 1e-3);
    // A curve with no crossing near its points: drawn as stored, and said.
    cfg.channels.get_mut("ch1").unwrap().fit.as_mut().unwrap().c = Some(1000.0);
    assert_eq!(plotted_point(&cfg, "ch1", at, 0.698, 50.0).0, 0.698);
    let label =
        rezero_shift_label(&cfg, "ch1", ReadingUnit::Volts, 4, "kg", |_| String::new()).unwrap();
    assert!(label.contains("2 point(s) drawn as stored"), "{label}");
}

#[test]
fn point_references_survive_a_save_round_trip() {
    let mut cfg = pi_file();
    upsert_point_by_key(&mut cfg, "kg50", 30.0, 0.0044, false);
    let json = serde_json::to_value(&cfg).unwrap();
    let point = &json["extra_channels"]["kg50"]["points"][6];
    assert!((point["zero_raw_ref"].as_f64().unwrap() - f64::from(ZERO)).abs() < 1e-9);
    let back: CalibrationFile = serde_json::from_value(json).unwrap();
    assert_eq!(back.channels["kg50"].points[6].zero_raw_ref, Some(ZERO));
    // Points from before the field serialize without it.
    let legacy = serde_json::to_value(pi_file()).unwrap();
    assert!(
        legacy["extra_channels"]["kg50"]["points"][0]
            .get("zero_raw_ref")
            .is_none()
    );
}
