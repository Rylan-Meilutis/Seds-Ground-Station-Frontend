use super::{UrlConfig, layout::ThemeConfig};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod config;
pub(crate) use config::*;
mod replay_files;
pub(in crate::telemetry_dashboard) use replay_files::*;

#[cfg(test)]
mod phase_version_tests {
    use super::*;

    #[test]
    fn new_phase_maps_are_versioned_and_legacy_responses_remain_compatible() {
        let fresh = VehicleVisualizationConfig::default();
        assert_eq!(fresh.flight_phase_version, 1);
        let value = serde_json::to_value(&fresh).unwrap();
        assert_eq!(value["flight_phase_version"], 1);
        let restored: VehicleVisualizationConfig = serde_json::from_value(value).unwrap();
        assert_eq!(restored.flight_phase_version, 1);
        let legacy: VehicleVisualizationConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.flight_phase_version, 0);
        assert!(
            serde_json::to_value(legacy)
                .unwrap()
                .get("flight_phase_version")
                .is_none()
        );
    }
}

pub(in crate::telemetry_dashboard) fn percent_component(value: &str) -> String {
    const HEX: &[u8] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 15) as usize] as char);
        }
    }
    out
}
/// The 3D replay page: the Map page's map with a replay clock and timeline (replay_view.rs).
#[component]
pub(crate) fn VehicleTab(
    theme: ThemeConfig,
    user_gps: Signal<Option<(f64, f64)>>,
    #[props(default = false)] user_location_manual: bool,
    #[props(default = false)] user_heading_manual: bool,
    #[props(default)] user_altitude_m: Option<Signal<Option<f64>>>,
    #[props(default = false)] distance_units_metric: bool,
    #[props(default)] title: Option<String>,
) -> Element {
    rsx! {
        super::replay_view::ReplayView {
            theme,
            user_gps,
            user_location_manual,
            user_heading_manual,
            user_altitude_m,
            distance_units_metric,
            title,
        }
    }
}

#[cfg(test)]
mod tests;
