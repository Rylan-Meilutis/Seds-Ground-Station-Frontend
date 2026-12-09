//! GET endpoints and replay queries.
use super::*;

impl LocalStation {
    /// The JSON a station returns for `GET path` at `wall`, `None` when this
    /// device does not serve it.
    pub(super) fn get_json(&self, path: &str, query: &str, wall: i64) -> Option<Value> {
        let clock = self.clock.get();
        let at = self.wrap(self.position(wall));
        Some(match path {
            "/api/auth/session" => self.session_status(),
            // A replay shows the station settings it snapshotted (writes are
            // refused as read-only replay); demo mode has none to show.
            "/api/station/settings/access" => {
                let settings: Vec<Value> = [
                    ("flight_profile", "mission"),
                    ("fill_targets", "mission"),
                    ("auto_zero", "loadcells"),
                    ("kg50_input", "loadcells"),
                    ("gse_config", "sequences"),
                    ("apogee_planner_run", "flight"),
                ]
                .iter()
                .map(|(id, section)| json!({"id": id, "section": section, "label": "", "requires": [], "editable": true}))
                .collect();
                json!({"version": 1, "settings": settings})
            }
            "/flightstate" => self.state_frames(wall).0,
            "/api/recent" => self.recent(wall),
            "/api/boards" => self.board_json(wall),
            "/api/network_topology" => self.topology_json(wall),
            "/api/alerts" => {
                let pos = self.position(wall);
                let mut out = Vec::new();
                self.alerts_between((pos - 20 * 60_000).max(self.origin()), pos, |p, a| out.push(json!({"timestamp_ms": clock.wall_of(p), "message": a.message, "severity": if a.warning {"warning"} else {"error"}})));
                Value::Array(out)
            }
            "/api/notifications" | "/api/messages" => json!([]),
            "/api/action_policy" => json!({
                "key_enabled": true, "software_buttons_enabled": true,
                "controls": self.commands().into_iter().map(|cmd| json!({"cmd": cmd, "enabled": true, "blink": "none", "actuated": null})).collect::<Vec<_>>()
            }),
            "/api/launch_clock" => self.launch_clock(wall),
            "/api/flight_maxima" => {
                serde_json::to_value(self.maxima_at(self.position(wall))).ok()?
            }
            "/api/recording_status" => json!({"mode": "idle", "db_path": null}),
            "/api/network_time" | "/api/system/time" => {
                json!({"timestamp_ms": wall, "utc_ms": wall})
            }
            "/api/recordings" => self.recordings(),
            "/api/gps" => match self.session.track(at).last() {
                Some((lat, lon, _)) => json!({"rocket": {"lat": lat, "lon": lon}}),
                None => json!({"rocket": null}),
            },
            "/api/layout" => self.session.layout.clone(),
            // No machine translations on this device: the UI's own wording.
            "/api/i18n/catalog" => {
                let lang = query
                    .split('&')
                    .find_map(|p| p.strip_prefix("lang="))
                    .map(percent_decode)
                    .unwrap_or_else(|| "en".into());
                json!({"lang": lang, "translations": {}})
            }
            "/api/station_mode" => self.station_mode(),
            "/api/station-modes" => self.station_modes(),
            "/api/flight_review/live" => self.live_review(),
            "/api/vehicle_visualization" => self
                .session
                .replay_document
                .as_ref()
                .map(|d| d["view_config"].clone())
                .filter(Value::is_object)?,
            "/api/antenna/status" => self.recorded_stations()?,
            "/api/map_config" if self.session.is_demo() => super::super::demo::map_config(),
            _ if self.replay_id().is_some_and(|id| {
                path == format!("/api/recordings/{}/replay/export", percent_component(&id))
            }) =>
            {
                self.session.replay_document.clone()?
            }
            // With no recorded trajectory (the demo, a portable replay file) the
            // track and its phases come from the rows and the state timeline.
            "/api/flight_phases" if self.session.trajectory.is_none() => self.flight_phases(wall),
            // The flight plans a bundle carries (a plan bundle's own plan and the
            // station's recent ones), listed and served as the station does.
            "/api/flight_plans" => json!({
                "plans": self.session.plans.iter().map(|plan| json!({
                    "id": plan.id, "label": plan.label, "kind": plan.kind, "created_ms": plan.created_ms, "created_by": plan.created_by,
                    "fill_kg": plan.summary.fill_kg, "apogee_m": plan.summary.apogee_m,
                    "landing": plan.landing.as_ref().map(|l| json!({"lat_deg": l.lat_deg, "lon_deg": l.lon_deg})),
                    "warnings": plan.warnings.len(),
                })).collect::<Vec<_>>(),
            }),
            _ if path.starts_with("/api/flight_plans/")
                && !path["/api/flight_plans/".len()..].contains('/') =>
            {
                let id = percent_decode(&path["/api/flight_plans/".len()..]);
                serde_json::to_value(self.session.plans.iter().find(|plan| plan.id == id)?).ok()?
            }
            "/api/recovery_search" if self.session.recovery_search.is_none() => {
                json!({"format": "gs26.recovery_search", "active": false, "overlay": null})
            }
            "/api/recordings/store" => {
                let legacy: Vec<Value> = self
                    .recordings()
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|r| json!({"id": r["id"], "bytes": r["bytes"]}))
                    .collect();
                json!({"always_on": false, "groups": [], "legacy": legacy})
            }
            // Filtered lists a bundle carries (no route of their own); empty otherwise.
            "/api/burn_reports" => {
                json!({"reports": self.session.listed("derived/burn_reports.json")})
            }
            "/api/fire_archive" => {
                json!({"fires": self.session.listed("derived/fire_archive.json")})
            }
            "/api/checklists" => {
                if self.session.is_demo() {
                    super::super::demo::checklists()
                } else {
                    json!({"revision": 0, "enforce_before_launch": false, "checklists": []})
                }
            }
            _ if path.starts_with("/api/recordings/") && path.ends_with("/replay") => {
                self.replay_snapshot()?
            }
            _ if self.recording_id().is_some_and(|id| {
                path == format!("/api/recordings/{}/firmware", percent_component(&id))
            }) =>
            {
                self.firmware_record()
            }
            _ if path.starts_with("/api/recordings/") && path.ends_with("/replay/window") => {
                self.replay_window(query)?
            }
            _ => {
                if let Some(value) = self.session.get(&format!("{path}?{query}"), at) {
                    return Some(value);
                }
                return None;
            }
        })
    }

    /// `GET /api/flight_phases` computed from the GPS rows and the state
    /// timeline, stamped on the wall clock like the pushed rows.
    pub(super) fn flight_phases(&self, wall: i64) -> Value {
        let clock = self.clock.get();
        let to = self.position(wall);
        let base = to - self.wrap(to);
        let at = self.wrap(to);
        let phase_of = |state: &str| match state {
            "Launch" | "Ascent" => "boost",
            "Coast" | "Apogee" => "coast",
            "Descent" | "Reefing" | "ParachuteDeploy" => "drogue",
            "Landed" | "Recovery" => "landed",
            _ => "pad",
        };
        let mut phases: Vec<(String, i64)> = Vec::new();
        for (t, state) in self.session.states.iter().filter(|(t, _)| *t <= at) {
            let phase = phase_of(state).to_string();
            if phases.last().is_none_or(|(p, _)| *p != phase) {
                phases.push((phase, clock.wall_of(base + t)));
            }
        }
        let segments: Vec<Value> = phases.iter().enumerate().map(|(i, (phase, start))| json!({"phase": phase, "start_ms": start, "end_ms": phases.get(i + 1).map(|n| n.1)})).collect();
        let phase_at = |t: i64| {
            phases
                .iter()
                .rev()
                .find(|(_, start)| *start <= t)
                .map(|(p, _)| p.clone())
        };
        let track = self.session.track(at);
        let gps_times: Vec<i64> = ["GPS_NAV", "GPS_DATA", "GPS"]
            .iter()
            .flat_map(|ty| {
                self.session
                    .samples
                    .iter()
                    .filter(move |s| s.data_type == *ty && s.t_ms <= at)
            })
            .filter(|s| {
                s.values
                    .first()
                    .copied()
                    .flatten()
                    .is_some_and(|v| v.abs() > 0.0001)
            })
            .map(|s| s.t_ms)
            .collect();
        let points: Vec<Value> = track.iter().zip(gps_times).map(|((lat, lon, alt), t)| {
            let stamp = clock.wall_of(base + t);
            json!({"timestamp_ms": stamp, "latitude": lat, "longitude": lon, "altitude_m": alt, "phase": phase_at(stamp)})
        }).collect();
        let mut events: Vec<(i64, Value)> = Vec::new();
        // The station's labelled events (GroundStation26 flight_phases.rs): an
        // abort per Aborted report (one per 5 s), the igniter attempts and the
        // thrust-stream fallback from its messages.
        let mut last_abort: Option<i64> = None;
        for (t, state) in self.session.states.iter().filter(|(t, _)| *t <= at) {
            if state == "Aborted" && last_abort.is_none_or(|a| t - a >= 5_000) {
                last_abort = Some(*t);
                events.push((
                    *t,
                    json!({"kind": "abort", "t_ms": clock.wall_of(base + t), "label": "Abort"}),
                ));
            }
        }
        for alert in self.session.alerts.iter().filter(|a| a.t_ms <= at) {
            if let Some((kind, label)) = message_event(&alert.message) {
                events.push((alert.t_ms, json!({"kind": kind, "t_ms": clock.wall_of(base + alert.t_ms), "label": label, "detail": alert.message})));
            }
        }
        events.sort_by_key(|e| e.0);
        let events: Vec<Value> = events.into_iter().map(|e| e.1).collect();
        json!({"points": points, "phases": segments, "events": events, "source_sender_id": "FC", "current_phase": phases.last().map(|p| p.0.clone()), "sampled": false})
    }

    /// `GET /api/antenna/status` from the station positions a replay carries
    /// (a bundle's `derived/stations.json`, the route's body at export): the
    /// ground station and RRLS fixes as the station reported them, so the map,
    /// the 3D map and the 3D replay place their markers. The rocket fix and
    /// signal strength of that moment are left out: tracking is live only.
    pub(super) fn recorded_stations(&self) -> Option<Value> {
        let stations = &self.session.replay_document.as_ref()?["replay_extras"]["stations"];
        let fix = |role: &str| stations.get(role).filter(|v| v.is_object()).cloned();
        let (ground_station, rrls) = (fix("ground_station"), fix("rrls"));
        if ground_station.is_none() && rrls.is_none() {
            return None;
        }
        Some(
            json!({"rocket": null, "ground_station": ground_station, "rrls": rrls, "rssi": null, "gpsd_configured": stations["gpsd_configured"].as_bool().unwrap_or(false)}),
        )
    }

    /// The replay document's rows (portable replay format, with ids).
    pub(super) fn replay_rows(&self) -> impl Iterator<Item = &Value> {
        self.session
            .replay_document
            .iter()
            .flat_map(|d| d["samples"].as_array().into_iter().flatten())
    }

    /// `GET /api/recordings/{id}/replay`: the frozen range of the recording.
    pub(super) fn replay_snapshot(&self) -> Option<Value> {
        let upper = self.replay_rows().filter_map(|r| r["id"].as_i64()).max()?;
        Some(
            json!({"upper_id": upper, "start_ms": self.session.start_ms(), "end_ms": self.session.end_ms()}),
        )
    }

    /// `GET /api/recordings/{id}/replay/window`: rows by id within a time
    /// window and type list, paged like the station, with the last row of
    /// each source before the window as seeds on the first page.
    pub(super) fn replay_window(&self, query: &str) -> Option<Value> {
        const PAGE: usize = 5_000;
        let param = |name: &str| {
            query
                .split('&')
                .find_map(|p| p.strip_prefix(name)?.strip_prefix('='))
                .map(percent_decode)
        };
        let number =
            |name: &str, default: i64| param(name).and_then(|v| v.parse().ok()).unwrap_or(default);
        let (upper, after) = (number("upper_id", i64::MAX), number("after_id", 0));
        let (start, end) = (number("start_ms", i64::MIN), number("end_ms", i64::MAX));
        let types: Vec<String> = param("types")
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let wanted = |r: &Value| {
            r["id"].as_i64().is_some_and(|id| id <= upper)
                && (types.is_empty() || types.iter().any(|t| r["data_type"] == t.as_str()))
        };
        let mut rows: Vec<&Value> = self
            .replay_rows()
            .filter(|r| {
                wanted(r)
                    && r["id"].as_i64() > Some(after)
                    && r["timestamp_ms"]
                        .as_i64()
                        .is_some_and(|t| t >= start && t <= end)
            })
            .collect();
        rows.sort_by_key(|r| r["id"].as_i64());
        let has_more = rows.len() > PAGE;
        rows.truncate(PAGE);
        let next_id = rows.last().and_then(|r| r["id"].as_i64()).unwrap_or(after);
        let mut seeds: Vec<Value> = Vec::new();
        if after == 0 {
            let mut last: std::collections::BTreeMap<(String, String), &Value> =
                std::collections::BTreeMap::new();
            for r in self
                .replay_rows()
                .filter(|r| wanted(r) && r["timestamp_ms"].as_i64().is_some_and(|t| t < start))
            {
                let key = (
                    r["sender_id"].as_str().unwrap_or_default().to_string(),
                    r["data_type"].as_str().unwrap_or_default().to_string(),
                );
                if last
                    .get(&key)
                    .is_none_or(|prev| prev["timestamp_ms"].as_i64() <= r["timestamp_ms"].as_i64())
                {
                    last.insert(key, r);
                }
            }
            seeds = last.into_values().cloned().collect();
        }
        Some(
            json!({"upper_id": upper.min(self.replay_snapshot()?["upper_id"].as_i64()?), "next_id": next_id, "has_more": has_more, "rows": rows, "seeds": seeds}),
        )
    }

    #[cfg(test)]
    pub(crate) fn get_json_for_test(&self, path_and_query: &str, wall: i64) -> Value {
        let (path, query) = path_and_query
            .split_once('?')
            .unwrap_or((path_and_query, ""));
        self.get_json(path, query, wall).unwrap_or(Value::Null)
    }

    pub(super) fn alerts_between(
        &self,
        from: i64,
        to: i64,
        mut each: impl FnMut(i64, &super::super::Alert),
    ) {
        if !self.looped() {
            for a in self
                .session
                .alerts
                .iter()
                .filter(|a| a.t_ms > from && a.t_ms <= to)
            {
                each(a.t_ms, a);
            }
            return;
        }
        let len = self.loop_len();
        let mut k = from.div_euclid(len);
        while k * len <= to {
            for a in &self.session.alerts {
                let pos = k * len + a.t_ms;
                if pos > from && pos <= to {
                    each(pos, a);
                }
            }
            k += 1;
        }
    }
}

/// The labelled event a station message stands for (the station's
/// `flight_phases::message_event`): igniter attempts and outcomes, the
/// thrust-stream fallback.
pub(super) fn message_event(text: &str) -> Option<(&'static str, &'static str)> {
    Some(if text.starts_with("Igniter fire attempt:") {
        ("igniter_attempt", "Igniter fire sent")
    } else if text.starts_with("Igniter fired:") {
        ("igniter_current", "Igniter current seen")
    } else if text.starts_with("Igniter fire attempted, no current seen") {
        ("igniter_no_current", "Igniter: no current")
    } else if text.starts_with("Igniter fire attempted, current not checked") {
        ("igniter_no_current", "Igniter: current not checked")
    } else if text.starts_with("Thrust stream fallback") {
        ("fallback", "Thrust fallback: predicted curve")
    } else {
        return None;
    })
}
