//! Flight planning and review, integrated ground test, mission phase and vehicle data.

// Files here name dashboard-level items through `super::`.
use super::*;

pub(super) mod apogee_band_view;
pub(super) mod apogee_convergence_view;
pub(super) mod apogee_planner;
pub(super) mod burn_report_view;
pub(super) mod fc_estimator_notice;
pub(super) mod fire_archive_view;
pub(super) mod flight_plans;
pub(super) mod flight_plans_view;
pub(super) mod flight_review_view;
pub(crate) mod igt;
pub(super) mod igt_view;
pub(super) mod landing_trace_view;
pub(super) mod launch_site;
pub(super) mod launch_weather;
pub(super) mod live_apogee_view;
pub(super) mod los_prediction;
pub(crate) mod mission_phase;
pub(crate) mod motor_prediction_view;
pub(super) mod oscillation_view;
pub(super) mod prediction_accuracy_view;
pub(super) mod recovery_view;
pub(super) mod sim_charts;
pub(super) mod sim_compare_view;
pub(super) mod sim_ff_flight_view;
pub(super) mod sim_ff_live;
pub(super) mod sim_ff_new_flight;
pub(super) mod sim_pages;
pub(super) mod sim_planning_view;
pub(super) mod sim_progress;
pub(super) mod sim_refine_view;
pub(super) mod sim_run_form;
pub(super) mod sim_run_view;
pub(super) mod sim_runs;
pub(super) mod sim_weather_settings;
pub(super) mod simulator_page;
pub(super) mod simulator_provider;
pub(super) mod simulator_read_status;
pub(super) mod simulator_weather;
pub(crate) mod vehicle_bindings;
pub(crate) mod vehicle_geometry;
pub(super) mod vehicle_tab;
