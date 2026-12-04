//! Saved-replay valve mappings, replay file export and offline replay import.
use super::*;

/// The persisted VALVE_STATE order from telemetry_task, used only when the
/// layout has no VALVE_STATE block. When it has one, a portable file carries
/// exactly the valves the layout names (labels and state words from the
/// layout, this table filling gaps); the offline viewer never guesses order.
pub(super) fn saved_valve_mappings(layout: &serde_json::Value) -> serde_json::Value {
    let table = serde_json::json!([
        {"label":"Pilot valve","data_type":"VALVE_STATE","index":0,"true_label":"Open","false_label":"Closed"},
        {"label":"Normally-open valve","data_type":"VALVE_STATE","index":1,"true_label":"Open","false_label":"Closed"},
        {"label":"Dump valve","data_type":"VALVE_STATE","index":2,"true_label":"Open","false_label":"Closed"},
        {"label":"Igniter","data_type":"VALVE_STATE","index":3,"true_label":"On","false_label":"Off"},
        {"label":"Nitrogen valve","data_type":"VALVE_STATE","index":4,"true_label":"Open","false_label":"Closed"},
        {"label":"Nitrous valve","data_type":"VALVE_STATE","index":5,"true_label":"Open","false_label":"Closed"},
        {"label":"Plumbing","data_type":"VALVE_STATE","index":6,"true_label":"Retracted","false_label":"Extended"}
    ]);
    fn labels(
        value: &serde_json::Value,
        table: &serde_json::Value,
        mappings: &mut BTreeMap<u64, serde_json::Value>,
    ) {
        if value["data_type"] == "VALVE_STATE"
            && let Some(items) = value
                .get("valves")
                .and_then(|v| v.as_array())
                .or_else(|| value.get("items").and_then(|v| v.as_array()))
        {
            for (ordinal, item) in items.iter().enumerate() {
                if let Some(index) = item["index"].as_u64().filter(|i| *i < 128) {
                    let mapping=mappings.entry(index).or_insert_with(|| table.get(index as usize).cloned().unwrap_or_else(||
                        serde_json::json!({"label":format!("Valve {index}"),"data_type":"VALVE_STATE","index":index,"true_label":"Open","false_label":"Closed"})));
                    if let Some(label) = item["label"]
                        .as_str()
                        .filter(|s| !s.is_empty() && s.len() <= 128)
                    {
                        mapping["label"] = label.into();
                    }
                    let labels = value
                        .get("valve_labels")
                        .and_then(|v| v.get(ordinal))
                        .filter(|v| v.is_object())
                        .or_else(|| value.get("boolean_labels"));
                    if let Some(labels) = labels {
                        for field in ["true_label", "false_label", "unknown_label"] {
                            if let Some(text) = labels[field]
                                .as_str()
                                .filter(|s| !s.is_empty() && s.len() <= 128)
                            {
                                mapping[field] = text.into();
                            }
                        }
                    }
                }
            }
        }
        match value {
            serde_json::Value::Object(m) => {
                for child in m.values() {
                    labels(child, table, mappings);
                }
            }
            serde_json::Value::Array(a) => {
                for child in a {
                    labels(child, table, mappings);
                }
            }
            _ => {}
        }
    }
    let mut mappings = BTreeMap::new();
    labels(layout, &table, &mut mappings);
    if mappings.is_empty() {
        table
    } else {
        serde_json::Value::Array(mappings.into_values().collect())
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn ReplayFileExport(recording: String) -> Element {
    let mut standalone = use_signal(|| true);
    let mut busy = use_signal(|| false);
    let mut status = use_signal(String::new);
    let lifetime = super::super::recording_download::use_export_lifetime();
    rsx! { div {style:"min-width:0;max-width:100%;",
        label {style:"display:flex;flex-wrap:wrap;align-items:center;gap:6px;min-width:0;", "Replay file format " select {style:"min-width:0;max-width:100%;box-sizing:border-box;",value:if standalone(){"html"}else{"json"},onchange:move |e|standalone.set(e.value()=="html"),option {value:"html","Offline HTML — opens without an app or server"}option {value:"json","Portable JSON — import into replay"}}}
        button {style:"max-width:100%;white-space:normal;margin-top:8px;",disabled:recording.is_empty() || busy(),onclick:move |_| {
            let lifetime=lifetime.clone();
            let owner=match super::super::recording_download::ExportOwner::capture_selected(move||lifetime.load(std::sync::atomic::Ordering::Acquire)){Ok(owner)=>owner,Err(error)=>{status.set(error);return;}};
            let id=recording.clone();let html=standalone();busy.set(true);status.set("Preparing portable replay…".into());
            spawn(async move {
                let result=async {
                    let mut file=super::super::recording_download::saved_json::<serde_json::Value>(&format!("/api/recordings/{}/replay/export",percent_component(&id)),owner.clone()).await?;
                    let export_visual_config=file["view_config"].is_null()||file["layout"].is_null();
                    if file["view_config"].is_null(){file["view_config"]=super::super::recording_download::saved_json::<serde_json::Value>("/api/vehicle_visualization",owner.clone()).await?;}
                    if file["layout"].is_null(){file["layout"]=super::super::recording_download::saved_json::<serde_json::Value>("/api/layout",owner.clone()).await?;}
                    // Optional, so the file names its boards when opened with no station.
                    if file["boards"].is_null() && let Ok(boards)=super::super::recording_download::saved_json::<serde_json::Value>("/api/boards",owner.clone()).await {file["boards"]=boards["boards"].clone();}
                    file["mode"]=if file["layout"]["test_fire_mode"].as_bool()==Some(true){"test_fire"}else{"flight"}.into();
                    if file["valve_mappings"].is_null(){file["valve_mappings"]=saved_valve_mappings(&file["layout"]);}
                    // The station's vehicle as drawn now (the offline player validates it; absent draws the generic rocket).
                    if file["vehicle_geometry"].is_null()&&let Some(g)=super::super::vehicle_geometry::station_json_now().and_then(|t|serde_json::from_str::<serde_json::Value>(&t).ok()){file["vehicle_geometry"]=g;}
                    if export_visual_config&&!file["sd_provenance"].is_null(){file["configuration_provenance"]="Imported source schema/configuration retained; missing view/layout supplied from station at export.".into();}
                    if file["configuration_provenance"].is_null(){file["configuration_provenance"]="Station configuration at export; not a claim of historical capture-time configuration.".into();}
                    // A standalone file carries its own terrain and imagery (capped); nothing else can supply it offline.
                    let terrain=if html {Some(super::super::recording_download::embed_standalone_terrain(&mut file,owner.clone()).await?)} else {None};
                    let saved=super::super::recording_download::save_replay_file(&file,html,owner.clone()).await?;
                    Ok::<String,String>(match terrain {Some(note)=>format!("{saved} {note}"),None=>saved})
                }.await;
                if owner.is_current(){status.set(result.unwrap_or_else(|e:String|format!("Replay export failed: {e}")));}busy.set(false);
            });
        },if busy(){"Preparing replay…"}else{"Export portable replay (all saved channels)"}}
        p {role:"status","{status}"}
    }}
}

#[component]
pub(super) fn OfflineReplayImport() -> Element {
    let mut message = use_signal(String::new);
    let id = use_hook(|| VIEWER_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    rsx! { section {style:"padding:12px;border:1px solid #64748b;border-radius:10px;margin-bottom:16px;",
        crate::telemetry_dashboard::settings::info_modal::InfoHeading {title:"Import an offline replay".to_string(),info:"Open a portable .seds-replay.json file. Samples, units, schema and valve mappings come from that file; no station connection is needed.".to_string()}
        input {r#type:"file",accept:".json,.seds-replay.json",aria_label:"Import offline replay file",onchange:move |event| {
            let Some(file)=event.files().first().cloned() else{return;};
            spawn(async move {
                let result=async {
                    if file.size()>64*1024*1024{return Err("Replay exceeds 64 MiB.".to_string());}
                    let bytes=file.read_bytes().await.map_err(|e|e.to_string())?;
                    if bytes.len()>64*1024*1024{return Err("Replay exceeds 64 MiB.".to_string());}
                    let text=std::str::from_utf8(&bytes).map_err(|e|e.to_string())?;
                    let encoded=serde_json::to_string(text).map_err(|e|e.to_string())?;
                    let script=format!("{}\nconst root=document.getElementById('offline-replay-{id}');root.__player?.dispose();root.__player=GSOfflineReplay.mount(root,{encoded});return 'Offline replay loaded.';",super::super::recording_download::offline_replay_script()?);
                    document::eval(&script).join::<String>().await.map_err(|e|e.to_string())
                }.await;
                message.set(result.unwrap_or_else(|e:String|format!("Import failed: {e}")));
            });
        }}
        p {role:"status","{message}"}
        div {id:"offline-replay-{id}",style:"min-width:0;"}
    }}
}

#[cfg(test)]
#[test]
fn portable_valve_mapping_keeps_configured_names_and_state_words() {
    let layout = serde_json::json!({"data_type":"VALVE_STATE","valves":null,"items":[{"index":1,"label":"Saved vent"}],"valve_labels":[{"true_label":"Opened","false_label":"Shut","unknown_label":"No saved sample"}]});
    let mappings = saved_valve_mappings(&layout);
    assert_eq!(
        mappings.as_array().unwrap().len(),
        1,
        "only the valve the layout names"
    );
    assert_eq!(mappings[0]["index"], 1);
    assert_eq!(mappings[0]["label"], "Saved vent");
    assert_eq!(mappings[0]["false_label"], "Shut");
    assert_eq!(mappings[0]["unknown_label"], "No saved sample");
    let fallback = saved_valve_mappings(&serde_json::json!({}));
    assert_eq!(
        fallback.as_array().unwrap().len(),
        7,
        "no VALVE_STATE block: the built-in order"
    );
    assert_eq!(fallback[4]["label"], "Nitrogen valve");
}

#[cfg(test)]
#[test]
fn portable_valve_mapping_follows_the_station_layout() {
    let layout = crate::backend_contract::fixture("replay-export/flight")["layout"].clone();
    let mappings = saved_valve_mappings(&layout);
    let rows = mappings.as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|m| m["index"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [0, 1, 2, 3, 4, 5, 6]
    );
    assert_eq!(
        rows[1]["label"], "Vent",
        "the layout's VALVE_STATE widget names, not the built-in table"
    );
    assert_eq!(rows[6]["label"], "Fill Lines");
    // Another vehicle's valve beyond the built-in seven keeps its own name.
    let other =
        serde_json::json!({"data_type":"VALVE_STATE","valves":[{"index":9,"label":"Main LOX"}]});
    let mapped = saved_valve_mappings(&other);
    assert_eq!(mapped.as_array().unwrap().len(), 1);
    assert_eq!(
        (mapped[0]["index"].as_u64(), mapped[0]["label"].as_str()),
        (Some(9), Some("Main LOX"))
    );
}
