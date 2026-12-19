//! What each channel of a burn received (GroundStation26 `channels[]`,
//! docs/backend-contract.md "Merged data and gaps"): the sources (SD file
//! or radio), the sample rate, and the gaps no source covers.
use super::trace_source_name;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct SourceRows {
    pub source: String,
    /// `sd` or `radio`.
    pub kind: String,
    pub rows: u64,
    pub rate_hz: Option<f64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Gap {
    pub from_s: f64,
    pub to_s: f64,
    pub duration_s: f64,
    pub overlaps_burn: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ChannelRecord {
    pub channel: String,
    pub label: String,
    pub primary_source: String,
    pub sources: Vec<SourceRows>,
    pub rows: u64,
    pub effective_rate_hz: f64,
    pub gaps: Vec<Gap>,
    pub longest_gap_s: f64,
    pub gap_overlaps_burn: bool,
    /// One line per gap from the station, shown as given.
    pub summary: Vec<String>,
}

fn rate(hz: Option<f64>) -> String {
    match hz {
        Some(hz) if hz >= 10.0 => format!(" {hz:.0} Hz"),
        Some(hz) if hz > 0.0 => format!(" {hz:.1} Hz"),
        _ => String::new(),
    }
}

/// One row per channel ("Tank PT": "Valve Board telemetry 50 Hz, DAQ SD
/// file 250 Hz; 82 Hz received") and the station's gap lines as notes.
pub(crate) fn rows(channels: &[ChannelRecord]) -> (Vec<(String, String)>, Vec<String>) {
    let mut rows = Vec::new();
    let mut notes = Vec::new();
    for c in channels.iter().filter(|c| c.rows > 0) {
        let sources: Vec<String> = c
            .sources
            .iter()
            .filter(|s| s.rows > 0)
            .map(|s| format!("{}{}", trace_source_name(&s.source), rate(s.rate_hz)))
            .collect();
        let mut value = sources.join(", ");
        value.push_str(&format!(
            "; {} received",
            rate(Some(c.effective_rate_hz)).trim()
        ));
        if !c.gaps.is_empty() {
            let n = c.gaps.len();
            value.push_str(&format!(
                "; {n} gap{}, longest {:.2} s",
                if n == 1 { "" } else { "s" },
                c.longest_gap_s
            ));
        }
        let label = if c.label.trim().is_empty() {
            c.channel.clone()
        } else {
            c.label.clone()
        };
        rows.push((label, value));
        notes.extend(c.summary.iter().filter(|l| !l.trim().is_empty()).cloned());
    }
    (rows, notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn channels_show_their_sources_rates_and_gaps() {
        let channels: Vec<ChannelRecord> = serde_json::from_value(json!([
            {"channel": "kg1000", "label": "1000 kg load cell", "unit": "kg", "primary_source": "daq_sd",
             "sources": [{"source": "daq_sd", "kind": "sd", "rows": 39000, "rate_hz": 1000.0},
                         {"source": "daq_telemetry", "kind": "radio", "rows": 12, "rate_hz": 50.0}],
             "rows": 39012, "effective_rate_hz": 975.3, "sample_rate_hz": 1000.0, "gaps": [],
             "longest_gap_s": 0.0, "gap_overlaps_burn": false, "filled": [], "filled_spans": 3, "summary": []},
            {"channel": "tank", "label": "Tank PT", "unit": "psig", "primary_source": "valve_board_telemetry",
             "sources": [{"source": "valve_board_telemetry", "kind": "radio", "rows": 1500, "rate_hz": 50.0}],
             "rows": 1500, "effective_rate_hz": 37.5,
             "gaps": [{"from_ms": 1, "to_ms": 2, "from_s": -6.63, "to_s": 2.16, "duration_s": 8.79, "overlaps_burn": true}],
             "longest_gap_s": 8.79, "gap_overlaps_burn": true,
             "summary": ["Tank PT not received T-6.63 s … T+2.16 s (8.79 s), during the burn"]}
        ]))
        .unwrap();
        let (rows, notes) = rows(&channels);
        assert_eq!(rows[0].0, "1000 kg load cell");
        assert_eq!(
            rows[0].1,
            "DAQ SD file 1000 Hz, DAQ telemetry 50 Hz; 975 Hz received"
        );
        assert_eq!(
            rows[1].1,
            "Valve Board telemetry 50 Hz; 38 Hz received; 1 gap, longest 8.79 s"
        );
        assert_eq!(
            notes,
            vec!["Tank PT not received T-6.63 s … T+2.16 s (8.79 s), during the burn"]
        );
        assert!(
            super::rows(&[]).0.is_empty(),
            "older reports have no channels"
        );
    }

    #[test]
    fn the_station_fixture_report_carries_its_channels() {
        let summary = crate::backend_contract::fixture("replay-bundle/review/fire-burn-summary");
        let report: super::super::Report =
            serde_json::from_value(summary["motor"]["report"].clone()).unwrap();
        let (rows, _) = rows(&report.channels);
        assert!(rows.iter().any(|(label, value)| label == "1000 kg load cell" && value.contains("DAQ SD file")), "{rows:?}");
    }
}
