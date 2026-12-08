//! Station operating mode and the station-policy model.

// Files here name dashboard-level items through `super::`.
use super::*;

pub(super) mod mode_live_view;
pub(super) mod mode_profile;
pub(super) mod station_mode;
pub(super) mod station_mode_contract;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(super) mod station_mode_layout_native_tests;
pub(super) mod station_mode_observer;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod station_mode_observer_native_tests;
pub(super) mod station_mode_settings;
pub(super) mod station_mode_transport;
pub(super) mod station_policy_context;
pub(super) mod station_policy_model;
