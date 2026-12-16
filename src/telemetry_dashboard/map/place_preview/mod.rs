//! Station map overlays and the local place picker share a cached, independent
//! picture. Opening it leaves the selected dashboard tab and main map unchanged.
mod editor;
mod model;
mod surface;

use super::map_layers::{self, LANDING_AREA, LANDING_SPOT, PREDICTED_PATH, PREVIEW_DISTANCES};
use super::map_overlays::MapOverlay;
use crate::telemetry_dashboard::remembered_details;
use crate::telemetry_dashboard::{flight::simulator_page, list_keys};
use dioxus::prelude::*;
pub(in crate::telemetry_dashboard) use editor::PlaceEditor;
use model::{Camera, Point};
use serde_json::Value;
use std::fmt::Write;
use surface::{Drawing, Surface};

const STYLE: &str = include_str!("preview.css");

pub(in crate::telemetry_dashboard) fn now_rfc3339() -> String {
    #[cfg(target_arch = "wasm32")]
    let now = time::OffsetDateTime::from_unix_timestamp((js_sys::Date::now() / 1000.) as i64);
    #[cfg(not(target_arch = "wasm32"))]
    let now = Ok::<_, time::error::ComponentRange>(time::OffsetDateTime::now_utc());
    now.ok()
        .and_then(|t| {
            t.format(time::macros::format_description!(
                "[year]-[month]-[day]T[hour]:[minute]:[second]Z"
            ))
            .ok()
        })
        .unwrap_or_default()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::telemetry_dashboard) struct Preview {
    overlays: Vec<MapOverlay>,
    saved_id: Option<String>,
    distances: [Option<f64>; 3],
    site: Option<Point>,
}

impl Preview {
    pub(in crate::telemetry_dashboard) fn station(status: &Value) -> Self {
        let overlays = [PREDICTED_PATH, LANDING_AREA, LANDING_SPOT]
            .into_iter()
            .filter_map(|id| {
                serde_json::from_value::<MapOverlay>(status["overlays"][id].clone()).ok()
            })
            .collect();
        let values = &status["landing_area"]["estimate"];
        let distances = ["min_distance_m", "distance_m", "max_distance_m"]
            .map(|key| values[key].as_f64().filter(|d| d.is_finite() && *d >= 0.));
        Self {
            overlays,
            saved_id: None,
            distances,
            site: None,
        }
    }

    pub(in crate::telemetry_dashboard) fn plan(
        plan: &crate::telemetry_dashboard::flight::flight_plans::PlanDoc,
    ) -> Self {
        Self {
            saved_id: Some(plan.id.clone()),
            overlays: plan.map_overlay().cloned().into_iter().collect(),
            distances: [
                None,
                plan.summary.drift_m.filter(|d| d.is_finite() && *d >= 0.),
                None,
            ],
            site: plan
                .site
                .as_ref()
                .and_then(|s| Point::new(s.lat_deg, s.lon_deg)),
        }
    }

    fn geometry(&self) -> Geometry {
        let mut contents = Geometry::default();
        if let Some(point) = self.site.filter(|p| p.on_map()) {
            contents.bounds.push(point);
        }
        for overlay in &self.overlays {
            for track in &overlay.tracks {
                let points = track
                    .points
                    .iter()
                    .map(|coords| {
                        Point::new(
                            coords.first().copied().flatten()?,
                            coords.get(1).copied().flatten()?,
                        )
                        .filter(|p| p.on_map())
                    })
                    .collect::<Vec<_>>();
                contents.bounds.extend(points.iter().flatten().copied());
                contents.lines.push(points);
            }
            for area in &overlay.areas {
                // A missing vertex must never be bridged by a polygon.
                let Some(points) = area
                    .polygon
                    .iter()
                    .map(|p| Point::new(p[0], p[1]).filter(|p| p.on_map()))
                    .collect::<Option<Vec<_>>>()
                else {
                    continue;
                };
                if points.len() < 3 {
                    continue;
                }
                contents.bounds.extend_from_slice(&points);
                contents.areas.push(points);
                contents.label(LANDING_AREA, &area.label);
            }
            for marker in &overlay.markers {
                if marker.kind != "landing" && marker.kind != LANDING_SPOT {
                    continue;
                }
                if let Some(point) =
                    Point::new(marker.lat_deg, marker.lon_deg).filter(|p| p.on_map())
                {
                    contents.bounds.push(point);
                    contents.markers.push(point);
                    contents.label(LANDING_SPOT, &marker.label);
                }
            }
            if !overlay.tracks.is_empty() {
                contents.label(PREDICTED_PATH, &overlay.label);
            }
        }
        contents
    }
}

#[derive(Default)]
struct Geometry {
    bounds: Vec<Point>,
    lines: Vec<Vec<Option<Point>>>,
    areas: Vec<Vec<Point>>,
    markers: Vec<Point>,
    labels: Vec<(&'static str, String)>,
}

impl Geometry {
    fn label(&mut self, layer: &'static str, label: &str) {
        let text = label.trim();
        if !text.is_empty() && !self.labels.iter().any(|(k, v)| *k == layer && v == text) {
            self.labels.push((layer, text.to_string()));
        }
    }

    fn draw(&self, cam: Camera, visible: impl Fn(&str) -> bool) -> Drawing {
        let mut result = Drawing::default();
        if visible(PREDICTED_PATH) {
            for line in &self.lines {
                let mut path = String::new();
                let mut start = true;
                for point in line {
                    let Some(point) = point else {
                        start = true;
                        continue;
                    };
                    let (x, y) = cam.xy(*point);
                    let command = if start { 'M' } else { 'L' };
                    let _ = write!(path, "{command}{x:.2},{y:.2} ");
                    start = false;
                }
                if path.contains('L') {
                    result.paths.push(path);
                }
            }
        }
        if visible(LANDING_AREA) {
            for area in &self.areas {
                let mut points = String::new();
                for point in area {
                    let (x, y) = cam.xy(*point);
                    let _ = write!(points, "{x:.2},{y:.2} ");
                }
                result.areas.push(points);
            }
        }
        if visible(LANDING_SPOT) {
            result
                .markers
                .extend(self.markers.iter().map(|point| cam.xy(*point)));
        }
        result
    }
}

#[component]
fn PreviewLayers() -> Element {
    const SECTION: &str = "flight.preview_layers";
    let opened = remembered_details::is_open(SECTION, false);
    rsx! {
        button {class:"gs-btn gs-btn--ghost",r#type:"button","data-preview-layers":"",
            "aria-expanded":opened.to_string(),
            onclick:move |_|remembered_details::save(SECTION, !opened),"Layers"}
        if opened{
            div {role:"group",aria_label:"Map layers",class:"gs26-preview-layers",
                for (layer_key, (id,label)) in list_keys::keyed([(PREDICTED_PATH,"Predicted path"),(LANDING_AREA,"Landing area"),(LANDING_SPOT,"Landing spot"),(PREVIEW_DISTANCES,"Distance labels")], |row| row.0.to_string()) {
                    {let on=map_layers::shown(id);
                    rsx!{
                        label {key:"{layer_key}",class:"gs26-map-layer-row",
                            span {"{label}"}
                            input {r#type:"checkbox",role:"switch",checked:on,"aria-checked":on.to_string(),"data-preview-layer":id,
                                onchange:move |_|map_layers::set_shown(id,!on)}
                        }
                    }}
                }
            }
        }
    }
}

#[component]
fn Picture(data: Preview) -> Element {
    let geo = data.geometry();
    if geo.bounds.is_empty() {
        return rsx! {p {class:"gs-empty",role:"status","No map positions available."}};
    }
    let camera = Camera::fit(&geo.bounds);
    let drawing = geo.draw(camera, map_layers::shown);
    let visible = map_layers::shown(PREVIEW_DISTANCES);
    let has_distances = data.distances.iter().any(Option::is_some);
    rsx! {
        PreviewLayers {}
        Surface {camera,drawing,selected:data.site}
        for (caption_key, (layer,label)) in list_keys::keyed(&geo.labels, |row| format!("{}-{}",row.0,row.1)) {
            if map_layers::shown(layer) {
                p {key:"{caption_key}",class:"gs-lead","{label}"}
            }
        }
        if visible && has_distances {
            dl {class:"gs26-preview-distances","data-preview-distances":"",
                for (distance_key, (name,value)) in list_keys::keyed(["Minimum","Predicted","Maximum"].into_iter().zip(data.distances), |row| row.0.to_string()) {
                    div {key:"{distance_key}",dt{"{name}"} dd{
                        if let Some(meters)=value {"{meters:.0} m"} else {"Unavailable"}
                    }}
                }
            }
        }
    }
}

/// This read only runs after opening the preview on a page without a live
/// status subscription. It uses the same station/session checks as Simulator.
#[component]
fn StationPicture() -> Element {
    let fetched = use_resource(|| async {
        crate::telemetry_dashboard::flight::simulator_read_status::read_object(
            simulator_page::STATUS_PATH,
            "map data",
        )
        .await
    });
    match fetched.read().as_ref() {
        None => rsx! {p {class:"gs-lead",role:"status","Reading map data…"}},
        Some(Err(message)) => rsx! {p {class:"gs-notice gs-notice--warn",role:"alert","{message}"}},
        Some(Ok(status)) => rsx! {Picture{data:Preview::station(status)}},
    }
}

// Only presentation state belongs here. Don't cache a response, a position or
// a provider under this id. A reopened preview reads its own current source.
fn preview_section(data: Option<&Preview>) -> String {
    match data {
        None => "flightforge.map_preview".to_string(),
        Some(Preview {
            saved_id: Some(id), ..
        }) => format!("flight.plan_map.{id}"),
        Some(_) => "flight.map_preview".to_string(),
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn OverlayPreview(
    #[props(default)] data: Option<Preview>,
) -> Element {
    let section = preview_section(data.as_ref());
    let opened = remembered_details::is_open(&section, false);
    rsx! {
        style {{STYLE}}
        div {class:"gs26-place",
            button {class:"gs-btn gs-btn--ghost",r#type:"button","data-sim-open-map":"",
                "aria-expanded":opened.to_string(),
                onclick:move |_|remembered_details::save(&section, !opened),
                if opened {"Close map preview"} else {"Map preview"}
            }
            if opened {
                section {class:"gs26-place-editor","data-sim-map-preview":"",aria_label:"Station map preview",
                    if let Some(values)=data { Picture{data:values} }else{StationPicture{}}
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
    fn stored_map_expansion_is_independent_of_the_other_displays() {
        let stored = |id: &str| Preview {
            saved_id: Some(id.to_owned()),
            ..Default::default()
        };
        let id = preview_section(Some(&stored("fixture-a")));
        remembered_details::save(&id, true);
        assert!(remembered_details::is_open(&id, false));
        for other in [Some(stored("fixture-b")), Some(Preview::default()), None] {
            assert!(!remembered_details::is_open(
                &preview_section(other.as_ref()),
                false
            ));
        }
        remembered_details::save(&id, false);
        assert!(!remembered_details::is_open(&id, true));
    }

    #[test]
    fn supplied_shapes_have_independent_switches_and_missing_values_break_lines() {
        let input = json!({
            "overlays":{
                "predicted_path":{"tracks":[{"points":[[1,2],[2,3],[],[4,5],[5,6]]}]},
                "landing_area":{"areas":[{"polygon":[[1,1],[2,2],[2,3]]}],
                    "markers":[{"kind":"landing","lat_deg":3,"lon_deg":1}]}
            }
        });
        let record = Preview::station(&input);
        assert_eq!(record.distances, [None; 3]);
        let geometry = record.geometry();
        let camera = Camera::fit(&geometry.bounds);
        let all = geometry.draw(camera, |_| true);
        assert_eq!(all.paths[0].matches('M').count(), 2);
        assert_eq!(all.markers.len(), 1);
        assert_eq!(all.areas.len(), 1);
        for hide in [LANDING_AREA, LANDING_SPOT, PREDICTED_PATH] {
            let image = geometry.draw(camera, |id| id != hide);
            assert_eq!(image.markers.is_empty(), hide == LANDING_SPOT);
            assert_eq!(image.areas.is_empty(), hide == LANDING_AREA);
            assert_eq!(image.paths.is_empty(), hide == PREDICTED_PATH);
        }
    }

    #[test]
    fn a_partial_envelope_is_never_completed_from_another_run() {
        let data = Preview::station(
            &json!({"landing_area":{"estimate":{"distance_m":2.5,"max_distance_m":-9.0}}}),
        );
        assert_eq!(data.distances, [None, Some(2.5), None]);
        assert!(data.geometry().bounds.is_empty());
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn SavedSite(place: gs_sim_core::site::Place) -> Element {
    let Some(point) = Point::new(place.latitude, place.longitude) else {
        return rsx! {p {class:"gs-empty","No saved location."}};
    };
    let name = place
        .name
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("Location");
    rsx! {
        style {{STYLE}}
        div {class:"gs26-place", "data-saved-site":"",
            p {class:"gs-lead",strong {"{name}"} " · {point.text()}"}
            if point.on_map(){Surface {camera:Camera::at(Some(point),14),selected:point}}
        }
    }
}
