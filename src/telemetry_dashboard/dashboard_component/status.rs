//! GPS rows, primary requests, layout retry, station status and navigation titles.
use super::*;

/// A GPS row's `(lat, lon)`; the layout names the GPS types and indices
/// ([`vehicle_bindings`]).
pub(in crate::telemetry_dashboard) fn row_to_gps(row: &TelemetryRow) -> Option<(f64, f64)> {
    if !vehicle_bindings::is_gps_type(&row.data_type)
        || !vehicle_bindings::gps_row_has_position(&row.data_type, &row.values)
    {
        return None;
    }
    let at = vehicle_bindings::gps_indices();
    // A receiver without a fix sends zeros: no rocket position, not (0, 0).
    crate::geo_position::valid_position(Some((
        row.values.get(at.lat).copied().flatten()? as f64,
        row.values.get(at.lon).copied().flatten()? as f64,
    )))
}

pub(in crate::telemetry_dashboard) fn row_to_gps_altitude_m(row: &TelemetryRow) -> Option<f64> {
    if !vehicle_bindings::is_gps_type(&row.data_type)
        || !vehicle_bindings::gps_row_has_altitude(&row.data_type, &row.values)
        || row_to_gps(row).is_none()
    {
        return None;
    }
    row.values
        .get(vehicle_bindings::gps_indices().alt)
        .copied()
        .flatten()
        .map(|value| value as f64)
}

// ---------- Web vs Native logging ----------
pub(in crate::telemetry_dashboard) fn log(msg: &str) {
    debug_log::append(msg);
}

pub(in crate::telemetry_dashboard) fn send_primary_request(cmd: &str, owner: CommandOwner) {
    if owner.command() != cmd || !owner.is_current() {
        return;
    }
    if !auth::command_uses_primary_proxy(&auth::current_status(), cmd)
        || !auth::can_send_command(cmd)
    {
        return;
    }
    let command = cmd.to_owned();
    *COMMAND_PROXY_MESSAGE.write() = Some(format!(
        "{command}: submitting to RRLS; primary acceptance is pending."
    ));
    spawn(async move {
        let result = command_owner::post_primary(&owner).await;
        if !owner.is_current() {
            return;
        }
        match result {
            Ok(status) => {
                // HTTP 202 acknowledges local admission only. Never change actuated here.
                auth::update_command_proxy(Some(status.clone()));
                *COMMAND_PROXY_STATUS.write() = Some(status);
                *COMMAND_SEND_ERROR.write() = None;
                *COMMAND_PROXY_MESSAGE.write() = None;
                // After RRLS admitted it, as the direct route after its send:
                // shows the HITL valve warning, changes nothing.
                hitl_launch_notice::note_sent(&ACTION_POLICY_SIGNAL.peek(), &command);
                schedule_action_policy_resync();
            }
            Err(error) => {
                *COMMAND_PROXY_MESSAGE.write() = None;
                *COMMAND_SEND_ERROR.write() = Some(format!(
                    "{command}: primary request was not admitted: {error}"
                ));
                clear_command_feedback_latches();
            }
        }
    });
}

/// Backoff for automatic dashboard layout retries: 2 s, 4 s, 8 s, 16 s, then every 30 s.
pub(in crate::telemetry_dashboard) fn layout_retry_delay_ms(attempt: u32) -> u64 {
    (2_000u64 << attempt.min(4)).min(30_000)
}

#[cfg(test)]
mod layout_retry_tests {
    #[test]
    fn layout_retry_backs_off_and_caps() {
        let delays: Vec<u64> = (0..7).map(super::layout_retry_delay_ms).collect();
        assert_eq!(
            delays,
            vec![2_000, 4_000, 8_000, 16_000, 30_000, 30_000, 30_000]
        );
    }
}

/// Header status: Aborted while the flight state is Aborted, Attention while
/// any warning or error needs the operator, otherwise Nominal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) enum StationStatus {
    Aborted,
    Attention,
    Nominal,
}

impl StationStatus {
    pub(in crate::telemetry_dashboard) fn of(aborted: bool, attention: bool) -> Self {
        if aborted {
            Self::Aborted
        } else if attention {
            Self::Attention
        } else {
            Self::Nominal
        }
    }
    pub(in crate::telemetry_dashboard) fn label(self) -> &'static str {
        match self {
            Self::Aborted => "Aborted",
            Self::Attention => "Attention",
            Self::Nominal => "Nominal",
        }
    }
    pub(in crate::telemetry_dashboard) fn style(self) -> &'static str {
        match self {
            Self::Aborted => {
                "display:inline-flex; align-items:center; min-width:12ch; color:var(--gs26-error-text,#fecaca); font-weight:600; flex:0 0 auto;"
            }
            Self::Attention => {
                "display:inline-flex; align-items:center; min-width:12ch; color:var(--gs26-warning-text,#fde68a); font-weight:600; flex:0 0 auto;"
            }
            Self::Nominal => {
                "display:inline-flex; align-items:center; min-width:12ch; color:var(--gs26-success-text,#22c55e); font-weight:600; flex:0 0 auto;"
            }
        }
    }
}

/// Whether the status reads "Attention": something still alerts (blinks), or
/// the card still counts an unacknowledged error or warning. Acknowledged
/// items count for neither, so they alone leave the normal label.
pub(in crate::telemetry_dashboard) fn needs_attention(
    alerting: bool,
    counts: crate::telemetry_dashboard::alerts::occurrence_reviews::CardCounts,
) -> bool {
    alerting || counts.errors + counts.warnings > 0
}

#[cfg(test)]
mod station_status_tests {
    use super::{StationStatus, needs_attention};
    use crate::telemetry_dashboard::alerts::occurrence_reviews::CardCounts;

    #[test]
    fn only_unacknowledged_items_hold_attention() {
        let none = CardCounts {
            errors: 0,
            warnings: 0,
        };
        // Every error acknowledged: counts 0, nothing alerting -> Nominal.
        assert_eq!(
            StationStatus::of(false, needs_attention(false, none)),
            StationStatus::Nominal
        );
        let one = CardCounts {
            errors: 1,
            warnings: 0,
        };
        assert_eq!(
            StationStatus::of(false, needs_attention(false, one)),
            StationStatus::Attention
        );
        assert!(needs_attention(true, none));
    }

    #[test]
    fn aborted_outranks_attention_and_nominal() {
        assert_eq!(StationStatus::of(true, false), StationStatus::Aborted);
        assert_eq!(StationStatus::of(true, true), StationStatus::Aborted);
        assert_eq!(StationStatus::of(false, true), StationStatus::Attention);
        assert_eq!(StationStatus::of(false, false), StationStatus::Nominal);
        assert_eq!(StationStatus::of(true, false).label(), "Aborted");
    }
}

/// The navigation rail title: the layout's `branding.app_name`, else the
/// session's `station_name` (whose own fallback is the role's default name).
pub(in crate::telemetry_dashboard) fn navigation_title(
    app_name: Option<&str>,
    station_name: impl FnOnce() -> String,
) -> String {
    app_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(station_name)
}

#[cfg(test)]
mod navigation_title_tests {
    use super::navigation_title;
    use crate::auth::{SessionStatus, station_name_of};

    #[test]
    fn title_falls_back_to_the_session_station_name() {
        let mut session: SessionStatus = crate::backend_contract::decode("auth/session-operator");
        session.station_name = Some("Pad B".into());
        assert_eq!(
            navigation_title(Some("Telemetry Dashboard"), || station_name_of(&session)),
            "Telemetry Dashboard"
        );
        assert_eq!(
            navigation_title(None, || station_name_of(&session)),
            "Pad B"
        );
        assert_eq!(
            navigation_title(Some("  "), || station_name_of(&session)),
            "Pad B"
        );
        session.station_name = None;
        assert_eq!(
            navigation_title(None, || station_name_of(&session)),
            "GroundStation",
            "the role default stays the last fallback"
        );
    }
}
