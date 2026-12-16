//! Review paired calibration and saved mission settings with per-document access.
use super::layout::ThemeConfig;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone, Default, Deserialize, PartialEq)]
struct Status {
    enabled: bool,
    link_available: bool,
    pending: usize,
    conflicts: usize,
    waiting_for_idle: bool,
    error: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Revision {
    clock: BTreeMap<String, u64>,
    value: Value,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Document {
    heads: Vec<Revision>,
}
#[derive(Serialize)]
struct Resolution {
    key: String,
    expected: Document,
    value: Value,
}
#[derive(Deserialize)]
struct Resolved {
    resolved: bool,
}
fn resolution(key: &str, document: &Document, index: usize) -> Result<Resolution, &'static str> {
    if document.heads.len() < 2 {
        return Err("This conflict has already changed");
    }
    let head = document
        .heads
        .get(index)
        .ok_or("This revision is no longer available")?;
    Ok(Resolution {
        key: key.into(),
        expected: document.clone(),
        value: head.value.clone(),
    })
}
fn label(key: &str) -> &str {
    match key {
        "calibration/ch1" => "1000 kg load cell",
        "calibration/kg50" => "50 kg load cell",
        "calibration/iadc" => "Tank pressure",
        "calibration/full_mass_kg" => "Full-mass reference",
        "mission/fill_targets" => "Fill targets",
        "mission/gse_limits" => "Sequence limits",
        "mission/auto_zero_preference" => "Automatic zeroing",
        "mission/saved_station_positions" => "Saved station positions",
        _ => "Saved settings",
    }
}
fn is_calibration(key: &str) -> bool {
    matches!(
        key,
        "calibration/ch1" | "calibration/kg50" | "calibration/iadc" | "calibration/full_mass_kg"
    )
}
fn is_mission(key: &str) -> bool {
    matches!(
        key,
        "mission/fill_targets"
            | "mission/gse_limits"
            | "mission/auto_zero_preference"
            | "mission/saved_station_positions"
    )
}
fn can_resolve(key: &str, calibration_edit: bool, send_commands: bool, admin: bool) -> bool {
    if key == "mission/saved_station_positions" {
        return admin;
    }
    (is_calibration(key) && calibration_edit) || (is_mission(key) && send_commands)
}
fn can_view(key: &str, calibration_view: bool) -> bool {
    is_mission(key) || (is_calibration(key) && calibration_view)
}
fn number(value: Option<&Value>, decimals: usize, suffix: &str) -> String {
    let Some(value) = value else {
        return String::new();
    };
    if value.is_null() {
        return "Default".into();
    }
    value
        .as_f64()
        .filter(|n| n.is_finite())
        .map(|n| format!("{n:.decimals$}{suffix}"))
        .unwrap_or_default()
}
/// Shown only when the saved document carries both bounds; older documents
/// have no row rather than an assumed default.
fn launch_mass_window(value: &Value) -> Option<String> {
    let bound = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
    };
    let (min, max) = (bound("launch_mass_min_kg")?, bound("launch_mass_max_kg")?);
    Some(format!("{min:.1} to {max:.1} kg"))
}
fn station_label(id: &str) -> String {
    match id.to_ascii_lowercase().as_str() {
        "gs" | "primary" | "groundstation" => "GroundStation".into(),
        "rrls" => "RRLS".into(),
        _ => id.replace(['_', '-'], " "),
    }
}
fn origin(document: &Document, index: usize) -> String {
    let Some(head) = document.heads.get(index) else {
        return "Saved revision".into();
    };
    let actors = head
        .clock
        .iter()
        .filter(|(actor, number)| {
            document
                .heads
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != index)
                .all(|(_, other)| **number > other.clock.get(*actor).copied().unwrap_or(0))
        })
        .map(|(actor, _)| station_label(actor))
        .collect::<Vec<_>>();
    if actors.is_empty() {
        "Saved revision".into()
    } else {
        actors.join(" + ")
    }
}
fn summary(key: &str, value: &Value) -> Vec<(String, String)> {
    match key {
        "mission/fill_targets" => {
            let targets = |name: &str| {
                let saved = &value[name];
                [
                    number(saved.get("target_mass_kg"), 2, " kg"),
                    number(saved.get("target_pressure_psi"), 0, " psi"),
                ]
                .into_iter()
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
            };
            return vec![
                (
                    "Input".into(),
                    value["fill_source"]
                        .as_str()
                        .map(|source| {
                            if source == "kg1000_absolute" {
                                "1000 kg · absolute"
                            } else {
                                "50 kg"
                            }
                        })
                        .unwrap_or_default()
                        .into(),
                ),
                ("Nitrous".into(), targets("nitrous")),
                ("Nitrogen".into(), targets("nitrogen")),
            ];
        }
        "mission/gse_limits" => {
            if value.as_object().is_none_or(|fields| fields.is_empty()) {
                return Vec::new();
            }
            let mut rows = vec![
                (
                    "Cold Flow nitrogen target".into(),
                    if value.get("cold_flow_target_psi").is_none_or(Value::is_null) {
                        "Unset · Auto Cold Flow disabled".into()
                    } else {
                        number(value.get("cold_flow_target_psi"), 1, " psi")
                    },
                ),
                (
                    "Nitrogen target".into(),
                    number(value.get("nitrogen_target_psi"), 1, " psi"),
                ),
                (
                    "Pressure step".into(),
                    number(value.get("pressure_step_psi"), 1, " psi"),
                ),
                (
                    "Pressure ceiling".into(),
                    number(value.get("pressure_ceiling_psi"), 1, " psi"),
                ),
                (
                    "Empty-tank offset".into(),
                    number(value.get("maximum_zero_offset_psi"), 1, " psi"),
                ),
            ];
            if let Some(window) = launch_mass_window(value) {
                rows.push(("Launch mass window".into(), window));
            }
            return rows;
        }
        "mission/auto_zero_preference" => {
            let mut rows = vec![(
                "Automatic zeroing".into(),
                value["enabled"]
                    .as_bool()
                    .map(|enabled| if enabled { "Enabled" } else { "Disabled" })
                    .unwrap_or_default()
                    .into(),
            )];
            if value["before_launch"] == true {
                rows.push(("Zero before Launch".into(), "Enabled".into()));
            }
            return rows;
        }
        "mission/saved_station_positions" => {
            return [("ground_station", "GroundStation"), ("rrls", "RRLS")]
                .into_iter()
                .filter_map(|(key, label)| {
                    let coordinate = value.get(key)?;
                    let position = coordinate["latitude"]
                        .as_f64()
                        .zip(coordinate["longitude"].as_f64());
                    let text = if crate::geo_position::valid_position(position).is_some() {
                        crate::geo_position::format_lat_lon(position, 6)
                    } else {
                        "Not saved".into()
                    };
                    Some((label.into(), text))
                })
                .collect();
        }
        _ => {}
    }
    if key == "calibration/full_mass_kg" {
        return vec![(
            "Mass".into(),
            value
                .as_f64()
                .map(|n| format!("{n:.2} kg"))
                .unwrap_or_default(),
        )];
    }
    let active = value.get("active").unwrap_or(value);
    let calibration = &active["calibration"];
    let mut rows = Vec::new();
    if let Some(input) = value.get("input").and_then(Value::as_str) {
        rows.push((
            "Input".into(),
            match input {
                "amp2" => "AMP2".into(),
                "p6_differential" => "P6 differential".into(),
                _ => input.into(),
            },
        ));
    }
    let fit = calibration["fit"]["type"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| calibration["linear"]["m"].as_f64().map(|_| "Linear".into()))
        .unwrap_or_else(|| "Not calibrated".into());
    if active.get("calibration").is_some() {
        rows.push(("Fit".into(), fit));
    }
    for (name, key) in [("Slope", "m"), ("Offset", "b")] {
        if let Some(number) = calibration["linear"][key].as_f64() {
            rows.push((name.into(), format!("{number:.6}")));
        }
    }
    rows.push((
        "Points".into(),
        calibration["points"]
            .as_array()
            .map(|points| points.len().to_string())
            .unwrap_or_default(),
    ));
    rows
}
async fn sleep() {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(2000).await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
}
// Keep the displayed fields and the original document together. A poll can
// replace the comparison cards while the reader has a version open.
#[derive(Clone)]
struct Inspection {
    title: String,
    rows: Vec<(String, String)>,
    value: Value,
    opener: Option<Rc<MountedData>>,
}

fn close_inspection(mut details: Signal<Option<Inspection>>) {
    let previous = details.write().take();
    if let Some(button) = previous.and_then(|inspection| inspection.opener) {
        spawn(async move {
            let _ = button.set_focus(true).await;
        });
    }
}

#[component]
fn InspectSaved(
    title: String,
    rows: Vec<(String, String)>,
    value: Value,
    mut details: Signal<Option<Inspection>>,
) -> Element {
    let mut opener = use_signal(|| None::<Rc<MountedData>>);
    rsx! {
        button {
            class:"paired-info", r#type:"button", aria_haspopup:"dialog",
            aria_label:"Inspect saved values",
            onmounted:move |event|opener.set(Some(event.data())),
            onclick:move |_|details.set(Some(Inspection{
                title:title.clone(),rows:rows.clone(),value:value.clone(),opener:opener.peek().clone(),
            })),
            "Details"
        }
    }
}

#[component]
pub(super) fn PairedSettings(theme: ThemeConfig) -> Element {
    let settings_owner = super::station_settings_request::use_factory();
    let mut status = use_signal(Status::default);
    let mut documents = use_signal(BTreeMap::<String, Document>::new);
    let mut message = use_signal(String::new);
    let mut poll_error = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let details = use_signal(|| None::<Inspection>);
    use_future(move || async move {
        loop {
            if !crate::auth::can_view_data() {
                break;
            }
            match settings_owner.get::<Status>("/api/mission-settings").await {
                Ok(current) => {
                    poll_error.set(String::new());
                    if current.conflicts > 0 {
                        match settings_owner
                            .get::<BTreeMap<String, Document>>("/api/mission-settings/conflicts")
                            .await
                        {
                            Ok(items) => documents.set(items),
                            Err(_) if !settings_owner.current() => return,
                            Err(_) => poll_error.set("Could not load settings conflicts".into()),
                        }
                    } else {
                        documents.set(BTreeMap::new());
                    }
                    status.set(current);
                }
                Err(_) if !settings_owner.current() => return,
                Err(_) => {
                    poll_error.set("Shared settings are unavailable on this station".into());
                }
            }
            sleep().await;
        }
    });
    let calibration_edit = crate::auth::can_edit_calibration();
    let calibration_view = crate::auth::can_view_calibration();
    let send_commands = crate::auth::can_view_actions();
    let admin = crate::auth::is_admin();
    let state = status.read().clone();
    let entries = documents.read().clone();
    let detail = details.read().clone();
    let style = format!(
        "--paired-text:{};--paired-soft:{};--paired-border:{};--paired-panel:{};",
        theme.text_primary, theme.text_soft, theme.border, theme.panel_background
    );
    rsx! {
        style {{include_str!("paired_settings.css")}}
        section {class:"gs26-paired-settings",style,"aria-label":"Paired settings",
            header {h3 {"Paired settings"}
                span {class:"paired-state",
                    if !state.enabled {"Not configured"} else if state.link_available {"Connected"} else {"Waiting for peer"}
                }
            }
            if !state.enabled {p {"Pair GroundStation and RRLS to share saved settings."}}
            if state.pending>0 {p {"{state.pending} incoming changes pending"}}
            if state.waiting_for_idle {p {"Return to Idle and clear qualification to apply pending settings."}}
            if state.error.is_some() {p {"Synchronization paused. Local settings are retained."}}
            if !poll_error.read().is_empty() {p {role:"status","{poll_error}"}}
            if !message.read().is_empty() {p {role:"status","{message}"}}
            for (key,document) in entries.into_iter().filter(|(key, _)| can_view(key, calibration_view)) {
                article {key:"{key}",class:"paired-conflict",
                    h4 {"{label(&key)}"}
                    p {"Choose the version to keep."}
                    div {class:"paired-versions",
                        for (index,head) in document.heads.iter().enumerate() {
                            {
                                let source=origin(&document,index);
                                let rows=summary(&key,&head.value);
                                let request=resolution(&key,&document,index).ok();
                                let detail_title=format!("{} · {}",label(&key),source);
                                let detail_value=head.value.clone();
                                rsx! {div {class:"paired-version",key:"{index}",
                                    strong {"{source}"}
                                    {super::review_details::section("", rows.clone(), vec![])}
                                    div {class:"paired-actions",
                                        if can_resolve(&key, calibration_edit, send_commands, admin) {button {disabled:*busy.read()||request.is_none(),onclick:{let source=source.clone();move |_| {
                                            let Some(request)=request.as_ref() else {return};
                                            let request=Resolution {key:request.key.clone(),expected:request.expected.clone(),value:request.value.clone()};
                                            let (from,to)=(format!("{}: conflicting versions",label(&request.key)),format!("{}: the {} version",label(&request.key),source));
                                            busy.set(true);message.set(String::new());
                                            spawn(async move {
                                                let Some(asked)=super::setting_confirm::ask("paired_settings",from,to).await else {busy.set(false);return;};
                                                match settings_owner.post::<_,Resolved>("/api/mission-settings/resolve",&request).await {
                                                    Ok(reply) if reply.resolved=>{asked.record();message.set("Choice saved. Settings apply when safe.".into())},
                                                    Err(_) if !settings_owner.current()=>return,
                                                    _=>message.set("Settings changed elsewhere. Review the latest versions.".into()),
                                                }
                                                busy.set(false);
                                            });
                                        }},"Use {source}"}}
                                        InspectSaved { title:detail_title, rows, value:detail_value, details }
                                    }
                                }}
                            }
                        }
                    }
                }
            }
            if let Some(saved)=detail {
                div {class:"paired-modal-shade",role:"presentation",
                    section {class:"paired-modal gs26-modal",role:"dialog","aria-modal":"true","aria-label":"Saved values",
                        onkeydown:move |event| {if event.key()==Key::Escape {
                            event.prevent_default();
                            event.stop_propagation();
                            close_inspection(details);
                        }},
                        header {
                            h3 {"{saved.title}"}
                            button { r#type:"button", onmounted:move |event|async move {
                                let _=event.data().set_focus(true).await;
                            }, onclick:move |_|close_inspection(details),"Close" }
                        }
                        {super::review_details::section("", saved.rows, vec![])}
                        pre {"{serde_json::to_string_pretty(&saved.value).unwrap_or_default()}"}
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn saved_position_summaries_belong_to_the_original_version() {
        let key = "mission/saved_station_positions";
        let mut saved = json!({
            "ground_station": {"latitude":0.0, "longitude":12.25},
            "rrls":null
        });
        let rows = summary(key, &saved);
        saved["ground_station"]["latitude"] = json!(1.25);
        saved.as_object_mut().unwrap().remove("rrls");
        assert_eq!(
            rows,
            vec![
                ("GroundStation".into(), "0.000000, 12.250000".into()),
                ("RRLS".into(), "Not saved".into())
            ]
        );
        assert_eq!(
            summary(key, &saved),
            vec![("GroundStation".into(), "1.250000, 12.250000".into())]
        );
    }

    fn conflict() -> Document {
        Document {
            heads: vec![
                Revision {
                    clock: BTreeMap::from([("gs".into(), 2), ("rrls".into(), 1)]),
                    value: json!(20.0),
                },
                Revision {
                    clock: BTreeMap::from([("gs".into(), 1), ("rrls".into(), 2)]),
                    value: json!(21.0),
                },
            ],
        }
    }
    #[test]
    fn causal_heads_preserve_exact_numeric_values_through_json() {
        for bits in 0x3d000000..0x3d001000u32 {
            let number = serde_json::to_value(f32::from_bits(bits)).unwrap();
            let document = Document {
                heads: vec![Revision {
                    clock: BTreeMap::from([("gs".into(), 2), ("rrls".into(), 1)]),
                    value: number,
                }],
            };
            let encoded = serde_json::to_string(&document).unwrap();
            let decoded: Document = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded, document, "bit pattern {bits}");
        }
    }
    #[test]
    fn mission_permissions_do_not_grant_calibration_access_or_reverse() {
        assert!(can_resolve("mission/fill_targets", false, true, false));
        assert!(!can_resolve("mission/fill_targets", true, false, false));
        assert!(can_resolve("calibration/ch1", true, false, false));
        assert!(!can_resolve("calibration/ch1", false, true, false));
        assert!(!can_view("calibration/ch1", false));
        assert!(can_view("mission/gse_limits", false));
        assert!(!can_resolve("mission/unknown", true, true, true));
        assert!(can_view("mission/saved_station_positions", false));
        assert!(!can_resolve(
            "mission/saved_station_positions",
            true,
            true,
            false
        ));
        assert!(can_resolve(
            "mission/saved_station_positions",
            false,
            false,
            true
        ));
        assert_eq!(
            summary(
                "mission/saved_station_positions",
                &json!({
                    "ground_station":{"latitude":43.0,"longitude":-78.8},"rrls":null
                })
            ),
            vec![
                ("GroundStation".into(), "43.000000, -78.800000".into()),
                ("RRLS".into(), "Not saved".into())
            ]
        );
        assert!(!can_view("unknown", true));
    }
    #[test]
    fn empty_saved_documents_do_not_supply_metadata_and_explicit_values_keep_their_meaning() {
        for key in [
            "mission/fill_targets",
            "mission/gse_limits",
            "mission/auto_zero_preference",
            "mission/saved_station_positions",
            "calibration/ch1",
        ] {
            let rows = summary(key, &json!({}));
            assert!(rows.iter().all(|(_, value)| value.is_empty()), "{key}");
        }
        let rows = summary("mission/gse_limits", &json!({"pressure_ceiling_psi":null}));
        assert!(rows.contains(&("Pressure ceiling".into(), "Default".into())));
    }

    #[test]
    fn legacy_and_explicitly_unset_saved_targets_keep_the_same_display_status() {
        let mut saved = json!({"pressure_ceiling_psi":null});
        let legacy = summary("mission/gse_limits", &saved);
        saved["cold_flow_target_psi"] = Value::Null;
        assert_eq!(legacy, summary("mission/gse_limits", &saved));
        assert!(legacy.contains(&(
            "Cold Flow nitrogen target".into(),
            "Unset · Auto Cold Flow disabled".into(),
        )));
        assert!(summary("mission/gse_limits", &json!({})).is_empty());
    }

    #[test]
    fn mission_summaries_show_saved_settings_instead_of_calibration_fields() {
        let fill = summary(
            "mission/fill_targets",
            &json!({"fill_source":"kg1000_absolute", "nitrous":{"target_mass_kg":21.,"target_pressure_psi":745.}, "nitrogen":{"target_mass_kg":10.,"target_pressure_psi":120.}}),
        );
        assert!(fill.contains(&("Nitrous".into(), "21.00 kg · 745 psi".into())));
        let limits = summary(
            "mission/gse_limits",
            &json!({"nitrogen_target_psi":120.,"pressure_step_psi":20.,"pressure_ceiling_psi":null,"maximum_zero_offset_psi":20.}),
        );
        assert!(limits.contains(&("Pressure ceiling".into(), "Default".into())));
        assert_eq!(
            summary("mission/auto_zero_preference", &json!({"enabled":true})),
            vec![("Automatic zeroing".into(), "Enabled".into())]
        );
        assert_eq!(
            summary(
                "mission/auto_zero_preference",
                &json!({"enabled":false,"before_launch":true})
            ),
            vec![
                ("Automatic zeroing".into(), "Disabled".into()),
                ("Zero before Launch".into(), "Enabled".into())
            ]
        );
        assert!(!limits.iter().any(|(name, _)| name == "Launch mass window"));
        let windowed = summary(
            "mission/gse_limits",
            &json!({"nitrogen_target_psi":120.,"pressure_step_psi":20.,"pressure_ceiling_psi":null,"maximum_zero_offset_psi":20.,"launch_mass_min_kg":4.0,"launch_mass_max_kg":9.0}),
        );
        assert_eq!(windowed.len(), 6);
        assert!(windowed.contains(&("Launch mass window".into(), "4.0 to 9.0 kg".into())));
        assert_eq!(
            launch_mass_window(&json!({"launch_mass_min_kg":3.5,"launch_mass_max_kg":9.5}))
                .as_deref(),
            Some("3.5 to 9.5 kg")
        );
        assert_eq!(launch_mass_window(&json!({"launch_mass_min_kg":4.0})), None);
        assert_eq!(limits.len(), 5);
        assert!(limits.contains(&(
            "Cold Flow nitrogen target".into(),
            "Unset · Auto Cold Flow disabled".into(),
        )));
        assert!(fill.len() <= 4);
        for rows in [fill, limits] {
            assert!(!rows.iter().any(|(name, _)| name == "Fit"));
        }
    }
    #[test]
    fn resolution_retains_exact_reviewed_heads_and_selected_value() {
        let document = conflict();
        let request = resolution("calibration/full_mass_kg", &document, 1).unwrap();
        assert_eq!(request.expected, document);
        assert_eq!(request.value, json!(21.0));
        assert!(resolution("x", &document, 4).is_err());
        assert!(
            resolution(
                "x",
                &Document {
                    heads: vec![document.heads[0].clone()]
                },
                0
            )
            .is_err()
        );
    }
    #[test]
    fn concurrent_versions_name_the_station_whose_causal_clock_advanced() {
        let document = conflict();
        assert_eq!(origin(&document, 0), "GroundStation");
        assert_eq!(origin(&document, 1), "RRLS");
        assert_eq!(station_label("recovery-pi"), "recovery pi");
    }
    #[test]
    fn summaries_are_short_and_raw_json_stays_in_details() {
        assert_eq!(
            summary("calibration/full_mass_kg", &json!(21.0)),
            vec![("Mass".into(), "21.00 kg".into())]
        );
        let rows = summary(
            "calibration/kg50",
            &json!({"input":"p6_differential","active":{"calibration":{"points":[],"linear":{"m":2.0,"b":3.0}}}}),
        );
        assert!(rows.contains(&("Input".into(), "P6 differential".into())));
        assert!(rows.len() <= 5);
    }
}
