use super::UrlConfig;
use dioxus::prelude::*;

// Keep media documents mounted after their first visit. Switching a dashboard
// tab must not tear down the microphone, audio worklet, or camera connection.
#[component]
pub(super) fn MediaToolTab(
    id: &'static str,
    path: &'static str,
    title: &'static str,
    visible: bool,
) -> Element {
    let mut opened = use_signal(|| visible);
    let mut token = use_signal(crate::auth::current_token);
    let mut shown_visible = use_signal(|| visible);
    use_effect(use_reactive((&visible,), move |(visible,)| {
        shown_visible.set(visible)
    }));
    use_future(move || async move {
        let mut audio_revision = crate::native_voice_audio::revision();
        let mut link = *crate::telemetry_dashboard::WS_CONNECTED_SIGNAL.peek();
        loop {
            let next = crate::auth::current_token();
            if *token.peek() != next {
                token.set(next);
            }
            // The audio output changed (the operator's choice, a headset, an
            // interruption): give the page a fresh `app.audio_output`.
            let revision = crate::native_voice_audio::revision();
            // The dashboard's link to the station came back or went: the
            // voice page rejoins on the way back (`link` in the session).
            let connected = *crate::telemetry_dashboard::WS_CONNECTED_SIGNAL.peek();
            if revision != audio_revision || connected != link {
                audio_revision = revision;
                link = connected;
                send_session(id, token.peek().as_deref(), *shown_visible.peek());
            }
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(500).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    use_audio_output_messages(id);
    use_intent_messages(id);
    // A call this frame's page held ends with the frame: removed, or pointed
    // at another station (`native_voice_call::frame_gone`).
    use_drop(move || crate::native_voice_call::frame_gone(id));
    let mut station = use_signal(UrlConfig::base_http);
    use_effect(use_reactive(
        (&UrlConfig::base_http(),),
        move |(current,)| {
            if *station.peek() != current {
                crate::native_voice_call::frame_gone(id);
                station.set(current);
            }
        },
    ));
    use_effect(use_reactive((&visible,), move |(visible,)| {
        if visible {
            opened.set(true);
        }
        send_session(id, token.read().as_deref(), visible);
    }));
    let base = UrlConfig::base_http();
    let src = format!("{}{path}", base.trim_end_matches('/'));
    // Native builds embed a document from another origin; a frame that cannot
    // load (certificate, address) would otherwise stay blank.
    let notice = use_native_preflight(base, path, title, *opened.read());
    rsx! {
        div { style: if visible { "display:flex;flex-direction:column;height:100%;width:100%;" } else { "display:none;height:100%;width:100%;" },
            if let Some(message) = notice {
                p { role: "alert", style: "margin:0;padding:10px 12px;background:#3b2a0a;color:#ffd892;border-bottom:1px solid #7a5a1c;font:14px/1.4 system-ui,sans-serif;", "{message}" }
            }
            if *opened.read() {
                iframe {
                    id, src, title,
                    style: "flex:1 1 auto;min-height:0;height:100%;width:100%;border:0;",
                    allow: "camera; microphone; autoplay; fullscreen; screen-wake-lock",
                    "sandbox": "allow-scripts allow-same-origin allow-forms allow-downloads",
                    onload: move |_| {
                        // A new document: the old page's call is over; a page
                        // that rejoins says so again.
                        crate::native_voice_call::frame_gone(id);
                        send_session(id, token.read().as_deref(), visible)
                    },
                }
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn use_native_preflight(
    _base: String,
    _path: &'static str,
    _title: &'static str,
    _opened: bool,
) -> Option<String> {
    // The web build loads these pages from its own origin.
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn use_native_preflight(
    base: String,
    path: &'static str,
    title: &'static str,
    opened: bool,
) -> Option<String> {
    let mut notice = use_signal(|| None::<String>);
    use_effect(use_reactive((&base, &opened), move |(base, opened)| {
        if !opened {
            return;
        }
        spawn(async move {
            let skip_tls = super::persisted_skip_tls_for_base_for_native_io(&base);
            let (tx, rx) = futures_channel::oneshot::channel();
            let station = base.clone();
            let _ = std::thread::Builder::new()
                .name("gs26-media-preflight".into())
                .spawn(move || {
                    let _ = tx.send(crate::native_media::preflight_station_document(
                        &station, path, skip_tls,
                    ));
                });
            if let Ok(result) = rx.await {
                notice.set(
                    result
                        .err()
                        .map(|issue| crate::native_media::preflight_message(&issue, title)),
                );
            }
        });
    }));
    notice.read().clone()
}

/// The voice page's `gs26-audio-output` messages (the operator's Phone /
/// Speaker choice and whether voice is joined), from this tab's own frame and
/// origin only, go to `native_voice_audio`, which applies them on iOS and
/// Android.
#[cfg(not(target_arch = "wasm32"))]
fn use_audio_output_messages(id: &'static str) {
    use_future(move || async move {
        let frame = serde_json::to_string(id).unwrap();
        let mut script = document::eval(&format!(
            r#"
            window.addEventListener('message', event => {{
                const frame = document.getElementById({frame});
                if (!frame || event.source !== frame.contentWindow) return;
                if (event.origin !== new URL(frame.src, location.href).origin) return;
                const data = event.data;
                if (data?.type !== 'gs26-audio-output') return;
                dioxus.send({{type: data.type, choice: String(data.choice), active: !!data.active}});
            }});
            "#
        ));
        while let Ok(message) = script.recv::<serde_json::Value>().await {
            crate::native_voice_audio::page_message(&message);
        }
    });
}

/// The voice page's `gs26-intent` messages, from this tab's own frame and
/// origin only, go to `stream_intent` (memory only, per station), and its
/// `gs26-voice-call` messages to `native_voice_call`.
fn use_intent_messages(id: &'static str) {
    use_future(move || async move {
        let frame = serde_json::to_string(id).unwrap();
        let mut script = document::eval(&format!(
            r#"
            window.addEventListener('message', event => {{
                const frame = document.getElementById({frame});
                if (!frame || event.source !== frame.contentWindow) return;
                if (event.origin !== new URL(frame.src, location.href).origin) return;
                const data = event.data;
                if (data?.type === 'gs26-voice-call') {{ dioxus.send({{type: data.type, active: data.active === true}}); return; }}
                if (data?.type !== 'gs26-intent') return;
                dioxus.send({{type: data.type, kind: String(data.kind), intent: data.intent && typeof data.intent === 'object' ? data.intent : null}});
            }});
            "#
        ));
        while let Ok(message) = script.recv::<serde_json::Value>().await {
            // The call keeps background voice on the phones (Android's
            // microphone service); signed out, no call can be on.
            if super::stream_intent::current_owner().is_none() {
                crate::native_voice_call::signed_out();
            } else {
                crate::native_voice_call::page_message(id, &message);
            }
            super::stream_intent::page_message(
                &UrlConfig::base_http(),
                super::stream_intent::current_owner().as_ref(),
                &message,
            );
        }
    });
}

/// A random id for this app run (memory only), sent to the voice page as
/// its device id.
fn run_device_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        let mut random = [0u8; 12];
        let _ = getrandom::fill(&mut random);
        random.iter().map(|b| format!("{b:02x}")).collect()
    })
}

fn send_session(id: &str, token: Option<&str>, visible: bool) {
    // Tokens never enter URLs, storage, or wildcard-origin messages. The target
    // origin comes from the configured iframe URL, including for native clients.
    let id = serde_json::to_string(id).unwrap();
    let owner = token
        .filter(|t| !t.is_empty())
        .and_then(|_| super::stream_intent::current_owner());
    if owner.is_none() {
        crate::native_voice_call::signed_out();
    }
    let payload = serde_json::json!({
        "type": "gs26-session", "token": token.unwrap_or(""), "visible": visible,
        // The page names this platform's settings and never says "browser" in an app.
        "app": crate::native_voice_audio::page_info(),
        // The signed-in account: the page keeps its intent across a renewed
        // session of the same account only.
        "account": owner.as_ref().map(|o| o.account.as_str()).unwrap_or(""),
        // What this account last chose on this station's pages, while the
        // app runs (`stream_intent`; never stored, so a relaunch has none).
        "intent": super::stream_intent::session_value(&UrlConfig::base_http(), owner.as_ref()),
        // The dashboard's own link to the station.
        "link": *crate::telemetry_dashboard::WS_CONNECTED_SIGNAL.peek(),
        // This app run's device id: the station's kick fence holds this
        // device, so a renewed session cannot rejoin past a kick.
        "device": run_device_id(),
    });
    document::eval(&format!(
        r#"
        const frame = document.getElementById({id});
        if (frame?.contentWindow) {{
            // Keep one retry loop per mounted iframe. The first load message
            // can precede the child module listener, especially in webviews.
            // Reusing this bridge avoids creating a new Dioxus eval every tick.
            if (!frame.gs26SessionBridge) {{
                const bridge = {{payload: null}};
                bridge.send = () => {{
                    if (!frame.isConnected) {{
                        clearInterval(bridge.timer);
                        bridge.payload = null;
                        return;
                    }}
                    const origin = new URL(frame.src, location.href).origin;
                    const style = getComputedStyle(document.documentElement);
                    const theme = {{}};
                    for (const name of ['--gs26-app-background','--gs26-app-text','--gs26-panel-background','--gs26-panel-alt-background','--gs26-border','--gs26-text-muted','--gs26-button-background','--gs26-button-border','--gs26-button-text']) {{
                        const value=style.getPropertyValue(name).trim();
                        if(value) theme[name]=value;
                    }}
                    frame.contentWindow?.postMessage({{...bridge.payload,theme}}, origin);
                }};
                bridge.timer = setInterval(bridge.send, 500);
                frame.gs26SessionBridge = bridge;
            }}
            frame.gs26SessionBridge.payload = {payload};
            frame.gs26SessionBridge.send();
        }}
    "#
    ));
}

/// Camera/voice documents outlive dashboard, aiming and stream-only surfaces.
#[component]
pub(in crate::telemetry_dashboard) fn MediaSurface(
    media_visible: bool,
    voice_visible: bool,
    stream_visible: bool,
    children: Element,
) -> Element {
    // Native WebViews need media capture, WebRTC and the live station's
    // iframe navigation set up before these documents mount.
    #[cfg(not(target_arch = "wasm32"))]
    crate::native_media::use_station_media_webview(UrlConfig::base_http());
    // The Mic controls panel shows the same voice document in its own slot.
    let voice_visible = voice_visible || super::mic_controls::is_open();
    use_drop(|| {
        // Iframe capture messages cannot clear their parent lock after removal.
        // Release only this surface's owners; other mounted media stays awake.
        document::eval(
            "for (const owner of ['media-view', 'gs26-media', 'gs26-crew-voice']) { window.GS26StayAwake?.setActive(owner, false); }",
        );
    });
    use_effect(use_reactive(
        (&media_visible, &voice_visible, &stream_visible),
        move |(media, voice, stream)| {
            document::eval(include_str!("../../../station_ui/scripts/stay-awake.js"));
            document::eval(&format!(
                "window.GS26StayAwake?.setActive('media-view', {});",
                media || voice || stream
            ));
        },
    ));
    rsx! {
        div {style:"display:contents;",
            if crate::auth::can_publish_camera() || crate::auth::can_manage_stream() { MediaHost {host:"gs26-camera-host",slot:"gs26-media-slot",visible:media_visible,
                MediaToolTab {id:"gs26-media",path:"/media?embedded=1",title:"Cameras and recordings",visible:media_visible}
            }
            }
            if crate::auth::can_join_voice() { MediaHost {host:"gs26-voice-host",slot:"gs26-voice-slot",panel_slot:super::mic_controls::SLOT_ID,visible:voice_visible,
                MediaToolTab {id:"gs26-crew-voice",path:"/radio?embedded=1",title:"Voice chat",visible:voice_visible}
            }
            }
            {children}
        }
    }
}
#[component]
fn MediaHost(
    host: &'static str,
    slot: &'static str,
    /// A slot that wins while it exists (the Mic controls panel's).
    #[props(default)]
    panel_slot: &'static str,
    visible: bool,
    children: Element,
) -> Element {
    rsx! {div {id:host,"data-visible":visible.to_string(),style:"position:fixed;display:none;z-index:50;",onmounted:move |_|bind_slot(host,slot,panel_slot),{children}}}
}
fn bind_slot(host: &str, slot: &str, panel_slot: &str) {
    let host = serde_json::to_string(host).unwrap();
    let slot = serde_json::to_string(slot).unwrap();
    let panel_slot = serde_json::to_string(panel_slot).unwrap();
    document::eval(&format!(
        r#"
            const host=document.getElementById({host});
            if(host && !host.gs26SlotBridge) {{
                const layout=()=>{{
                    if(!host.isConnected) {{clearInterval(timer);removeEventListener('resize',layout);removeEventListener('scroll',layout,true);return;}}
                    const slot=host.dataset.visible==='true'?(({panel_slot}&&document.getElementById({panel_slot}))||document.getElementById({slot})):null;
                    if(!slot){{host.style.display='none';return;}}
                    const r=slot.getBoundingClientRect();host.style.display=r.width&&r.height?'block':'none';
                    const key=[r.left,r.top,r.width,r.height].join(',');
                    if(key!==host.gs26Bounds){{Object.assign(host.style,{{left:r.left+'px',top:r.top+'px',width:r.width+'px',height:r.height+'px'}});host.gs26Bounds=key;}}
                }};
                const timer=setInterval(layout,250);addEventListener('resize',layout);addEventListener('scroll',layout,true);
                host.gs26SlotBridge=true;layout();
            }}
        "#
    ));
}
