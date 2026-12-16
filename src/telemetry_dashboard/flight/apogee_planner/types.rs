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
    pub relative_humidity_pct: Option<f64>,
    /// Manual-weather fields a newer station adds, sent back as served.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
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
            relative_humidity_pct: None,
            extra: serde_json::Map::new(),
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

impl Settings {
    /// The archive fires the motor fit uses (None: every accepted fire).
    pub(crate) fn fit_fire_ids(&self) -> Option<Vec<String>> {
        self.extra
            .get("fit_fire_ids")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .flatten()
    }
    pub(crate) fn set_fit_fire_ids(&mut self, ids: Option<Vec<String>>) {
        self.extra.insert(
            "fit_fire_ids".into(),
            ids.map_or(serde_json::Value::Null, |v| serde_json::json!(v)),
        );
    }
    /// Whether the station uses the FC barometer for the surface pressure (on unless it says no).
    pub(crate) fn use_station_pressure(&self) -> bool {
        self.extra
            .get("use_station_pressure")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }
    pub(crate) fn set_use_station_pressure(&mut self, on: bool) {
        self.extra
            .insert("use_station_pressure".into(), serde_json::Value::Bool(on));
    }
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
    /// None: standard pressure for the site.
    pub surface_pressure_pa: Option<f64>,
    pub relative_humidity_pct: Option<f64>,
    /// Where the surface pressure came from when not the provider ("FC barometer on the pad, …").
    pub pressure_source: Option<String>,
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
    pub fill_limit_sources: Vec<String>,
    pub regulators: Regulators,
    pub launch_mass_window_kg: Option<[f64; 2]>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Regulators {
    pub n2_psi: Option<f64>,
    pub n2o_psi: Option<f64>,
    pub source: String,
    /// Whether the tank is supercharged (GSE Turbocharge configured), which
    /// picks the regulator that caps the tank pressure target; None: not
    /// known (the station assumes the N2 regulator).
    pub supercharge: Option<bool>,
}

/// One factor of the plan's uncertainty band.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Sensitivity {
    pub factor: String,
    pub label: String,
    pub minus_apogee_m: f64,
    pub plus_apogee_m: f64,
    pub sigma_m: f64,
    /// Share of the apogee variance (0..1; 0 from an older station).
    pub share: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct LatLon {
    pub lat_deg: f64,
    pub lon_deg: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct LandingEllipse {
    pub semi_major_m: f64,
    pub semi_minor_m: f64,
    pub major_bearing_deg: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ApogeeSpread {
    pub p05: f64,
    pub p95: f64,
}

/// The plan flown as a stored flight plan: its trajectory and landing zone.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct LandingZone {
    pub flight_plan_id: String,
    pub landing: Option<LatLon>,
    pub landing_ellipse: Option<LandingEllipse>,
    pub apogee_m: Option<ApogeeSpread>,
    pub samples: u32,
    pub compute_ms: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct FireQuality {
    pub fire: String,
    pub impulse_error_pct: f64,
    pub thrust_rms_n: f64,
    pub tank_rms_psi: Option<f64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct PhysicsFitView {
    pub source: String,
    pub reduced_chi2: f64,
    pub fire_ids: Vec<String>,
    pub quality: Vec<FireQuality>,
    pub impulse_sigma_rel: f64,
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
    /// The band's confidence (0.9); 0 from an older station (a ±1σ band).
    pub apogee_band_confidence: f64,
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
    pub sensitivity: Vec<Sensitivity>,
    pub apogee_per_kg_m: f64,
    pub landing_zone: Option<LandingZone>,
    pub physics_fit: Option<PhysicsFitView>,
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
    pub fire_ms: Option<i64>,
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
    /// The band's confidence (0: an older plan's ±1σ band).
    pub band_confidence: f64,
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

/// What "Set as fill targets" would write and why it is refused now, if it is.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ApplyPreview {
    pub plan_id: String,
    pub computed_ms: i64,
    pub from: Targets,
    pub to: Targets,
    pub warnings: Vec<String>,
    /// The station's own supply warning the new nitrous pressure target would
    /// raise (Settings > Ground Station > Equipment wording); informs only.
    pub supply_warnings: Vec<String>,
    pub basis: String,
    pub allowed: bool,
    pub refusal: Option<String>,
}

/// A fire the motor fit may use.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct AvailableFire {
    pub id: String,
    pub label: String,
    pub fill_kg: f64,
    pub impulse_ns: f64,
    pub impulse_sigma_ns: f64,
    pub has_thrust_curve: bool,
    pub selected: bool,
    /// When it fired, network time (newer stations).
    pub fire_ms: Option<i64>,
    /// The most recent valid fire: the fit's default (newer stations).
    pub most_recent: bool,
}

/// A record the fit never uses, and why (newer stations).
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ExcludedFire {
    pub id: String,
    pub label: String,
    pub fire_ms: Option<i64>,
    pub status: String,
    pub why: Option<String>,
    pub reason: Option<String>,
    pub reviewed_by: Option<String>,
    pub reviewed_ms: Option<i64>,
    pub burn_detected: Option<bool>,
    pub simulated: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct StationLimits {
    pub regulators: Regulators,
    pub launch_mass_window_kg: Option<[f64; 2]>,
    pub fill_tolerance_kg: f64,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct StationPressure {
    pub pressure_pa: f64,
    pub age_s: f64,
    pub source: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct WeatherFetch {
    pub last_attempt_ms: Option<i64>,
    pub last_error: Option<String>,
    pub in_flight: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct RecoveryDevice {
    pub name: String,
    pub kind: String,
    pub cd: f64,
    pub area_m2: f64,
    pub deploy_event: String,
    pub deploy_altitude_agl_m: Option<f64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct RecoveryView {
    pub source: String,
    pub devices: Vec<RecoveryDevice>,
    pub notes: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct ApogeeOnly {
    pub apogee_m: f64,
}

/// One of the vehicle file's stored OpenRocket simulations flown by the station.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct OrkCheck {
    pub name: String,
    pub status: String,
    pub openrocket: ApogeeOnly,
    pub station: ApogeeOnly,
    pub apogee_error_pct: f64,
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
    pub apply_preview: Option<ApplyPreview>,
    pub available_fires: Vec<AvailableFire>,
    pub excluded_fires: Vec<ExcludedFire>,
    pub station_limits: StationLimits,
    pub station_pressure: Option<StationPressure>,
    pub weather_fetch: WeatherFetch,
    pub recovery: Option<RecoveryView>,
    pub openrocket_check: Vec<OrkCheck>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ApplyRequest {
    pub plan_id: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct CalibrateRequest {
    pub actual_apogee_m: Option<f64>,
}
