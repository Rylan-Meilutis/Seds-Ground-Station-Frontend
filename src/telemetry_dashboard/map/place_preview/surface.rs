//! Draw only tiles already in the local cache. A cache miss leaves the grid
//! visible. Labels use normal HTML flow below the picture at any text size.
use super::model::{Camera, H, Point, W};
use crate::telemetry_dashboard::{flight::sim_charts::cached_tiles, list_keys};
use dioxus::prelude::*;
use std::rc::Rc;

#[derive(Clone, Default, PartialEq)]
pub(super) struct Drawing {
    pub areas: Vec<String>,
    pub paths: Vec<String>,
    pub markers: Vec<(f64, f64)>,
}

async fn select_at(
    at: (f64, f64),
    target: Option<Rc<MountedData>>,
    camera: Camera,
    callback: EventHandler<Point>,
) {
    let Some(node) = target else { return };
    let Ok(rect) = node.get_client_rect().await else {
        return;
    };
    let x = (at.0 - rect.origin.x) / rect.width();
    let y = (at.1 - rect.origin.y) / rect.height();
    if let Some(point) = camera.point(x, y) {
        callback.call(point);
    }
}

#[component]
pub(super) fn Surface(
    camera: Camera,
    #[props(default)] selected: Option<Point>,
    #[props(default)] on_point: Option<EventHandler<Point>>,
    #[props(default)] drawing: Drawing,
) -> Element {
    let tiles = camera.tiles();
    let keys: Vec<_> = tiles.iter().map(|t| t.key).collect();
    let fetched = use_resource(use_reactive!(|keys| async move {
        let images = cached_tiles(keys.clone()).await;
        (keys, images)
    }));
    let mut node = use_signal(|| None::<Rc<MountedData>>);
    let mut dragging = use_signal(|| None::<i32>);
    let editable = on_point.is_some();
    let loaded = fetched.read();
    let images = loaded
        .as_ref()
        .filter(|(asked, _)| *asked == keys)
        .map(|(_, data)| data);
    let background: Vec<_> = tiles
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let url = images?.get(i)?.as_deref()?;
            if !url.starts_with("data:image/") {
                return None;
            }
            Some((i, t.left, t.top, url))
        })
        .collect();
    let blank = images.is_some() && background.is_empty();
    let pin = selected
        .filter(|p| p.on_map())
        .map(|p| camera.xy(p))
        .filter(|(x, y)| (0.0..=W).contains(x) && (0.0..=H).contains(y));
    let description = if editable {
        "Location grid. Tap or drag to select a place, or enter coordinates below."
    } else {
        "Map preview."
    };
    let description = match selected.filter(|_| pin.is_some()) {
        Some(point) => format!("{description} Selected location {}", point.text()),
        None => description.to_owned(),
    };
    rsx! {
        div { class:"gs26-place-surface", "data-place-grid":editable.then_some(""),
            role:"img", aria_label:description,
            onmounted:move |e|node.set(Some(e.data())),
            onpointerdown:move |e|{
                if editable && e.is_primary() && e.trigger_button()==Some(dioxus::html::input_data::MouseButton::Primary){
                    dragging.set(Some(e.pointer_id()));
                }
            },
            onpointerup:move |e|{
                if *dragging.peek()!=Some(e.pointer_id()) {return;}
                dragging.set(None);
                if let Some(callback)=on_point{
                    let p=e.client_coordinates();
                    spawn(select_at((p.x,p.y),node.peek().clone(),camera,callback));
                }
            },
            onpointercancel:move |_|dragging.set(None),
            onpointerleave:move |_|dragging.set(None),
            svg {view_box:"0 0 512 320",width:"100%",height:"100%","aria-hidden":"true",
                for (col_key, n) in list_keys::keyed(1..16, |n| format!("col-{n}")) {
                    line {key:"{col_key}",x1:"{n*32}",x2:"{n*32}",y1:"0",y2:"320",stroke:"var(--gs-line)"}
                }
                for (row_key, n) in list_keys::keyed(1..10, |n| format!("row-{n}")) {
                    line {key:"{row_key}",x1:"0",x2:"512",y1:"{n*32}",y2:"{n*32}",stroke:"var(--gs-line)"}
                }
                for (tile_key, (_,x,y,url)) in list_keys::keyed(background, |row| format!("tile-{}",row.0)) {
                    image {key:"{tile_key}",href:"{url}",x:"{x}",y:"{y}",width:"256",height:"256"}
                }
                for (area_key, (_,area)) in list_keys::keyed(drawing.areas.iter().enumerate(), |row| format!("area-{}",row.0)) {
                    polygon {key:"{area_key}", points:"{area}", fill:"var(--gs-accent)",fill_opacity:"0.25",stroke:"var(--gs-accent)",stroke_width:"2","data-preview-area":""}
                }
                for (path_key, (_,path)) in list_keys::keyed(drawing.paths.iter().enumerate(), |row| format!("track-{}",row.0)) {
                    g {key:"{path_key}", fill:"none",
                        path {d:"{path}",stroke:"var(--gs-surface)",stroke_width:"6" }
                        path {d:"{path}",stroke:"var(--gs-accent)",stroke_width:"3","data-preview-path":"" }
                    }
                }
                for (marker_key, (_,(x,y))) in list_keys::keyed(drawing.markers.iter().enumerate(), |row| format!("marker-{}",row.0)) {
                    circle {key:"{marker_key}",cx:"{x}",cy:"{y}",r:"7",stroke:"var(--gs-surface)",stroke_width:"3",fill:"var(--gs-accent)","data-preview-spot":""}
                }
                if let Some((x,y))=pin{
                    circle {cx:"{x}",cy:"{y}",r:"11",stroke:"var(--gs-surface)",stroke_width:"4",fill:"var(--gs-accent)","data-place-marker":""}
                    circle {cx:"{x}",cy:"{y}",r:"4",fill:"var(--gs-surface)"}
                }
            }
        }
        if blank{
            p {class:"gs-lead","No cached imagery here. Showing the grid."}
        }
    }
}
