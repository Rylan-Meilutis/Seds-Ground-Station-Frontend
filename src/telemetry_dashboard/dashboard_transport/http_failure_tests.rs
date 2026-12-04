use super::*;
use futures_util::StreamExt;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

/// One-shot loopback server: answers the first request with `head` + `body`,
/// then holds the socket for `hold` before closing it (no TLS, no close_notify).
fn serve_once(head: String, body: Vec<u8>, hold: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        let mut request = Vec::new();
        let mut buffer = [0; 1024];
        while let Ok(n) = stream.read(&mut buffer) {
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..n]);
            if request.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&body);
        let _ = stream.flush();
        std::thread::sleep(hold);
    });
    base
}

fn client(timeout: Duration) -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(2))
        .timeout(timeout)
        .http1_only()
        .build()
        .unwrap()
}

async fn read_counted(response: reqwest::Response, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut read = BodyRead::new(
        "/api/recent?display=true&max_rows=12000",
        timeout,
        response.content_length(),
    );
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        body.extend_from_slice(&read.chunk(chunk)?);
    }
    read.finish()?;
    Ok(body)
}

#[tokio::test(flavor = "current_thread")]
async fn a_body_cut_short_by_a_dropped_connection_is_a_truncated_transfer() {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n";
    let base = serve_once(head.into(), b"[{\"ts\":1},".to_vec(), Duration::ZERO);
    let response = client(Duration::from_secs(10))
        .get(format!("{base}/api/recent?display=true&max_rows=12000"))
        .send()
        .await
        .unwrap();
    let error = read_counted(response, Duration::from_secs(10))
        .await
        .unwrap_err();
    assert!(
        error.starts_with("GET /api/recent: connection dropped mid-response after 10 of 1000 bytes (truncated; will retry)"),
        "{error}"
    );
    assert!(
        !error.contains("Decode"),
        "not reported as a decode error: {error}"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn reqwest_itself_reports_the_same_truncation_as_a_decode_error() {
    // Why the log said "kind: Decode": Response::text() wraps body transport
    // failures in a Decode error. The reseed no longer reads the body that way.
    let head = "HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n";
    let base = serve_once(head.into(), b"[{\"ts\":1},".to_vec(), Duration::ZERO);
    let response = client(Duration::from_secs(10))
        .get(format!("{base}/api/recent"))
        .send()
        .await
        .unwrap();
    let error = response.text().await.unwrap_err();
    assert!(error.is_decode() || error.is_body(), "{error:?}");
}

#[tokio::test(flavor = "current_thread")]
async fn a_stalled_body_reports_the_timeout_and_how_much_arrived() {
    let head = "HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n";
    let base = serve_once(
        head.into(),
        b"[{\"ts\":1},".to_vec(),
        Duration::from_secs(4),
    );
    let timeout = Duration::from_secs(1);
    let response = client(timeout)
        .get(format!("{base}/api/recent?display=true"))
        .send()
        .await
        .unwrap();
    let error = read_counted(response, timeout).await.unwrap_err();
    assert_eq!(
        error,
        "GET /api/recent: response body stalled, timed out after 1 s with 10 of 1000 bytes received (truncated; will retry)"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_complete_body_closed_without_close_notify_is_fine() {
    // HTTP/1.1 with Content-Length: once every byte arrived, how the peer
    // closes (TLS close_notify or not) does not matter.
    let body = b"[{\"ts\":1}]".to_vec();
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let base = serve_once(head, body.clone(), Duration::ZERO);
    let response = client(Duration::from_secs(10))
        .get(format!("{base}/api/recent"))
        .send()
        .await
        .unwrap();
    assert_eq!(
        read_counted(response, Duration::from_secs(10))
            .await
            .unwrap(),
        body
    );
}

#[test]
fn a_short_stream_without_a_transport_error_is_still_truncated() {
    let mut read = BodyRead::new("/api/recent?x=1", Duration::from_secs(300), Some(100));
    read.chunk::<&[u8]>(Ok(&[0; 40])).unwrap();
    assert_eq!(
        read.finish().unwrap_err(),
        "GET /api/recent: connection closed after 40 of 100 bytes (truncated; will retry)"
    );
    let mut unknown = BodyRead::new("/api/recent", Duration::from_secs(300), None);
    unknown.chunk::<&[u8]>(Ok(&[0; 40])).unwrap();
    assert!(
        unknown.finish().is_ok(),
        "no length: the JSON parser decides"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn connect_failures_say_they_could_not_connect() {
    // A port that is bound but never listened on: connecting is refused, and
    // because the socket stays bound for the whole test no parallel test can
    // be handed the same port (binding then dropping a listener raced).
    let reserved = tokio::net::TcpSocket::new_v4().unwrap();
    reserved.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = reserved.local_addr().unwrap().port();
    let timeout = Duration::from_secs(8);
    let error = client(timeout)
        .get(format!("http://127.0.0.1:{port}/api/recent?display=true"))
        .send()
        .await
        .unwrap_err();
    let text = describe_send_failure("/api/recent?display=true", timeout, &error);
    assert!(
        text.starts_with("GET /api/recent: could not connect ("),
        "{text}"
    );
}
