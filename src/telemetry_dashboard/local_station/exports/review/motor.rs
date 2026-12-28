//! Port of GroundStation26 `backend/src/flight_review/motor.rs`. Motor
//! review: the burn report's values with the burn window's load-cell,
//! chamber and tank series. The apogee planner's motor for an applied plan
//! comes precomputed in the bundle (`planner_prediction`).
use super::burn::{self as burn_report, BurnReport, Inputs, Meta};
use super::data::Data;
use super::merge::{Channel, Sample, Source};
use serde::{Deserialize, Serialize};

/// A predicted thrust curve to draw over the measured one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Predicted {
    /// `apogee_planner` (the planner's motor for the applied plan) or
    /// `hybrid_model` (the physics hybrid motor model, when present).
    pub model: String,
    pub label: String,
    pub total_impulse_ns: Option<f64>,
    pub impulse_sigma_ns: Option<f64>,
    pub burn_time_s: Option<f64>,
    pub peak_thrust_n: Option<f64>,
    /// (t s from ignition, thrust N); empty when only the totals are known.
    pub curve: Vec<[f64; 2]>,
    /// (t s, psig) on the curve's time base when the model gives them (the hybrid model does).
    pub tank_psi: Vec<[f64; 2]>,
    pub chamber_psi: Vec<[f64; 2]>,
    /// The model's liquid and vapour burn and the liquid→vapour transition
    /// from ignition, s (the hybrid model gives them).
    pub liquid_burn_s: Option<f64>,
    pub vapor_burn_s: Option<f64>,
    pub transition_s: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Series {
    /// (s from the ignition reference, value) per channel, burn window only.
    pub kg1000_kg: Vec<[f64; 2]>,
    pub kg50_kg: Vec<[f64; 2]>,
    pub chamber_psi: Vec<[f64; 2]>,
    pub tank_psi: Vec<[f64; 2]>,
    /// Where each channel's samples came from: `daq_sd`, `gs_telemetry`,
    /// `htfp_sd`, `htfp_live` or `mixed`. The tank and chamber series fall back
    /// to the HTFP's PT when the station's own (Valve Board, DAQ) have none.
    pub sources: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotorView {
    pub report: Option<BurnReport>,
    /// `saved` (the capture's burn_report.json), `computed` (from this data
    /// and range) or `live` (from the station's live cache).
    pub report_origin: String,
    /// Why there is no report yet (no burn found, no load-cell data).
    pub reason: Option<String>,
    pub simulated: bool,
    pub ignition_ms: Option<i64>,
    /// The burn window (network ms): the default motor export range.
    pub window_from_ms: Option<i64>,
    pub window_to_ms: Option<i64>,
    pub series: Series,
    pub predicted: Option<Predicted>,
    /// The fire archive record, for a fire archive source.
    pub archive: Option<serde_json::Value>,
}

/// Window kept around the ignition reference for the charts (s).
pub(crate) const PRE_S: f64 = 5.0;
pub(crate) const POST_S: f64 = 12.0;
const MAX_POINTS: usize = 2000;

/// GroundStation26 `htfp_chamber_feed` (TEMPORARY): the DAQ chamber channel
/// the HTFP chamber PT is fed into, the fed rows' payload marker and the
/// fed replay rows' sender.
const FED_TYPE: &str = "COMBUSTION_CHAMBER_PRESSURE";
pub(crate) const FED_PAYLOAD: &str = r#"{"fed_from":"HTFP"}"#;
const FED_SD_SENDER: &str = "HTFP_SD";

/// A chamber row the HTFP chamber PT was fed into (TEMPORARY,
/// `htfp_chamber_feed`): not the DAQ chamber PT. The HTFP's own rows
/// (`HTFP_LIVE`) carry the same readings as the HTFP trace.
pub(crate) fn fed_from_htfp(r: &super::data::Row) -> bool {
    r.data_type == FED_TYPE
        && (r.payload.as_deref() == Some(FED_PAYLOAD) || r.sender == FED_SD_SENDER)
}

/// The burn report inputs from review rows: station telemetry (the HTFP live
/// stream included), and the DAQ SD rows a merged source holds (sender
/// `DAQ_SD`). Rows fed from the HTFP into the DAQ chamber channel are left out.
pub(crate) fn inputs(data: &Data, extra_daq: Vec<(Channel, Sample)>) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.set_station_ratings();
    let mut daq = extra_daq;
    for r in data.rows.iter().filter(|r| !fed_from_htfp(r)) {
        if r.sender == super::sd_sender("DAQ") {
            if let Some(channel) = Channel::ALL
                .into_iter()
                .find(|c| c.gs_type().0 == r.data_type)
                && let Some(value) = r.v(0)
            {
                daq.push((
                    channel,
                    Sample {
                        t_ms: r.t_ms,
                        value,
                        source: Source::DaqSd,
                    },
                ));
            }
            continue;
        }
        inputs.push_gs(r.t_ms, &r.data_type, &r.sender, &r.values);
    }
    if !daq.is_empty() {
        inputs.merge_daq(daq);
    }
    inputs.resolve_live();
    inputs
}

fn decimate(points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let step = points.len().div_ceil(MAX_POINTS).max(1);
    let n = points.len();
    points
        .into_iter()
        .enumerate()
        .filter(|(i, _)| i % step == 0 || *i + 1 == n)
        .map(|(_, p)| p)
        .collect()
}

pub(crate) fn channel_key(channel: Channel) -> &'static str {
    match channel {
        Channel::Kg1000 => "kg1000",
        Channel::Kg50 => "kg50",
        Channel::Chamber => "chamber",
        Channel::Tank => "tank",
    }
}

fn series(inputs: &Inputs, t0: i64, burn_end_s: f64) -> Series {
    let mut out = Series::default();
    let (lo, hi) = (
        t0 - (PRE_S * 1000.0) as i64,
        t0 + ((burn_end_s.max(0.0) + POST_S) * 1000.0) as i64,
    );
    for channel in Channel::ALL {
        let window = |samples: &'_ [Sample]| -> Vec<Sample> {
            let mut w: Vec<Sample> = samples
                .iter()
                .filter(|s| s.t_ms >= lo && s.t_ms <= hi)
                .copied()
                .collect();
            w.sort_by_key(|s| s.t_ms);
            w
        };
        let mut w = window(inputs.channels.get(&channel).map_or(&[], Vec::as_slice));
        if w.is_empty() {
            w = match channel {
                Channel::Tank => window(&inputs.htfp_tank),
                Channel::Chamber => window(&inputs.htfp_chamber),
                _ => continue,
            };
        }
        if w.is_empty() {
            continue;
        }
        let source = if w.iter().all(|s| s.source == w[0].source) {
            match w[0].source {
                Source::DaqSd | Source::DaqSdVolts => "daq_sd",
                Source::GsTelemetry => "gs_telemetry",
                Source::HtfpSd => "htfp_sd",
                Source::HtfpLive => "htfp_live",
            }
        } else {
            "mixed"
        };
        out.sources
            .insert(channel_key(channel).into(), source.into());
        let points = decimate(
            w.iter()
                .map(|s| {
                    [
                        ((s.t_ms - t0) as f64).round() / 1000.0,
                        (s.value * 1000.0).round() / 1000.0,
                    ]
                })
                .collect(),
        );
        match channel {
            Channel::Kg1000 => out.kg1000_kg = points,
            Channel::Kg50 => out.kg50_kg = points,
            Channel::Chamber => out.chamber_psi = points,
            Channel::Tank => out.tank_psi = points,
        }
    }
    out
}

/// The physics hybrid motor model's predicted curve for this burn
/// (docs/hybrid-motor-model.md): the report's own prediction, else the
/// calibrated model run for the report's fill reading and ignition tank
/// pressure (saturated N2O at that pressure, a 99 kPa stand). Preferred over
/// the planner's scaled curve.
pub(crate) fn hybrid_model_prediction(report: &BurnReport) -> Option<Predicted> {
    let p = report.predicted.clone().or_else(|| {
        burn_report::predict(
            report.fill_at_ignition_kg?,
            report.tank_psi_at_ignition?,
            99_000.0,
        )
        .ok()
    })?;
    let sigma = SPEC_FIT_IMPULSE_SIGMA_REL;
    Some(Predicted {
        model: "hybrid_model".into(),
        label: format!(
            "{} ({} grain, fill {:.2} kg, tank {:.1} °C)",
            p.provider_label.as_deref().unwrap_or("Hybrid motor model"),
            p.grain,
            p.fill_kg,
            p.tank_c
        ),
        total_impulse_ns: Some((p.impulse_ns * 10.0).round() / 10.0),
        impulse_sigma_ns: Some((p.impulse_ns * sigma * 10.0).round() / 10.0),
        burn_time_s: Some((p.burn_time_s * 100.0).round() / 100.0),
        peak_thrust_n: Some((p.peak_thrust_n * 10.0).round() / 10.0),
        curve: p.curve,
        tank_psi: p.tank_curve,
        chamber_psi: p.chamber_curve,
        liquid_burn_s: p.liquid_burn_s,
        vapor_burn_s: p.vapor_burn_s,
        transition_s: p.transition_s,
    })
}

/// GroundStation26 `apogee_planner::hybrid_fit::spec_fit().impulse_sigma_rel`.
const SPEC_FIT_IMPULSE_SIGMA_REL: f64 = 0.1;

/// `planner`: the station's `planner_prediction` of the applied plan.
pub(crate) fn prediction(
    report: Option<&BurnReport>,
    planner: Option<&Predicted>,
) -> Option<Predicted> {
    report
        .and_then(hybrid_model_prediction)
        .or_else(|| planner.cloned())
}

pub(crate) struct Context<'a> {
    pub id: String,
    pub label: String,
    pub mode: String,
    pub simulated: bool,
    pub created_ms: i64,
    /// A report already saved for this data (used unless a range is chosen).
    pub saved: Option<BurnReport>,
    pub plan: Option<&'a Predicted>,
    pub extra_daq: Vec<(Channel, Sample)>,
    pub archive: Option<serde_json::Value>,
}

/// Builds the motor view; `None` when the data has no motor channels at all.
pub(crate) fn view(data: &Data, ctx: Context<'_>) -> Option<MotorView> {
    let inputs = inputs(data, ctx.extra_daq);
    let fire_curve: Vec<[f64; 2]> = data
        .of_type(super::THRUST_TYPE)
        .filter_map(|r| Some([r.t_ms as f64, r.v(0)?]))
        .collect();
    if inputs.channels.is_empty() && fire_curve.is_empty() && ctx.saved.is_none() {
        return None;
    }
    let mut out = MotorView {
        simulated: ctx.simulated,
        archive: ctx.archive,
        ..MotorView::default()
    };
    let computed = burn_report::compute(
        &inputs,
        Meta {
            id: ctx.id.clone(),
            capture_id: None,
            capture_label: ctx.label.clone(),
            mode: ctx.mode.clone(),
            simulated: ctx.simulated,
            created_ms: ctx.created_ms,
        },
    );
    let report = match (ctx.saved, computed) {
        (Some(saved), _) => {
            out.report_origin = "saved".into();
            Some(saved)
        }
        (None, Ok(report)) => {
            out.report_origin = "computed".into();
            Some(report)
        }
        (None, Err(reason)) => {
            out.reason = Some(reason);
            None
        }
    };
    if let Some(r) = &report {
        out.ignition_ms = Some(r.ignition_ms);
        let end = if r.burn_end_s > 0.0 {
            r.burn_end_s
        } else {
            r.burn_time_s + 0.5
        };
        out.window_from_ms = Some(r.ignition_ms - (PRE_S * 1000.0) as i64);
        out.window_to_ms = Some(r.ignition_ms + ((end + POST_S) * 1000.0) as i64);
        out.series = series(&inputs, r.ignition_ms, end);
        out.simulated |= r.simulated;
    } else if let (Some(first), Some(last)) = (fire_curve.first(), fire_curve.last()) {
        // A fire archive entry without its capture: its saved curve.
        out.window_from_ms = Some(first[0] as i64);
        out.window_to_ms = Some(last[0] as i64);
    } else if let Some(latest) = inputs.channels.values().flatten().map(|s| s.t_ms).max() {
        // No report yet (the burn is still going, or no burn): the raw
        // channels around the last main valve opening, else the last 20 s.
        let t0 = inputs
            .valve_open_ms
            .iter()
            .copied()
            .filter(|t| *t <= latest)
            .max();
        let zero = t0.unwrap_or(latest - 15_000);
        out.ignition_ms = t0;
        out.window_from_ms = Some(zero - (PRE_S * 1000.0) as i64);
        out.window_to_ms = Some(latest);
        out.series = series(
            &inputs,
            zero,
            ((latest - zero) as f64 / 1000.0 - POST_S).max(0.0),
        );
    }
    out.predicted = prediction(report.as_ref(), ctx.plan);
    out.report = report.map(BurnReport::with_comparison);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::super::data::Row;
    use super::*;

    /// The rows the station fed from the HTFP chamber PT into the DAQ chamber
    /// channel (TEMPORARY) are not the DAQ's: the review reads the HTFP's own
    /// `HTFP_LIVE` chamber readings as the HTFP trace instead.
    #[test]
    fn fed_chamber_rows_are_not_the_daq_chamber_pt() {
        let row = |t_ms: i64,
                   data_type: &str,
                   sender: &str,
                   values: Vec<Option<f64>>,
                   payload: Option<&str>| Row {
            t_ms,
            data_type: data_type.into(),
            sender: sender.into(),
            values,
            payload: payload.map(str::to_owned),
        };
        let mut data = Data::default();
        for i in 0..100 {
            let t = 1_000 + i * 20;
            data.rows.push(row(
                t,
                "COMBUSTION_CHAMBER_PRESSURE",
                "DAQ",
                vec![Some(999.0)],
                Some(FED_PAYLOAD),
            ));
            data.rows.push(row(
                t,
                "COMBUSTION_CHAMBER_PRESSURE",
                "HTFP_SD",
                vec![Some(998.0)],
                None,
            ));
            data.rows.push(row(
                t,
                "HTFP_LIVE",
                "HTFP",
                vec![Some(1.0), None, Some(1.0), None, Some(350.0)],
                None,
            ));
        }
        // A DAQ row of its own stays the DAQ's.
        data.rows.push(row(
            5_000,
            "COMBUSTION_CHAMBER_PRESSURE",
            "DAQ",
            vec![Some(12.0)],
            Some("[]"),
        ));
        let inputs = inputs(&data, Vec::new());
        let daq = &inputs.channels[&Channel::Chamber];
        assert_eq!(daq.len(), 1);
        assert_eq!(daq[0].value, 12.0);
        assert_eq!(inputs.htfp_chamber.len(), 100);
        assert!(
            inputs
                .htfp_chamber
                .iter()
                .all(|s| s.value == 350.0 && s.source == Source::HtfpLive)
        );
        assert!(
            inputs.channels[&Channel::Kg1000]
                .iter()
                .all(|s| s.source == Source::HtfpLive)
        );
    }
}
