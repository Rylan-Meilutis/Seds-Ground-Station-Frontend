//! Planner settings and the station's plan/status DTOs.
use super::*;

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct ManualWeather {
    pub surface_temp_c: f64,
    pub surface_pressure_hpa: Option<f64>,
    pub wind_mps: f64,
    pub wind_from_deg: f64,
    pub gust_mps: f64,
    pub wind_1km_mps: Option<f64>,
    pub wind_1km_from_deg: Option<f64>,
    pub wind_3km_mps: Option<f64>,
    pub wind_3km_from_deg: Option<f64>,
}

impl Default for ManualWeather {
    fn default() -> Self {
        Self {
            surface_temp_c: 15.0,
            surface_pressure_hpa: None,
            wind_mps: 0.0,
            wind_from_deg: 0.0,
            gust_mps: 0.0,
            wind_1km_mps: None,
            wind_1km_from_deg: None,
            wind_3km_mps: None,
            wind_3km_from_deg: None,
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct Settings {
    pub target_apogee_m: f64,
    pub display_unit: String,
    pub weather_source: String,
    pub online_weather_enabled: bool,
    pub launch_time_ms: Option<i64>,
    pub manual_weather: ManualWeather,
    pub tank_temp_c: Option<f64>,
    // Tank and limit values come from the station. One it omits is shown as
    // "not set" (never an invented value) and is left out when saving, so
    // the station keeps its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tank_volume_l: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_ullage_frac: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_fill_kg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meop_psi: Option<f64>,
    pub nominal_supercharge_psi: Option<f64>,
    /// Every field this editor does not model (`motor_model`, `version`, and
    /// whatever a newer station adds), sent back exactly as the station
    /// served it so a save never resets them.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            target_apogee_m: 3048.0,
            display_unit: "ft".into(),
            weather_source: "manual".into(),
            online_weather_enabled: false,
            launch_time_ms: None,
            manual_weather: ManualWeather::default(),
            tank_temp_c: None,
            tank_volume_l: None,
            min_ullage_frac: None,
            min_fill_kg: None,
            meop_psi: None,
            nominal_supercharge_psi: None,
            extra: serde_json::Map::new(),
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Site {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_msl_m: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Level {
    pub h_agl_m: f64,
    pub speed_mps: f64,
    pub from_deg: f64,
    pub temp_c: Option<f64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Weather {
    pub provider: String,
    pub fetched_ms: i64,
    pub valid_time_ms: i64,
    pub request_url: Option<String>,
    pub surface_temp_c: f64,
    pub surface_pressure_pa: f64,
    pub wind_mps: f64,
    pub wind_from_deg: f64,
    pub gust_mps: f64,
    pub levels: Vec<Level>,
    pub site: Site,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Limits {
    pub max_fill_kg: f64,
    pub min_fill_kg: f64,
    pub max_supercharge_psi: f64,
    pub vapour_pressure_psi: f64,
    pub limit_sources: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct PlanFit {
    pub c_ref_ns_per_kg: f64,
    pub n: f64,
    pub sigma_c_rel: f64,
    pub fires: u32,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Targets {
    pub nitrous_target_mass_kg: f64,
    pub nitrous_target_pressure_psi: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Plan {
    pub id: String,
    pub computed_ms: i64,
    pub computed_by: Option<String>,
    pub status: String,
    pub target_apogee_m: f64,
    pub fill_mass_kg: f64,
    pub supercharge_psi: f64,
    pub apogee_m: f64,
    pub apogee_band_m: [f64; 2],
    pub apogee_sigma_m: f64,
    pub max_achievable_apogee_m: f64,
    pub min_achievable_apogee_m: f64,
    pub rail_exit_mps: f64,
    pub max_mach: f64,
    pub time_to_apogee_s: f64,
    pub burnout_s: f64,
    pub drift_m: f64,
    pub drift_bearing_deg: f64,
    pub impulse_ns: f64,
    pub impulse_sigma_ns: f64,
    pub fill_band_kg: [f64; 2],
    pub limits: Limits,
    pub warnings: Vec<String>,
    pub weather: Weather,
    pub weather_age_s: f64,
    pub vehicle_source: String,
    pub motor_fit: PlanFit,
    pub current_targets: Targets,
}

impl Plan {
    pub(crate) fn reachable(&self) -> bool {
        self.status == "ok"
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Applied {
    pub plan: Plan,
    pub applied_ms: i64,
    pub applied_by: Option<String>,
    pub previous_targets: Targets,
    pub new_targets: Targets,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Vehicle {
    pub source: String,
    pub name: String,
    pub dry_mass_kg: f64,
    pub length_m: f64,
    pub diameter_m: f64,
    pub cn_alpha_per_rad: f64,
    pub static_margin_cal: f64,
    pub imported_ms: Option<i64>,
    pub warnings: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct FitFire {
    pub id: String,
    pub label: String,
    pub fill_kg: f64,
    pub impulse_ns: f64,
    pub weight: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct FitHistory {
    pub at_ms: i64,
    pub c_ref_ns_per_kg: f64,
    pub n: f64,
    pub fires: u32,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct MotorFit {
    pub c_ref_ns_per_kg: f64,
    pub n: f64,
    pub sigma_c_rel: f64,
    pub p_ref_psi: f64,
    pub fires: Vec<FitFire>,
    pub history: Vec<FitHistory>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ApplyGate {
    pub allowed: bool,
    pub reason: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct PostFlight {
    pub applied_plan_id: String,
    pub predicted_apogee_m: f64,
    pub band_m: [f64; 2],
    pub actual_apogee_m: Option<f64>,
    pub source: Option<String>,
    pub error_m: Option<f64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct CalibrationPoint {
    pub at_ms: i64,
    pub cd_scale: f64,
    pub predicted_m: f64,
    pub actual_m: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct FlightCalibration {
    pub cd_scale: f64,
    pub points: Vec<CalibrationPoint>,
}

impl Default for FlightCalibration {
    fn default() -> Self {
        Self {
            cd_scale: 1.0,
            points: Vec::new(),
        }
    }
}

/// `GET /api/apogee_planner`.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Status {
    pub settings: Settings,
    pub last_plan: Option<Plan>,
    pub applied: Option<Applied>,
    pub weather_cache: Option<Weather>,
    pub vehicle: Vehicle,
    pub motor_fit: MotorFit,
    pub apply_gate: ApplyGate,
    pub post_flight: Option<PostFlight>,
    pub flight_calibration: FlightCalibration,
    pub online_request_preview: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ApplyRequest {
    pub plan_id: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct CalibrateRequest {
    pub actual_apogee_m: Option<f64>,
}
