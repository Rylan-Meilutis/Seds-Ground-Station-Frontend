//! This device's own location, per platform.

pub(super) mod gps;
pub(crate) mod gps_android;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(super) mod gps_apple;
#[cfg(target_os = "linux")]
pub(super) mod gps_linux;
pub(super) mod gps_webview;
#[cfg(target_os = "windows")]
pub(super) mod gps_windows;
pub(crate) mod location_diag;
