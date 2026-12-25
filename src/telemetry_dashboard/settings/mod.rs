//! Client and station settings pages.

// Files here name dashboard-level items through `super::`.
use super::*;

pub(super) mod account_settings;
pub(super) mod alert_review_settings;
pub(super) mod app_icon_settings;
pub(super) mod data_filter_settings;
pub(super) mod device_pairing;
pub(super) mod form_controls;
pub(super) mod history_settings;
pub(super) mod info_modal;
pub(super) mod layout_settings_tab;
pub(super) mod number_field;
pub(super) mod numeric_draft;
pub(super) mod paired_settings;
#[cfg(test)]
mod placement_tests;
pub(super) mod section_descriptions;
pub(super) mod setting_confirm;
pub(super) mod settings_access;
pub(super) mod settings_header;
pub(super) mod settings_navigation;
pub(super) mod station_parameters;
pub(super) mod station_settings;
pub(super) mod station_settings_request;
pub(super) mod theme_picker;
pub(super) mod tools_settings;
