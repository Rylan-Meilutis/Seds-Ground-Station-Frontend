//! The shared searched area (docs/backend-contract.md "Recovery search";
//! GroundStation26 docs/backend/recovery-search.md "Searched area"): the
//! pure part.
//!
//! - The per-device setting "Share my searched area during recovery" (off by
//!   default, saved on this device) and its sweep width.
//! - When that setting may opt this device in by itself: only while the
//!   station's recovery search runs, the user is signed in, location access
//!   is granted, and the user has not stopped sharing in this search.
//! - The station's merged layer (`GET /api/recovery_search/searched_area`,
//!   pushed over `/ws`) as the map draws it, with "searched by X, N min ago".
//!
//! The device sends track points plus its sweep width; the station buffers
//! and merges them (`recovery_search` holds the outbox that queues them out of
//! signal and the sequence numbers the station de-duplicates by).
use super::recovery_search::{OptInRequest, Outbox, Status};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) const PATH: &str = "/api/recovery_search/searched_area";
/// The map overlay provider and the station's stable overlay id.
pub(crate) const PROVIDER: &str = "searched_area";
pub(crate) const OVERLAY_ID: &str = "searched_area";
pub(crate) const SETTING_KEY: &str = "recovery_search_share_area_v1";
/// Sweep width presets (m). More than three: a select (settings rule).
pub(crate) const SWEEP_PRESETS_M: [u32; 5] = [10, 20, 30, 50, 100];
pub(crate) const DEFAULT_SWEEP_M: u32 = 20;
/// The setting opts in by itself at most this often (a refused or failed
/// opt-in is not retried in a tight loop).
pub(crate) const AUTO_RETRY_MS: i64 = 30_000;

// ---------------------------------------------------------------------------
// The device setting

/// "Share my searched area during recovery", saved on this device.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct ShareSetting {
    pub on: bool,
    pub sweep_m: u32,
}

impl Default for ShareSetting {
    fn default() -> Self {
        Self {
            on: false,
            sweep_m: DEFAULT_SWEEP_M,
        }
    }
}

impl ShareSetting {
    /// The saved setting; anything unreadable or out of the presets falls back
    /// to the default (off, 20 m).
    pub(crate) fn parse(raw: Option<&str>) -> Self {
        let mut setting: Self = raw
            .and_then(|r| serde_json::from_str(r).ok())
            .unwrap_or_default();
        if !SWEEP_PRESETS_M.contains(&setting.sweep_m) {
            setting.sweep_m = DEFAULT_SWEEP_M;
        }
        setting
    }
    pub(crate) fn to_json(self) -> String {
        serde_json::to_string(&self).unwrap_or_default()
    }
}

/// The opt-in this device sends: the station's request plus this device's
/// sweep width (`swath_width_m`), only when it starts sharing.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct OptInWithWidth {
    #[serde(flatten)]
    pub request: OptInRequest,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swath_width_m: Option<f64>,
}

impl OptInWithWidth {
    pub(crate) fn new(request: OptInRequest, setting: ShareSetting) -> Self {
        let swath_width_m = request.sharing.then_some(f64::from(setting.sweep_m));
        Self {
            request,
            swath_width_m,
        }
    }
}

// ---------------------------------------------------------------------------
// Location access

/// What this device lets the app do with location.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LocationAccess {
    /// Not known yet (before the first check).
    Unknown,
    Granted,
    /// Never asked: turning the setting on asks once.
    Prompt,
    Denied,
    Unsupported,
}

impl LocationAccess {
    pub(crate) fn from_native(permission: super::proximity_lock::Permission) -> Self {
        use super::proximity_lock::Permission;
        match permission {
            Permission::Foreground | Permission::Background => Self::Granted,
            Permission::NotDetermined => Self::Prompt,
            Permission::Denied => Self::Denied,
            Permission::Unsupported => Self::Unsupported,
        }
    }
    /// The browser's `PermissionStatus.state` (or `unsupported`).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn from_web(state: &str) -> Self {
        match state {
            "granted" => Self::Granted,
            "prompt" => Self::Prompt,
            "denied" => Self::Denied,
            "unsupported" => Self::Unsupported,
            _ => Self::Unknown,
        }
    }
}

/// Why the setting cannot be used on this device (None: it can).
pub(crate) fn unavailable_reason(access: LocationAccess) -> Option<&'static str> {
    match access {
        LocationAccess::Denied => Some(
            "Unavailable: location access is denied for this app. Allow location in this device's settings to share your searched area.",
        ),
        LocationAccess::Unsupported => Some("Unavailable: this device has no location."),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The automatic opt-in

/// Whether the setting should opt this device in now. Never while no search
/// runs, never without granted location (no prompt from here), never again
/// in a search the user stopped sharing in, and not while already sharing.
pub(crate) fn auto_opt_in_due(
    setting: ShareSetting,
    access: LocationAccess,
    signed_in: bool,
    status: Option<&Status>,
    outbox: &Outbox,
) -> bool {
    let Some(status) = status else {
        return false;
    };
    let Some(session) = status.session_id.as_deref() else {
        return false;
    };
    let sharing_here = outbox.armed() && outbox.session_id.as_deref() == Some(session);
    let station_has_it = status.you.as_ref().is_some_and(|y| y.sharing);
    let stopped_here = outbox.opted_out_session.as_deref() == Some(session);
    setting.on
        && access == LocationAccess::Granted
        && signed_in
        && status.active
        && !sharing_here
        && !station_has_it
        && !stopped_here
}

// ---------------------------------------------------------------------------
// The station's layer

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct AreaUser {
    pub id: String,
    pub username: String,
    pub label: String,
    pub color: String,
    pub devices: usize,
    pub sharing: bool,
    pub points: usize,
    pub area_m2: f64,
    pub swath_width_m: Vec<f64>,
    pub first_ms: Option<i64>,
    pub last_ms: Option<i64>,
}

/// `GET /api/recovery_search/searched_area`.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct SearchedArea {
    pub format: String,
    pub session_id: Option<String>,
    pub active: bool,
    pub cleared_ms: Option<i64>,
    pub cleared_by: Option<String>,
    pub users: Vec<AreaUser>,
    pub overlay: Value,
}

/// "just now", "1 min ago", "12 min ago", "2 h 5 min ago".
pub(crate) fn ago_text(now_ms: i64, t_ms: Option<i64>) -> String {
    let Some(t) = t_ms else {
        return "nothing yet".into();
    };
    let min = (now_ms - t).max(0) / 60_000;
    match min {
        0 => "just now".into(),
        1..=59 => format!("{min} min ago"),
        _ => format!("{} h {} min ago", min / 60, min % 60),
    }
}

/// "Searched by X, N min ago".
pub(crate) fn tooltip(label: &str, now_ms: i64, last_ms: Option<i64>) -> String {
    format!("{label}, {}", ago_text(now_ms, last_ms))
}

/// The overlay the map draws: the station's, with each labelled area's label
/// followed by how long ago that user last searched. None when empty (or
/// not the station's `searched_area` overlay).
pub(crate) fn map_overlay(area: &SearchedArea, now_ms: i64) -> Option<Value> {
    if area.overlay["id"] != OVERLAY_ID {
        return None;
    }
    let mut overlay = area.overlay.clone();
    let areas = overlay.get_mut("areas")?.as_array_mut()?;
    if areas.is_empty() {
        return None;
    }
    for a in areas.iter_mut() {
        let label = a["label"].as_str().unwrap_or_default().to_owned();
        if !label.is_empty() {
            a["label"] = tooltip(&label, now_ms, a["last_ms"].as_i64()).into();
        }
    }
    Some(overlay)
}

/// JS that replaces this provider's overlays on the map, kept pending when
/// the map has not loaded yet (the same contract as `map_overlays`).
pub(crate) fn overlays_js(overlays: &[Value]) -> String {
    let provider = serde_json::to_string(PROVIDER).unwrap_or_default();
    let json = serde_json::to_string(overlays)
        .unwrap_or_else(|_| "[]".into())
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    format!(
        "(function(){{try{{var p=window.__gs26_pending_map_overlays=window.__gs26_pending_map_overlays||{{}};var o={json};if(o.length){{p[{provider}]=o;}}else{{delete p[{provider}];}}if(typeof window.setGroundMapOverlays===\"function\"){{window.setGroundMapOverlays({provider},o);}}}}catch(e){{console.warn(\"setGroundMapOverlays threw:\",e);}}}})();"
    )
}

// ---------------------------------------------------------------------------
// Clearing

/// Shown instead of sending a clear while the station is unreachable: a
/// clear is not queued (unlike track points), so nothing changes later
/// behind the user's back; the button works again once reconnected.
pub(crate) const RECONNECT_TO_CLEAR: &str =
    "Reconnect to clear: this device is not connected to the station. Nothing was cleared.";

/// What a clear removes (docs/backend-contract.md "Recovery search").
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ClearTarget {
    /// The caller's own searched area (all their devices).
    Own,
    /// Another user's (an administrator).
    User { id: String, username: String },
    /// Everyone's (an administrator).
    All,
}

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl ClearTarget {
    /// `DELETE` path; None when the id needed is unknown.
    pub(crate) fn path(&self, own_user_id: Option<&str>) -> Option<String> {
        let tracks = super::recovery_search::TRACKS_PATH;
        match self {
            Self::All => Some(tracks.to_owned()),
            Self::Own => own_user_id
                .filter(|id| valid_id(id))
                .map(|id| format!("{tracks}?user={id}")),
            Self::User { id, .. } => valid_id(id).then(|| format!("{tracks}?user={id}")),
        }
    }
    pub(crate) fn title(&self) -> String {
        match self {
            Self::Own => "Clear your searched area?".into(),
            Self::User { username, .. } => format!("Clear {username}'s searched area?"),
            Self::All => "Clear the whole searched area?".into(),
        }
    }
    pub(crate) fn lines(&self) -> Vec<String> {
        let after = "Positions recorded after this stay; devices that are sharing keep sharing.";
        match self {
            Self::Own => vec![
                "Deletes your uploaded track and your part of the searched area, from all your devices, for everyone.".into(),
                after.into(),
            ],
            Self::User { username, .. } => vec![
                format!("Deletes {username}'s uploaded track and their part of the searched area, for everyone."),
                after.into(),
            ],
            Self::All => vec![
                "Deletes every searcher's uploaded track and the whole searched area from the station, for everyone, so a new recovery starts empty.".into(),
                format!("{after} This cannot be undone."),
            ],
        }
    }
    pub(crate) fn confirm_label(&self) -> String {
        match self {
            Self::Own => "Clear my searched area".into(),
            Self::User { username, .. } => format!("Clear {username}'s area"),
            Self::All => "Clear all".into(),
        }
    }
    pub(crate) fn done(&self) -> String {
        match self {
            Self::Own => "Your searched area was cleared.".into(),
            Self::User { username, .. } => format!("{username}'s searched area was cleared."),
            Self::All => "Searched area cleared.".into(),
        }
    }
}

pub(crate) fn area_text(m2: f64) -> String {
    super::recovery_search::area_text(m2)
}

#[cfg(test)]
#[path = "searched_area_tests.rs"]
mod tests;
