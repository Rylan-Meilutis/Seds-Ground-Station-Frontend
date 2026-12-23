//! The apogee band as the station serves it (GroundStation26
//! docs/flight-predictor.md, "Apogee band"): its ends at a stated confidence
//! and, behind an (i), the inputs with their spread, source and share. Nothing
//! here knows the vehicle: labels, spreads and sources are the station's.
//! Altitudes follow the station's `display_unit` ("ft" or "m").
use serde_json::Value;

const M_PER_FT: f64 = 0.3048;

/// The served altitude unit: "ft" or "m" (anything else is metres).
pub(in crate::telemetry_dashboard) fn unit_of(status: &Value) -> &'static str {
    if status["display_unit"].as_str() == Some("ft") {
        "ft"
    } else {
        "m"
    }
}

/// Metres as text in the unit ("9998 ft"), "—" when missing.
pub(in crate::telemetry_dashboard) fn altitude(v: &Value, unit: &str) -> String {
    v.as_f64()
        .filter(|x| x.is_finite())
        .map(|m| altitude_m(m, unit))
        .unwrap_or_else(|| "—".into())
}

fn altitude_m(m: f64, unit: &str) -> String {
    if unit == "ft" {
        format!(
            "{} ft",
            crate::telemetry_dashboard::number_text::grouped(m / M_PER_FT, 0)
        )
    } else {
        format!(
            "{} m",
            crate::telemetry_dashboard::number_text::grouped(m, 0)
        )
    }
}

fn number(m: f64, unit: &str) -> String {
    if unit == "ft" {
        crate::telemetry_dashboard::number_text::grouped(m / M_PER_FT, 0)
    } else {
        crate::telemetry_dashboard::number_text::grouped(m, 0)
    }
}

/// " (7363–12367 ft, 90 %)" from a flight's `apogee_band` (else its
/// `apogee_band_m` ends without a confidence); empty without either.
pub(in crate::telemetry_dashboard) fn band_suffix(flight: &Value, unit: &str) -> String {
    let b = &flight["apogee_band"];
    if let (Some(lo), Some(hi)) = (b["low_m"].as_f64(), b["high_m"].as_f64()) {
        let conf = b["confidence"].as_f64().unwrap_or(0.0) * 100.0;
        return format!(
            " ({}–{} {unit}, {conf:.0} %)",
            number(lo, unit),
            number(hi, unit)
        );
    }
    let old = &flight["apogee_band_m"];
    match (old["p05"].as_f64(), old["p95"].as_f64()) {
        (Some(lo), Some(hi)) => format!(" ({}–{} {unit})", number(lo, unit), number(hi, unit)),
        _ => String::new(),
    }
}

/// The (i) text: what the interval means, its inputs largest share first,
/// and how it was computed. None without a served band.
pub(in crate::telemetry_dashboard) fn band_info(flight: &Value, unit: &str) -> Option<String> {
    let b = &flight["apogee_band"];
    let (lo, hi) = (b["low_m"].as_f64()?, b["high_m"].as_f64()?);
    let conf = b["confidence"].as_f64().unwrap_or(0.0) * 100.0;
    let mut paras = vec![format!(
        "{conf:.0} % interval: {} to {}. The apogee lands in it with {conf:.0} % probability if the inputs below are as uncertain as stated (1σ {}).",
        altitude_m(lo, unit),
        altitude_m(hi, unit),
        b["sigma_m"]
            .as_f64()
            .map(|s| altitude_m(s, unit))
            .unwrap_or_else(|| "—".into())
    )];
    if let Some(label) = flight["apogee_label"].as_str().filter(|l| !l.is_empty()) {
        paras.push(format!("Centre: {label}."));
    }
    let rows: Vec<String> = b["contributors"]
        .as_array()
        .map(|cs| {
            cs.iter()
                .map(|c| {
                    format!(
                        "{} {}{}: {:.0} % of the spread (±{} each way). {}",
                        c["label"].as_str().unwrap_or(""),
                        c["spread"].as_str().unwrap_or(""),
                        if c["measured"] == true {
                            ", measured"
                        } else {
                            ""
                        },
                        c["share"].as_f64().unwrap_or(0.0) * 100.0,
                        c["sigma_m"]
                            .as_f64()
                            .map(|s| altitude_m(s, unit))
                            .unwrap_or_else(|| "—".into()),
                        c["source"].as_str().unwrap_or("")
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if !rows.is_empty() {
        paras.push("Inputs, largest share first:".into());
        paras.extend(rows);
    }
    if let Some(m) = b["method"].as_str() {
        let motor = flight["motor_model"].as_str().filter(|m| !m.is_empty());
        paras.push(match motor {
            Some(motor) => format!("Motor model: {motor}. Method: {m}."),
            None => format!("Method: {m}."),
        });
    }
    Some(paras.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn flight() -> Value {
        json!({
            "apogee_m": 3052.0,
            "apogee_label": "Apogee at the fill solved for the target (equals the target by construction)",
            "motor_model": "physics",
            "apogee_band_m": {"p05": 2244.0, "p95": 3770.0},
            "apogee_band": {
                "confidence": 0.9, "low_m": 2244.0, "high_m": 3770.0, "nominal_m": 3052.0, "sigma_m": 461.0,
                "method": "90 % interval", "flights": 19,
                "contributors": [
                    {"key": "impulse", "label": "Motor impulse", "spread": "±10.3 %", "source": "static fire",
                     "measured": false, "minus_m": 2600.0, "plus_m": 3500.0, "sigma_m": 451.0, "share": 0.956},
                    {"key": "fill", "label": "Loaded fill", "spread": "±0.12 kg", "source": "fill cell",
                     "measured": true, "minus_m": 3000.0, "plus_m": 3100.0, "sigma_m": 53.0, "share": 0.013}
                ]
            }
        })
    }

    #[test]
    fn the_band_states_its_confidence_in_the_served_unit() {
        let f = flight();
        assert_eq!(band_suffix(&f, "m"), " (2,244–3,770 m, 90 %)");
        assert_eq!(band_suffix(&f, "ft"), " (7,362–12,369 ft, 90 %)");
        let mut old = f.clone();
        old["apogee_band"] = Value::Null;
        assert_eq!(band_suffix(&old, "m"), " (2,244–3,770 m)");
        assert_eq!(band_suffix(&json!({}), "m"), "");
        assert_eq!(unit_of(&json!({"display_unit": "ft"})), "ft");
        assert_eq!(unit_of(&json!({})), "m");
        assert_eq!(altitude(&json!(3048.0), "ft"), "10,000 ft");
    }

    #[test]
    fn the_info_lists_the_inputs_with_their_shares_and_sources() {
        let text = band_info(&flight(), "m").unwrap();
        assert!(
            text.starts_with("90 % interval: 2,244 m to 3,770 m."),
            "{text}"
        );
        assert!(
            text.contains(
                "Motor impulse ±10.3 %: 96 % of the spread (±451 m each way). static fire"
            )
        );
        assert!(text.contains("Loaded fill ±0.12 kg, measured: 1 %"));
        assert!(text.contains("equals the target by construction"));
        assert!(text.contains("Motor model: physics."));
        assert!(band_info(&json!({}), "m").is_none());
    }
}
