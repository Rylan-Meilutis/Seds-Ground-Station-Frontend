//! Recording-only map. The parent supplies recorded time and selects the recording.
use crate::telemetry_dashboard::{
    dashboard_storage::MAP_DISTANCE_UNITS_STORAGE_KEY, map_3d::FlightTrack, persist,
};
use dioxus::prelude::*;
use serde_json::{Value, json};
use std::{
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
};

mod cache;
pub(crate) use cache::{ReplayTerrainCache, remember_cached_ground};

static NEXT_MAP: AtomicUsize = AtomicUsize::new(1);
const BRIDGE: &str = concat!(
    include_str!("terrain/flat_map.js"),
    "\n",
    include_str!("terrain/pane.js")
);
// Local app assets retain relative module imports on web and on native platforms.
const THREE: Asset = asset!("/station_ui/rendering/three", AssetOptions::folder());

#[component]
pub(crate) fn RecordedTerrainPane(
    pane_id: String,
    recording_id: String,
    track: Rc<FlightTrack>,
    cursor_ms: i64,
    #[props(default)] cache: Option<ReplayTerrainCache>,
    #[props(default)] bundle: Option<Rc<Value>>,
) -> Element {
    let id = use_hook(|| format!("r1-map-{}", NEXT_MAP.fetch_add(1, Ordering::Relaxed)));
    let host = id.clone();
    let retiring = id.clone();
    use_drop(move || {
        document::eval(&format!(
            "document.getElementById('{retiring}')?.r1Terrain?.dispose();"
        ));
    });
    use_effect(use_reactive!(|(recording_id, track, cache, bundle)| {
        let metric =
            persist::get_string(MAP_DISTANCE_UNITS_STORAGE_KEY).as_deref() == Some("metric");
        let host = host.clone();
        let generation = NEXT_MAP.fetch_add(1, Ordering::Relaxed);
        let source = json!({"generation":generation, "recording":recording_id, "points":track.points,"metric":metric,"mayHaveGround":bundle.is_some() || cache.is_some()});
        document::eval(&format!(
            "{BRIDGE}\nconst root=document.getElementById('{host}');if(root)window.GS26RecordedTerrain.mount(root,{source});"
        ));
        let pane = format!("document.getElementById('{host}')?.r1Terrain");
        spawn(async move {
            if let Some(file) = bundle {
                paint_ground(&pane, generation, None, &file, None).await;
            } else if let Some(cache) = cache {
                watch_cache(pane, generation, cache).await;
                return;
            }
            document::eval(&format!(
                "const p={pane};if(p?.generation==={generation})p.complete();"
            ));
        });
    }));
    let cursor_host = id.clone();
    use_effect(use_reactive!(|cursor_ms| {
        document::eval(&format!(
            "const e=document.getElementById('{cursor_host}');if(e){{e.dataset.cursorMs='{cursor_ms}';e.r1Terrain?.seek({cursor_ms});}}"
        ));
    }));
    rsx! {
        button {
            id:"{id}-follow", r#type:"button", class:"gs-btn gs-btn--ghost", "data-terrain-follow":"",
            aria_controls:"{id}", aria_describedby:"{id}-note", aria_pressed:"false", hidden:true,
            "Follow"
        }
        div { id:"{id}", "data-r1-terrain": pane_id,
            div { "data-terrain-frame":"",
                div { "data-terrain-surface":"", role:"img", aria_label:"Recorded 3D track",
                    aria_keyshortcuts:"ArrowLeft ArrowRight" }
                div { "data-terrain-bar":"",
                    div { "data-terrain-readings":"",
                        span { "data-terrain-chip":"altitude", hidden:true }
                        span { "data-terrain-chip":"speed", hidden:true }
                    }
                    span { "data-terrain-chip":"north", hidden:true, aria_label:"North", "N "
                        span { "data-terrain-bearing":"", aria_hidden:true, style:"display:inline-block", "↑" }
                    }
                }
            }
            p { id:"{id}-note", class:"gs-lead", "data-terrain-note":"", "No recorded position at this time." }
            div { "data-terrain-credits":"", hidden:true,
                span { "data-terrain-sources":"", role:"note", aria_label:"Map attribution" }
            }
        }
    }
}

/// The mounted pane selects a covering area from this station's bounded C13 index.
/// It requests a new scene only on a coverage transition, and coalesces rapid seeks.
async fn watch_cache(pane: String, generation: usize, cache: ReplayTerrainCache) {
    let coverage = Rc::new(cache.coverage().await);
    let centres: Vec<_> = coverage.iter().map(cache::Ground::centre).collect();
    let mut watcher = document::eval(&format!(
        "const p={pane};if(p?.generation==={generation}){{
            await new Promise(done=>p.watchCache({},msg=>dioxus.send(msg),done));
        }}dioxus.send(null);",
        json!(centres)
    ));
    while let Ok(Some((ticket, area, lat, lon))) =
        watcher.recv::<Option<(usize, usize, f64, f64)>>().await
    {
        let cache = cache.clone();
        let coverage = Rc::clone(&coverage);
        let pane = pane.clone();
        spawn(async move {
            if let Some(area) = coverage.get(area)
                && area.distance(lat, lon).is_some()
                && let Some(extras) = cache.read_area(area).await
            {
                paint_ground(&pane, generation, Some(ticket), &extras, Some(cache.base())).await;
            }
            document::eval(&format!(
                "const p={pane};if(p?.generation==={generation})p.complete({ticket});"
            ));
        });
    }
}

async fn paint_ground(
    pane: &str,
    generation: usize,
    ticket: Option<usize>,
    extras: &Value,
    base: Option<&str>,
) {
    let local_modules = json!(THREE.to_string());
    let ticket = json!(ticket);
    let prepare = format!(
        "const p={pane};return p?.generation==={generation}?await p.prepare({local_modules},{extras},{ticket}):[];"
    );
    let Ok(tiles) = document::eval(&prepare).join::<Vec<[u32; 3]>>().await else {
        return;
    };
    if tiles.is_empty() || tiles.len() > 36 {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let native = if let Some(owner) = base.map(str::to_owned) {
        tokio::task::spawn_blocking(move || {
            use base64::Engine;
            let mut retained = 0;
            let images: Vec<_> = tiles
                .iter()
                .map(|&[z, x, y]| {
                    if z > 22 || x >= 1 << z || y >= 1 << z {
                        return None;
                    }
                    let bytes = crate::read_cached_tile(&owner, z, x, y)?;
                    if bytes.is_empty()
                        || bytes.len() > 2 * 1024 * 1024
                        || retained + bytes.len() > 8 * 1024 * 1024
                    {
                        return None;
                    }
                    retained += bytes.len();
                    Some(base64::engine::general_purpose::STANDARD.encode(bytes))
                })
                .collect();
            json!(images)
        })
        .await
        .unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    #[cfg(target_arch = "wasm32")]
    let native = Value::Null;
    let paint = format!(
        "const p={pane};if(p?.generation==={generation})await p.paintGround({},{native},{ticket});return true;",
        json!(base)
    );
    let _ = document::eval(&paint).join::<bool>().await;
}
