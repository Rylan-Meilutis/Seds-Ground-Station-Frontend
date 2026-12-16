//! Materialize one saved selection. A station selection owns its login and
//! connection. A file supplies its own data and never acquires a station owner.
use super::{
    super::{
        diagrams, replay_view,
        saved_replay::{self, ReplayContext, encoded},
    },
    PortableReplay,
    cameras::{self, CameraCatalog},
    timeline::Event,
};
use crate::telemetry_dashboard::{
    layout::LayoutConfig,
    map_3d::FlightTrack,
    recording_download::{ExportOwner, ReadFailureText, saved_json, saved_json_classified},
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

pub(super) type Labels = BTreeMap<String, (String, Vec<String>)>;

#[derive(Clone)]
pub(super) struct Loaded(pub Rc<Archive>);

impl PartialEq for Loaded {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

pub(super) struct Archive {
    pub owner: Option<Rc<ExportOwner>>,
    pub file: Option<Rc<PortableReplay>>,
    pub context: ReplayContext,
    pub labels: Labels,
    pub start: i64,
    pub end: i64,
    pub events: Vec<Event>,
    pub cameras: CameraCatalog,
    pub overlay: Rc<Value>,
    pub track: Option<Rc<FlightTrack>>,
    pub event_note: Option<&'static str>,
    pub ambiguous: BTreeSet<String>,
}

impl Archive {
    pub fn file(doc: Rc<PortableReplay>) -> Loaded {
        Loaded(Rc::new(Self {
            owner: None,
            context: doc.context.clone(),
            labels: doc.labels.clone(),
            start: doc.start_ms,
            end: doc.end_ms,
            events: doc.events.clone(),
            cameras: cameras::file_cameras(
                &doc.recording,
                doc.start_ms,
                doc.end_ms,
                doc.media.as_deref(),
            ),
            overlay: doc.overlay.clone().unwrap_or_default(),
            track: doc.trajectory.clone(),
            file: Some(doc),
            event_note: None,
            ambiguous: BTreeSet::new(),
        }))
    }

    pub fn current(&self) -> bool {
        self.owner
            .as_ref()
            .is_none_or(|owner| owner.is_current() && crate::auth::can_view_data())
    }
}

fn interval(id: &str, ctx: &ReplayContext) -> Result<(i64, i64), String> {
    if ctx.recording != id || !ctx.read_only || !ctx.replay {
        return Err("The reply does not identify this read-only recording.".into());
    }
    match (ctx.start_ms, ctx.end_ms) {
        (Some(a), Some(b)) if b >= a && b.checked_sub(a).is_some() => Ok((a, b)),
        _ => Err("This recording has no usable time range.".into()),
    }
}

fn read_reason(status: u16, _: &str) -> String {
    match status {
        401 => "Sign in to read this recording.".into(),
        403 => "You do not have permission to read this recording.".into(),
        404 | 410 => "This recording is no longer available.".into(),
        _ => format!("The station could not open this recording (HTTP {status})."),
    }
}

pub(super) async fn open(id: String, owner: Rc<ExportOwner>) -> Result<Loaded, String> {
    let base = format!("/api/recordings/{}/replay", encoded(&id));
    let context = saved_json_classified::<ReplayContext>(
        &format!("{base}/context"),
        owner.clone(),
        Some(ReadFailureText {
            http: read_reason,
            invalid_json: Some("Cannot read this recording."),
        }),
    )
    .await
    .map_err(|e| e.message)?;
    let (start, end) = interval(&id, &context)?;
    let view = encoded(&context.default_view);
    let label_path = format!("{base}/layout?view={view}");
    let overlay_path = format!("{base}/overlays");
    let trajectory_path = format!("{base}/trajectory?upper_id={}", context.upper_id);
    let (layout, overlay, trajectory, index, cameras) = futures_util::join!(
        saved_json::<LayoutConfig>(&label_path, owner.clone()),
        saved_json::<Value>(&overlay_path, owner.clone()),
        saved_json::<FlightTrack>(&trajectory_path, owner.clone()),
        event_index(&id, &base, owner.clone(), start, end),
        cameras::load_station_cameras(&id, owner.clone()),
    );
    if !owner.is_current() || !crate::auth::can_view_data() {
        return Err("Recording access changed. Choose the recording again.".into());
    }
    let (mut events, event_note) = index;
    let track = trajectory
        .and_then(replay_view::checked_track)
        .ok()
        .map(Rc::new);
    let overlay = overlay.unwrap_or_default();
    extend_events(&mut events, track.as_deref(), &overlay, start, end);
    let ambiguous =
        diagrams::ambiguous_senders(context.series.iter().map(|s| (&s.data_type, &s.sender_id)));
    Ok(Loaded(Rc::new(Archive {
        owner: Some(owner),
        file: None,
        context,
        start,
        end,
        events,
        event_note,
        labels: layout
            .as_ref()
            .map(saved_replay::layout_labels)
            .unwrap_or_default(),
        track,
        cameras,
        overlay: Rc::new(overlay),
        ambiguous,
    })))
}

#[derive(Deserialize)]
struct EventPage {
    recording: String,
    events: Vec<Event>,
    next: Option<Continuation>,
}

#[derive(Deserialize, PartialEq)]
struct Continuation {
    after_ms: i64,
    after_id: String,
}

const EVENT_LIMIT: usize = 20_000;

async fn event_index(
    id: &str,
    base: &str,
    owner: Rc<ExportOwner>,
    start: i64,
    end: i64,
) -> (Vec<Event>, Option<&'static str>) {
    let path = format!("{base}/events?start_ms={start}&end_ms={end}");
    let mut query = path.clone();
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    loop {
        let Ok(page) = saved_json::<EventPage>(&query, owner.clone()).await else {
            // Old archives may only expose the recorded alert list.
            if rows.is_empty() && owner.is_current() {
                if let Ok(saved) = saved_json::<Value>(&format!("{base}/alerts"), owner).await {
                    for (index, alert) in
                        saved["alerts"].as_array().into_iter().flatten().enumerate()
                    {
                        if let (Some(t), Some(label)) =
                            (alert["timestamp_ms"].as_i64(), alert["message"].as_str())
                            && (start..=end).contains(&t)
                        {
                            rows.push(Event {
                                id: format!("alert-{index}"),
                                timestamp_ms: t,
                                kind: "alert".into(),
                                label: label.to_owned(),
                                source: "Recorded alerts".into(),
                            });
                        }
                    }
                }
            }
            return (rows, Some("The full event list is unavailable."));
        };
        let mut next = page.next;
        if page.recording != id
            || page.events.iter().any(|e| {
                !(start..=end).contains(&e.timestamp_ms)
                    || e.id.is_empty()
                    || !seen.insert(e.id.clone())
            })
            || next.as_ref().is_some_and(|n| {
                page.events
                    .last()
                    .is_none_or(|e| (e.timestamp_ms, &e.id) != (n.after_ms, &n.after_id))
            })
        {
            return (rows, Some("The event list is incomplete."));
        }
        rows.extend(page.events);
        let Some(n) = next.take() else {
            return (rows, None);
        };
        if rows.len() >= EVENT_LIMIT {
            return (
                rows,
                Some("Only the first part of this long event list is shown."),
            );
        }
        query = format!(
            "{path}&after_ms={}&after_id={}",
            n.after_ms,
            encoded(&n.after_id)
        );
    }
}

// Only explicit network timestamps are markers. A peak value alone supplies no time.
fn extend_events(
    events: &mut Vec<Event>,
    track: Option<&FlightTrack>,
    overlay: &Value,
    start: i64,
    end: i64,
) {
    let mut ids: BTreeSet<String> = events.iter().map(|e| e.id.clone()).collect();
    let mut push = |id: String, ms: i64, kind: &str, label: &str, source: &str| {
        if (start..=end).contains(&ms) && !label.trim().is_empty() && ids.insert(id.clone()) {
            events.push(Event {
                id,
                timestamp_ms: ms,
                kind: kind.to_owned(),
                label: label.to_owned(),
                source: source.to_owned(),
            });
        }
    };
    if let Some(track) = track {
        for (i, event) in track.events.iter().enumerate() {
            let label = event
                .label
                .as_deref()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or(&event.kind);
            push(
                format!("trajectory-{i}"),
                event.t_ms,
                &event.kind,
                label,
                "Recorded trajectory",
            );
        }
    }
    for (field, label) in [
        ("ignition_ms", "Ignition"),
        ("burn_start_ms", "Burn start"),
        ("peak_thrust_ms", "Maximum thrust"),
        ("transition_ms", "Transition"),
        ("burn_end_ms", "Burn end"),
    ] {
        if let Some(time) = overlay["thrust"][field].as_i64() {
            push(
                format!("report-{field}"),
                time,
                field,
                label,
                "Saved report",
            );
        }
    }
    events.sort_by_key(|e| e.timestamp_ms);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn archive_requires_exact_id_explicit_read_only_and_a_known_interval() {
        let mut ctx = ReplayContext {
            recording: "a".into(),
            replay: true,
            read_only: true,
            start_ms: Some(1),
            end_ms: Some(1),
            ..Default::default()
        };
        assert_eq!(interval("a", &ctx), Ok((1, 1)));
        assert!(interval("b", &ctx).is_err());
        ctx.read_only = false;
        assert!(interval("a", &ctx).is_err());
        ctx.read_only = true;
        ctx.end_ms = Some(0);
        assert!(interval("a", &ctx).is_err());
        ctx.end_ms = None;
        assert!(interval("a", &ctx).is_err());
    }

    #[test]
    fn timestamps_are_recorded_and_bound_to_the_interval_including_coincident_entries() {
        let mut rows = vec![Event {
            id: "msg1".into(),
            timestamp_ms: 5,
            label: "Same instant".into(),
            ..Default::default()
        }];
        extend_events(
            &mut rows,
            None,
            &json!({"thrust":{"ignition_ms":5,"transition_ms":12,"peak_thrust_n":9.0}}),
            1,
            10,
        );
        extend_events(&mut rows, None, &json!({"thrust":{"ignition_ms":5}}), 1, 10);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "msg1");
        assert_eq!(rows[1].timestamp_ms, 5);
        assert_eq!(rows[1].source, "Saved report");
        assert!(!read_reason(403, "private").contains("private"));
    }
}
