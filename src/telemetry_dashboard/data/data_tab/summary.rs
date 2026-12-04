//! Summary cards, value formatting and the KG50 input selector.
use super::*;

#[component]
pub(super) fn SummaryCard(
    label: String,
    value: String,
    /// A stale reading's last value ("last 898.94 psig, 17 min ago").
    #[props(default)]
    note: Option<String>,
    min: Option<String>,
    max: Option<String>,
    color: &'static str,
    theme: ThemeConfig,
) -> Element {
    let mm = match (min.as_deref(), max.as_deref()) {
        (Some(mi), Some(ma)) => Some(format!(
            "{} {mi} • {} {ma}",
            translate_text("min"),
            translate_text("max")
        )),
        _ => None,
    };

    rsx! {
        div { style: "padding:10px; border-radius:12px; background:{theme.panel_background_alt}; border:1px solid {theme.border}; width:100%; min-width:0; box-sizing:border-box;",
            div { style: "font-size:12px; color:{color}; line-height:1.15; min-width:0; overflow-wrap:anywhere; word-break:break-word;", "{label}" }
            div { style: "font-size:18px; color:{theme.text_primary}; line-height:1.1; min-width:0; overflow-wrap:anywhere; word-break:break-word;", super::super::over_range::ValueText { text: value } }
            if let Some(note) = note {
                div { class: "gs26-summary-stale-note", style: "font-size:11px; color:#fbbf24; margin-top:2px; line-height:1.2; min-width:0; overflow-wrap:anywhere; word-break:break-word;", "{note}" }
            }
            if let Some(t) = mm {
                div { style: "font-size:11px; color:{theme.text_muted}; margin-top:4px; line-height:1.2; min-width:0; overflow-wrap:anywhere; word-break:break-word;", "{t}" }
            }
        }
    }
}

pub(super) fn summary_grid_style(item_count: usize) -> String {
    if item_count <= 1 {
        "display:grid; gap:10px; align-items:stretch; grid-template-columns:minmax(0, min(220px, 100%)); justify-content:start; width:100%; min-width:0;".to_string()
    } else {
        "display:grid; gap:10px; align-items:stretch; grid-template-columns:repeat(auto-fit, minmax(min(100%, 128px), 1fr)); width:100%; min-width:0;".to_string()
    }
}

pub(super) fn format_value(v: Option<f32>, formatter: Option<&ValueFormatter>) -> String {
    match v {
        Some(x) => {
            let kind = formatter
                .and_then(|formatter| formatter.kind.clone())
                .unwrap_or(ValueFormatKind::Number);
            let precision = formatter.and_then(|formatter| formatter.precision);
            let prefix = formatter
                .and_then(|formatter| formatter.prefix.as_deref())
                .unwrap_or("");
            let suffix = formatter
                .and_then(|formatter| formatter.suffix.as_deref())
                .unwrap_or("");
            let value = match kind {
                ValueFormatKind::Number => format!("{x:.prec$}", prec = precision.unwrap_or(4)),
                ValueFormatKind::Integer => format!("{}", x.round() as i64),
            };
            format!("{prefix}{value}{suffix}")
        }
        None => "-".to_string(),
    }
}

pub(super) fn boolean_value_text(v: Option<f32>, labels: Option<&BooleanLabels>) -> String {
    let true_label = labels.map(|l| l.true_label.as_str()).unwrap_or("Open");
    let false_label = labels.map(|l| l.false_label.as_str()).unwrap_or("Closed");
    let unknown_label = labels
        .and_then(|l| l.unknown_label.as_deref())
        .unwrap_or("Unknown");
    match v {
        Some(val) if val >= 0.5 => translate_text(true_label),
        Some(_) => translate_text(false_label),
        None => translate_text(unknown_label),
    }
}

pub(super) fn fullscreen_view_height() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        let h = web_sys::window()
            .and_then(|w| w.inner_height().ok())
            .and_then(|v| v.as_f64())
            .unwrap_or(700.0);
        (h - 140.0).max(360.0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        600.0
    }
}

pub(super) fn fmt_span(span_min: f32) -> String {
    if !span_min.is_finite() || span_min <= 0.0 {
        "-0 s".to_string()
    } else if span_min < 1.0 {
        format!("-{:.0} s", span_min * 60.0)
    } else {
        format!("-{:.1} min", span_min)
    }
}

/// Shared by the data and calibration tabs. The backend owns this setting and
/// drives the DAQ's managed input variable; this is not a local chart remap.
#[component]
pub(in crate::telemetry_dashboard) fn Kg50InputSelector(
    theme: ThemeConfig,
    selection: super::super::settings_navigation::CalibrationContext,
    #[props(default = false)] disabled: bool,
    /// Why the selector is disabled, shown so it never greys out unexplained.
    #[props(default)]
    disabled_reason: Option<String>,
) -> Element {
    use super::super::settings_navigation::InputSelectionStatus;
    // Every write trigger must retain this mounted form's original owner
    // before the parent may capture the explicit operation. No stale-view rebind.
    let settings_owner = super::super::station_settings_request::use_factory();
    let mut input = use_signal(|| None::<String>);
    let mut message = use_signal(String::new);
    let mut board = use_signal(|| None::<super::super::settings_navigation::Kg50BoardStatus>);
    use_future(move || async move {
        loop {
            // The board's own report, read even while a selection is in flight.
            let readback_epoch = *selection.input_epoch.peek();
            let status = settings_owner
                .get::<super::super::settings_navigation::Kg50BoardStatus>(
                    "/api/calibration/kg50_input",
                )
                .await
                .ok();
            // A refused or unconfirmed write is settled by the station's own
            // saved selection once the DAQ reports the same input.
            if let Some(status) = &status
                && let Some(confirmed) = selection.settle_from_readback(readback_epoch, status)
            {
                input.set(Some(confirmed));
            }
            board.set(status);
            let original_epoch = *selection.input_epoch.peek();
            if !selection.selection.peek().pending()
                && let Ok(cfg) = settings_owner
                    .get::<serde_json::Value>("/api/calibration")
                    .await
                && *selection.input_epoch.peek() == original_epoch
                && !selection.selection.peek().pending()
            {
                let loaded = cfg
                    .get("kg50_input")
                    .and_then(|v| v.as_str())
                    .filter(|value| super::super::settings_navigation::known_input(value));
                input.set(loaded.map(str::to_owned));
                message.set(if loaded.is_none() {
                    "Input selection is unavailable on this station; no source was assumed.".into()
                } else {
                    String::new()
                });
            }
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(2000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
    use_effect(move || {
        let input_loaded = input.with_peek(Option::is_some);
        if let InputSelectionStatus::Confirmed(confirmed) = &*selection.selection.read()
            && input_loaded
            && selection.owner_current()
        {
            input.set(Some(confirmed.clone()));
        }
    });
    let status = selection.selection.read().clone();
    let busy = status.pending();
    let selected = input.read().clone().unwrap_or_default();
    let board_status = board.read().clone();
    let board_confirmed = board_status
        .as_ref()
        .is_some_and(|status| status.state == "synced");
    let board_attribute = board_status
        .as_ref()
        .map(|status| {
            format!(
                "{}:{}",
                status.board_input.as_deref().unwrap_or("unknown"),
                status.state
            )
        })
        .unwrap_or_default();
    let board_text = board_status
        .as_ref()
        .map(super::super::settings_navigation::Kg50BoardStatus::text);
    let epoch = *selection.input_epoch.read();
    rsx! {
        section { style: "padding:12px; border:1px solid {theme.border_soft}; border-radius:10px; background:{theme.panel_background}; display:flex; flex-direction:column; gap:8px;",
            label { r#for: "kg50-input", style: "font-weight:700; color:{theme.text_primary};", "50 kg input" }
            // Recreated per operation: a refused choice must not stay on screen
            // as if it were the station's input.
            for view in [format!("{selected}-{epoch}")] {
            select {
                key: "{view}",
                id: "kg50-input",value:"{selected}",
                disabled:disabled||busy||input.read().is_none(),
                style:"padding:8px;border-radius:6px;background:{theme.button_background};color:{theme.text_primary};border:1px solid {theme.border};font:inherit;max-width:100%;",
                onchange:move |event|{
                    let requested=event.value();
                    if !settings_owner.current()||disabled||busy||input.peek().is_none(){return;}
                    selection.request.call(requested);
                },
                if selected.is_empty() {option {value:"",disabled:true,"Input selection unavailable"}}
                option {value:"amp2",selected:selected=="amp2","Normal · AMP2 / P8"}
                option {value:"p6_differential",selected:selected=="p6_differential","P6 · pin 3 (+) − pin 4 (−)"}
            }
            }
            if let Some(reason)=disabled_reason {
                p {role:"status",style:"margin:0;font-size:12px;color:{theme.text_secondary};","{reason}"}
            }
            if selection.can_enable_actions() {
                button {r#type:"button",style:"padding:10px;min-height:44px;border-radius:8px;background:{theme.button_background};color:{theme.text_primary};border:1px solid {theme.border};font:inherit;align-self:flex-start;",onclick:move |_|selection.enable_actions(),"Enable actions"}
            }
            if let Some(text)=board_text {
                p {role:"status","data-kg50-board":"{board_attribute}",style:"margin:0;font-size:12px;font-weight:700;color:{theme.text_primary};","{text}"}
            }
            p {style:"margin:0;font-size:12px;color:{theme.text_muted};","Selected input uses the fast load-cell scan with a 250 Hz reporting target. Each input keeps its own calibration."}
            if selected=="p6_differential" {p {style:"margin:0;font-size:12px;color:{theme.text_secondary};","P6 raw readings are differential volts. Calibrate this input on the Calibration page before using kilograms. SD records retain differential ADC samples in volts."}}
            match status {
                InputSelectionStatus::Pending(requested)=>rsx!{p {role:"status",title:"Requested input: {requested}","Saving input selection… Calibration remains unavailable until the station confirms it."}},
                InputSelectionStatus::Confirmed(_)=>rsx!{if !board_confirmed {p {role:"status","Selection saved. Waiting for fresh readings from the selected input."}}},
                InputSelectionStatus::Unconfirmed{requested,detail}=>rsx!{
                    p {role:"status","{detail}"}
                    button {r#type:"button",style:"padding:10px;min-height:44px;border-radius:8px;background:{theme.button_background};color:{theme.text_primary};border:1px solid {theme.border};font:inherit;",disabled,onclick:move |_|{if settings_owner.current(){selection.request.call(requested.clone());}},"Confirm selected input again"}
                },
                InputSelectionStatus::Retired(detail)=>rsx!{
                    p {role:"status","{detail}"}
                    button {r#type:"button",style:"padding:10px;min-height:44px;border-radius:8px;background:{theme.button_background};color:{theme.text_primary};border:1px solid {theme.border};font:inherit;",disabled:disabled||input.read().is_none(),onclick:move |_|{if settings_owner.current()&&let Some(desired)=input.peek().clone(){selection.request.call(desired);}},"Confirm current station input"}
                },
                InputSelectionStatus::Ready=>rsx!{},
            }
            if !message.read().is_empty() {p {role:"status","{message}"}}
        }
    }
}
