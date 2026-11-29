//! Dashboard cards and the default card set.
use super::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::telemetry_dashboard) struct Card {
    /// Stable identity used by per-phase profiles. Assigned on load.
    #[serde(default)]
    pub(super) id: String,
    #[serde(default)]
    pub(super) pinned: bool,
    #[serde(default)]
    pub(super) stream_id: String,
    #[serde(default = "default_width")]
    pub(super) width: String,
    #[serde(default = "default_precision")]
    pub(super) precision: usize,
    pub(super) label: String,
    pub(super) section: String,
    pub(super) data_type: String,
    pub(super) sender: String,
    pub(super) index: usize,
    pub(super) unit: String,
    pub(super) display: String,
    pub(super) min: f32,
    pub(super) max: f32,
    pub(super) visible: bool,
}

pub(super) fn default_width() -> String {
    "normal".into()
}

pub(super) fn default_precision() -> usize {
    2
}

pub(super) fn defaults() -> Vec<Card> {
    let mut cards = Vec::new();
    for (section, label, dt, sender, index, unit, max, display) in [
        (
            "Fill System",
            "50 kg loadcell",
            "LOADCELL_50_WEIGHT_KG",
            "DAQ",
            0,
            "kg",
            50.0,
            "trend",
        ),
        (
            "Fill System",
            "1000 kg loadcell",
            "LOADCELL_WEIGHT_KG",
            "DAQ",
            0,
            "kg",
            1000.0,
            "trend",
        ),
        (
            "Fill System",
            "Chamber pressure",
            "COMBUSTION_CHAMBER_PRESSURE",
            "DAQ",
            0,
            "psig",
            1000.0,
            "gauge",
        ),
        (
            "Fill System",
            "Ox tank pressure",
            "OX_TANK_PRESSURE",
            "VB",
            0,
            "psi",
            1000.0,
            "gauge",
        ),
        (
            "Fill System",
            "Fill level",
            "LOADCELL_FILL_PERCENT",
            "DAQ",
            0,
            "%",
            100.0,
            "bar",
        ),
        (
            "Fill System",
            "Fill box battery",
            "BATTERY_VOLTAGE",
            "GB",
            0,
            "V",
            16.8,
            "number",
        ),
        (
            "Fill System",
            "Valve board battery",
            "BATTERY_VOLTAGE",
            "VB",
            0,
            "V",
            16.8,
            "number",
        ),
        (
            "Fill System",
            "Pilot",
            "VALVE_STATE",
            "",
            0,
            "",
            1.0,
            "state",
        ),
        (
            "Fill System",
            "Vent",
            "VALVE_STATE",
            "",
            1,
            "",
            1.0,
            "state",
        ),
        (
            "Fill System",
            "Dump",
            "VALVE_STATE",
            "",
            2,
            "",
            1.0,
            "state",
        ),
        (
            "Fill System",
            "Nitrogen",
            "VALVE_STATE",
            "",
            4,
            "",
            1.0,
            "state",
        ),
        (
            "Fill System",
            "Nitrous",
            "VALVE_STATE",
            "",
            5,
            "",
            1.0,
            "state",
        ),
        (
            "Avionics",
            "AV bay battery",
            "BATTERY_VOLTAGE",
            "PB",
            0,
            "V",
            16.8,
            "gauge",
        ),
        (
            "Avionics",
            "Battery current",
            "BATTERY_CURRENT",
            "PB",
            0,
            "A",
            20.0,
            "number",
        ),
        (
            "Avionics",
            "GPS satellites",
            "GPS_SATELLITE_NUMBER",
            "RF",
            0,
            "",
            30.0,
            "number",
        ),
        (
            "Avionics",
            "Barometer",
            "BAROMETER_DATA",
            "FC",
            0,
            "",
            1200.0,
            "trend",
        ),
    ] {
        cards.push(Card {
            id: default_card_id(section, label, dt, index),
            pinned: false,
            stream_id: String::new(),
            width: default_width(),
            precision: 2,
            section: section.into(),
            label: label.into(),
            data_type: dt.into(),
            sender: sender.into(),
            index,
            unit: unit.into(),
            display: display.into(),
            min: 0.0,
            max,
            visible: true,
        });
    }
    cards.extend(flight_cards());
    cards
}

pub(super) fn default_card_id(section: &str, label: &str, data_type: &str, index: usize) -> String {
    let slug: String = format!("{section}-{label}-{data_type}-{index}")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    slug.split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}
