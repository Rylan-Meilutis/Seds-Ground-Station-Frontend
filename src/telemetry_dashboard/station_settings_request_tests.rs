#![cfg(not(target_arch = "wasm32"))]
use super::*;
use crate::{auth, telemetry_dashboard as dashboard};
use std::{
    future::Future,
    io::{Read, Write},
    net::TcpListener,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU16, Ordering},
    },
    time::Duration,
};
fn session(token: &str) {
    crate::auth::hold_station_identity_for_test();
    auth::set_current_session(auth::StoredAuthSession {
        token: token.into(),
        remember_me: false,
        session: auth::SessionStatus {
            authenticated: true,
            username: Some("settings-operator".into()),
            permissions: auth::Permissions {
                view_data: true,
                send_commands: true,
                ..Default::default()
            },
            ..Default::default()
        },
    });
}
fn dom(base: &str) -> VirtualDom {
    crate::auth::hold_station_identity_for_test();
    let mut dom = VirtualDom::new(|| rsx! {div{}});
    dom.rebuild_in_place();
    dom.in_scope(ScopeId::ROOT, || {
        dashboard::UrlConfig::set_base_url_and_persist(base.into());
        *dashboard::WS_EPOCH.write() = 7;
        *dashboard::DASHBOARD_LIFE.write() = dashboard::DashboardLife::new_alive();
        *dashboard::FRONTEND_NETWORK_METRICS_STATE.lock().unwrap() = Default::default();
        session("settings-original");
    });
    dom
}
async fn in_dom<F: Future + ?Sized>(dom: &VirtualDom, mut future: Pin<&mut F>) -> F::Output {
    std::future::poll_fn(|cx| dom.in_scope(ScopeId::ROOT, || future.as_mut().poll(cx))).await
}
struct Server {
    base: String,
    seen: Arc<AtomicBool>,
    status_code: Arc<AtomicU16>,
    release: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<(String, String)>>>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Server {
    fn new(status: u16, held: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(AtomicBool::new(false));
        let status_code = Arc::new(AtomicU16::new(status));
        let reply_status = status_code.clone();
        let release = Arc::new(AtomicBool::new(!held));
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (s, r, end, rows) = (
            seen.clone(),
            release.clone(),
            stop.clone(),
            requests.clone(),
        );
        let worker = std::thread::spawn(move || {
            while !end.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut socket, _)) => {
                        socket
                            .set_read_timeout(Some(Duration::from_secs(3)))
                            .unwrap();
                        let mut bytes = Vec::new();
                        let mut buffer = [0_u8; 2048];
                        let header_end = loop {
                            let n = socket.read(&mut buffer).unwrap();
                            assert!(n > 0);
                            bytes.extend_from_slice(&buffer[..n]);
                            if let Some(at) = bytes.windows(4).position(|s| s == b"\r\n\r\n") {
                                break at + 4;
                            }
                        };
                        let headers = String::from_utf8_lossy(&bytes[..header_end]).to_string();
                        let length = headers
                            .lines()
                            .find_map(|s| {
                                s.split_once(':')
                                    .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                                    .map(|(_, v)| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        while bytes.len() < header_end + length {
                            let n = socket.read(&mut buffer).unwrap();
                            assert!(n > 0);
                            bytes.extend_from_slice(&buffer[..n]);
                        }
                        let clear_abort = headers.starts_with("POST /api/gse/abort/clear ");
                        rows.lock().unwrap().push((
                            headers,
                            String::from_utf8(bytes[header_end..header_end + length].to_vec())
                                .unwrap(),
                        ));
                        let status = reply_status.load(Ordering::Acquire);
                        s.store(true, Ordering::Release);
                        while !r.load(Ordering::Acquire) && !end.load(Ordering::Acquire) {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        // The primary's actual clear-abort reply; other routes accept generically.
                        let body = if clear_abort {
                            r#"{"cleared":true}"#
                        } else {
                            r#"{"saved":true}"#
                        };
                        let text = format!(
                            "HTTP/1.1 {status} Result\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = socket.write_all(text.as_bytes());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2))
                    }
                    Err(e) => panic!("fixture accept:{e}"),
                }
            }
        });
        Self {
            base,
            seen,
            status_code,
            release,
            stop,
            requests,
            worker: Some(worker),
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.release.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}
#[tokio::test(flavor = "current_thread")]
async fn actual_settings_post_retains_original_body_and_authorization() {
    let server = Server::new(200, false);
    let dom = dom(&server.base);
    let owner = dom
        .in_scope(ScopeId::ROOT, || {
            ExportOwner::capture_ordinary_selected(|| true)
        })
        .unwrap();
    let body = r#"{"target_pressure_psi":123.5,"utc_ms":1793744000123}"#.to_string();
    let mut request = Box::pin(post_owned::<serde_json::Value>(
        "/api/fill_targets",
        body.clone(),
        owner,
    ));
    let result = in_dom(&dom, request.as_mut()).await.unwrap();
    assert_eq!(result["saved"], true);
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].0.starts_with("POST /api/fill_targets "));
    assert!(
        requests[0]
            .0
            .to_ascii_lowercase()
            .contains("authorization: bearer settings-original")
    );
    assert_eq!(requests[0].1, body);
}
#[tokio::test(flavor = "current_thread")]
async fn ground_test_settings_and_launch_site_are_put_with_the_contract_bodies() {
    let server = Server::new(200, false);
    let dom = dom(&server.base);
    let owner = dom.in_scope(ScopeId::ROOT, || {
        ExportOwner::capture_ordinary_selected(|| true)
    });
    let update = dashboard::igt::Toggle::HitlReplay.update(true);
    let mut request = Box::pin(put_captured::<_, serde_json::Value>(
        dashboard::igt::SETTINGS_PATH,
        &update,
        owner,
    ));
    in_dom(&dom, request.as_mut()).await.unwrap();
    let owner = dom.in_scope(ScopeId::ROOT, || {
        ExportOwner::capture_ordinary_selected(|| true)
    });
    let reset = super::super::launch_site::reset_request();
    let mut request = Box::pin(put_captured::<_, serde_json::Value>(
        super::super::launch_site::PATH,
        &reset,
        owner,
    ));
    in_dom(&dom, request.as_mut()).await.unwrap();
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(
        requests[0].0.starts_with("PUT /api/igt/settings "),
        "{}",
        requests[0].0
    );
    assert!(
        requests[0]
            .0
            .to_ascii_lowercase()
            .contains("authorization: bearer settings-original")
    );
    assert_eq!(requests[0].1, r#"{"hitl_replay":true}"#);
    assert!(
        requests[1].0.starts_with("PUT /api/fc/launch-site "),
        "{}",
        requests[1].0
    );
    assert_eq!(requests[1].1, r#"{"reset":true}"#);
}
#[tokio::test(flavor = "current_thread")]
async fn apogee_planner_and_fire_archive_requests_use_their_contract_verbs() {
    let server = Server::new(200, false);
    let dom = dom(&server.base);
    let owner = || {
        dom.in_scope(ScopeId::ROOT, || {
            ExportOwner::capture_ordinary_selected(|| true)
        })
    };
    let apply = super::super::apogee_planner::ApplyRequest {
        plan_id: "plan-7".into(),
    };
    let mut request = Box::pin(post_captured_no_redirect::<_, serde_json::Value>(
        super::super::apogee_planner::APPLY_PATH,
        &apply,
        owner(),
    ));
    in_dom(&dom, request.as_mut()).await.unwrap();
    let patch = super::super::fire_archive_view::Patch {
        status: Some("accepted".into()),
        ..Default::default()
    };
    let mut request = Box::pin(patch_captured::<_, serde_json::Value>(
        &super::super::fire_archive_view::record_path("2026-11-16_static"),
        &patch,
        owner(),
    ));
    in_dom(&dom, request.as_mut()).await.unwrap();
    let mut request = Box::pin(delete_captured::<serde_json::Value>(
        super::super::apogee_planner::ORK_PATH,
        owner(),
    ));
    in_dom(&dom, request.as_mut()).await.unwrap();
    let mut request = Box::pin(post_bytes_captured::<serde_json::Value>(
        super::super::apogee_planner::ORK_PATH,
        b"PK\x03\x04rocket".to_vec(),
        owner(),
    ));
    in_dom(&dom, request.as_mut()).await.unwrap();
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(
        requests[0].0.starts_with("POST /api/apogee_planner/apply "),
        "{}",
        requests[0].0
    );
    assert_eq!(requests[0].1, r#"{"plan_id":"plan-7"}"#);
    assert!(
        requests[1]
            .0
            .starts_with("PATCH /api/fire_archive/2026-11-16_static "),
        "{}",
        requests[1].0
    );
    assert_eq!(requests[1].1, r#"{"status":"accepted"}"#);
    assert!(
        requests[2].0.starts_with("DELETE /api/apogee_planner/ork "),
        "{}",
        requests[2].0
    );
    assert!(
        requests[3].0.starts_with("POST /api/apogee_planner/ork "),
        "{}",
        requests[3].0
    );
    assert!(
        requests[3]
            .0
            .to_ascii_lowercase()
            .contains("content-type: application/octet-stream")
    );
    assert_eq!(requests[3].1.as_bytes(), b"PK\x03\x04rocket");
    for (head, _) in requests.iter() {
        assert!(
            head.to_ascii_lowercase()
                .contains("authorization: bearer settings-original"),
            "{head}"
        );
    }
}
#[tokio::test(flavor = "current_thread")]
async fn queued_settings_post_never_rebinds_after_station_or_credential_aba() {
    for change in ["station", "auth"] {
        let original = Server::new(200, false);
        let other = Server::new(200, false);
        let dom = dom(&original.base);
        let owner = dom
            .in_scope(ScopeId::ROOT, || {
                ExportOwner::capture_ordinary_selected(|| true)
            })
            .unwrap();
        let mut request = Box::pin(post_owned::<serde_json::Value>(
            "/api/calibration",
            "{}".into(),
            owner,
        ));
        dom.in_scope(ScopeId::ROOT, || {
            if change == "station" {
                dashboard::UrlConfig::set_base_url_and_persist(other.base.clone());
            } else {
                session("settings-new");
                session("settings-original");
            }
        });
        assert!(in_dom(&dom, request.as_mut()).await.is_err());
        assert!(original.requests.lock().unwrap().is_empty());
        assert!(other.requests.lock().unwrap().is_empty());
    }
}
#[tokio::test(flavor = "current_thread")]
async fn late_settings_response_cannot_return_old_config_or_clear_new_account() {
    for status in [200, 401] {
        let server = Server::new(status, true);
        let dom = dom(&server.base);
        let owner = dom
            .in_scope(ScopeId::ROOT, || {
                ExportOwner::capture_ordinary_selected(|| true)
            })
            .unwrap();
        let mut request = Box::pin(post_owned::<serde_json::Value>(
            "/api/calibration",
            "{}".into(),
            owner,
        ));
        tokio::time::timeout(Duration::from_secs(4),async{while !server.seen.load(Ordering::Acquire){tokio::select!{result=in_dom(&dom,request.as_mut())=>panic!("held fixture returned:{result:?}"),_=tokio::time::sleep(Duration::from_millis(5))=>{}}}}).await.unwrap();
        dom.in_scope(ScopeId::ROOT, || session("settings-replacement"));
        server.release.store(true, Ordering::Release);
        assert!(in_dom(&dom, request.as_mut()).await.is_err());
        assert_eq!(
            auth::current_token().as_deref(),
            Some("settings-replacement")
        );
        assert_eq!(
            server.requests.lock().unwrap().len(),
            1,
            "already accepted bytes cannot be recalled"
        );
    }
}

#[tokio::test(flavor = "current_thread")]
async fn actual_input_epoch_selection_retires_queued_http_before_io() {
    let server = Server::new(200, false);
    let dom = dom(&server.base);
    let epoch = Rc::new(std::cell::Cell::new(4_u64));
    let observed = epoch.clone();
    let owner = dom
        .in_scope(ScopeId::ROOT, || {
            ExportOwner::capture_ordinary_selected(move || observed.get() == 4)
        })
        .unwrap();
    let mut request = Box::pin(post_owned::<serde_json::Value>(
        "/api/calibration",
        "{}".into(),
        owner.clone(),
    ));
    epoch.set(super::super::settings_navigation::next_input_epoch(
        epoch.get(),
    ));
    assert!(!dom.in_scope(ScopeId::ROOT, || owner.is_current()));
    assert!(in_dom(&dom, request.as_mut()).await.is_err());
    assert!(server.requests.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn captured_confirmation_retains_exact_api_body_and_original_token() {
    let server = Server::new(200, false);
    let dom = dom(&server.base);
    let owner = dom
        .in_scope(ScopeId::ROOT, || {
            ExportOwner::capture_ordinary_selected(|| true)
        })
        .unwrap();
    let mut request = Box::pin(post_captured::<_, serde_json::Value>(
        "/api/gse/self-test-confirmation",
        &serde_json::json!({"confirmed":true}),
        Ok(owner),
    ));
    in_dom(&dom, request.as_mut()).await.unwrap();
    let rows = server.requests.lock().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(
        rows[0]
            .0
            .starts_with("POST /api/gse/self-test-confirmation ")
    );
    assert!(
        rows[0]
            .0
            .to_ascii_lowercase()
            .contains("authorization: bearer settings-original")
    );
    assert_eq!(rows[0].1, r#"{"confirmed":true}"#);
}
#[tokio::test(flavor = "current_thread")]
async fn captured_confirmation_held_response_cannot_confirm_new_actor_or_clear_login() {
    for status in [200, 401] {
        let server = Server::new(status, true);
        let dom = dom(&server.base);
        let selected = Rc::new(std::cell::Cell::new(1_u64));
        let original = selected.clone();
        let owner = dom
            .in_scope(ScopeId::ROOT, || {
                ExportOwner::capture_ordinary_selected(move || original.get() == 1)
            })
            .unwrap();
        let completion_owner = owner.clone();
        let mut request = Box::pin(post_captured::<_, serde_json::Value>(
            "/api/gse/self-test-confirmation",
            &serde_json::json!({"confirmed":true}),
            Ok(owner),
        ));
        tokio::time::timeout(Duration::from_secs(4),async{while !server.seen.load(Ordering::Acquire){tokio::select!{result=in_dom(&dom,request.as_mut())=>panic!("held confirmation returned:{result:?}"),_=tokio::time::sleep(Duration::from_millis(5))=>{}}}}).await.unwrap();
        dom.in_scope(ScopeId::ROOT, || {
            selected.set(2);
            session("confirmation-replacement");
        });
        server.release.store(true, Ordering::Release);
        assert!(in_dom(&dom, request.as_mut()).await.is_err());
        dom.in_scope(ScopeId::ROOT, || {
            assert!(!completion_owner.is_current());
            assert_eq!(
                auth::current_token().as_deref(),
                Some("confirmation-replacement")
            );
        });
    }
}

// These are the actual serialized fill endpoints and the same synchronous
// constructor used by both GSE surfaces. No backend or physical outputs run.
fn fill_body(path: &str) -> serde_json::Value {
    if path == "/api/command" {
        serde_json::json!("Turbocharge")
    } else {
        serde_json::json!({})
    }
}
#[tokio::test(flavor = "current_thread")]
async fn captured_fill_gestures_preserve_exact_route_body_and_authorization() {
    for path in ["/api/command", "/api/gse/abort/clear"] {
        let server = Server::new(200, false);
        let dom = dom(&server.base);
        let owner = dom
            .in_scope(ScopeId::ROOT, || {
                ExportOwner::capture_ordinary_selected(|| true)
            })
            .unwrap();
        let body = fill_body(path);
        let mut request = Box::pin(post_captured_no_redirect::<_, serde_json::Value>(
            path,
            &body,
            Ok(owner),
        ));
        in_dom(&dom, request.as_mut()).await.unwrap();
        let rows = server.requests.lock().unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].0.starts_with(&format!("POST {path} ")));
        assert!(
            rows[0]
                .0
                .to_ascii_lowercase()
                .contains("authorization: bearer settings-original")
        );
        assert_eq!(rows[0].1, serde_json::to_string(&body).unwrap());
    }
}
#[tokio::test(flavor = "current_thread")]
async fn captured_fill_gestures_refuse_station_token_and_aba_changes_before_first_poll() {
    for path in ["/api/command", "/api/gse/abort/clear"] {
        for change in [
            "station",
            "same-user-new-token",
            "credential-aba",
            "dialog-before-confirm",
        ] {
            let original = Server::new(200, false);
            let other = Server::new(200, false);
            let dom = dom(&original.base);
            // Clear-abort captures here when opening its confirmation, NOT at
            // confirm or when the spawned future first runs.
            let owner = dom
                .in_scope(ScopeId::ROOT, || {
                    ExportOwner::capture_ordinary_selected(|| true)
                })
                .unwrap();
            let body = fill_body(path);
            let mut request = Box::pin(post_captured_no_redirect::<_, serde_json::Value>(
                path,
                &body,
                Ok(owner.clone()),
            ));
            dom.in_scope(ScopeId::ROOT, || {
                if change == "station" {
                    dashboard::UrlConfig::set_base_url_and_persist(other.base.clone());
                } else {
                    session("fill-replacement");
                    if change == "credential-aba" {
                        session("settings-original");
                    }
                }
            });
            assert!(!dom.in_scope(ScopeId::ROOT, || owner.is_current()));
            assert!(
                in_dom(&dom, request.as_mut()).await.is_err(),
                "{path} {change}"
            );
            assert!(original.requests.lock().unwrap().is_empty());
            assert!(other.requests.lock().unwrap().is_empty());
            if change != "station" && change != "credential-aba" {
                assert_eq!(auth::current_token().as_deref(), Some("fill-replacement"));
            }
        }
    }
}
#[tokio::test(flavor = "current_thread")]
async fn held_fill_commands_and_status_cannot_clear_a_replacement_session() {
    for path in ["/api/command", "/api/gse/abort/clear", "/api/gse/status"] {
        for change_station in [false, true] {
            let original = Server::new(401, true);
            let other = Server::new(200, false);
            let dom = dom(&original.base);
            let owner = dom
                .in_scope(ScopeId::ROOT, || {
                    if path == "/api/gse/status" {
                        ExportOwner::capture()
                    } else {
                        ExportOwner::capture_ordinary_selected(|| true)
                    }
                })
                .unwrap();
            let body = fill_body(path);
            let mut request: Pin<Box<dyn Future<Output = Result<serde_json::Value, String>>>> = dom
                .in_scope(ScopeId::ROOT, || {
                    let request: Pin<Box<dyn Future<Output = Result<serde_json::Value, String>>>> =
                        if path == "/api/gse/status" {
                            Box::pin(dashboard::recording_download::saved_json(
                                path,
                                owner.clone(),
                            ))
                        } else {
                            Box::pin(post_captured_no_redirect(path, &body, Ok(owner.clone())))
                        };
                    request
                });
            tokio::time::timeout(Duration::from_secs(4),async {
                while !original.seen.load(Ordering::Acquire) {
                    tokio::select! {
                        result=in_dom(&dom,request.as_mut())=>panic!("held fill response returned:{result:?}"),
                        _=tokio::time::sleep(Duration::from_millis(5))=>{}
                    }
                }
            }).await.unwrap();
            dom.in_scope(ScopeId::ROOT, || {
                if change_station {
                    dashboard::UrlConfig::set_base_url_and_persist(other.base.clone());
                }
                session("fill-new-same-user-token");
            });
            original.release.store(true, Ordering::Release);
            assert!(in_dom(&dom, request.as_mut()).await.is_err());
            assert!(!dom.in_scope(ScopeId::ROOT, || owner.is_current()));
            assert_eq!(
                auth::current_token().as_deref(),
                Some("fill-new-same-user-token")
            );
            assert_eq!(original.requests.lock().unwrap().len(), 1);
            assert!(other.requests.lock().unwrap().is_empty());
        }
    }
}

fn dispatch_fill_click(dom: &VirtualDom, id: dioxus::core::ElementId) {
    dioxus::html::set_event_converter(Box::new(dioxus::html::SerializedHtmlEventConverter));
    let payload = dioxus::html::PlatformEventData::new(Box::new(
        dioxus::html::SerializedMouseData::default(),
    ));
    let event = Event::new(Rc::new(payload) as Rc<dyn std::any::Any>, true);
    dom.runtime().handle_event("click", event, id);
}
async fn pump_fill_dom(dom: &mut VirtualDom) {
    let end = std::time::Instant::now() + Duration::from_millis(350);
    while std::time::Instant::now() < end {
        let _ = tokio::time::timeout(Duration::from_millis(10), dom.wait_for_work()).await;
        dom.render_immediate_to_vec();
    }
}
#[tokio::test(flavor = "current_thread")]
async fn actual_clear_abort_component_captures_dialog_and_confirm_before_task_first_poll() {
    crate::auth::hold_station_identity_for_test();
    for change in [
        "current",
        "station-after-confirm",
        "token-after-confirm",
        "token-before-confirm",
    ] {
        let original = Server::new(200, false);
        let replacement = Server::new(200, false);
        let mut dom = VirtualDom::new(|| rsx! {dashboard::gse_panel::ClearGseAbort{}});
        dom.in_scope(ScopeId::ROOT, || {
            dashboard::UrlConfig::set_base_url_and_persist(original.base.clone());
            *dashboard::WS_EPOCH.write() = 7;
            *dashboard::DASHBOARD_LIFE.write() = dashboard::DashboardLife::new_alive();
            *dashboard::FRONTEND_NETWORK_METRICS_STATE.lock().unwrap() = Default::default();
            session("settings-original");
        });
        let initial = dom.rebuild_to_vec();
        let open = initial
            .edits
            .iter()
            .find_map(|edit| match edit {
                dioxus::core::Mutation::NewEventListener { name, id } if name == "click" => {
                    Some(*id)
                }
                _ => None,
            })
            .expect("actual clear-abort opening handler");
        dispatch_fill_click(&dom, open);
        let opened = dom.render_immediate_to_vec();
        assert!(dioxus::ssr::render(&dom).contains("Confirm clear abort"));
        let confirm = opened
            .edits
            .iter()
            .find_map(|edit| match edit {
                dioxus::core::Mutation::NewEventListener { name, id } if name == "click" => {
                    Some(*id)
                }
                _ => None,
            })
            .expect("actual confirmation handler");
        if change == "token-before-confirm" {
            dom.in_scope(ScopeId::ROOT, || session("fill-replacement"));
        }
        dispatch_fill_click(&dom, confirm);
        // No wait_for_work/pump/await between this actual handler dispatch and
        // replacement: a spawned legacy async helper has NOT been first-polled.
        dom.in_scope(ScopeId::ROOT, || match change {
            "station-after-confirm" => {
                dashboard::UrlConfig::set_base_url_and_persist(replacement.base.clone())
            }
            "token-after-confirm" => session("fill-replacement"),
            _ => (),
        });
        pump_fill_dom(&mut dom).await;
        let rows = original.requests.lock().unwrap();
        if change == "current" {
            assert_eq!(rows.len(), 1, "positive actual component must send");
            assert!(rows[0].0.starts_with("POST /api/gse/abort/clear "));
            assert_eq!(rows[0].1, "{}");
            assert!(dioxus::ssr::render(&dom).contains("GSE abort cleared."));
        } else {
            assert!(rows.is_empty(), "retired actual component gesture:{change}");
            assert!(!dioxus::ssr::render(&dom).contains("GSE abort cleared."));
        }
        assert!(
            replacement.requests.lock().unwrap().is_empty(),
            "never retarget new station"
        );
    }
}

thread_local! {
    static QUALIFICATION_STATUS: std::cell::RefCell<Option<Signal<serde_json::Value>>> = const {std::cell::RefCell::new(None)};
}
fn qualification_fixture_app() -> Element {
    let status = use_signal(|| {
        serde_json::json!({
            "qualification":{"self_test":true,"nitrogen_test":false,"fill_target":false,"fault":null},
            "topology_stable":true,"mission_stage":"idle","storage_error":null,
            "request_gate":{"flight_state":"Idle"}
        })
    });
    use_hook(move || QUALIFICATION_STATUS.with(|slot| *slot.borrow_mut() = Some(status)));
    rsx! {dashboard::gse_panel::QualificationStatus{status,disabled:false}}
}
fn qualification_dom(base: &str) -> (VirtualDom, [dioxus::core::ElementId; 2]) {
    crate::auth::hold_station_identity_for_test();
    let mut dom = VirtualDom::new(qualification_fixture_app);
    dom.in_scope(ScopeId::ROOT, || {
        dashboard::UrlConfig::set_base_url_and_persist(base.into());
        *dashboard::WS_EPOCH.write() = 7;
        *dashboard::DASHBOARD_LIFE.write() = dashboard::DashboardLife::new_alive();
        *dashboard::FRONTEND_NETWORK_METRICS_STATE.lock().unwrap() = Default::default();
        session("settings-original");
    });
    let mutations = dom.rebuild_to_vec();
    let buttons = qualification_click_ids(&mutations.edits);
    assert_eq!(buttons.len(), 2, "actual override/reset opening handlers");
    // The static Reset handler precedes the conditional Override handler.
    // Every opening is also checked against the actual dialog accessible name.
    (dom, [buttons[1], buttons[0]])
}
fn qualification_click_ids(edits: &[dioxus::core::Mutation]) -> Vec<dioxus::core::ElementId> {
    edits
        .iter()
        .filter_map(|edit| match edit {
            dioxus::core::Mutation::NewEventListener { name, id } if name == "click" => Some(*id),
            _ => None,
        })
        .collect()
}
fn qualification_open_confirm(
    dom: &mut VirtualDom,
    opening: dioxus::core::ElementId,
    action: &str,
) -> dioxus::core::ElementId {
    dispatch_fill_click(dom, opening);
    let mutations = dom.render_immediate_to_vec();
    let expected_label = if action == "override" {
        "Override nitrogen cold flow"
    } else {
        "Reset operation checks"
    };
    assert!(
        dioxus::ssr::render(dom).contains(&format!("aria-label=\"{expected_label}\"")),
        "actual qualification dialog matches its operation"
    );
    let buttons = qualification_click_ids(&mutations.edits);
    assert_eq!(buttons.len(), 2, "actual modal Cancel/Confirm handlers");
    if action == "override" {
        let input = mutations
            .edits
            .iter()
            .find_map(|edit| match edit {
                dioxus::core::Mutation::NewEventListener { name, id } if name == "input" => {
                    Some(*id)
                }
                _ => None,
            })
            .expect("actual reason textarea handler");
        let payload =
            dioxus::html::PlatformEventData::new(Box::new(dioxus::html::SerializedFormData::new(
                "  Original isolated cold-flow reason  ".into(),
                Vec::new(),
            )));
        dom.runtime().handle_event(
            "input",
            Event::new(Rc::new(payload) as Rc<dyn std::any::Any>, true),
            input,
        );
        dom.render_immediate_to_vec();
    }
    buttons[1]
}
async fn qualification_pump(
    dom: &mut VirtualDom,
    until_retired: bool,
) -> Vec<dioxus::core::Mutation> {
    let end = std::time::Instant::now() + Duration::from_secs(2);
    let mut edits = Vec::new();
    while std::time::Instant::now() < end {
        let _ = tokio::time::timeout(Duration::from_millis(10), dom.wait_for_work()).await;
        edits.extend(dom.render_immediate_to_vec().edits);
        let html = dioxus::ssr::render(dom);
        if (until_retired && html.contains("Review a new qualification confirmation"))
            || (!until_retired
                && (html.contains("Cold-flow override saved")
                    || html.contains("Operation checks reset")))
        {
            break;
        }
    }
    edits
}
fn qualification_path(action: &str) -> &'static str {
    if action == "override" {
        "/api/gse/cold-flow/override"
    } else {
        "/api/gse/qualification/reset"
    }
}
fn qualification_body(action: &str) -> serde_json::Value {
    if action == "override" {
        serde_json::json!({"reason":"Original isolated cold-flow reason"})
    } else {
        serde_json::json!({})
    }
}
async fn qualification_first_poll_cases(action: &str) {
    for change in [
        "current",
        "station-after-confirm",
        "token-after-confirm",
        "token-before-confirm",
        "policy-before-confirm",
    ] {
        let original = Server::new(200, false);
        let other = Server::new(200, false);
        let (mut dom, opening) = qualification_dom(&original.base);
        let confirm = qualification_open_confirm(
            &mut dom,
            opening[usize::from(action != "override")],
            action,
        );
        if change == "token-before-confirm" {
            dom.in_scope(ScopeId::ROOT, || session("qualification-new-token"));
        }
        if change == "policy-before-confirm" {
            dom.in_scope(ScopeId::ROOT, || {
                QUALIFICATION_STATUS.with(|slot| {
                    let mut status = slot.borrow().unwrap();
                    status.write()["request_gate"]["flight_state"] = "Ascent".into();
                })
            });
        }
        dispatch_fill_click(&dom, confirm);
        // Actual Confirm dispatched, no await/work pump before replacing owner.
        dom.in_scope(ScopeId::ROOT, || match change {
            "station-after-confirm" => {
                dashboard::UrlConfig::set_base_url_and_persist(other.base.clone())
            }
            "token-after-confirm" => session("qualification-new-token"),
            _ => (),
        });
        if change == "current" {
            qualification_pump(&mut dom, false).await;
        } else {
            pump_fill_dom(&mut dom).await;
        }
        assert!(
            other.requests.lock().unwrap().is_empty(),
            "qualification intent never retargets replacement station"
        );
        let rows = original.requests.lock().unwrap();
        if change == "current" {
            assert_eq!(rows.len(), 1, "actual qualification positive must send");
            assert!(
                rows[0]
                    .0
                    .starts_with(&format!("POST {} ", qualification_path(action)))
            );
            assert!(
                rows[0]
                    .0
                    .to_ascii_lowercase()
                    .contains("authorization: bearer settings-original")
            );
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&rows[0].1).unwrap(),
                qualification_body(action)
            );
            assert!(dioxus::ssr::render(&dom).contains(if action == "override" {
                "Cold-flow override saved"
            } else {
                "Operation checks reset"
            }));
        } else {
            assert!(
                rows.is_empty(),
                "retired/policy-refused actual qualification:{action}/{change}"
            );
        }
    }
}
#[tokio::test(flavor = "current_thread")]
async fn actual_qualification_override_original_owner_before_task_first_poll() {
    qualification_first_poll_cases("override").await;
}
#[tokio::test(flavor = "current_thread")]
async fn actual_qualification_reset_original_owner_before_task_first_poll() {
    qualification_first_poll_cases("reset").await;
}
#[tokio::test(flavor = "current_thread")]
async fn held_qualification_401_cannot_clear_new_session_and_fresh_explicit_confirmation_works() {
    for action in ["override", "reset"] {
        for change_station in [false, true] {
            let old = Server::new(401, true);
            let other = Server::new(200, false);
            let (mut dom, opening) = qualification_dom(&old.base);
            let confirm = qualification_open_confirm(
                &mut dom,
                opening[usize::from(action != "override")],
                action,
            );
            dispatch_fill_click(&dom, confirm);
            tokio::time::timeout(Duration::from_secs(4), async {
                while !old.seen.load(Ordering::Acquire) {
                    let _ =
                        tokio::time::timeout(Duration::from_millis(10), dom.wait_for_work()).await;
                    dom.render_immediate_to_vec();
                }
            })
            .await
            .unwrap();
            dom.in_scope(ScopeId::ROOT, || {
                if change_station {
                    dashboard::UrlConfig::set_base_url_and_persist(other.base.clone());
                }
                session("qualification-replacement");
            });
            old.status_code.store(200, Ordering::Release);
            old.release.store(true, Ordering::Release);
            let retired = qualification_pump(&mut dom, true).await;
            assert_eq!(
                auth::current_token().as_deref(),
                Some("qualification-replacement")
            );
            assert!(!dioxus::ssr::render(&dom).contains("Cold-flow override saved"));
            assert!(!dioxus::ssr::render(&dom).contains("Operation checks reset"));
            assert_eq!(
                old.requests.lock().unwrap().len(),
                1,
                "accepted original bytes are not recalled/resubmitted"
            );
            let current_open = if action == "override" {
                *qualification_click_ids(&retired)
                    .last()
                    .expect("fresh override opening handler after busy retires")
            } else {
                opening[1]
            };
            let renewed = qualification_open_confirm(&mut dom, current_open, action);
            dispatch_fill_click(&dom, renewed);
            qualification_pump(&mut dom, false).await;
            let html = dioxus::ssr::render(&dom);
            assert!(
                html.contains(if action == "override" {
                    "Cold-flow override saved"
                } else {
                    "Operation checks reset"
                }),
                "fresh explicit confirmation remains usable:{action}"
            );
            let current = if change_station { &other } else { &old };
            let rows = current.requests.lock().unwrap();
            let row = rows.last().unwrap();
            assert_eq!(rows.len(), if change_station { 1 } else { 2 });
            assert!(
                row.0
                    .to_ascii_lowercase()
                    .contains("authorization: bearer qualification-replacement")
            );
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&row.1).unwrap(),
                qualification_body(action)
            );
        }
    }
}
/// The Actions tab's isolation checkbox (UI 790627f): its confirmation must
/// leave the UI and match what the station decodes, recorded by the backend
/// in `requests/gse-self-test-confirmation` (GroundStation26 contract
/// fixture). Before the fix its owner had no ordinary policy lease, so
/// `post_captured` refused it locally and the station never saw the click.
#[tokio::test(flavor = "current_thread")]
async fn isolation_checkbox_confirmation_reaches_the_station_as_the_backend_decodes_it() {
    let contract = crate::backend_contract::fixture("requests/gse-self-test-confirmation");
    let line = format!(
        "{} {} ",
        contract["method"].as_str().unwrap(),
        contract["path"].as_str().unwrap()
    );
    for desired in [true, false] {
        let server = Server::new(200, false);
        let dom = dom(&server.base);
        let captured = dom.in_scope(ScopeId::ROOT, || {
            super::super::actions_tab::isolation_confirmation_request(desired, || true)
        });
        let (_owner, request) = captured.expect("the checkbox captures its request owner");
        let mut request = Box::pin(request);
        in_dom(&dom, request.as_mut()).await.unwrap_or_else(|e| {
            panic!("the isolation confirmation never reached the station: {e}")
        });
        let rows = server.requests.lock().unwrap();
        assert_eq!(rows.len(), 1, "one confirmation per click");
        assert!(
            rows[0].0.starts_with(&line),
            "{} is not {line}",
            rows[0].0.lines().next().unwrap_or("")
        );
        assert!(
            rows[0]
                .0
                .to_ascii_lowercase()
                .contains("authorization: bearer settings-original")
        );
        let sent: serde_json::Value = serde_json::from_str(&rows[0].1).unwrap();
        let mut expected = contract["body"].clone();
        expected["confirmed"] = desired.into();
        assert_eq!(sent, expected, "the body the station decodes");
    }
}
