//! Vehicle visualization config the station serves with the layout.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct VehicleVisualizationConfig {
    #[serde(default, skip_serializing_if = "phase_version_is_legacy")]
    pub flight_phase_version: u8,
    #[serde(default)]
    pub motions: Vec<ModelMotion>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub model_url: String,
    #[serde(default)]
    pub ground_model_url: String,
    /// Optional self-hosted model-viewer module. Ground stations can serve this
    /// alongside the GLB for fully offline operation.
    #[serde(default)]
    pub renderer_url: String,
    #[serde(default)]
    pub model_alt: String,
    #[serde(default)]
    pub camera_orbit: String,
    #[serde(default)]
    pub phase_animations: BTreeMap<String, String>,
    #[serde(default)]
    pub attitude: VehicleAttitudeBindings,
    #[serde(default)]
    pub stages: Vec<VehicleStageConfig>,
    #[serde(default)]
    pub ground_systems: Vec<VehicleComponentConfig>,
}

pub(super) fn phase_version_is_legacy(version: &u8) -> bool {
    *version == 0
}

impl Default for VehicleVisualizationConfig {
    fn default() -> Self {
        Self {
            flight_phase_version: 1,
            motions: Vec::new(),
            title: String::new(),
            model_url: String::new(),
            ground_model_url: String::new(),
            renderer_url: String::new(),
            model_alt: String::new(),
            camera_orbit: String::new(),
            phase_animations: BTreeMap::new(),
            attitude: Default::default(),
            stages: Vec::new(),
            ground_systems: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub(crate) struct ModelMotion {
    pub node: String,
    pub transform: String,
    pub axis: [f32; 3],
    pub from: f32,
    pub to: f32,
    #[serde(default)]
    pub binding: Option<VehicleTelemetryBinding>,
    #[serde(default)]
    pub phase_values: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub(crate) struct VehicleAttitudeBindings {
    pub roll: Option<VehicleTelemetryBinding>,
    pub pitch: Option<VehicleTelemetryBinding>,
    pub yaw: Option<VehicleTelemetryBinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub(crate) struct VehicleStageConfig {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub separation: Option<VehicleTelemetryBinding>,
    #[serde(default)]
    pub components: Vec<VehicleComponentConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub(crate) struct VehicleComponentConfig {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub binding: Option<VehicleTelemetryBinding>,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub min: Option<f32>,
    #[serde(default)]
    pub max: Option<f32>,
    #[serde(default)]
    pub active_threshold: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub(crate) struct VehicleTelemetryBinding {
    pub data_type: String,
    #[serde(default)]
    pub sender_id: Option<String>,
    #[serde(default)]
    pub index: usize,
    #[serde(default = "default_scale")]
    pub scale: f32,
    #[serde(default)]
    pub offset: f32,
}

pub(super) fn default_scale() -> f32 {
    1.0
}

pub(super) fn value(
    binding: &VehicleTelemetryBinding,
    frame: &super::super::vehicle_replay::Frame,
) -> Option<f32> {
    frame.value(binding, false)
}

pub(in crate::telemetry_dashboard) fn backend_url(path: &str) -> String {
    if let Some(local) = crate::native_assets::station_asset_url(path) {
        return local;
    }
    if path.starts_with("http://") || path.starts_with("https://") {
        return path.to_string();
    }
    // With a local station the UI's own copies of the shared assets serve.
    if path.starts_with("/assets/") && super::super::station_link::is_local() {
        return path.to_string();
    }
    let base = UrlConfig::base_http();
    if base.is_empty() {
        path.to_string()
    } else if path.starts_with('/') {
        format!("{base}{path}")
    } else {
        format!("{base}/{path}")
    }
}
