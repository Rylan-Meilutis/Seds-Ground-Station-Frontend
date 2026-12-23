//! The real native /dashboard route with a saved station address: the session
//! check runs once and the dashboard stays mounted. Before the fix the
//! dashboard's own re-save of the saved address (same value) restarted the
//! check, which unmounted the dashboard, which re-saved the address on its next
//! mount: "Checking session..." forever and a session request storm.
//! Loopback fixture station only; no WebView, discovery or hardware.
use super::*;
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::Command,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const CHILD: &str = "GS_NATIVE_DASHBOARD_SESSION_CHECK_CHILD";

fn dashboard_route_root() -> Element {
    use_hook(|| {
        dioxus::history::provide_history_context(Rc::new(
            dioxus::history::MemoryHistory::with_initial_path("/dashboard"),
        ));
        provide_context(
            Rc::new(dioxus::document::NoOpDocument) as Rc<dyn dioxus::document::Document>
        );
    });
    rsx! { Router::<Route> {} }
}

/// A station that answers the session read (viewer access) and 404 otherwise.
fn fixture_station(session_reads: Arc<AtomicUsize>) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let reads = session_reads.clone();
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buffer = [0u8; 4096];
                let n = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..n]);
                let path = request.split_whitespace().nth(1).unwrap_or("");
                let (status, body) = if path == "/api/auth/session" {
                    reads.fetch_add(1, Ordering::SeqCst);
                    (
                        "200 OK",
                        include_str!("../docs/api-examples/auth-session.anonymous.json"),
                    )
                } else {
                    ("404 Not Found", "")
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    base
}

#[test]
fn a_saved_station_address_checks_the_session_once_and_keeps_the_dashboard() {
    if std::env::var(CHILD).as_deref() != Ok("1") {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let owned = std::env::temp_dir().join(format!(
            "gs-native-dashboard-session-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&owned).unwrap();
        let exact = format!(
            "{}::a_saved_station_address_checks_the_session_once_and_keeps_the_dashboard",
            module_path!().split_once("::").unwrap().1
        );
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &exact, "--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .env("XDG_DATA_HOME", owned.join("data"))
            .env("XDG_CONFIG_HOME", owned.join("config"))
            .env("XDG_CACHE_HOME", owned.join("cache"))
            .output()
            .unwrap();
        std::fs::remove_dir_all(&owned).unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let owned = PathBuf::from(std::env::var_os("XDG_DATA_HOME").unwrap());
    assert!(
        !owned.join("gs26/storage.json").exists(),
        "fresh owned preferences only"
    );
    let reads = Arc::new(AtomicUsize::new(0));
    let base = fixture_station(reads.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let mut dom = VirtualDom::new(dashboard_route_root);
                // As the Connect screen does: save the address, then open the dashboard.
                dom.in_scope(ScopeId::ROOT, || {
                    UrlConfig::set_base_url_and_persist(base.clone());
                    assert_eq!(
                        UrlConfig::_stored_base_url().as_deref(),
                        Some(base.as_str())
                    );
                });
                dom.rebuild_in_place();
                let start = Instant::now();
                let mut mounted_since: Option<Instant> = None;
                while start.elapsed() < Duration::from_secs(8) {
                    let _ =
                        tokio::time::timeout(Duration::from_millis(50), dom.wait_for_work()).await;
                    dom.render_immediate_to_vec();
                    let checking = dioxus::ssr::render(&dom).contains("Checking session...");
                    match (checking, mounted_since) {
                        (false, None) => mounted_since = Some(Instant::now()),
                        (true, Some(_)) => mounted_since = None,
                        _ => {}
                    }
                    if mounted_since.is_some_and(|at| at.elapsed() > Duration::from_secs(3)) {
                        break;
                    }
                }
                assert!(
                    mounted_since.is_some_and(|at| at.elapsed() > Duration::from_secs(3)),
                    "the dashboard stays mounted (session reads: {})",
                    reads.load(Ordering::SeqCst)
                );
                assert_eq!(
                    reads.load(Ordering::SeqCst),
                    1,
                    "one session read, not a restart on every mount"
                );
            })
            .await;
    });
}
