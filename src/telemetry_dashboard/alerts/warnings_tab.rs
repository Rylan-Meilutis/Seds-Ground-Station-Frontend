use super::{AlertMsg, format_timestamp_ms_clock, prelude::*};

#[component]
pub fn WarningsTab(
    warnings: Signal<Vec<AlertMsg>>,
    ack_warning_ts: Signal<i64>,
    latest_visible_warning_ts: i64,
    theme: ThemeConfig,
) -> Element {
    let ack_timestamp_ms = *ack_warning_ts.read();
    let condition_view = super::ALERT_CONDITION_VIEW.read().clone();
    let shown = super::alert_conditions::newest_first(warnings.read().iter().filter(|event| {
        !matches!(
            condition_view.event_projection(
                event.condition.as_ref(),
                event.timestamp_ms <= ack_timestamp_ms
            ),
            super::alert_conditions::EventProjection::Represented
        )
    }));

    rsx! {
        div { class:"gs26-message-history", style: "padding:4px 0 0 0; color:{theme.text_primary}; height:100%; box-sizing:border-box;",
            div { style: "display:flex; align-items:center; gap:10px; margin:0 0 8px 0;",
                h2 { style: "margin:0; color:{theme.text_primary}; flex:1;", "{translate_text(\"Warnings\")}" }
                ClearWarningsButton { latest_warning_ts:latest_visible_warning_ts, ack_warning_ts }

            }

            div { style: "display:flex; flex-direction:column; gap:6px;",
                super::alert_condition_panel::ConditionRows {severity:super::alert_conditions::Severity::Warning,theme:theme.clone()}
                for w in shown.iter() {
                    {
                        let acknowledged = w.timestamp_ms <= ack_timestamp_ms;
                        let projection=condition_view.event_projection(w.condition.as_ref(),acknowledged);
                        let row_style = if projection.history_gray(acknowledged) {
                            format!(
                                "border:1px solid {}; background:{}; color:{}; padding:8px 10px 10px 10px; border-radius:var(--gs-radius-lg,14px);",
                                theme.border, theme.panel_background, theme.text_secondary
                            )
                        } else {
                            format!(
                                "border:1px solid {}; background:{}; color:{}; padding:8px 10px 10px 10px; border-radius:var(--gs-radius-lg,14px);",
                                theme.warning_border, theme.warning_background, theme.warning_text
                            )
                        };
                        rsx! {
                            div {
                                class: "gs26-alert-card", "data-severity": "warning",
                                style: "{row_style}",
                                div { style: "font-size:12px; opacity:0.85; line-height:1.25;", "{format_timestamp_ms_clock(w.timestamp_ms)}" }
                                small {"{projection.event_label(acknowledged)}"}
                                div { style: "font-size:14px; line-height:1.3; padding-bottom:1px;", "{translate_text(&w.message)}" }
                            }
                        }
                    }
                }
                if warnings.read().is_empty() && condition_view.may_show_empty_history(super::alert_conditions::Severity::Warning) {
                    div { style: "color:{theme.text_muted};", "{translate_text(\"No warnings.\")}" }
                }
            }
        }
    }
}

/// Acknowledge a fixed warning cutoff on the station. New warnings arriving
/// during the request remain active; errors and flight state are untouched.
#[component]
pub(in crate::telemetry_dashboard) fn ClearWarningsButton(
    latest_warning_ts: i64,
    mut ack_warning_ts: Signal<i64>,
) -> Element {
    let mut pending = use_signal(|| false);
    let mut error = use_signal(String::new);
    // Acknowledging for every viewer needs the Actions permission.
    if !super::occurrence_reviews::may_review() {
        return rsx! {};
    }
    rsx! { div {class:"gs26-status-clear",style:"display:flex;align-items:center;gap:8px;flex-wrap:wrap;",
        button {
            disabled:*pending.read() || latest_warning_ts <= *ack_warning_ts.read(),
            onclick:move |_| {
                if *pending.read() || latest_warning_ts <= *ack_warning_ts.read() { return; }
                let owner=match super::recording_download::ExportOwner::capture_ordinary_selected(||true){Ok(owner)=>owner,Err(reason)=>{error.set(reason);return;}};
                let request=super::post_remote_alert_ack(latest_warning_ts,0,owner.clone());
                pending.set(true); error.set(String::new());
                spawn(async move {
                    let result=request.await;
                    if !owner.is_current(){return;}
                    match result {
                        Ok(()) => { let cutoff=(*ack_warning_ts.read()).max(latest_warning_ts); ack_warning_ts.set(cutoff); }
                        Err(reason) => error.set(reason),
                    }
                    pending.set(false);
                });
            },
            if *pending.read() {"Clearing…"} else {"Clear warnings"}
        }
        if !error.read().is_empty() {small {role:"alert",title:error.read().clone(),"Could not clear warnings. Please retry."}}
    }}
}

/// Header badge excludes acknowledged history, including later DB reseeds.
pub(in crate::telemetry_dashboard) fn unacknowledged_warning_count(
    warnings: &[AlertMsg],
    cutoff_ms: i64,
) -> usize {
    warnings
        .iter()
        .filter(|w| w.timestamp_ms > cutoff_ms)
        .count()
}

#[cfg(test)]
mod badge_tests {
    use super::*;
    #[test]
    fn cleared_history_does_not_reappear_in_badge_and_new_warnings_do() {
        let warning = |timestamp_ms| AlertMsg {
            timestamp_ms,
            message: "fixture".into(),
            condition: None,
        };
        let rows = vec![warning(90), warning(100), warning(110)];
        assert_eq!(unacknowledged_warning_count(&rows, 0), 3);
        assert_eq!(unacknowledged_warning_count(&rows, 100), 1);
        assert_eq!(unacknowledged_warning_count(&rows, 110), 0);
        assert_eq!(
            unacknowledged_warning_count(&[warning(90), warning(100)], 110),
            0
        );
        assert_eq!(
            unacknowledged_warning_count(&[warning(90), warning(111)], 110),
            1
        );
    }
}
