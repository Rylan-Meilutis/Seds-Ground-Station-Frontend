mod preview_datetime;
use preview_datetime::PreviewDateTime;

use super::recording_download::{ExportOwner, download_csv_path_owned, saved_json};
use crate::telemetry_dashboard::{
    review_details,
    settings::info_modal::{InfoButton, InfoHeading},
};
use dioxus::prelude::*;
use serde::Deserialize;
use std::collections::BTreeSet;

const REPORT_STUDIO_CSS: &str = "
.gs26-recording-preview {
    display:grid; grid-template-columns:minmax(0,1fr); gap:var(--gs-space-3);
    min-inline-size:0; margin-block-start:20px;
}
.gs26-recording-preview > * {min-inline-size:0; max-inline-size:100%; box-sizing:border-box}
.gs26-recording-preview > :is(p,small) {max-inline-size:min(100%,80ch)}
.gs26-recording-preview > .gs26-recording-caption {
    white-space:normal; word-break:normal; overflow-wrap:anywhere;
}
.gs26-recording-preview label {min-inline-size:0; max-inline-size:100%}
.gs26-recording-preview :is(input,select,pre) {max-inline-size:100%; box-sizing:border-box}
.gs26-recording-preview input[type=datetime-local] {min-inline-size:0}
.gs26-dashboard-shell .gs26-recording-preview button:not(.gs26-info-button) {
    max-inline-size:100%; height:auto!important; line-height:1.4!important; white-space:normal;
}
.gs26-recording-preview button.gs26-info-button.gs26-info-button {
    width:max(28px,1.75em)!important; min-width:max(28px,1.75em)!important;
    height:max(28px,1.75em)!important; min-height:max(28px,1.75em)!important; line-height:1.1!important;
}
.gs26-recording-preview .gs26-preview-trace {
    display:block; inline-size:100%; block-size:110px; background:var(--gs-surface-2);
}
.gs26-recording-preview .gs26-preview-trace g {stroke:var(--gs-accent); fill:none}
.gs26-recording-preview .gs26-preview-trace rect {fill:var(--gs-accent); opacity:0.2}
.gs26-recording-preview .gs26-export-format {
    display:flex; align-items:center; gap:var(--gs-space-2); flex-wrap:wrap;
}
.gs26-export-format label {
    display:inline-flex; align-items:center; flex-wrap:wrap; gap:var(--gs-space-2);
}
";

#[derive(Clone, Deserialize, PartialEq)]
struct Preview {
    start_ms: i64,
    end_ms: i64,
    recorded_rows: usize,
    channels: Vec<Channel>,
}
#[derive(Clone, Deserialize, PartialEq)]
struct Channel {
    key: String,
    #[serde(default)]
    label: String,
    count: usize,
    #[serde(default)]
    finite_count: Option<usize>,
    #[serde(default)]
    sender: String,
    #[serde(default)]
    data_type: String,
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    value_kind: String,
    points: Vec<(i64, Option<f64>)>,
    regression: serde_json::Value,
}

fn report_path(
    recording: &str,
    format: &str,
    window: Option<(i64, i64)>,
    channels: Option<Vec<String>>,
) -> String {
    let mut value = serde_json::json!({"recording":recording,"format":format,"channels":channels});
    if let Some((start, end)) = window {
        value["start_ms"] = start.into();
        value["end_ms"] = end.into();
    }
    let encoded: String = value
        .to_string()
        .bytes()
        .map(|b| format!("%{b:02X}"))
        .collect();
    format!("/api/recordings/report?request={encoded}")
}
fn visible(channel: &Channel, focus: &str) -> bool {
    let focus = focus.trim().to_lowercase();
    focus.is_empty()
        || format!(
            "{} {} {} {} {}",
            channel.label,
            channel.key,
            channel.sender,
            channel.data_type,
            channel.unit.as_deref().unwrap_or("")
        )
        .to_lowercase()
        .contains(&focus)
}
fn value_kind_label(kind: &str) -> &str {
    match kind {
        "recorded_derived" => "Derived saved value",
        "recorded_raw_input" => "Raw saved input",
        "recorded_state" => "Saved state",
        _ => "Unclassified",
    }
}

fn channel_rows(channel: &Channel) -> Vec<(String, String)> {
    let mut rows = vec![
        ("Recorded by".into(), channel.sender.trim().to_owned()),
        (
            "Data type".into(),
            channel.data_type.trim().replace('_', " "),
        ),
        (
            "Unit".into(),
            channel
                .unit
                .as_deref()
                .unwrap_or_default()
                .trim()
                .to_owned(),
        ),
    ];
    rows.retain(|(_, value)| !value.is_empty());
    let kind = channel.value_kind.trim();
    if !kind.is_empty() {
        rows.push(("Value type".into(), value_kind_label(kind).into()));
    }
    rows.push(("Samples".into(), channel.count.to_string()));
    if let Some(count) = channel.finite_count {
        rows.push(("Numeric values".into(), count.to_string()));
    }
    rows
}

const PREVIEW_HELP: &str = "Select a recording and load its graphs to preview it. The preview uses fewer samples while retaining peaks. Downloads contain the selected recorded samples without display filtering or recalibration.

Units come from the recorded SD manifest when available, then from the station’s export-time display configuration. Missing units stay unknown.

Searching filters the channel list. Choose Use visible channels only to limit the export to those matches.";

const FILE_FORMAT_HELP: &str = "CSV includes data and regression metadata. Excel includes charts, data and regressions. PDF includes graphs, a data appendix and regressions. Large PDFs can take up to two minutes.

DAQ CSV and DAQ TSV use the DAQ’s thirteen columns. Missing ADC, uptime and sequence fields stay blank. Each sample retains its original receive and source timestamps. Current calibration does not replace the recorded metadata.";

fn selected_channels_text(count: usize) -> String {
    if count == 1 {
        "1 channel selected".into()
    } else {
        format!("{count} channels selected")
    }
}

#[component]
fn ExportFormat(mut format: Signal<String>) -> Element {
    rsx! {
        div { class: "gs26-export-format",
            label { "File format"
                select { aria_label: "File format", value: format(), onchange: move |event| format.set(event.value()),
                    option { value: "csv", "CSV" }
                    option { value: "daq_csv", "DAQ CSV" }
                    option { value: "daq_tsv", "DAQ TSV" }
                    option { value: "xlsx", "Excel" }
                    option { value: "pdf", "PDF" }
                }
            }
            InfoButton { title: "file formats", body: FILE_FORMAT_HELP.to_owned() }
        }
    }
}

fn report_filename(format: &str) -> String {
    match format {
        "daq_csv" => "telemetry-daq-sd.csv".into(),
        "daq_tsv" => "telemetry-daq-sd.tsv".into(),
        _ => format!("telemetry-report.{format}"),
    }
}

fn utc(ms: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000)
        .ok()
        .map(|v| format!("{} UTC", v))
        .unwrap_or_else(|| ms.to_string())
}

/// The graph readout of a recorded channel's trace (`trace`), by UTC time as
/// the window controls read.
fn trace_readout(
    channel: &Channel,
    start: i64,
    end: i64,
) -> crate::telemetry_dashboard::graph_readout::ReadoutSource {
    use crate::telemetry_dashboard::graph_readout::{
        ReadoutPoint, ReadoutSeries, ReadoutSource, StaticReadout, XFormat,
    };
    let values = || {
        channel
            .points
            .iter()
            .filter_map(|p| p.1)
            .filter(|v| v.is_finite())
    };
    let lo = values().fold(f64::INFINITY, f64::min);
    let hi = values().fold(f64::NEG_INFINITY, f64::max);
    let span = (hi - lo).max(1e-12);
    let duration = end.saturating_sub(start).max(1) as f64;
    let points = channel
        .points
        .iter()
        .filter_map(|(t, v)| {
            let v = v.filter(|v| v.is_finite())?;
            Some(ReadoutPoint {
                fx: t.saturating_sub(start) as f64 / duration,
                fy: (95. - (v - lo) / span * 90.) / 100.,
                x: *t as f64,
                y: v,
            })
        })
        .collect();
    let label = if channel.label.trim().is_empty() {
        "Recorded channel".to_string()
    } else {
        channel.label.clone()
    };
    ReadoutSource::of(StaticReadout {
        x_label: "Time".to_string(),
        x_format: XFormat::UtcMs,
        series: vec![ReadoutSeries {
            points,
            ..ReadoutSeries::new(
                label,
                channel.unit.as_deref().unwrap_or(""),
                "var(--gs-accent)",
            )
        }],
    })
}

struct ChannelTrace {
    lines: String,
    dots: String,
}

fn trace(channel: &Channel, start: i64, end: i64) -> Option<ChannelTrace> {
    let values: Vec<f64> = channel
        .points
        .iter()
        .filter_map(|p| p.1)
        .filter(|v| v.is_finite())
        .collect();
    if values.is_empty() {
        return None;
    }
    let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (hi - lo).max(1e-12);
    let mut lines = String::new();
    let mut dots = String::new();
    let mut connected = false;
    let duration = end.saturating_sub(start).max(1) as f64;
    let mut points = channel.points.iter().peekable();
    while let Some((t, v)) = points.next() {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            let x = t.saturating_sub(start) as f64 / duration * 1000.;
            let y = 95. - (v - lo) / span * 90.;
            if !connected
                && !points
                    .peek()
                    .is_some_and(|(_, next)| next.is_some_and(f64::is_finite))
            {
                // A move alone paints nothing. A zero-length stroke with a round cap shows one sample.
                dots.push_str(&format!("M {x:.2} {y:.2} h0 "));
            } else {
                lines.push_str(&format!(
                    "{} {x:.2} {y:.2} ",
                    if connected { "L" } else { "M" }
                ));
            }
            connected = true;
        } else {
            connected = false;
        }
    }
    Some(ChannelTrace { lines, dots })
}

/// One channel's recorded trace, zoomable. The preview's traces share the recording's clock:
/// they zoom and pan together. `window` is the export window, marked over the trace.
#[component]
fn PreviewTrace(
    channel: Channel,
    start_ms: i64,
    end_ms: i64,
    window: Option<(i64, i64)>,
) -> Element {
    let zoom = crate::telemetry_dashboard::graph_zoom::use_zoom_view();
    let domain = (start_ms as f64, end_ms.max(start_ms + 1) as f64);
    let (a, b) = zoom.visible(domain);
    let (start, end) = (
        a.round() as i64,
        (b.round() as i64).max(a.round() as i64 + 1),
    );
    let Some(plot) = trace(&channel, start, end) else {
        return rsx! { p { class: "gs-empty", "No numeric samples to plot." } };
    };
    let x = |t: i64| t.saturating_sub(start) as f64 / end.saturating_sub(start) as f64 * 1000.;
    let plot_box = crate::telemetry_dashboard::graph_readout::PlotBox::new(0.0, 0.0, 1000.0, 100.0);
    let label = if channel.label.trim().is_empty() {
        "Recorded channel".to_string()
    } else {
        channel.label.clone()
    };
    rsx! {
        div {class:"gs26-readout-host",
        svg {view_box:"0 0 1000 100",class: "gs26-preview-trace",role:"img","aria-label":format!("Recorded channel {}",channel.key),
            {crate::telemetry_dashboard::graph_readout::plot_rect(plot_box)}
            {zoom.clip(plot_box)}
            g { clip_path: "{zoom.clip_url()}",
                if !plot.lines.is_empty() {
                    path { d:"{plot.lines}", stroke_width:"1", vector_effect:"non-scaling-stroke" }
                }
                if !plot.dots.is_empty() {
                    path { d:"{plot.dots}", stroke_width:"3", stroke_linecap:"round", vector_effect:"non-scaling-stroke" }
                }
            }
            if let Some((from, to)) = window {
                rect {x:"{x(from)}",y:"0",width:"{x(to) - x(from)}",height:"100", clip_path: "{zoom.clip_url()}"}
            }
        }
        crate::telemetry_dashboard::graph_readout::GraphReadout { source: trace_readout(&channel,start,end) }
        crate::telemetry_dashboard::graph_zoom::GraphZoom { link: "recording.preview", label, view: zoom, domain }
        }
    }
}

#[component]
pub(super) fn ReportStudio(
    recording: String,
    #[props(default)] display_name: Option<String>,
) -> Element {
    let mut preview = use_signal(|| None::<Preview>);
    let mut selected = use_signal(BTreeSet::<String>::new);
    let mut start = use_signal(|| 0i64);
    let mut end = use_signal(|| 0i64);
    let mut all_time = use_signal(|| true);
    let mut from = use_signal(String::new);
    let mut to = use_signal(String::new);
    let mut loaded_window = use_signal(|| None::<(i64, i64)>);
    let mut busy = use_signal(|| false);
    let mut status = use_signal(String::new);
    let format = use_signal(|| "csv".to_string());
    let mut focus = use_signal(String::new);
    let mut query_epoch = use_signal(|| 1u64);
    let mut owner_state = use_signal(|| None::<std::rc::Rc<ExportOwner>>);
    let mut current_recording = use_signal(|| recording.clone());
    let alive = use_hook(|| std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)));
    let drop_alive = alive.clone();
    use_drop(move || drop_alive.store(false, std::sync::atomic::Ordering::Release));
    use_effect(use_reactive((&recording,), move |(next,)| {
        if *current_recording.peek() != next {
            current_recording.set(next);
            query_epoch.set(query_epoch.with_peek(|epoch| epoch.saturating_add(1)));
            owner_state.set(None);
            preview.set(None);
            selected.set(BTreeSet::new());
            loaded_window.set(None);
            from.set(String::new());
            to.set(String::new());
            start.set(0);
            end.set(0);
            busy.set(false);
        }
    }));
    use_future(move || async move {
        loop {
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(200).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            let retired = owner_state
                .peek()
                .as_ref()
                .is_some_and(|owner| !owner.is_current());
            if retired {
                owner_state.set(None);
                preview.set(None);
                selected.set(BTreeSet::new());
                loaded_window.set(None);
                from.set(String::new());
                to.set(String::new());
                start.set(0);
                end.set(0);
                busy.set(false);
                status.set(
                    "Recording or station session changed. Load the selected recording again."
                        .into(),
                );
            }
        }
    });
    #[cfg(all(test, not(target_arch = "wasm32")))]
    renderer_tests::capture(renderer_tests::Handle {
        preview,
        selected,
        loaded_window,
        owner_state,
        busy,
    });
    let load_recording = recording.clone();
    let load = move |_| {
        if load_recording.is_empty() {
            status.set("Select a recording first.".into());
            return;
        }
        let window = if from.read().is_empty() && to.read().is_empty() {
            None
        } else {
            match (
                super::recording_download::input_utc_ms(&from()),
                super::recording_download::input_utc_ms(&to()),
            ) {
                (Ok(a), Ok(b)) if b > a => Some((a, b)),
                _ => {
                    status.set("Choose valid UTC start/end times with end after start, or clear both to load all data.".into());
                    return;
                }
            }
        };
        let expected_query = (*query_epoch.peek()).saturating_add(1);
        query_epoch.set(expected_query);
        let original_recording = load_recording.clone();
        let alive = alive.clone();
        let owner = match ExportOwner::capture_selected(move || {
            alive.load(std::sync::atomic::Ordering::Acquire)
                && expected_query != u64::MAX
                && query_epoch
                    .try_peek()
                    .is_ok_and(|epoch| *epoch == expected_query)
                && current_recording
                    .try_peek()
                    .is_ok_and(|current| *current == original_recording)
        }) {
            Ok(owner) => owner,
            Err(error) => {
                status.set(error);
                return;
            }
        };
        owner_state.set(Some(owner.clone()));
        preview.set(None);
        selected.set(BTreeSet::new());
        loaded_window.set(None);
        let path = report_path(&load_recording, "preview", window, None);
        busy.set(true);
        status.set("Loading recorded data…".into());
        spawn(async move {
            let result = saved_json::<Preview>(&path, owner.clone()).await;
            if !owner.is_current() {
                return;
            }
            match result {
                Ok(next) => {
                    loaded_window.set(window);
                    start.set(next.start_ms);
                    end.set(next.end_ms);
                    selected.set(next.channels.iter().map(|c| c.key.clone()).collect());
                    preview.set(Some(next));
                    status.set(String::new());
                }
                Err(e) => status.set(format!("Preview failed: {e}")),
            }
            busy.set(false);
        });
    };
    let caption = display_name.unwrap_or_else(|| recording.clone());
    let replay_recording = recording.clone();
    rsx! {section {class:"gs26-recording-preview",
        style { {REPORT_STUDIO_CSS} }
        InfoHeading { title: "2. Select data and export", info: PREVIEW_HELP.to_owned() }
        p { class:"gs26-recording-caption", "Recording: {caption}" }
        div { style: "display:flex;flex-wrap:wrap;gap:var(--gs-space-3);min-width:0;",
            PreviewDateTime { caption: "Optional from (UTC)", draft: from }
            PreviewDateTime { caption: "to (UTC, exclusive)", draft: to }
        }
        button {disabled:busy() || recording.is_empty(),onclick:load,"Load / refresh graphs"}
        if let Some(data)=preview.read().as_ref() {
            {review_details::section("Recording preview", vec![
                ("Recorded rows".into(), data.recorded_rows.to_string()),
                ("Start".into(), utc(data.start_ms)),
                ("End".into(), utc(data.end_ms)),
            ], vec![])}
            label {input {r#type:"checkbox",checked:all_time(),onchange:move |e|all_time.set(e.checked())} "Export entire loaded time span"}
            if !all_time() {
                label {"Window start: {utc(start())}" input {r#type:"range",style:"width:100%;",min:"{data.start_ms}",max:"{data.end_ms-1}",step:"1",value:"{start}",oninput:move |e|if let Ok(v)=e.value().parse::<i64>(){start.set(v.min(end()-1));}}}
                label {"Window end (exclusive): {utc(end())}" input {r#type:"range",style:"width:100%;",min:"{data.start_ms+1}",max:"{data.end_ms}",step:"1",value:"{end}",oninput:move |e|if let Ok(v)=e.value().parse::<i64>(){end.set(v.max(start()+1));}}}
            }
            label {"Focus channels by name, source or units " input {r#type:"search",value:focus(),oninput:move |e|focus.set(e.value())}}
            p {{selected_channels_text(selected.read().len())}}
            div {
                button {onclick:move |_| {if let Some(p)=preview.read().as_ref(){selected.set(p.channels.iter().map(|c|c.key.clone()).collect());}},"Select all channels"}
                button {onclick:move |_| {if let Some(p)=preview.read().as_ref(){selected.set(p.channels.iter().filter(|c|visible(c,&focus())).map(|c|c.key.clone()).collect());}},"Use visible channels only"}
                button {onclick:move |_|selected.set(BTreeSet::new()),"Clear selection"}
            }
            for (index, channel) in data.channels.iter().enumerate().filter(|(_,channel)|visible(channel,&focus())) {
                div {key:"{channel.key}",style:"border:1px solid #475569;padding:8px;border-radius:6px;",
                    label {input {r#type:"checkbox",checked:selected.read().contains(&channel.key),onchange:{let key=channel.key.clone();move |e:Event<FormData>|{if e.checked(){selected.write().insert(key.clone());}else{selected.write().remove(&key);}}}}
                        if channel.label.trim().is_empty() { {format!("Recorded channel {}", index + 1)} } else { "{channel.label}" }
                    }
                    {review_details::section("Channel details", channel_rows(channel), vec![])}
                    if selected.read().contains(&channel.key) {
                        PreviewTrace { channel: channel.clone(), start_ms: data.start_ms, end_ms: data.end_ms,
                            window: (!all_time()).then(|| (start(), end())) }
                        crate::telemetry_dashboard::RememberedDetails { section_id: "report_studio.provenance.{channel.key}", summary: rsx! {"Regression / calibration provenance"}, pre {style:"white-space:pre-wrap;", "{channel.regression}"}}
                    }
                }
            }
        }
        ExportFormat { format }
        div { role: "group", aria_label: "Download selected data",
            header { class: "gs-section-header", h3 { "3. Download" } }
            button {class:"gs-btn gs-btn--primary",disabled:busy() || preview.read().is_none() || selected.read().is_empty() || owner_state.read().as_ref().is_none_or(|owner| !owner.is_current()),onclick:move |_| {
                let Some(owner) = owner_state.peek().clone() else {status.set("Load this recording first.".into());return;};
                if let Err(error) = owner.check() {status.set(error);return;}
                if *current_recording.peek() != recording {status.set("Load the selected recording again.".into());return;}
                let kind=format();let window=if all_time(){loaded_window()}else{Some((start(),end()))};
                let path=report_path(&recording,&kind,window,Some(selected.read().iter().cloned().collect()));
                busy.set(true);status.set("Preparing export…".into());
                spawn(async move {let result=download_csv_path_owned(&path,&report_filename(&kind),owner.clone()).await;if owner.is_current(){status.set(result.unwrap_or_else(|error|format!("Export failed: {error}")));busy.set(false);}});
            },if busy(){"Working…"}else{"Export selected data"}}
            p {role:"status",style:"overflow-wrap:anywhere;","{status}"}
        }
        section { aria_label: "Portable replay",
            header { class: "gs-section-header", h3 { "Portable replay" } }
            super::vehicle_tab::ReplayFileExport { recording:replay_recording }
        }
    }}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test(flavor = "current_thread")]
    async fn export_formats_keep_wire_values_and_fit_as_short_native_choices() {
        let mut dom = VirtualDom::new(|| rsx! { ReportStudio { recording: "Library desk" } });
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        assert!(html.contains("aria-label=\"File format\""));
        let format_select = html.split_once("aria-label=\"File format\"").unwrap().1;
        let format_select = format_select.split_once("</select>").unwrap().0;
        let entries: Vec<_> = format_select
            .split("<option")
            .skip(1)
            .map(|option| option.split_once("</option>").unwrap().0)
            .collect();
        assert_eq!(entries.len(), 5);
        for (value, label) in [
            ("csv", "CSV"),
            ("daq_csv", "DAQ CSV"),
            ("daq_tsv", "DAQ TSV"),
            ("xlsx", "Excel"),
            ("pdf", "PDF"),
        ] {
            assert!(
                entries
                    .iter()
                    .any(|entry| entry.contains(&format!("value=\"{value}\""))
                        && entry.ends_with(&format!(">{label}"))),
                "{html}"
            );
        }
        assert!(html.contains("Recording: Library desk"));
        assert!(html.contains("About file formats"));
        assert!(!html.contains("thirteen columns"));
        assert!(html.contains("About 2. Select data and export"));
        assert!(!html.contains("Downloads contain the selected recorded samples"));
        assert!(!html.contains("Units come from the recorded SD manifest"));
        assert_eq!(selected_channels_text(1), "1 channel selected");
        assert_eq!(selected_channels_text(2), "2 channels selected");
    }

    #[test]
    fn saved_channel_details_keep_zero_counts_and_omit_missing_metadata() {
        let channel: Channel = serde_json::from_value(serde_json::json!({
            "key": "internal:catalogue/3", "label": "Reading room", "count": 7, "finite_count": 0,
            "sender": "Library desk", "unit": "  ", "points": [], "regression": {}
        }))
        .unwrap();
        let rows = channel_rows(&channel);
        assert_eq!(
            rows,
            [
                ("Recorded by".to_string(), "Library desk".to_string()),
                ("Samples".to_string(), "7".to_string()),
                ("Numeric values".to_string(), "0".to_string()),
            ]
        );
        let channel = Channel {
            data_type: "room_count".into(),
            unit: Some("books".into()),
            value_kind: "recorded_state".into(),
            finite_count: None,
            ..channel
        };
        let rows = channel_rows(&channel);
        assert!(rows.contains(&("Unit".into(), "books".into())));
        assert!(rows.contains(&("Data type".into(), "room count".into())));
        assert!(rows.contains(&("Value type".into(), "Saved state".into())));
        assert!(!rows.iter().any(|(label, _)| label == "Numeric values"));
    }

    #[test]
    fn preview_plots_finite_readings_and_keeps_gaps_between_them() {
        let mut channel: Channel = serde_json::from_value(serde_json::json!({
            "key": "library-count", "count": 0, "points": [], "regression": {}
        }))
        .unwrap();
        assert!(trace(&channel, 0, 10).is_none());
        channel.points = vec![(0, None), (1, Some(f64::NAN)), (2, Some(f64::INFINITY))];
        assert!(trace(&channel, 0, 10).is_none());
        channel.points = vec![(1, Some(0.0)), (2, None), (5, Some(0.0)), (7, Some(2.0))];
        let plot = trace(&channel, 0, 10).unwrap();
        assert_eq!(plot.dots, "M 100.00 95.00 h0 ");
        assert_eq!(plot.lines, "M 500.00 95.00 L 700.00 5.00 ");
    }

    #[test]
    fn selection_is_encoded_not_interpolated_into_url() {
        let p = report_path(
            "a&b",
            "csv",
            Some((1, 3)),
            Some(vec!["DAQ/KG1000/0".into()]),
        );
        assert!(!p.contains("a&b"));
        assert!(p.starts_with("/api/recordings/report?request=%7B"));
    }
    #[test]
    fn daq_download_extensions_remain_standard_and_selection_is_exact() {
        assert_eq!(report_filename("daq_csv"), "telemetry-daq-sd.csv");
        assert_eq!(report_filename("daq_tsv"), "telemetry-daq-sd.tsv");
        let path = report_path(
            "groundstation_recording_1.db",
            "daq_tsv",
            Some((10, 20)),
            Some(vec!["[\"DAQ\",\"KG1000\",0]".into()]),
        );
        assert!(path.contains("%64%61%71%5F%74%73%76"));
        assert!(!path.contains("[\"DAQ\""));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "recording_export_renderer_tests.rs"]
mod renderer_tests;
