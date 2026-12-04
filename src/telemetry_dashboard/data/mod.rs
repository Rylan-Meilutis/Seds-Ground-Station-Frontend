//! Data tab, charts, sensor overviews and the custom dashboard.

// Files here name dashboard-level items through `super::`.
use super::*;

pub(super) mod accel_display_filter;
pub(super) mod custom_dashboard;
pub mod data_chart;
pub(super) mod data_groups;
pub mod data_tab;
pub(super) mod detailed_tab;
pub(crate) mod display_filter;
pub(crate) mod live_ingest_status;
pub(crate) mod over_range;
pub(super) mod positions_card;
pub(super) mod raw_streams_tab;
pub(crate) mod sensor_freshness;
