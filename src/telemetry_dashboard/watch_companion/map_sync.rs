//! Phone side of the watch map background (docs/watch-companion.md "Map
//! background"). While the dashboard is connected to a station and a paired
//! watch has the app installed with "Map background" on (the user's setting
//! when signed in, else the default: on), the phone
//! builds a small tile set around the rocket's last fix, the ground station
//! and the RRLS from the station's own tiles (`GET /tiles/{z}/{x}/{y}.jpg`
//! through the phone's tile cache, the same source as the phone map, so it
//! works without internet), keeps it under the size cap and sends the watch
//! only the tiles it does not hold yet.
//!
//! Nothing here talks to a public tile server: the station serves tiles
//! from its offline bundle.
//!
//! The manifest also carries the station's credits (`GET /api/credits`, the
//! list the About page shows), which the watch lists in its settings
//! instead of drawing a credit on the map.
use super::map_tiles::{self, Centre, TileId};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Persisted manifest and what the watch holds (`persist` key).
pub const STORAGE_KEY: &str = "gs26_watch_map_v1";
/// Most keys accepted from one watch report.
pub const MAX_REPORT_KEYS: usize = 1024;
/// A sent tile is not sent again for this long unless the watch reports it
/// missing after the transfer had time to finish.
pub const RESEND_AFTER_MS: i64 = 10 * 60 * 1000;
/// Without a `tiles` report from the watch this long after the manifest
/// went out while the watch app is reachable (open), the phone stops
/// waiting and sends the whole set (a lost report must not keep the watch
/// without tiles).
pub const REPORT_WAIT_MS: i64 = 30 * 1000;
/// After a failed build (station unreachable) wait this long.
pub const RETRY_AFTER_MS: i64 = 60 * 1000;
/// Give up a build after this many consecutive failed tile reads (the
/// station went away); it is retried later.
pub const MAX_CONSECUTIVE_FAILURES: usize = 5;
/// A moving centre (the rocket in flight) rebuilds the set at most this
/// often.
pub const MIN_REBUILD_MS: i64 = 60 * 1000;

/// The tile set as the watch receives it (`type: map`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub v: u32,
    #[serde(rename = "type")]
    pub kind: String,
    /// Content id of `tiles` (changes whenever the set does).
    pub set: String,
    /// `z/x/y`, low zoom first.
    pub tiles: Vec<String>,
    pub attribution: String,
    /// The station's credits (`GET /api/credits`) in the About page's order,
    /// for the watch settings. Filled in when the manifest is sent.
    #[serde(default)]
    pub credits: Vec<Credit>,
    /// Cache cap the watch should keep (the user's size cap).
    pub cap_bytes: u64,
    /// Deepest zoom in the set.
    pub max_zoom: u32,
    pub centres: Vec<Centre>,
    pub built_ms: i64,
    /// Station the tiles came from (not sent to the watch).
    #[serde(default, skip_serializing)]
    pub base: String,
    /// Sizes of the tiles, by key (not sent to the watch).
    #[serde(default, skip_serializing)]
    pub sizes: HashMap<String, u64>,
}

/// One station credit as the watch shows it (name, text, licence, link).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Credit {
    pub name: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
}

/// The station's credits for the watch, in the About page's order (map data
/// first, entries without a name or text skipped); the app adds no names of
/// its own.
pub fn credits_from_station(
    credits: &crate::telemetry_dashboard::version_page::StationCredits,
) -> Vec<Credit> {
    credits
        .ordered()
        .into_iter()
        .map(|c| Credit {
            name: c.name.clone(),
            text: c.text.clone(),
            url: c.url.clone(),
            license: c.license.clone(),
        })
        .collect()
}

/// Content id: FNV-1a over the keys, as 16 hex digits.
pub fn set_id(tiles: &[String]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for key in tiles {
        for b in key.bytes().chain(std::iter::once(b';')) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

/// Centres of the tile set from the snapshot's targets: rocket first (the
/// recovery target), then the ground station, then the RRLS. Demo targets
/// (placed relative to the watch) and predicted positions
/// (`rocket_predicted`, a moving model estimate near the last rocket fix,
/// which is already a centre) are never centres.
pub fn centres_from_targets(targets: &[super::protocol::Target]) -> Vec<Centre> {
    ["rocket", "ground_station", "rrls"]
        .iter()
        .filter_map(|id| targets.iter().find(|t| t.id == *id))
        .filter(|t| t.demo_offset.is_none() && !t.predicted)
        .filter(|t| super::geodesy::LatLon::new(t.lat, t.lon).valid())
        .map(|t| Centre {
            id: t.id.to_string(),
            lat: t.lat,
            lon: t.lon,
        })
        .collect()
}

/// Builds a tile set: plan the coverage, read each tile (`read` returns its
/// bytes or None when the station has none), keep what fits the cap.
/// Returns None when the station could not be read at all.
pub fn build_set(
    centres: &[Centre],
    max_zoom: u32,
    cap_bytes: u64,
    now_ms: i64,
    base: &str,
    mut read: impl FnMut(TileId) -> Result<Option<Vec<u8>>, ()>,
    mut keep: impl FnMut(TileId, &[u8]),
) -> Option<Manifest> {
    let points: Vec<_> = centres
        .iter()
        .map(|c| super::geodesy::LatLon::new(c.lat, c.lon))
        .collect();
    let plan = map_tiles::coverage(
        &points,
        map_tiles::WATCH_LEVELS,
        max_zoom,
        map_tiles::MAX_SET_TILES,
    );
    let mut tiles = Vec::new();
    let mut sizes = HashMap::new();
    let mut total = 0u64;
    let mut failures = 0usize;
    let mut any_read = false;
    for tile in plan {
        match read(tile) {
            Ok(bytes) => {
                failures = 0;
                any_read = true;
                let Some(bytes) = bytes.filter(|b| !b.is_empty()) else {
                    continue;
                };
                // Same rule as `map_tiles::fit_budget`, applied while reading
                // so nothing beyond the cap is fetched twice.
                let size = bytes.len() as u64;
                if total.saturating_add(size) > cap_bytes {
                    continue;
                }
                total += size;
                keep(tile, &bytes);
                sizes.insert(tile.key(), size);
                tiles.push(tile.key());
            }
            Err(()) => {
                failures += 1;
                if failures >= MAX_CONSECUTIVE_FAILURES {
                    return None;
                }
            }
        }
    }
    if tiles.is_empty() && !any_read {
        return None;
    }
    let max_zoom_in_set = tiles
        .iter()
        .filter_map(|k| TileId::parse(k))
        .map(|t| t.z)
        .max()
        .unwrap_or(0);
    Some(Manifest {
        v: super::protocol::PROTOCOL_VERSION,
        kind: "map".into(),
        set: set_id(&tiles),
        tiles,
        attribution: map_tiles::ATTRIBUTION.into(),
        credits: Vec::new(),
        cap_bytes,
        max_zoom: max_zoom_in_set,
        centres: centres.to_vec(),
        built_ms: now_ms,
        base: base.into(),
        sizes,
    })
}

/// How far around each centre the set reaches: the widest level of
/// `WATCH_LEVELS` (the watch cores' `coverageRadiusM`).
pub fn coverage_radius_m() -> f64 {
    map_tiles::WATCH_LEVELS
        .iter()
        .map(|(_, r)| *r)
        .fold(0.0, f64::max)
}

/// "10 km around ground station, rocket": the area a set covers.
pub fn area_text(centres: &[Centre]) -> String {
    let names: Vec<String> = centres.iter().map(|c| c.id.replace('_', " ")).collect();
    format!(
        "{} km around {}",
        (coverage_radius_m() / 1000.0).round() as u64,
        names.join(", ")
    )
}

/// What the map background is doing right now, for the phone's settings
/// and the watch diagnostics line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// Not started: why (no paired watch with the app, map off, …).
    Idle(&'static str),
    /// Reading tiles from the station.
    Building,
    /// The last build could not reach the station; retried every minute.
    Failed,
    /// Running normally.
    Running,
}

/// The phone's status line for the watch map tiles.
pub fn status_line(activity: Activity, state: &SyncState) -> String {
    match (activity, &state.manifest) {
        (Activity::Idle(why), _) => format!("Map tiles not sent: {why}"),
        (Activity::Building, _) => "Preparing map tiles from the station…".to_string(),
        (Activity::Failed, None) => {
            "Station map tiles unavailable; retrying every minute".to_string()
        }
        (Activity::Running, None) => {
            "No map tiles yet (needs a station connection and target positions)".to_string()
        }
        (_, Some(m)) if m.tiles.is_empty() => {
            format!("The station has no map tiles for {}", area_text(&m.centres))
        }
        (_, Some(m)) => {
            let bytes: u64 = m.sizes.values().sum();
            let on_watch = m.tiles.iter().filter(|k| state.have.contains(*k)).count();
            format!(
                "{} tiles ({:.1} MB) cover {}; {} of {} confirmed on the watch",
                m.tiles.len(),
                bytes as f64 / (1024.0 * 1024.0),
                area_text(&m.centres),
                on_watch,
                m.tiles.len()
            )
        }
    }
}

/// Why the phone sends no tiles because of the watch link, from the
/// bridge's current bits (None: the link allows sending). Before the
/// native session has activated, `paired` and `installed` read false
/// without meaning "not paired" or "not installed".
pub fn link_idle_reason(link: super::bridge::LinkState) -> Option<&'static str> {
    if !link.activated {
        Some("the watch session is not active yet")
    } else if !link.paired {
        Some("no paired watch")
    } else if !link.installed {
        Some("the watch app is not installed")
    } else {
        None
    }
}

pub const MAP_OFF: &str = "map background is off";

/// What the phone knows about the watch's tiles. Only the manifest (and the
/// station's zoom) is persisted: what the watch holds is learnt from its
/// own `tiles` report in this run of the phone app, never assumed from an
/// earlier run, because the watch app may have been reinstalled or its
/// cache cleared meanwhile.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SyncState {
    pub manifest: Option<Manifest>,
    /// Tiles the watch reported (plus ones sent since).
    #[serde(skip)]
    pub have: HashSet<String>,
    /// Tiles sent and not yet confirmed, with the send time.
    #[serde(skip)]
    pub in_flight: HashMap<String, i64>,
    /// The watch has reported its tiles since this state was loaded or the
    /// watch app's install state last changed. Until then nothing is sent
    /// but the manifest (which makes the watch report).
    #[serde(skip)]
    pub reported: bool,
    #[serde(default)]
    pub max_zoom: Option<(String, u32)>,
}

impl SyncState {
    /// Should a new set be built now?
    pub fn wants_build(&self, centres: &[Centre], cap_bytes: u64, base: &str, now_ms: i64) -> bool {
        let Some(m) = &self.manifest else {
            return !centres.is_empty();
        };
        if centres.is_empty() {
            return false;
        }
        if m.cap_bytes != cap_bytes || m.base != base {
            return true;
        }
        now_ms.saturating_sub(m.built_ms) >= MIN_REBUILD_MS
            && map_tiles::needs_replan(
                &m.centres,
                centres,
                now_ms.saturating_sub(m.built_ms),
                map_tiles::REPLAN_MOVE_M,
                map_tiles::REPLAN_MAX_AGE_MS,
            )
    }

    /// Adopts a new set. A set rebuilt because the old one aged out resends
    /// everything (the station's tiles may have improved).
    pub fn adopt(&mut self, manifest: Manifest, now_ms: i64) {
        let aged = self
            .manifest
            .as_ref()
            .is_some_and(|m| now_ms.saturating_sub(m.built_ms) > map_tiles::REPLAN_MAX_AGE_MS);
        if aged {
            self.have.clear();
            self.in_flight.clear();
        }
        let keep: HashSet<&String> = manifest.tiles.iter().collect();
        self.in_flight.retain(|k, _| keep.contains(k));
        self.manifest = Some(manifest);
    }

    /// The watch's report replaces what it holds. A report naming no set or
    /// another set (the watch app was reinstalled, its cache cleared, or the
    /// manifest has not arrived) forgets every pending send, so the missing
    /// tiles go out at once; so do tiles the watch reported before and lost
    /// since. Returns true when the watch does not hold the current
    /// manifest (send it again).
    pub fn on_report(&mut self, set: Option<&str>, have: Vec<String>) -> bool {
        let have: HashSet<String> = have
            .into_iter()
            .take(MAX_REPORT_KEYS)
            .filter(|k| TileId::parse(k).is_some())
            .collect();
        let current = self.manifest.as_ref().map(|m| m.set.as_str());
        let other_set = current.is_some() && set != current;
        if other_set {
            self.in_flight.clear();
        } else {
            let lost: HashSet<String> = self.have.difference(&have).cloned().collect();
            self.in_flight
                .retain(|k, _| !have.contains(k) && !lost.contains(k));
        }
        self.have = have;
        self.reported = true;
        other_set
    }

    /// The watch app was installed, reinstalled or removed, or another
    /// watch was paired: nothing is known about its tiles until it reports.
    pub fn forget_watch(&mut self) {
        self.have.clear();
        self.in_flight.clear();
        self.reported = false;
    }

    /// No report arrived `REPORT_WAIT_MS` after the manifest went out while
    /// the watch app was open: send as if it holds nothing.
    pub fn report_overdue(
        &self,
        manifest_sent_ms: Option<i64>,
        reachable: bool,
        now_ms: i64,
    ) -> bool {
        !self.reported
            && reachable
            && manifest_sent_ms.is_some_and(|at| now_ms.saturating_sub(at) >= REPORT_WAIT_MS)
    }

    /// Tiles to send now: in the set, not on the watch (as it last
    /// reported), not sent recently. Nothing before the first report.
    pub fn to_send(&self, now_ms: i64) -> Vec<String> {
        let Some(m) = &self.manifest else {
            return Vec::new();
        };
        if !self.reported {
            return Vec::new();
        }
        map_tiles::manifest_diff(&m.tiles, &self.have)
            .into_iter()
            .filter(|k| {
                self.in_flight
                    .get(*k)
                    .is_none_or(|sent| now_ms.saturating_sub(*sent) >= RESEND_AFTER_MS)
            })
            .cloned()
            .collect()
    }

    pub fn mark_sent(&mut self, keys: &[String], now_ms: i64) {
        for key in keys {
            self.in_flight.insert(key.clone(), now_ms);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod runtime {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    static STATE: Mutex<Option<SyncState>> = Mutex::new(None);
    static LAST_CENTRES: Mutex<Vec<Centre>> = Mutex::new(Vec::new());
    static BUILDING: AtomicBool = AtomicBool::new(false);
    static LAST_FAILURE_MS: Mutex<Option<i64>> = Mutex::new(None);
    /// The manifest JSON last handed to the bridge.
    static SENT_MANIFEST: Mutex<Option<String>> = Mutex::new(None);
    /// The station's credits for the watch, with the station they came from.
    static CREDITS: Mutex<Option<(String, Vec<Credit>)>> = Mutex::new(None);
    /// Last failed `GET /api/credits` (older station or a transient error).
    static CREDITS_FAILURE_MS: Mutex<Option<i64>> = Mutex::new(None);
    /// Why the last round did nothing (None: it ran).
    static IDLE: Mutex<Option<&'static str>> = Mutex::new(None);
    /// When the current manifest was last handed to the bridge.
    static MANIFEST_SENT_MS: Mutex<Option<i64>> = Mutex::new(None);
    /// (paired, installed) at the last round, once the session is active.
    static LAST_WATCH: Mutex<Option<(bool, bool)>> = Mutex::new(None);
    /// A watch report or a link change asks for a round now instead of at
    /// the next 15 s tick.
    static ROUND_REQUESTED: AtomicBool = AtomicBool::new(false);

    /// True once after a watch report asked for a round.
    pub fn take_round_request() -> bool {
        ROUND_REQUESTED.swap(false, Ordering::AcqRel)
    }

    fn forget_sent_manifest() {
        if let Ok(mut sent) = SENT_MANIFEST.lock() {
            *sent = None;
        }
        if let Ok(mut at) = MANIFEST_SENT_MS.lock() {
            *at = None;
        }
    }

    /// Records why the round did nothing; a change is logged, so the phone's
    /// debug log says why the watch got no tiles ("phone sent none yet").
    fn set_idle(why: Option<&'static str>) {
        if let Ok(mut slot) = IDLE.lock() {
            if *slot != why {
                line(&match why {
                    Some(why) => format!("not sending tiles: {why}"),
                    None => "sending tiles again".to_string(),
                });
            }
            *slot = why;
        }
    }

    fn with_state<R>(f: impl FnOnce(&mut SyncState) -> R) -> Option<R> {
        let mut guard = STATE.lock().ok()?;
        let state = guard.get_or_insert_with(|| {
            crate::telemetry_dashboard::persist::get_string(STORAGE_KEY)
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default()
        });
        Some(f(state))
    }

    fn save(state: &SyncState) {
        if let Ok(raw) = serde_json::to_string(state) {
            crate::telemetry_dashboard::persist::set_string(STORAGE_KEY, &raw);
        }
    }

    fn tile_dir() -> std::path::PathBuf {
        std::env::temp_dir().join("gs26-watch-tiles")
    }

    fn tile_path(key: &str) -> std::path::PathBuf {
        tile_dir().join(format!("{}.jpg", key.replace('/', "_")))
    }

    /// Records the targets of the latest live snapshot.
    pub fn note_targets(targets: &[crate::telemetry_dashboard::watch_companion::protocol::Target]) {
        let centres = centres_from_targets(targets);
        if let Ok(mut slot) = LAST_CENTRES.lock() {
            *slot = centres;
        }
    }

    /// A `tiles` report from the watch: what it holds now drives what is
    /// sent. A watch that does not hold the current manifest (reinstalled,
    /// cleared) gets it again, and the missing tiles go out at the next
    /// round, which the report asks for at once.
    pub fn on_report(set: Option<String>, have: Vec<String>) {
        let keys: Vec<String> = have.iter().take(MAX_REPORT_KEYS).cloned().collect();
        let count = keys.len();
        let resend = with_state(|s| s.on_report(set.as_deref(), have)).unwrap_or(false);
        if resend {
            forget_sent_manifest();
        }
        line(&format!(
            "watch reports {count} tiles of set {}{}",
            set.as_deref().unwrap_or("none"),
            if resend { "; resending the set" } else { "" }
        ));
        ROUND_REQUESTED.store(true, Ordering::Release);
        if let Ok(json) = serde_json::to_string(&keys) {
            super::super::bridge::tiles_delivered(&json);
        }
    }

    /// The last `note`, so each state is logged once.
    static NOTE: Mutex<Option<&'static str>> = Mutex::new(None);

    fn note(text: Option<&'static str>) {
        if let Ok(mut slot) = NOTE.lock()
            && *slot != text
        {
            *slot = text;
            if let Some(text) = text {
                line(text);
            }
        }
    }

    fn line(text: &str) {
        let line = format!("[watch] map: {text}");
        crate::debug_log::append(&line);
    }

    /// One round, from the dashboard publisher. Never blocks: tile reads
    /// run on a blocking thread and the result is used on a later round.
    /// `settings` are the effective ones (the default, map on, without a
    /// signed-in user): the watch draws the map with them, so it gets tiles
    /// whether or not its settings are synced to an account.
    pub async fn tick(
        link: super::super::bridge::LinkState,
        settings: &super::super::settings::WatchSettings,
    ) {
        if !super::super::COMPANION_PLATFORM {
            return;
        }
        // A new install (also a reinstall: the bit drops and returns), an
        // uninstall or another paired watch: what the phone knew about the
        // watch's tiles no longer holds.
        if link.activated {
            let watch = (link.paired, link.installed);
            let changed = LAST_WATCH
                .lock()
                .ok()
                .map(|mut last| last.replace(watch).is_some_and(|w| w != watch))
                .unwrap_or(false);
            if changed {
                with_state(|s| s.forget_watch());
                forget_sent_manifest();
                line("watch app install state changed; waiting for its tile report");
            }
        }
        let idle = link_idle_reason(link).or((!settings.map.enabled).then_some(MAP_OFF));
        set_idle(idle);
        if idle.is_some() {
            return;
        }
        let now = crate::telemetry_dashboard::current_wallclock_ms();
        let base = crate::telemetry_dashboard::persisted_base_http_for_native_io();
        let cap = settings.map.cap_bytes();
        let centres = LAST_CENTRES.lock().map(|g| g.clone()).unwrap_or_default();

        // Deepest zoom the station has real tiles for (deeper ones are
        // upscaled from it there and on the watch alike).
        let known_zoom = with_state(|s| s.max_zoom.clone()).flatten();
        let max_zoom = match known_zoom {
            Some((b, z)) if b == base => z,
            _ => {
                #[derive(Deserialize)]
                struct MapConfig {
                    max_native_zoom: u32,
                }
                match crate::telemetry_dashboard::http_get_json::<MapConfig>("/api/map_config")
                    .await
                {
                    Ok(cfg) => {
                        let z = cfg.max_native_zoom.clamp(1, map_tiles::MAX_KEY_ZOOM);
                        with_state(|s| s.max_zoom = Some((base.clone(), z)));
                        z
                    }
                    // Older station or a transient error: plan to z15 (the
                    // station upscales deeper tiles itself) and ask again.
                    Err(_) => map_tiles::WATCH_LEVELS
                        .iter()
                        .map(|(z, _)| *z)
                        .max()
                        .unwrap_or(15),
                }
            }
        };

        // The station's credits (the About page's list), once per station;
        // retried after a failure. The manifest carries them to the watch.
        let known_credits = CREDITS
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .filter(|(b, _)| *b == base);
        let credits = match known_credits {
            Some((_, credits)) => credits,
            None => {
                let failed_recently = CREDITS_FAILURE_MS
                    .lock()
                    .ok()
                    .and_then(|g| *g)
                    .is_some_and(|t| now - t < RETRY_AFTER_MS);
                if failed_recently {
                    Vec::new()
                } else {
                    match crate::telemetry_dashboard::http_get_json::<
                        crate::telemetry_dashboard::version_page::StationCredits,
                    >("/api/credits")
                    .await
                    {
                        Ok(station) => {
                            let credits = credits_from_station(&station);
                            if let Ok(mut slot) = CREDITS.lock() {
                                *slot = Some((base.clone(), credits.clone()));
                            }
                            credits
                        }
                        Err(_) => {
                            if let Ok(mut f) = CREDITS_FAILURE_MS.lock() {
                                *f = Some(now);
                            }
                            Vec::new()
                        }
                    }
                }
            }
        };

        let recently_failed = LAST_FAILURE_MS
            .lock()
            .ok()
            .and_then(|g| *g)
            .is_some_and(|t| now - t < RETRY_AFTER_MS);
        let wants = with_state(|s| s.wants_build(&centres, cap, &base, now)).unwrap_or(false);
        let no_set = with_state(|s| s.manifest.is_none()).unwrap_or(true);
        note(if no_set && centres.is_empty() {
            Some("no tile set yet: no target position to centre it on")
        } else if no_set && recently_failed {
            Some("no tile set yet: the station's tiles could not be read; retrying")
        } else {
            None
        });
        if wants && !recently_failed && !BUILDING.swap(true, Ordering::AcqRel) {
            let centres = centres.clone();
            let base_for_build = base.clone();
            std::thread::Builder::new()
                .name("gs26-watch-map".into())
                .spawn(move || {
                    let _ = std::fs::create_dir_all(tile_dir());
                    let result = build_set(
                        &centres,
                        max_zoom,
                        cap,
                        now,
                        &base_for_build,
                        |t| crate::fetch_station_tile(&base_for_build, t.z, t.x, t.y),
                        |t, bytes| {
                            let _ = std::fs::write(tile_path(&t.key()), bytes);
                        },
                    );
                    match result {
                        Some(manifest) => {
                            line(&format!(
                                "built set {} with {} tiles ({} bytes, cap {cap})",
                                manifest.set,
                                manifest.tiles.len(),
                                manifest.sizes.values().sum::<u64>()
                            ));
                            with_state(|s| {
                                s.adopt(manifest, now);
                                save(s);
                            });
                            if let Ok(mut f) = LAST_FAILURE_MS.lock() {
                                *f = None;
                            }
                        }
                        None => {
                            line("station tiles unavailable; will retry");
                            if let Ok(mut f) = LAST_FAILURE_MS.lock() {
                                *f = Some(now);
                            }
                        }
                    }
                    BUILDING.store(false, Ordering::Release);
                })
                .map_err(|_| BUILDING.store(false, Ordering::Release))
                .ok();
            return;
        }
        if BUILDING.load(Ordering::Acquire) {
            return;
        }

        // Hand the current set and the missing tiles to the bridge.
        let sent_at = MANIFEST_SENT_MS.lock().ok().and_then(|g| *g);
        let Some((manifest, send)) = with_state(|s| {
            if s.report_overdue(sent_at, link.reachable, now) {
                line("no tile report from the open watch app; sending the whole set");
                s.on_report(None, Vec::new());
            }
            let send = s.to_send(now);
            (s.manifest.clone(), send)
        }) else {
            return;
        };
        let Some(mut manifest) = manifest else { return };
        manifest.credits = credits;
        if let Ok(json) = serde_json::to_string(&manifest) {
            let mut sent = SENT_MANIFEST.lock().ok();
            if let Some(slot) = sent.as_deref_mut()
                && slot.as_deref() != Some(json.as_str())
            {
                super::super::bridge::send_map(&json);
                *slot = Some(json);
                if let Ok(mut at) = MANIFEST_SENT_MS.lock() {
                    *at = Some(now);
                }
                line(&format!(
                    "sent the manifest of set {} ({} tiles)",
                    manifest.set,
                    manifest.tiles.len()
                ));
                prune_files(&manifest);
            }
        }
        let mut delivered = Vec::new();
        for key in send {
            let path = tile_path(&key);
            if !path.is_file() {
                // Temporary files can be purged while the app is closed.
                let Some(t) = TileId::parse(&key) else {
                    continue;
                };
                match crate::fetch_station_tile(&base, t.z, t.x, t.y) {
                    Ok(Some(bytes)) if !bytes.is_empty() => {
                        let _ = std::fs::write(&path, &bytes);
                    }
                    _ => continue,
                }
            }
            if let Some(p) = path.to_str() {
                super::super::bridge::send_tile(&key, p, &manifest.set);
                delivered.push(key);
            }
        }
        if !delivered.is_empty() {
            line(&format!(
                "sent {} tiles of set {}",
                delivered.len(),
                manifest.set
            ));
            with_state(|s| {
                s.mark_sent(&delivered, now);
                save(s);
            });
        }
    }

    /// Removes temporary tile files outside the current set.
    fn prune_files(manifest: &Manifest) {
        let keep: HashSet<String> = manifest
            .tiles
            .iter()
            .map(|k| format!("{}.jpg", k.replace('/', "_")))
            .collect();
        if let Ok(entries) = std::fs::read_dir(tile_dir()) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !keep.contains(&name) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }

    /// Settings line for the map background (also on the Maintenance
    /// watch diagnostics, which show without a signed-in user).
    pub fn status_text() -> String {
        // The link part from the bridge's current bits, not from the last
        // round (up to 15 s old): the line is logged on every bit change, and
        // must not say "not installed" next to bits that say installed.
        let stored = IDLE.lock().ok().and_then(|g| *g);
        let idle = link_idle_reason(super::super::bridge::link_state())
            .or(stored.filter(|why| *why == MAP_OFF));
        let activity = if let Some(why) = idle {
            Activity::Idle(why)
        } else if BUILDING.load(Ordering::Acquire) {
            Activity::Building
        } else if LAST_FAILURE_MS.lock().ok().and_then(|g| *g).is_some() {
            Activity::Failed
        } else {
            Activity::Running
        };
        with_state(|s| status_line(activity, s)).unwrap_or_default()
    }
}

#[cfg(target_arch = "wasm32")]
mod runtime {
    pub fn note_targets(_targets: &[super::super::protocol::Target]) {}
    pub fn on_report(_set: Option<String>, _have: Vec<String>) {}
    pub fn take_round_request() -> bool {
        false
    }
    pub async fn tick(
        _link: super::super::bridge::LinkState,
        _settings: &super::super::settings::WatchSettings,
    ) {
    }
    pub fn status_text() -> String {
        String::new()
    }
}

pub use runtime::{note_targets, on_report, status_text, take_round_request, tick};

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Vec<Centre> {
        vec![
            Centre {
                id: "rocket".into(),
                lat: 32.9903,
                lon: -106.9750,
            },
            Centre {
                id: "ground_station".into(),
                lat: 32.9411,
                lon: -106.9192,
            },
        ]
    }

    #[test]
    fn a_set_stays_under_the_cap_and_skips_missing_tiles() {
        let mut kept = Vec::new();
        let m = build_set(
            &site(),
            17,
            40_000,
            1_000,
            "https://gs.local:3000",
            |t| {
                Ok(if t.z == 12 {
                    None
                } else {
                    Some(vec![0u8; 3_000 + (t.x as usize % 5) * 100])
                })
            },
            |t, _| kept.push(t),
        )
        .unwrap();
        let total: u64 = m.sizes.values().sum();
        assert!(total <= 40_000, "{total}");
        assert!(m.tiles.iter().all(|k| !k.starts_with("12/")));
        assert_eq!(kept.len(), m.tiles.len());
        assert!(m.tiles[0].starts_with("11/"), "low zoom first");
        assert_eq!(m.set, set_id(&m.tiles));
        assert_eq!(m.kind, "map");
        // Phone-only fields stay off the wire.
        let wire = serde_json::to_value(&m).unwrap();
        assert!(wire.get("base").is_none() && wire.get("sizes").is_none());
        assert_eq!(wire["type"], "map");
        assert_eq!(wire["attribution"], map_tiles::ATTRIBUTION);
        assert_eq!(wire["credits"], serde_json::json!([]));
    }

    #[test]
    fn the_watch_gets_the_station_credits_in_the_about_page_order() {
        let station: crate::telemetry_dashboard::version_page::StationCredits =
            crate::backend_contract::decode("credits/station");
        let credits = credits_from_station(&station);
        let about: Vec<_> = station.ordered().iter().map(|c| c.text.clone()).collect();
        assert_eq!(
            credits.iter().map(|c| c.text.clone()).collect::<Vec<_>>(),
            about
        );
        assert!(credits[0].url.is_some() && credits[0].license.is_some());
        let mut m = build_set(
            &site(),
            11,
            1 << 20,
            0,
            "b",
            |_| Ok(Some(vec![1])),
            |_, _| {},
        )
        .unwrap();
        m.credits = credits.clone();
        let wire = serde_json::to_value(&m).unwrap();
        assert_eq!(wire["credits"][0]["text"], credits[0].text.as_str());
        let back: Manifest = serde_json::from_value(wire).unwrap();
        assert_eq!(back.credits, credits);
        // Older persisted manifests without credits still load.
        let mut old = serde_json::to_value(&m).unwrap();
        old.as_object_mut().unwrap().remove("credits");
        assert!(
            serde_json::from_value::<Manifest>(old)
                .unwrap()
                .credits
                .is_empty()
        );
    }

    #[test]
    fn an_unreachable_station_builds_nothing() {
        let m = build_set(&site(), 17, 1 << 20, 0, "b", |_| Err(()), |_, _| {});
        assert!(m.is_none());
    }

    #[test]
    fn only_missing_tiles_are_sent_and_reports_replace_the_watch_state() {
        let mut s = SyncState::default();
        assert!(s.wants_build(&site(), 1 << 20, "b", 0));
        assert!(!s.wants_build(&[], 1 << 20, "b", 0));
        let m = build_set(
            &site(),
            13,
            1 << 20,
            0,
            "b",
            |_| Ok(Some(vec![1; 100])),
            |_, _| {},
        )
        .unwrap();
        let all = m.tiles.clone();
        s.adopt(m, 0);
        assert!(!s.wants_build(&site(), 1 << 20, "b", 1_000));
        assert!(s.wants_build(&site(), 2 << 20, "b", 1_000), "cap changed");
        assert!(
            s.wants_build(&site(), 1 << 20, "other", 1_000),
            "station changed"
        );
        // Nothing but the manifest before the watch said what it holds.
        assert!(s.to_send(0).is_empty());
        let set = s.manifest.as_ref().unwrap().set.clone();
        assert!(s.on_report(None, Vec::new()), "no set: resend the manifest");
        assert_eq!(s.to_send(0), all);
        s.mark_sent(&all, 0);
        assert!(s.to_send(1_000).is_empty(), "in flight");
        // The watch got all but the last tile; it is resent only after the
        // transfer had time to finish.
        assert!(!s.on_report(Some(&set), all[..all.len() - 1].to_vec()));
        assert!(s.to_send(1_000).is_empty());
        assert_eq!(
            s.to_send(RESEND_AFTER_MS),
            vec![all.last().unwrap().clone()]
        );
        // Bad keys in a report are ignored.
        s.on_report(Some(&set), vec!["nope".into(), all[0].clone()]);
        assert_eq!(s.have.len(), 1);
    }

    fn full_set() -> Manifest {
        build_set(
            &site(),
            13,
            1 << 20,
            0,
            "b",
            |_| Ok(Some(vec![1; 100])),
            |_, _| {},
        )
        .unwrap()
    }

    /// The set the watch confirmed, then the watch app is reinstalled (its
    /// cache is empty): what was sent or confirmed before must not hold
    /// anything back.
    #[test]
    fn a_reinstalled_watch_gets_the_whole_set_again() {
        let mut s = SyncState::default();
        let m = full_set();
        s.adopt(m.clone(), 0);
        s.on_report(Some(&m.set), Vec::new());
        s.mark_sent(&m.tiles, 0);
        s.on_report(Some(&m.set), m.tiles.clone());
        assert!(s.to_send(1_000).is_empty(), "all on the watch");
        // Reinstalled: the new app has no manifest and no tiles.
        assert!(s.on_report(None, Vec::new()), "manifest again");
        assert_eq!(s.to_send(1_000), m.tiles, "at once, not after 10 min");
        // Same with the install bit seen dropping: nothing until it reports.
        s.mark_sent(&m.tiles, 1_000);
        s.forget_watch();
        assert!(s.to_send(2_000).is_empty());
        assert!(s.on_report(None, Vec::new()));
        assert_eq!(s.to_send(2_000), m.tiles);
    }

    #[test]
    fn a_report_of_another_set_or_fewer_tiles_resends() {
        let mut s = SyncState::default();
        let m = full_set();
        s.adopt(m.clone(), 0);
        assert!(s.on_report(Some("0123456789abcdef"), m.tiles[..3].to_vec()));
        assert_eq!(s.to_send(0).len(), m.tiles.len() - 3);
        s.mark_sent(&m.tiles, 0);
        // Another set while tiles are in flight: resend what is missing now.
        assert!(s.on_report(Some("0123456789abcdef"), m.tiles[..3].to_vec()));
        assert_eq!(s.to_send(1).len(), m.tiles.len() - 3);
        // The current set with everything, then the cache cleared: the lost
        // tiles go out at once.
        s.mark_sent(&m.tiles, 1);
        assert!(!s.on_report(Some(&m.set), m.tiles.clone()));
        assert!(s.to_send(2).is_empty());
        assert!(!s.on_report(Some(&m.set), m.tiles[..1].to_vec()));
        assert_eq!(s.to_send(2), m.tiles[1..].to_vec());
    }

    #[test]
    fn the_watch_state_is_not_persisted_and_a_lost_report_times_out() {
        let mut s = SyncState::default();
        let m = full_set();
        s.adopt(m.clone(), 0);
        s.on_report(Some(&m.set), m.tiles.clone());
        // A later run of the phone app (or the app updated) loads only the
        // manifest: the watch may have been reinstalled meanwhile.
        let loaded: SyncState = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(loaded.manifest.as_ref().unwrap().set, m.set);
        assert!(loaded.have.is_empty() && !loaded.reported);
        assert!(loaded.to_send(0).is_empty());
        // No report while the watch app is open: stop waiting.
        assert!(!loaded.report_overdue(None, true, REPORT_WAIT_MS));
        assert!(!loaded.report_overdue(Some(0), true, REPORT_WAIT_MS - 1));
        assert!(!loaded.report_overdue(Some(0), false, REPORT_WAIT_MS));
        assert!(loaded.report_overdue(Some(0), true, REPORT_WAIT_MS));
        assert!(!s.report_overdue(Some(0), true, REPORT_WAIT_MS), "reported");
    }

    #[test]
    fn the_link_reason_follows_the_current_bits() {
        use super::super::bridge::LinkState;
        // Before activation iOS reads paired/installed as false: that is
        // not "not installed".
        assert_eq!(
            link_idle_reason(LinkState::from_bits(1)),
            Some("the watch session is not active yet")
        );
        assert_eq!(
            link_idle_reason(LinkState::from_bits(1 | 16)),
            Some("no paired watch")
        );
        assert_eq!(
            link_idle_reason(LinkState::from_bits(1 | 2 | 16)),
            Some("the watch app is not installed")
        );
        assert_eq!(link_idle_reason(LinkState::from_bits(0x1f)), None);
        assert_eq!(link_idle_reason(LinkState::from_bits(0x17)), None);
    }

    #[test]
    fn moving_the_rocket_far_rebuilds_and_ageing_resends_everything() {
        let mut s = SyncState::default();
        let m = build_set(
            &site(),
            13,
            1 << 20,
            0,
            "b",
            |_| Ok(Some(vec![1; 100])),
            |_, _| {},
        )
        .unwrap();
        s.adopt(m.clone(), 0);
        s.on_report(Some(&m.set), m.tiles.clone());
        let mut landed = site();
        landed[0].lat += 0.05;
        assert!(
            !s.wants_build(&landed, 1 << 20, "b", 10),
            "at most once a minute"
        );
        assert!(s.wants_build(&landed, 1 << 20, "b", MIN_REBUILD_MS));
        let later = map_tiles::REPLAN_MAX_AGE_MS + 1;
        assert!(s.wants_build(&site(), 1 << 20, "b", later));
        s.adopt(m.clone(), later);
        assert!(s.have.is_empty());
        assert_eq!(s.to_send(later), m.tiles);
    }

    #[test]
    fn the_status_line_says_what_the_watch_gets() {
        let mut s = SyncState::default();
        assert_eq!(
            status_line(Activity::Idle("map background is off"), &s),
            "Map tiles not sent: map background is off"
        );
        assert!(status_line(Activity::Running, &s).starts_with("No map tiles yet"));
        assert!(status_line(Activity::Failed, &s).contains("unavailable"));
        let empty = build_set(&site(), 13, 1 << 20, 0, "b", |_| Ok(None), |_, _| {}).unwrap();
        s.adopt(empty, 0);
        assert_eq!(
            status_line(Activity::Running, &s),
            "The station has no map tiles for 10 km around rocket, ground station"
        );
        let m = build_set(
            &site(),
            13,
            1 << 20,
            0,
            "b",
            |_| Ok(Some(vec![1; 100])),
            |_, _| {},
        )
        .unwrap();
        let n = m.tiles.len();
        s.adopt(m.clone(), 0);
        s.on_report(Some(&m.set), m.tiles[..2].to_vec());
        assert_eq!(
            status_line(Activity::Running, &s),
            format!(
                "{n} tiles (0.0 MB) cover 10 km around rocket, ground station; 2 of {n} confirmed on the watch"
            )
        );
        assert!(status_line(Activity::Building, &s).starts_with("Preparing"));
    }

    #[test]
    fn the_coverage_radius_matches_the_watch_cores() {
        let raw = include_str!("../../../watch/test-vectors.json");
        let v: serde_json::Value = serde_json::from_str(raw).unwrap();
        // The watch cores say "tiles cover 10 km around …"; the plan's
        // widest level must stay 10 km.
        assert_eq!(coverage_radius_m(), 10_000.0);
        let hint = v["map_tiles"]["tile_status"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["hint"].as_str())
            .find(|h| h.starts_with("No map tiles here · tiles cover"))
            .unwrap()
            .to_string();
        assert!(hint.ends_with(&area_text(&[Centre {
            id: "ground_station".into(),
            lat: 0.0,
            lon: 0.0,
        }])));
    }

    #[test]
    fn centres_come_from_live_targets_in_priority_order() {
        use super::super::protocol::{DemoOffset, Target};
        let t = |id: &'static str, lat: f64, demo: bool| Target {
            id,
            label: id.into(),
            lat,
            lon: -106.9,
            alt_m: None,
            age_ms: 0,
            stale: false,
            source: String::new(),
            fallback: false,
            predicted: false,
            demo_offset: demo.then_some(DemoOffset {
                north_m: 1.0,
                east_m: 1.0,
            }),
            heading_deg: None,
            heading_source: None,
        };
        let centres = centres_from_targets(&[
            t("rrls", 32.9, false),
            t("ground_station", 32.8, false),
            t("rocket", 99.0, false),
        ]);
        assert_eq!(
            centres.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            vec!["ground_station", "rrls"]
        );
        assert!(centres_from_targets(&[t("rocket", 32.9, true)]).is_empty());
        let predicted = Target {
            predicted: true,
            ..t("rocket_predicted", 32.95, false)
        };
        assert_eq!(
            centres_from_targets(&[predicted, t("rocket", 32.9, false)])
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["rocket"]
        );
    }
}
