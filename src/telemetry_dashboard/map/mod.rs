//! Map tab (2D/3D), overlays, station markers, replay terrain and antenna aiming.

// Files here name dashboard-level items through `super::`.
use super::station_positions_admin::foreground_map_location;
use super::*;

pub(super) mod antenna_aiming;
pub(super) mod antenna_math;
pub(super) mod antenna_smoothing;
pub(super) mod declination;
pub(super) mod map_3d;
pub(super) mod map_layers;
pub(super) mod map_overlays;
pub(super) mod map_stations;
pub mod map_tab;
pub(super) mod place_preview;
pub(super) mod replay_terrain;
pub(super) mod station_fix;
pub(super) mod terrain_cache;
