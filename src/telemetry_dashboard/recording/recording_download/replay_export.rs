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
        STANDALONE_TERRAIN_MAX_BYTES, TILE_MAX_BYTES, embed, heightmap_path,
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
    Ok(embedded.note())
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
 return {{T,...visuals,SoftwareRenderer:fallback.SoftwareRenderer,loadTerrain:()=>import(terrain)}};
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
    assert_eq!(
        restored["replay_extras"]["terrain_tiles"]
            .as_object()
            .unwrap()
            .len(),
        embedded.tiles
    );
    // The scene's terrain module travels in the file too.
    assert!(html.contains("loadTerrain:()=>import(terrain)") && html.contains("decodeHeightmap"));
    assert!(
        html.len() < data.to_string().len() + 2 * 1024 * 1024 + 400_000,
        "terrain stays within its cap"
    );
    if let Some(path) = std::env::var_os("GS_REPLAY_TERRAIN_HTML_PROOF") {
        std::fs::write(path, html).unwrap();
    }
}
