//! Shared location display and timestamp for the dashboard and standalone preview.
use super::model::{Camera, Point};
use super::surface::Surface;
use dioxus::prelude::*;

pub(super) const STYLE: &str = include_str!("preview.css");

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
