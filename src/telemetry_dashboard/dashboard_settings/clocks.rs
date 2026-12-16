//! Network time, alert presentation and launch clock badges.
use super::*;

/// Project the existing station sample when it changes. The browser handles
/// newly visible alert overlays without a tick or a per-element timer.
pub(in crate::telemetry_dashboard) fn use_alert_pulse_clock(
    network_time: Signal<Option<NetworkTimeSync>>,
) {
    let clock = use_hook(|| document::eval(include_str!("alert_pulse_clock.js")));
    use_effect(move || {
        let network_now = network_time().map(compensated_network_time_ms);
        let _ = clock.send(network_now);
    });
    use_drop(move || {
        let _ = clock.send("stop");
    });
}

#[component]
pub(in crate::telemetry_dashboard) fn NetworkTimeBadge(
    network_time: Signal<Option<NetworkTimeSync>>,
    language: String,
) -> Element {
    let _tick_snapshot = *HEADER_CLOCK_TICK.read();
    let (label, ts) = if let Some(sync) = network_time.read().as_ref().copied() {
        (
            localized_copy(&language, "Network Time", "Hora de red", "Heure reseau"),
            format_network_time(compensated_network_time_ms(sync)),
        )
    } else {
        (
            localized_copy(
                &language,
                "System Time",
                "Hora del sistema",
                "Heure systeme",
            ),
            format_network_time(current_wallclock_ms()),
        )
    };
    rsx! {
        span { style: "display:inline-flex; align-items:baseline; flex:0 0 auto; min-width:0; line-height:1; vertical-align:baseline;",
            span { class: "gs26-network-time", style: "color:var(--gs26-text-secondary,#cbd5e1); display:inline-flex; align-items:baseline; white-space:nowrap;",
                span { class: "gs26-network-time-label", "{label}" }
                span {
                    style: "display:inline-flex; align-items:baseline; width:11.5ch; padding-left:0.5ch; white-space:nowrap; font-family:var(--gs-font-mono); font-variant-numeric:tabular-nums; color:var(--gs26-app-text,#f8fafc);",
                    span { "{ts}" }
                }
            }
        }
    }
}

pub(in crate::telemetry_dashboard) fn format_launch_clock_delta(ms: i64) -> String {
    crate::telemetry_dashboard::tclock::launch_clock_body(ms)
}

pub(in crate::telemetry_dashboard) fn launch_clock_tminus_remaining_ms(
    clock: &LaunchClockMsg,
    now_ms: i64,
) -> Option<i64> {
    let remaining = match (clock.anchor_timestamp_ms, clock.duration_ms) {
        // Backend semantics: TMinus anchor is when countdown started, not the T-0 time.
        // Hold duration before the backend provides an anchor, then clamp at zero until TPlus.
        (Some(anchor_ms), Some(duration_ms)) => {
            duration_ms.saturating_sub(now_ms.saturating_sub(anchor_ms))
        }
        // Backward-compatible fallback for older payloads that only sent the target T-0 time.
        (Some(anchor_ms), None) => anchor_ms.saturating_sub(now_ms),
        (None, Some(duration_ms)) => duration_ms,
        (None, None) => return None,
    };
    Some(remaining.clamp(0, i64::MAX))
}

pub(in crate::telemetry_dashboard) fn launch_clock_tplus_anchor_ms(
    clock: &LaunchClockMsg,
    now_ms: i64,
    fallback_anchor_ms: Option<i64>,
) -> Option<i64> {
    if let Some(anchor_ms) = clock.anchor_timestamp_ms
        && anchor_ms <= now_ms.saturating_add(1_000)
    {
        return Some(anchor_ms);
    }
    fallback_anchor_ms
}

/// An unanchored duration is a server-held elapsed sample. Explicit models
/// must not advance it using the client's wall clock between updates.
pub(in crate::telemetry_dashboard) fn launch_clock_tplus_elapsed_ms(
    clock: &LaunchClockMsg,
    now_ms: Option<i64>,
    fallback_anchor_ms: Option<i64>,
) -> Option<i64> {
    if clock.anchor_timestamp_ms.is_none()
        && let Some(elapsed) = clock.duration_ms
    {
        return Some(elapsed.max(0));
    }
    let now_ms = now_ms?;
    let anchor = launch_clock_tplus_anchor_ms(clock, now_ms, fallback_anchor_ms).unwrap_or(now_ms);
    Some(now_ms.saturating_sub(anchor))
}

pub(in crate::telemetry_dashboard) fn monotonic_tminus_display_ms(
    clock: &LaunchClockMsg,
    now_ms: Option<i64>,
) -> Option<i64> {
    let remaining = match now_ms {
        Some(now_ms) => launch_clock_tminus_remaining_ms(clock, now_ms)?,
        None => clock.duration_ms?,
    }
    .max(0);
    let remaining = if remaining <= LAUNCH_TMINUS_ZERO_SNAP_MS {
        0
    } else {
        remaining
    };

    let mut current_min = LAUNCH_TMINUS_DISPLAY_MIN_MS.load(Ordering::Relaxed);
    if current_min != i64::MAX
        && current_min <= LAUNCH_TMINUS_RESET_ZERO_LATCH_MS
        && remaining > current_min
    {
        LAUNCH_TMINUS_DISPLAY_MIN_MS.store(0, Ordering::Relaxed);
        LAUNCH_TMINUS_ZERO_LATCHED.store(true, Ordering::Relaxed);
        return Some(0);
    }
    while remaining < current_min {
        match LAUNCH_TMINUS_DISPLAY_MIN_MS.compare_exchange_weak(
            current_min,
            remaining,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => {
                current_min = remaining;
                break;
            }
            Err(next_min) => current_min = next_min,
        }
    }

    let display = current_min.min(remaining);
    if display == 0 {
        LAUNCH_TMINUS_ZERO_LATCHED.store(true, Ordering::Relaxed);
    }
    Some(display)
}

pub(in crate::telemetry_dashboard) fn reset_tminus_display_latch() {
    LAUNCH_TMINUS_DISPLAY_MIN_MS.store(i64::MAX, Ordering::Relaxed);
    LAUNCH_TMINUS_ZERO_LATCHED.store(false, Ordering::Relaxed);
}

/// The header launch clock's label and digits (`T-` `00:10`). An idle clock
/// shows the countdown length the station sends with it; dashes (`T- --:--`)
/// only when the station has sent no clock yet, or an idle clock without a
/// length. Counting down and from T-0 it shows the live time.
pub(in crate::telemetry_dashboard) fn launch_clock_display(
    clock: Option<&LaunchClockMsg>,
    now_ms: Option<i64>,
    fallback_tplus_anchor_ms: Option<i64>,
    tminus_zero_latched: bool,
) -> (&'static str, String) {
    let unknown = || crate::telemetry_dashboard::tclock::TCLOCK_UNKNOWN_BODY.to_string();
    let Some(clock) = clock else {
        return ("T-", unknown());
    };
    let body = match clock.kind {
        LaunchClockKind::Idle if tminus_zero_latched => format_launch_clock_delta(0),
        LaunchClockKind::Idle => clock
            .duration_ms
            .map(format_launch_clock_delta)
            .unwrap_or_else(unknown),
        LaunchClockKind::TMinus => match now_ms {
            Some(now_ms) => format_launch_clock_delta(
                monotonic_tminus_display_ms(clock, Some(now_ms)).unwrap_or(0),
            ),
            None if tminus_zero_latched => format_launch_clock_delta(0),
            None => clock
                .duration_ms
                .and_then(|_| monotonic_tminus_display_ms(clock, None))
                .map(format_launch_clock_delta)
                .unwrap_or_else(unknown),
        },
        LaunchClockKind::TPlus => match now_ms {
            Some(now_ms) => format_launch_clock_delta(
                launch_clock_tplus_elapsed_ms(clock, Some(now_ms), fallback_tplus_anchor_ms)
                    .unwrap_or(0),
            ),
            None => launch_clock_tplus_elapsed_ms(clock, None, None)
                .map(format_launch_clock_delta)
                .unwrap_or_else(unknown),
        },
    };
    let label = if clock.kind == LaunchClockKind::TPlus {
        "T+"
    } else {
        "T-"
    };
    (label, body)
}

#[cfg(test)]
mod launch_clock_tests;

#[component]
pub(in crate::telemetry_dashboard) fn LaunchClockBadge(
    launch_clock: Signal<Option<LaunchClockMsg>>,
    network_time: Signal<Option<NetworkTimeSync>>,
) -> Element {
    let fallback_tplus_anchor_ms = use_signal(|| None::<i64>);
    let mut queued = use_signal(|| false);
    let mut queued_owner = use_signal(|| None::<std::rc::Rc<recording_download::ExportOwner>>);
    let queued_alive = recording_download::use_export_lifetime();
    use_future(move || {
        let alive = queued_alive.clone();
        async move {
            loop {
                if !alive.load(std::sync::atomic::Ordering::Acquire) {
                    return;
                }
                if queued_owner
                    .peek()
                    .as_ref()
                    .is_some_and(|owner| !owner.is_current())
                {
                    queued_owner.set(None);
                    queued.set(false);
                }
                let request_alive = alive.clone();
                let owner = recording_download::ExportOwner::capture_selected(move || {
                    request_alive.load(std::sync::atomic::Ordering::Acquire)
                });
                let response = match &owner {
                    Ok(owner) => {
                        recording_download::saved_json::<serde_json::Value>(
                            "/api/gse/status",
                            owner.clone(),
                        )
                        .await
                    }
                    Err(error) => Err(error.clone()),
                };
                if !alive.load(std::sync::atomic::Ordering::Acquire) {
                    return;
                }
                if owner.as_ref().is_ok_and(|owner| !owner.is_current()) {
                    continue;
                }
                let pending = response
                    .ok()
                    .is_some_and(|status| status["launch_queued"].as_bool() == Some(true));
                queued_owner.set(owner.as_ref().ok().cloned());
                queued.set(pending);
                status_push::wait("/api/gse/status", 500).await;
            }
        }
    });
    {
        let launch_clock = launch_clock;
        let network_time = network_time;
        let mut fallback_tplus_anchor_ms = fallback_tplus_anchor_ms;
        use_effect(move || {
            let _tick_snapshot = *HEADER_CLOCK_TICK.read();
            let clock = launch_clock.read().clone();
            let now_ms = network_time
                .read()
                .as_ref()
                .copied()
                .map(compensated_network_time_ms);
            let fallback_anchor = *fallback_tplus_anchor_ms.read();

            match clock {
                Some(clock) => match clock.kind {
                    LaunchClockKind::Idle => {
                        reset_tminus_display_latch();
                        if fallback_anchor.is_some() {
                            fallback_tplus_anchor_ms.set(None);
                        }
                    }
                    LaunchClockKind::TMinus => {
                        if fallback_anchor.is_some() {
                            fallback_tplus_anchor_ms.set(None);
                        }
                        let _ = monotonic_tminus_display_ms(&clock, now_ms);
                    }
                    LaunchClockKind::TPlus => {
                        reset_tminus_display_latch();
                        let held =
                            clock.anchor_timestamp_ms.is_none() && clock.duration_ms.is_some();
                        let backend_anchor = now_ms
                            .and_then(|now_ms| launch_clock_tplus_anchor_ms(&clock, now_ms, None));
                        if held || backend_anchor.is_some() {
                            if fallback_anchor.is_some() {
                                fallback_tplus_anchor_ms.set(None);
                            }
                        } else if fallback_anchor.is_none() && now_ms.is_some() {
                            // Avoid subscribing to and repeatedly writing the same None
                            // while a retained TPlus has no network-time sample yet.
                            fallback_tplus_anchor_ms.set(now_ms);
                        }
                    }
                },
                None => {
                    if fallback_anchor.is_some() {
                        fallback_tplus_anchor_ms.set(None);
                    }
                }
            }
        });
    }
    let _tick_snapshot = *HEADER_CLOCK_TICK.read();
    let clock = launch_clock.read().clone();
    let now_ms = network_time
        .read()
        .as_ref()
        .copied()
        .map(compensated_network_time_ms);

    let tminus_zero_latched = LAUNCH_TMINUS_ZERO_LATCHED.load(Ordering::Relaxed);
    let (label, display) = launch_clock_display(
        clock.as_ref(),
        now_ms,
        *fallback_tplus_anchor_ms.read(),
        tminus_zero_latched,
    );
    // One colour in every state, dashes included: the clock never looks disabled.
    let value_color = match clock.as_ref().map(|clock| clock.kind) {
        Some(LaunchClockKind::TPlus) => "#38bdf8",
        _ => "#2dd4bf",
    };

    rsx! {
        style {{"@keyframes gs26-queued-clock {50% {opacity:.35}} .gs26-launch-queued {animation:gs26-queued-clock 1s steps(2,start) infinite} @media(prefers-reduced-motion:reduce){.gs26-launch-queued{animation:none;outline:2px solid #e6b85c}}"}}
        span { class: if *queued.read() {"gs26-launch-clock gs26-launch-queued"}else{"gs26-launch-clock"},
            title:if *queued.read() {"Launch queued for QD acknowledgement and settling"}else{"Launch clock"},
            span { class: "gs26-launch-clock-label", "{label}" }
            span {
                class: "gs26-launch-clock-value",
                style: "color:{value_color};",
                "{display}"
            }
        }
    }
}

#[cfg(test)]
mod sampled_procedure_clock_tests;
