//! The map's Layers sheet (map_tab/layers_sheet.rs) chooses which buildings, markers, paths
//! and areas to draw. The separate 2D/3D map button remembers the view on this device.
//!
//! Each layer has a stable id and its own stored value, `gs26_map_layer_v1.<id>` = `"1"` (shown)
//! or `"0"` (hidden), in `persist` (browser `localStorage`, the native apps' `storage.json`); no
//! value means the layer's default (everything shown, the 2D view). `gs26_map_layer_v1._ids` lists
//! the ids with a stored value, so a hidden station or overlay kind is hidden again at launch,
//! before its data arrives. The 3D view and the buildings keep their older keys
//! (`gs26_map_view_mode_v1`, `gs26_map_buildings_v1`) written too and read when the new one is
//! absent.
//!
//! Ids (static/ground_map/13_layers.js classifies what the map draws into them):
//! - view: `buildings`;
//! - markers: `rocket`, `me` (the viewer), `station.<role>` (one per station role the station
//!   reports: `gs`, `rrls`, `pad`, ...), `guide` (the line from the viewer to the rocket),
//!   `searchers` (search teams' tracks), `sim_track` (a simulated GPS track);
//! - paths and areas: `flight_plan` (the station's planned trajectory), `predicted_path` (the
//!   predictor's path), `actual_path` (the real track), `landing_area` (predicted landing zone),
//!   `landing_spot` (landing marker), `searched_area` (recovery search coverage), `signal_loss` (a loss-of-signal prediction) and
//!   `overlay.<kind>` for any other overlay kind the station sends.
//!
//! The path, area, spot and preview distance choices can have a signed-in account override.
//! Existing device values remain the defaults for accounts without a choice.
//! Presentation only: hiding a layer stops its drawing on the 2D map and the 3D view, never the
//! data behind it (tracking, recording, the search session and the cards go on).
use super::{js_eval, persist};
use dioxus::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

pub(crate) const STORAGE_PREFIX: &str = "gs26_map_layer_v1.";
const INDEX_KEY: &str = "gs26_map_layer_v1._ids";

pub(crate) const VIEW_3D: &str = "view_3d";
pub(crate) const BUILDINGS: &str = "buildings";
pub(crate) const PREDICTED_PATH: &str = "predicted_path";
pub(crate) const LANDING_AREA: &str = "landing_area";
pub(crate) const LANDING_SPOT: &str = "landing_spot";
pub(crate) const PREVIEW_DISTANCES: &str = "preview_distances";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Section {
    View,
    Markers,
    Paths,
}

impl Section {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Section::View => "View",
            Section::Markers => "Markers",
            Section::Paths => "Paths and areas",
        }
    }
}

/// A layer the sheet knows by name. `always`: listed even when the map has nothing for it yet.
pub(crate) struct LayerDef {
    pub id: &'static str,
    pub label: &'static str,
    pub section: Section,
    pub always: bool,
}

const fn def(id: &'static str, label: &'static str, section: Section, always: bool) -> LayerDef {
    LayerDef {
        id,
        label,
        section,
        always,
    }
}

/// In the sheet's order.
pub(crate) const CATALOGUE: &[LayerDef] = &[
    def(BUILDINGS, "Buildings (3D view)", Section::View, true),
    def("rocket", "Rocket", Section::Markers, true),
    def("me", "Me (my position)", Section::Markers, true),
    def(
        "guide",
        "Line from me to the rocket",
        Section::Markers,
        false,
    ),
    def("searchers", "Search teams' tracks", Section::Markers, false),
    def("sim_track", "Simulated GPS track", Section::Markers, false),
    def("flight_plan", "Flight plan", Section::Paths, true),
    def(PREDICTED_PATH, "Predicted path", Section::Paths, true),
    def("actual_path", "Actual flight path", Section::Paths, true),
    def(LANDING_AREA, "Landing area", Section::Paths, true),
    def(LANDING_SPOT, "Landing spot", Section::Paths, true),
    def("searched_area", "Searched area", Section::Paths, true),
    def(
        "signal_loss",
        "Signal-loss prediction",
        Section::Paths,
        false,
    ),
];

/// One toggle in the sheet.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub id: String,
    pub label: String,
    pub section: Section,
}

/// A station marker's name from its role (the roles are the station's; unknown ones read as-is).
pub(crate) fn station_label(role: &str) -> String {
    match role {
        "gs" => "Ground station".into(),
        "rrls" => "RRLS station".into(),
        "pad" => "Pad".into(),
        other => format!("{} station", other.to_uppercase()),
    }
}

/// Stored ids are plain tokens; anything else (it came from the map's data) is dropped.
pub(crate) fn clean_id(id: &str) -> Option<String> {
    let id = id.trim();
    (!id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-')))
    .then(|| id.to_string())
}

pub(crate) fn storage_key(id: &str) -> String {
    format!("{STORAGE_PREFIX}{id}")
}

pub(crate) fn default_shown(id: &str) -> bool {
    id != VIEW_3D
}

pub(crate) fn decode(raw: Option<&str>) -> Option<bool> {
    match raw.map(str::trim)? {
        "1" | "true" | "on" => Some(true),
        "0" | "false" | "off" => Some(false),
        _ => None,
    }
}

/// The rows of the sheet: every always-listed layer, then what the map has something for now
/// (`present`: id and the map's label for it) and what this device hid before (`stored`), each once,
/// stations after the fixed markers and other overlay kinds last in their section.
pub(crate) fn sheet_rows(present: &[(String, String)], stored: &[String]) -> Vec<Row> {
    let mut wanted: Vec<(String, String)> = present.to_vec();
    wanted.extend(stored.iter().map(|id| (id.clone(), String::new())));
    let mut rows: Vec<Row> = CATALOGUE
        .iter()
        .filter(|d| d.always || wanted.iter().any(|(id, _)| id == d.id))
        .map(|d| Row {
            id: d.id.into(),
            label: d.label.into(),
            section: d.section,
        })
        .collect();
    let mut extra: Vec<Row> = Vec::new();
    for (id, label) in wanted {
        let Some(id) = clean_id(&id) else { continue };
        if matches!(id.as_str(), VIEW_3D | PREVIEW_DISTANCES)
            || CATALOGUE.iter().any(|d| d.id == id)
            || extra.iter().any(|r| r.id == id)
        {
            continue;
        }
        let row = if let Some(role) = id.strip_prefix("station.") {
            Row {
                label: station_label(role),
                section: Section::Markers,
                id,
            }
        } else if id.starts_with("overlay.") || !label.trim().is_empty() {
            let kind = id.strip_prefix("overlay.").unwrap_or(&id).replace('_', " ");
            Row {
                label: if label.trim().is_empty() {
                    kind
                } else {
                    label.trim().to_string()
                },
                section: Section::Paths,
                id,
            }
        } else {
            Row {
                label: id.replace('_', " "),
                section: Section::Paths,
                id,
            }
        };
        extra.push(row);
    }
    // Stations right after the rocket and the viewer; other kinds at the end of their section.
    let stations: Vec<Row> = extra
        .iter()
        .filter(|r| r.id.starts_with("station."))
        .cloned()
        .collect();
    let at = rows
        .iter()
        .position(|r| r.id == "me")
        .map_or(rows.len(), |i| i + 1);
    rows.splice(at..at, stations);
    rows.extend(extra.into_iter().filter(|r| !r.id.starts_with("station.")));
    rows.sort_by_key(|r| r.section);
    rows
}

/// Bumped on every change, so the map and the sheet redraw.
static REVISION: GlobalSignal<u64> = Signal::global(|| 0);

thread_local! {
    /// Stored choices already read, with the `persist` generation they were read in.
    static CACHE: RefCell<(u64, HashMap<String, Option<bool>>)> = RefCell::new((u64::MAX, HashMap::new()));
}

fn with_cache<R>(f: impl FnOnce(&mut HashMap<String, Option<bool>>) -> R) -> R {
    let generation = persist::generation();
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.0 != generation {
            *cache = (generation, HashMap::new());
        }
        f(&mut cache.1)
    })
}

fn signed_in_user() -> Option<String> {
    let status = crate::auth::current_status();
    status
        .username
        .filter(|name| status.authenticated && !status.anonymous && !name.is_empty())
}

fn shared_with_preview(id: &str) -> bool {
    matches!(
        id,
        "flight_plan"
            | "actual_path"
            | PREDICTED_PATH
            | LANDING_AREA
            | LANDING_SPOT
            | PREVIEW_DISTANCES
    )
}

fn preference_key(user: Option<&str>, id: &str) -> String {
    if let Some(user) = user.filter(|_| shared_with_preview(id)) {
        // Length-prefix the username: punctuation in an account name cannot alias another key.
        format!("gs26_map_layer_user_v1.{}:{user}.{id}", user.len())
    } else {
        storage_key(id)
    }
}

fn read_key(key: &str) -> Option<bool> {
    if let Some(value) = with_cache(|c| c.get(key).copied()) {
        return value;
    }
    let value = std::panic::catch_unwind(|| persist::get_string(key))
        .ok()
        .flatten();
    let value = decode(value.as_deref());
    with_cache(|c| c.insert(key.to_string(), value));
    value
}

fn stored_for(user: Option<&str>, id: &str) -> Option<bool> {
    read_key(&preference_key(user, id))
        .or_else(|| user.and_then(|_| read_key(&storage_key(id))))
        .or_else(|| {
            (id == LANDING_SPOT)
                .then(|| read_key(&storage_key(LANDING_AREA)))
                .flatten()
        })
}

/// Older device preferences are the initial choices for a new account on this device.
pub(crate) fn stored(id: &str) -> Option<bool> {
    let user = shared_with_preview(id).then(signed_in_user).flatten();
    stored_for(user.as_deref(), id)
}

/// The ids with a stored choice (the index key).
pub(crate) fn stored_ids() -> Vec<String> {
    let raw = std::panic::catch_unwind(|| persist::get_string(INDEX_KEY))
        .ok()
        .flatten()
        .unwrap_or_default();
    raw.split(',').filter_map(clean_id).collect()
}

/// Records the choice for `id` (its own key and the index) and redraws the map and the sheet.
pub(crate) fn store(id: &str, shown: bool) {
    let user = shared_with_preview(id).then(signed_in_user).flatten();
    store_for(user.as_deref(), id, shown);
}

fn store_for(user: Option<&str>, id: &str, shown: bool) {
    let Some(id) = clean_id(id) else { return };
    // The old area switch also hid its spot. Preserve that previous value before
    // the first change to the device's area switch can overwrite it.
    if user.is_none() && id == LANDING_AREA && read_key(&storage_key(LANDING_SPOT)).is_none() {
        store_for(
            None,
            LANDING_SPOT,
            stored_for(None, LANDING_SPOT).unwrap_or(true),
        );
    }
    let key = preference_key(user, &id);
    let _ = std::panic::catch_unwind(|| {
        persist::set_string(&key, if shown { "1" } else { "0" });
        if id == PREVIEW_DISTANCES || user.is_some() && shared_with_preview(&id) {
            return;
        }
        let mut ids = stored_ids();
        if !ids.contains(&id) {
            ids.push(id.clone());
            persist::set_string(INDEX_KEY, &ids.join(","));
        }
    });
    with_cache(|c| c.insert(key, Some(shown)));
    if dioxus::core::Runtime::try_current().is_some() {
        let next = REVISION.peek().wrapping_add(1);
        *REVISION.write() = next;
    }
}

/// Whether layer `id` is shown. Call it while rendering: the caller redraws on a change.
pub(crate) fn shown(id: &str) -> bool {
    match id {
        VIEW_3D => super::map_3d::view_is_3d(),
        BUILDINGS => super::map_3d::buildings_enabled(),
        _ => {
            if dioxus::core::Runtime::try_current().is_some() {
                let _ = REVISION.read();
            }
            stored(id).unwrap_or_else(|| default_shown(id))
        }
    }
}

/// Shows or hides layer `id` (the 3D view and the buildings through their own switches).
pub(crate) fn set_shown(id: &str, on: bool) {
    match id {
        VIEW_3D => super::map_3d::set_view_mode(on),
        BUILDINGS => super::map_3d::set_buildings_enabled(on),
        _ => store(id, on),
    }
}

/// The ids this device hides on the map (not the view or the buildings, which have their own
/// paths into the 3D view). Subscribes when called while rendering.
fn hidden_for(user: Option<&str>) -> Vec<String> {
    if dioxus::core::Runtime::try_current().is_some() {
        let _ = REVISION.read();
    }
    let mut ids: Vec<String> = CATALOGUE.iter().map(|d| d.id.to_string()).collect();
    for id in stored_ids() {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let mut hidden: Vec<String> = ids
        .into_iter()
        .filter(|id| id != VIEW_3D && id != BUILDINGS && id != PREVIEW_DISTANCES)
        .filter(|id| !stored_for(user, id).unwrap_or_else(|| default_shown(id)))
        .collect();
    hidden.sort();
    hidden
}

/// The script that hands the hidden ids to both maps (`window.__gs26_map_layers` and the
/// `gs26-map-layers` event; static/ground_map/13_layers.js and map-3d.js read them).
pub(crate) fn layers_js(hidden: &[String]) -> String {
    let map: serde_json::Map<String, serde_json::Value> = hidden
        .iter()
        .filter_map(|id| clean_id(id))
        .map(|id| (id, serde_json::Value::Bool(false)))
        .collect();
    let json = serde_json::Value::Object(map).to_string();
    format!(
        "(function(){{try{{window.__gs26_map_layers={json};window.dispatchEvent(new CustomEvent(\"gs26-map-layers\"));}}catch(e){{}}}})();"
    )
}

/// Keeps both maps in step with this device's choices while the map is mounted: handed over
/// once on mount and again only when the hidden set changes (the 3D view or buildings switch
/// changes nothing here).
pub(crate) fn use_map_layers_sync() {
    let user = signed_in_user();
    let hidden = use_memo(use_reactive((&user,), |(user,)| {
        hidden_for(user.as_deref())
    }));
    use_effect(move || {
        js_eval(&layers_js(&hidden.read()));
    });
}

/// What the map has something to draw for now, from the 2D runtime (`[{id, label}]`).
pub(crate) const KINDS_JS: &str =
    "dioxus.send(typeof window.gs26MapLayerKinds==='function'?window.gs26MapLayerKinds():[]);";

#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub(crate) struct Kind {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_one_stable_token_per_layer() {
        assert_eq!(storage_key("rocket"), "gs26_map_layer_v1.rocket");
        assert_eq!(storage_key("station.gs"), "gs26_map_layer_v1.station.gs");
        assert_eq!(
            storage_key("landing_area"),
            "gs26_map_layer_v1.landing_area"
        );
        assert_eq!(
            storage_key("searched_area"),
            "gs26_map_layer_v1.searched_area"
        );
        assert_eq!(
            clean_id(" overlay.search_coverage "),
            Some("overlay.search_coverage".into())
        );
        assert_eq!(clean_id("a b"), None);
        assert_eq!(clean_id("<x>"), None);
        assert!(!INDEX_KEY.trim_start_matches(STORAGE_PREFIX).is_empty());
        // Every catalogue id is a clean, unique token.
        for (i, d) in CATALOGUE.iter().enumerate() {
            assert_eq!(clean_id(d.id).as_deref(), Some(d.id));
            assert!(CATALOGUE[..i].iter().all(|o| o.id != d.id), "{}", d.id);
        }
    }

    #[test]
    fn defaults_show_everything_in_2d() {
        assert!(!default_shown(VIEW_3D));
        for d in CATALOGUE {
            assert!(default_shown(d.id), "{}", d.id);
        }
        assert!(default_shown("station.rrls"));
        assert!(default_shown("overlay.anything"));
        assert_eq!(decode(Some("1")), Some(true));
        assert_eq!(decode(Some("0")), Some(false));
        assert_eq!(decode(Some("junk")), None);
        assert_eq!(decode(None), None);
    }

    #[test]
    fn the_sheet_lists_the_paths_and_what_the_map_draws() {
        let ids = |rows: &[Row]| rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        let empty = sheet_rows(&[], &[]);
        assert_eq!(
            ids(&empty),
            [
                "buildings",
                "rocket",
                "me",
                "flight_plan",
                "predicted_path",
                "actual_path",
                "landing_area",
                "landing_spot",
                "searched_area"
            ]
        );
        let present = [
            ("station.gs".to_string(), "GS".to_string()),
            ("station.pad".to_string(), "Pad".to_string()),
            ("guide".to_string(), String::new()),
            (
                "signal_loss".to_string(),
                "Predicted: no signal".to_string(),
            ),
            ("overlay.weather_cell".to_string(), "Storm cell".to_string()),
        ];
        let rows = sheet_rows(
            &present,
            &["station.rrls".to_string(), "bad id".to_string()],
        );
        assert_eq!(
            ids(&rows),
            [
                "buildings",
                "rocket",
                "me",
                "station.gs",
                "station.pad",
                "station.rrls",
                "guide",
                "flight_plan",
                "predicted_path",
                "actual_path",
                "landing_area",
                "landing_spot",
                "searched_area",
                "signal_loss",
                "overlay.weather_cell"
            ]
        );
        let label = |id: &str| rows.iter().find(|r| r.id == id).unwrap().label.clone();
        assert_eq!(label("station.gs"), "Ground station");
        assert_eq!(label("station.rrls"), "RRLS station");
        assert_eq!(label("overlay.weather_cell"), "Storm cell");
        assert_eq!(station_label("base"), "BASE station");
        assert!(rows.iter().find(|r| r.id == "station.pad").unwrap().section == Section::Markers);
    }

    #[test]
    fn stored_and_reported_ids_cannot_add_the_view_button_to_layers() {
        let present = [
            (VIEW_3D.into(), "3D view".into()),
            ("overlay.view_3d".into(), "Sample overlay".into()),
        ];
        let rows = sheet_rows(&present, &[VIEW_3D.into()]);
        assert!(!rows.iter().any(|row| row.id == VIEW_3D));
        assert!(rows.iter().any(|row| row.id == "overlay.view_3d"));
    }

    #[test]
    fn the_maps_get_only_hidden_ids() {
        let js = layers_js(&["rocket".into(), "station.gs".into(), "<bad>".into()]);
        assert!(
            js.contains(r#"window.__gs26_map_layers={"rocket":false,"station.gs":false}"#),
            "{js}"
        );
        assert!(js.contains("new CustomEvent(\"gs26-map-layers\")"));
        assert!(layers_js(&[]).contains("window.__gs26_map_layers={}"));
    }

    #[test]
    fn a_choice_is_stored_under_its_key_and_survives_a_cold_cache() {
        #[cfg(not(target_arch = "wasm32"))]
        if !crate::telemetry_dashboard::command_owner::isolated_test_child(
            module_path!(),
            "a_choice_is_stored_under_its_key_and_survives_a_cold_cache",
        ) {
            return;
        }
        assert!(signed_in_user().is_none(), "start with device preferences");
        store("landing_area", false);
        assert_eq!(
            persist::get_string("gs26_map_layer_v1.landing_area").as_deref(),
            Some("0")
        );
        assert!(stored_ids().contains(&"landing_area".to_string()));
        CACHE.with(|c| *c.borrow_mut() = (u64::MAX, HashMap::new()));
        assert_eq!(stored("landing_area"), Some(false));
        assert!(hidden_for(None).contains(&"landing_area".to_string()));
        store("station.rrls", false);
        assert!(hidden_for(None).contains(&"station.rrls".to_string()));
        store("landing_area", true);
        store("station.rrls", true);
        assert!(!hidden_for(None).contains(&"landing_area".to_string()));
        assert_eq!(
            persist::get_string("gs26_map_layer_v1.station.rrls").as_deref(),
            Some("1")
        );
    }

    #[test]
    fn preview_choices_follow_the_account_and_distance_labels_stay_off_the_main_map() {
        #[cfg(not(target_arch = "wasm32"))]
        if !crate::telemetry_dashboard::command_owner::isolated_test_child(
            module_path!(),
            "preview_choices_follow_the_account_and_distance_labels_stay_off_the_main_map",
        ) {
            return;
        }
        let first = Some("sample.reader");
        let second = Some("sample");
        store_for(first, LANDING_SPOT, false);
        store_for(second, LANDING_SPOT, true);
        store_for(first, PREVIEW_DISTANCES, false);
        CACHE.with(|c| c.borrow_mut().1.clear());
        assert_eq!(stored_for(first, LANDING_SPOT), Some(false));
        assert_eq!(stored_for(second, LANDING_SPOT), Some(true));
        assert_eq!(stored_for(first, PREVIEW_DISTANCES), Some(false));
        assert_ne!(stored_for(second, PREVIEW_DISTANCES), Some(false));
        assert!(hidden_for(first).contains(&LANDING_SPOT.to_string()));
        assert!(!hidden_for(second).contains(&LANDING_SPOT.to_string()));
        assert!(!hidden_for(first).contains(&PREVIEW_DISTANCES.to_string()));
        assert!(
            !sheet_rows(&[], &[PREVIEW_DISTANCES.into()])
                .iter()
                .any(|row| row.id == PREVIEW_DISTANCES)
        );
    }
}
