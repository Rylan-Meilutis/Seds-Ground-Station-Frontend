//! Live stream, media pages and the stream manager/studio.

// Files here name dashboard-level items through `super::`.
use super::*;

pub(super) mod live_stream_tab;
#[cfg(test)]
pub(super) mod media_pages_reachability_tests;
pub(super) mod media_tool_tab;
pub(super) mod mic_controls;
mod obs_source;
pub(super) mod program_frames;
pub(super) mod program_overview;
pub(super) mod stream_rundown;
pub(super) mod stream_studio;
mod main_stream_control;
pub(super) mod stream_switcher;
pub(crate) mod studio_model;
