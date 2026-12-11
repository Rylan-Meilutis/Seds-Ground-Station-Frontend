//! Display units for schema-defined fields. Draft requests keep the worker's unit.

#[derive(Clone, Copy)]
pub(super) struct DisplayUnit<'a> {
    pub label: &'a str,
    scale: f64,
    offset: f64,
}

impl<'a> DisplayUnit<'a> {
    pub fn new(unit: &'a str, metric: bool) -> Self {
        let (label, scale, offset) = match (unit, metric) {
            ("degC" | "°C", false) => ("°F", 1.8, 32.0),
            ("degC", true) => ("°C", 1.0, 0.0),
            ("m", false) => ("ft", 1.0 / 0.3048, 0.0),
            ("mm", false) => ("in", 1.0 / 25.4, 0.0),
            ("mm2" | "mm²", false) => ("in²", 1.0 / (25.4 * 25.4), 0.0),
            ("m/s", false) => ("ft/s", 1.0 / 0.3048, 0.0),
            ("m/s2" | "m/s²", false) => ("ft/s²", 1.0 / 0.3048, 0.0),
            ("kg", false) => ("lb", 1.0 / 0.453_592_37, 0.0),
            ("kg/s", false) => ("lb/s", 1.0 / 0.453_592_37, 0.0),
            ("N", false) => ("lbf", 1.0 / 4.448_221_615_260_5, 0.0),
            ("N s" | "N·s", false) => ("lbf·s", 1.0 / 4.448_221_615_260_5, 0.0),
            ("ms", _) => ("s", 0.001, 0.0),
            _ => (unit, 1.0, 0.0),
        };
        Self {
            label,
            scale,
            offset,
        }
    }

    pub fn display(self, value: f64) -> f64 {
        value * self.scale + self.offset
    }

    pub fn wire_text(self, text: &str) -> String {
        let Ok(value) = text.trim().parse::<f64>() else {
            return text.to_owned();
        };
        if self.scale == 1.0 && self.offset == 0.0 {
            return text.to_owned();
        }
        ((value - self.offset) / self.scale).to_string()
    }

    pub fn value_text(self, value: f64, digits: Option<usize>) -> String {
        let value = self.display(value);
        if !value.is_finite() {
            return "No result".to_owned();
        }
        if self.label == "s" && value >= 60.0 {
            let seconds = value.round() as u64;
            return format!("{} min {} s", seconds / 60, seconds % 60);
        }
        let number = match digits {
            Some(digits) => format!("{value:.*}", digits.min(15)),
            None => compact(value),
        };
        format!("{number} {}", self.label).trim_end().to_owned()
    }
}

pub(super) const NO_GAUGE: &str = "Gauge pressure unavailable.";
pub(super) const NO_ABSOLUTE: &str = "Absolute pressure unavailable.";

pub(super) fn compact(value: f64) -> String {
    if value != 0.0 && (value.abs() < 0.000_001 || value.abs() >= 1e12) {
        return format!("{value:.5e}");
    }
    let text = format!("{value:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_round_trips_display_units() {
        let unit = DisplayUnit::new("degC", false);
        assert_eq!(unit.value_text(20.0, Some(1)), "68.0 °F");
        assert_eq!(unit.wire_text("68"), "20");
        assert_eq!(unit.wire_text(""), "");
        assert_eq!(DisplayUnit::new("custom", false).wire_text("1."), "1.");
    }

    #[test]
    fn durations_and_private_reference_are_never_guessed() {
        assert_eq!(
            DisplayUnit::new("ms", true).value_text(86_000.0, None),
            "1 min 26 s"
        );
        assert_eq!(
            DisplayUnit::new("psia", false).value_text(6.0, None),
            "6 psia"
        );
    }
}
