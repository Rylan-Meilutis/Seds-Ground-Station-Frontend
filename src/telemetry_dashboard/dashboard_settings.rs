//! Localization, the settings UI, theme normalization and header badges.
use super::*;

mod translation;
pub(crate) use translation::*;
mod native_settings;
pub use native_settings::*;
mod theme;
pub(crate) use theme::*;
mod clocks;
pub(in crate::telemetry_dashboard) use clocks::*;
