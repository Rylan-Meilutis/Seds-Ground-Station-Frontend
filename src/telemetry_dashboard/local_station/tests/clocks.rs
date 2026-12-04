//! Launch clocks, flight maxima and station positions.
use super::*;

pub(super) fn launch_clocks(frames: &[WsInMsg]) -> Vec<crate::telemetry_dashboard::LaunchClockMsg> {
    frames
        .iter()
        .filter_map(|f| match f {
            WsInMsg::LaunchClock(clock) => Some(clock.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_launch_clock_follows_the_playback_clock_at_any_speed_seek_and_pause() {
    use crate::telemetry_dashboard::LaunchClockKind;
    let station = LocalStation::new(demo::session(0), EPOCH);
    // Before the countdown: idle with the countdown length, as a station sends
    // it, and the bar shows what the header shows idle.
    assert_eq!(
        station
            .request_at("GET", "/api/launch_clock", None, EPOCH)
            .text(),
        r#"{"anchor_timestamp_ms":null,"duration_ms":10000,"kind":"idle"}"#
    );
    assert_eq!(
        station.tclock_text(station.playback(EPOCH).position),
        "T- 00:10"
    );
    // A seek into the countdown: a held sample of the time left, on the bar too.
    let wall = EPOCH + 1_000;
    station.seek(135_250, wall);
    let first = frames(&station, wall);
    let clocks = launch_clocks(&first);
    assert_eq!(
        clocks.len(),
        1,
        "a reconnect after a seek carries the clock"
    );
    assert_eq!(
        (
            clocks[0].kind,
            clocks[0].anchor_timestamp_ms,
            clocks[0].duration_ms
        ),
        (LaunchClockKind::TMinus, None, Some(4_750))
    );
    assert_eq!(
        station.tclock_text(station.playback(wall).position),
        "T- 00:04"
    );
    // 10x: one wall second is ten playback seconds, for the header and the bar alike.
    station.set_speed(10.0, false, wall);
    let later = frames(&station, wall + 1_000);
    let clocks = launch_clocks(&later);
    assert_eq!(
        (
            clocks[0].kind,
            clocks[0].anchor_timestamp_ms,
            clocks[0].duration_ms
        ),
        (LaunchClockKind::TPlus, None, Some(5_250))
    );
    assert_eq!(
        station.tclock_text(station.playback(wall + 1_000).position),
        "T+ 00:05"
    );
    // Every tick while the clock runs carries a sample.
    let tick = launch_clocks(&frames(&station, wall + 1_100));
    assert_eq!(tick[0].duration_ms, Some(6_250));
    // Paused: the clock holds, and nothing more is pushed for it.
    station.set_speed(10.0, true, wall + 1_100);
    assert!(
        launch_clocks(&frames(&station, wall + 60_000)).is_empty(),
        "a paused clock sends nothing new"
    );
    let held: crate::telemetry_dashboard::LaunchClockMsg = decode(&station, "/api/launch_clock");
    assert_eq!(held.duration_ms, Some(6_250));
    assert_eq!(
        station.tclock_text(station.playback(wall + 60_000).position),
        "T+ 00:06"
    );
}

#[test]
fn flight_maxima_are_computed_from_the_rows_as_the_station_does() {
    use crate::telemetry_dashboard::mission_phase::{FlightMaximaView, MaxQuantity};
    let station = LocalStation::new(demo::session(0), EPOCH);
    let maxima_in = |frames: &[WsInMsg]| {
        frames.iter().rev().find_map(|f| match f {
            WsInMsg::FlightMaxima(m) => Some(m.clone()),
            _ => None,
        })
    };
    // On the pad: no flight yet, nothing tracked (the station's initial snapshot).
    let pad = maxima_in(&frames(&station, EPOCH)).expect("the first frames carry the maxima");
    assert_eq!(pad, FlightMaximaView::default());
    // Mid-ascent after a seek: tracked from T-0 with T+ times.
    let wall = EPOCH + 10_000;
    station.seek(160_000, wall);
    let ascent = maxima_in(&frames(&station, wall)).expect("a reconnect carries the maxima");
    assert!(ascent.tracking);
    let (_, altitude) = ascent.quantity(MaxQuantity::Altitude);
    assert!(!altitude.is_empty(), "altitude maxima from the rows");
    assert!(
        altitude
            .iter()
            .all(|e| e.t_plus_ms.is_some_and(|t| (0..=20_000).contains(&t))),
        "{altitude:?}"
    );
    let sources: Vec<&str> = altitude.iter().map(|e| e.source.as_str()).collect();
    let mut sorted = sources.clone();
    sorted.sort_by_key(|s| {
        ["FC Kalman altitude", "Barometer altitude", "GPS altitude"]
            .iter()
            .position(|p| p == s)
    });
    assert_eq!(sources, sorted, "preferred source first");
    assert!(
        !ascent.quantity(MaxQuantity::Acceleration).1.is_empty()
            || !ascent.quantity(MaxQuantity::Speed).1.is_empty()
    );
    // Later in the flight the maxima only grow, and the JSON is the station's.
    let later =
        maxima_in(&frames(&station, wall + 60_000)).expect("maxima change as the flight climbs");
    let baro = |m: &FlightMaximaView| {
        m.altitude
            .iter()
            .find(|e| e.source == "Barometer altitude")
            .map(|e| e.value)
    };
    assert!(
        baro(&later) > baro(&ascent),
        "{:?} -> {:?}",
        baro(&ascent),
        baro(&later)
    );
    let route: Value = decode(&station, "/api/flight_maxima");
    for key in [
        "flight_anchor_ms",
        "tracking",
        "altitude",
        "speed",
        "acceleration",
        "fc_altitude",
        "fc_speed",
        "fc_acceleration",
    ] {
        assert!(route.get(key).is_some(), "{key} in {route}");
    }
    assert!(
        route["altitude"][0]["precedence"].is_u64()
            && route["altitude"][0]["timestamp_ms"].is_i64()
    );
    // Paused, nothing changes and nothing is pushed.
    station.set_speed(1.0, true, wall + 60_000);
    assert!(maxima_in(&frames(&station, wall + 90_000)).is_none());
    // A seek back before launch: the station holds no flight there.
    station.seek(100_000, wall + 90_000);
    assert_eq!(
        maxima_in(&frames(&station, wall + 90_000)),
        Some(FlightMaximaView::default())
    );
}

/// `GET /api/antenna/status` as the station answered it at export (a bundle's
/// `derived/stations.json`, listed under that route): the ground station and
/// RRLS fixes the map and 3D views place their markers from.
pub(super) fn antenna_status_body() -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "gpsd_configured": true,
        "ground_station": {"latitude": 31.7535, "longitude": -102.0505, "altitude_m": 884.0, "altitude_reference": "mean_sea_level", "accuracy_m": 2.5, "age_ms": 800, "stale": false, "source": "GroundStation GPS", "manual": false},
        "rocket": {"latitude": 31.7601, "longitude": -102.0391, "age_ms": 400, "stale": false, "source": "RF", "manual": false},
        "rrls": {"latitude": 31.7552, "longitude": -102.0418, "age_ms": 0, "stale": false, "source": "Saved RRLS (manual)", "manual": true},
        "rssi": {"rssi_dbm": -71.0, "age_ms": 300}
    }))
    .unwrap()
}

/// The fixture bundle with `derived/stations.json` added, listed with its
/// route as the station lists it (`route: false` leaves the route out, as an
/// older reader would find it).
pub(super) fn bundle_with_stations(route: bool) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let mut files = bundle::unzip(BUNDLE).unwrap();
    let body = antenna_status_body();
    let mut manifest: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    let mut entry = serde_json::json!({"path": "derived/stations.json", "bytes": body.len(), "media_type": "application/json",
        "sha256": Sha256::digest(&body).iter().map(|x| format!("{x:02x}")).collect::<String>()});
    if route {
        entry["route"] = "/api/antenna/status".into();
    }
    manifest["entries"].as_array_mut().unwrap().push(entry);
    files.insert(
        "manifest.json".into(),
        serde_json::to_vec(&manifest).unwrap(),
    );
    files.insert("derived/stations.json".into(), body);
    stored_zip(&files)
}

#[test]
fn a_bundles_station_positions_place_the_station_markers() {
    for route in [true, false] {
        let session = bundle::open("flight.gsreplay", &bundle_with_stations(route)).unwrap();
        // The 3D replay player: the document's extras.
        let extras = &session.replay_document.as_ref().unwrap()["replay_extras"];
        assert_eq!(extras["stations"]["ground_station"]["latitude"], 31.7535);
        let station = LocalStation::new(session, EPOCH);
        // The map and the 3D map: GET /api/antenna/status, decoded as the map does.
        let snapshot: crate::telemetry_dashboard::station_fix::Snapshot =
            decode(&station, "/api/antenna/status");
        let gs = snapshot.ground_station.expect("ground station placed");
        assert_eq!(
            (gs.latitude, gs.longitude, gs.altitude_m),
            (31.7535, -102.0505, Some(884.0))
        );
        assert!(gs.live());
        let rrls = snapshot.rrls.expect("RRLS placed");
        assert!(
            rrls.manual && !rrls.live(),
            "a saved fallback stays a saved fallback"
        );
        // The export moment's rocket fix and signal are not replayed as live tracking.
        let body: Value = decode(&station, "/api/antenna/status");
        assert_eq!(
            (
                body["rocket"].clone(),
                body["rssi"].clone(),
                body["gpsd_configured"].clone()
            ),
            (Value::Null, Value::Null, Value::Bool(true)),
            "route {route}"
        );
        assert!(station.misses().is_empty());
    }
    // Without station positions the route stays live only, in one sentence.
    let plain = LocalStation::new(bundle::open("flight.gsreplay", BUNDLE).unwrap(), EPOCH);
    let reply = plain.request_at("GET", "/api/antenna/status", None, EPOCH);
    assert_eq!(
        (reply.status, reply.text().as_str()),
        (
            404,
            "Antenna tracking is live only; it needs a Ground Station."
        )
    );
    let demo = LocalStation::new(demo::session(0), EPOCH);
    assert_eq!(
        demo.request_at("GET", "/api/antenna/status", None, EPOCH)
            .status,
        404
    );
}

#[test]
fn a_recording_without_a_countdown_length_shows_no_digits_while_idle() {
    // A recording's Launch is T-0: no countdown length to show before it.
    let station = LocalStation::new(bundle::open("flight.gsreplay", BUNDLE).unwrap(), EPOCH);
    assert_eq!(station.idle_countdown_ms(), None);
    assert_eq!(
        station.tclock_text(i64::MIN / 4),
        "T- --:--",
        "idle before the recording's Launch"
    );
}
