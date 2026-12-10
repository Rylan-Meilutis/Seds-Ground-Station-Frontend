//! Loopback servers, DOM harnesses and frame helpers for these tests.
use super::*;

pub(in crate::telemetry_dashboard) struct Server {
    pub base: String,
    pub(super) body: Arc<Mutex<serde_json::Value>>,
    pub(in crate::telemetry_dashboard) status: Arc<std::sync::atomic::AtomicU16>,
    pub(super) stop: Arc<AtomicBool>,
    pub(super) thread: Option<std::thread::JoinHandle<()>>,
}

impl Server {
    pub(in crate::telemetry_dashboard) fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let body = Arc::new(Mutex::new(
            serde_json::to_value(station_mode_contract::tests::example_snapshot()).unwrap(),
        ));
        let status = Arc::new(std::sync::atomic::AtomicU16::new(200));
        let response_status = status.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let (reply, end) = (body.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !end.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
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
                            assert!(bytes.len() < 65536);
                        }
                        let request = String::from_utf8(bytes).unwrap();
                        assert!(request.starts_with("GET /api/station-modes HTTP/1.1\r\n"));
                        assert!(
                            request
                                .to_ascii_lowercase()
                                .contains("authorization: bearer incoming-token")
                        );
                        let body = serde_json::to_vec(&*reply.lock().unwrap()).unwrap();
                        write!(stream, "HTTP/1.1 {} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", response_status.load(Ordering::Acquire), body.len()).unwrap();
                        stream.write_all(&body).unwrap();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2))
                    }
                    Err(e) => panic!("{e}"),
                }
            }
        });
        Self {
            base,
            body,
            status,
            stop,
            thread: Some(thread),
        }
    }
    pub(in crate::telemetry_dashboard) fn set(&self, snapshot: &station_mode_contract::Snapshot) {
        self.status.store(200, Ordering::Release);
        *self.body.lock().unwrap() = serde_json::to_value(snapshot).unwrap();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.thread.take().unwrap().join().unwrap();
    }
}

pub(in crate::telemetry_dashboard) fn dom(base: &str) -> VirtualDom {
    dom_with(|| rsx! { div {} }, base)
}

pub(super) fn dom_with(root: fn() -> Element, base: &str) -> VirtualDom {
    crate::auth::hold_station_identity_for_test();
    let mut dom = VirtualDom::new(root);
    dom.rebuild_in_place();
    dom.in_scope(ScopeId::ROOT, || {
        *BASE_URL.write() = base.into();
        *WS_EPOCH.write() = 7;
        *DASHBOARD_LIFE.write() = DashboardLife::new_alive();
        *FRONTEND_NETWORK_METRICS_STATE.lock().unwrap() = FrontendNetworkMetrics {
            ws_connected: true,
            ..Default::default()
        };
        auth::set_current_session(auth::StoredAuthSession {
            token: "incoming-token".into(),
            remember_me: false,
            session: auth::SessionStatus {
                authenticated: true,
                permissions: auth::Permissions {
                    view_data: true,
                    send_commands: true,
                    ..Default::default()
                },
                ..Default::default()
            },
        });
    });
    dom
}

pub(in crate::telemetry_dashboard) async fn in_dom<F: Future + ?Sized>(
    dom: &VirtualDom,
    mut future: Pin<&mut F>,
) -> F::Output {
    std::future::poll_fn(|cx| dom.in_scope(ScopeId::ROOT, || future.as_mut().poll(cx))).await
}

pub(in crate::telemetry_dashboard) async fn mode_get_completion(
    dom: &VirtualDom,
) -> Result<serde_json::Value, String> {
    let (owner, ticket, origin, started) = dom.in_scope(ScopeId::ROOT, || {
        let owner = station_mode_observer::owner(Arc::new(AtomicBool::new(true))).unwrap();
        let origin = UrlConfig::base_http();
        let ticket = station_policy_context::observation_ticket(&origin).unwrap();
        (owner, ticket, origin, monotonic_now_ms())
    });
    let mut request = dom.in_scope(ScopeId::ROOT, || {
        Box::pin(station_mode_transport::capabilities(Ok(owner.clone())))
    });
    let raw = in_dom(dom, request.as_mut()).await;
    let result = raw.clone();
    assert!(dom.in_scope(ScopeId::ROOT, || {
        station_mode_observer::admit_owned_response(&origin, owner, &ticket, started, raw)
    }));
    result
}

pub(in crate::telemetry_dashboard) async fn mode_get(dom: &VirtualDom) {
    let raw = mode_get_completion(dom)
        .await
        .expect("actual owned loopback ModeGET success");
    dom.in_scope(ScopeId::ROOT, || {
        let context = station_policy_context::ingress_context();
        assert_eq!(
            context
                .applied
                .as_ref()
                .map(station_policy_context::AppliedStamp::epoch),
            raw["policy_epoch"].as_str(),
            "actual transport/admission must establish the requested original applied proof"
        );
    });
}

/// Fresh modeled producer event through the ACTUAL metadata parser/reducer.
/// This is a test transport adapter, not a policy/owner setter. The caller owns
/// the original producer epoch and creates fresh data; never copy old readiness
/// across a mode readback and relabel it with the new epoch.
pub(in crate::telemetry_dashboard) fn receive_action_policy(
    dom: &VirtualDom,
    epoch: Option<&str>,
    data: serde_json::Value,
) {
    let mut frame = serde_json::json!({"ty":"ActionPolicy","data":data});
    if let Some(epoch) = epoch {
        frame["epoch_scope"] = "mode".into();
        frame["policy_epoch"] = epoch.into();
    }
    dom.in_scope(ScopeId::ROOT, || {
        handle_ws_message(
            &frame.to_string(),
            0,
            Signal::new(Vec::<AlertMsg>::new()),
            Signal::new(Vec::<AlertMsg>::new()),
            Signal::new(0),
            Signal::new(0),
            Signal::new(false),
            Signal::new(Vec::<PersistentNotification>::new()),
            Signal::new(Vec::<PersistentNotification>::new()),
            Signal::new(Vec::<PersistentNotification>::new()),
            Signal::new(Vec::<DismissedNotification>::new()),
            Signal::new(Vec::<u64>::new()),
            ACTION_POLICY_SIGNAL.signal(),
            Signal::new(RecordingStatusMsg::idle()),
            Signal::new(None),
            Signal::new(None),
            Signal::new(None),
            Signal::new(NetworkTopologyMsg::default()),
            Signal::new(0),
            Signal::new(0),
            Signal::new("Unknown".into()),
            Signal::new(Vec::<BoardStatusEntry>::new()),
            Signal::new(None),
            Signal::new(None),
            Signal::new(None),
            Signal::new(None),
        )
    });
}

pub(super) fn telemetry(epoch: &str, value: f32) -> String {
    serde_json::json!({"ty":"Telemetry", "epoch_scope":"mode", "policy_epoch":epoch,
        "data":{"timestamp_ms":current_wallclock_ms(), "received_timestamp_ms":current_wallclock_ms(),
        "source_timestamp_ms":null,"data_type":"KG1000","sender_id":"DAQ","values":[value]}}).to_string()
}

#[derive(Clone, Default)]
pub(super) struct Gate {
    pub(super) entered: Arc<AtomicBool>,
    pub(super) released: Arc<(Mutex<bool>, std::sync::Condvar)>,
}

impl Gate {
    pub(super) fn hold(&self) {
        self.entered.store(true, Ordering::Release);
        let (lock, ready) = &*self.released;
        let mut released = lock.lock().unwrap();
        while !*released {
            released = ready.wait(released).unwrap();
        }
    }
    pub(super) fn release(&self) {
        let (lock, ready) = &*self.released;
        *lock.lock().unwrap() = true;
        ready.notify_all();
    }
}

#[derive(Clone, Copy)]
pub(super) enum Headers {
    Correct,
    Missing,
    Wrong,
    Duplicate,
}

pub(super) struct LiveState {
    pub(super) mode: station_mode_contract::Snapshot,
    pub(super) value: String,
    pub(super) status: u16,
    pub(super) headers: Headers,
    pub(super) gate: Option<Gate>,
    pub(super) live_requests: Vec<String>,
    pub(super) gse_requests: Vec<std::time::Instant>,
    pub(super) held_gates: Vec<Gate>,
}

pub(super) struct LiveServer {
    pub(super) base: String,
    pub(super) state: Arc<Mutex<LiveState>>,
    pub(super) stop: Arc<AtomicBool>,
    pub(super) thread: Option<std::thread::JoinHandle<()>>,
}

impl LiveServer {
    pub(super) fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(LiveState {
            mode: station_mode_contract::tests::example_snapshot(),
            value: "Idle".into(),
            status: 200,
            headers: Headers::Correct,
            gate: None,
            live_requests: Vec::new(),
            gse_requests: Vec::new(),
            held_gates: Vec::new(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (config, end) = (state.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            let mut workers = Vec::new();
            while !end.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let config = config.clone();
                        workers.push(std::thread::spawn(move || {
                            stream.set_nonblocking(false).unwrap();
                            stream.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
                            let mut bytes = Vec::new(); let mut buffer = [0;2048];
                            while let Ok(n) = stream.read(&mut buffer) {
                                if n == 0 { break; } bytes.extend_from_slice(&buffer[..n]);
                                if bytes.windows(4).any(|w|w==b"\r\n\r\n") { break; }
                                assert!(bytes.len()<65536);
                            }
                            let request=String::from_utf8(bytes).unwrap();
                            let (status,body,headers,gate) = {
                                let mut state=config.lock().unwrap();
                                if request.starts_with("GET /api/station-modes ") {
                                    (200,serde_json::to_vec(&state.mode).unwrap(),String::new(),None)
                                } else {
                                    let gse = request.starts_with("GET /api/gse/status ");
                                    assert!(gse || request.starts_with("GET /flightstate "));
                                    let epoch=request.lines().find_map(|line|line.split_once(':')
                                        .filter(|(name,_)|name.eq_ignore_ascii_case("x-station-policy-epoch"))
                                        .map(|(_,value)|value.trim().to_owned())).expect("original request epoch header");
                                    if gse { state.gse_requests.push(std::time::Instant::now()); }
                                    else { state.live_requests.push(request); }
                                    // Capture status, body AND original producer echo BEFORE hold.
                                    let headers=match state.headers {
                                        Headers::Correct=>format!("X-Station-Epoch-Scope: mode\r\nX-Station-Policy-Epoch: {epoch}\r\n"),
                                        Headers::Missing=>String::new(),
                                        Headers::Wrong=>"X-Station-Epoch-Scope: mode\r\nX-Station-Policy-Epoch: unrelated-original-epoch\r\n".into(),
                                        Headers::Duplicate=>format!("X-Station-Epoch-Scope: mode\r\nX-Station-Policy-Epoch: {epoch}\r\nX-Station-Policy-Epoch: {epoch}\r\n"),
                                    };
                                    let gate = state.gate.take();
                                    if let Some(gate) = &gate { state.held_gates.push(gate.clone()); }
                                    let body = if gse {
                                        serde_json::to_vec(&serde_json::json!({"sequence_progress":{"version":1,
                                            "backend_instance":"11111111111111111111111111111111","reset_epoch":"2222222222222222",
                                            "cancel_api_version":1,"active":[],"terminal":[],"reporting_error":null,"board_display":{}}})).unwrap()
                                    } else { serde_json::to_vec(&state.value).unwrap() };
                                    let status=if state.mode.policy_epoch.as_deref()!=Some(epoch.as_str()) || state.mode.current.is_none() {409}else{state.status};
                                    (status,body,headers,gate)
                                }
                            };
                            if let Some(gate)=gate { gate.hold(); }
                            let head=format!("HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",body.len());
                            // A retired client may abort its exact socket. That is a
                            // legitimate cancellation; the test still requires no data apply.
                            let _=stream.write_all(head.as_bytes()).and_then(|_|stream.write_all(&body));
                        }));
                        assert!(workers.len() <= 32, "bounded synthetic HTTP workers");
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2))
                    }
                    Err(e) => panic!("{e}"),
                }
            }
            for worker in workers {
                worker.join().unwrap();
            }
        });
        Self {
            base,
            state,
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for LiveServer {
    fn drop(&mut self) {
        {
            let mut state = self.state.lock().unwrap();
            if let Some(gate) = state.gate.take() {
                gate.release();
            }
            for gate in state.held_gates.drain(..) {
                gate.release();
            }
        }
        self.stop.store(true, Ordering::Release);
        self.thread.take().unwrap().join().unwrap();
    }
}

pub(super) async fn wait_held<F: Future + ?Sized>(
    dom: &VirtualDom,
    mut request: Pin<&mut F>,
    gate: &Gate,
) {
    let started = std::time::Instant::now();
    while !gate.entered.load(Ordering::Acquire) {
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "actual original request must reach held server"
        );
        std::future::poll_fn(|cx| {
            assert!(
                dom.in_scope(ScopeId::ROOT, || request.as_mut().poll(cx))
                    .is_pending()
            );
            std::task::Poll::Ready(())
        })
        .await;
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

pub(super) fn progress_poll_component() -> Element {
    let state = use_signal(sequence_progress_model::Model::default);
    let status = use_signal(sequence_progress_host::StatusObservation::default);
    let open_result = use_signal(|| None::<sequence_progress_model::RunKey>);
    use_context_provider(|| status);
    rsx! {sequence_progress_host::SequenceProgressHost{state,status,open_result,on_actions:true}}
}

pub(super) async fn drive_poll_window(dom: &mut VirtualDom, server: &LiveServer) {
    let start = std::time::Instant::now();
    let before = server.state.lock().unwrap().gse_requests.len();
    while start.elapsed() < Duration::from_millis(2200) {
        tokio::select! {
            _=dom.wait_for_work()=>{let _=dom.render_immediate_to_vec();},
            _=tokio::time::sleep(Duration::from_millis(20))=>{},
        }
        assert!(
            server.state.lock().unwrap().gse_requests.len() <= before + 4,
            "actual immediate-response poll loop must not spin"
        );
    }
    let state = server.state.lock().unwrap();
    for pair in state.gse_requests.windows(2) {
        assert!(
            pair[1].duration_since(pair[0]) >= Duration::from_millis(900),
            "actual status GET cadence stays at one second, not a busy retry"
        );
    }
}

pub(super) fn receive_reset_test_frame(
    dom: &VirtualDom,
    frame: serde_json::Value,
    archive: Signal<Vec<PersistentNotification>>,
) {
    dom.in_scope(ScopeId::ROOT, || {
        handle_ws_message(
            &frame.to_string(),
            0,
            Signal::new(Vec::<AlertMsg>::new()),
            Signal::new(Vec::<AlertMsg>::new()),
            Signal::new(0),
            Signal::new(0),
            Signal::new(false),
            Signal::new(Vec::<PersistentNotification>::new()),
            archive,
            Signal::new(Vec::<PersistentNotification>::new()),
            Signal::new(Vec::<DismissedNotification>::new()),
            Signal::new(Vec::<u64>::new()),
            ACTION_POLICY_SIGNAL.signal(),
            Signal::new(RecordingStatusMsg::idle()),
            Signal::new(None),
            Signal::new(None),
            Signal::new(None),
            Signal::new(NetworkTopologyMsg::default()),
            Signal::new(0),
            Signal::new(0),
            Signal::new("Unknown".into()),
            Signal::new(Vec::<BoardStatusEntry>::new()),
            Signal::new(None),
            Signal::new(None),
            Signal::new(None),
            Signal::new(None),
        )
    });
}

pub(super) fn receive_alert_ack(
    dom: &VirtualDom,
    epoch: &str,
    connection: u64,
    acks: (Signal<i64>, Signal<i64>),
    warning: i64,
    error: i64,
) {
    let frame = serde_json::json!({"ty":"AlertAckState","epoch_scope":"mode","policy_epoch":epoch,
        "data":{"warning_ack_timestamp_ms":warning,"error_ack_timestamp_ms":error,"history_cleared_through_ms":0}});
    dom.in_scope(ScopeId::ROOT, || {
        handle_ws_message(
            &frame.to_string(),
            connection,
            Signal::new(Vec::<AlertMsg>::new()),
            Signal::new(Vec::<AlertMsg>::new()),
            acks.0,
            acks.1,
            Signal::new(true),
            Signal::new(Vec::<PersistentNotification>::new()),
            Signal::new(Vec::<PersistentNotification>::new()),
            Signal::new(Vec::<PersistentNotification>::new()),
            Signal::new(Vec::<DismissedNotification>::new()),
            Signal::new(Vec::<u64>::new()),
            Signal::new(ActionPolicyMsg::default_locked()),
            Signal::new(RecordingStatusMsg::idle()),
            Signal::new(None),
            Signal::new(None),
            Signal::new(None),
            Signal::new(NetworkTopologyMsg::default()),
            Signal::new(0),
            Signal::new(0),
            Signal::new("Unknown".into()),
            Signal::new(Vec::<BoardStatusEntry>::new()),
            Signal::new(None),
            Signal::new(None),
            Signal::new(None),
            Signal::new(None),
        )
    });
}
