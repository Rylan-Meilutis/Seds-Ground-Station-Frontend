//! Rows, boards, topology, clocks, maxima and recordings as JSON frames.
use super::*;

impl LocalStation {
    /// Rows with unbounded positions in `(from, to]`, oldest first.
    pub(super) fn rows_between<'a>(
        &'a self,
        from: i64,
        to: i64,
        mut each: impl FnMut(i64, &'a super::super::Sample),
    ) {
        if to <= from {
            return;
        }
        let samples = &self.session.samples;
        if !self.looped() {
            let lo = samples.partition_point(|s| s.t_ms <= from);
            let hi = samples.partition_point(|s| s.t_ms <= to);
            for s in &samples[lo..hi] {
                each(s.t_ms, s);
            }
            return;
        }
        let len = self.loop_len();
        let mut k = from.div_euclid(len);
        while k * len <= to {
            let base = k * len;
            let a = (from - base).max(-1);
            let b = (to - base).min(len - 1);
            let lo = samples.partition_point(|s| s.t_ms <= a);
            let hi = samples.partition_point(|s| s.t_ms <= b);
            for s in &samples[lo..hi] {
                each(base + s.t_ms, s);
            }
            k += 1;
        }
    }

    pub(super) fn row_json(&self, clock: &Clock, pos: i64, s: &super::super::Sample) -> Value {
        let wall = clock.wall_of(pos);
        json!({"timestamp_ms": wall, "received_timestamp_ms": wall, "data_type": s.data_type, "sender_id": s.sender, "values": s.values})
    }

    pub(super) fn board_json(&self, wall: i64) -> Value {
        let clock = self.clock.get();
        let pos = self.position(wall);
        let at = self.wrap(pos);
        let mut boards = self.session.board_status(at);
        for board in &mut boards {
            if let Some(age) = board["age_ms"].as_i64() {
                let age = (age as f64 / clock.speed) as i64;
                board["age_ms"] = age.into();
                board["last_seen_ms"] = (wall - age).into();
            }
        }
        json!({"boards": boards})
    }

    pub(super) fn topology_json(&self, wall: i64) -> Value {
        let boards = self.board_json(wall);
        let mut nodes = vec![
            json!({"id": "gs", "label": "This device", "kind": "endpoint", "status": "online", "group": "ground", "show_in_details": true, "detail": self.mode_line()}),
        ];
        let mut links = Vec::new();
        let mut health = Vec::new();
        let observed = (self.position(wall) - self.origin()).max(0);
        for board in boards["boards"].as_array().into_iter().flatten() {
            let sender = board["sender_id"].as_str().unwrap_or_default();
            let online = board["age_ms"].as_i64().is_some_and(|age| age < 5_000);
            let id = sender.to_ascii_lowercase();
            nodes.push(json!({"id": id, "label": board["board_label"], "kind": "board", "status": if online {"online"} else {"offline"}, "group": "vehicle", "sender_id": sender, "endpoints": ["telemetry"], "show_in_details": true}));
            links.push(json!({"source": id, "target": "gs", "label": "telemetry", "status": if online {"online"} else {"offline"}}));
            if let Some(age) = board["age_ms"].as_i64() {
                health.push(json!({"sender_id": sender, "healthy": online, "age_ms": age, "last_seen_ms": board["last_seen_ms"], "disconnects": 0, "reconnects": 0,
                    "rx_observations": board["packet_count"], "observed_ms": observed, "offline_ms": 0, "longest_outage_ms": 0, "current_outage_ms": if online {0} else {age}}));
            }
        }
        json!({"generated_ms": wall, "simulated": false, "nodes": nodes, "links": links, "health": health})
    }

    /// `FlightState` and `MissionPhase` for the playback position.
    pub(super) fn state_frames(&self, wall: i64) -> (Value, Value, &'static str) {
        let at = self.wrap(self.position(wall));
        let name = self.session.state_at(at);
        let since = self
            .session
            .states
            .iter()
            .rev()
            .find(|(t, _)| *t <= at)
            .map_or(wall, |(t, _)| {
                self.clock.get().wall_of(self.position(wall) - at + t)
            });
        state_wire(&name, self.last_phase.get(), self.session.mode, since)
    }

    pub(super) fn mode_line(&self) -> String {
        match &self.session.source {
            Source::Demo => "Demo mode — no station connected".into(),
            Source::Replay { file_name } => format!("Replay: {file_name}"),
        }
    }

    pub(super) fn commands(&self) -> Vec<String> {
        let mut out = Vec::new();
        layout_commands(&self.session.layout, &mut out);
        if self.session.is_demo() {
            // The demo station's policy also lists the close commands its supply valves pair with.
            out.extend(
                super::super::demo::PAIRED_COMMANDS
                    .iter()
                    .map(|c| c.to_string()),
            );
        }
        out
    }

    pub(super) fn session_status(&self) -> Value {
        json!({
            "authenticated": true, "anonymous": true, "username": null, "session_type": "local",
            "station_name": self.session.title,
            "permissions": {"view_data": true, "send_commands": true, "sign_checklists": true, "voice_transmit": false, "camera_publish": false, "set_system_time": false},
            "expires_at_ms": null, "roles": [], "allowed_commands": [],
            "can_view_calibration": true, "can_edit_calibration": false
        })
    }

    /// The acknowledgement for anything that would change station state.
    pub(crate) fn refusal(&self, what: &str) -> String {
        match self.session.source {
            Source::Demo => {
                format!("Demo: “{what}” acknowledged. Nothing was sent; no station is connected.")
            }
            Source::Replay { .. } => format!("Replay is read-only: “{what}” was not sent."),
        }
    }

    /// Session-axis time of the recorded (or scenario) Launch state.
    pub(super) fn launch_at(&self) -> Option<i64> {
        self.session
            .states
            .iter()
            .find(|(_, s)| s == "Launch")
            .map(|(t, _)| *t)
    }

    /// From Launch to T-0: the demo counts down; a recording's Launch is T-0.
    pub(super) fn countdown_ms(&self) -> i64 {
        if self.session.is_demo() {
            DEMO_COUNTDOWN_MS
        } else {
            0
        }
    }

    /// The T clock at unbounded position `pos`.
    pub(crate) fn tclock_at(&self, pos: i64) -> TClock {
        let at = self.wrap(pos);
        let Some(launch) = self.launch_at() else {
            return TClock::Idle;
        };
        let zero = launch + self.countdown_ms();
        if at >= zero {
            TClock::Plus(at - zero)
        } else if at >= launch {
            TClock::Minus(zero - at)
        } else {
            TClock::Idle
        }
    }

    /// The countdown length an idle clock carries, as a station's idle
    /// `LaunchClock` does: none for a recording, whose Launch is T-0.
    pub(crate) fn idle_countdown_ms(&self) -> Option<i64> {
        Some(self.countdown_ms()).filter(|ms| *ms > 0)
    }

    /// The T clock at a playback position as the dashboard header shows it.
    pub(crate) fn tclock_text(&self, pos: i64) -> String {
        use super::super::super::tclock::{launch_clock_text, no_launch_clock_text};
        match self.tclock_at(pos) {
            TClock::Idle => self
                .idle_countdown_ms()
                .map(|length| launch_clock_text(false, length))
                .unwrap_or_else(no_launch_clock_text),
            TClock::Minus(left) => launch_clock_text(false, left),
            TClock::Plus(elapsed) => launch_clock_text(true, elapsed),
        }
    }

    /// `LaunchClock` / `GET /api/launch_clock` at `wall`: held samples (no
    /// anchor), which the dashboard shows as sent without advancing them on
    /// its own clock. A sample goes out on every tick while the clock runs,
    /// so the header follows the playback clock at any speed and stops when
    /// playback pauses.
    pub(super) fn launch_clock(&self, wall: i64) -> Value {
        match self.tclock_at(self.position(wall)) {
            TClock::Minus(left) => {
                json!({"kind": "t_minus", "anchor_timestamp_ms": null, "duration_ms": left})
            }
            TClock::Plus(elapsed) => {
                json!({"kind": "t_plus", "anchor_timestamp_ms": null, "duration_ms": elapsed})
            }
            TClock::Idle => {
                json!({"kind": "idle", "anchor_timestamp_ms": null, "duration_ms": self.idle_countdown_ms()})
            }
        }
    }

    /// Unbounded position of the newest T-0 at or before `pos`, and the end
    /// (exclusive) of that flight's T+ count (the demo's loop end).
    pub(super) fn flight_zero(&self, pos: i64) -> Option<(i64, i64)> {
        let zero = self.launch_at()? + self.countdown_ms();
        if self.looped() {
            let len = self.loop_len();
            let k = (pos - zero).div_euclid(len);
            let z = k * len + zero;
            (z > self.origin()).then_some((z, (k + 1) * len))
        } else {
            (zero <= pos).then_some((zero, i64::MAX))
        }
    }

    /// The current flight's maxima at unbounded position `to`, as the station
    /// computes them from the rows it has received.
    pub(super) fn maxima_at(&self, to: i64) -> FlightMaxima {
        let clock = self.clock.get();
        let flight = self.flight_zero(to);
        let mut slot = self.maxima.borrow_mut();
        let track = match slot.take() {
            Some(track) if track.zero == flight.map(|f| f.0) => slot.insert(track),
            _ => slot.insert(match flight {
                Some((zero, _)) => MaximaTrack {
                    zero: Some(zero),
                    upto: zero - 1,
                    maxima: FlightMaxima::flight(clock.wall_of(zero)),
                },
                None => MaximaTrack {
                    zero: None,
                    upto: to,
                    maxima: FlightMaxima::default(),
                },
            }),
        };
        if let Some((zero, end)) = flight {
            let upto = to.min(end - 1);
            if upto > track.upto {
                let maxima = &mut track.maxima;
                self.rows_between(track.upto, upto, |pos, s| {
                    maxima.observe_row(&s.data_type, &s.values, pos - zero, clock.wall_of(pos))
                });
                track.upto = upto;
            }
        }
        track.maxima.tracking = flight.is_some() && matches!(self.tclock_at(to), TClock::Plus(_));
        track.maxima.clone()
    }

    pub(super) fn recent(&self, wall: i64) -> Value {
        let clock = self.clock.get();
        let to = self.position(wall);
        let mut rows = Vec::new();
        self.rows_between((to - RECENT_MS).max(self.origin()), to, |pos, s| {
            rows.push((pos, s))
        });
        let skip = rows.len().saturating_sub(RECENT_MAX_ROWS);
        Value::Array(
            rows[skip..]
                .iter()
                .map(|(pos, s)| self.row_json(&clock, *pos, s))
                .collect(),
        )
    }

    /// The recording a replay file (or the demo) stands for; its replay
    /// document is served as that recording's `GET …/replay/export`.
    pub(super) fn replay_id(&self) -> Option<String> {
        let document = self.session.replay_document.as_ref()?;
        Some(
            document["recording"]
                .as_str()
                .filter(|r| !r.is_empty())
                .unwrap_or("replay")
                .to_string(),
        )
    }

    /// The recording this session plays: a bundle's source recording, or
    /// the recording a replay document (or the demo) stands for.
    pub(crate) fn recording_id(&self) -> Option<String> {
        self.session
            .manifest
            .as_ref()
            .and_then(|m| m["source"]["recording"].as_str().map(str::to_owned))
            .or_else(|| self.replay_id())
    }

    /// `GET /api/recordings/{id}/firmware` when the session has no bundle
    /// entry for it: the demo's boards, or the boards a replay file heard
    /// (a portable replay file carries no health reports).
    pub(super) fn firmware_record(&self) -> Value {
        if self.session.is_demo() {
            return super::super::demo::firmware(&self.session);
        }
        let boards: Vec<Value> = self.session.boards.iter().map(|b| {
            let rows = self.session.samples.iter().filter(|s| s.sender == b.sender).count();
            json!({"sender_id": b.sender, "board_label": b.label, "rows": rows, "firmware": null, "firmware_source": null, "health": null})
        }).collect();
        json!({"recording": self.recording_id(), "provenance": null, "identity_note": "This replay file holds the recorded rows only, not the boards' health reports or firmware builds; a replay bundle (.gsreplay) carries the health reports.",
            "boards": boards, "updates": []})
    }

    /// The station mode the session was recorded in (`GET /api/station_mode` id).
    pub(super) fn recorded_mode_id(&self) -> String {
        let recorded = self
            .session
            .manifest
            .as_ref()
            .and_then(|m| m["recorded_mode"].as_str())
            .or_else(|| {
                self.session
                    .replay_document
                    .as_ref()
                    .and_then(|d| d["replay_context"]["recorded_mode"].as_str())
            });
        recorded
            .filter(|m| !m.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| match self.session.mode {
                super::super::Mode::TestFire => "test_fire".into(),
                super::super::Mode::GroundTest => "integrated_ground_test".into(),
                super::super::Mode::Hitl => "hitl".into(),
                super::super::Mode::Flight => "normal".into(),
            })
    }

    /// `GET /api/station_mode`: the recorded mode, as a station reports its own.
    pub(super) fn station_mode(&self) -> Value {
        let id = self.recorded_mode_id();
        let profile = super::mode_profiles::profile(&id);
        json!({"authority": "local_primary", "effective_mode": id, "error": null, "execution_mode": "compiled_mode", "local_build_mode": id,
            "local_capabilities_match": true, "output_domain": "build_defined", "persisted": false, "primary_station": null,
            "retained_configuration": null, "synchronized": true, "mode_profile": profile})
    }

    /// `GET /api/station-modes`: the recorded mode as the only one; changing
    /// mode needs a station.
    pub(super) fn station_modes(&self) -> Value {
        let id = self.recorded_mode_id();
        let profile = super::mode_profiles::profile(&id);
        let label = profile
            .as_ref()
            .and_then(|p| p["label"].as_str())
            .unwrap_or(&id)
            .to_owned();
        let what = if self.session.is_demo() {
            "Demo mode"
        } else {
            "This replay"
        };
        json!({"version": 2, "backend_instance": "local-station", "principal_context": "local", "authority_id": "local-station",
            "revision": "local", "policy_epoch": null, "authority_current": true, "valid_for_ms": 30_000, "epoch_fencing_supported": false,
            "control_origin_required": false, "admissions_open": true,
            "current": {"id": id, "mode_id": id, "label": format!("{label} · recorded"), "simulation": false, "output_domain": "Recorded data on this device", "firmware_sim": false},
            "modes": [{"id": id, "label": label, "profile": profile}], "permissions": {"can_change": false, "can_cancel_transition": false},
            "change_supported": false, "cancel_supported": false, "options": [], "transition": null,
            "reason": format!("{what} shows the mode the data was recorded in; changing mode needs a Ground Station.")})
    }

    /// `GET /api/flight_review/live`: the session's recorded review (a
    /// bundle's `GET /api/flight_review/recording/{id}`) as the live one.
    pub(super) fn live_review(&self) -> Value {
        let recorded = self
            .recording_id()
            .and_then(|id| {
                self.session.route_entry(
                    &format!("/api/flight_review/recording/{}", percent_component(&id)),
                    "",
                )
            })
            .and_then(|reply| serde_json::from_slice::<Value>(&reply.body).ok());
        let mode = recorded
            .as_ref()
            .and_then(|r| r["mode"].as_str().map(str::to_owned))
            .unwrap_or_else(|| self.recorded_mode_id());
        let motor = recorded
            .as_ref()
            .map_or(Value::Null, |r| r["motor"].clone());
        let flight = recorded
            .as_ref()
            .map_or(Value::Null, |r| r["flight"].clone());
        // The recorded review's own simulated flags, notice and mode label.
        let field = |key: &str| recorded.as_ref().map_or(Value::Null, |r| r[key].clone());
        let flag = |key: &str| field(key).as_bool().unwrap_or(false);
        json!({"mode": mode, "mode_label": field("mode_label").as_str().unwrap_or_default(),
            "igt_active": flag("integrated_ground_test") || mode == "integrated_ground_test", "firmware_sim": false,
            "simulated": flag("simulated"), "motor_simulated": flag("motor_simulated"), "flight_simulated": flag("flight_simulated"),
            "simulated_notice": field("simulated_notice"),
            "show_motor": !motor.is_null() || matches!(mode.as_str(), "test_fire" | "integrated_ground_test"),
            "show_flight": !flight.is_null() || matches!(mode.as_str(), "normal" | "hitl" | "integrated_ground_test"),
            "capture": null, "motor": motor, "flight": flight,
            "latest_capture_id": recorded.as_ref().and(self.recording_id()), "latest_capture_label": recorded.as_ref().and_then(|r| r["label"].as_str().map(str::to_owned))})
    }

    pub(super) fn recordings(&self) -> Value {
        let clock = self.clock.get();
        let wall = |t: i64| {
            if self.session.is_demo() {
                clock.wall_of(t)
            } else {
                t
            }
        };
        let mut list: Vec<Value> = self
            .session
            .recordings
            .iter()
            .map(|r| json!({"id": r.id, "bytes": r.bytes, "active": false, "kind": r.kind, "label": r.label, "start_ms": wall(r.start_ms), "end_ms": wall(r.end_ms)}))
            .collect();
        if self.session.manifest.is_none()
            && let Some(id) = self.replay_id()
            && !list.iter().any(|r| r["id"] == id.as_str())
        {
            list.insert(0, json!({"id": id, "bytes": 0, "active": false, "kind": "capture", "label": format!("{} (replay file)", self.session.title),
                "start_ms": self.session.start_ms(), "end_ms": self.session.end_ms()}));
        }
        if let Some(manifest) = &self.session.manifest
            && let Some(id) = manifest["source"]["recording"].as_str()
        {
            list.insert(0, json!({"id": id, "bytes": self.session.csv.as_ref().map_or(0, |c| c.len()), "active": false, "kind": "capture",
                "label": format!("{} (replay bundle)", self.session.title), "start_ms": self.session.start_ms(), "end_ms": self.session.end_ms()}));
        }
        Value::Array(list)
    }
}
