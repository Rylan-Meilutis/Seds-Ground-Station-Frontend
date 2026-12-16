//! A local place catalogue. Reading the station's position needs an explicit
//! click. Saving a name never overwrites an administrator's saved location.
use super::model::{Camera, Point, Saved};
use super::surface::Surface;
use crate::telemetry_dashboard::{
    dashboard_connection, list_keys, map::station_fix, persist, remembered_details,
    station_settings_request,
};
use dioxus::prelude::*;
use gs_sim_core::site::{Place, Source};

fn scope() -> String {
    let session = crate::auth::current_status();
    let account = session
        .username
        .filter(|v| !v.is_empty() && session.authenticated && !session.anonymous);
    let role = if account.is_some() {
        "account"
    } else {
        "guest"
    };
    format!(
        "gs26_places_v1.{role}.{}",
        dashboard_connection::personal_dashboard_customization_key()
    )
}

fn list(key: &str) -> Result<Vec<Saved>, &'static str> {
    match persist::get_string(key) {
        None => Ok(Vec::new()),
        Some(data) => Saved::read(&data).ok_or("Could not read saved places on this device."),
    }
}

fn save(key: &str, entry: Saved) -> Result<Vec<Saved>, &'static str> {
    if scope() != key {
        return Err("The connection changed. Open the place picker again.");
    }
    let mut current = list(key)?;
    entry.add_to(&mut current)?;
    let raw = serde_json::to_string(&current).map_err(|_| "Could not save the place.")?;
    persist::set_string(key, &raw);
    if persist::get_string(key).as_deref() != Some(&raw) {
        return Err("Could not save the place on this device.");
    }
    Ok(current)
}

fn from_station(fixes: &station_fix::Snapshot, gps: bool) -> Result<Point, &'static str> {
    let fix = if gps {
        fixes.ground_station.as_ref().filter(|f| f.live())
    } else {
        fixes.pad.as_ref()
    };
    fix.filter(|f| f.usable())
        .and_then(|f| Point::new(f.latitude, f.longitude))
        .ok_or(if gps {
            "The station has no fresh GPS fix."
        } else {
            "The station has no saved pad."
        })
}

#[derive(Clone, PartialEq, Default)]
struct Draft {
    latitude: String,
    longitude: String,
    name: String,
    source: Option<Source>,
}

impl Draft {
    fn point(&self) -> Result<Point, &'static str> {
        Point::parse(&self.latitude, &self.longitude)
    }
    fn select(&mut self, p: Point, source: Source, name: &str) {
        self.latitude = p.lat.to_string();
        self.longitude = p.lon.to_string();
        self.name = name.to_owned();
        self.source = Some(source);
    }
    fn place(&self, p: Point, time: String) -> Place {
        let name = self.name.trim();
        Place {
            latitude: p.lat,
            longitude: p.lon,
            name: (!name.is_empty()).then(|| name.to_owned()),
            source: self.source.unwrap_or(Source::Typed),
            time,
            from: None,
            fetched: None,
            accuracy_m: None,
        }
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn PlaceEditor(
    #[props(default)] on_choose: Option<EventHandler<Place>>,
) -> Element {
    const SECTION: &str = "flight.location_picker";
    let opened = remembered_details::is_open(SECTION, false);
    // Remount on account or station change to clear unsaved coordinates.
    let active_owner = opened.then(scope);
    rsx! {
        div {class:"gs26-place", "data-place-editor":"",
            button {class:"gs-btn gs-btn--ghost",r#type:"button","data-open-place":"",
                "aria-expanded":opened.to_string(),
                onclick:move |_|remembered_details::save(SECTION, !opened),
                if opened {"Close location"} else {"Choose location"}
            }
            for (owner_key, owner) in list_keys::keyed(active_owner, String::clone) {
                Editor {key:"{owner_key}", owner, on_choose}
            }
        }
    }
}

#[component]
fn Editor(owner: String, on_choose: Option<EventHandler<Place>>) -> Element {
    let mut draft = use_signal(Draft::default);
    let mut camera = use_signal(|| Camera::at(None, 1));
    let mut places = use_signal(|| list(&owner));
    let mut query = use_signal(String::new);
    let mut waiting = use_signal(|| false);
    let mut notice = use_signal(|| None::<Result<String, String>>);
    let factory = station_settings_request::use_factory();
    let select = move |p: Point, source: Source, name: &str| {
        draft.write().select(p, source, name);
        camera.set(Camera::at(Some(p), 14));
        notice.set(None);
    };
    let read = move |gps: bool| {
        if *waiting.peek() {
            return;
        }
        waiting.set(true);
        notice.set(None);
        let request = factory.get::<station_fix::Snapshot>(station_fix::STATUS_PATH);
        let before = draft.peek().clone();
        let mut select = select;
        spawn(async move {
            let result = request.await;
            waiting.set(false);
            // A late station read must not undo a later edit or map drag.
            if *draft.peek() != before {
                return;
            }
            match result {
                Ok(fixes) => match from_station(&fixes, gps) {
                    Ok(p) => select(
                        p,
                        if gps {
                            Source::GroundStation
                        } else {
                            Source::LaunchSite
                        },
                        "",
                    ),
                    Err(message) => notice.set(Some(Err(message.to_owned()))),
                },
                Err(_) => notice.set(Some(Err(
                    "Could not read locations from this station.".to_string()
                ))),
            }
        });
    };
    let state = draft();
    let point = state.point().ok();
    let search = query().trim().to_lowercase();
    let entries = places();
    let matches: Vec<_> = entries
        .as_ref()
        .into_iter()
        .flatten()
        .filter(|entry| entry.name.to_lowercase().contains(&search))
        .cloned()
        .collect();
    let mut read_gps = read;
    let mut read_pad = read;
    rsx! {
        style {{super::STYLE}}
        section {class:"gs26-place-editor", "data-place-picker":"", aria_label:"Location",
            if on_choose.is_none() {
                p {class:"gs-lead","Saved places stay on this device."}
            }
            Surface { camera:camera(), selected:point,
                on_point:move |p:Point|{
                    let name=draft.peek().name.clone();
                    draft.write().select(p,Source::Map,&name);
                    notice.set(None);
                }
            }
            if point.is_some_and(|p|!p.on_map()){
                p { class:"gs-disabled-reason", "This latitude is outside the map tiles." }
            }
            div { class:"gs-btn-row",
                button {class:"gs-btn gs-btn--ghost",r#type:"button",onclick:move |_|camera.set(camera().zoomed_at(point, false)), "Zoom out"}
                button {class:"gs-btn gs-btn--ghost",r#type:"button",onclick:move |_|camera.set(camera().zoomed_at(point, true)), "Zoom in"}
            }
            div {class:"gs-btn-row",
                button {class:"gs-btn",r#type:"button",disabled:waiting(),onclick:move |_|read_gps(true),"Use station GPS"}
                button {class:"gs-btn",r#type:"button",disabled:waiting(),onclick:move |_|read_pad(false),"Use current pad"}
            }
            if waiting() {p {class:"gs-disabled-reason",role:"status","Reading station locations…"}}
            for (field_key, (title,lat)) in list_keys::keyed([("Latitude",true),("Longitude",false)], |row| row.0.to_string()) {
                label {key:"{field_key}",class:"gs-form-row",
                    span { class:"gs-form-label","{title}" }
                    input {r#type:"text",maxlength:"30",inputmode:"text",
                        value:if lat {state.latitude.clone()} else {state.longitude.clone()},
                        oninput:move |e|{
                            if lat {draft.write().latitude=e.value();} else {draft.write().longitude=e.value();}
                            draft.write().source=Some(Source::Typed);
                            notice.set(None);
                        }
                    }
                }
            }
            button {class:"gs-btn",r#type:"button",onclick:move |_|match draft.peek().point(){
                Ok(p)=>{camera.set(Camera::at(Some(p),14)); notice.set(None);}
                Err(message)=>notice.set(Some(Err(message.to_owned()))),
            },"Apply coordinates"}
            label { class:"gs-form-row",
                span {class:"gs-form-label","Place name"}
                input { r#type:"text",maxlength:"80",value:"{state.name}",oninput:move |e|{
                    draft.write().name=e.value();notice.set(None);
                }}
            }
            div {class:"gs-btn-row",
                button {class:"gs-btn",r#type:"button",onclick:move |_|{
                    let next=draft.peek();
                    let result=next.point().and_then(|point|
                        Saved::new(&next.name,point).ok_or("Enter a name for this place."))
                        .and_then(|entry|save(&owner,entry));
                    match result{
                        Ok(list)=>{places.set(Ok(list));query.set(String::new());notice.set(Some(Ok("Place saved on this device.".into())));}
                        Err(msg)=>notice.set(Some(Err(msg.to_string()))),
                    }
                },"Save place"}
                if let Some(choose)=on_choose {
                    button {class:"gs-btn gs-btn--primary",r#type:"button",onclick:move |_|{
                        let next=draft.peek();
                        match next.point(){
                            Ok(point)=>{
                                choose.call(next.place(point,super::now_rfc3339()));
                                notice.set(Some(Ok("Location added to this run.".into())));
                            }
                            Err(msg)=>notice.set(Some(Err(msg.to_string()))),
                        }
                    },"Use for this run"}
                }
            }
            if let Some(report)=notice(){
                match report{
                    Ok(message)=>rsx!{p {role:"status",class:"gs-notice","{message}"}},
                    Err(message)=>rsx!{p {role:"alert",class:"gs-notice gs-notice--warn","{message}"}},
                }
            }
            label {class:"gs-form-row",
                span {class:"gs-form-label","Find saved place"}
                input {r#type:"search",maxlength:"80",value:"{query}",oninput:move |e|query.set(e.value())}
            }
            if let Err(reason)=entries {
                p {class:"gs-notice gs-notice--warn","{reason}"}
            } else if matches.is_empty(){
                p {class:"gs-empty",if search.is_empty(){"No places saved on this device."}else{"No matching places."}}
            } else {
                div {class:"gs26-place-list",
                    for (entry_key, entry) in list_keys::keyed(matches, |entry| entry.name.clone()) {
                        button {key:"{entry_key}",class:"gs-btn gs-btn--ghost",r#type:"button",
                            onclick:{let name=entry.name.clone();let mut select=select;move |_|select(entry.point,Source::SavedSite,&name)},
                            "{entry.name}"
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_manual_fallback_is_never_a_gps_fix() {
        let mut fix = station_fix::StationFix {
            latitude: 5.,
            longitude: 10.,
            ..Default::default()
        };
        for (manual, stale) in [(true, false), (false, true), (true, true), (false, false)] {
            fix.manual = manual;
            fix.stale = stale;
            let status = station_fix::Snapshot {
                ground_station: Some(fix.clone()),
                pad: Some(fix.clone()),
                ..Default::default()
            };
            assert_eq!(from_station(&status, true).is_ok(), !manual && !stale);
            assert!(from_station(&status, false).is_ok());
        }
        assert!(from_station(&station_fix::Snapshot::default(), true).is_err());
    }
}
