//! Requests, commands and the frames sent each tick.
use super::*;

impl LocalStation {
    /// One HTTP request as the station would answer it. Writes are answered
    /// here and never forwarded.
    pub(crate) fn request(&self, method: &str, path_and_query: &str, body: Option<&[u8]>) -> Reply {
        self.request_at(
            method,
            path_and_query,
            body,
            super::super::super::current_wallclock_ms(),
        )
    }

    /// [`Self::request`] at wall-clock time `wall`.
    pub(crate) fn request_at(
        &self,
        method: &str,
        path_and_query: &str,
        _body: Option<&[u8]>,
        wall: i64,
    ) -> Reply {
        let (path, query) = path_and_query
            .split_once('?')
            .unwrap_or((path_and_query, ""));
        if !method.eq_ignore_ascii_case("GET") {
            // Signing out of a local station leaves it.
            if path == "/api/auth/logout" {
                return json_reply(&json!({"ok": true}));
            }
            // A computation, not a write: it runs on a station.
            if path == "/api/los_prediction/simulate" {
                return text_reply(
                    501,
                    "Signal-loss simulation runs on a station: open this recording from a connected dashboard to simulate it.",
                );
            }
            if path == "/api/command" {
                let cmd = _body
                    .and_then(|b| serde_json::from_slice::<Value>(b).ok())
                    // `{"cmd"}` (socket frame), or the `POST /api/command` body:
                    // the name as a string, or `{"command"}`.
                    .and_then(|v| {
                        v.as_str()
                            .or_else(|| v["cmd"].as_str())
                            .or_else(|| v["command"].as_str())
                            .map(str::to_owned)
                    })
                    .unwrap_or_else(|| "command".into());
                self.acknowledge(&cmd);
                return text_reply(409, &self.refusal(&cmd));
            }
            return text_reply(
                409,
                &self.refusal(&format!(
                    "{} {}",
                    method.to_ascii_uppercase(),
                    percent_decode(path)
                )),
            );
        }
        // Exports (CSV, reports, review zips) as the station writes them, from a bundle.
        if let Some(inputs) = &self.session.exports
            && let Some(answer) = super::super::exports::answer_at(inputs, path_and_query, wall)
        {
            return match answer {
                Ok(file) => reply(200, file.bytes, file.content_type),
                Err((status, message)) => text_reply(status, &message),
            };
        }
        // Bundle entries: the station's own bytes.
        if let Some(found) = self.session.route_entry(path, query) {
            return found;
        }
        // The demo station's records exports (checklists, recovery history).
        if self.session.is_demo()
            && let Some((body, content_type)) = super::super::demo::record(path)
        {
            return reply(200, body, content_type);
        }
        match self.get_json(path, query, wall) {
            Some(value) => json_reply(&value),
            None => {
                self.missed(path);
                text_reply(404, &self.unavailable(path))
            }
        }
    }

    /// Why a route is not answered here, in words a panel can show as is.
    pub(super) fn unavailable(&self, path: &str) -> String {
        if let Some(reason) = live_only(path) {
            return reason.to_owned();
        }
        if STATION_SETTINGS.contains(&path) {
            return if self.session.is_demo() {
                "Demo mode has no station settings; connect to a Ground Station to see them.".into()
            } else {
                "This replay does not include the station's settings; download a new replay bundle to include them.".into()
            };
        }
        "Not available offline: this route needs a Ground Station.".into()
    }

    pub(super) fn missed(&self, path: &str) {
        let first = self.misses.borrow_mut().insert(path.to_owned());
        #[cfg(target_arch = "wasm32")]
        if first && let Some(window) = web_sys::window() {
            let key = wasm_bindgen::JsValue::from_str("__gs26LocalMisses");
            let list = js_sys::Reflect::get(&window, &key)
                .ok()
                .and_then(|v| wasm_bindgen::JsCast::dyn_into::<js_sys::Array>(v).ok())
                .unwrap_or_else(|| {
                    let list = js_sys::Array::new();
                    let _ = js_sys::Reflect::set(&window, &key, &list);
                    list
                });
            list.push(&path.into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = first;
    }

    /// Paths of the GET requests answered "Not available offline" so far.
    #[cfg(test)]
    pub(crate) fn misses(&self) -> Vec<String> {
        self.misses.borrow().iter().cloned().collect()
    }

    /// A command sent on the live socket: answered with a notification.
    pub(crate) fn command(&self, wire: &str) {
        let cmd = serde_json::from_str::<Value>(wire)
            .ok()
            .and_then(|v| v["cmd"].as_str().map(str::to_owned))
            .unwrap_or_else(|| "command".into());
        self.acknowledge(&cmd);
    }

    pub(super) fn acknowledge(&self, cmd: &str) {
        let id = self.next_notification.get();
        self.next_notification.set(id + 1);
        let frame = json!({"ty": "Notification", "data": {
            "id": 9_000_000 + id, "timestamp_ms": super::super::super::current_wallclock_ms(), "message": self.refusal(cmd),
            "persistent": false, "action_label": null, "action_cmd": null
        }});
        self.outbox.borrow_mut().push_back(frame.to_string());
    }

    /// The frames a station would have pushed since the last call, in order.
    pub(crate) fn frames(&self, wall: i64) -> Vec<String> {
        let clock = self.clock.get();
        let to = self.position(wall);
        let from = self.pushed_to.get();
        let mut frames = Vec::new();
        if to > from {
            let mut rows = Vec::new();
            self.rows_between(from, to, |pos, s| rows.push(self.row_json(&clock, pos, s)));
            for chunk in rows.chunks(2_000) {
                frames.push(json!({"ty": "TelemetryBatch", "data": chunk}).to_string());
            }
            self.alerts_between(from, to, |pos, a| {
                let ty = if a.warning { "Warning" } else { "Error" };
                frames.push(json!({"ty": ty, "data": {"timestamp_ms": clock.wall_of(pos), "message": a.message}}).to_string());
            });
            self.pushed_to.set(to);
        }
        let state = self.session.state_at(self.wrap(to));
        if *self.last_state.borrow() != state {
            let (flight_state, mission, phase) = self.state_frames(wall);
            frames.push(json!({"ty": "FlightState", "data": flight_state}).to_string());
            frames.push(json!({"ty": "MissionPhase", "data": mission}).to_string());
            self.last_phase.set(Some(phase));
            *self.last_state.borrow_mut() = state;
        }
        let launch_clock = self.launch_clock(wall);
        if self.sent_clock.borrow().as_ref() != Some(&launch_clock) {
            frames.push(json!({"ty": "LaunchClock", "data": launch_clock}).to_string());
            *self.sent_clock.borrow_mut() = Some(launch_clock);
        }
        let maxima = self.maxima_at(to);
        if self.sent_maxima.borrow().as_ref() != Some(&maxima) {
            frames.push(json!({"ty": "FlightMaxima", "data": maxima}).to_string());
            *self.sent_maxima.borrow_mut() = Some(maxima);
        }
        if wall.saturating_sub(self.last_status_wall.get()) >= 1_000 {
            self.last_status_wall.set(wall);
            frames.push(json!({"ty": "NetworkTime", "data": {"timestamp_ms": wall}}).to_string());
            frames.push(json!({"ty": "BoardStatus", "data": self.board_json(wall)}).to_string());
            frames.push(
                json!({"ty": "NetworkTopology", "data": self.topology_json(wall)}).to_string(),
            );
        }
        frames.extend(self.outbox.borrow_mut().drain(..));
        frames
    }
}
