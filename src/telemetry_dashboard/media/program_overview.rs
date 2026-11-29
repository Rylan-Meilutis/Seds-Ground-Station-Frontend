//! Mission Live's no-camera view: while the delayed programme shows no
//! camera, the station mode's System overview covers the programme's video
//! area and the programme's own bar (clock, phase, stats, sound) stays
//! below it. The programme page reports whether it shows that no-camera
//! fallback and how tall its video area is (`gs26-program-fallback`); this
//! view answers whether it covers it (`gs26-program-covered`), so the page
//! leaves its fallback artwork undrawn. A station without a diagram of its
//! own keeps the programme's artwork and valve panel.
use super::layout::ThemeConfig;
use super::live_diagrams::{self, OverviewSources};
use dioxus::prelude::*;
use serde::Deserialize;

/// The Mission Live programme iframe's id.
pub(crate) const PROGRAM_FRAME_ID: &str = "gs26-program-frame";

#[derive(Deserialize, Clone, Copy, PartialEq, Default)]
struct Fallback {
    fallback: bool,
    height: f64,
}

/// Relays the frame's `gs26-program-fallback` messages (only on change) and
/// sends it `gs26-program-covered` whenever its answer differs from
/// `window.__gs26ProgramCover`. One listener: a new one replaces the last,
/// and it removes itself once the frame is gone.
const LISTEN_JS: &str = r#"
const id = __ID__;
window.__gs26ProgramOverlayStop?.();
let last = '';
const onMessage = (event) => {
  const frame = document.getElementById(id);
  if (!frame) { stop(); return; }
  const data = event.data;
  if (event.source !== frame.contentWindow || data?.type !== 'gs26-program-fallback') return;
  const fallback = data.fallback === true;
  const height = Math.max(0, Math.min(10000, Math.round(Number(data.viewport_height) || 0)));
  const want = window.__gs26ProgramCover === true;
  if ((data.covered === true) !== want) {
    try { frame.contentWindow.postMessage({ type: 'gs26-program-covered', covered: want }, new URL(frame.src, location.href).origin); } catch (_) {}
  }
  const key = fallback + '|' + height;
  if (key === last) return;
  last = key;
  dioxus.send({ fallback, height });
};
const stop = () => {
  removeEventListener('message', onMessage);
  if (window.__gs26ProgramOverlayStop === stop) delete window.__gs26ProgramOverlayStop;
};
window.__gs26ProgramOverlayStop = stop;
addEventListener('message', onMessage);
"#;

fn set_cover(covered: bool) {
    let id = serde_json::to_string(PROGRAM_FRAME_ID).unwrap_or_default();
    document::eval(&format!(
        "window.__gs26ProgramCover = {covered};
         const frame = document.getElementById({id});
         try {{ frame?.contentWindow?.postMessage({{ type: 'gs26-program-covered', covered: {covered} }}, new URL(frame.src, location.href).origin); }} catch (_) {{}}"
    ));
}

/// Mounted beside the programme iframe, inside its positioned stage.
#[component]
pub(crate) fn ProgramOverview(theme: ThemeConfig, sources: OverviewSources) -> Element {
    let station = live_diagrams::use_station_topologies();
    let mut report = use_signal(Fallback::default);
    use_future(move || async move {
        let id = serde_json::to_string(PROGRAM_FRAME_ID).unwrap_or_default();
        let mut script = document::eval(&LISTEN_JS.replace("__ID__", &id));
        while let Ok(next) = script.recv::<Fallback>().await {
            if *report.peek() != next {
                report.set(next);
            }
        }
    });
    let Fallback { fallback, height } = *report.read();
    let covered = fallback && height > 0.0 && *station.served.read() == Some(true);
    use_effect(use_reactive!(|covered| set_cover(covered)));
    use_drop(|| {
        set_cover(false);
        document::eval("window.__gs26ProgramOverlayStop?.()");
    });
    if !covered {
        return rsx! {};
    }
    rsx! {
        div { class: "gs26-program-overview", "data-testid": "mission-live-overview",
            role: "region", "aria-label": "System overview (no camera on the programme)",
            style: "position:absolute;left:0;top:0;right:0;height:{height}px;overflow:hidden;z-index:2;background:{theme.tab_shell_background};",
            live_diagrams::EmbeddedOverview { theme: theme.clone(), sources: sources.clone(), station }
        }
    }
}
