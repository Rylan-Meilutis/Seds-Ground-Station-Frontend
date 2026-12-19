//! The 3D map's station replies kept by the app: the heightmaps (`GET /api/terrain/heightmap`)
//! and buildings (`GET /api/buildings`) of each ground the view has shown, so panning away and
//! back (the view asks for a ground it built before, map-3d.js `chooseTerrainCentre`) asks the
//! station for nothing.
//!
//! - In memory, every platform: least recently used first out, bounded by the replies' JSON size
//!   ([`MEMORY_BYTES_LOW_POWER`] on phones, [`MEMORY_BYTES`] elsewhere).
//! - On disk, the native apps (iOS, Android, desktop): next to the map tiles in the platform's
//!   cache directory (`native_storage::tile_cache_root()/terrain-3d/<station>/`), so a restart or a
//!   flight without the station still has them; at most [`DISK_FILES`] replies and
//!   [`DISK_BYTES`] per station, oldest out. The About page's tile cache size counts them and
//!   "Clear map tile cache" removes them.
//! - In the web build, the app's own tile store (static/ground_map/01_tile_cache.js
//!   `gs26TerrainReplyCache`: IndexedDB, least recently used first out within the storage
//!   budget, emptied with the map tile cache), so a reload of the page still has them.
//!
//! The app never relies on HTTP caching: whatever headers the station sends (none, or
//! `no-store`), a kept reply is not asked for again.
//!
//! Keys are the station's address, its data version ([`station_data_version`], from `GET
//! /api/terrain/status`: the station sends no ETag or Last-Modified, so a station that downloads
//! new data is told apart by its DEM, imagery and buildings counts) and the request path. A failed
//! request is never kept.
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex};

pub(crate) const MEMORY_BYTES: usize = 24 * 1024 * 1024;
pub(crate) const MEMORY_BYTES_LOW_POWER: usize = 8 * 1024 * 1024;
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) const DISK_FILES: usize = 96;
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) const DISK_BYTES: u64 = 64 * 1024 * 1024;

/// The station's data version for cache keys (map-3d.js `stationDataVersion` reads the same
/// fields): its DEM tile counts per zoom, imagery and buildings counts, and a `data_version` if
/// a station ever sends one. Empty without a status.
pub(crate) fn station_data_version(status: &Value) -> String {
    if !status.is_object() {
        return String::new();
    }
    let text = |v: &Value| match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let zooms = status["dem"]["zooms"]
        .as_array()
        .map(|zs| {
            zs.iter()
                .map(|z| format!("{}:{}", text(&z["z"]), text(&z["tiles"])))
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default();
    let parts = [
        text(&status["data_version"]),
        text(&status["dem"]["tiles"]),
        text(&status["dem"]["max_zoom"]),
        zooms,
        text(&status["imagery"]["max_zoom"]),
        text(&status["imagery"]["tiles"]),
        text(&status["imagery"]["available"]),
        text(&status["buildings"]["tiles"]),
        text(&status["buildings"]["buildings"]),
    ];
    if parts.iter().all(String::is_empty) {
        return String::new();
    }
    hex(&parts.join("|"))[..16].to_string()
}

fn hex(text: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A byte-bounded least-recently-used map of JSON replies.
pub(crate) struct JsonLru {
    entries: VecDeque<(String, Value, usize)>,
    bytes: usize,
    pub(crate) max_bytes: usize,
}

impl JsonLru {
    pub(crate) const fn new(max_bytes: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
            max_bytes,
        }
    }
    pub(crate) fn get(&mut self, key: &str) -> Option<Value> {
        let at = self.entries.iter().position(|(k, _, _)| k == key)?;
        let entry = self.entries.remove(at)?;
        let value = entry.1.clone();
        self.entries.push_back(entry);
        Some(value)
    }
    pub(crate) fn insert(&mut self, key: String, value: Value, cost: usize) {
        if cost > self.max_bytes {
            return;
        }
        if let Some(at) = self.entries.iter().position(|(k, _, _)| *k == key)
            && let Some((_, _, old)) = self.entries.remove(at)
        {
            self.bytes -= old;
        }
        self.entries.push_back((key, value, cost));
        self.bytes += cost;
        while self.bytes > self.max_bytes {
            match self.entries.pop_front() {
                Some((_, _, c)) => self.bytes -= c,
                None => break,
            }
        }
    }
    #[cfg(test)]
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

static MEMORY: LazyLock<Mutex<JsonLru>> = LazyLock::new(|| Mutex::new(JsonLru::new(MEMORY_BYTES)));

/// The cache key of one reply.
pub(crate) fn cache_key(base: &str, version: &str, path: &str) -> String {
    format!("{base}|{version}|{path}")
}

/// A kept reply, from memory, else (native) from disk.
pub(crate) fn lookup(base: &str, version: &str, path: &str, low_power: bool) -> Option<Value> {
    let key = cache_key(base, version, path);
    if let Ok(mut memory) = MEMORY.lock() {
        memory.max_bytes = if low_power {
            MEMORY_BYTES_LOW_POWER
        } else {
            MEMORY_BYTES
        };
        if let Some(value) = memory.get(&key) {
            return Some(value);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some((value, cost)) = disk::read(base, &key) {
        if let Ok(mut memory) = MEMORY.lock() {
            memory.insert(key, value.clone(), cost);
        }
        return Some(value);
    }
    None
}

/// Keeps a reply in memory and on disk (native) or in the tile store (web).
pub(crate) fn store(base: &str, version: &str, path: &str, value: &Value) {
    let key = cache_key(base, version, path);
    let text = value.to_string();
    #[cfg(not(target_arch = "wasm32"))]
    disk::write(base, &key, &text);
    #[cfg(target_arch = "wasm32")]
    web::write(&key, &text);
    if let Ok(mut memory) = MEMORY.lock() {
        memory.insert(key, value.clone(), text.len());
    }
}

/// `GET path` (JSON) through the cache: a kept reply, else the station's (kept when it answers).
pub(crate) async fn get_json(path: &str, version: &str, low_power: bool) -> Result<Value, String> {
    let base = super::UrlConfig::base_http();
    let value = if let Some(value) = cached_json(&base, version, path, low_power).await {
        value
    } else {
        let value = super::http_get_json::<Value>(path).await?;
        store(&base, version, path, &value);
        value
    };
    super::super::replay::workspace::terrain::remember_cached_ground(&base, version, path, &value)
        .await;
    Ok(value)
}

/// Read this station's own map cache, including the web persistent store.
pub(crate) async fn cached_json(
    base: &str,
    version: &str,
    path: &str,
    low_power: bool,
) -> Option<Value> {
    if let Some(value) = lookup(base, version, path, low_power) {
        return Some(value);
    }
    #[cfg(target_arch = "wasm32")]
    if let Some((value, cost)) = web::read(&cache_key(base, version, path)).await {
        if let Ok(mut memory) = MEMORY.lock() {
            memory.insert(cache_key(base, version, path), value.clone(), cost);
        }
        return Some(value);
    }
    None
}

/// Forgets the replies kept in memory ("Clear map tile cache"; the disk and web stores are
/// emptied with the tiles).
pub(crate) fn clear_memory() {
    if let Ok(mut memory) = MEMORY.lock() {
        memory.entries.clear();
        memory.bytes = 0;
    }
}

/// Tests that keep replies and read them back hold this exclusively; "Clear
/// map tile cache" (which other tests reach by changing the station URL)
/// takes it shared, so it waits instead of emptying the memory and disk
/// stores between a test's store and its lookup. Poison-tolerant.
#[cfg(test)]
static TEST_LOCK: std::sync::RwLock<()> = std::sync::RwLock::new(());

#[cfg(test)]
pub(crate) fn test_guard() -> std::sync::RwLockWriteGuard<'static, ()> {
    TEST_LOCK
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Held by "Clear map tile cache" for its duration (see [`test_guard`]).
#[cfg(test)]
pub(crate) fn shared_test_guard() -> std::sync::RwLockReadGuard<'static, ()> {
    TEST_LOCK
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The web build's persistent copy, in the app's tile store (`window.gs26TerrainReplyCache`).
#[cfg(target_arch = "wasm32")]
mod web {
    use serde_json::Value;

    pub(super) async fn read(key: &str) -> Option<(Value, usize)> {
        let key = serde_json::to_string(key).ok()?;
        let script = format!(
            "const c=window.gs26TerrainReplyCache;try{{return c?await c.get({key}):null;}}catch(e){{return null;}}"
        );
        let text = dioxus::document::eval(&script)
            .join::<Option<String>>()
            .await
            .ok()??;
        let value = serde_json::from_str(&text).ok()?;
        Some((value, text.len()))
    }

    pub(super) fn write(key: &str, text: &str) {
        let (Ok(key), Ok(text)) = (serde_json::to_string(key), serde_json::to_string(text)) else {
            return;
        };
        super::super::js_eval(&format!(
            "try{{window.gs26TerrainReplyCache&&window.gs26TerrainReplyCache.put({key},{text});}}catch(e){{}}"
        ));
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod disk {
    use super::{DISK_BYTES, DISK_FILES, hex};
    use serde_json::Value;
    use std::path::PathBuf;

    fn dir(base: &str) -> PathBuf {
        crate::native_storage::tile_cache_root()
            .join("terrain-3d")
            .join(&hex(base)[..16])
    }

    fn file(base: &str, key: &str) -> PathBuf {
        dir(base).join(format!("{}.json", &hex(key)[..32]))
    }

    pub(super) fn read(base: &str, key: &str) -> Option<(Value, usize)> {
        let text = std::fs::read_to_string(file(base, key)).ok()?;
        let value = serde_json::from_str(&text).ok()?;
        Some((value, text.len()))
    }

    pub(super) fn write(base: &str, key: &str, text: &str) {
        let dir = dir(base);
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let path = file(base, key);
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, text).is_err() || std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return;
        }
        prune(&dir);
    }

    /// Oldest files out until at most DISK_FILES and DISK_BYTES remain.
    pub(super) fn prune(dir: &std::path::Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len(), e.path()))
            })
            .collect();
        files.sort_by_key(|(at, _, _)| std::cmp::Reverse(*at));
        let mut bytes = 0u64;
        for (i, (_, len, path)) in files.into_iter().enumerate() {
            bytes += len;
            if i >= DISK_FILES || bytes > DISK_BYTES {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lru_is_bounded_by_bytes_and_keeps_the_recently_used() {
        let mut lru = JsonLru::new(100);
        lru.insert("a".into(), Value::from(1), 40);
        lru.insert("b".into(), Value::from(2), 40);
        assert_eq!(
            lru.get("a"),
            Some(Value::from(1)),
            "a is now the most recent"
        );
        lru.insert("c".into(), Value::from(3), 40);
        assert_eq!(lru.get("b"), None, "the least recently used went first");
        assert!(lru.get("a").is_some() && lru.get("c").is_some());
        assert_eq!((lru.len(), lru.bytes()), (2, 80));
        lru.insert("huge".into(), Value::Null, 101);
        assert_eq!(lru.len(), 2, "a reply over the whole budget is not kept");
        lru.insert("a".into(), Value::from(9), 10);
        assert_eq!((lru.get("a"), lru.bytes()), (Some(Value::from(9)), 50));
    }

    #[test]
    fn the_data_version_changes_when_the_station_downloads_new_data() {
        let status = serde_json::json!({
            "dem": {"tiles": 1186, "max_zoom": 13, "zooms": [{"z": 12, "tiles": 56}, {"z": 13, "tiles": 177}]},
            "imagery": {"available": true, "max_zoom": 17},
            "buildings": {"tiles": 1108, "buildings": 100897},
            "check": {"lat_deg": 1.0}
        });
        let v = station_data_version(&status);
        assert_eq!(v.len(), 16);
        let mut same = status.clone();
        same["check"]["lat_deg"] = Value::from(2.0);
        assert_eq!(
            station_data_version(&same),
            v,
            "where it checked is not data"
        );
        let mut more = status.clone();
        more["dem"]["zooms"][1]["tiles"] = Value::from(180);
        assert_ne!(station_data_version(&more), v, "new DEM tiles");
        let mut buildings = status.clone();
        buildings["buildings"]["buildings"] = Value::from(100900);
        assert_ne!(station_data_version(&buildings), v, "new buildings");
        let mut sent = status.clone();
        sent["data_version"] = Value::from("2026-12-01T10:00Z");
        assert_ne!(
            station_data_version(&sent),
            v,
            "a station's own version wins"
        );
        assert_eq!(station_data_version(&Value::Null), "");
    }

    #[test]
    fn clearing_forgets_the_replies_in_memory() {
        let _guard = test_guard();
        let base = "http://clear-test.invalid:3000";
        store(base, "v1", "/api/buildings?lat=2", &Value::from(5));
        clear_memory();
        assert_eq!(MEMORY.lock().unwrap().bytes, 0);
    }

    #[test]
    fn replies_are_kept_on_disk_per_station_and_version_and_pruned() {
        let _guard = test_guard();
        let base = "http://cache-test.invalid:3000";
        let doc = serde_json::json!({"available": true, "values": "AAAA"});
        store(base, "v1", "/api/terrain/heightmap?lat=1", &doc);
        // A fresh process (empty memory) still finds it on disk.
        MEMORY.lock().unwrap().entries.clear();
        MEMORY.lock().unwrap().bytes = 0;
        assert_eq!(
            lookup(base, "v1", "/api/terrain/heightmap?lat=1", false),
            Some(doc.clone())
        );
        assert_eq!(
            lookup(base, "v2", "/api/terrain/heightmap?lat=1", false),
            None,
            "another data version is another key"
        );
        assert_eq!(
            lookup(
                "http://other.invalid",
                "v1",
                "/api/terrain/heightmap?lat=1",
                false
            ),
            None
        );
        for i in 0..DISK_FILES + 5 {
            disk::write(base, &format!("k{i}"), "{}");
        }
        let count = std::fs::read_dir(
            crate::native_storage::tile_cache_root()
                .join("terrain-3d")
                .join(&hex(base)[..16]),
        )
        .unwrap()
        .count();
        assert!(count <= DISK_FILES, "{count} files kept");
    }
}
