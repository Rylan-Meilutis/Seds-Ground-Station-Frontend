use super::*;
use crate::telemetry_dashboard::replay::replay_view::checked_track;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Map, Value};

pub(super) fn trajectory(session: &Session, document: &Value) -> Option<Rc<FlightTrack>> {
    let value = session
        .trajectory
        .as_ref()
        .or_else(|| document.pointer("/replay_extras/trajectory"))?;
    let track = checked_track(FlightTrack::deserialize(value).ok()?).ok()?;
    if track.points.iter().any(|p| {
        !(-90.0..=90.0).contains(&p.latitude)
            || !(-180.0..=180.0).contains(&p.longitude)
            || !p.altitude_m.is_finite()
    }) || track
        .points
        .windows(2)
        .any(|w| w[0].timestamp_ms > w[1].timestamp_ms)
    {
        return None;
    }
    Some(Rc::new(track))
}

pub(super) fn events(
    session: &Session,
    doc: &Value,
    track: Option<&FlightTrack>,
    start_ms: i64,
    end_ms: i64,
) -> Vec<Event> {
    let mut out = Vec::new();
    let mut push = |id: String, stamp: i64, kind: &str, label: &str, source: &str| {
        if (start_ms..=end_ms).contains(&stamp) && !label.trim().is_empty() {
            out.push(Event {
                id,
                timestamp_ms: stamp,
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
                format!("track-{i}"),
                event.t_ms,
                &event.kind,
                label,
                "Recorded trajectory",
            );
        }
    }
    for (i, alert) in session.alerts.iter().enumerate() {
        push(
            format!("alert-{i}"),
            alert.t_ms,
            if alert.warning { "warning" } else { "error" },
            &alert.message,
            "Saved alert",
        );
    }
    for (i, (stamp, state)) in session.states.iter().enumerate() {
        push(format!("state-{i}"), *stamp, "state", state, "Saved state");
    }
    let review = &doc["replay_extras"]["flight_review"];
    let flight = review.get("flight").unwrap_or(review);
    for (i, event) in flight["events"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        if let (Some(stamp), Some(label)) = (event["t_ms"].as_i64(), metadata::text(&event["name"]))
        {
            push(
                format!("review-{i}"),
                stamp,
                "milestone",
                label,
                "Saved review",
            );
        }
    }
    out.sort_by_key(|event| event.timestamp_ms);
    out
}

const MAX_TILES: usize = 128; // Same in-memory tile limit as the portable player.
fn tile_key(key: &str) -> bool {
    let mut parts = key.split('/');
    let mut valid = |width| {
        parts.next().is_some_and(|part| {
            !part.is_empty() && part.len() <= width && part.bytes().all(|b| b.is_ascii_digit())
        })
    };
    valid(2) && valid(8) && valid(8) && parts.next().is_none()
}

pub(super) fn terrain(session: &Session, extras: &Value) -> Option<Rc<Value>> {
    let mut view = Map::new();
    for (key, stored) in [
        ("terrain", session.terrain.as_ref()),
        ("terrain_near", session.terrain_near.as_ref()),
        ("buildings", session.buildings.as_ref()),
    ] {
        if let Some(value) = stored
            .or_else(|| extras.get(key))
            .filter(|value| value.is_object())
        {
            view.insert(key.into(), value.clone());
        }
    }
    let mut tiles = Map::new();
    for (key, body) in session
        .tiles()
        .into_iter()
        .filter(|(key, _)| tile_key(key))
        .take(MAX_TILES)
    {
        tiles.insert(key, Value::String(STANDARD.encode(body.as_slice())));
    }
    if let Some(saved) = extras["terrain_tiles"].as_object() {
        for (key, value) in saved {
            if tiles.len() == MAX_TILES {
                break;
            }
            if tile_key(key)
                && !tiles.contains_key(key)
                && value.as_str().is_some_and(|s| {
                    !s.is_empty()
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'+' | b'='))
                })
            {
                tiles.insert(key.clone(), value.clone());
            }
        }
    }
    if !tiles.is_empty() {
        // Imported recordings may have their own tile provider. Keep these
        // credits with the embedded images, never with the station cache.
        if let Some(source) = extras["imagery_attribution"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 1024 && !s.chars().any(char::is_control))
        {
            view.insert("imagery_attribution".into(), Value::String(source.into()));
        }
        view.insert("terrain_tiles".into(), Value::Object(tiles));
    }
    (!view.is_empty()).then(|| Rc::new(Value::Object(view)))
}
