//! Portable offline replay HTML export.
use super::*;

/// Save a complete portable replay, without a subsequent backend request.
pub(in crate::telemetry_dashboard) async fn save_replay_file(
    value: &serde_json::Value,
    standalone: bool,
    owner: std::rc::Rc<ExportOwner>,
) -> Result<String, String> {
    owner.check()?;
    let contents = if standalone {
        portable_replay_html(value)?
    } else {
        serde_json::to_string(value).map_err(|e| e.to_string())?
    };
    let extension = if standalone { "html" } else { "json" };
    if contents.len() > 64 * 1024 * 1024 {
        return Err("Replay exceeds 64 MiB. Select a smaller recording.".into());
    }
    owner.check()?;
    #[cfg(target_arch = "wasm32")]
    {
        let sequence = js_sys::Array::new();
        sequence.push(&wasm_bindgen::JsValue::from_str(&contents));
        let blob = web_sys::Blob::new_with_str_sequence(&sequence)
            .map_err(|_| "Cannot create replay file")?;
        save_browser_blob(&owner, &blob, &format!("recording.seds-replay.{extension}"))?;
        Ok("Replay exported. Import this file without a station connection.".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let directory = dirs::download_dir()
            .or_else(dirs::document_dir)
            .ok_or("No Downloads or Documents directory")?;
        let mut output =
            local_file::Output::create(&directory, &format!("recording.seds-replay.{extension}"))
                .map_err(|e| e.to_string())?;
        output
            .write(contents.as_bytes())
            .map_err(|e| e.to_string())?;
        owner.check()?;
        let path = output
            .finish(|| owner.check().map_err(std::io::Error::other))
            .map_err(|e| e.to_string())?;
        owner.check()?;
        Ok(format!("Replay saved to {}", path.display()))
    }
}

/// Puts the station's terrain around the recorded track into a standalone
/// replay (`replay_terrain`): the heightmap, then imagery tiles up to the cap.
/// Returns what it added, in words for the export status. A station without
/// terrain there, or an unreachable terrain route, leaves the file as it was.
pub(in crate::telemetry_dashboard) async fn embed_standalone_terrain(
    file: &mut serde_json::Value,
    owner: std::rc::Rc<ExportOwner>,
) -> Result<String, String> {
    use super::super::replay_terrain::{
        STANDALONE_BUILDINGS_MAX, STANDALONE_BUILDINGS_MAX_BYTES, STANDALONE_TERRAIN_MAX_BYTES,
        TILE_MAX_BYTES, buildings_path, embed, embed_extras, heightmap_path, near_heightmap_path,
    };
    let Some(path) = heightmap_path(file) else {
        return Ok("No terrain: the recording has no GPS fix.".into());
    };
    let heightmap = saved_json::<serde_json::Value>(&path, owner.clone())
        .await
        .unwrap_or(serde_json::Value::Null);
    owner.check()?;
    let embedded = embed(file, heightmap, STANDALONE_TERRAIN_MAX_BYTES, |tile| {
        let owner = owner.clone();
        async move { saved_bytes(&tile, owner, TILE_MAX_BYTES).await.ok() }
    })
    .await;
    owner.check()?;
    // The 3D map's finer near grid and the station's buildings, as the app's replay shows them.
    let mut near = None;
    if embedded.heightmap
        && let Some(path) = near_heightmap_path(file)
    {
        near = saved_json::<serde_json::Value>(&path, owner.clone())
            .await
            .ok();
        owner.check()?;
    }
    let mut buildings = None;
    if let Some(path) = buildings_path(file, STANDALONE_BUILDINGS_MAX) {
        buildings = saved_json::<serde_json::Value>(&path, owner.clone())
            .await
            .ok();
        owner.check()?;
    }
    let (_, count) = embed_extras(file, near, buildings, STANDALONE_BUILDINGS_MAX_BYTES);
    Ok(match count {
        Some(n) if n > 0 => format!("{} {n} buildings included.", embedded.note()),
        _ => embedded.note(),
    })
}

/// The standalone file carries its player, data and config. It runs from file://
/// without a web server, login, external models, scripts or network requests.
pub(in crate::telemetry_dashboard) fn offline_replay_script() -> Result<String, String> {
    // Every module is shipped with the app/export. Imported recording files
    // cannot select executable URLs or replace these assets.
    let assets = serde_json::json!({
        "core":include_str!("../../../../station_ui/rendering/three/three.core.js"),
        "three":include_str!("../../../../station_ui/rendering/three/three.module.js"),
        "scene":include_str!("../../../../station_ui/rendering/three/replay-scene.js"),
        "software":include_str!("../../../../station_ui/rendering/three/software-renderer.js"),
        "terrain":include_str!("../../../../station_ui/rendering/three/terrain.js"),
        "buildings":include_str!("../../../../station_ui/rendering/three/buildings.js"),
        "license":include_str!("../../../../station_ui/rendering/three/LICENSE")
    });
    let assets = serde_json::to_string(&assets)
        .map_err(|e| e.to_string())?
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    let viewer = include_str!("../../../../station_ui/rendering/three/offline-replay.js");
    Ok(format!(
        r#"if(!globalThis.GSLoadReplay3D){{
const assets={assets};let loading;const urls=[];
const moduleURL=text=>{{const url=URL.createObjectURL(new Blob([text],{{type:'text/javascript'}}));urls.push(url);return url;}};
globalThis.GSReplay3DLicense=assets.license;
globalThis.GSLoadReplay3D=()=>loading||=(async()=>{{
 const core=moduleURL(assets.core);
 const three=moduleURL(assets.three.replaceAll("'./three.core.js'",JSON.stringify(core)));
 const scene=moduleURL(assets.scene);
 const software=moduleURL(assets.software.replaceAll("'./three.module.js'",JSON.stringify(three)));
 const terrain=moduleURL(assets.terrain.replaceAll("'./replay-scene.js'",JSON.stringify(scene)));
 const [T,visuals,fallback]=await Promise.all([import(three),import(scene),import(software)]);
 const buildings=moduleURL(assets.buildings);
 return {{T,...visuals,SoftwareRenderer:fallback.SoftwareRenderer,loadTerrain:()=>import(terrain),loadBuildings:()=>import(buildings)}};
}})();
addEventListener('pagehide',()=>{{for(const url of urls)URL.revokeObjectURL(url);}},{{once:true}});
}}
{viewer}"#
    ))
}

pub(super) fn portable_replay_html(value: &serde_json::Value) -> Result<String, String> {
    let data = serde_json::to_string(value)
        .map_err(|e| e.to_string())?
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    let viewer = offline_replay_script()?;
    let diagnostic_viewer = include_str!("../recording_diagnostics.js");
    Ok(format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Saved vehicle replay</title><style>body{{font:16px system-ui;background:#101827;color:#f1f5f9;margin:20px;max-width:1100px}}button,select,input{{font:inherit;min-height:44px;margin:4px}}button,select{{background:#1e293b;color:white;border:1px solid #64748b;border-radius:6px;padding:6px 12px}}label{{display:block}}#import{{box-sizing:border-box;max-width:calc(100% - 8px)}}svg text{{font-family:system-ui}}</style><h1>Saved vehicle replay</h1><label>Import another portable JSON replay <input id="import" type="file" accept=".json"></label><p id="status" role="status"></p><main id="replay"></main><section id="diagnostics"></section><script type="application/json" id="recording">{data}</script><script>{viewer}
{diagnostic_viewer}
let player,diagnosticViewer;function load(text){{const next=GSOfflineReplay.validate(text);GSRecordedDiagnostics.validate(next);player?.dispose();diagnosticViewer?.dispose();player=GSOfflineReplay.mount(document.getElementById('replay'),next);diagnosticViewer=GSRecordedDiagnostics.mount(document.getElementById('diagnostics'),next);document.getElementById('status').textContent='Offline file · no backend connection';}}load(document.getElementById('recording').textContent);document.getElementById('import').onchange=async e=>{{try{{const file=e.target.files[0];if(!file)return;if(file.size>GSOfflineReplay.MAX_BYTES)throw Error('Replay exceeds 64 MiB.');load(await file.text());}}catch(error){{document.getElementById('status').textContent='Import failed: '+error.message;}}}};</script></html>"#
    ))
}

#[cfg(test)]
#[test]
fn portable_html_embeds_config_and_escapes_script_end_from_saved_labels() {
    let value = serde_json::json!({"format":"seds-replay","schema":{"unit":"psi"},"valve_mappings":[{"label":"</script><script>bad()"}]});
    let html = portable_replay_html(&value).unwrap();
    assert!(!html.contains("</script><script>bad()"));
    assert!(html.contains("\\u003c/script>"));
    assert!(html.contains("Offline file · no backend connection"));
    assert!(html.contains("const MAX_BYTES"));
}

#[cfg(test)]
#[test]
fn offline_three_assets_and_license_are_embedded_without_recording_supplied_code() {
    let script = offline_replay_script().unwrap();
    let encoded = script
        .split("const assets=")
        .nth(1)
        .unwrap()
        .split(";let loading;")
        .next()
        .unwrap();
    let assets: serde_json::Value = serde_json::from_str(encoded).unwrap();
    assert!(
        assets["license"]
            .as_str()
            .unwrap()
            .contains("Permission is hereby granted")
    );
    assert!(assets["core"].as_str().unwrap().contains("class Vector3"));
    assert!(
        assets["scene"]
            .as_str()
            .unwrap()
            .contains("ReplayMotorStand")
    );
    assert!(script.contains("URL.createObjectURL(new Blob"));
    assert!(!script.contains("</script>"));
    let html =
        portable_replay_html(&serde_json::json!({"label":"</script>\u{2028}\u{2029}"})).unwrap();
    assert!(!html.contains("</script>\u{2028}"));
    assert!(!html.contains('\u{2028}'));
    assert!(!html.contains('\u{2029}'));
    assert!(html.contains("\\u003c/script>\\u2028\\u2029"));
}

#[cfg(test)]
#[test]
fn actual_offline_html_export_contains_roundtrip_configuration_and_saved_samples() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/offline-flight.json"
    ))
    .unwrap();
    let html = portable_replay_html(&data).unwrap();
    let encoded = html
        .split("id=\"recording\">")
        .nth(1)
        .unwrap()
        .split("</script>")
        .next()
        .unwrap();
    let restored: serde_json::Value = serde_json::from_str(encoded).unwrap();
    assert_eq!(restored, data);
    if let Some(path) = std::env::var_os("GS_REPLAY_HTML_PROOF") {
        std::fs::write(path, html).unwrap();
    }
}

#[cfg(test)]
#[test]
fn actual_inverted_valve_export_keeps_saved_labels_and_raw_values() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/offline-valve-semantics.json"
    ))
    .unwrap();
    let html = portable_replay_html(&data).unwrap();
    let encoded = html
        .split("id=\"recording\">")
        .nth(1)
        .unwrap()
        .split("</script>")
        .next()
        .unwrap();
    let restored: serde_json::Value = serde_json::from_str(encoded).unwrap();
    assert_eq!(restored, data);
    assert_eq!(restored["valve_mappings"][0]["true_label"], "Closed");
    assert_eq!(restored["valve_mappings"][2]["true_label"], "On");
    assert_eq!(restored["samples"][0]["values"][6], 2);
    if let Some(path) = std::env::var_os("GS_REPLAY_INVERTED_HTML_PROOF") {
        std::fs::write(path, html).unwrap();
    }
}

/// The standalone HTML of a flight with the station's terrain embedded
/// (`replay_terrain::embed`): the fixture heightmap and a 256 px imagery tile
/// for every tile the scene paints. `GS_REPLAY_TERRAIN_HTML_PROOF` saves it for
/// `tests/standalone-terrain-browser.mjs`.
#[cfg(test)]
#[test]
fn standalone_html_export_carries_terrain_and_imagery() {
    let mut data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/backend-contract/replay-export/flight.json"
    ))
    .unwrap();
    for (field, empty) in [
        ("schema", serde_json::json!({})),
        (
            "view_config",
            serde_json::json!({"stages": [], "ground_systems": []}),
        ),
        ("layout", serde_json::json!({})),
        ("valve_mappings", serde_json::json!([])),
    ] {
        if data[field].is_null() {
            data[field] = empty;
        }
    }
    let heightmap: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/backend-contract/terrain/heightmap.json"
    ))
    .unwrap();
    let path = super::super::replay_terrain::heightmap_path(&data).unwrap();
    assert!(
        path.starts_with("/api/terrain/heightmap?lat=31.757998&lon=-102.046028&extent_m="),
        "{path}"
    );
    // A green-brown 256 px PNG with a grid line, as a stand-in for station imagery.
    let mut tile = Vec::new();
    image::RgbImage::from_fn(256, 256, |x, y| {
        if x == 0 || y == 0 {
            image::Rgb([60, 60, 40])
        } else {
            image::Rgb([150, 140, 90])
        }
    })
    .write_to(
        &mut std::io::Cursor::new(&mut tile),
        image::ImageFormat::Png,
    )
    .unwrap();
    let embedded = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(super::super::replay_terrain::embed(
            &mut data,
            heightmap.clone(),
            super::super::replay_terrain::STANDALONE_TERRAIN_MAX_BYTES,
            |_| std::future::ready(Some(tile.clone())),
        ));
    assert!(
        embedded.heightmap
            && embedded.tiles == super::super::replay_terrain::imagery_tiles(&heightmap).len()
    );
    // The finer near grid (the inner quarter of the same square) and v2 buildings by the pad.
    let mut near = heightmap.clone();
    near["extent_m"] = serde_json::json!(heightmap["extent_m"].as_f64().unwrap() / 4.0);
    let buildings = synthetic_v2_buildings(31.758, -102.046);
    let (near_added, count) = super::super::replay_terrain::embed_extras(
        &mut data,
        Some(near.clone()),
        Some(buildings.clone()),
        super::super::replay_terrain::STANDALONE_BUILDINGS_MAX_BYTES,
    );
    assert!(near_added && count == buildings["buildings"].as_u64());
    let html = portable_replay_html(&data).unwrap();
    let encoded = html
        .split("id=\"recording\">")
        .nth(1)
        .unwrap()
        .split("</script>")
        .next()
        .unwrap();
    let restored: serde_json::Value = serde_json::from_str(encoded).unwrap();
    assert_eq!(restored["replay_extras"]["terrain"], heightmap);
    assert_eq!(restored["replay_extras"]["terrain_near"], near);
    assert_eq!(restored["replay_extras"]["buildings"], buildings);
    assert_eq!(
        restored["replay_extras"]["terrain_tiles"]
            .as_object()
            .unwrap()
            .len(),
        embedded.tiles
    );
    // The scene's terrain and buildings modules travel in the file too.
    assert!(html.contains("loadTerrain:()=>import(terrain)") && html.contains("decodeHeightmap"));
    assert!(
        html.contains("loadBuildings:()=>import(buildings)") && html.contains("BuildingsLayer")
    );
    // The player and its modules (three.js and the rest), plus the buildings module.
    let buildings_module =
        include_str!("../../../../station_ui/rendering/three/buildings.js").len();
    // terrain.js grew by its far field (the horizon rings) and its tile cache: 16 KiB more.
    let far_field_and_tile_cache = 16 * 1024;
    // ... and by the clipmap (imagery detail under the camera) and the finer DEM block that
    // follows the camera: 24 KiB of code a standalone file carries but does not run (it draws
    // only the tiles it embeds).
    let clipmap = 24 * 1024;
    // ... and by the tone match and the outer blend across imagery zooms (one colour, no seams)
    // and the clipmap's wrapped, budgeted uploads: 20 KiB.
    let tone_and_blend = 20 * 1024;
    // three.js r180 -> r187: three.core.js and three.module.js grew by 133 KiB as the
    // JSON strings the file carries them in.
    let three_r187 = 136 * 1024;
    // replay-scene.js took the 3D map's camera and view-switch math (out of map-3d.js, which
    // was at the line limit): 4 KiB as a JSON string.
    let map_view_math = 4 * 1024;
    // ... and the 2D/3D surface handoff (the previous view stays until the next one has
    // imagery) and the compass-up camera step: 6 KiB as a JSON string.
    let view_handoff = 6 * 1024;
    assert!(
        html.len()
            < data.to_string().len()
                + 2 * 1024 * 1024
                + 400_000
                + buildings_module
                + far_field_and_tile_cache
                + clipmap
                + tone_and_blend
                + three_r187
                + map_view_math
                + view_handoff
                + 4096,
        "terrain stays within its cap: html {} data {}",
        html.len(),
        data.to_string().len()
    );
    if let Some(path) = std::env::var_os("GS_REPLAY_TERRAIN_HTML_PROOF") {
        std::fs::write(path, html).unwrap();
    }
}

/// A `gs26.buildings` v2 reply of a few houses, sheds and a glass block in
/// the z15 tile holding (lat, lon) (the station's encoding, synthetic).
#[cfg(test)]
pub(crate) fn synthetic_v2_buildings(lat: f64, lon: f64) -> serde_json::Value {
    use base64::Engine;
    let n = 2f64.powi(15);
    let rad = lat.to_radians();
    let fx = (lon + 180.0) / 360.0 * n;
    let fy = (1.0 - (rad.tan() + 1.0 / rad.cos()).ln() / std::f64::consts::PI) / 2.0 * n;
    let (x, y) = (fx.floor(), fy.floor());
    let (px, py) = (((fx - x) * 4096.0) as i64, ((fy - y) * 4096.0) as i64);
    let mut out = b"GSB2".to_vec();
    let varint = |out: &mut Vec<u8>, mut v: u64| {
        while v >= 0x80 {
            out.push((v as u8) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    };
    let zig = |v: i64| ((v << 1) ^ (v >> 63)) as u64;
    // (dx, dy) of the north-west corner from the pad in tile units (~0.2 m), size, height (dm).
    let list = [
        (150, -100, 60, 80, 70),
        (-260, 120, 120, 70, 90),
        (300, 260, 200, 160, 450),
        (-200, -300, 90, 90, 40),
    ];
    varint(&mut out, list.len() as u64);
    for (dx, dy, w, h, top) in list {
        varint(&mut out, top);
        varint(&mut out, 0);
        varint(&mut out, 4);
        let (mut lx, mut ly) = (0i64, 0i64);
        for (cx, cy) in [(0, 0), (w, 0), (w, h), (0, h)] {
            let (qx, qy) = (px + dx + cx, py + dy + cy);
            varint(&mut out, zig(qx - lx));
            varint(&mut out, zig(qy - ly));
            (lx, ly) = (qx, qy);
        }
    }
    // A brick house with a gabled roof of red tiles, a white-sided house, a glass
    // office of four levels with a flat roof, and an untagged shed.
    out.extend([
        0b0010_1001,
        1,
        1,
        2,
        0b1100_0011,
        1,
        2,
        0xf0,
        0xee,
        0xe8,
        0x8b,
        0x3a,
        0x2a,
        0b0000_1011,
        3,
        4,
        3,
        0,
    ]);
    serde_json::json!({"available": true, "format": "gs26.buildings", "version": 1, "encoding": "gs26-bldg-v2-base64",
        "tile_zoom": 15, "extent": 4096, "lat_deg": lat, "lon_deg": lon, "radius_m": 1500.0, "buildings": list.len(),
        "truncated": false, "appearance_tiles": 1, "tiles": [{"x": x as u64, "y": y as u64, "count": list.len(),
        "data": base64::engine::general_purpose::STANDARD.encode(&out)}], "source": "synthetic",
        "attribution": "Buildings: © OpenStreetMap contributors", "license": "test"})
}
