//! Recording-only map. The parent supplies recorded time and selects the recording.
use crate::telemetry_dashboard::map_3d::FlightTrack;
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
        let host = host.clone();
        let generation = NEXT_MAP.fetch_add(1, Ordering::Relaxed);
        let source = json!({"generation":generation, "recording":recording_id, "points":track.points,"mayHaveGround":bundle.is_some() || cache.is_some()});
        document::eval(&format!(
            "{BRIDGE}\nconst root=document.getElementById('{host}');if(root)window.GS26RecordedTerrain.mount(root,{source});"
        ));
        let origin = track
            .points
            .iter()
            .find(|p| {
                crate::geo_position::valid_lat_lon(p.latitude, p.longitude)
                    && (-20_000.0..=10_000_000.0).contains(&p.altitude_m)
                    && p.latitude.abs() <= 85.05113
            })
            .map(|p| (p.latitude, p.longitude));
        spawn(async move {
            let pane = format!("document.getElementById('{host}')?.r1Terrain");
            let load = async {
                let Some((lat, lon)) = origin else { return };
                let (extras, base) = if let Some(file) = bundle {
                    (file, None)
                } else if let Some(cache) = cache {
                    let Some(cached) = cache.ground(lat, lon).await else {
                        return;
                    };
                    (Rc::new(cached), Some(cache.base().to_owned()))
                } else {
                    return;
                };
                let local_modules = json!(THREE.to_string());
                let prepare = format!(
                    "const p={pane};return p?.generation==={generation}?await p.prepare({local_modules},{extras}):[];"
                );
                let Ok(tiles) = document::eval(&prepare).join::<Vec<[u32; 3]>>().await else {
                    return;
                };
                if tiles.is_empty() || tiles.len() > 36 {
                    return;
                }
                #[cfg(not(target_arch = "wasm32"))]
                let native = if let Some(owner) = base.clone() {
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
                    "const p={pane};if(p?.generation==={generation})await p.paintGround({},{native});return true;",
                    json!(base)
                );
                let _ = document::eval(&paint).join::<bool>().await;
            };
            load.await;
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
        div { id, "data-r1-terrain": pane_id, style:"min-width:0;max-width:100%;",
            div { "data-terrain-surface":"", role:"img", aria_label:"Recorded 3D track", aria_keyshortcuts:"ArrowLeft ArrowRight",
                style:"position:relative;width:100%;height:clamp(14rem,36vh,34rem);overflow:hidden;" }
            p { class:"gs-lead", "data-terrain-note":"", "No recorded position at this time." }
            details { "data-terrain-credits":"", hidden:true,
                summary { "Map attribution" }
                p { "data-terrain-sources":"" }
            }
        }
    }
}
