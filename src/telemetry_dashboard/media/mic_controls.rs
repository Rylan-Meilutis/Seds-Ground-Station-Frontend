//! Mic controls: a panel, opened from Tools on any page, that shows the voice
//! chat page's own controls (microphone, transmit mode and mute, push to talk,
//! microphone gain with the input level, audio output and speaker volume,
//! noise suppression, the connection status line). It is the same voice
//! document as the Voice Chat page (`media_tool_tab::MediaSurface` moves its
//! frame into this panel's slot while the panel is open), so joining, the
//! audio and reconnecting stay exactly as they are; closing the panel keeps
//! voice joined.
//!
//! The panel opens below the header, so it never covers or blocks ABORT.
//!
//! A dropped voice connection rejoins by itself as it was (the page's
//! remembered intent, kept per station in this app's memory by
//! `stream_intent`), so the panel needs no reconnect control of its own.
//!
//! HOOK(voice-drops): the voice page does not offer echo cancellation or
//! automatic gain switches, and it names a rejoin only in its status line.
//! When the voice page gains them, they appear here with it (the panel shows
//! the page itself); a summary in the panel's own header would read them
//! from the page's messages (`gs26-audio-output` is the only one today).
use dioxus::prelude::*;

/// Whether the panel is open. Read by `MediaSurface` to show the voice frame.
pub(in crate::telemetry_dashboard) static MIC_CONTROLS_OPEN: GlobalSignal<bool> =
    Signal::global(|| false);

/// The slot the voice frame fills while the panel is open.
pub(in crate::telemetry_dashboard) const SLOT_ID: &str = "gs26-voice-modal-slot";

/// Open only while the Mic controls tool is on (Settings > Client > Tools).
pub(in crate::telemetry_dashboard) fn is_open() -> bool {
    super::tools_menu::open(
        super::tools_menu::Tool::MicControls,
        *MIC_CONTROLS_OPEN.read(),
    ) && crate::auth::can_join_voice()
}

fn close() {
    *MIC_CONTROLS_OPEN.write() = false;
}

/// The Tools entry. `on_open` closes the Tools menu.
#[component]
pub(in crate::telemetry_dashboard) fn MicControlsToolButton(
    label: &'static str,
    on_open: EventHandler,
) -> Element {
    if !crate::auth::can_join_voice() {
        return rsx! {};
    }
    rsx! {
        button {
            r#type: "button",
            class: "gs26-mic-controls-open",
            "aria-haspopup": "dialog",
            onclick: move |_| {
                *MIC_CONTROLS_OPEN.write() = true;
                on_open.call(());
            },
            "{label}"
        }
    }
}

/// Places the panel's top edge under the lowest header control, ABORT
/// included, on every resize (the header wraps differently by width).
const PLACE_BELOW_HEADER: &str = r#"
const panel=document.getElementById('gs26-mic-panel');
if(panel && !panel.gs26Place){
  const place=()=>{
    if(!panel.isConnected){removeEventListener('resize',place);return;}
    let bottom=0;
    for(const el of document.querySelectorAll('.gs26-header-row,button[class*=gs26-header-abort]')){
      const r=el.getBoundingClientRect();if(r.width&&r.height)bottom=Math.max(bottom,r.bottom);
    }
    panel.style.setProperty('--gs26-mic-top',Math.ceil(bottom)+'px');
  };
  panel.gs26Place=true;addEventListener('resize',place);place();
}
"#;

#[component]
pub(in crate::telemetry_dashboard) fn MicControlsPanel() -> Element {
    use_drop(close);
    // Switching the tool off closes the panel, so switching it on again does not reopen it.
    use_effect(|| {
        if !super::tools_menu::enabled(super::tools_menu::Tool::MicControls)
            && *MIC_CONTROLS_OPEN.peek()
        {
            close();
        }
    });
    if !is_open() {
        return rsx! {};
    }
    rsx! {
        section {
            id: "gs26-mic-panel",
            class: "gs26-mic-panel gs-card",
            role: "dialog",
            "aria-modal": "false",
            "aria-labelledby": "gs26-mic-title",
            onmounted: move |_| {
                document::eval(PLACE_BELOW_HEADER);
            },
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    close();
                }
            },
            div { class: "gs-section-header",
                h2 { id: "gs26-mic-title", "Mic controls" }
                button {
                    r#type: "button",
                    class: "gs-btn gs-btn--ghost",
                    onclick: move |_| close(),
                    "Close"
                }
            }
            p { class: "gs-lead", "Voice chat's own controls. Closing keeps voice joined." }
            div { id: SLOT_ID, class: "gs26-mic-slot" }
        }
    }
}
