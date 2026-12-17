//! The Calibration Fit card draws points, line and zero in one reference
//! (fit_view.rs). The cases are the calibrations on station 474e9dad on
//! 2026-12-16: KG50 on P6 re-zeroed 6.27 kg off its fit, KG1000, and the
//! HTFP cells.
use super::calibration_capture::ReadingUnit;
use super::{
    CalibrationFile, CalibrationPoint, ChannelLinear, FitMeta, GenericCalibrationChannel,
    SelectedCalibrationPoint, eval_fit_key, fit_details_text_voltage, fit_residual, fit_samples,
    plotted_point, point_fit_text, points_zero, recalibration_suggestion, rezero_offset,
    rezero_shift_label,
};
use std::collections::BTreeMap;

struct Case {
    key: &'static str,
    m: f32,
    b: f32,
    zero: f32,
    points: &'static [(f32, f32)], // (raw V, known kg)
    offset: f32,                   // what the fit reads at the zero
}

const KG50: Case = Case {
    key: "kg50",
    m: 14693.906,
    b: -28.686523,
    zero: 0.0023790319,
    points: &[
        (0.0036034803, 24.005638),
        (0.0036043602, 25.139618),
        (0.0035247714, 22.871656),
        (0.0032226066, 18.335733),
        (0.0029090384, 13.799809),
        (0.0021049397, 2.46),
    ],
    offset: 6.2707,
};
const KG1000: Case = Case {
    key: "ch1",
    m: 231626.23,
    b: -1.3745,
    zero: -1.8786684e-06,
    points: &[
        (0.0005334, 122.4),
        (0.0004453, 102.0),
        (0.00036, 81.6),
        (0.0002724, 61.2),
        (0.0001818, 40.8),
        (9.14e-05, 20.4),
    ],
    offset: -1.8096,
};
const HTFP_KG50: Case = Case {
    key: "htfp_kg50",
    m: 8903.26,
    b: -14.0965,
    zero: 0.00158118,
    points: &[
        (0.004644569, 27.215542),
        (0.0041221692, 22.679619),
        (0.0028630977, 11.339809),
    ],
    offset: -0.0188,
};
const HTFP_KG1000: Case = Case {
    key: "htfp_kg1000",
    m: 154595.2,
    b: -0.15243293,
    zero: 2.562677e-06,
    points: &[
        (0.00079154328, 122.4),
        (0.0006646933, 102.0),
        (0.00052918639, 81.6),
        (0.00039348149, 61.2),
        (0.00026206984, 40.8),
        (0.00013447310, 20.4),
    ],
    offset: 0.2437,
};

fn cfg(case: &Case) -> CalibrationFile {
    let mut channels = BTreeMap::new();
    channels.insert(
        case.key.to_string(),
        GenericCalibrationChannel {
            linear: ChannelLinear {
                m: Some(case.m),
                b: Some(case.b),
            },
            zero_raw: Some(case.zero),
            points: case
                .points
                .iter()
                .map(|(raw, expected)| CalibrationPoint {
                    raw: *raw,
                    expected: *expected,
                    ..Default::default()
                })
                .collect(),
            fit: Some(FitMeta {
                fit_type: Some("linear".into()),
                ..Default::default()
            }),
            zero_changed_ms: Some(1_797_000_000_000),
        },
    );
    CalibrationFile {
        channels,
        ..Default::default()
    }
}

/// The slope and intercept the equation text states.
fn stated_line(text: &str) -> (f32, f32) {
    let number = |after: &str| -> f32 {
        let start = text
            .find(after)
            .unwrap_or_else(|| panic!("{after} in {text}"))
            + after.len();
        text[start..]
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    (number("slope "), number("intercept "))
}

fn check_one_reference(case: &Case, cfg: &CalibrationFile, zero: f32) {
    let key = case.key;
    // (b) The line reads 0 kg at the zero.
    assert!(eval_fit_key(cfg, key, zero).unwrap().abs() < 2e-3, "{key}");
    for (i, (raw, expected)) in case.points.iter().enumerate() {
        // (a) Each drawn point is on the drawn line by its fit residual.
        let at = SelectedCalibrationPoint::Weighted(i);
        let (x, y) = plotted_point(cfg, key, at, *raw, *expected);
        let residual = fit_residual(cfg, key, at, *raw, *expected).unwrap();
        assert!(
            residual.abs() < 1.0,
            "{key} {expected}: fit residual {residual}"
        );
        let on_line = eval_fit_key(cfg, key, x).unwrap() - y;
        assert!(
            (on_line - residual).abs() < 2e-3,
            "{key} {expected}: {on_line} vs {residual}"
        );
    }
    // (c) The equation text evaluates to the drawn line.
    let text = fit_details_text_voltage(cfg, key, ReadingUnit::Volts).unwrap();
    let (m, b) = stated_line(&text);
    for v in [zero, case.points[0].0, case.points[case.points.len() - 1].0] {
        let drawn = eval_fit_key(cfg, key, v).unwrap();
        assert!((m * v + b - drawn).abs() < 2e-3, "{key}: {text}");
    }
    // (d) No clamp: the line keeps its slope below 0 kg, left of the zero.
    let span = case.points[0].0 - zero;
    let samples = fit_samples(cfg, key, zero - span.abs(), zero + span.abs(), 41);
    assert_eq!(samples.len(), 41);
    assert!(samples.iter().any(|(_, y)| *y < -1.0), "{key}");
    for pair in samples.windows(2) {
        let slope = (pair[1].1 - pair[0].1) / (pair[1].0 - pair[0].0);
        assert!(
            (slope - case.m).abs() / case.m < 1e-3,
            "{key}: slope {slope}"
        );
    }
}

#[test]
fn points_line_and_zero_share_the_re_zeroed_reference() {
    for case in [&KG50, &KG1000, &HTFP_KG50, &HTFP_KG1000] {
        let cfg = cfg(case);
        let offset = rezero_offset(&cfg, case.key);
        assert!(
            (offset - case.offset).abs() < 1e-3,
            "{}: {offset}",
            case.key
        );
        check_one_reference(case, &cfg, case.zero);

        // (e) A further re-zero (only the zero moves, as the station's does):
        // points and line move together, slope and residuals kept.
        let mut moved = cfg.clone();
        let zero = case.zero + 0.0001;
        moved.channels.get_mut(case.key).unwrap().zero_raw = Some(zero);
        check_one_reference(case, &moved, zero);
        for (i, (raw, expected)) in case.points.iter().enumerate() {
            let at = SelectedCalibrationPoint::Weighted(i);
            let before = plotted_point(&cfg, case.key, at, *raw, *expected);
            let after = plotted_point(&moved, case.key, at, *raw, *expected);
            assert!((after.0 - before.0 - 0.0001).abs() < 1e-8, "{}", case.key);
            assert_eq!(after.1, before.1);
        }
    }
}

#[test]
fn kg50_card_names_the_offset_and_live_readings() {
    let cfg = cfg(&KG50);
    let text = fit_details_text_voltage(&cfg, "kg50", ReadingUnit::Millivolts).unwrap();
    assert!(
        text.contains("intercept -34.957")
            && text.contains("after the re-zero (fit b -28.6865 kg, re-zero offset -6.2707 kg)")
            && text.contains("zero 2.3790 mV"),
        "{text}"
    );
    let label = rezero_shift_label(&cfg, "kg50", ReadingUnit::Millivolts, 6, "kg", |_| {
        "2026-12-14 21:20".into()
    })
    .unwrap();
    assert_eq!(
        label,
        "Points moved to the current zero (+0.4268 mV = 6.271 kg since they were captured, zero changed on 2026-12-14 21:20; points without a stored zero are relative to where the fit reads 0)"
    );
    // The 2.46 kg point: fit residual -0.217 kg, reads -4.027 kg live now.
    let row = point_fit_text(
        &cfg,
        "kg50",
        SelectedCalibrationPoint::Weighted(5),
        0.0021049397,
        2.46,
        " · ",
        "kg",
    );
    assert_eq!(
        row,
        " · fit residual -0.217 kg · reads -4.027 kg now (-6.487)"
    );
    // 6.27 kg is over the default 2 kg: suggest recalibrating; KG1000's
    // 1.81 kg is not.
    let drift = |c: &CalibrationFile, key: &str| points_zero(c, key).unwrap().drift;
    assert!((drift(&cfg, "kg50") - 6.2707).abs() < 1e-3);
    assert!(recalibration_suggestion(drift(&cfg, "kg50"), Some(2.0), "kg").is_some());
    let kg1000 = self::cfg(&KG1000);
    assert!(recalibration_suggestion(drift(&kg1000, "ch1"), Some(2.0), "kg").is_none());
    assert!(recalibration_suggestion(6.27, None, "kg").is_none());
}

#[test]
fn a_zero_on_the_fit_draws_points_where_they_were_captured() {
    // A calibration whose zero is one of its points: no offset, no shift.
    let mut cfg = cfg(&KG50);
    let channel = cfg.channels.get_mut("kg50").unwrap();
    channel.zero_raw = Some(28.686523 / 14693.906);
    assert!(rezero_offset(&cfg, "kg50").abs() < 1e-4);
    let at = SelectedCalibrationPoint::Weighted(4);
    let (x, y) = plotted_point(&cfg, "kg50", at, 0.0029090384, 13.799809);
    assert!((x - 0.0029090384).abs() < 1e-8 && y == 13.799809);
    assert!(
        rezero_shift_label(&cfg, "kg50", ReadingUnit::Volts, 6, "kg", |_| String::new()).is_none()
    );
    let text = fit_details_text_voltage(&cfg, "kg50", ReadingUnit::Volts).unwrap();
    assert!(!text.contains("re-zero"), "{text}");
}
