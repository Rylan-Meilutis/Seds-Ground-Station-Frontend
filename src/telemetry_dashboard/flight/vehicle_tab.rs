use super::UrlConfig;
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
/// Existing vehicle-tab navigation opens the saved recording workspace.
#[component]
pub(crate) fn VehicleTab() -> Element {
    rsx! { super::super::replay::workspace::ReplayPage {} }
}

#[cfg(test)]
mod tests;
