//! Saved-replay valve mappings and replay file export.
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

const REPLAY_FORMATS: [(&str, &str); 2] = [("html", "Offline HTML"), ("json", "Portable JSON")];

fn replay_format_choices(mut standalone: Signal<bool>) -> Element {
    use crate::telemetry_dashboard::list_keys;
    let current = standalone();
    rsx! {
        div { class: "gs26-replay-format", role: "group", aria_label: "Replay file format",
            strong { "Replay file format" }
            div { class: "gs-btn-row",
                for (format_key, (id, name)) in list_keys::keyed(REPLAY_FORMATS, |(id, _)| id.to_string()) {
                    {
                        let html = id == "html";
                        let pressed = current == html;
                        rsx! {
                            button { key: "{format_key}", r#type: "button",
                                class: if pressed { "gs-btn gs-btn--primary" } else { "gs-btn" },
                                "data-replay-format": id, "aria-pressed": "{pressed}",
                                onclick: move |_| standalone.set(html),
                                "{name}"
                            }
                        }
                    }
                }
            }
            p { class: "gs-lead",
                if current { "Open all saved channels in a browser without the app or a server." }
                else { "Import the file into Replay with all saved channels." }
            }
        }
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn ReplayFileExport(recording: String) -> Element {
    let standalone = use_signal(|| true);
    let mut busy = use_signal(|| false);
    let mut status = use_signal(String::new);
    let lifetime = super::super::recording_download::use_export_lifetime();
    rsx! { div {style:"min-width:0;max-width:100%;",
        {replay_format_choices(standalone)}
        button { r#type:"button", class: "gs-btn", style:"max-width:100%;height:auto!important;line-height:1.4!important;white-space:normal;margin-top:var(--gs-space-2);",disabled:recording.is_empty() || busy(),onclick:move |_| {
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
        },if busy(){"Preparing replay…"}else{"Export portable replay"}}
        p {role:"status","{status}"}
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

#[cfg(test)]
#[test]
fn replay_format_keeps_both_choices_and_marks_only_the_selection() {
    for (standalone, expected) in [(true, REPLAY_FORMATS[0]), (false, REPLAY_FORMATS[1])] {
        let mut dom = VirtualDom::new_with_props(
            |initial: bool| {
                let choice = use_signal(|| initial);
                replay_format_choices(choice)
            },
            standalone,
        );
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        assert!(html.contains("aria-label=\"Replay file format\""));
        assert_eq!(html.matches("<button").count(), 2);
        for (id, label) in REPLAY_FORMATS {
            let body = html
                .split("<button")
                .skip(1)
                .map(|b| b.split_once("</button>").unwrap().0)
                .find(|b| b.contains(&format!("data-replay-format=\"{id}\"")))
                .unwrap();
            assert!(body.contains("type=\"button\""));
            assert!(body.contains(&format!("aria-pressed=\"{}\"", id == expected.0)));
            assert!(body.contains(label));
        }
        assert_eq!(html.contains("in a browser"), standalone);
        assert_eq!(html.contains("Import the file"), !standalone);
    }
}
