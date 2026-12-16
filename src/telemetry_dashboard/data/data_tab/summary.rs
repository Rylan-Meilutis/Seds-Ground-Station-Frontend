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

/// One DAQ load-cell input setting as the station describes it
/// (`GET /api/calibration/inputs` `inputs[]`): the app knows no input names.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub(in crate::telemetry_dashboard) struct LoadcellInputSetting {
    pub(in crate::telemetry_dashboard) id: String,
    pub(in crate::telemetry_dashboard) label: String,
    pub(in crate::telemetry_dashboard) endpoint: String,
    #[serde(default)]
    pub(in crate::telemetry_dashboard) choices: Vec<LoadcellInputChoice>,
    #[serde(default)]
    pub(in crate::telemetry_dashboard) note: String,
}
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub(in crate::telemetry_dashboard) struct LoadcellInputChoice {
    pub(in crate::telemetry_dashboard) value: String,
    pub(in crate::telemetry_dashboard) label: String,
    #[serde(default)]
    pub(in crate::telemetry_dashboard) short_label: String,
    #[serde(default)]
    pub(in crate::telemetry_dashboard) note: String,
}
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub(in crate::telemetry_dashboard) struct LoadcellInputSettings {
    #[serde(default)]
    pub(in crate::telemetry_dashboard) inputs: Vec<LoadcellInputSetting>,
}
impl LoadcellInputSetting {
    fn choice(&self, value: &str) -> Option<&LoadcellInputChoice> {
        self.choices.iter().find(|choice| choice.value == value)
    }
    /// An input's name in status lines: the station's short label, else its label.
    pub(in crate::telemetry_dashboard) fn short_label(&self, value: &str) -> String {
        self.choice(value)
            .map(|choice| {
                if choice.short_label.trim().is_empty() {
                    choice.label.clone()
                } else {
                    choice.short_label.clone()
                }
            })
            .unwrap_or_else(|| value.to_string())
    }
    pub(in crate::telemetry_dashboard) fn target(
        &self,
    ) -> super::super::settings_navigation::InputTarget {
        super::super::settings_navigation::InputTarget {
            setting: self.id.clone(),
            endpoint: self.endpoint.clone(),
            choices: self
                .choices
                .iter()
                .map(|choice| choice.value.clone())
                .collect(),
        }
    }
    /// The HTML id of the control ("kg1000_input" -> "kg1000-input").
    pub(in crate::telemetry_dashboard) fn element_id(&self) -> String {
        self.id.replace('_', "-")
    }
}

/// One control per load-cell input setting the station serves. The backend
/// owns the setting and drives the DAQ's managed input variable; this is not a
/// local chart remap. One input operation runs at a time (`CalibrationContext`).
#[component]
pub(in crate::telemetry_dashboard) fn LoadcellInputSelector(
    theme: ThemeConfig,
    setting: LoadcellInputSetting,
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
    let polled = setting.clone();
    use_future(move || {
        let setting = polled.clone();
        async move {
            loop {
                // The board's own report, read even while a selection is in flight.
                let readback_epoch = *selection.input_epoch.peek();
                let status = settings_owner
                    .get::<super::super::settings_navigation::Kg50BoardStatus>(&setting.endpoint)
                    .await
                    .ok();
                let mine = selection
                    .target
                    .peek()
                    .as_ref()
                    .is_some_and(|target| target.setting == setting.id);
                // A refused or unconfirmed write is settled by the station's own
                // saved selection once the DAQ reports the same input.
                if mine
                    && let Some(status) = &status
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
                        .get(&setting.id)
                        .and_then(|v| v.as_str())
                        .filter(|value| setting.choice(value).is_some());
                    input.set(loaded.map(str::to_owned));
                    message.set(if loaded.is_none() {
                        "Input selection is unavailable on this station; no source was assumed."
                            .into()
                    } else {
                        String::new()
                    });
                }
                #[cfg(target_arch = "wasm32")]
                gloo_timers::future::TimeoutFuture::new(2000).await;
                #[cfg(not(target_arch = "wasm32"))]
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        }
    });
    let setting_id = setting.id.clone();
    use_effect(move || {
        let input_loaded = input.with_peek(Option::is_some);
        let mine = selection
            .target
            .read()
            .as_ref()
            .is_some_and(|target| target.setting == setting_id);
        if let InputSelectionStatus::Confirmed(confirmed) = &*selection.selection.read()
            && mine
            && input_loaded
            && selection.owner_current()
        {
            input.set(Some(confirmed.clone()));
        }
    });
    let mine = selection
        .target
        .read()
        .as_ref()
        .is_some_and(|target| target.setting == setting.id);
    // Another setting's operation shows on its own control; it still holds this one.
    let status = if mine {
        selection.selection.read().clone()
    } else {
        InputSelectionStatus::Ready
    };
    let busy = selection.selection.read().pending();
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
        .map(|status| status.text(|value| setting.short_label(value)));
    let epoch = *selection.input_epoch.read();
    let element_id = setting.element_id();
    let selected_note = setting
        .choice(&selected)
        .map(|choice| choice.note.clone())
        .unwrap_or_default();
    let target = setting.target();
    // Bumped when a change is cancelled, to redraw the select on the saved input.
    let mut redraw = use_signal(|| 0u64);
    let confirm_id = setting.id.clone();
    let choice_labels: Vec<(String, String)> = setting
        .choices
        .iter()
        .map(|choice| (choice.value.clone(), choice.label.clone()))
        .collect();
    let request = use_callback(move |requested: String| {
        // The operation in flight keeps its own setting.
        if selection.selection.peek().pending() {
            return;
        }
        let mut target_signal = selection.target;
        target_signal.set(Some(target.clone()));
        selection.request.call(requested);
    });
    rsx! {
        section { style: "padding:12px; border:1px solid {theme.border_soft}; border-radius:10px; background:{theme.panel_background}; display:flex; flex-direction:column; gap:8px;",
            label { r#for: "{element_id}", style: "font-weight:700; color:{theme.text_primary};", "{setting.label}" }
            // Recreated per operation: a refused choice must not stay on screen
            // as if it were the station's input.
            for view in [format!("{selected}-{epoch}-{redraw}")] {
            select {
                key: "{view}",
                id: "{element_id}",value:"{selected}",
                disabled:disabled||busy||input.read().is_none(),
                style:"padding:8px;border-radius:6px;background:{theme.button_background};color:{theme.text_primary};border:1px solid {theme.border};font:inherit;max-width:100%;",
                onchange:{let (confirm_id,choice_labels)=(confirm_id.clone(),choice_labels.clone());move |event:Event<FormData>|{
                    let requested=event.value();
                    if !settings_owner.current()||disabled||busy||input.peek().is_none(){return;}
                    let choice_label=|value:&str|choice_labels.iter().find(|(v,_)|v==value).map_or_else(||value.to_string(),|(_,label)|label.clone());
                    let (id,from,to)=(confirm_id.clone(),choice_label(&input.peek().clone().unwrap_or_default()),choice_label(&requested));
                    spawn(async move {
                        // The station serves these inputs; its row declares the level.
                        let Some(asked)=crate::telemetry_dashboard::setting_confirm::ask_served(&id,from,to).await else {*redraw.write()+=1;return;};
                        if !settings_owner.current(){return;}
                        asked.record();
                        request.call(requested);
                    });
                }},
                if selected.is_empty() {option {value:"",disabled:true,"Input selection unavailable"}}
                for (choice_key, choice) in crate::telemetry_dashboard::list_keys::keyed(setting.choices.iter(), |choice| choice.value.clone()) {
                    option {key:"{choice_key}",value:"{choice.value}",selected:selected==choice.value,"{choice.label}"}
                }
            }
            }
            if let Some(reason)=disabled_reason {
                p {role:"status",style:"margin:0;font-size:12px;color:{theme.text_secondary};","{reason}"}
            }
            if let Some(text)=board_text {
                p {role:"status","data-input-board":"{setting.id}:{board_attribute}",style:"margin:0;font-size:12px;font-weight:700;color:{theme.text_primary};","{text}"}
            }
            if !setting.note.is_empty() {p {style:"margin:0;font-size:12px;color:{theme.text_muted};","{setting.note}"}}
            if !selected_note.is_empty() {p {style:"margin:0;font-size:12px;color:{theme.text_secondary};","{selected_note}"}}
            match status {
                InputSelectionStatus::Pending(requested)=>rsx!{p {role:"status",title:"Requested input: {requested}","Saving input selection… Calibration remains unavailable until the station confirms it."}},
                InputSelectionStatus::Confirmed(_)=>rsx!{if !board_confirmed {p {role:"status","Selection saved. Waiting for fresh readings from the selected input."}}},
                InputSelectionStatus::Unconfirmed{requested,detail}=>rsx!{
                    p {role:"status","{detail}"}
                    button {r#type:"button",style:"padding:10px;min-height:44px;border-radius:8px;background:{theme.button_background};color:{theme.text_primary};border:1px solid {theme.border};font:inherit;",disabled,onclick:move |_|{if settings_owner.current(){request.call(requested.clone());}},"Confirm selected input again"}
                },
                InputSelectionStatus::Retired(detail)=>rsx!{
                    p {role:"status","{detail}"}
                    button {r#type:"button",style:"padding:10px;min-height:44px;border-radius:8px;background:{theme.button_background};color:{theme.text_primary};border:1px solid {theme.border};font:inherit;",disabled:disabled||input.read().is_none(),onclick:move |_|{if settings_owner.current()&&let Some(desired)=input.peek().clone(){request.call(desired);}},"Confirm current station input"}
                },
                InputSelectionStatus::Ready=>rsx!{},
            }
            if !message.read().is_empty() {p {role:"status","{message}"}}
        }
    }
}
