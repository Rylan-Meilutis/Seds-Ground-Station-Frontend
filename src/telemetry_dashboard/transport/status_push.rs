//! Status resources the station pushes over `/ws` instead of being polled.
//!
//! A station that supports it sends `ResourceSnapshot` first on every
//! connection: the paths it will push to this session and the current body of
//! each. Afterwards it sends `Resource` whenever one of them changes:
//!
//! ```json
//! {"ty":"Resource","data":{"path":"/api/gse/status","status":200,"body":{}}}
//! ```
//!
//! Every HTTP GET helper asks [`super::station_link::request`] before it
//! sends, which answers a pushed path from this store. So a panel's existing
//! read and decode code is unchanged; only its timer becomes [`wait`], which
//! sleeps until the resource changes instead of for a polling interval.
//!
//! Older stations never send `ResourceSnapshot`: nothing is pushed, nothing
//! is answered here, and every loop polls at its old interval. While the
//! socket reconnects, a pushed path answers "reconnecting" (no HTTP; the
//! socket's own reconnect restores it with a fresh snapshot). Only after a
//! longer outage ([`RECONNECT_GRACE_MS`]) do the loops fall back to HTTP at
//! their old intervals, so a station whose socket stays down is still shown.
use super::station_link::Reply;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

/// How long a pushed path waits for the socket to come back before its
/// panel polls over HTTP again.
pub(crate) const RECONNECT_GRACE_MS: f64 = 5_000.0;

/// A connection that has carried no frame for this long (the station sends
/// at least `NetworkTime` every second) no longer vouches for pushed values:
/// they read as "reconnecting" until frames resume.
pub(crate) const STALL_MS: f64 = 3_000.0;

/// The `ResourceSnapshot.version` this client understands.
const PROTOCOL_VERSION: u64 = 1;

#[derive(Clone, Debug)]
struct Entry {
    status: u16,
    body: Vec<u8>,
    rev: u64,
}

#[derive(Default)]
struct Store {
    /// The connection the snapshot came from.
    epoch: u64,
    token: Option<String>,
    paths: HashSet<String>,
    /// A snapshot arrived on the current, open connection.
    live: bool,
    /// Monotonic time the connection last went down (while not live).
    down_since_ms: Option<f64>,
    entries: HashMap<String, Entry>,
    /// Bumped on every connection change; wakes every waiter.
    connection_gen: u64,
    next_rev: u64,
    wakers: Vec<Waker>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn with_store<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    let mut slot = STORE.lock().unwrap_or_else(|poison| poison.into_inner());
    f(slot.get_or_insert_with(Store::default))
}

#[derive(serde::Deserialize)]
struct Item {
    path: String,
    status: u16,
    #[serde(default)]
    body: serde_json::Value,
}

#[derive(serde::Deserialize)]
struct Snapshot {
    #[serde(default)]
    version: u64,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    resources: Vec<Item>,
}

#[derive(serde::Deserialize)]
#[serde(tag = "ty", content = "data")]
enum PushMsg {
    ResourceSnapshot(Snapshot),
    Resource(Item),
}

/// The bytes an HTTP reply would have carried: JSON for a success, the
/// message text for a refusal.
fn body_bytes(status: u16, body: &serde_json::Value) -> Vec<u8> {
    match body {
        serde_json::Value::String(text) if !(200..300).contains(&status) => {
            text.as_bytes().to_vec()
        }
        other => serde_json::to_vec(other).unwrap_or_default(),
    }
}

impl Store {
    fn wake(&mut self) {
        for waker in self.wakers.drain(..) {
            waker.wake();
        }
    }
    fn put(&mut self, item: Item) {
        if !self.paths.contains(&item.path) {
            return;
        }
        let body = body_bytes(item.status, &item.body);
        if self
            .entries
            .get(&item.path)
            .is_some_and(|e| e.status == item.status && e.body == body)
        {
            return;
        }
        self.next_rev += 1;
        self.entries.insert(
            item.path,
            Entry {
                status: item.status,
                body,
                rev: self.next_rev,
            },
        );
        self.wake();
    }
    fn apply(&mut self, msg: PushMsg, epoch: u64, token: Option<String>) {
        match msg {
            PushMsg::ResourceSnapshot(snapshot) => {
                if snapshot.version != PROTOCOL_VERSION {
                    // An unknown protocol is not a capability.
                    self.paths.clear();
                    self.entries.clear();
                    self.live = false;
                    self.connection_gen += 1;
                    self.wake();
                    return;
                }
                self.epoch = epoch;
                self.token = token;
                self.paths = snapshot.paths.into_iter().collect();
                let paths = &self.paths;
                self.entries.retain(|path, _| paths.contains(path));
                self.live = true;
                self.down_since_ms = None;
                self.connection_gen += 1;
                for item in snapshot.resources {
                    self.put(item);
                }
                self.wake();
            }
            PushMsg::Resource(item) => {
                if self.live && self.epoch == epoch {
                    self.put(item);
                }
            }
        }
    }
    fn connection(&mut self, connected: bool, now_ms: f64) {
        if connected {
            // The new connection's first frame is its snapshot, which makes
            // it live; an open socket alone (an older station) never does.
            return;
        }
        // The grace period counts from the loss of the live snapshot.
        self.live = false;
        if self.down_since_ms.is_none() {
            self.down_since_ms = Some(now_ms);
        }
        self.connection_gen += 1;
        self.wake();
    }
    fn capable(&self, path: &str, epoch: u64, token: Option<&str>) -> bool {
        // A new epoch is another station or sign-in: never this capability.
        self.paths.contains(path) && self.token.as_deref() == token && self.epoch == epoch
    }
    fn within_grace(&self, now_ms: f64) -> bool {
        self.live
            || self
                .down_since_ms
                .is_some_and(|since| now_ms - since < RECONNECT_GRACE_MS)
    }
    fn reply(
        &self,
        path: &str,
        epoch: u64,
        token: Option<&str>,
        now_ms: f64,
        stalled: bool,
    ) -> Option<Reply> {
        if !self.capable(path, epoch, token) || !self.within_grace(now_ms) {
            return None;
        }
        let reply = |status: u16, body: Vec<u8>| Reply {
            status,
            body,
            content_type: "application/json".into(),
        };
        if !self.live || stalled {
            return Some(reply(503, b"Live connection is reconnecting".to_vec()));
        }
        Some(match self.entries.get(path) {
            Some(entry) => reply(entry.status, entry.body.clone()),
            None => reply(503, b"Waiting for the station's first update".to_vec()),
        })
    }
    /// True when `reply` would be a local stand-in (reconnecting, a silent
    /// connection, or no first update yet) rather than the station's value.
    fn placeholder(
        &self,
        path: &str,
        epoch: u64,
        token: Option<&str>,
        now_ms: f64,
        stalled: bool,
    ) -> bool {
        self.capable(path, epoch, token)
            && self.within_grace(now_ms)
            && (!self.live || stalled || !self.entries.contains_key(path))
    }
    /// What a waiter compares: this path's revision and the connection.
    fn marker(&self, path: &str) -> (u64, u64) {
        (
            self.entries.get(path).map_or(0, |e| e.rev),
            self.connection_gen,
        )
    }
}

/// `WS_EPOCH`, mirrored here so a read needs no Dioxus runtime (HTTP helpers
/// also run outside one, e.g. in native tests).
static EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn current_epoch() -> u64 {
    EPOCH.load(std::sync::atomic::Ordering::Relaxed)
}

/// `bump_ws_epoch` replaced the connection: another station or sign-in.
pub(in crate::telemetry_dashboard) fn note_epoch(epoch: u64) {
    EPOCH.store(epoch, std::sync::atomic::Ordering::Relaxed);
    with_store(Store::wake);
}

fn stalled(now_ms: f64) -> bool {
    let last = super::LAST_WS_ACTIVITY_MONO_MS.load(std::sync::atomic::Ordering::Relaxed) as f64;
    now_ms - last > STALL_MS
}

/// Handles a `Resource`/`ResourceSnapshot` frame; `false` for any other.
pub(in crate::telemetry_dashboard) fn handle_message(text: &str, epoch: u64) -> bool {
    if !text.contains("\"Resource") {
        return false;
    }
    let Ok(msg) = serde_json::from_str::<PushMsg>(text) else {
        return false;
    };
    let token = crate::auth::current_token();
    with_store(|store| store.apply(msg, epoch, token));
    true
}

/// The socket opened or closed (`network_metrics::note_ws_connection_state`).
pub(in crate::telemetry_dashboard) fn note_connection(connected: bool) {
    let now = super::monotonic_now_ms();
    with_store(|store| store.connection(connected, now));
}

/// A pushed path's current reply, or `None` when it must be read over HTTP.
pub(crate) fn reply(path: &str) -> Option<Reply> {
    if !with_store(|store| store.paths.contains(path)) {
        return None;
    }
    let token = crate::auth::current_token();
    let (epoch, now) = (current_epoch(), super::monotonic_now_ms());
    with_store(|store| store.reply(path, epoch, token.as_deref(), now, stalled(now)))
}

/// True while a pushed `path` has no station value to give: the socket is
/// reconnecting or silent, or its first update has not arrived. Its reply is a
/// local stand-in, not an answer from the station, so a reader that tracks how
/// long a value stays valid (the mode observer) skips it and lets that
/// validity run out instead of treating it as a refusal.
pub(crate) fn awaiting(path: &str) -> bool {
    if !with_store(|store| store.paths.contains(path)) {
        return false;
    }
    let token = crate::auth::current_token();
    let (epoch, now) = (current_epoch(), super::monotonic_now_ms());
    with_store(|store| store.placeholder(path, epoch, token.as_deref(), now, stalled(now)))
}

/// True while `path` is delivered by push (live, or briefly reconnecting).
#[allow(dead_code)]
pub(crate) fn pushed(path: &str) -> bool {
    reply(path).is_some()
}

async fn sleep_ms(ms: u32) {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(ms).await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(std::time::Duration::from_millis(ms as u64)).await;
}

struct Changed {
    path: String,
    marker: (u64, u64),
}

impl Future for Changed {
    type Output = ();
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        with_store(|store| {
            if store.marker(&self.path) != self.marker {
                Poll::Ready(())
            } else {
                store.wakers.push(cx.waker().clone());
                Poll::Pending
            }
        })
    }
}

/// While live and unchanged, a waiting loop still wakes this often (no
/// HTTP; it re-reads the pushed value) so a stalled connection is noticed.
const LIVE_RECHECK_MS: u32 = 3_000;

/// A polling loop's timer. For a pushed path it returns as soon as the
/// resource or the connection changes; with neither it wakes only every
/// [`LIVE_RECHECK_MS`] (or `poll_ms` if longer), hidden or not, and reads
/// the pushed value again without any request. While reconnecting it
/// returns every `poll_ms` so the panel's staleness rules run, and after
/// [`RECONNECT_GRACE_MS`] (or for a station without push) it is the old
/// `poll_ms` timer between HTTP reads.
pub(crate) async fn wait(path: &str, poll_ms: u32) {
    let (pushed, live, marker) = {
        let token = crate::auth::current_token();
        let (epoch, now) = (current_epoch(), super::monotonic_now_ms());
        let stalled = stalled(now);
        with_store(|store| {
            (
                store
                    .reply(path, epoch, token.as_deref(), now, stalled)
                    .is_some(),
                store.live && !stalled,
                store.marker(path),
            )
        })
    };
    if !pushed {
        return sleep_ms(poll_ms).await;
    }
    let changed = Changed {
        path: path.to_owned(),
        marker,
    };
    let idle = if live {
        poll_ms.max(LIVE_RECHECK_MS)
    } else {
        poll_ms
    };
    futures_util::future::select(Box::pin(changed), Box::pin(sleep_ms(idle))).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(paths: &[&str], items: &[(&str, u16, serde_json::Value)]) -> PushMsg {
        let text = serde_json::json!({
            "ty": "ResourceSnapshot",
            "data": {"version": 1, "paths": paths,
                "resources": items.iter().map(|(p, s, b)| serde_json::json!({"path": p, "status": s, "body": b})).collect::<Vec<_>>()}
        });
        serde_json::from_value(text).unwrap()
    }
    fn update(path: &str, body: serde_json::Value) -> PushMsg {
        serde_json::from_value(
            serde_json::json!({"ty":"Resource","data":{"path":path,"status":200,"body":body}}),
        )
        .unwrap()
    }

    #[test]
    fn snapshot_answers_pushed_paths_and_leaves_the_rest_to_http() {
        let mut store = Store::default();
        assert!(
            store
                .reply("/api/gse/status", 1, None, 0.0, false)
                .is_none(),
            "older station: HTTP"
        );
        store.apply(
            snapshot(
                &["/api/gse/status"],
                &[("/api/gse/status", 200, serde_json::json!({"phase":"idle"}))],
            ),
            1,
            None,
        );
        let reply = store.reply("/api/gse/status", 1, None, 0.0, false).unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.text(), r#"{"phase":"idle"}"#);
        assert!(
            store
                .reply("/api/station_mode", 1, None, 0.0, false)
                .is_none()
        );
        store.apply(
            update("/api/gse/status", serde_json::json!({"phase":"filling"})),
            1,
            None,
        );
        assert_eq!(
            store
                .reply("/api/gse/status", 1, None, 0.0, false)
                .unwrap()
                .text(),
            r#"{"phase":"filling"}"#
        );
    }

    #[test]
    fn refusals_keep_their_status_and_text() {
        let mut store = Store::default();
        store.apply(
            snapshot(
                &["/api/gse/status"],
                &[(
                    "/api/gse/status",
                    503,
                    serde_json::json!("valve states are unknown"),
                )],
            ),
            1,
            None,
        );
        let reply = store.reply("/api/gse/status", 1, None, 0.0, false).unwrap();
        assert_eq!(
            (reply.status, reply.text().as_str()),
            (503, "valve states are unknown")
        );
    }

    #[test]
    fn reconnect_answers_locally_then_falls_back_to_http() {
        let mut store = Store::default();
        store.apply(
            snapshot(
                &["/api/gse/status"],
                &[("/api/gse/status", 200, serde_json::json!({}))],
            ),
            1,
            None,
        );
        store.connection(false, 1_000.0);
        let reply = store
            .reply("/api/gse/status", 1, None, 2_000.0, false)
            .unwrap();
        assert_eq!(reply.status, 503, "no HTTP while the socket reconnects");
        assert!(
            store
                .reply(
                    "/api/gse/status",
                    1,
                    None,
                    1_000.0 + RECONNECT_GRACE_MS,
                    false
                )
                .is_none(),
            "a long outage polls again"
        );
        // A frame from the old connection never revives it.
        store.apply(
            update("/api/gse/status", serde_json::json!({"x":1})),
            1,
            None,
        );
        assert!(!store.live);
        store.connection(true, 7_000.0);
        store.apply(
            snapshot(
                &["/api/gse/status"],
                &[("/api/gse/status", 200, serde_json::json!({"x":2}))],
            ),
            2,
            None,
        );
        assert_eq!(
            store
                .reply("/api/gse/status", 2, None, 7_000.0, false)
                .unwrap()
                .text(),
            r#"{"x":2}"#
        );
    }

    #[test]
    fn a_silent_connection_no_longer_vouches_for_pushed_values() {
        let mut store = Store::default();
        store.apply(
            snapshot(&["/p"], &[("/p", 200, serde_json::json!({}))]),
            1,
            None,
        );
        assert_eq!(store.reply("/p", 1, None, 0.0, false).unwrap().status, 200);
        assert_eq!(store.reply("/p", 1, None, 0.0, true).unwrap().status, 503);
    }

    #[test]
    fn another_session_or_protocol_is_not_capable() {
        let mut store = Store::default();
        store.apply(snapshot(&["/api/gse/status"], &[]), 1, Some("a".into()));
        assert!(
            store
                .reply("/api/gse/status", 1, Some("b"), 0.0, false)
                .is_none()
        );
        assert_eq!(
            store
                .reply("/api/gse/status", 1, Some("a"), 0.0, false)
                .unwrap()
                .status,
            503,
            "listed but not yet sent"
        );
        let future: PushMsg = serde_json::from_value(serde_json::json!({"ty":"ResourceSnapshot","data":{"version":2,"paths":["/api/gse/status"]}})).unwrap();
        store.apply(future, 2, Some("a".into()));
        assert!(
            store
                .reply("/api/gse/status", 2, Some("a"), 0.0, false)
                .is_none()
        );
    }

    #[test]
    fn station_snapshot_and_frame_fixtures_answer_like_the_http_route() {
        let mut store = Store::default();
        store.apply(
            crate::backend_contract::decode::<PushMsg>("websocket/resource-snapshot"),
            1,
            None,
        );
        for path in [
            "/api/gse/status",
            "/api/station_mode",
            "/api/station-modes",
            "/api/recovery",
            "/api/igt",
        ] {
            assert!(store.paths.contains(path), "{path} is pushed");
        }
        let http: serde_json::Value = crate::backend_contract::decode("station-mode/status");
        let pushed: serde_json::Value = serde_json::from_slice(
            &store
                .reply("/api/station_mode", 1, None, 0.0, false)
                .unwrap()
                .body,
        )
        .unwrap();
        assert_eq!(pushed, http);
        store.apply(
            crate::backend_contract::decode::<PushMsg>("websocket/resource"),
            1,
            None,
        );
        assert_eq!(
            store
                .reply("/api/station_mode", 1, None, 0.0, false)
                .unwrap()
                .status,
            200
        );
    }

    #[test]
    fn only_local_stand_ins_are_placeholders() {
        let mut store = Store::default();
        store.apply(
            snapshot(&["/p", "/q"], &[("/p", 503, serde_json::json!("refused"))]),
            1,
            None,
        );
        assert!(
            !store.placeholder("/p", 1, None, 0.0, false),
            "the station's own 503 is an answer"
        );
        assert!(
            store.placeholder("/q", 1, None, 0.0, false),
            "no first update yet"
        );
        assert!(
            store.placeholder("/p", 1, None, 0.0, true),
            "a silent connection"
        );
        assert!(
            !store.placeholder("/r", 1, None, 0.0, false),
            "not pushed: HTTP"
        );
        store.connection(false, 1_000.0);
        assert!(
            store.placeholder("/p", 1, None, 2_000.0, false),
            "reconnecting"
        );
        assert!(
            !store.placeholder("/p", 1, None, 1_000.0 + RECONNECT_GRACE_MS, false),
            "after the grace the reader polls HTTP again"
        );
    }

    #[test]
    fn unchanged_updates_do_not_wake_waiters() {
        let mut store = Store::default();
        store.apply(
            snapshot(&["/p"], &[("/p", 200, serde_json::json!({"a":1}))]),
            1,
            None,
        );
        let marker = store.marker("/p");
        store.apply(update("/p", serde_json::json!({"a":1})), 1, None);
        assert_eq!(store.marker("/p"), marker);
        store.apply(update("/p", serde_json::json!({"a":2})), 1, None);
        assert_ne!(store.marker("/p"), marker);
    }
}
