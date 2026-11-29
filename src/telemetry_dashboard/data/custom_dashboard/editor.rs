//! Dashboard editor, preview, card details and phase profiles.
use super::*;

/// Bumped when Settings → Layout saves phase profiles.
pub(in crate::telemetry_dashboard::data) static PROFILE_REVISION: GlobalSignal<u64> =
    Signal::global(|| 0);

pub(super) fn display_label(display: &str) -> &'static str {
    match display {
        "camera" => "Camera",
        "map" => "Map",
        "maxima" => "Flight maxima",
        "trend" => "Trend",
        "gauge" => "Gauge",
        "bar" => "Bar",
        "state" => "State",
        _ => "Number",
    }
}

/// Every card as a layout-editor item (hidden ones are offered by + Add),
/// plus templates for new telemetry and camera cards.
pub(in crate::telemetry_dashboard) fn editor_items(
    cards: &[Card],
) -> Vec<super::super::layout_editor::EditorItem> {
    let mut items: Vec<_> = cards
        .iter()
        .map(|card| super::super::layout_editor::EditorItem {
            id: card.id.clone(),
            label: card.label.clone(),
            group: card.section.clone(),
            icon: None,
            locked: false,
            hint: format!("{}|{}", card.width, display_label(&card.display)),
            ..Default::default()
        })
        .collect();
    for (id, label) in [
        ("new:telemetry", "New telemetry card"),
        ("new:camera", "New camera card"),
    ] {
        items.push(super::super::layout_editor::EditorItem {
            id: id.into(),
            label: label.into(),
            group: "New".into(),
            icon: None,
            locked: false,
            hint: if id == "new:camera" {
                "wide|Camera".into()
            } else {
                "normal|Number".into()
            },
            ..Default::default()
        });
    }
    items
}

/// The shown cards, in order: the editor's one slot.
pub(in crate::telemetry_dashboard) fn arrangement(
    cards: &[Card],
) -> super::super::layout_editor::Arrangement {
    vec![
        cards
            .iter()
            .filter(|card| card.visible)
            .map(|card| card.id.clone())
            .collect(),
    ]
}

/// Cards after an editor save: placed cards shown in the editor's order,
/// the rest kept but hidden; `new:*` placements become new cards. Defaults
/// that are not in `cards` (after Reset to defaults) are taken from
/// `defaults`.
pub(in crate::telemetry_dashboard) fn apply_arrangement(
    cards: &[Card],
    defaults: &[Card],
    arrangement: &super::super::layout_editor::Arrangement,
) -> Vec<Card> {
    let placed: Vec<String> = arrangement.first().cloned().unwrap_or_default();
    let mut out: Vec<Card> = Vec::new();
    for id in &placed {
        if let Some(card) = cards
            .iter()
            .chain(defaults.iter())
            .find(|card| &card.id == id)
        {
            if out.iter().any(|c| c.id == card.id) {
                continue;
            }
            let mut card = card.clone();
            card.visible = true;
            out.push(card);
        } else if id.starts_with("new:") {
            let mut card = defaults_template();
            let camera = id.starts_with("new:camera");
            let all: Vec<Card> = cards.iter().chain(out.iter()).cloned().collect();
            card.id = new_card_id(&all, if camera { "camera" } else { "card" });
            if camera {
                card.label = "Live camera".into();
                card.section = "Cameras".into();
                card.display = "camera".into();
                card.width = "wide".into();
            } else {
                card.label = "New telemetry card".into();
            }
            card.visible = true;
            out.push(card);
        }
    }
    for card in cards {
        if !out.iter().any(|c| c.id == card.id) {
            let mut card = card.clone();
            card.visible = false;
            out.push(card);
        }
    }
    out.truncate(32);
    out
}

pub(super) fn defaults_template() -> Card {
    defaults()[0].clone()
}

/// The layout defaults with stable ids, for Reset to defaults.
pub(in crate::telemetry_dashboard) fn default_cards(
    layout: &super::super::layout::DataTabLayout,
    battery: &super::super::layout::BatteryLayoutConfig,
    valves: &[(usize, String)],
) -> Vec<Card> {
    let mut cards = layout_defaults(layout, battery, valves);
    ensure_ids(&mut cards);
    cards
}

/// Save cards edited in Settings and update the live dashboard.
pub(in crate::telemetry_dashboard) fn store_cards(mut target: Signal<Vec<Card>>, next: Vec<Card>) {
    if valid(&next) {
        save(&next);
        target.set(next);
    }
}

/// Miniature of the dashboard for the editor preview: one tile per card at
/// its width, grouped by section like the real dashboard.
#[component]
pub(in crate::telemetry_dashboard) fn DashboardPreview(
    items: Vec<super::super::layout_editor::EditorItem>,
    ids: Vec<String>,
) -> Element {
    let placed: Vec<super::super::layout_editor::EditorItem> = ids
        .iter()
        .filter_map(|id| {
            let base = super::super::layout_editor::template_base(id);
            items
                .iter()
                .find(|item| item.id == *id || item.id == base)
                .cloned()
        })
        .collect();
    let mut sections: Vec<String> = Vec::new();
    for item in &placed {
        let section = if item.group == "New" {
            if item.id.starts_with("new:camera") {
                "Cameras".to_string()
            } else {
                "Fill System".to_string()
            }
        } else {
            item.group.clone()
        };
        if !sections.contains(&section) {
            sections.push(section);
        }
    }
    rsx! {
        div { style: "display:flex;flex-direction:column;gap:8px;font-size:11px;",
            if placed.is_empty() { p { style: "margin:0;color:#94a3b8;", "The dashboard is empty." } }
            for section in sections {
                div { key: "{section}",
                    div { style: "margin:0 0 4px;font-weight:700;color:#94a3b8;", "{section}" }
                    div { style: "display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:4px;",
                        for item in placed.iter().filter(|item| {
                            let s = if item.group == "New" { if item.id.starts_with("new:camera") { "Cameras" } else { "Fill System" } } else { item.group.as_str() };
                            s == section
                        }) {
                            {
                                let mut hint = item.hint.split('|');
                                let width = hint.next().unwrap_or("normal");
                                let kind = hint.next().unwrap_or("");
                                let span = match width { "full" => "1 / -1", "wide" => "span 2", _ => "span 1" };
                                rsx! {
                                    div { key: "{item.id}", style: "grid-column:{span};min-width:0;padding:6px;border:1px solid #475569;border-radius:6px;background:#111a2b;",
                                        div { style: "overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-weight:600;color:#e2e8f0;", "{item.label}" }
                                        div { style: "color:#64748b;", "{kind}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One card's settings (source, display, width, pin) inside the layout
/// editor. Changes apply at once, like before.
#[component]
pub(in crate::telemetry_dashboard) fn CardDetails(
    card_id: String,
    data_layout: super::super::layout::DataTabLayout,
) -> Element {
    let mut cards = use_context::<Signal<Vec<Card>>>();
    let mut cameras = use_signal(Vec::<super::super::live_stream_tab::LiveStreamSpec>::new);
    use_future(move || async move {
        if let Ok(config) = super::super::http_get_json::<
            super::super::live_stream_tab::LiveStreamConfig,
        >("/api/live_streams")
        .await
        {
            cameras.set(config.streams);
        }
    });
    let snapshot = cards.read().clone();
    let Some(index) = snapshot.iter().position(|card| card.id == card_id) else {
        return rsx! { p { "Save the layout first, then open this card to set its data source." } };
    };
    let card = snapshot[index].clone();
    let observed = super::super::LATEST_TELEMETRY_BY_TYPE
        .lock()
        .map(|latest| {
            latest
                .keys()
                .map(|id| super::super::resolve_telemetry_text(*id).to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let type_choices = data_type_choices(&data_layout, &snapshot, observed);
    let section_choices = choice_strings(
        defaults()
            .into_iter()
            .chain(snapshot.iter().cloned())
            .map(|card| card.section)
            .chain(["Cameras".into()]),
    );
    let observed_senders = super::super::LATEST_TELEMETRY_BY_TYPE
        .lock()
        .map(|latest| latest.values().map(|row| row.sender_id).collect::<Vec<_>>())
        .unwrap_or_default();
    let sender_choices = choice_strings(
        defaults()
            .into_iter()
            .chain(snapshot.iter().cloned())
            .map(|card| card.sender)
            .chain(
                observed_senders
                    .into_iter()
                    .map(|id| super::super::resolve_telemetry_text(id).to_string()),
            )
            .chain(
                ["", "GS", "RRLS", "RF", "FC", "PB", "AB", "VB", "GB", "DAQ"].map(str::to_string),
            ),
    );
    let unit_choices = choice_strings(
        defaults()
            .into_iter()
            .chain(snapshot.iter().cloned())
            .map(|card| card.unit)
            .chain(
                [
                    "", "%", "kg", "N", "psi", "psig", "bar", "kPa", "MPa", "V", "A", "°C", "m",
                    "m/s", "m/s²", "g", "deg", "rad", "s", "ms",
                ]
                .map(str::to_string),
            ),
    );
    let pinned_count = snapshot.iter().filter(|c| c.pinned).count();
    rsx! {
        div { class: "gs26-card-details", style: "display:grid;gap:8px;",
            style { {".gs26-card-details label{display:grid;gap:4px;font-size:13px}.gs26-card-details small{color:#94a3b8}"} }
            CardEditor {card:card.clone(),data_layout:data_layout.clone(),section_choices,sender_choices,unit_choices,type_choices,cameras:cameras.read().clone(),
                onchange:move |next:Card|{let mut all=cards.read().clone();if let Some(slot)=all.iter_mut().find(|c|c.id==next.id){*slot=next;}if valid(&all){save(&all);cards.set(all);}}}
            if pinnable(&card) {
                label { style: "display:flex!important;align-items:center;gap:8px;",
                    input { r#type: "checkbox", checked: card.pinned, disabled: !card.pinned && pinned_count >= 8,
                        onchange: move |e: Event<FormData>| { let mut all=cards.read().clone(); if let Some(c)=all.iter_mut().find(|c|c.id==card_id){c.pinned=e.checked();} save(&all); cards.set(all); } }
                    "Pin to the top bar"
                }
            }
        }
    }
}

/// Per-phase dashboards: which cards go on top or hide in each state.
#[component]
pub(in crate::telemetry_dashboard) fn PhaseProfilesEditor() -> Element {
    let cards = use_context::<Signal<Vec<Card>>>();
    let mut profiles = use_signal(load_profiles);
    let mut edit_phase = use_signal(|| super::super::mission_phase::Phase::InFlight);
    let snapshot = cards.read().clone();
    let profiles_snapshot = profiles.read().clone();
    let edit_phase_value = *edit_phase.read();
    let edit_profile = profiles_snapshot
        .profile(edit_phase_value)
        .cloned()
        .unwrap_or_default();
    let mut store = move |next: super::super::mission_phase::PhaseProfiles| {
        save_profiles(&next);
        profiles.set(next);
        *PROFILE_REVISION.write() += 1;
    };
    rsx! {
        div {class:"gs26-phase-profiles",style:"display:grid;gap:8px;",
            label {style:"display:flex;gap:8px;align-items:center;",
                input {r#type:"checkbox",checked:profiles_snapshot.auto_switch,onchange:move |e:Event<FormData>|{let mut next=profiles.read().clone();next.auto_switch=e.checked();store(next);}}
                "Switch with the state"
            }
            label {style:"display:flex;gap:8px;align-items:center;flex-wrap:wrap;","State "
                select {aria_label:"Profile phase",style:"width:auto;",onchange:move |e:Event<FormData>|{if let Some(phase)=super::super::mission_phase::Phase::from_key(&e.value()){edit_phase.set(phase);}},
                    for phase in super::super::mission_phase::Phase::ALL {option {value:phase.key(),selected:phase==edit_phase_value,"{phase.label()}"}}
                }
                super::super::info_modal::InfoButton { title: "Phase profiles".to_string(), body: "Cards marked On top are shown first in this state, in this order, even if hidden on the base dashboard. Cards marked Hidden are left out in this state. Other cards follow in the base order.".to_string() }
            }
            for (index,card) in snapshot.iter().enumerate() {
                {
                    let id=card.id.clone();
                    let top_pos=edit_profile.top.iter().position(|t|*t==id);
                    let mode=if top_pos.is_some(){"top"}else if edit_profile.hidden.contains(&id){"hidden"}else{"base"};
                    let top_len=edit_profile.top.len();
                    rsx!{div {key:"profile-{index}",style:"display:flex;gap:8px;align-items:center;flex-wrap:wrap;",
                        span {style:"flex:1 1 160px;min-width:0;","{card.label}"}
                        select {aria_label:"Placement for {card.label}",style:"width:auto;",
                            onchange:{let id=id.clone();move |e:Event<FormData>|{let mut next=profiles.read().clone();let p=next.profile_mut(edit_phase_value);p.top.retain(|t|*t!=id);p.hidden.retain(|h|*h!=id);match e.value().as_str(){"top"=>p.top.push(id.clone()),"hidden"=>p.hidden.push(id.clone()),_=>{}}store(next);}},
                            option {value:"base",selected:mode=="base","Base"}
                            option {value:"top",selected:mode=="top","On top"}
                            option {value:"hidden",selected:mode=="hidden","Hidden"}
                        }
                        if let Some(pos)=top_pos {
                            button {disabled:pos==0,"aria-label":"Earlier",onclick:move |_|{let mut next=profiles.read().clone();next.profile_mut(edit_phase_value).top.swap(pos,pos-1);store(next);},"↑"}
                            button {disabled:pos+1==top_len,"aria-label":"Later",onclick:move |_|{let mut next=profiles.read().clone();next.profile_mut(edit_phase_value).top.swap(pos,pos+1);store(next);},"↓"}
                        }
                    }}
                }
            }
            button {style:"justify-self:start;",onclick:move |_|{let mut next=profiles.read().clone();let defaults=super::super::mission_phase::PhaseProfiles::default();match defaults.profile(edit_phase_value){Some(p)=>{*next.profile_mut(edit_phase_value)=p.clone();}None=>{next.profiles.remove(edit_phase_value.key());}}store(next);},"Restore this state's default"}
        }
    }
}
