use super::{AlertMsg, format_timestamp_ms_clock, prelude::*};

#[component]
pub fn ErrorsTab(
    errors: Signal<Vec<AlertMsg>>,
    ack_timestamp_ms: i64,
    theme: ThemeConfig,
    on_ack: EventHandler<()>,
    on_history_cleared: EventHandler<i64>,
) -> Element {
    let active = super::BOARD_ABORT_SIGNAL
        .read()
        .visible_active_errors(&super::DISMISSED_BOARD_ABORTS.read());

    let abort_progress = super::BOARD_ABORT_SIGNAL.read().abort_progress.clone();
    let history_error = super::BOARD_ABORT_SIGNAL
        .read()
        .history_error_message()
        .map(str::to_owned);
    let has_errors = !errors.read().is_empty();
    // Acknowledge and Dismiss need the Actions permission (station enforced).
    let may_review = super::occurrence_reviews::may_review();
    let condition_view = super::ALERT_CONDITION_VIEW.read().clone();
    let shown = super::alert_conditions::newest_first(errors.read().iter().filter(|event| {
        !matches!(
            condition_view.event_projection(
                event.condition.as_ref(),
                event.timestamp_ms <= ack_timestamp_ms
            ),
            super::alert_conditions::EventProjection::Represented
        )
    }));
    let ack_button_style = format!(
        "padding:0.25rem 0.65rem; border-radius:999px; border:1px solid {}; background:{}; color:{}; font-size:0.75rem; cursor:{}; opacity:{};",
        theme.button_border,
        theme.button_background,
        theme.button_text,
        if has_errors { "pointer" } else { "default" },
        if has_errors { "1" } else { "0.45" },
    );

    rsx! {
        div { class:"gs26-message-history gs26-page", style: "color:{theme.text_primary}; height:100%; box-sizing:border-box;",
            // One header row: the title, then Acknowledge and Clear history…
            // with the same pill style (the clear confirmation wraps below).
            div { style: "display:flex; align-items:center; gap:8px; flex-wrap:wrap; margin:0 0 8px 0;",
                h2 { style: "margin:0; color:{theme.text_primary}; flex:1;", "{translate_text(\"Errors\")}" }
                if may_review {
                    button {
                        disabled: !has_errors,
                        style: "{ack_button_style}",
                        onclick: move |_| {
                            on_ack.call(());
                        },
                        "{translate_text(\"Acknowledge\")}"
                    }
                }
                ClearHistoryControl { theme: theme.clone(), on_cleared: on_history_cleared }
            }

            div { style: "display:flex; flex-direction:column; gap:6px;",
                if let Some(message)=history_error.as_deref() {
                    div {role:"alert",class:"gs26-active-history-error",
                        style:"border:1px solid {theme.error_border}; background:{theme.error_background}; color:{theme.error_text}; padding:10px; border-radius:var(--gs-radius-lg,14px);",
                        strong {"Active: Abort history unavailable"}
                        p {"{message}"}
                        small {"A current station report must confirm that saved history is healthy. Acknowledging messages does not clear this error."}
                    }
                }
                if let Some(progress) = abort_progress.as_ref() {
                    AbortProgressCard { progress: progress.clone(), theme: theme.clone() }
                }
                super::alert_condition_panel::ConditionRows {severity:super::alert_conditions::Severity::Error,theme:theme.clone()}
                for (error_key, error) in crate::telemetry_dashboard::list_keys::keyed(active.iter(), |error| format!("{}:{}", error.board, error.source)) {
                    div { key: "{error_key}", role: "alert", class: "gs26-alert-card", "data-severity": "error",
                        style: "border:1px solid {theme.error_border}; background:{theme.error_background}; color:{theme.error_text}; padding:10px; border-radius:var(--gs-radius-lg,14px);",
                        strong { "Active: {error.board_label}" }
                        p { "{error.message}" }
                        if error.dismissible && may_review {
                            crate::telemetry_dashboard::dismiss::DismissButton {
                                onclick: {
                                    let key = error.dismissal_key();
                                    move |_| super::dismiss_board_abort(key.clone())
                                },
                            }
                            small { style: "display:block; margin-top:6px;", "Hides this Abort until the board aborts again. Launch still follows the station." }
                        } else if !error.dismissible {
                            small { "Clears only after a fresh confirmed report from this board. Acknowledging history does not clear it." }
                        }
                    }
                }
                for e in shown.iter() {
                    {
                        let acknowledged = e.timestamp_ms <= ack_timestamp_ms;
                        let projection=condition_view.event_projection(e.condition.as_ref(),acknowledged);
                        let row_style = if projection.history_gray(acknowledged) {
                            format!(
                                "border:1px solid {}; background:{}; color:{}; padding:8px 10px 10px 10px; border-radius:var(--gs-radius-lg,14px);",
                                theme.border, theme.panel_background, theme.text_secondary
                            )
                        } else {
                            format!(
                                "border:1px solid {}; background:{}; color:{}; padding:8px 10px 10px 10px; border-radius:var(--gs-radius-lg,14px);",
                                theme.error_border, theme.error_background, theme.error_text
                            )
                        };
                        rsx! {
                            div {
                                class: "gs26-alert-card", "data-severity": "error",
                                style: "{row_style}",
                                div { style: "font-size:12px; opacity:0.85; line-height:1.25;", "{format_timestamp_ms_clock(e.timestamp_ms)}" }
                                small {"{projection.event_label(acknowledged)}"}
                                div { style: "font-size:14px; line-height:1.3; padding-bottom:1px;", "{translate_text(&e.message)}" }
                            }
                        }
                    }
                }
                if errors.read().is_empty() && active.is_empty() && abort_progress.is_none() && history_error.is_none() && condition_view.may_show_empty_history(super::alert_conditions::Severity::Error) {
                    div { style: "color:{theme.text_muted};", "{translate_text(\"No errors.\")}" }
                }
            }
        }
    }
}

/// Names the boards of the station's list, never "every board": the station may
/// leave out a board it no longer hears. An empty list confirms nothing.
fn abort_title(rows: &[super::BoardAbortProgress]) -> String {
    let names = |wanted: fn(&super::BoardAbortProgress) -> bool| {
        rows.iter()
            .filter(|row| wanted(row))
            .map(|row| match row.board_label.trim() {
                "" => row.board.as_str(),
                label => label,
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let done = names(|row| row.confirmed());
    let mut title = if done.is_empty() {
        "Abort: no board has confirmed it".to_string()
    } else {
        format!("Abort confirmed by: {done}")
    };
    for (label, open) in [
        (
            "Waiting for",
            names(|row| !row.confirmed() && !row.not_sent() && !row.unknown()),
        ),
        ("Not sent to", names(|row| row.not_sent())),
        ("Unknown", names(|row| row.unknown())),
    ] {
        if !open.is_empty() {
            title.push_str(&format!(". {label}: {open}"));
        }
    }
    title
}

/// The latest operator Abort, board by board: sent, acknowledged (the board
/// reports an Abort latch) or confirmed (the board's own report of this
/// Abort). Only the station's confirmed stage reads as confirmed.
#[component]
fn AbortProgressCard(progress: super::AbortProgress, theme: ThemeConfig) -> Element {
    let rows: Vec<(String, &'static str, String)> = progress
        .boards
        .iter()
        .map(|row| {
            let stage = if row.confirmed() {
                "confirmed"
            } else {
                "pending"
            };
            (row.board.clone(), stage, row.stage_text())
        })
        .collect();
    let title = abort_title(&progress.boards);
    rsx! {
        div { role: "status", class: "gs26-abort-progress", "aria-label": "Abort progress",
            style: "border:1px solid {theme.error_border}; background:{theme.panel_background}; color:{theme.text_primary}; padding:10px; border-radius:var(--gs-radius-lg,14px);",
            strong { style: "display:block; overflow-wrap:anywhere;", "data-abort-title": "", "{title}" }
            small { style: "display:block; opacity:0.85;", "Pressed {format_timestamp_ms_clock(progress.sent_ms as i64)}" }
            ul { style: "margin:6px 0 0 0; padding-left:18px;",
                for (board_key, (board, stage, text)) in crate::telemetry_dashboard::list_keys::keyed(rows, |(board, _, _)| board.to_string()) {
                    li { key: "{board_key}", "data-stage": stage,
                        strong { "{board}" }
                        " {text}"
                    }
                }
            }
        }
    }
}

/// Header Errors badge. The number is active (unresolved) errors only;
/// resolved and acknowledged history never inflates it.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::telemetry_dashboard) struct ErrorBadge {
    pub label: String,
    pub visible: bool,
    /// Resolved/acknowledged history the operator has not dismissed yet.
    pub dismissible: usize,
}

fn capped(count: usize) -> String {
    if count >= 500 {
        "500+".into()
    } else {
        count.to_string()
    }
}

pub(in crate::telemetry_dashboard) fn error_badge(
    active: usize,
    unacknowledged_events: usize,
    undismissed_history: usize,
) -> ErrorBadge {
    let label = if unacknowledged_events > 0 {
        format!("{} · {} new", capped(active), capped(unacknowledged_events))
    } else {
        capped(active)
    };
    ErrorBadge {
        label,
        visible: active > 0 || unacknowledged_events > 0 || undismissed_history > 0,
        dismissible: undismissed_history,
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn OutageReviewCount(count: usize) -> Element {
    rsx! { if count>0 {
        sup { class:"gs-badge gs-badge--danger", "aria-hidden":"true", "data-error-review-count":"true", "{capped(count)}" }
    } }
}

#[cfg(test)]
#[test]
fn errors_icon_draws_the_pending_count_and_removes_it_after_review() {
    let render = |count| {
        let mut dom =
            VirtualDom::new_with_props(OutageReviewCount, OutageReviewCountProps { count });
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    };
    let pending = render(1);
    assert!(pending.contains("data-error-review-count=\"true\""));
    assert!(pending.contains(">1</sup>"));
    assert!(!render(0).contains("data-error-review-count"));
}

pub(in crate::telemetry_dashboard) fn outage_attention_description(
    active: usize,
    pending: usize,
    reviewed: usize,
) -> Option<String> {
    if pending == 0 && reviewed == 0 {
        return None;
    }
    let error_noun = if active == 1 { "error" } else { "errors" };
    let mut description = format!("{} active {error_noun}.", capped(active));
    for (count, state) in [(pending, "awaiting review"), (reviewed, "acknowledged")] {
        if count > 0 {
            let noun = if count == 1 { "outage" } else { "outages" };
            description.push_str(&format!(" {} board {noun} {state}.", capped(count)));
        }
    }
    Some(description)
}

#[cfg(test)]
#[test]
fn active_error_icon_keeps_severity_and_announces_the_outage_review_count() {
    assert_eq!(
        outage_attention_description(1, 1, 0).as_deref(),
        Some("1 active error. 1 board outage awaiting review.")
    );
    assert_eq!(
        outage_attention_description(1, 0, 1).as_deref(),
        Some("1 active error. 1 board outage acknowledged.")
    );
    assert_eq!(
        outage_attention_description(2, 1, 1).as_deref(),
        Some("2 active errors. 1 board outage awaiting review. 1 board outage acknowledged.")
    );
    assert!(outage_attention_description(1, 0, 0).is_none());
}

/// Resolved error conditions plus already-reviewed error events newer than
/// the operator's dismissal. Active and unknown conditions never count here.
pub(in crate::telemetry_dashboard) fn undismissed_error_history(
    records: &[super::alert_conditions::Record],
    reviewed_event_times: impl Iterator<Item = i64>,
    dismissed_through_ms: i64,
) -> usize {
    records
        .iter()
        .filter(|record| record.severity == super::alert_conditions::Severity::Error)
        .filter_map(|record| record.resolved_at_ms)
        .filter(|at| *at > dismissed_through_ms)
        .count()
        + reviewed_event_times
            .filter(|at| *at > dismissed_through_ms)
            .count()
}

/// The newest resolved/reviewed time; dismissing up to it leaves later ones visible.
pub(in crate::telemetry_dashboard) fn dismiss_cutoff(
    records: &[super::alert_conditions::Record],
    reviewed_event_times: impl Iterator<Item = i64>,
) -> i64 {
    records
        .iter()
        .filter(|record| record.severity == super::alert_conditions::Severity::Error)
        .filter_map(|record| record.resolved_at_ms)
        .chain(reviewed_event_times)
        .max()
        .unwrap_or(0)
}

/// Local to this viewer: hides resolved history from the header badge only.
#[component]
pub(in crate::telemetry_dashboard) fn DismissResolvedErrorsButton(
    count: usize,
    cutoff_ms: i64,
    mut dismissed_error_ts: Signal<i64>,
) -> Element {
    if !super::occurrence_reviews::may_review() {
        return rsx! {};
    }
    rsx! {
        button {
            class: "gs26-status-count",
            title: "Hide resolved errors from this badge. They stay in the Errors tab until history is cleared.",
            onclick: move |_| {
                let next = (*dismissed_error_ts.read()).max(cutoff_ms);
                dismissed_error_ts.set(next);
            },
            "Dismiss {count} resolved"
        }
    }
}

#[derive(serde::Serialize)]
struct ClearHistoryRequest {
    confirm: bool,
}

#[derive(serde::Deserialize)]
struct ClearHistoryReply {
    cleared_through_ms: i64,
}

/// Station-wide and permission-gated. Active errors and Abort latches stay.
#[component]
fn ClearHistoryControl(theme: ThemeConfig, on_cleared: EventHandler<i64>) -> Element {
    let mut confirming = use_signal(|| false);
    let mut pending = use_signal(|| false);
    let mut error = use_signal(String::new);
    let status = crate::auth::current_status();
    let allowed = crate::auth::can_view_actions() && status.authenticated && !status.anonymous;
    if !allowed {
        return rsx! {};
    }
    let button_style = format!(
        "padding:0.25rem 0.65rem; border-radius:999px; border:1px solid {}; background:{}; color:{}; font-size:0.75rem; cursor:pointer;",
        theme.button_border, theme.button_background, theme.button_text,
    );
    rsx! {
        if *confirming.read() {
            div { role: "alertdialog", "aria-label": "Clear alert history",
                style: "flex-basis:100%; display:flex; flex-direction:column; gap:6px; padding:10px; border:1px solid {theme.warning_border}; background:{theme.warning_background}; color:{theme.warning_text}; border-radius:var(--gs-radius-lg,14px); margin:0 0 8px 0;",
                strong { "Clear error and warning history for every station viewer?" }
                small { "Resolved conditions and older error and warning events are removed. Active errors and board Abort latches stay. Your name is recorded." }
                div { style: "display:flex; gap:8px; flex-wrap:wrap;",
                    button {
                        style: "{button_style}",
                        disabled: *pending.read(),
                        onclick: move |_| {
                            if *pending.read() { return; }
                            let owner = match super::recording_download::ExportOwner::capture_ordinary_selected(|| true) {
                                Ok(owner) => owner,
                                Err(reason) => { error.set(reason); return; }
                            };
                            let request = super::station_settings_request::post_captured::<_, ClearHistoryReply>(
                                "/api/alerts/history/clear", &ClearHistoryRequest { confirm: true }, Ok(owner.clone()));
                            pending.set(true);
                            error.set(String::new());
                            spawn(async move {
                                let result = request.await;
                                if !owner.is_current() { return; }
                                match result {
                                    Ok(reply) => {
                                        on_cleared.call(reply.cleared_through_ms);
                                        confirming.set(false);
                                    }
                                    Err(reason) => error.set(reason),
                                }
                                pending.set(false);
                            });
                        },
                        if *pending.read() { "Clearing…" } else { "Clear history" }
                    }
                    button { style: "{button_style}", onmounted: move |event| async move { let _ = event.data().set_focus(true).await; }, disabled: *pending.read(), onclick: move |_| { confirming.set(false); error.set(String::new()); }, "Cancel" }
                }
                if !error.read().is_empty() { small { role: "alert", "Could not clear history: {error}" } }
            }
        } else {
            button { style: "{button_style}", onclick: move |_| confirming.set(true), "Clear history…" }
        }
    }
}

#[cfg(test)]
mod badge_tests {
    use super::super::alert_conditions::{ConditionState, Record, Severity};
    use super::*;

    fn record(state: ConditionState, resolved_at_ms: Option<i64>) -> Record {
        Record {
            key: "board_abort:FC".into(),
            occurrence_id: format!("epoch:{}", resolved_at_ms.unwrap_or(0)),
            authority: "epoch".into(),
            cause_id: None,
            severity: Severity::Error,
            source: "FC".into(),
            message: "FC reports Abort".into(),
            state,
            raised_at_ms: 1,
            updated_at_ms: 2,
            resolved_at_ms,
            change: 0,
        }
    }

    #[test]
    fn badge_counts_only_active_errors_never_resolved_history() {
        // Bench case: six board Aborts, all resolved, no active error.
        let records: Vec<Record> = (1..=6)
            .map(|at| record(ConditionState::Resolved, Some(100 + at)))
            .collect();
        let history = undismissed_error_history(&records, std::iter::empty(), 0);
        assert_eq!(history, 6);
        let badge = error_badge(0, 0, history);
        assert_eq!(badge.label, "0");
        assert!(
            badge.visible,
            "undismissed resolved history keeps the badge in view"
        );
        assert_eq!(badge.dismissible, 6);
        assert_eq!(error_badge(2, 0, history).label, "2");
        assert_eq!(error_badge(1, 3, history).label, "1 · 3 new");
        assert_eq!(error_badge(600, 0, 0).label, "500+");
    }

    #[test]
    fn dismissing_resolved_history_hides_it_from_the_badge_until_a_new_resolution() {
        let mut records: Vec<Record> = (1..=6)
            .map(|at| record(ConditionState::Resolved, Some(100 + at)))
            .collect();
        records.push(record(ConditionState::Active, None));
        let reviewed_events = [90_i64, 95];
        let cutoff = dismiss_cutoff(&records, reviewed_events.iter().copied());
        assert_eq!(cutoff, 106);
        assert_eq!(
            undismissed_error_history(&records, reviewed_events.iter().copied(), cutoff),
            0
        );
        let badge = error_badge(1, 0, 0);
        assert_eq!(badge.label, "1", "the active error is never dismissed");
        assert!(badge.visible);
        assert!(!error_badge(0, 0, 0).visible);
        records.push(record(ConditionState::Resolved, Some(200)));
        assert_eq!(
            undismissed_error_history(&records, reviewed_events.iter().copied(), cutoff),
            1
        );
    }
}

#[cfg(test)]
mod backend_contract_tests {
    #[test]
    fn history_clear_reply_decodes() {
        let reply: super::ClearHistoryReply =
            crate::backend_contract::decode("alerts/history-clear");
        assert!(reply.cleared_through_ms > 0);
    }
}

#[cfg(test)]
mod abort_progress_tests {
    use super::super::{AbortProgress, BoardAbortProgress};

    fn row(
        stage: &str,
        ack: Option<u64>,
        confirmed: Option<u64>,
        by: Option<&str>,
    ) -> BoardAbortProgress {
        BoardAbortProgress {
            board: "FC".into(),
            board_label: "Flight Computer".into(),
            stage: stage.into(),
            acknowledged_ms: ack,
            confirmed_ms: confirmed,
            confirmed_by: by.map(str::to_owned),
        }
    }

    #[test]
    fn each_stage_reads_as_the_station_reported_it() {
        assert_eq!(
            row("sent", None, None, None).stage_text(),
            "Sent, not yet acknowledged"
        );
        assert_eq!(
            row("acknowledged", Some(400), None, None).stage_text(),
            "Acknowledged 0.4 s, not yet confirmed"
        );
        let report = row("confirmed", Some(400), Some(1_250), Some("board_report"));
        assert_eq!(report.stage_text(), "Confirmed 1.2 s (board report)");
        assert!(report.confirmed());
        assert_eq!(
            row("confirmed", Some(400), Some(2_000), Some("readback")).stage_text(),
            "Confirmed 2.0 s (readback)"
        );
    }

    #[test]
    fn the_title_names_the_boards_and_an_empty_list_confirms_nothing() {
        let named = |board: &str, label: &str, done: bool| BoardAbortProgress {
            board: board.into(),
            board_label: label.into(),
            ..if done {
                row("confirmed", Some(400), Some(900), None)
            } else {
                row("sent", None, None, None)
            }
        };
        let title = super::abort_title;
        assert_eq!(title(&[]), "Abort: no board has confirmed it");
        assert_eq!(
            title(&[named("A1", "First Board", true)]),
            "Abort confirmed by: First Board"
        );
        assert_eq!(
            title(&[named("A1", "First Board", false)]),
            "Abort: no board has confirmed it. Waiting for: First Board"
        );
        // Without a label the station's short name stands.
        assert_eq!(
            title(&[named("A1", "First Board", true), named("B2", " ", true)]),
            "Abort confirmed by: First Board, B2"
        );
        assert_eq!(
            title(&[
                named("A1", "First Board", true),
                named("B2", "Second Board", false)
            ]),
            "Abort confirmed by: First Board. Waiting for: Second Board"
        );
        // A board that the station could not send it to never reads as sent.
        let mut not_sent = named("C3", "Third Board", false);
        not_sent.stage = "not_sent".into();
        assert_eq!(not_sent.stage_text(), "Not sent: no adapter on this link");
        assert_eq!(
            title(&[
                named("A1", "First Board", true),
                named("B2", "Second Board", false),
                not_sent
            ]),
            "Abort confirmed by: First Board. Waiting for: Second Board. Not sent to: Third Board"
        );
        let mut unknown = named("D4", "Fourth Board", false);
        unknown.stage = "something_new".into();
        assert_eq!(
            title(&[unknown]),
            "Abort: no board has confirmed it. Unknown: Fourth Board"
        );
    }

    #[test]
    fn nothing_but_a_timed_confirmed_stage_reads_as_confirmed() {
        // A confirmed stage without its time, an unknown stage or a bare
        // confirmation time never shows as confirmed.
        let no_time = row("confirmed", Some(300), None, Some("board_report"));
        assert!(!no_time.confirmed());
        assert_eq!(
            no_time.stage_text(),
            "Acknowledged 0.3 s, not yet confirmed"
        );
        let unknown = row("latched", Some(300), Some(900), None);
        assert!(!unknown.confirmed());
        assert_eq!(unknown.stage_text(), "Unknown state");
        assert_eq!(row("", None, None, None).stage_text(), "Unknown state");
        let parsed: AbortProgress = serde_json::from_str(
            r#"{"epoch":3,"sent_ms":1000,"boards":[{"board":"RF","board_label":"RF Board","stage":"confirmed","acknowledged_ms":800,"confirmed_ms":800,"confirmed_by":"board_report"},{"board":"PB","stage":"sent"}]}"#,
        )
        .unwrap();
        assert!(parsed.boards[0].confirmed());
        assert!(!parsed.boards[1].confirmed());
    }
}
