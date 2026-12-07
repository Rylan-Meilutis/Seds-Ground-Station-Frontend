//! The map's Layers sheet: one toggle per layer (map_layers.rs), opened from the Layers button
//! over the map. A bottom sheet on a phone, a popover beside the buttons on wider screens. It is a
//! modal dialog: focus moves into it and stays there (Tab wraps), Escape, the close button or a
//! tap outside closes it and focus returns to the Layers button.
use super::super::map_layers::{self, KINDS_JS, Kind, Section, sheet_rows};
use super::*;

/// How often the open sheet asks the map what it has to draw (a station or overlay appearing).
const KINDS_POLL_MS: u64 = 1_000;

pub(super) const LAYERS_SHEET_CSS: &str = r#"
    .gs26-map-layers-backdrop { position:absolute; inset:0; z-index:5; background:transparent; }
    .gs26-map-layers-sheet {
      position:absolute; z-index:6; right:64px; top:10px; box-sizing:border-box;
      width:min(340px, calc(100% - 84px)); max-height:calc(100% - 20px); overflow:auto; overscroll-behavior:contain;
      padding:10px 12px 12px; border-radius:12px;
      background:var(--gs26-panel-background, #142033); color:var(--gs26-app-text, #e2e8f0);
      border:1px solid var(--gs26-border, #46566e); box-shadow:0 10px 30px #0008;
      font:500 0.9rem/1.3 var(--gs-font, system-ui, sans-serif);
    }
    .gs26-map-layers-head { display:flex; align-items:center; justify-content:space-between; gap:8px; margin-bottom:4px; }
    .gs26-map-layers-head h2 { margin:0; font-size:1rem; font-weight:800; }
    .gs26-map-layers-close {
      display:grid; place-items:center; width:44px; height:44px; min-width:44px; padding:0; border-radius:10px;
      border:1px solid var(--gs26-border, #46566e); background:var(--gs26-button-background, #1e293b);
      color:var(--gs26-button-text, #e2e8f0); font:700 20px/1 system-ui, sans-serif; cursor:pointer;
    }
    .gs26-map-layers-sheet fieldset { border:0; margin:8px 0 0; padding:0; min-width:0; }
    .gs26-map-layers-sheet legend {
      padding:0; margin-bottom:2px; font-size:0.74rem; font-weight:800; letter-spacing:0.05em;
      text-transform:uppercase; color:var(--gs26-muted-text, #94a3b8);
    }
    .gs26-map-layer-row {
      display:flex; align-items:center; justify-content:space-between; gap:12px; min-height:44px;
      cursor:pointer; border-bottom:1px solid color-mix(in srgb, var(--gs26-border, #46566e) 45%, transparent);
    }
    .gs26-map-layer-row:last-child { border-bottom:0; }
    .gs26-map-layer-row span { flex:1 1 auto; min-width:0; overflow-wrap:anywhere; }
    /* The layer's icon as the maps draw it (layer_icons.rs): a fixed slot, so the labels line up. */
    .gs26-map-layer-row span.gs26-map-layer-icon { flex:0 0 24px; display:grid; place-items:center; width:24px; height:22px; color:var(--gs26-app-text, #e2e8f0); }
    .gs26-map-layer-row span.gs26-map-layer-icon svg { display:block; }
    .gs26-map-layer-row input {
      appearance:none; -webkit-appearance:none; flex:0 0 auto; position:relative; margin:0;
      width:44px; height:26px; border-radius:999px; cursor:pointer;
      background:var(--gs26-button-background, #334155); border:1px solid var(--gs26-border, #46566e);
      transition:background 120ms;
    }
    .gs26-map-layer-row input::after {
      content:""; position:absolute; top:2px; left:2px; width:20px; height:20px; border-radius:50%;
      background:#f8fafc; box-shadow:0 1px 3px #0006; transition:transform 120ms;
    }
    .gs26-map-layer-row input:checked { background:#2563eb; border-color:#60a5fa; }
    .gs26-map-layer-row input:checked::after { transform:translateX(18px); }
    .gs26-map-layer-row input:focus-visible { outline:3px solid #57bde8; outline-offset:2px; }
    /* The recovery search sheet (recovery_search_view.rs) has more to show: a little wider. */
    .gs26-map-search-sheet { width:min(420px, calc(100% - 84px)); }
    /* A phone: a sheet from the bottom of the screen, over the page (and the full-screen map). */
    @media (max-width: 640px) {
      .gs26-map-layers-backdrop { position:fixed; z-index:10000; background:#0007; }
      .gs26-map-layers-sheet {
        position:fixed; z-index:10001; left:0; right:0; top:auto; bottom:0; width:auto; max-height:min(78vh, 78dvh);
        padding:12px 16px max(16px, env(safe-area-inset-bottom)); border-radius:16px 16px 0 0;
        border-left:0; border-right:0; border-bottom:0;
      }
    }
"#;

/// Focus into the sheet, and Tab / Shift+Tab wrap inside it while it is open.
const FOCUS_TRAP_JS: &str = r#"(function(){const s=document.getElementById('gs26-map-layers-sheet');if(!s)return;
const items=()=>Array.from(s.querySelectorAll('button,input,select,textarea,[tabindex]:not([tabindex="-1"])')).filter(e=>!e.disabled&&e.getClientRects().length>0);
const first=items()[0];if(first)first.focus({preventScroll:true});
if(s.__gs26FocusTrap)return;s.__gs26FocusTrap=true;
s.addEventListener('keydown',function(e){if(e.key!=='Tab')return;const l=items();if(!l.length)return;const i=l.indexOf(document.activeElement);
if(e.shiftKey&&i<=0){e.preventDefault();l[l.length-1].focus();}else if(!e.shiftKey&&(i<0||i===l.length-1)){e.preventDefault();l[0].focus();}});})();"#;

const RETURN_FOCUS_JS: &str = "setTimeout(function(){var b=document.querySelector('[data-map-layers-button]');if(b)b.focus({preventScroll:true});},0);";

#[component]
pub(super) fn MapLayersSheet(on_close: EventHandler<()>) -> Element {
    let mut present = use_signal(Vec::<(String, String)>::new);
    // What the map draws now (a station or an overlay may appear while the sheet is open).
    use_future(move || async move {
        loop {
            if let Ok(kinds) = document::eval(KINDS_JS).recv::<Vec<Kind>>().await {
                let next: Vec<(String, String)> =
                    kinds.into_iter().map(|k| (k.id, k.label)).collect();
                if *present.peek() != next {
                    present.set(next);
                }
            }
            crate::telemetry_dashboard::clock::sleep_ms(KINDS_POLL_MS).await;
        }
    });
    use_effect(|| js_eval(FOCUS_TRAP_JS));
    let close = move || {
        on_close.call(());
        js_eval(RETURN_FOCUS_JS);
    };
    let rows = sheet_rows(&present.read(), &map_layers::stored_ids());
    let sections = [Section::View, Section::Markers, Section::Paths];
    rsx! {
        div { class: "gs26-map-layers-backdrop", "data-map-layers-backdrop": "", onclick: move |_| close() }
        div {
            id: "gs26-map-layers-sheet",
            class: "gs26-map-layers-sheet",
            role: "dialog",
            "aria-modal": "true",
            "aria-labelledby": "gs26-map-layers-title",
            "data-map-layers-sheet": "",
            onkeydown: move |event: KeyboardEvent| {
                if event.key() == Key::Escape {
                    event.prevent_default();
                    close();
                }
            },
            div { class: "gs26-map-layers-head",
                h2 { id: "gs26-map-layers-title", "{translate_text(\"Map layers\")}" }
                button { r#type: "button", class: "gs26-map-layers-close", "data-map-layers-close": "",
                    "aria-label": "{translate_text(\"Close map layers\")}", title: "{translate_text(\"Close\")}",
                    onclick: move |_| close(),
                    "×"
                }
            }
            for section in sections {
                if rows.iter().any(|r| r.section == section) {
                    fieldset { key: "{section.title()}",
                        legend { "{translate_text(section.title())}" }
                        for row in rows.iter().filter(|r| r.section == section).cloned() {
                            {layer_toggle(row.id, row.label)}
                        }
                    }
                }
            }
        }
    }
}

fn layer_toggle(id: String, label: String) -> Element {
    let on = map_layers::shown(&id);
    let input_id = format!("gs26-map-layer-{}", id.replace(['.', ':'], "-"));
    rsx! {
        label { key: "{id}", class: "gs26-map-layer-row", r#for: "{input_id}",
            {super::layer_icons::layer_icon(&id)}
            span { "{translate_text(&label)}" }
            input {
                id: "{input_id}",
                r#type: "checkbox",
                role: "switch",
                checked: on,
                "aria-checked": "{on}",
                "data-map-layer": "{id}",
                onchange: move |_| map_layers::set_shown(&id, !on),
            }
        }
    }
}
