//! Display timing constants, wall clock, row freshness and page visibility.
use super::*;

pub(super) const LAUNCH_TMINUS_ZERO_SNAP_MS: i64 = tclock::COUNTDOWN_ZERO_SNAP_MS;

pub(super) const LAUNCH_TMINUS_RESET_ZERO_LATCH_MS: i64 = 250;

pub(super) const NETWORK_TIME_BADGE_REFRESH_MS: u32 = 1_000;

pub(super) const ACTIVE_LAUNCH_CLOCK_REFRESH_MS: u32 = 100;

pub(super) const WALL_CLOCK_TICK_MS: u32 = 250;

// 20 Hz for numbers and 30 Hz for charts: smooth to read, and a fraction of
// the main-thread work of rendering every display frame on a Raspberry Pi.
pub(super) const TELEMETRY_RENDER_MIN_INTERVAL_MS: i64 = 50;

pub(super) const CHART_RENDER_MIN_INTERVAL_MS: i64 = 33;

pub(super) const WS_STALE_RECONNECT_MS: i64 = 8_000;

/// Fill-side (valve/actuator/DAQ boards behind the gateway) data stays shown as
/// current for this long before the UI calls it stale or unconfirmed. The
/// gateway drops frames under load while board transmit rates stay unchanged,
/// so this matches the backend's 5 s valve-confirmation and board-offline window.
/// RF / AV-bay radio thresholds are separate and unchanged.
pub(super) const FILL_DATA_STALE_MS: u64 = 5_000;

pub(super) const LIVE_TELEMETRY_MAX_AGE_MS: i64 = 20 * 60 * 1000;

pub(super) const LIVE_TELEMETRY_MAX_FUTURE_SKEW_MS: i64 = 60_000;

/// Returns the current wall-clock time in milliseconds since the Unix epoch.
pub(crate) fn current_wallclock_ms() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }
}

pub(super) fn live_telemetry_row_is_fresh(row: &TelemetryRow, now_ms: i64) -> bool {
    let age_ms = now_ms.saturating_sub(row.timestamp_ms);
    (-LIVE_TELEMETRY_MAX_FUTURE_SKEW_MS..=LIVE_TELEMETRY_MAX_AGE_MS).contains(&age_ms)
}

pub(crate) fn telemetry_row_received_ms(row: &TelemetryRow) -> i64 {
    if row.received_timestamp_ms > 0 {
        row.received_timestamp_ms
    } else {
        row.timestamp_ms
    }
}

pub(super) fn normalize_live_telemetry_row_for_client_clock(
    mut row: TelemetryRow,
    now_ms: i64,
) -> Option<TelemetryRow> {
    observe_display_wall_clock(now_ms);
    if !graph_row_allowed(row.timestamp_ms) {
        return None;
    }
    row.received_timestamp_ms = now_ms;
    row.refresh_interned_ids();
    if live_telemetry_row_is_fresh(&row, now_ms) {
        return Some(row);
    }

    // Remote backends can have wall-clock skew relative to the client.
    // Preserve live telemetry instead of dropping it entirely when the row
    // is otherwise current but timestamped against a skewed host clock.
    row.timestamp_ms = now_ms;
    row.refresh_interned_ids();
    Some(row)
}

/// Parses a layout saved on this client (the offline layout cache), renaming
/// legacy telemetry type names first.
pub(super) fn layout_from_saved_json(raw: &str) -> Result<LayoutConfig, serde_json::Error> {
    let mut value: serde_json::Value = serde_json::from_str(raw)?;
    types::canonicalize_legacy_type_names(&mut value);
    serde_json::from_value(value)
}

pub(super) fn normalize_telemetry_rows_for_runtime(rows: &mut [TelemetryRow]) {
    for row in rows {
        if row.received_timestamp_ms == 0 {
            row.received_timestamp_ms = row.timestamp_ms;
        }
        row.refresh_interned_ids();
    }
}

pub(super) fn action_control<'a>(
    policy: &'a ActionPolicyMsg,
    cmd: &str,
) -> Option<&'a ActionControl> {
    policy.controls.iter().find(|control| control.cmd == cmd)
}

pub(crate) fn action_policy_control_enabled(policy: &ActionPolicyMsg, cmd: &str) -> bool {
    action_policy_control_enabled_for(
        policy,
        cmd,
        auth::current_status().station_role.as_deref() == Some("rrls"),
        station_policy_context::epoch_fencing_required(),
    )
}

/// [`action_policy_control_enabled`] for a given station role (`rrls`) and
/// epoch-fencing requirement.
pub(super) fn action_policy_control_enabled_for(
    policy: &ActionPolicyMsg,
    cmd: &str,
    rrls: bool,
    epoch_fencing_required: bool,
) -> bool {
    // The emergency stop (ABORT) is never disabled: not by the policy's
    // control, the software-controls switch, nor anything else. Whether the
    // account may send it at all is the separate permission check.
    if policy.command_flags(cmd).emergency {
        return true;
    }
    let local_rrls = rrls && auth::is_local_station_command(cmd);
    // A supported, explicit server Stop classification bypasses only ordinary
    // software closure. The gesture still needs its original applied seal.
    let explicit_emergency = epoch_fencing_required
        && action_control(policy, cmd).is_some_and(|control| {
            control.epoch_fence == EpochFence::EmergencyStop && control.enabled
        });
    if !policy.software_buttons_enabled && !local_rrls && !explicit_emergency {
        return false;
    }

    // A control the policy does not list stays disabled.
    let Some(control) = action_control(policy, cmd) else {
        return false;
    };
    control.enabled
}

pub(crate) fn action_buttons_disabled_message(policy: &ActionPolicyMsg) -> &'static str {
    if !policy.hitl_button_interlock_satisfied || !policy.hitl_launch_interlock_satisfied {
        "Actions disabled until the hardware interlock is pressed."
    } else {
        "Actions are currently disabled by the ground station."
    }
}

/// Whether the page is on screen. Rendering and UI loops slow down or skip
/// while it is not; data keeps flowing (see `page_visibility_changed`).
#[cfg(target_arch = "wasm32")]
pub(crate) fn dashboard_page_visible() -> bool {
    let now_ms = current_wallclock_ms();
    let last_poll_ms = PAGE_VISIBILITY_LAST_POLL_MS.load(Ordering::Relaxed);
    if last_poll_ms > 0 && now_ms.saturating_sub(last_poll_ms) < PAGE_VISIBILITY_POLL_INTERVAL_MS {
        return PAGE_VISIBILITY_CACHED.load(Ordering::Relaxed);
    }

    if PAGE_VISIBILITY_BRIDGE_INSTALLED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        js_eval(
            r#"
            (function() {
              try {
                if (window.__gs26_page_visibility_hook_installed) return;
                const update = () => {
                  try {
                    const visible = !(document && document.visibilityState === "hidden");
                    window.__gs26_page_visible_state = visible ? "true" : "false";
                  } catch (e) {
                    window.__gs26_page_visible_state = "true";
                  }
                };
                window.__gs26_page_visibility_hook_installed = true;
                window.__gs26_page_visible_state = "true";
                if (typeof document !== "undefined" && document && typeof document.addEventListener === "function") {
                  document.addEventListener("visibilitychange", update, { passive: true });
                }
                if (typeof window !== "undefined" && window && typeof window.addEventListener === "function") {
                  window.addEventListener("pageshow", update, { passive: true });
                  window.addEventListener("pagehide", update, { passive: true });
                  window.addEventListener("focus", update, { passive: true });
                  window.addEventListener("blur", update, { passive: true });
                }
                update();
              } catch (e) {
                window.__gs26_page_visible_state = "true";
              }
            })();
            "#,
        );
    }

    js_eval(
        r#"
        (function() {
          try {
            window.__gs26_tmp_page_visible = String(window.__gs26_page_visible_state || "true");
          } catch (e) {
            window.__gs26_tmp_page_visible = "true";
          }
        })();
        "#,
    );

    let visible = js_read_window_string("__gs26_tmp_page_visible")
        .unwrap_or_else(|| "true".to_string())
        .eq_ignore_ascii_case("true");
    PAGE_VISIBILITY_CACHED.store(visible, Ordering::Relaxed);
    PAGE_VISIBILITY_LAST_POLL_MS.store(now_ms, Ordering::Relaxed);
    visible
}

/// Native apps: the app's lifecycle, the window and the webview together
/// (`app_visibility`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn dashboard_page_visible() -> bool {
    crate::app_visibility::page_visible()
}

/// How long the shared header clock sleeps before its next tick, or `None`
/// while the page is hidden: then it does not tick at all (the cards, data-age
/// labels and clocks it drives would only redraw an unseen page) and waits for
/// the page to show instead. Only a running T-/T+ clock shows hundredths; the
/// wall clock shows whole seconds and data-age labels need about a quarter
/// second, so otherwise it ticks at 4 Hz, aligned to the next second when that
/// is sooner.
pub(super) fn header_clock_tick_ms(
    page_visible: bool,
    launch_clock_active: bool,
    wallclock_ms: i64,
) -> Option<u32> {
    if !page_visible {
        return None;
    }
    if launch_clock_active {
        return Some(ACTIVE_LAUNCH_CLOCK_REFRESH_MS);
    }
    let into_second = wallclock_ms.rem_euclid(1_000) as u32;
    Some((NETWORK_TIME_BADGE_REFRESH_MS - into_second).clamp(20, WALL_CLOCK_TICK_MS) + 5)
}

/// Returns once the page is on screen: at once when it already is. The
/// browser waits on `visibilitychange` (no timer runs while hidden) and
/// afterwards [`dashboard_page_visible`] reports the page visible straight
/// away instead of after its next poll, so the redraw that follows is not
/// skipped.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn until_page_visible() {
    super::live_diagrams::pace::until_visible().await;
    PAGE_VISIBILITY_CACHED.store(
        super::live_diagrams::pace::page_visible(),
        Ordering::Relaxed,
    );
    PAGE_VISIBILITY_LAST_POLL_MS.store(current_wallclock_ms(), Ordering::Relaxed);
}

/// Native apps: woken by [`page_visibility_changed`], with a 5 s check behind
/// it, so a backgrounded app does not wake up twice a second.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn until_page_visible() {
    while !dashboard_page_visible() {
        let (shown, wait) = futures_channel::oneshot::channel::<()>();
        if let Ok(mut waiters) = PAGE_SHOWN_WAITERS.lock() {
            waiters.retain(|waiter| !waiter.is_canceled());
            waiters.push(shown);
        }
        if dashboard_page_visible() {
            return;
        }
        let backstop = std::pin::pin!(sleep_ms(5_000));
        let _ = futures_util::future::select(wait, backstop).await;
    }
}

#[cfg(not(target_arch = "wasm32"))]
static PAGE_SHOWN_WAITERS: std::sync::Mutex<Vec<futures_channel::oneshot::Sender<()>>> =
    std::sync::Mutex::new(Vec::new());

/// While the page is hidden, live telemetry is still ingested this often so
/// the data model (latest readings for the watch, Live Activity and
/// notifications) stays current; nothing is redrawn.
pub(super) const HIDDEN_TELEMETRY_INGEST_INTERVAL_MS: u32 = 1_000;

pub(super) static LAST_HIDDEN_TELEMETRY_INGEST_MS: AtomicI64 = AtomicI64::new(i64::MIN);

/// Telemetry arrived while the page is hidden: ingest it on the slow cadence.
/// Runs from the socket's message handler, outside the UI runtime, so it only
/// wakes the dashboard's pump (no task of its own); rows arriving between two
/// wake-ups are ingested on the next one, or when the page shows.
pub(super) fn schedule_hidden_telemetry_ingest() {
    let now_ms = monotonic_now_ms() as i64;
    if hidden_telemetry_ingest_due(&LAST_HIDDEN_TELEMETRY_INGEST_MS, now_ms) {
        schedule_dashboard_runtime_pump();
    }
}

/// Whether a hidden-page ingest is due at `now_ms`; records it when it is.
pub(super) fn hidden_telemetry_ingest_due(last_ms: &AtomicI64, now_ms: i64) -> bool {
    let last = last_ms.load(Ordering::Relaxed);
    if last != i64::MIN
        && now_ms.saturating_sub(last) < i64::from(HIDDEN_TELEMETRY_INGEST_INTERVAL_MS)
    {
        return false;
    }
    last_ms
        .compare_exchange(last, now_ms, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(test)]
mod hidden_telemetry_ingest_tests {
    use super::*;

    #[test]
    fn the_header_clock_does_not_tick_while_hidden() {
        assert_eq!(header_clock_tick_ms(false, false, 10_000), None);
        assert_eq!(
            header_clock_tick_ms(false, true, 10_000),
            None,
            "not even for a running T-clock: the page shows it when visible"
        );
        assert_eq!(
            header_clock_tick_ms(true, true, 10_000),
            Some(ACTIVE_LAUNCH_CLOCK_REFRESH_MS)
        );
        assert_eq!(
            header_clock_tick_ms(true, false, 10_000),
            Some(WALL_CLOCK_TICK_MS + 5)
        );
        assert_eq!(
            header_clock_tick_ms(true, false, 10_900),
            Some(105),
            "aligned to the next second"
        );
    }

    #[test]
    fn ingests_at_most_once_a_second_while_hidden() {
        let last = AtomicI64::new(i64::MIN);
        assert!(
            hidden_telemetry_ingest_due(&last, 10_000),
            "the first batch wakes the pump"
        );
        assert!(!hidden_telemetry_ingest_due(&last, 10_050));
        assert!(!hidden_telemetry_ingest_due(&last, 10_999));
        assert!(hidden_telemetry_ingest_due(&last, 11_000));
        assert!(!hidden_telemetry_ingest_due(&last, 11_400));
        assert!(
            hidden_telemetry_ingest_due(&last, 15_000),
            "after a quiet spell, at once"
        );
    }

    /// Only bulk telemetry takes the throttled hidden-page path. Flight state,
    /// aborts, alerts, notifications, the action policy and the T-clock never
    /// parse as telemetry ingress, so they reach `handle_ws_message` and are
    /// applied as they arrive, hidden or not.
    #[test]
    fn safety_frames_bypass_the_hidden_telemetry_throttle() {
        for ty in [
            "FlightState",
            "BoardAbort",
            "Warning",
            "Error",
            "AlertAckState",
            "AlertConditions",
            "Notification",
            "Notifications",
            "ActionPolicy",
            "LaunchClock",
            "StationModeChanged",
        ] {
            let frame = format!(r#"{{"ty":"{ty}","data":{{}}}}"#);
            assert!(
                serde_json::from_str::<WsTelemetryIngressMsg>(&frame).is_err(),
                "{ty} must not be routed through the throttled telemetry path"
            );
        }

        let examples: Vec<serde_json::Value> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/docs/api-examples/websocket-messages.json"
        )))
        .expect("websocket examples parse");
        let mut checked = 0;
        for example in examples {
            let ty = example["ty"].as_str().unwrap_or_default().to_string();
            let raw = example.to_string();
            let throttled = serde_json::from_str::<WsTelemetryIngressMsg>(&raw).is_ok();
            assert_eq!(
                throttled,
                matches!(ty.as_str(), "Telemetry" | "TelemetryBatch"),
                "{ty}: only telemetry is throttled while hidden"
            );
            if matches!(
                ty.as_str(),
                "FlightState" | "Warning" | "Error" | "Notifications" | "ActionPolicy"
            ) {
                assert!(
                    serde_json::from_str::<WsInMsg>(&raw).is_ok(),
                    "{ty} is handled by handle_ws_message"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 5, "the examples cover the safety frames");
    }
}

/// The native page was shown or hidden (`app_visibility`). Showing it redraws
/// at once with what arrived meanwhile: the cards, age labels and clocks too,
/// without waiting for the header clock to notice.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn page_visibility_changed(visible: bool) {
    if visible {
        if let Ok(mut waiters) = PAGE_SHOWN_WAITERS.lock() {
            for waiter in waiters.drain(..) {
                let _ = waiter.send(());
            }
        }
        mark_live_dashboard_data_dirty();
        let mut tick = HEADER_CLOCK_TICK.write();
        *tick = tick.wrapping_add(1);
    }
}

/// Waits `ms` milliseconds on the platform's timer (browser timeout or Tokio).
pub(crate) async fn sleep_ms(ms: u64) {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(ms as u32).await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
}
