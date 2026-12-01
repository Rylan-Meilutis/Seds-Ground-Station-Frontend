//! The production reseed (seed_from_db + telemetry_reseed_continuity) over a
//! real loopback HTTP station, with the reseed owner rotated mid clock read
//! exactly as in the iPhone log ("Original reseed owner retired during clock
//! read"): the WebSocket drops while /api/system/time is in flight.
use super::*;

const ROWS: usize = 120;

struct HistoryStation {
    base: String,
    clock_reads: Arc<AtomicU64>,
    recent_reads: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for HistoryStation {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.thread.take().unwrap().join().unwrap();
    }
}

fn history_rows(now_ms: i64) -> serde_json::Value {
    serde_json::Value::Array(
        (0..ROWS)
            .map(|i| {
                let ts = now_ms - ((ROWS - i) as i64) * 1_000;
                serde_json::json!({"timestamp_ms": ts, "received_timestamp_ms": ts,
                    "data_type": "KG1000", "sender_id": "DAQ", "values": [i as f32]})
            })
            .collect(),
    )
}

/// Serves /api/system/time and /api/recent; everything else 404. The first
/// clock read rotates the owner (a WebSocket disconnect) before answering.
fn history_station(rows: serde_json::Value) -> HistoryStation {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let clock_reads = Arc::new(AtomicU64::new(0));
    let recent_reads = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let (clock, recent, end) = (clock_reads.clone(), recent_reads.clone(), stop.clone());
    let thread = std::thread::spawn(move || {
        while !end.load(Ordering::Acquire) {
            let (mut stream, _) = match listener.accept() {
                Ok(accepted) => accepted,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                }
                Err(e) => panic!("{e}"),
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_millis(500)))
                .unwrap();
            let mut bytes = Vec::new();
            let mut buffer = [0; 2048];
            while let Ok(n) = stream.read(&mut buffer) {
                if n == 0 {
                    break;
                }
                bytes.extend_from_slice(&buffer[..n]);
                if bytes.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let request = String::from_utf8_lossy(&bytes).to_string();
            let (status, body) = if request.starts_with("GET /api/system/time ") {
                if clock.fetch_add(1, Ordering::AcqRel) == 0 {
                    // The rotation: the live socket drops (and is replaced)
                    // while the reseed's clock read is in flight.
                    let mut metrics = FRONTEND_NETWORK_METRICS_STATE.lock().unwrap();
                    metrics.ws_disconnects_total += 1;
                }
                (
                    200,
                    serde_json::json!({"utc_ms": current_wallclock_ms()}).to_string(),
                )
            } else if request.starts_with("GET /api/recent?") {
                recent.fetch_add(1, Ordering::AcqRel);
                (200, rows.to_string())
            } else {
                (404, "{}".to_string())
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    HistoryStation {
        base,
        clock_reads,
        recent_reads,
        stop,
        thread: Some(thread),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn owner_rotated_during_the_clock_read_still_seeds_the_complete_history() {
    if !child(
        "reseed_rotation::owner_rotated_during_the_clock_read_still_seeds_the_complete_history",
    ) {
        return;
    }
    let rows = history_rows(current_wallclock_ms());
    let station = history_station(rows);
    let dom = dom(&station.base);
    let mut future = dom.in_scope(ScopeId::ROOT, || {
        let alive = dashboard_alive();
        let seed_alive = alive.clone();
        let warnings = Signal::new(Vec::<AlertMsg>::new());
        let errors = Signal::new(Vec::<AlertMsg>::new());
        let notifications = Signal::new(Vec::<PersistentNotification>::new());
        let history = Signal::new(Vec::<PersistentNotification>::new());
        let messages = Signal::new(Vec::<PersistentNotification>::new());
        let dismissed = Signal::new(Vec::<DismissedNotification>::new());
        let unread = Signal::new(Vec::<u64>::new());
        let policy = Signal::new(ActionPolicyMsg::default_locked());
        let recording = Signal::new(RecordingStatusMsg::idle());
        let fill = Signal::new(None);
        let network_time = Signal::new(None);
        let launch_clock = Signal::new(None);
        let topology = Signal::new(NetworkTopologyMsg::default());
        let boards = Signal::new(Vec::<BoardStatusEntry>::new());
        let gps = Signal::new(None);
        let gps_alt = Signal::new(None);
        let user = Signal::new(None);
        let user_alt = Signal::new(None);
        let ack_w = Signal::new(0);
        let ack_e = Signal::new(0);
        Box::pin(run_seed_epoch(
            1,
            move || {
                let (mut a, mut b, mut c, mut d, mut e) =
                    (warnings, errors, notifications, history, messages);
                let (mut f, mut g, mut h, mut i, mut j) =
                    (dismissed, unread, policy, recording, fill);
                let (mut k, mut l, mut m, mut n, mut o) =
                    (network_time, launch_clock, topology, boards, gps);
                let (mut p, mut q, mut r, mut s, mut t) = (gps_alt, user, user_alt, ack_w, ack_e);
                let alive = seed_alive.clone();
                async move {
                    seed_from_db(
                        &mut a, &mut b, &mut c, &mut d, &mut e, &mut f, &mut g, &mut h, &mut i,
                        &mut j, &mut k, &mut l, &mut m, &mut n, &mut o, &mut p, &mut q, &mut r,
                        &mut s, &mut t, alive,
                    )
                    .await
                }
            },
            || 1,
            move || alive.load(Ordering::Relaxed),
            |delay| tokio::time::sleep(Duration::from_millis(delay)),
            || 0.5,
        ))
    });
    // Rows already on screen (restored offline cache): the case the old code
    // reported as success ("keeping existing history") and never retried.
    dom.in_scope(ScopeId::ROOT, || {
        let ts = current_wallclock_ms() - 500_000;
        let row: TelemetryRow = serde_json::from_value(serde_json::json!({"timestamp_ms": ts,
            "received_timestamp_ms": ts, "data_type": "KG1000", "sender_id": "DAQ", "values": [999.0]}))
        .unwrap();
        UI_TELEMETRY_STORE
            .lock()
            .unwrap()
            .replace_from_reseed(&[row]);
    });
    let outcome = tokio::time::timeout(Duration::from_secs(30), in_dom(&dom, future.as_mut()))
        .await
        .expect("reseed finishes");
    assert_eq!(outcome, EpochOutcome::Completed);
    assert!(
        station.clock_reads.load(Ordering::Acquire) >= 2,
        "the superseded reseed was re-run with the new owner"
    );
    assert_eq!(
        station.recent_reads.load(Ordering::Acquire),
        1,
        "the retired owner never fetched or applied history"
    );
    dom.in_scope(ScopeId::ROOT, || {
        let store = UI_TELEMETRY_STORE.lock().unwrap();
        let mut values: Vec<f32> = store
            .rows
            .values()
            .filter_map(|row| row.values.first().copied().flatten())
            .collect();
        values.sort_by(f32::total_cmp);
        let expected: Vec<f32> = (0..ROWS).map(|i| i as f32).collect();
        assert_eq!(
            values, expected,
            "every history row is on screen, nothing stale"
        );
    });
}
