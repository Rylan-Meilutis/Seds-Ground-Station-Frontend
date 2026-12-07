//! Maxima, mini-map and camera cards and the card editor.
use super::*;

#[component]
pub(super) fn MaximaCard(card: Card) -> Element {
    use super::super::mission_phase::{FLIGHT_MAXIMA, MaxQuantity, format_extreme};
    let quantity = MaxQuantity::from_index(card.index);
    let maxima = FLIGHT_MAXIMA.read().clone();
    let (fc, gs) = maxima.quantity(quantity);
    let primary_style = if fc.is_some() {
        "font-size:15px;margin-top:4px;"
    } else {
        "font-size:20px;font-weight:600;margin-top:6px;"
    };
    rsx! {section {class:"gs26-maxima-card","data-quantity":"{card.index}",
        strong {class:"gs26-card-label","{card.label}"}
        if let Some(fc) = fc {
            div {class:"gs26-maxima-fc",style:"font-size:20px;font-weight:600;margin-top:6px;","{format_extreme(quantity, fc)}"}
            small {style:"display:block;color:#94a3b8;","FC-reported value (authoritative)"}
        }
        if let Some(first) = gs.first() {
            div {class:"gs26-maxima-value",style:"{primary_style}","{format_extreme(quantity, first)}"}
        }
        for other in gs.iter().skip(1) {
            small {class:"gs26-maxima-other",style:"display:block;color:#94a3b8;","{format_extreme(quantity, other)}"}
        }
        if fc.is_none() && gs.is_empty() {
            small {style:"display:block;color:#94a3b8;margin-top:6px;",
                if maxima.tracking {"Waiting for flight telemetry"} else {"Tracks from T+ · cleared by T-clock reset or Reset all boards"}
            }
        }
    }}
}

/// Small offline-tile map around the rocket. MapLibre is created only while
/// the card is on screen (IntersectionObserver) and positions are pushed at
/// most every 2 s, only when they change and the page is visible.
pub(super) const MINI_MAP_JS: &str = r#"(function(){if(window.gs26MiniMap)return;
const maps=new Map();const colors={rocket:'#f97316',ground_station:'#38bdf8',rrls:'#facc15'};
const ok=p=>p&&Number.isFinite(p.lat)&&Number.isFinite(p.lon)&&Math.abs(p.lat)<=90&&Math.abs(p.lon)<=180&&!(Math.abs(p.lat)<1e-6&&Math.abs(p.lon)<1e-6);
const dist=(a,b)=>{const R=6371000,r=Math.PI/180,dl=(b.lat-a.lat)*r,dn=(b.lon-a.lon)*r;const h=Math.sin(dl/2)**2+Math.cos(a.lat*r)*Math.cos(b.lat*r)*Math.sin(dn/2)**2;return 2*R*Math.asin(Math.sqrt(h));};
function create(id){const st=maps.get(id),el=document.getElementById(id);if(!st||!el||st.map||!st.visible)return;
 if(!window.maplibregl){el.dataset.miniMapState='no-library';return;}
 const r=st.last&&ok(st.last.rocket)?st.last.rocket:null;
 st.map=new window.maplibregl.Map({container:el,interactive:false,attributionControl:false,fadeDuration:0,center:r?[r.lon,r.lat]:[0,0],zoom:r?15:1,style:{version:8,sources:{t:{type:'raster',tiles:[st.tiles],tileSize:256,maxzoom:17}},layers:[{id:'t',type:'raster',source:'t'}]}});
 st.map.on('error',()=>{el.dataset.miniMapTiles='error';});st.map.on('load',()=>{el.dataset.miniMapState='ready';apply(id);});}
function apply(id){const st=maps.get(id);if(!st||!st.map||!st.last)return;const s=st.last,r=s.rocket;
 for(const k of ['rocket','ground_station','rrls']){const p=s[k];let m=st.markers[k];const inView=ok(p)&&(k==='rocket'||(ok(r)&&dist(r,p)<=3000));
  if(!inView){if(m){m.remove();delete st.markers[k];}continue;}
  if(!m){const d=document.createElement('div');d.className='gs26-mini-map-marker';d.dataset.marker=k;d.title=k;d.style.cssText='width:12px;height:12px;border-radius:50%;background:'+colors[k]+';border:2px solid #0b1220;box-shadow:0 0 0 2px '+colors[k];m=st.markers[k]=new window.maplibregl.Marker({element:d}).setLngLat([p.lon,p.lat]).addTo(st.map);}
  m.setLngLat([p.lon,p.lat]);m.getElement().style.opacity=p.stale?'.45':'1';}
 if(!ok(r))return;const pts=['ground_station','rrls'].map(k=>s[k]).filter(p=>ok(p)&&dist(r,p)<=3000);
 if(!pts.length){st.map.jumpTo({center:[r.lon,r.lat],zoom:15});return;}
 const b=new window.maplibregl.LngLatBounds([r.lon,r.lat],[r.lon,r.lat]);for(const p of pts)b.extend([p.lon,p.lat]);st.map.fitBounds(b,{padding:28,maxZoom:16,duration:0});}
window.gs26MiniMap={
 mount(id,tiles){if(maps.has(id))return;const st={tiles,markers:{},visible:false,map:null,last:null};maps.set(id,st);
  const observe=n=>{const el=document.getElementById(id);if(!maps.has(id))return;if(!el){if(n<120)setTimeout(()=>observe(n+1),50);return;}
   el.dataset.miniMapState='waiting';st.io=new IntersectionObserver(es=>{for(const e of es){st.visible=e.isIntersecting;el.dataset.miniMapVisible=String(st.visible);if(st.visible){create(id);apply(id);}}});st.io.observe(el);};observe(0);},
 update(id,s){const st=maps.get(id);if(!st)return;st.last=s;const el=document.getElementById(id);if(el){el.dataset.rocketLat=ok(s.rocket)?s.rocket.lat.toFixed(6):'';el.dataset.rocketLon=ok(s.rocket)?s.rocket.lon.toFixed(6):'';el.dataset.updates=String((+el.dataset.updates||0)+1);}if(st.visible){create(id);apply(id);}},
 destroy(id){const st=maps.get(id);if(!st)return;maps.delete(id);st.io&&st.io.disconnect();st.map&&st.map.remove();}};})();"#;

#[derive(Clone, PartialEq, Default, Deserialize)]
pub(super) struct StationPoint {
    pub(super) latitude: f64,
    pub(super) longitude: f64,
    #[serde(default)]
    pub(super) stale: bool,
}

#[derive(Clone, PartialEq, Default, Deserialize)]
pub(super) struct StationPoints {
    #[serde(default)]
    pub(super) ground_station: Option<StationPoint>,
    #[serde(default)]
    pub(super) rrls: Option<StationPoint>,
}

pub(super) fn mini_map_snapshot(
    rocket: Option<(f64, f64)>,
    altitude_m: Option<f64>,
    stations: &StationPoints,
) -> String {
    let point = |p: &Option<StationPoint>| {
        p.as_ref()
            .filter(|p| crate::geo_position::valid_lat_lon(p.latitude, p.longitude))
            .map(|p| serde_json::json!({"lat":p.latitude,"lon":p.longitude,"stale":p.stale}))
    };
    serde_json::json!({
        "rocket": crate::geo_position::valid_position(rocket).map(|(lat, lon)| serde_json::json!({"lat":lat,"lon":lon,"alt":altitude_m})),
        "ground_station": point(&stations.ground_station),
        "rrls": point(&stations.rrls),
    }).to_string()
}

#[component]
pub(super) fn MiniMapCard(card: Card, dom_id: String) -> Element {
    let mut readout = use_signal(String::new);
    let mount_id = dom_id.clone();
    use_effect(move || {
        let tiles = super::super::map_tiles_url();
        super::super::js_eval(&format!(
            "{MINI_MAP_JS};window.gs26MiniMap.mount({mount_id:?},{tiles:?});"
        ));
    });
    let drop_id = dom_id.clone();
    use_drop(move || {
        super::super::js_eval(&format!(
            "window.gs26MiniMap&&window.gs26MiniMap.destroy({drop_id:?});"
        ))
    });
    let loop_id = dom_id.clone();
    use_future(move || {
        let id = loop_id.clone();
        async move {
            let mut stations = StationPoints::default();
            let mut last_sent = String::new();
            let mut tick: u32 = 0;
            loop {
                if super::super::dashboard_page_visible() {
                    if tick % 3 == 0
                        && let Ok(next) =
                            super::super::http_get_json::<StationPoints>("/api/antenna/status")
                                .await
                    {
                        stations = next;
                    }
                    tick = tick.wrapping_add(1);
                    let rocket = super::super::latest_rocket_gps_from_store();
                    let altitude = super::super::latest_rocket_gps_altitude_m_from_store();
                    let snapshot = mini_map_snapshot(rocket, altitude, &stations);
                    if snapshot != last_sent {
                        super::super::js_eval(&format!(
                            "window.gs26MiniMap&&window.gs26MiniMap.update({id:?},{snapshot});"
                        ));
                        last_sent = snapshot;
                        let text = match crate::geo_position::valid_position(rocket) {
                            Some(at) => format!(
                                "Rocket {}{}",
                                crate::geo_position::format_lat_lon_deg(Some(at), 5),
                                altitude.map(|a| format!(" · {a:.0} m")).unwrap_or_default()
                            ),
                            None => "Waiting for rocket GPS".to_string(),
                        };
                        if *readout.peek() != text {
                            readout.set(text);
                        }
                    }
                }
                #[cfg(target_arch = "wasm32")]
                gloo_timers::future::TimeoutFuture::new(2000).await;
                #[cfg(not(target_arch = "wasm32"))]
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        }
    });
    rsx! {section {class:"gs26-mini-map-card",
        strong {class:"gs26-card-label","{card.label}"}
        div {id:"{dom_id}",class:"gs26-mini-map",role:"img",aria_label:"Map around the rocket",style:"position:relative;height:220px;margin-top:8px;border-radius:6px;overflow:hidden;background:#102032;"}
        small {class:"gs26-mini-map-readout",style:"display:block;color:#94a3b8;margin-top:4px;", if readout.read().is_empty() {"Waiting for rocket GPS"} else {"{readout}"}}
    }}
}

/// A camera card plays only a started camera that is sending. Cameras are
/// opt-in: an off camera shows "Camera off" and, for a stream manager, Start.
#[component]
pub(super) fn CameraCard(
    card: Card,
    config: super::super::live_stream_tab::LiveStreamConfig,
    error: String,
) -> Element {
    use super::super::live_stream_tab::{CameraState, camera_state};
    let feed = config.streams.iter().find(|feed| feed.id == card.stream_id);
    let state = camera_state(feed);
    let label = feed
        .map(|feed| feed.label.clone())
        .unwrap_or_else(|| card.stream_id.clone());
    let mut pending = use_signal(String::new);
    let control = {
        let id = card.stream_id.clone();
        move |start: bool| {
            let path = super::super::live_stream_tab::camera_control_path(&id, start);
            pending.set(if start {
                "Starting camera…".into()
            } else {
                "Stopping camera…".into()
            });
            spawn(async move {
                match super::super::http_post_json::<
                    serde_json::Value,
                    super::super::live_stream_tab::CameraRunning,
                >(&path, &serde_json::json!({}))
                .await
                {
                    Ok(_) => pending.set(String::new()),
                    Err(error) => pending.set(format!("Camera control failed: {error}")),
                }
            });
        }
    };
    let can_control = config.can_manage_stream;
    rsx! {section {class:"gs26-camera-card","data-camera-state":format!("{state:?}").to_lowercase(),
        strong {class:"gs26-card-label","{card.label}"}
        if !error.is_empty() {p {role:"status","{error}"}}
        else if !config.can_preview_live {p {"Live cameras require operator or stream-management access."}}
        else if card.stream_id.is_empty() {p {"Choose a camera source in Settings → Layout → Dashboard."}}
        else {
            match (state, feed) {
                (CameraState::Live, Some(feed)) => rsx! {
                    iframe {src:super::super::live_stream_tab::media_url(&feed.url),title:card.label.clone(),allow:"autoplay; fullscreen",style:"display:block;width:100%;aspect-ratio:16 / 9;min-height:180px;border:0;margin-top:8px;background:#080d15;", "sandbox":"allow-scripts allow-same-origin"}
                },
                (CameraState::Off, _) => rsx! {
                    div {class:"gs26-camera-off",role:"status",style:"display:flex;flex-direction:column;align-items:center;justify-content:center;gap:8px;width:100%;aspect-ratio:16 / 9;min-height:180px;margin-top:8px;background:#080d15;border-radius:6px;",
                        strong {"Camera off"}
                        small {"{label}"}
                        if !can_control {small {"A stream manager can start it."}}
                    }
                },
                (CameraState::Starting, _) => rsx! {p {role:"status","Camera starting — waiting for {label} to connect"}},
                _ => rsx! {p {role:"status","Camera offline — waiting for {card.stream_id}"}},
            }
            if can_control && matches!(state, CameraState::Off) {
                button {class:"gs26-camera-start",r#type:"button",disabled:!pending.read().is_empty(),onclick:{let mut control=control.clone();move |_| control(true)},"Start camera"}
            }
            if can_control && matches!(state, CameraState::Live | CameraState::Starting) {
                button {class:"gs26-camera-stop",r#type:"button",disabled:!pending.read().is_empty(),onclick:{let mut control=control.clone();move |_| control(false)},"Stop camera"}
            }
            if !pending.read().is_empty() {small {role:"status","{pending}"}}
        }
    }}
}

#[component]
pub(super) fn CardEditor(
    card: Card,
    data_layout: super::super::layout::DataTabLayout,
    section_choices: Vec<String>,
    sender_choices: Vec<String>,
    unit_choices: Vec<String>,
    type_choices: Vec<(String, String)>,
    cameras: Vec<super::super::live_stream_tab::LiveStreamSpec>,
    onchange: EventHandler<Card>,
) -> Element {
    let observed_count = latest_telemetry_row(
        &card.data_type,
        (!card.sender.is_empty()).then_some(card.sender.as_str()),
    )
    .map(|row| row.values.len())
    .unwrap_or(0);
    let channels = card_channels(&data_layout, &card.data_type, card.index, observed_count);
    let ranges = card_ranges(&card);
    let selected_range = ranges
        .iter()
        .position(|range| *range == (card.min, card.max))
        .unwrap_or(0);
    rsx! {div {class:"gs26-card-editor",style:"display:grid;gap:6px;margin-bottom:10px;",
        label {"Title " input {value:card.label.clone(),maxlength:"127",oninput:{let card=card.clone();move |e:Event<FormData>|{let mut c=card.clone();c.label=e.value();onchange.call(c);}}}}
        label {"Section " select {aria_label:"Section",value:card.section.clone(),onchange:{let card=card.clone();move |e:Event<FormData>|{let mut c=card.clone();c.section=e.value();onchange.call(c);}},
            for name in section_choices {option {selected:name==card.section,value:name.clone(),"{name}"}}
        }}
        label {"Display " select {aria_label:"Display",value:card.display.clone(),onchange:{let card=card.clone();move |e:Event<FormData>|{let mut c=card.clone();c.display=e.value();if !pinnable(&c) {c.pinned=false;}match c.display.as_str(){"map"=>{c.data_type="MINI_MAP".into();c.min=0.;c.max=1.;}"maxima"=>{c.data_type="FLIGHT_MAXIMA".into();c.index=c.index.min(2);c.min=0.;c.max=1.;}_=>{}}onchange.call(c);}},
            for kind in ["number","bar","gauge","trend","state","camera","map","maxima"] {option {selected:kind==card.display,value:kind,"{kind}"}}
        }}
        label {"Card width " select {aria_label:"Card width",value:card.width.clone(),onchange:{let card=card.clone();move |e:Event<FormData>|{let mut c=card.clone();c.width=e.value();onchange.call(c);}},option {selected:card.width=="normal",value:"normal","Normal"} option {selected:card.width=="wide",value:"wide","Wide"} option {selected:card.width=="full",value:"full","Full width"}}}
        if card.display == "maxima" {
            label {"Quantity " select {aria_label:"Maximum quantity",value:"{card.index}",onchange:{let card=card.clone();move |e:Event<FormData>|{if let Ok(index)=e.value().parse::<usize>(){let mut c=card.clone();c.index=index.min(2);onchange.call(c);}}},
                for (index,name) in ["Max altitude","Max speed","Max acceleration"].iter().enumerate() {option {selected:index==card.index,value:"{index}","{name}"}}
            }}
            small {"Computed by the GroundStation for the current flight; FC-reported maxima are shown as authoritative when received."}
        } else if card.display == "map" {
            small {"Small offline map around the rocket's latest position, with the GroundStation and RRLS when in view."}
        } else if card.display == "camera" {
            label {"Camera source " select {aria_label:"Camera source",value:card.stream_id.clone(),onchange:{let card=card.clone();move |e:Event<FormData>|{let mut c=card.clone();c.stream_id=e.value();onchange.call(c);}},
                option {selected:card.stream_id.is_empty(),value:"","Choose a camera"}
                if !card.stream_id.is_empty() && !cameras.iter().any(|c|c.id==card.stream_id) {option {selected:true,value:card.stream_id.clone(),"{card.stream_id} (unavailable)"}}
                for camera in cameras {option {selected:camera.id==card.stream_id,value:camera.id.clone(),"{camera.label}"}}
            }}
        } else {
            label {"Data type " select {aria_label:"Data type",style:"min-height:44px;",value:card.data_type.clone(),onchange:{let card=card.clone();move |e:Event<FormData>|onchange.call(card_with_source(card.clone(),e.value()))},
                for (id, label) in type_choices {option {key:"{id}",selected:id==card.data_type,value:id.clone(),"{label}"}}
            }}
            small {"Changing source resets board, channel, unit label and range to its defaults."}
            label {"Board " select {aria_label:"Board",value:card.sender.clone(),onchange:{let card=card.clone();move |e:Event<FormData>|{let mut c=card.clone();c.sender=e.value();onchange.call(c);}},
                for sender in sender_choices {option {selected:sender==card.sender,value:sender.clone(),if sender.is_empty(){"Any board"}else{"{sender}"}}}
            }}
            label {"Channel " select {aria_label:"Channel",value:"{card.index}",onchange:{let card=card.clone();move |e:Event<FormData>|{if let Ok(index)=e.value().parse(){let mut c=card.clone();c.index=index;onchange.call(c);}}},
                for (index,label) in channels {option {selected:index==card.index,value:"{index}","{label}"}}
            }}
            label {"Unit label " select {aria_label:"Unit label",value:card.unit.clone(),onchange:{let card=card.clone();move |e:Event<FormData>|{let mut c=card.clone();c.unit=e.value();onchange.call(c);}},
                for unit in unit_choices {option {selected:unit==card.unit,value:unit.clone(),if unit.is_empty(){"None"}else{"{unit}"}}}
            }}
            label {"Decimal places " select {aria_label:"Decimal places",value:"{card.precision}",onchange:{let card=card.clone();move |e:Event<FormData>|{if let Ok(precision)=e.value().parse(){let mut c=card.clone();c.precision=precision;onchange.call(c);}}},
                for precision in 0..=6 {option {selected:precision==card.precision,value:"{precision}","{precision}"}}
            }}
            label {"Display range " select {aria_label:"Display range",value:"{selected_range}",onchange:{let card=card.clone();let ranges=ranges.clone();move |e:Event<FormData>|{if let Ok(index)=e.value().parse::<usize>() && let Some(&(min,max))=ranges.get(index){let mut c=card.clone();c.min=min;c.max=max;onchange.call(c);}}},
                for (index,(min,max)) in ranges.iter().enumerate() {option {selected:index==selected_range,value:"{index}","{min} to {max}"}}
            }}
            small {"Unit labels do not convert measurements. Saved custom units and ranges remain selectable."}
        }
    }}
}
