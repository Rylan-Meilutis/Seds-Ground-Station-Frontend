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

// A camera denial retires active decoders immediately, even if the station
// never finishes its diagnostic body. Other downloads retain their details.
#[derive(Clone, Copy)]
pub(in crate::telemetry_dashboard) enum ErrorBody {
    Include,
    Skip,
}

impl ErrorBody {
    fn read(self, status: u16) -> bool {
        matches!(self, Self::Include) || (200..300).contains(&status)
    }
}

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
