#[path = "recording_export_owner.rs"]
mod export_owner;
#[path = "recording_diagnostics_view.rs"]
mod recording_diagnostics_view;
pub(in crate::telemetry_dashboard) use export_owner::{ExportOwner, STALE_OWNER_ERROR};
#[cfg(not(target_arch = "wasm32"))]
#[path = "recording_download_file.rs"]
mod local_file;

use super::layout::ThemeConfig;
#[cfg(not(target_arch = "wasm32"))]
use crate::auth;
use dioxus::prelude::*;
use serde::Deserialize;

mod download;
pub(in crate::telemetry_dashboard) use download::*;
mod saved_json;
pub(in crate::telemetry_dashboard) use saved_json::*;
mod views;
pub use views::*;
mod replay_export;
pub(in crate::telemetry_dashboard) use replay_export::*;

#[cfg(test)]
mod tests;
