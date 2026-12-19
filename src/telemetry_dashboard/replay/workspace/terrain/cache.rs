//! C13 owns all imagery and JSON bytes. This bounded index records the centres and
//! versions of DEM replies it cached so a later replay can find covering terrain.
use crate::telemetry_dashboard::{map::terrain_cache, map_3d};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const GROUND_INDEX: &str = "replay-ground-coverage-v1";
const MAX_AREAS: usize = 96; // matches the station cache's maximum file count

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReplayTerrainCache {
    base: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub(super) struct Ground {
    lat: f64,
    lon: f64,
    version: String,
    path: String,
}

impl Ground {
    fn from_reply(version: &str, path: &str, doc: &Value) -> Option<Self> {
        if doc["available"] != true
            || doc["format"] != "gs26.heightmap"
            || doc["extent_m"].as_f64()? != 12_000.0
        {
            return None;
        }
        // Cache keys use the requested centre; the returned centre may be rounded.
        let query = path.strip_prefix("/api/terrain/heightmap?lat=")?;
        let (lat, rest) = query.split_once("&lon=")?;
        let (lon, rest) = rest.split_once('&')?;
        let (lat, lon) = (lat.parse().ok()?, lon.parse().ok()?);
        if rest != "extent_m=12000&size=129" || !valid_fix(lat, lon) {
            return None;
        }
        Some(Self {
            lat,
            lon,
            path: path.to_owned(),
            version: version.to_owned(),
        })
    }

    pub(super) fn centre(&self) -> [f64; 2] {
        [self.lat, self.lon]
    }

    pub(super) fn distance(&self, lat: f64, lon: f64) -> Option<f64> {
        let north = (lat - self.lat) * 111_195.0;
        let east = ((lon - self.lon + 180.0).rem_euclid(360.0) - 180.0)
            * 111_195.0
            * self.lat.to_radians().cos();
        (east.abs() <= 6_000.0 && north.abs() <= 6_000.0).then_some(east.hypot(north))
    }
}

fn valid_fix(lat: f64, lon: f64) -> bool {
    (-85.05113..=85.05113).contains(&lat) && (-180.0..=180.0).contains(&lon)
}

async fn areas(base: &str) -> Vec<Ground> {
    terrain_cache::cached_json(base, "", GROUND_INDEX, false)
        .await
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

/// Called only by the ordinary C13 map when it consumes an actual cached or newly
/// acquired DEM. Raster bytes, buildings, and private recordings never enter the index.
pub(crate) async fn remember_cached_ground(base: &str, version: &str, path: &str, doc: &Value) {
    let Some(ground) = Ground::from_reply(version, path, doc) else {
        return;
    };
    let existing = areas(base).await;
    // Concurrent persistent reads can finish in either order. Prefer the in-memory
    // index again before merging, so neither centre overwrites its neighbour.
    let mut index = terrain_cache::lookup(base, "", GROUND_INDEX, false)
        .and_then(|v| serde_json::from_value::<Vec<Ground>>(v).ok())
        .unwrap_or(existing);
    if index.last() == Some(&ground) {
        return;
    }
    index.retain(|old| old.path != ground.path && old.version == version);
    index.push(ground);
    if index.len() > MAX_AREAS {
        index.drain(..index.len() - MAX_AREAS);
    }
    if let Ok(index) = serde_json::to_value(&index) {
        terrain_cache::store(base, "", GROUND_INDEX, &index);
    }
}

impl ReplayTerrainCache {
    /// The HTTP base of the selected recording owner, exactly as passed to C13.
    pub(crate) fn station(station_base: String) -> Self {
        Self {
            base: station_base.trim_end_matches('/').to_owned(),
        }
    }

    pub(super) fn base(&self) -> &str {
        &self.base
    }

    pub(super) async fn coverage(&self) -> Vec<Ground> {
        areas(&self.base)
            .await
            .into_iter()
            .rev()
            .filter(|area| valid_fix(area.lat, area.lon))
            .take(MAX_AREAS)
            .collect()
    }

    pub(super) async fn read_area(&self, ground: &Ground) -> Option<Value> {
        let dem =
            terrain_cache::cached_json(&self.base, &ground.version, &ground.path, false).await?;
        Ground::from_reply(&ground.version, &ground.path, &dem)?;
        for low_power in [false, true] {
            let path = map_3d::buildings_path(ground.lat, ground.lon, low_power);
            let Some(buildings) =
                terrain_cache::cached_json(&self.base, &ground.version, &path, low_power).await
            else {
                continue;
            };
            if buildings["available"] != true
                || buildings["tiles"].as_array().is_none_or(Vec::is_empty)
            {
                continue;
            }
            let near_path = map_3d::near_heightmap_path(ground.lat, ground.lon, low_power);
            let near =
                terrain_cache::cached_json(&self.base, &ground.version, &near_path, low_power)
                    .await;
            return Some(
                serde_json::json!({"terrain":dem,"terrain_near":near,"buildings":buildings}),
            );
        }
        None
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    async fn ground(&self, lat: f64, lon: f64) -> Option<Value> {
        let mut nearby: Vec<_> = self
            .coverage()
            .await
            .into_iter()
            .filter_map(|p| Some((p.distance(lat, lon)?, p)))
            .collect();
        nearby.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, area) in nearby {
            if let Some(reply) = self.read_area(&area).await {
                return Some(reply);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PATH: &str = "/api/terrain/heightmap?lat=1.000000&lon=2.000000&extent_m=12000&size=129";

    #[test]
    fn only_a_complete_c13_ground_key_enters_the_index() {
        let doc = json!({"available":true,"format":"gs26.heightmap","extent_m":12000});
        let area = Ground::from_reply("demo", PATH, &doc).unwrap();
        assert!(area.distance(1.01, 2.01).is_some());
        assert!(area.distance(4.0, 6.0).is_none());
        assert!(Ground::from_reply("demo", &PATH.replace("size=129", "size=65"), &doc).is_none());
        assert!(Ground::from_reply("demo", PATH, &json!({"available":false})).is_none());
        assert!(
            Ground::from_reply("demo", &PATH.replace("2.000000", "181.000000"), &doc).is_none()
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn replay_reuses_only_its_stations_matching_cached_dem_and_buildings() {
        let _guard = terrain_cache::test_guard();
        let owner = format!("http://shelf-{}.invalid", std::process::id());
        let cache = ReplayTerrainCache::station(owner.clone());
        let other = ReplayTerrainCache::station(format!("{owner}/annex"));
        // A unique version lets the same process rerun this test against a warm cache.
        let version = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
            .to_string();
        let dem = json!({"available":true,"format":"gs26.heightmap","extent_m":12000});
        let buildings = json!({"available":true,"format":"gs26.buildings","tiles":[{"x":2,"y":4,"data":"R1NCMQE8AAMAAAIIAQI="}]});
        terrain_cache::store(&owner, &version, PATH, &dem);
        remember_cached_ground(&owner, &version, PATH, &dem).await;
        let building_path = map_3d::buildings_path(1., 2., false);
        terrain_cache::store(&owner, "another-version", &building_path, &buildings);
        assert!(cache.ground(1., 2.).await.is_none());
        terrain_cache::store(&owner, &version, &building_path, &buildings);
        let replies = cache.ground(1., 2.).await.unwrap();
        assert_eq!(replies["terrain"], dem);
        assert_eq!(replies["buildings"], buildings);
        assert!(replies["terrain_near"].is_null());
        assert!(cache.ground(5., 2.).await.is_none());
        assert!(other.ground(1., 2.).await.is_none());
    }
}
