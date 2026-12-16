//! The map tab's 2D/3D switch and its data feeds. The switch itself is a floating button on the
//! map (map_tab/header.rs `map_view_buttons`) and the Layers sheet's 3D view toggle (map_layers.rs,
//! stored as `gs26_map_layer_v1.view_3d`), not a row above it.
//!
//! - The flight track with the station's phase segmentation (`GET /api/flight_phases`) feeds
//!   both views: the 2D map draws it coloured by phase (`setGroundMapFlightTrack` in
//!   static/ground_map/) and the 3D view (station_ui/rendering/three/map-3d.js) listens for it.
//!   Both draw the path with the shared module (trajectory-path.js, docs/trajectory-paths.md),
//!   the same curve as Mission Live's; `track_js` tells the 2D map where that module is.
//! - In 3D the station's offline terrain (`GET /api/terrain/heightmap`, 12 km at ~94 m, plus
//!   the inner 3 km again at ~23 m, ~47 m on phones, from the station's deepest DEM zoom there)
//!   and coverage (`GET /api/terrain/status`) are fetched here, with the app's credentials, and
//!   handed to the view; imagery comes through the 2D map's own tile source. 2D stays the default and
//!   the fallback (no WebGL: the view says so and the 2D map stays visible). Nothing about the
//!   coverage is written on the map: the About page shows it (version_page.rs).
//! - The station's offline 3D buildings around the pad (`GET /api/buildings`, OpenStreetMap
//!   footprints for its high-detail regions only, with their appearance: `encoding=gs26-bldg-v2`,
//!   which an older station ignores and answers with plain v1 tiles) are fetched here too and
//!   handed to the view (station_ui/rendering/three/buildings.js); the Layers sheet's Buildings toggle
//!   (on by default, map_layers.rs) hides them and skips the fetch. No attribution is drawn on the map: the station's credits
//!   (`GET /api/credits`) are on the About page.
//!
//! - Heightmaps and buildings go through `terrain_cache.rs` (memory everywhere, disk in the
//!   native apps, keyed with the station's data version), so a ground shown before is not asked
//!   for again; the view keeps the imagery tiles itself (terrain.js `TileCache`).
//! - The ground follows the view: the view says where it wants the ground next
//!   (`wantedTerrainCentre`, once the view is well away from the ground built so far: the
//!   viewer far from the pad, say) and the heightmap and buildings are fetched around that point.
//!   The finer DEM follows the camera within that ground: the view names the block under the
//!   camera's nearest ground (`wantedNearCentre`, a quarter of the side, on the ground's grid) and
//!   that heightmap is fetched (through the same cache) and handed over (`setNearTerrain`).
//! - The view's load and camera problems (no DEM, imagery tiles failing, a camera that is not a
//!   number, a lost WebGL context), rate-limited by the view, and the failed station requests
//!   here are written to the app's log (frontend.log) with a `3D map:` prefix.
//!
//! Every value is the station's; nothing here derives phases or terrain.
use super::{UrlConfig, http_get_json, js_eval};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

const TRACK_POLL_MS: u64 = 2_000;
/** How often the open 3D view's log and wanted ground centre are read. */
const VIEW_POLL_MS: u64 = 2_000;
const VIEW_STORAGE_KEY: &str = "gs26_map_view_mode_v1";
/// The 3D DEM grid: 12 km square, 129 samples (~94 m spacing; 32k triangles).
const TERRAIN_EXTENT_M: u32 = 12_000;
const TERRAIN_GRID_SIZE: u32 = 129;
/// The finer grid of the inner quarter (terrain.js `nearGrid`): 3 km at ~23 m (phones ~47 m).
const TERRAIN_NEAR_EXTENT_M: u32 = TERRAIN_EXTENT_M / 4;
const TERRAIN_NEAR_GRID_SIZE: u32 = 129;
const TERRAIN_NEAR_GRID_SIZE_LOW_POWER: u32 = 65;
const BUILDINGS_STORAGE_KEY: &str = "gs26_map_buildings_v1";
/// Buildings around the pad: the terrain square's half-diagonal, nearest first.
const BUILDINGS_RADIUS_M: u32 = 6_000;
/// Buildings per request (buildings.js BUILDINGS_DEFAULTS): fewer on phones.
const BUILDINGS_MAX: u32 = 40_000;
const BUILDINGS_MAX_LOW_POWER: u32 = 15_000;

static MAP_VIEW_3D: GlobalSignal<bool> = Signal::global(load_view_mode);
static MAP_BUILDINGS: GlobalSignal<bool> = Signal::global(load_buildings_enabled);
/// The 3D replay page's track (a recording's, or the live flight it replays): while set, the
/// map draws it instead of polling the live one, and fetches the ground around it
/// (replay/replay_view.rs; the cursor itself goes to the views in JS, 17_replay_cursor.js).
pub(crate) static REPLAY_TRACK: GlobalSignal<Option<FlightTrack>> = Signal::global(|| None);

/// One flight-phase segment, `[start_ms, end_ms)`; `end_ms` None while it lasts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhaseSegment {
    pub phase: String,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhaseEvent {
    pub kind: String,
    pub t_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altitude_m: Option<f64>,
    /// The station's name for the event, when it gives one (the replay timeline shows it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlightTrackPoint {
    pub timestamp_ms: i64,
    pub latitude: f64,
    pub longitude: f64,
    pub altitude_m: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub break_before: bool,
    /// GPS velocity (north, east, down, m/s) when the sender reported one (the replay's speed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity_ned: Option<[f32; 3]>,
}

/// `GET /api/flight_phases` and the phase fields of `GET /api/recordings/{id}/replay/trajectory`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlightTrack {
    #[serde(default)]
    pub points: Vec<FlightTrackPoint>,
    #[serde(default)]
    pub phases: Vec<PhaseSegment>,
    #[serde(default)]
    pub events: Vec<PhaseEvent>,
    #[serde(default)]
    pub source_sender_id: Option<String>,
    #[serde(default)]
    pub current_phase: Option<String>,
    #[serde(default)]
    pub sampled: bool,
    /// T-0 when the station names one (else the replay takes the liftoff event).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t0_ms: Option<i64>,
}

impl FlightTrack {
    /// The phase at `t_ms` (a boundary belongs to the phase starting there); the views do
    /// the same lookup in JS, this checks the station's per-point phases in tests.
    #[cfg(test)]
    pub fn phase_at(&self, t_ms: i64) -> Option<&str> {
        let i = self.phases.partition_point(|s| s.start_ms <= t_ms);
        let segment = self.phases.get(i.checked_sub(1)?)?;
        let last = i == self.phases.len();
        match segment.end_ms {
            Some(end) if t_ms > end || (t_ms == end && !last) => None,
            _ => Some(segment.phase.as_str()),
        }
    }
    /// The scene origin for the 3D view: the first fix (the pad).
    pub fn origin(&self) -> Option<(f64, f64, f64)> {
        self.points
            .first()
            .map(|p| (p.latitude, p.longitude, p.altitude_m))
    }
}

/// `GET /api/terrain/heightmap` (only the fields the app checks; the view decodes the rest).
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct HeightmapSummary {
    pub available: bool,
    #[serde(default)]
    pub size: Option<u32>,
    #[serde(default)]
    pub extent_m: Option<f64>,
    #[serde(default)]
    pub zoom: Option<u32>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub attribution: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CoverageZoom {
    pub z: u32,
    pub present: u64,
    pub checked: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CoverageCheck {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub radius_m: f64,
    #[serde(default)]
    pub dem: Vec<CoverageZoom>,
    #[serde(default)]
    pub imagery: Vec<CoverageZoom>,
    #[serde(default)]
    pub dem_complete: bool,
    #[serde(default)]
    pub imagery_complete: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct LayerStatus {
    pub available: bool,
    #[serde(default)]
    pub max_zoom: Option<u32>,
    #[serde(default)]
    pub attribution: Option<String>,
}

/// The `buildings` block of `GET /api/terrain/status` (absent from older stations).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct BuildingsStatus {
    pub available: bool,
    #[serde(default)]
    pub buildings: u64,
}

/// `GET /api/terrain/status`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct TerrainStatus {
    pub dem: LayerStatus,
    pub imagery: LayerStatus,
    pub check: CoverageCheck,
    #[serde(default)]
    pub buildings: BuildingsStatus,
    /// How to download more (shown on the About page).
    #[serde(default)]
    pub download_hint: Option<String>,
}

/// `GET /api/buildings` (only the fields the app checks; the view decodes the tiles).
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct BuildingsSummary {
    pub available: bool,
    #[serde(default)]
    pub buildings: u64,
    #[serde(default)]
    pub tile_zoom: Option<u32>,
    #[serde(default)]
    pub tiles: Vec<serde_json::Value>,
    #[serde(default)]
    pub reason: Option<String>,
}

/// The buildings request around a point.
pub(crate) fn buildings_path(lat: f64, lon: f64, low_power: bool) -> String {
    let max = if low_power {
        BUILDINGS_MAX_LOW_POWER
    } else {
        BUILDINGS_MAX
    };
    format!(
        "/api/buildings?lat={lat:.6}&lon={lon:.6}&radius_m={BUILDINGS_RADIUS_M}&max_buildings={max}&encoding=gs26-bldg-v2"
    )
}

/// The finer heightmap of a quarter-side block of the ground around a point (the ground's
/// centre, or the block the view asks for under the camera).
pub(crate) fn near_heightmap_path(lat: f64, lon: f64, low_power: bool) -> String {
    let size = if low_power {
        TERRAIN_NEAR_GRID_SIZE_LOW_POWER
    } else {
        TERRAIN_NEAR_GRID_SIZE
    };
    format!(
        "/api/terrain/heightmap?lat={lat:.6}&lon={lon:.6}&extent_m={TERRAIN_NEAR_EXTENT_M}&size={size}"
    )
}

#[cfg(test)]
impl TerrainStatus {
    /// Offline coverage around the checked point, in percent (DEM, imagery).
    pub fn coverage_percent(&self) -> (u32, u32) {
        let pct = |zooms: &[CoverageZoom]| {
            let checked: u64 = zooms.iter().map(|z| z.checked).sum();
            if checked == 0 {
                0
            } else {
                (100 * zooms.iter().map(|z| z.present).sum::<u64>() / checked) as u32
            }
        };
        (pct(&self.check.dem), pct(&self.check.imagery))
    }
}

/// The Layers sheet's `view_3d` choice (map_layers.rs), else the older key.
fn load_view_mode() -> bool {
    super::map_layers::stored(super::map_layers::VIEW_3D)
        .unwrap_or_else(|| super::persist::get_string(VIEW_STORAGE_KEY).as_deref() == Some("3d"))
}

/// The Layers sheet's `buildings` choice (map_layers.rs), else the older key.
fn load_buildings_enabled() -> bool {
    super::map_layers::stored(super::map_layers::BUILDINGS).unwrap_or_else(|| {
        super::persist::get_string(BUILDINGS_STORAGE_KEY).as_deref() != Some("off")
    })
}

/// A renderer module's URL: bundled in the native apps, else the station's copy.
fn asset_url(path: &str) -> String {
    if let Some(local) = crate::native_assets::station_asset_url(path) {
        return local;
    }
    // A local station (demo, a replay file) has no HTTP origin: the page's own copy serves.
    if super::station_link::is_local() {
        return path.to_string();
    }
    format!("{}{path}", UrlConfig::base_http())
}

/// A module of station_ui/rendering/three by file name (the replay page's player imports two).
pub(crate) fn three_module_url(name: &str) -> String {
    asset_url(&format!("/assets/three/{name}"))
}

fn module_url() -> String {
    asset_url("/assets/three/map-3d.js")
}

/// The shared flight path module the 2D map draws the track with (the 3D view imports it itself).
fn trajectory_path_url() -> String {
    asset_url("/assets/three/trajectory-path.js")
}

/// The script that hands the flight track to the 2D map (and, through its event, the 3D view),
/// with the URL of the path module the 2D map loads on first use.
pub(crate) fn track_js(track: &FlightTrack) -> String {
    let json = serde_json::to_string(track).unwrap_or_else(|_| "null".into());
    let path_url = serde_json::to_string(&trajectory_path_url()).unwrap_or_else(|_| "\"\"".into());
    format!(
        "(function(){{try{{window.__gs26_trajectory_path_url={path_url};window.__gs26_flight_track={json};if(typeof window.setGroundMapFlightTrack===\"function\"){{window.setGroundMapFlightTrack(window.__gs26_flight_track);}}}}catch(e){{console.warn(\"setGroundMapFlightTrack threw:\",e);}}}})();"
    )
}

/// The script that hands the buildings (or null) and the switch state to the view.
pub(crate) fn buildings_js(doc: Option<&serde_json::Value>, enabled: bool) -> String {
    let doc = doc.map(|d| d.to_string()).unwrap_or_else(|| "null".into());
    format!(
        "(function(){{window.__gs26_map3d_buildings={doc};window.__gs26_map3d_buildings_enabled={enabled};const v=window.__gs26Map3dView;if(v&&v.setBuildings){{v.setBuildingsEnabled({enabled});v.setBuildings(window.__gs26_map3d_buildings);}}}})();"
    )
}

/// The script that switches the view (mounting the 3D module on first use).
pub(crate) fn view_js(three_d: bool, low_power: bool) -> String {
    let url = serde_json::to_string(&module_url()).unwrap_or_default();
    let mode = if three_d { "3d" } else { "2d" };
    format!(
        r#"(function(){{const el=document.getElementById('gs26-map-3d');if(!el)return;const map2d=document.getElementById('ground-map');
if('{mode}'==='2d'&&!window.__gs26Map3dModule){{el.style.display='none';el.dataset.mapView='2d';return;}}
window.__gs26Map3dModule ||= import({url});
window.__gs26Map3dModule.then(m=>{{const view=m.setMapViewMode(el,'{mode}',{{map2d,lowPower:{low_power},buildings:window.__gs26_map3d_buildings_enabled!==false}});window.__gs26Map3dView=view;
 if(view&&window.__gs26_map3d_terrain)view.setTerrain(window.__gs26_map3d_terrain.heightmap,window.__gs26_map3d_terrain.status,window.__gs26_map3d_terrain.centre,window.__gs26_map3d_terrain.near);
 if(view&&window.__gs26_map3d_origin)view.setOrigin(window.__gs26_map3d_origin);
 if(view&&view.setBuildings&&window.__gs26_map3d_buildings)view.setBuildings(window.__gs26_map3d_buildings);}}).catch(e=>{{el.dataset.mapView='3d-unavailable';el.textContent='The 3D map could not load from the station. The 2D map stays available.';if(map2d)map2d.style.visibility='';console.warn('map-3d',e);(window.__gs26_map3d_log||=[]).push('warn module-load: the 3D map module could not load from the station: '+String(e&&e.message||e));}});}})();"#
    )
}

/// Frees 3D views whose map left the page (after the DOM update, so a remounted map keeps its view).
const DISPOSE_JS: &str = "(function(){setTimeout(function(){if(window.__gs26Map3dModule){window.__gs26Map3dModule.then(function(m){m.disposeDetached();if(window.__gs26Map3dView&&window.__gs26Map3dView.disposed)window.__gs26Map3dView=null;});}},0);})();";

/// The script that hands the terrain (fetched around `centre`, with the finer `near` grid of
/// its inner quarter when there is one) and the fallback origin (the station's launch site;
/// None leaves the view to place itself at the saved pad or the viewer, never at 0,0) to the view.
pub(crate) fn terrain_js(
    heightmap: &serde_json::Value,
    near: &serde_json::Value,
    status: &serde_json::Value,
    origin: Option<(f64, f64)>,
    centre: Option<(f64, f64)>,
) -> String {
    let pair = |p: Option<(f64, f64)>, tail: &str| {
        p.filter(|(lat, lon)| usable_point(*lat, *lon))
            .map(|(lat, lon)| format!("[{lat},{lon}{tail}]"))
            .unwrap_or_else(|| "null".into())
    };
    let origin = pair(origin, ",null");
    let centre = pair(centre, "");
    format!(
        "(function(){{window.__gs26_map3d_terrain={{heightmap:{heightmap},status:{status},centre:{centre},near:{near}}};window.__gs26_map3d_origin={origin};const v=window.__gs26Map3dView;if(v){{v.setOrigin(window.__gs26_map3d_origin);v.setTerrain(window.__gs26_map3d_terrain.heightmap,window.__gs26_map3d_terrain.status,window.__gs26_map3d_terrain.centre,window.__gs26_map3d_terrain.near);}}}})();"
    )
}

/// The script that hands the view the finer heightmap of the block around `centre` (the one it
/// asked for: `wantedNearCentre`); kept with the terrain so a remounted view builds it too.
pub(crate) fn near_js(near: &serde_json::Value, centre: (f64, f64)) -> String {
    let (lat, lon) = centre;
    format!(
        "(function(){{const t=window.__gs26_map3d_terrain;if(t)t.near={near};const v=window.__gs26Map3dView;if(v&&!v.disposed&&v.setNearTerrain)v.setNearTerrain({near},[{lat},{lon}]);}})();"
    )
}

/// A real position: finite, in range and not the 0,0 a missing fix decodes to.
fn usable_point(lat: f64, lon: f64) -> bool {
    crate::geo_position::valid_lat_lon(lat, lon)
}

/// What the open view reports: its queued log lines, where it wants the ground and where it
/// wants the finer DEM's block.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub(crate) struct ViewReport {
    #[serde(default)]
    pub log: Vec<String>,
    #[serde(default)]
    pub centre: Option<(f64, f64)>,
    #[serde(default)]
    pub near: Option<(f64, f64)>,
}

/// Drains the view's log queue and reads its wanted ground centre.
pub(crate) const VIEW_REPORT_JS: &str = "const v=window.__gs26Map3dView;const q=Array.isArray(window.__gs26_map3d_log)?window.__gs26_map3d_log.splice(0):[];let c=null,n=null;try{c=v&&!v.disposed&&v.wantedTerrainCentre?v.wantedTerrainCentre():null;n=v&&!v.disposed&&v.wantedNearCentre?v.wantedNearCentre():null;}catch(e){}dioxus.send({log:q.map(String),centre:Array.isArray(c)?c:null,near:Array.isArray(n)?n:null});";

/// The ground centre key (about 100 m): a new key fetches the heightmap and buildings again.
pub(crate) fn centre_key(centre: (f64, f64)) -> (i64, i64) {
    (
        (centre.0 * 1000.0).round() as i64,
        (centre.1 * 1000.0).round() as i64,
    )
}

/// The wanted ground centre after a view report: the view's wish, unless it is the ground
/// already fetched (or being fetched) and nothing else is pending, which fetches nothing again.
pub(crate) fn wanted_after_report(
    reported: Option<(f64, f64)>,
    wanted: Option<(f64, f64)>,
    ground: Option<(f64, f64)>,
) -> Option<(f64, f64)> {
    match reported {
        Some(c)
            if ground.map(centre_key) == Some(centre_key(c))
                && wanted.is_none_or(|w| centre_key(w) == centre_key(c)) =>
        {
            wanted
        }
        other => other,
    }
}

/// One 3D map log event: (key, rate, text). Successes once per area and
/// session, failures at most once a minute per area (`debug_log::event`).
pub(crate) type LogEvent = (String, crate::debug_log::Every, String);
const FAILURE_EVERY: crate::debug_log::Every = crate::debug_log::Every::Ms(60_000);

/// Where an area is, for the log, relative to the scene origin (the pad): the
/// log holds no coordinates (README, "Logs ... exclude location coordinates").
pub(crate) fn place_text(origin: Option<(f64, f64)>, centre: (f64, f64)) -> String {
    let Some(origin) = origin.filter(|o| usable_point(o.0, o.1)) else {
        return "an unplaced area".into();
    };
    const M_PER_DEG: f64 = 111_195.0;
    let north = (centre.0 - origin.0) * M_PER_DEG;
    let east = (centre.1 - origin.1) * M_PER_DEG * origin.0.to_radians().cos();
    let d = north.hypot(east);
    if d < 500.0 {
        return "the pad area".into();
    }
    let dirs = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    let bearing = east.atan2(north).to_degrees().rem_euclid(360.0);
    let dir = dirs[((bearing / 45.0).round() as usize) % 8];
    if d >= 10_000.0 {
        format!("{:.0} km {dir} of the pad", d / 1000.0)
    } else {
        format!("{:.1} km {dir} of the pad", d / 1000.0)
    }
}

/// The log event for a heightmap reply: what DEM it has, or why none.
pub(crate) fn heightmap_log(
    heightmap: &serde_json::Value,
    centre: (f64, f64),
    origin: Option<(f64, f64)>,
) -> LogEvent {
    let area = |c| place_text(origin, c);
    let key = format!("{:?}", centre_key(centre));
    let num = |k: &str| heightmap.get(k).and_then(|v| v.as_f64());
    if heightmap.get("available").and_then(|v| v.as_bool()) == Some(true) {
        let text = format!(
            "terrain (DEM) around {}: zoom {}, {} samples over {:.1} km, heights {:.1}-{:.1} m, coverage {:.2}",
            area(centre),
            num("zoom").map_or("?".into(), |z| format!("{z:.0}")),
            num("size").map_or("?".into(), |n| format!("{n:.0}x{n:.0}")),
            num("extent_m").unwrap_or(f64::NAN) / 1000.0,
            num("min_m").unwrap_or(f64::NAN),
            num("max_m").unwrap_or(f64::NAN),
            num("coverage").unwrap_or(f64::NAN),
        );
        // The share of samples from tiles at that zoom (the rest came from coarser ancestor
        // tiles, smoothing the ground): says whether flat ground is the place or the cache.
        let text = match num("exact_fraction") {
            Some(exact) => format!("{text}, exact {exact:.2}"),
            None => text,
        };
        return (format!("dem-ok:{key}"), crate::debug_log::Every::Once, text);
    }
    let reason = heightmap
        .get("reason")
        .and_then(|v| v.as_str())
        .unwrap_or("no reason given");
    (
        format!("dem-none:{key}"),
        FAILURE_EVERY,
        format!(
            "no terrain (DEM) from the station around {}: {reason}; the ground is drawn flat",
            area(centre)
        ),
    )
}

/// The log event for a buildings reply: how many, or why none.
pub(crate) fn buildings_log(
    doc: &serde_json::Value,
    centre: (f64, f64),
    origin: Option<(f64, f64)>,
) -> LogEvent {
    let area = |c| place_text(origin, c);
    let key = format!("{:?}", centre_key(centre));
    let available = doc.get("available").and_then(|v| v.as_bool()) == Some(true);
    let count = doc.get("buildings").and_then(|v| v.as_u64()).unwrap_or(0);
    if available && count > 0 {
        let tiles = doc
            .get("tiles")
            .and_then(|v| v.as_array())
            .map_or(0, |t| t.len());
        return (
            format!("buildings-ok:{key}"),
            crate::debug_log::Every::Once,
            format!(
                "3D buildings around {}: {count} buildings in {tiles} tiles",
                area(centre)
            ),
        );
    }
    let reason = doc
        .get("reason")
        .and_then(|v| v.as_str())
        .unwrap_or(if available {
            "no buildings in the area"
        } else {
            "no reason given"
        });
    (
        format!("buildings-none:{key}"),
        FAILURE_EVERY,
        format!(
            "no 3D buildings from the station around {}: {reason}",
            area(centre)
        ),
    )
}

fn log3d((key, every, text): LogEvent) {
    crate::debug_log::event("3d-map", &key, every, &text);
}

/// Whether the 3D view was opened this session: its log queue is read from then on.
static VIEW_OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn low_power_device() -> bool {
    cfg!(any(target_os = "ios", target_os = "android"))
}

/// Whether the map shows the 3D view (read in a render, it subscribes).
pub(super) fn view_is_3d() -> bool {
    *MAP_VIEW_3D.read()
}

/// Whether the 3D view shows the station's buildings.
pub(super) fn buildings_enabled() -> bool {
    *MAP_BUILDINGS.read()
}

/// Polls the live flight track while the map is mounted and hands it to both views, and feeds
/// the 3D view its terrain and buildings. Draws nothing itself.
#[component]
pub(super) fn Map3dPanel() -> Element {
    let mut track = use_signal(FlightTrack::default);
    let mut status = use_signal(|| None::<TerrainStatus>);
    // The station's data version (terrain_cache::station_data_version): the cache keys' version.
    let mut data_version = use_signal(String::new);
    // The replay's track replaces the live one while the replay shows.
    use_effect(move || {
        if let Some(doc) = REPLAY_TRACK.read().clone()
            && *track.peek() != doc
        {
            js_eval(&track_js(&doc));
            track.set(doc);
        }
    });
    use_future(move || async move {
        loop {
            if REPLAY_TRACK.peek().is_none()
                && super::dashboard_page_visible()
                && let Ok(next) = http_get_json::<FlightTrack>("/api/flight_phases").await
                && REPLAY_TRACK.peek().is_none()
                && *track.peek() != next
            {
                js_eval(&track_js(&next));
                track.set(next);
            }
            super::status_push::wait("/api/flight_phases", TRACK_POLL_MS as u32).await;
        }
    });
    // Where the view wants the ground (None: around the pad), and its log lines, while 3D is open.
    let mut wanted_centre = use_signal(|| None::<(f64, f64)>);
    // The point the current ground was fetched around: a view that wants the ground it already
    // has asks for nothing (without this the first report fetched the same ground again).
    let mut ground_centre = use_signal(|| None::<(f64, f64)>);
    // Each fetch's generation: a reply that arrives after a newer request started is dropped,
    // so an older area's terrain or buildings never replace the current ones.
    let mut terrain_generation = use_signal(|| 0_u64);
    let mut buildings_generation = use_signal(|| 0_u64);
    // The finer DEM's block the view wants (None: the one fetched with the ground).
    let mut wanted_near = use_signal(|| None::<(f64, f64)>);
    let mut near_generation = use_signal(|| 0_u64);
    use_future(move || async move {
        loop {
            if *MAP_VIEW_3D.peek() {
                VIEW_OPENED.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            // Read the log queue while 3D is open and once more after it closes.
            if VIEW_OPENED.load(std::sync::atomic::Ordering::Relaxed)
                && super::dashboard_page_visible()
                && let Ok(report) = document::eval(VIEW_REPORT_JS).recv::<ViewReport>().await
            {
                // The view rate-limits its own lines (report3d / info3d in map-3d.js).
                for line in &report.log {
                    crate::debug_log::append(&format!("[3d-map] {line}"));
                }
                if !*MAP_VIEW_3D.peek() {
                    VIEW_OPENED.store(false, std::sync::atomic::Ordering::Relaxed);
                }
                let next = wanted_after_report(
                    report.centre.filter(|c| usable_point(c.0, c.1)),
                    *wanted_centre.peek(),
                    *ground_centre.peek(),
                );
                if next.map(centre_key) != (*wanted_centre.peek()).map(centre_key) {
                    wanted_centre.set(next);
                }
                let near = report.near.filter(|c| usable_point(c.0, c.1));
                if near.is_some() && near.map(centre_key) != (*wanted_near.peek()).map(centre_key) {
                    wanted_near.set(near);
                }
            }
            crate::telemetry_dashboard::clock::sleep_ms(VIEW_POLL_MS).await;
        }
    });
    // Terrain for the 3D view: fetched when 3D opens, when the pad moves and when the view
    // wants the ground somewhere else.
    let origin_key = use_memo(move || {
        let three_d = *MAP_VIEW_3D.read();
        let origin = track
            .read()
            .origin()
            .map(|(lat, lon, _)| ((lat * 100.0).round() as i64, (lon * 100.0).round() as i64));
        let centre = (*wanted_centre.read()).map(centre_key);
        (three_d, origin, centre)
    });
    use_effect(move || {
        let (three_d, _, _) = *origin_key.read();
        let origin = track.peek().origin();
        let wanted = *wanted_centre.peek();
        let generation = *terrain_generation.peek() + 1;
        terrain_generation.set(generation);
        spawn(async move {
            if !three_d {
                return;
            }
            let raw_status = match http_get_json::<serde_json::Value>("/api/terrain/status").await {
                Ok(raw) => raw,
                Err(error) => {
                    log3d((
                        "status-failed".into(),
                        FAILURE_EVERY,
                        format!("terrain status request failed: {error}"),
                    ));
                    serde_json::Value::Null
                }
            };
            let parsed: Option<TerrainStatus> = serde_json::from_value(raw_status.clone()).ok();
            let version = super::terrain_cache::station_data_version(&raw_status);
            if *data_version.peek() != version {
                data_version.set(version.clone());
            }
            // The scene origin: the track's first fix, else the station's launch site.
            let scene = origin
                .map(|o| (o.0, o.1))
                .or_else(|| parsed.as_ref().map(|s| (s.check.lat_deg, s.check.lon_deg)))
                .filter(|p| usable_point(p.0, p.1));
            status.set(parsed);
            let Some((lat, lon)) = wanted.or(scene) else {
                log3d((
                    "no-origin".into(),
                    FAILURE_EVERY,
                    "no track or launch site from the station; placing the view at the saved pad or the viewer".into(),
                ));
                js_eval(&terrain_js(
                    &serde_json::json!({"available": false, "reason": "no point to fetch terrain around"}),
                    &serde_json::Value::Null,
                    &raw_status,
                    None,
                    None,
                ));
                return;
            };
            ground_centre.set(Some((lat, lon)));
            let path = format!(
                "/api/terrain/heightmap?lat={lat:.6}&lon={lon:.6}&extent_m={TERRAIN_EXTENT_M}&size={TERRAIN_GRID_SIZE}"
            );
            log3d((
                format!("dem-request:{:?}", centre_key((lat, lon))),
                crate::debug_log::Every::Once,
                format!(
                    "terrain requested around {} ({} km square)",
                    place_text(scene, (lat, lon)),
                    TERRAIN_EXTENT_M / 1000
                ),
            ));
            // Through the app's cache: a ground shown before is not asked for again.
            let heightmap = match super::terrain_cache::get_json(
                &path,
                &version,
                low_power_device(),
            )
            .await
            {
                Ok(doc) => doc,
                Err(error) => {
                    serde_json::json!({"available": false, "reason": format!("request failed: {error}")})
                }
            };
            if *terrain_generation.peek() != generation {
                return;
            }
            log3d(heightmap_log(&heightmap, (lat, lon), scene));
            // The finer grid of the inner quarter: only where there is a DEM at all.
            let near = if heightmap.get("available").and_then(|v| v.as_bool()) == Some(true) {
                super::terrain_cache::get_json(
                    &near_heightmap_path(lat, lon, low_power_device()),
                    &version,
                    low_power_device(),
                )
                .await
                .ok()
                .filter(|doc| doc.get("available").and_then(|v| v.as_bool()) == Some(true))
                .unwrap_or(serde_json::Value::Null)
            } else {
                serde_json::Value::Null
            };
            if *terrain_generation.peek() != generation {
                return;
            }
            js_eval(&terrain_js(
                &heightmap,
                &near,
                &raw_status,
                scene,
                Some((lat, lon)),
            ));
            // The new ground has the centred block: the view's next report names the one it wants.
            wanted_near.set(None);
        });
    });
    // The finer DEM under the camera: fetched (through the cache) when the view asks for a block.
    use_effect(move || {
        let Some((lat, lon)) = *wanted_near.read() else {
            return;
        };
        let generation = *near_generation.peek() + 1;
        near_generation.set(generation);
        let version = data_version.peek().clone();
        spawn(async move {
            if !*MAP_VIEW_3D.peek() {
                return;
            }
            let doc = match super::terrain_cache::get_json(
                &near_heightmap_path(lat, lon, low_power_device()),
                &version,
                low_power_device(),
            )
            .await
            {
                Ok(doc) if doc.get("available").and_then(|v| v.as_bool()) == Some(true) => doc,
                _ => return,
            };
            if *near_generation.peek() != generation {
                return;
            }
            js_eval(&near_js(&doc, (lat, lon)));
        });
    });
    // Buildings around the same point: fetched when 3D opens, the ground moves or the switch turns on.
    let buildings_key = use_memo(move || {
        (
            *origin_key.read(),
            *MAP_BUILDINGS.read(),
            status
                .read()
                .as_ref()
                .map(|s| (s.check.lat_deg, s.check.lon_deg))
                .is_some(),
        )
    });
    use_effect(move || {
        let ((three_d, _, _), enabled, _) = *buildings_key.read();
        // The scene origin (the pad), for the log's "N km from the pad".
        let scene = track
            .peek()
            .origin()
            .map(|o| (o.0, o.1))
            .or_else(|| {
                status
                    .peek()
                    .as_ref()
                    .map(|s| (s.check.lat_deg, s.check.lon_deg))
            })
            .filter(|p| usable_point(p.0, p.1));
        let origin = wanted_centre
            .peek()
            .or(scene)
            .filter(|p| usable_point(p.0, p.1));
        let generation = *buildings_generation.peek() + 1;
        buildings_generation.set(generation);
        let version = data_version.peek().clone();
        spawn(async move {
            if !three_d {
                return;
            }
            if !enabled {
                js_eval(&buildings_js(None, false));
                return;
            }
            let Some((lat, lon)) = origin else { return };
            let doc = match super::terrain_cache::get_json(
                &buildings_path(lat, lon, low_power_device()),
                &version,
                low_power_device(),
            )
            .await
            {
                Ok(doc) => Some(doc),
                Err(error) => {
                    log3d((
                        format!("buildings-failed:{:?}", centre_key((lat, lon))),
                        FAILURE_EVERY,
                        format!(
                            "3D buildings request around {} failed: {error}",
                            place_text(scene, (lat, lon))
                        ),
                    ));
                    None
                }
            };
            if *buildings_generation.peek() != generation {
                return;
            }
            if let Some(d) = doc.as_ref() {
                log3d(buildings_log(d, (lat, lon), scene));
            }
            js_eval(&buildings_js(doc.as_ref(), true));
        });
    });
    use_effect(move || {
        let three_d = *MAP_VIEW_3D.read();
        js_eval(&view_js(three_d, low_power_device()));
    });
    // Leaving the map (or switching to fullscreen, which remounts it) frees the 3D view's GPU context.
    use_drop(|| js_eval(DISPOSE_JS));
    rsx! {}
}

pub(super) fn set_buildings_enabled(on: bool) {
    *MAP_BUILDINGS.write() = on;
    super::map_layers::store(super::map_layers::BUILDINGS, on);
    super::persist::set_string(BUILDINGS_STORAGE_KEY, if on { "on" } else { "off" });
}

pub(super) fn set_view_mode(three_d: bool) {
    *MAP_VIEW_3D.write() = three_d;
    super::map_layers::store(super::map_layers::VIEW_3D, three_d);
    super::persist::set_string(VIEW_STORAGE_KEY, if three_d { "3d" } else { "2d" });
}

/// The 3D view's container, layered over the 2D map inside the map canvas.
pub(super) fn map3d_layer() -> Element {
    rsx! {
        div { id: "gs26-map-3d", style: "display:none; position:absolute; inset:0; border-radius:12px; overflow:hidden; z-index:2;" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend_contract::decode;

    #[test]
    fn live_and_recorded_tracks_decode_with_their_phases() {
        let live: FlightTrack = decode("flight-phases/live");
        assert_eq!(
            live.phases
                .iter()
                .map(|p| p.phase.as_str())
                .collect::<Vec<_>>(),
            ["pad", "boost", "coast", "drogue", "landed"]
        );
        assert_eq!(live.phases.last().unwrap().end_ms, None);
        assert_eq!(live.current_phase.as_deref(), Some("landed"));
        for point in &live.points {
            assert_eq!(
                point.phase.as_deref(),
                live.phase_at(point.timestamp_ms),
                "t={}",
                point.timestamp_ms
            );
        }
        let recorded: FlightTrack = decode("replay-trajectory/flight");
        assert!(recorded.points.len() > 100);
        for point in &recorded.points {
            assert_eq!(
                point.phase.as_deref(),
                recorded.phase_at(point.timestamp_ms)
            );
        }
        let apogee = recorded.events.iter().find(|e| e.kind == "apogee").unwrap();
        assert!(apogee.altitude_m.unwrap() > 3_000.0);
        // Boundaries belong to the phase that starts there.
        let boost = &recorded.phases[1];
        assert_eq!(recorded.phase_at(boost.start_ms), Some("boost"));
        assert_eq!(recorded.phase_at(boost.start_ms - 1), Some("pad"));
        assert_eq!(recorded.origin().map(|o| o.0.round()), Some(32.0));
    }

    #[test]
    fn terrain_routes_decode_with_and_without_a_dem() {
        let map: HeightmapSummary = decode("terrain/heightmap");
        assert!(
            map.available && map.size == Some(17) && map.attribution.unwrap().contains("Terrain")
        );
        let none: HeightmapSummary = decode("terrain/heightmap-unavailable");
        assert!(!none.available && none.reason.is_some());
        let status: TerrainStatus = decode("terrain/status-empty");
        assert!(!status.dem.available && !status.imagery.available);
        assert_eq!(status.coverage_percent(), (0, 0));
        assert!(!status.check.dem_complete);
    }

    #[test]
    fn buildings_route_decodes_with_and_without_a_bundle() {
        let doc: BuildingsSummary = decode("buildings/area");
        assert!(
            doc.available
                && doc.buildings > 0
                && doc.tile_zoom == Some(15)
                && !doc.tiles.is_empty()
        );
        let none: BuildingsSummary = decode("buildings/area-unavailable");
        assert!(!none.available && none.reason.is_some() && none.tiles.is_empty());
        let status: TerrainStatus = decode("terrain/status-empty");
        assert!(!status.buildings.available);
        let path = buildings_path(42.7, -77.19, true);
        assert!(
            path.starts_with("/api/buildings?lat=42.700000&lon=-77.190000")
                && path.contains("max_buildings=15000")
                && path.ends_with("&encoding=gs26-bldg-v2")
        );
        // A station with appearance answers v2 (same summary fields).
        let v2: BuildingsSummary = decode("buildings/area-v2");
        assert!(v2.available && v2.buildings > 0 && !v2.tiles.is_empty());
        let js = buildings_js(Some(&serde_json::json!({"available": true})), true);
        assert!(js.contains("setBuildings(") && js.contains("setBuildingsEnabled(true)"));
        assert!(buildings_js(None, false).contains("__gs26_map3d_buildings=null"));
        assert!(
            view_js(true, false)
                .contains("buildings:window.__gs26_map3d_buildings_enabled!==false")
        );
    }

    #[test]
    fn coverage_counts_present_tiles() {
        let status = TerrainStatus {
            check: CoverageCheck {
                dem: vec![
                    CoverageZoom {
                        z: 10,
                        present: 4,
                        checked: 4,
                    },
                    CoverageZoom {
                        z: 11,
                        present: 2,
                        checked: 4,
                    },
                ],
                imagery: vec![CoverageZoom {
                    z: 16,
                    present: 9,
                    checked: 9,
                }],
                ..CoverageCheck::default()
            },
            ..TerrainStatus::default()
        };
        assert_eq!(status.coverage_percent(), (75, 100));
    }

    #[test]
    fn scripts_hand_data_to_the_views() {
        let track = FlightTrack {
            phases: vec![PhaseSegment {
                phase: "boost".into(),
                start_ms: 0,
                end_ms: None,
            }],
            ..FlightTrack::default()
        };
        let js = track_js(&track);
        assert!(
            js.contains("window.setGroundMapFlightTrack(") && js.contains("\"phase\":\"boost\"")
        );
        assert!(
            js.contains("window.__gs26_trajectory_path_url=") && js.contains("trajectory-path.js"),
            "the 2D map is told where the shared path module is"
        );
        let js = view_js(true, false);
        assert!(js.contains("setMapViewMode(el,'3d'") && js.contains("map-3d.js"));
        assert!(view_js(false, true).contains("'2d'"));
        assert!(
            view_js(false, true).contains("'2d'==='2d'&&!window.__gs26Map3dModule"),
            "2D never loads the 3D module"
        );
        assert!(DISPOSE_JS.contains("disposeDetached()"));
        assert!(
            view_js(true, false).contains("__gs26_map3d_log||=[]).push('warn module-load:"),
            "a module that fails to load is logged"
        );
        let js = terrain_js(
            &serde_json::json!({"available": false}),
            &serde_json::json!({"available": true, "extent_m": 3000.0}),
            &serde_json::Value::Null,
            Some((31.758, -102.046)),
            Some((31.76, -102.05)),
        );
        assert!(js.contains("[31.758,-102.046,null]") && js.contains("setTerrain"));
        assert!(js.contains("centre:[31.76,-102.05]"));
        assert!(
            js.contains(r#"near:{"available":true,"extent_m":3000.0}"#)
                && js.contains(".centre,window.__gs26_map3d_terrain.near)")
        );
        assert!(view_js(true, false).contains("window.__gs26_map3d_terrain.near)"));
        assert_eq!(
            near_heightmap_path(43.0, -78.79, false),
            "/api/terrain/heightmap?lat=43.000000&lon=-78.790000&extent_m=3000&size=129"
        );
        assert!(near_heightmap_path(43.0, -78.79, true).ends_with("&size=65"));
        let js = near_js(&serde_json::json!({"available": true}), (42.98, -78.75));
        assert!(
            js.contains("t.near={\"available\":true}")
                && js.contains("v.setNearTerrain({\"available\":true},[42.98,-78.75])")
        );
        // No point is no origin, never 0,0 (the view then uses the saved pad or the viewer).
        let js = terrain_js(
            &serde_json::json!({"available": false}),
            &serde_json::Value::Null,
            &serde_json::Value::Null,
            None,
            Some((0.0, 0.0)),
        );
        assert!(js.contains("__gs26_map3d_origin=null") && js.contains("centre:null"));
        assert!(!js.contains("[0,0"));
    }

    #[test]
    fn view_reports_and_station_gaps_reach_the_log() {
        let report: ViewReport = serde_json::from_value(serde_json::json!({
            "log": ["no-dem: the station has no terrain"],
            "centre": [43.001, -78.789]
        }))
        .unwrap();
        assert_eq!(report.centre, Some((43.001, -78.789)));
        assert_eq!(report.log.len(), 1);
        let empty: ViewReport =
            serde_json::from_value(serde_json::json!({"log": [], "centre": null})).unwrap();
        assert_eq!(empty, ViewReport::default());
        assert!(
            VIEW_REPORT_JS.contains("splice(0)")
                && VIEW_REPORT_JS.contains("wantedTerrainCentre")
                && VIEW_REPORT_JS.contains("wantedNearCentre")
        );
        let with_near: ViewReport = serde_json::from_value(
            serde_json::json!({"log": [], "centre": null, "near": [42.98, -78.75]}),
        )
        .unwrap();
        assert_eq!(with_near.near, Some((42.98, -78.75)));
        assert_eq!(centre_key((43.00049, -78.7891)), (43_000, -78_789));
        // The view's first report names the ground it was given: no second fetch of it.
        let pad = (43.0008, -78.789);
        assert_eq!(wanted_after_report(Some(pad), None, Some(pad)), None);
        let away = (43.05, -78.789);
        assert_eq!(wanted_after_report(Some(away), None, Some(pad)), Some(away));
        assert_eq!(
            wanted_after_report(Some(away), Some(away), Some(away)),
            Some(away)
        );
        // Back to the ground it has before the fetch for elsewhere started: that wish is dropped.
        assert_eq!(
            wanted_after_report(Some(pad), Some(away), Some(pad)),
            Some(pad)
        );
        // No view (closed): around the pad next time.
        assert_eq!(wanted_after_report(None, Some(away), Some(away)), None);
        // UB North as the station serves it: a z11 grid, 14 m of relief; 1,822 buildings.
        let pad = Some((43.0008, -78.789));
        let (key, every, text) = heightmap_log(
            &serde_json::json!({"available": true, "zoom": 11, "size": 129, "extent_m": 12000.0, "min_m": 173.4, "max_m": 187.2, "coverage": 1.0}),
            (43.0008, -78.789),
            pad,
        );
        assert_eq!(every, crate::debug_log::Every::Once);
        assert!(key.starts_with("dem-ok:"));
        assert_eq!(
            text,
            "terrain (DEM) around the pad area: zoom 11, 129x129 samples over 12.0 km, heights 173.4-187.2 m, coverage 1.00"
        );
        // With the station's exact_fraction: how much came from coarser ancestor tiles.
        let (_, _, text) = heightmap_log(
            &serde_json::json!({"available": true, "zoom": 11, "size": 129, "extent_m": 12000.0, "min_m": 176.0, "max_m": 216.2, "coverage": 1.0, "exact_fraction": 0.0}),
            (43.0008, -78.789),
            pad,
        );
        assert!(text.ends_with("coverage 1.00, exact 0.00"), "{text}");
        let (key, every, text) = heightmap_log(
            &serde_json::json!({"available": false, "reason": "no DEM tiles cached"}),
            (42.9625, -77.364),
            Some((42.98, -77.364)),
        );
        assert!(key.starts_with("dem-none:") && every == FAILURE_EVERY);
        assert!(
            text.starts_with("no terrain (DEM)")
                && text.contains("around 1.9 km S of the pad")
                && text.contains("no DEM tiles cached"),
            "{text}"
        );
        assert!(
            !text.contains("42.9") && !text.contains("77.3"),
            "no coordinates in the log: {text}"
        );
        assert_eq!(place_text(None, (1.0, 1.0)), "an unplaced area");
        assert_eq!(
            place_text(Some((43.0, -78.8)), (43.0, -77.0)),
            "146 km E of the pad"
        );
        let (_, every, text) = buildings_log(
            &serde_json::json!({"available": true, "buildings": 1822, "tiles": [{}, {}, {}]}),
            (43.0008, -78.789),
            pad,
        );
        assert_eq!(every, crate::debug_log::Every::Once);
        assert_eq!(
            text,
            "3D buildings around the pad area: 1822 buildings in 3 tiles"
        );
        assert!(
            buildings_log(
                &serde_json::json!({"available": true, "buildings": 0}),
                (1.0, 1.0),
                None
            )
            .2
            .contains("no buildings in the area")
        );
        assert!(buildings_log(&serde_json::json!({"available": false, "reason": "outside the high-detail regions"}), (1.0, 1.0), None).2.contains("outside the high-detail regions"));
        assert!(
            !usable_point(0.0, 0.0) && !usable_point(f64::NAN, 1.0) && usable_point(43.0, -78.8)
        );
    }
}
