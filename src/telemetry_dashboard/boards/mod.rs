//! Per-board tools: abort readiness, config sync, readback, recovery, DAQ/DAC, igniter sense, SD download.

// Files here name dashboard-level items through `super::`.
use super::*;

#[cfg(test)]
pub(super) mod board_abort_dismissal_tests;
pub(super) mod board_abort_readiness;
pub(super) mod board_config_sync;
pub(super) mod board_readback_display;
pub(super) mod board_recovery_guard;
pub(super) mod board_recovery_model;
pub(super) mod board_recovery_panel;
pub(super) mod daq_dac_model;
pub(super) mod daq_dac_panel;
pub(super) mod daq_dac_preview;
pub(super) mod igniter_sense_model;
pub(super) mod igniter_sense_panel;
pub(super) mod sd_board_download;
