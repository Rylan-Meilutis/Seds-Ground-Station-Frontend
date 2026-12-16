//! Settings writes over TLS to a self-signed station, as on the Pi: a real
//! JSON `PUT` through the native client builder the app uses, answered by a
//! rustls server with a self-signed certificate.
use super::*;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};

/// Self-signed P-256 certificate for 127.0.0.1/localhost, valid to 2126.
const CERT: &str = "-----BEGIN CERTIFICATE-----\nMIIBoTCCAUegAwIBAgIUTUmnwXsjWVhaSDI6FYNtWFC6TX8wCgYIKoZIzj0EAwIw\nHTEbMBkGA1UEAwwSR3JvdW5kU3RhdGlvbiB0ZXN0MCAXDTI2MTIxNjAxMzcyOVoY\nDzIxMjYxMTIyMDEzNzI5WjAdMRswGQYDVQQDDBJHcm91bmRTdGF0aW9uIHRlc3Qw\nWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAAS6lVWzSNIJCp1xIm6XIThYxoQFHjZJ\n2v50skAoUhDoV7R3Qogpxfj18zVjPAhVjEJJq9PmIxUQNgvxg3N3GbbUo2MwYTAd\nBgNVHQ4EFgQUjJCCB2Qg3HLjO2KJZ9ishYEbEtwwDwYDVR0TAQH/BAUwAwEB/zAa\nBgNVHREEEzARhwR/AAABgglsb2NhbGhvc3QwEwYDVR0lBAwwCgYIKwYBBQUHAwEw\nCgYIKoZIzj0EAwIDSAAwRQIgbyMNe2jKmj+j+Ysvr10O/dPsF8dA10m+8eu7ncGs\ngn0CIQChA+XQx6u8drOmLCX/UBJ36hdvq49ASGM9vPOYD9FQhg==\n-----END CERTIFICATE-----";
const KEY: &str = "-----BEGIN PRIVATE KEY-----\nMIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgSZMuZZhKb+x3Hwbn\nsXUqBach8ajnutR8U6V2SljbRXyhRANCAAS6lVWzSNIJCp1xIm6XIThYxoQFHjZJ\n2v50skAoUhDoV7R3Qogpxfj18zVjPAhVjEJJq9PmIxUQNgvxg3N3GbbU\n-----END PRIVATE KEY-----";

struct TlsStation {
    base: String,
    requests: Arc<Mutex<Vec<(String, String)>>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl TlsStation {
    /// `delay`: how long the station takes to save before it answers.
    fn new(delay: Duration) -> Self {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from_pem_slice(CERT.as_bytes()).unwrap()],
                PrivateKeyDer::from_pem_slice(KEY.as_bytes()).unwrap(),
            )
            .unwrap();
        let config = Arc::new(config);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("https://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (rows, end) = (requests.clone(), stop.clone());
        let worker = std::thread::spawn(move || {
            while !end.load(Ordering::Acquire) {
                let socket = match listener.accept() {
                    Ok((socket, _)) => socket,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(e) => panic!("fixture accept: {e}"),
                };
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let connection = rustls::ServerConnection::new(config.clone()).unwrap();
                let mut tls = rustls::StreamOwned::new(connection, socket);
                let mut bytes = Vec::new();
                let mut buffer = [0_u8; 2048];
                let header_end = loop {
                    match tls.read(&mut buffer) {
                        Ok(n) if n > 0 => bytes.extend_from_slice(&buffer[..n]),
                        // A client that refused the certificate: no request.
                        _ => break None,
                    }
                    if let Some(at) = bytes.windows(4).position(|s| s == b"\r\n\r\n") {
                        break Some(at + 4);
                    }
                };
                let Some(header_end) = header_end else {
                    continue;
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
                    let n = tls.read(&mut buffer).unwrap();
                    assert!(n > 0);
                    bytes.extend_from_slice(&buffer[..n]);
                }
                let body = String::from_utf8_lossy(&bytes[header_end..header_end + length]);
                rows.lock().unwrap().push((headers, body.to_string()));
                std::thread::sleep(delay);
                let reply = r#"{"saved":true}"#;
                let text = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                let _ = tls.write_all(text.as_bytes());
                let _ = tls.flush();
                tls.conn.send_close_notify();
                let _ = tls.flush();
            }
        });
        Self {
            base,
            requests,
            stop,
            worker: Some(worker),
        }
    }
}
impl Drop for TlsStation {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}

fn tls_dom(base: &str, skip_tls: bool) -> VirtualDom {
    let dom = dom(base);
    dom.in_scope(ScopeId::ROOT, || {
        dashboard::UrlConfig::_set_skip_tls_verify_for_base(base, skip_tls)
    });
    dom
}

#[tokio::test(flavor = "current_thread")]
async fn planner_settings_put_reaches_a_self_signed_tls_station() {
    let station = TlsStation::new(Duration::ZERO);
    let dom = tls_dom(&station.base, true);
    let owner = dom.in_scope(ScopeId::ROOT, || {
        ExportOwner::capture_ordinary_selected(|| true)
    });
    let body = serde_json::json!({"target_apogee_m": 3048.0, "display_unit": "ft"});
    let mut request = Box::pin(put_captured::<_, serde_json::Value>(
        "/api/apogee_planner/settings",
        &body,
        owner,
    ));
    let reply = in_dom(&dom, request.as_mut()).await;
    assert_eq!(reply.unwrap()["saved"], true);
    let requests = station.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let head = requests[0].0.to_ascii_lowercase();
    assert!(
        head.starts_with("put /api/apogee_planner/settings "),
        "{head}"
    );
    assert!(head.contains("content-type: application/json"), "{head}");
    assert!(
        head.contains("authorization: bearer settings-original"),
        "{head}"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&requests[0].1).unwrap(),
        body
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_refused_settings_write_names_its_cause_not_only_error_sending_request() {
    let station = TlsStation::new(Duration::ZERO);
    // Certificate checks on: the self-signed station is refused before any
    // HTTP status, and the message says why.
    let dom = tls_dom(&station.base, false);
    let owner = dom.in_scope(ScopeId::ROOT, || {
        ExportOwner::capture_ordinary_selected(|| true)
    });
    let mut request = Box::pin(put_captured::<_, serde_json::Value>(
        "/api/apogee_planner/settings",
        &serde_json::json!({"target_apogee_m": 3048.0}),
        owner,
    ));
    let error = in_dom(&dom, request.as_mut()).await.unwrap_err();
    assert!(
        error.starts_with("PUT /api/apogee_planner/settings"),
        "{error}"
    );
    assert!(
        error.to_ascii_lowercase().contains("certificate"),
        "{error}"
    );
    assert!(station.requests.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn a_settings_write_waits_past_the_read_timeout_for_a_slow_save() {
    // The Pi answers a save only after it is on disk; an SD card stalled by
    // the recording takes longer than the 8 s a read waits.
    let station = TlsStation::new(Duration::from_secs(9));
    let dom = tls_dom(&station.base, true);
    let owner = dom.in_scope(ScopeId::ROOT, || {
        ExportOwner::capture_ordinary_selected(|| true)
    });
    let mut request = Box::pin(put_captured::<_, serde_json::Value>(
        "/api/station/parameters",
        &serde_json::json!({"values": {"n2o_regulator_psi": 750}}),
        owner,
    ));
    let reply = in_dom(&dom, request.as_mut()).await;
    assert_eq!(reply.unwrap()["saved"], true);
    assert_eq!(station.requests.lock().unwrap().len(), 1);
}
