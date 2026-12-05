//! The System overview tab (id `live-diagrams`; docs/live-diagrams.md):
//! P&ID-style diagrams, one combined view per station mode (flight, test
//! fire, integrated ground test), chosen from the station's layout
//! (`live_diagram`), plus the network view. Topologies are declarative JSON
//! (`topology.rs`), state is derived by pure rules (`derive.rs`), turned into
//! what each element shows (`shown.rs`) and drawn as one SVG per diagram
//! (`render.rs`). The SVG is built once; the inputs are sampled at 10 Hz and
//! only the elements whose shown value changed are updated, in an animation
//! frame, and nothing runs while the page is hidden (`pace`). Each view can be
//! shown full screen.
use crate::telemetry_dashboard::sleep_ms;
pub(crate) mod derive;
pub(crate) mod include;
pub(crate) mod pace;
pub(crate) mod place;
pub(crate) mod render;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod render_tests;
pub(crate) mod shown;
pub(crate) mod summary;
pub(crate) mod topology;

use super::layout::ThemeConfig;
use super::types::{BoardStatusEntry, NetworkTopologyMsg, NetworkTopologyStatus};
use derive::{ControlView, Inputs, Observed, Value};
use dioxus::prelude::*;
use serde::Deserialize;
use shown::{LiveStore, Shown};
use std::rc::Rc;
use topology::Topology;

const RENDER_INTERVAL_MS: u64 = 100;

/// Audience programme scenes (GroundStation `diagrams::is_scene`): the
/// station draws the same topology, delayed with the video.
/// `diagram-mode` follows the station mode's view; the older per-system
/// scenes (`diagram-fill`, `-av_bay`, `-stand`) still resolve on the station.
pub(crate) const PROGRAM_SCENES: &[(&str, &str)] = &[
    ("diagram-mode", "System overview: this station mode"),
    ("diagram-flight", "System overview: flight (fill + vehicle)"),
    ("diagram-test_fire", "System overview: test fire stand"),
    (
        "diagram-ground_test",
        "System overview: integrated ground test",
    ),
    ("diagram-network", "System overview: network"),
];
const PROGRAM_KEY: &str = "gs26_live_diagram_program_v1";

/// `GET /api/diagrams`: the station's editable topologies.
#[derive(Deserialize, Default)]
struct DiagramsReply {
    #[serde(default)]
    diagrams: Vec<serde_json::Value>,
}

/// Station topologies that validate; any that do not keep the bundled copy.
fn merge_station(bundled: Vec<Topology>, reply: DiagramsReply) -> (Vec<Topology>, Vec<String>) {
    let mut out = bundled;
    let mut problems = Vec::new();
    for value in reply.diagrams {
        let parsed: Result<Topology, Vec<String>> = serde_json::from_value(value)
            .map_err(|e| vec![e.to_string()])
            .and_then(|t: Topology| topology::validate(&t).map(|()| t));
        match parsed {
            Ok(t) => match out.iter_mut().find(|o| o.id == t.id) {
                Some(slot) => *slot = t,
                None => out.push(t),
            },
            Err(errors) => problems.push(errors.join("; ")),
        }
    }
    // A station serves its views expanded; one still carrying `include`
    // that does not expand keeps the bundled copy.
    let dropped = include::expand(&mut out);
    if !dropped.is_empty() {
        for fallback in topology::bundled() {
            if !out.iter().any(|t| t.id == fallback.id) {
                out.push(fallback);
            }
        }
        problems.extend(dropped);
    }
    (out, problems)
}

/// The live stores, read without subscribing (the 10 Hz sampling drives updates).
pub(crate) struct LiveInputs {
    pub boards: Vec<BoardStatusEntry>,
    pub topology: NetworkTopologyMsg,
    pub flight_state: String,
    pub rssi: Option<String>,
    pub now_wall_ms: i64,
    pub now_mono_ms: i64,
}

fn fc_phase_label() -> Option<String> {
    let detail = super::mission_phase::FLIGHT_STATE_DETAIL.peek().clone();
    let label = detail
        .fc_phase
        .map(|p| p.label)
        .filter(|l| !l.trim().is_empty())?;
    Some(if detail.simulated {
        format!("{label} (SIMULATED)")
    } else {
        label
    })
}

/// Drogue/main channel text from what the station actually knows: the FC's
/// phase (deployment), the network flight state (armed after Launch) and the
/// ground-test dry-run flags. Continuity is not reported by the FC.
pub(crate) fn pyro_text(
    main: bool,
    flight_state: &str,
    fc_phase: Option<&str>,
    dry_run: Option<bool>,
) -> String {
    let phase = fc_phase.unwrap_or("");
    let fired = if main {
        ["Reef", "Landed", "Recovery"]
            .iter()
            .any(|p| phase.contains(p))
    } else {
        ["Descent", "Reef", "Landed", "Recovery"]
            .iter()
            .any(|p| phase.contains(p))
    };
    let base = if fired {
        format!(
            "Fired (FC phase {})",
            phase.trim_end_matches(" (SIMULATED)")
        )
    } else if matches!(
        flight_state,
        "Launch" | "Ascent" | "Coast" | "Apogee" | "Descent" | "InFlight" | "Reefing"
    ) {
        "Armed by the FC in flight".into()
    } else {
        "Safe (FC arms after Launch)".into()
    };
    match dry_run {
        Some(true) => format!("{base} · DRY-RUN"),
        _ => base,
    }
}

pub(crate) fn provenance_text() -> String {
    let current = super::station_mode_observer::OBSERVED
        .peek()
        .as_ref()
        .and_then(|o| o.value.current.clone());
    if current.as_ref().is_some_and(|c| c.firmware_sim) {
        "SIMULATED FIRMWARE".into()
    } else if current.as_ref().is_some_and(|c| c.simulation) {
        "SIMULATED".into()
    } else if super::igt::current_simulated_flight() {
        "IGT: FC flight data SIMULATED (replay)".into()
    } else if super::igt::current_active() {
        "IGT: live fill and stand".into()
    } else {
        "Live".into()
    }
}

impl Inputs for LiveInputs {
    fn telemetry(&self, data_type: &str, sender: Option<&str>, index: usize) -> Option<Observed> {
        let row = super::latest_telemetry_row(data_type, sender)?;
        let received = super::telemetry_row_received_ms(&row);
        let age_ms = Some(self.now_wall_ms.saturating_sub(received).max(0));
        if let Some(state) = row.over_range_at(index) {
            return Some(Observed {
                value: Value::OverRange(state),
                age_ms,
            });
        }
        let value = row.values.get(index).copied().flatten()?;
        Some(Observed {
            value: Value::Num(value),
            age_ms,
        })
    }
    fn control(&self, cmd: &str) -> Option<ControlView> {
        let policy = super::ACTION_POLICY_SIGNAL.peek();
        let control = policy.controls.iter().find(|c| c.cmd == cmd)?;
        Some(ControlView {
            actuated: control.actuated,
            requested: control.requested,
            running: control.progress.as_ref().is_some_and(|p| {
                matches!(
                    p.state,
                    super::ControlProgressState::Starting | super::ControlProgressState::Running
                )
            }),
        })
    }
    fn board(&self, sender: &str) -> Option<Observed> {
        let entry = self
            .boards
            .iter()
            .find(|b| b.sender_id == sender || b.board == sender)?;
        if !entry.seen && entry.last_seen_ms.is_none() {
            return None;
        }
        Some(Observed {
            value: Value::Bool(entry.seen),
            age_ms: entry.current_age_ms(self.now_mono_ms).map(|a| a as i64),
        })
    }
    fn status(&self, key: &str) -> Option<Observed> {
        let text = |t: String| {
            Some(Observed {
                value: Value::Text(t),
                age_ms: None,
            })
        };
        if let Some(id) = key.strip_prefix("link:") {
            let link = self.topology.link_health.iter().find(|l| l.id == id)?;
            return Some(Observed {
                value: Value::Health(link.current_state(self.now_mono_ms), link.summary.clone()),
                age_ms: link
                    .current_age_ms(self.now_mono_ms)
                    .map(|a| a.min(i64::MAX as u64) as i64),
            });
        }
        if let Some(sender) = key.strip_prefix("topology:") {
            let node = self
                .topology
                .nodes
                .iter()
                .find(|n| n.sender_id.as_deref() == Some(sender))?;
            return Some(Observed {
                value: Value::Bool(node.status != NetworkTopologyStatus::Offline),
                age_ms: node.current_age_ms(self.now_mono_ms).map(|a| a as i64),
            });
        }
        let igt = super::igt::IGT_STATUS.peek().clone();
        match key {
            "flight_state" => text(super::types::display_flight_state(&self.flight_state)),
            "fill_phase" => {
                let detail = super::mission_phase::FLIGHT_STATE_DETAIL.peek().clone();
                detail
                    .fill_phase_label
                    .filter(|l| !l.trim().is_empty())
                    .or_else(|| {
                        detail
                            .fill_phase
                            .filter(|p| !p.is_empty())
                            .map(|p| super::types::display_flight_state(&p))
                    })
                    .and_then(text)
            }
            "fc_phase" => fc_phase_label().and_then(text),
            "estimator" => super::fc_estimator_notice::FC_ESTIMATOR
                .peek()
                .as_ref()
                .map(|e| {
                    if e.label.is_empty() {
                        e.state.clone()
                    } else {
                        e.label.trim_start_matches("FC estimator: ").to_string()
                    }
                })
                .filter(|l| !l.is_empty())
                .and_then(text),
            "estimator_rate_hz" => super::fc_estimator_notice::FC_ESTIMATOR
                .peek()
                .as_ref()
                .and_then(|e| e.rate_hz)
                .map(|r| format!("{r:.0} cycles/s"))
                .and_then(text),
            "igt_mode" => igt
                .filter(|_| super::igt::current_active())
                .map(|s| {
                    let pyro = if s.live_pyro {
                        "LIVE PYRO"
                    } else {
                        "pyro DRY-RUN"
                    };
                    format!("{} · {pyro}", s.mode_label())
                })
                .and_then(text),
            "pyro_drogue" | "pyro_main" => {
                let main = key == "pyro_main";
                let dry = igt
                    .filter(|s| s.supported && super::igt::current_active())
                    .map(|s| {
                        if main {
                            s.main_dry_run
                        } else {
                            s.drogue_dry_run
                        }
                    });
                text(pyro_text(
                    main,
                    &self.flight_state,
                    fc_phase_label().as_deref(),
                    dry,
                ))
            }
            "pyro_continuity" => None,
            "fc_sd" => igt
                .and_then(|s| {
                    s.sd_ready.map(|ready| match (ready, s.sd_retry_pending) {
                        (true, _) => "Ready".to_string(),
                        (false, true) => "Not ready (retry pending)".into(),
                        (false, false) => "Not ready".into(),
                    })
                })
                .and_then(text),
            "radio_rssi" => self.rssi.clone().and_then(text),
            "provenance" => text(provenance_text()),
            _ => None,
        }
    }
    fn igt(&self) -> bool {
        super::igt::current_active()
    }
}

#[derive(Deserialize)]
struct AntennaRssi {
    #[serde(default)]
    rssi: Option<RssiValue>,
}
#[derive(Deserialize)]
struct RssiValue {
    value: f64,
    unit: String,
    #[serde(default)]
    source: String,
}

/// The view the station mode shows: the layout's `live_diagram` (the station
/// resolves it per mode), else, for a layout without one (an older station or
/// replay bundle), from the mode flags: test fire, integrated ground test or
/// flight (normal, HITL, testing).
pub(crate) fn mode_view(layout_view: Option<&str>, test_fire: bool, igt: bool) -> String {
    match layout_view.map(str::trim).filter(|v| !v.is_empty()) {
        Some(view) => legacy_view(view).unwrap_or(view).to_string(),
        None if igt => "ground_test".into(),
        None if test_fire => "test_fire".into(),
        None => "flight".into(),
    }
}

/// The per-system views the mode views replaced.
pub(crate) fn legacy_view(id: &str) -> Option<&'static str> {
    match id {
        "fill" | "av_bay" => Some("flight"),
        "stand" => Some("ground_test"),
        _ => None,
    }
}

/// The topology to draw: the operator's pick if it exists, else the mode's
/// view, else the first available.
fn pick<'a>(list: &'a [Topology], chosen: Option<&str>, mode: &str) -> Option<&'a Topology> {
    let find = |id: &str| list.iter().find(|t| t.id == id);
    chosen
        .and_then(find)
        .or_else(|| find(mode))
        .or_else(|| list.first())
}

/// Tab order: the mode's view first, then the other mode views, then the
/// rest (the system overview, and any per-system view an older bundle serves).
fn ordered(list: &[Topology], mode: &str) -> Vec<Topology> {
    let rank = |t: &Topology| match t.id.as_str() {
        id if id == mode => 0,
        id if topology::BUNDLED.iter().any(|(b, _)| *b == id) => 1,
        _ => 2,
    };
    let mut out = list.to_vec();
    out.sort_by_key(|t| {
        (
            rank(t),
            topology::BUNDLED
                .iter()
                .position(|(b, _)| *b == t.id)
                .unwrap_or(usize::MAX),
        )
    });
    out
}

fn persist_get(key: &str) -> Option<String> {
    super::persist::get_string(key)
}

pub(crate) const PAGE_CSS: &str = r#"
.gs26-pid-page { height:100%; min-height:0; display:flex; flex-direction:column; gap:8px; padding:10px 12px; box-sizing:border-box; overflow:auto; }
.gs26-pid-toolbar { display:flex; flex-wrap:wrap; gap:8px; align-items:center; }
.gs26-pid-toolbar button { font:inherit; min-height:40px; padding:6px 12px; border-radius:10px; border:1px solid var(--pid-border); background:transparent; color:var(--pid-text); cursor:pointer; }
.gs26-pid-toolbar button[aria-pressed=true] { background:var(--pid-surface-alt); border-color:var(--pid-text); font-weight:650; }
.gs26-pid-toolbar .gs26-pid-note { font-size:12px; color:var(--pid-muted); }
.gs26-pid-wrap { flex:1 1 auto; min-height:260px; display:flex; flex-direction:column; border:1px solid var(--pid-border); border-radius:14px; background:var(--pid-surface); padding:8px; box-sizing:border-box; }
.gs26-pid-wrap[data-program=true] { aspect-ratio:16/9; flex:0 0 auto; width:min(100%, calc((100vh - 140px) * 16 / 9)); margin:0 auto; padding:16px 20px; }
.gs26-pid-title { display:flex; gap:10px; align-items:center; flex-wrap:wrap; color:var(--pid-text); margin-bottom:4px; }
.gs26-pid-title > .gs26-info-button { margin:0 !important; }
.gs26-pid-title strong { font-size:18px; }
.gs26-pid-wrap[data-program=true] .gs26-pid-title strong { font-size:26px; }
.gs26-pid-badge { font-size:12px; font-weight:700; letter-spacing:.05em; padding:2px 8px; border-radius:999px; border:1px solid currentColor; }
.gs26-pid-badge[data-sim=true] { color:#d03b3b; }
.gs26-pid-tag { font-size:11px; font-weight:600; color:var(--pid-muted); margin-left:6px; }
.gs26-pid-full-btn { margin-left:auto; font:inherit; font-size:13px; min-height:36px; padding:4px 12px; border-radius:10px; border:1px solid var(--pid-border); background:var(--pid-surface-alt); color:var(--pid-text); cursor:pointer; }
.gs26-pid-svg { flex:1 1 auto; min-height:0; display:flex; align-items:center; justify-content:center; }
.gs26-pid-wrap[data-program=false][data-full=false] { flex:0 0 auto; }
/* Fit the width; fit the height too unless that would draw it below the
   readable scale (--pid-readable-h, render::READABLE_SCALE): then it scrolls. */
.gs26-pid-wrap[data-program=false][data-full=false] .gs26-pid-svg { display:block; }
.gs26-pid-wrap[data-program=false][data-full=false] .gs26-pid-svg > .gs26-pid { max-height:max(calc(100vh - 96px), var(--pid-readable-h, 0px)); }
.gs26-pid-wrap[data-full=true] { position:fixed; inset:0; z-index:2147483000; width:auto; height:auto; max-width:none; aspect-ratio:auto; margin:0; border:0; border-radius:0; box-sizing:border-box;
  padding:max(10px, env(safe-area-inset-top)) max(12px, env(safe-area-inset-right)) max(10px, env(safe-area-inset-bottom)) max(12px, env(safe-area-inset-left)); overflow:hidden; }
/* Full screen fills the screen: the title row, then the diagram scaled to its
   box at its aspect ratio (view box, xMidYMid meet), and the legend below it
   or, where the height limits the diagram and a column beside it leaves the
   diagram larger, in that column (data-legend, chosen on resize by FIT_JS). */
.gs26-pid-wrap[data-full=true] { display:grid; grid-template-columns:minmax(0,1fr); grid-template-rows:auto minmax(0,1fr) auto; column-gap:16px; }
.gs26-pid-wrap[data-full=true] > .gs26-pid-title { grid-column:1 / -1; }
.gs26-pid-wrap[data-full=true] > .gs26-pid-svg { min-width:0; }
.gs26-pid-wrap[data-full=true][data-legend=side] { grid-template-columns:minmax(0, var(--pid-fit-w, 1fr)) auto; grid-template-rows:auto minmax(0,1fr); justify-content:center; }
.gs26-pid-wrap[data-full=true][data-legend=side] > .gs26-pid-legend { grid-column:2; grid-row:2; flex-direction:column; flex-wrap:nowrap; align-self:center; max-width:240px; max-height:100%; overflow:auto; padding-top:0; }
/* Full screen fits the whole diagram, never below render::FIT_MIN_SCALE:
   smaller than that (a phone), it keeps that scale and pans inside the screen. */
.gs26-pid-wrap[data-full=true] .gs26-pid-svg { display:block; overflow:auto; overscroll-behavior:contain; }
.gs26-pid-wrap[data-full=true] .gs26-pid-svg > .gs26-pid { width:max(100%, var(--pid-fit-min-w, 0px)); height:max(100%, var(--pid-fit-min-h, 0px)); max-height:none; }
.gs26-pid-wrap:fullscreen { width:100vw; height:100vh; }
.gs26-pid-legend { display:flex; flex-wrap:wrap; gap:6px 14px; font-size:12px; color:var(--pid-text); padding-top:6px; }
.gs26-pid-legend-item { display:inline-flex; align-items:center; gap:6px; }
.gs26-pid-dot { display:inline-block; width:12px; height:12px; border-radius:3px; box-sizing:border-box; }
.gs26-pid-page[data-embedded=true] { overflow:hidden; padding:8px; }
.gs26-pid-page[data-embedded=true] .gs26-pid-wrap[data-full=false] { flex:1 1 auto; min-height:0; }
.gs26-pid-page[data-embedded=true] .gs26-pid-wrap[data-full=false] .gs26-pid-svg { overflow:auto; overscroll-behavior:contain; }
.gs26-pid-page[data-embedded=true] .gs26-pid-wrap[data-full=false] .gs26-pid-svg > .gs26-pid { width:100%; height:auto; max-height:max(100%, var(--pid-readable-h, 0px)); }
@media (max-width:640px) {
  .gs26-pid-page { padding:6px; } .gs26-pid-wrap[data-full=true] .gs26-pid-legend { display:none; }
  /* A phone: the summary, the diagram and the legend scroll as one page. */
  .gs26-pid-page[data-embedded=true] { overflow:auto; }
  .gs26-pid-page[data-embedded=true] .gs26-pid-wrap[data-full=false] { flex:0 0 auto; }
  .gs26-pid-page[data-embedded=true] .gs26-pid-wrap[data-full=false] .gs26-pid-svg { flex:0 0 auto; overflow:visible; }
  .gs26-pid-page[data-embedded=true] .gs26-pid-wrap[data-full=false] .gs26-pid-svg > .gs26-pid { max-height:none; }
}
"#;

/// Phone width: the summary shows above the diagram (`summary.rs`). The same
/// breakpoint as the page CSS.
const NARROW_QUERY: &str = "(max-width:640px)";
static NARROW_WATCH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Whether the page is phone width, updated only when it crosses the
/// breakpoint (a `matchMedia` listener, removed with the component).
fn use_narrow() -> Signal<bool> {
    let mut narrow = use_signal(|| false);
    let id = use_hook(|| NARROW_WATCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    use_future(move || async move {
        let mut script = document::eval(&format!(
            "const media = window.matchMedia('{NARROW_QUERY}');
             const changed = () => dioxus.send(media.matches);
             window.__gs26PidNarrow{id}?.();
             window.__gs26PidNarrow{id} = () => {{ media.removeEventListener('change', changed); delete window.__gs26PidNarrow{id}; }};
             media.addEventListener('change', changed);
             changed();"
        ));
        while let Ok(value) = script.recv::<bool>().await {
            if *narrow.peek() != value {
                narrow.set(value);
            }
        }
    });
    use_drop(move || {
        document::eval(&format!("window.__gs26PidNarrow{id}?.()"));
    });
    narrow
}

/// Legend placement in full screen: a `ResizeObserver` on
/// the panel (no per-frame work) compares the diagram's scale with the legend
/// below and beside it, once per size change, and keeps the larger
/// (`data-legend`). Removed with the panel or when it stops filling.
const FIT_JS: &str = r#"
const id = __ID__, key = '__gs26PidFit' + id;
window[key]?.();
const panel = document.querySelector('[data-fit-id="' + id + '"]');
if (panel && __ON__ && window.ResizeObserver) {
  let w = -1, h = -1;
  let vb = null;
  const scale = () => {
    const box = panel.querySelector('.gs26-pid-svg');
    vb = box?.querySelector('svg.gs26-pid')?.viewBox?.baseVal;
    return vb && vb.width && vb.height ? Math.min(box.clientWidth / vb.width, box.clientHeight / vb.height) : 0;
  };
  const ro = new ResizeObserver((entries) => {
    const r = entries[entries.length - 1].contentRect;
    if (r.width === w && r.height === h) return;
    w = r.width; h = r.height;
    panel.style.removeProperty('--pid-fit-w');
    panel.dataset.legend = 'side'; const side = scale();
    panel.dataset.legend = 'below'; const below = scale();
    if (side > below * 1.02) {
      // The diagram's column is as wide as the diagram drawn, so the diagram
      // and its legend sit together in the middle.
      panel.style.setProperty('--pid-fit-w', Math.ceil(vb.width * side) + 'px');
      panel.dataset.legend = 'side';
    }
  });
  ro.observe(panel);
  window[key] = () => { ro.disconnect(); delete panel.dataset.legend; panel.style.removeProperty('--pid-fit-w'); delete window[key]; };
} else if (panel) { delete panel.dataset.legend; panel.style.removeProperty('--pid-fit-w'); }
"#;
static FIT_WATCH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn fit_js(id: u32, on: bool) -> String {
    FIT_JS
        .replace("__ID__", &id.to_string())
        .replace("__ON__", if on { "true" } else { "false" })
}

/// The panel shown full screen (`FULLSCREEN_JS`).
const PANEL_ID: &str = "gs26-pid-panel";

/// Full screen: the Fullscreen API where the platform has it for elements
/// (browsers, WebView2, WebKitGTK; prefixed on Safari), and in any case the
/// panel covers the viewport (`data-full`), which is all an iPhone, or a
/// webview that refuses the API, gets. Esc, the platform's own exit and the
/// panel's button all leave it; the script reports `exit` once.
const FULLSCREEN_JS: &str = r#"
const el = document.getElementById('gs26-pid-panel');
let done = false;
const current = () => document.fullscreenElement || document.webkitFullscreenElement || null;
const finish = () => {
  if (done) return; done = true;
  document.removeEventListener('fullscreenchange', onChange);
  document.removeEventListener('webkitfullscreenchange', onChange);
  document.removeEventListener('keydown', onKey, true);
  if (current()) { try { (document.exitFullscreen || document.webkitExitFullscreen).call(document)?.catch?.(() => {}); } catch (_) {} }
  delete window.__gs26PidExit;
  dioxus.send('exit');
};
const onChange = () => { if (!current()) finish(); };
const onKey = (e) => { if (e.key === 'Escape' || e.key === 'Esc') { e.preventDefault(); finish(); } };
window.__gs26PidExit?.();
window.__gs26PidExit = finish;
done = false;
document.addEventListener('fullscreenchange', onChange);
document.addEventListener('webkitfullscreenchange', onChange);
document.addEventListener('keydown', onKey, true);
const request = el && (el.requestFullscreen || el.webkitRequestFullscreen);
let native = false;
if (request) {
  try { const p = request.call(el); native = true; p?.catch?.(() => { native = false; }); } catch (_) { native = false; }
}
dioxus.send(native ? 'native' : 'overlay');
el?.focus?.({ preventScroll: true });
"#;

/// Full-screen state of a diagram view and the handlers that change it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Fullscreen {
    pub on: Signal<bool>,
}

impl Fullscreen {
    pub(crate) fn enter(mut self) {
        if *self.on.peek() {
            return;
        }
        self.on.set(true);
        let mut on = self.on;
        spawn(async move {
            let mut script = document::eval(FULLSCREEN_JS);
            while let Ok(message) = script.recv::<String>().await {
                if message == "exit" {
                    break;
                }
            }
            on.set(false);
        });
    }
    pub(crate) fn exit(mut self) {
        document::eval("window.__gs26PidExit?.()");
        self.on.set(false);
    }
}

#[component]
fn ProvenanceBadge(provenance: Signal<String>) -> Element {
    let provenance = provenance.read();
    let simulated = provenance.as_str() != "Live";
    rsx! { span { class: "gs26-pid-badge", "data-sim": simulated.to_string(), "{provenance}" } }
}

/// The diagram with its title (the view's explanation behind the (i)
/// button), provenance badge, full-screen button and legend; shared by the
/// dashboard tab and the broadcast-size view. Renders once per topology,
/// size or full-screen change; the live values reach the elements through
/// `store` without re-rendering it.
#[component]
pub(crate) fn DiagramPanel(
    topology: Topology,
    store: LiveStore,
    program: bool,
    #[props(default)] fullscreen: Option<Fullscreen>,
    #[props(default)] mode_view: bool,
) -> Element {
    let full = fullscreen.is_some_and(|f| *f.on.read());
    let narrow = *use_narrow().read();
    // Full screen fills the screen; Mission Live's overview keeps the
    // readable scale and scrolls instead (`PAGE_CSS`).
    let fit_id = use_hook(|| FIT_WATCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    use_effect(use_reactive!(|full| {
        document::eval(&fit_js(fit_id, full));
    }));
    use_drop(move || {
        document::eval(&format!("window.__gs26PidFit{fit_id}?.()"));
    });
    rsx! {
        div { class: "gs26-pid-wrap", id: PANEL_ID, tabindex: "-1", "data-program": program.to_string(), "data-full": full.to_string(),
            "data-fit-id": "{fit_id}",
            "data-diagram-panel": topology.id.clone(), role: if full { "dialog" } else { "group" },
            "aria-label": "{topology.title}", "aria-modal": if full { "true" } else { "false" },
            onkeydown: move |e: KeyboardEvent| {
                if e.key() == Key::Escape && let Some(f) = fullscreen { f.exit(); }
            },
            div { class: "gs26-pid-title",
                strong { "{topology.title}" }
                if !program && !topology.description.trim().is_empty() {
                    super::settings::info_modal::InfoButton { title: topology.title.clone(), body: topology.description.clone() }
                }
                if mode_view { span { class: "gs26-pid-tag", "station mode view" } }
                ProvenanceBadge { provenance: store.provenance() }
                if let Some(f) = fullscreen {
                    if full {
                        button { class: "gs26-pid-full-btn", r#type: "button", "data-fullscreen": "exit",
                            title: "Leave full screen (Esc)", onclick: move |_| f.exit(), "Exit full screen" }
                    } else {
                        button { class: "gs26-pid-full-btn", r#type: "button", "data-fullscreen": "enter",
                            title: "Show this diagram full screen (Esc leaves)", onclick: move |_| f.enter(), "Full screen" }
                    }
                }
            }
            if narrow && !program && !full {
                summary::Summary { topology: topology.clone(), store: store.clone() }
            }
            div { class: "gs26-pid-svg", render::DiagramSvg { topology: topology.clone(), store: store.clone(), program } }
            render::Legend { topology: topology.clone() }
        }
    }
}

/// The live stores the diagram reads (props of [`LiveDiagram`]).
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LiveSources {
    pub board_status: Signal<Vec<BoardStatusEntry>>,
    pub network_topology: Signal<NetworkTopologyMsg>,
    pub flight_state: Signal<String>,
    pub rssi: Signal<Option<String>>,
}

impl LiveSources {
    fn shown(&self, topology: &Topology) -> Shown {
        let inputs = LiveInputs {
            boards: self.board_status.peek().clone(),
            topology: self.network_topology.peek().clone(),
            flight_state: self.flight_state.peek().clone(),
            rssi: self.rssi.peek().clone(),
            now_wall_ms: super::current_wallclock_ms(),
            now_mono_ms: super::monotonic_now_ms() as i64,
        };
        Shown::new(topology, &derive::derive(topology, &inputs))
    }
}

/// One topology, live. Mounted per topology (the caller keys it), it owns
/// the element signals and the update loop: every 100 ms it derives the
/// state and, only if something shown changed, writes just that in the next
/// animation frame. While the page is hidden it waits for it to show (no
/// timer, no work) and the flow animations pause; the stores it reads stay
/// current meanwhile.
#[component]
fn LiveDiagram(
    topology: Topology,
    sources: LiveSources,
    program: bool,
    fullscreen: Fullscreen,
    mode_view: bool,
) -> Element {
    let fixed = use_hook(|| Rc::new(topology.clone()));
    let store = use_hook(|| LiveStore::new(sources.shown(&fixed), provenance_text()));
    use_future({
        let (fixed, store) = (fixed.clone(), store.clone());
        move || {
            let (fixed, store) = (fixed.clone(), store.clone());
            async move {
                loop {
                    if !pace::page_visible() {
                        store.set_paused(true);
                        pace::until_visible().await;
                        store.set_paused(false);
                    }
                    sleep_ms(RENDER_INTERVAL_MS).await;
                    if !pace::page_visible() {
                        continue;
                    }
                    let (shown, provenance) = (sources.shown(&fixed), provenance_text());
                    // Unchanged: no frame is requested and nothing is written.
                    if store.differs(&shown, &provenance) {
                        pace::next_frame().await;
                        store.apply(shown, provenance);
                    }
                }
            }
        }
    });
    rsx! { DiagramPanel { mode_view, topology, store, program, fullscreen } }
}

/// The live diagram under `key`: a new key (another view, or a new copy of
/// the topology) mounts a new [`LiveDiagram`] with its own signals and loop.
/// Keys only count in a list, hence the one-item loop.
fn live_view(
    key: String,
    mode_view: bool,
    topology: Topology,
    sources: LiveSources,
    program: bool,
    fullscreen: Fullscreen,
) -> Element {
    rsx! {
        for (key, topology) in std::iter::once((key, topology)) {
            LiveDiagram { key: "{key}", mode_view, topology, sources, program, fullscreen }
        }
    }
}

/// The station's topologies (`GET /api/diagrams`) over the bundled copies.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct StationTopologies {
    /// Replaced only when the station serves different content.
    pub list: Signal<Vec<Topology>>,
    pub note: Signal<String>,
    /// `None` until the station answers; then whether it serves at least
    /// one valid topology of its own.
    pub served: Signal<Option<bool>>,
}

/// The mount key of a live view: its id, this app build and a hash of its
/// content. The view is built once per key, so an unchanged topology (the
/// same station reply read again, a bundled copy equal to the station's)
/// keeps its SVG and only updates values, and any change to what is drawn,
/// or a new app build, builds it anew.
pub(crate) fn view_key(topology: &Topology) -> String {
    view_key_for(topology, super::definitions_version::app_build_id())
}

fn view_key_for(topology: &Topology, build: &str) -> String {
    let hash = super::definitions_version::fnv64(&serde_json::to_vec(topology).unwrap_or_default());
    format!("{}-{build}-{hash:016x}", topology.id)
}

/// How often the view checks the station's reported diagrams version (a
/// peek at the dashboard's poll result; nothing is fetched).
const VERSION_CHECK_MS: u64 = 1_000;

/// Fetches the station's topologies on mount, then again whenever the
/// station reports a diagrams version (`definitions_version`) other than the
/// one last read. The list is replaced only when its content changed.
pub(crate) fn use_station_topologies() -> StationTopologies {
    let mut list = use_signal(topology::bundled);
    let mut note = use_signal(|| "Client copy".to_string());
    let mut served = use_signal(|| None::<bool>);
    use_future(move || async move {
        use super::definitions_version::{POLL_MS, diagrams_version, needs_refetch};
        // The station version the shown list answers to.
        let mut shown: Option<String> = None;
        loop {
            // Taken before the request, so an edit made while it runs is
            // read again on the next report.
            let reading = diagrams_version(&super::UrlConfig::base_http());
            match super::http_get_json::<DiagramsReply>("/api/diagrams").await {
                Ok(reply) => {
                    shown = reading;
                    let offered = reply.diagrams.len();
                    let (merged, problems) = merge_station(topology::bundled(), reply);
                    let next_note = if problems.is_empty() {
                        "Station topology".to_string()
                    } else {
                        format!(
                            "Station topology ({} invalid file(s) ignored)",
                            problems.len()
                        )
                    };
                    if *note.peek() != next_note {
                        note.set(next_note);
                    }
                    if *list.peek() != merged {
                        list.set(merged);
                    }
                    let next_served = Some(offered > problems.len());
                    if *served.peek() != next_served {
                        served.set(next_served);
                    }
                }
                Err(_) => {
                    // A failed re-read keeps the station's list it has.
                    if *served.peek() != Some(true) {
                        note.set("Client copy (station serves no topology)".into());
                        served.set(Some(false));
                    }
                    sleep_ms(POLL_MS).await;
                }
            }
            loop {
                sleep_ms(VERSION_CHECK_MS).await;
                let base = super::UrlConfig::base_http();
                if needs_refetch(shown.as_deref(), diagrams_version(&base).as_deref()) {
                    break;
                }
            }
        }
    });
    StationTopologies { list, note, served }
}

/// The antenna's RSSI text, polled every 2 s while the page shows.
fn use_rssi() -> Signal<Option<String>> {
    let mut rssi = use_signal(|| None::<String>);
    use_future(move || async move {
        loop {
            pace::until_visible().await;
            if let Ok(reply) = super::http_get_json::<AntennaRssi>("/api/antenna/status").await {
                let next = reply.rssi.map(|r| {
                    if r.source.is_empty() {
                        format!("{:.1} {}", r.value, r.unit)
                    } else {
                        format!("{:.1} {} ({})", r.value, r.unit, r.source)
                    }
                });
                if *rssi.peek() != next {
                    rssi.set(next);
                }
            }
            sleep_ms(2_000).await;
        }
    });
    rssi
}

#[component]
pub(crate) fn LiveDiagramsTab(
    theme: ThemeConfig,
    board_status: Signal<Vec<BoardStatusEntry>>,
    network_topology: Signal<NetworkTopologyMsg>,
    flight_state: Signal<String>,
    /// The layout's `live_diagram` (the station's view for its mode).
    #[props(default)]
    layout_view: Option<String>,
    #[props(default)] test_fire_mode: bool,
) -> Element {
    super::vehicle_geometry::use_station_geometry();
    let station = use_station_topologies();
    // The operator's pick, with the mode view it was made in: a change of
    // station mode returns to the new mode's view.
    let mut chosen = use_signal(|| None::<(String, String)>);
    let fullscreen = Fullscreen {
        on: use_signal(|| false),
    };
    let mode = mode_view(
        layout_view.as_deref(),
        test_fire_mode,
        super::igt::current_active(),
    );
    let mut program = use_signal(|| persist_get(PROGRAM_KEY).as_deref() == Some("1"));
    let rssi = use_rssi();
    let list = ordered(&station.list.read(), &mode);
    let pick_now = chosen
        .read()
        .as_ref()
        .filter(|(m, _)| *m == mode)
        .map(|(_, id)| id.clone());
    let Some(current) = pick(&list, pick_now.as_deref(), &mode).cloned() else {
        return rsx! { p { role: "status", "No diagram topology is available." } };
    };
    let sources = LiveSources {
        board_status,
        network_topology,
        flight_state,
        rssi,
    };
    let vars = render::theme_vars(&theme);
    let is_program = *program.read();
    let key = view_key(&current);
    let source_note = station.note.read().clone();
    rsx! {
        style { {render::CSS} {PAGE_CSS} {summary::CSS} }
        div { class: "gs26-pid-page", style: "{vars}color:{theme.text_primary};",
            div { class: "gs26-pid-toolbar", role: "toolbar", "aria-label": "Diagram",
                for t in list.iter() {
                    button { key: "pick-{t.id}", r#type: "button", "aria-pressed": (t.id == current.id).to_string(), "data-view": t.id.clone(),
                        title: if t.id == mode { "The view for the station's current mode" } else { "Show this view instead of the mode's" },
                        onclick: { let id = t.id.clone(); let mode = mode.clone(); move |_| chosen.set((id != mode).then(|| (mode.clone(), id.clone()))) },
                        "{t.title}"
                        if t.id == mode { span { class: "gs26-pid-tag", "mode" } }
                    }
                }
                button { r#type: "button", "aria-pressed": is_program.to_string(),
                    title: "A 16:9 frame with larger text for the audience programme, OBS window capture or a wall display",
                    onclick: move |_| { let next = !*program.peek(); super::persist::set_string(PROGRAM_KEY, if next { "1" } else { "0" }); program.set(next); },
                    "Broadcast size"
                }
                span { class: "gs26-pid-note", "{source_note} · updates 10×/s" }
            }
            {live_view(key, current.id == mode, current, sources, is_program, fullscreen)}
        }
    }
}

/// What the station mode's System overview reads, for a view outside the
/// tab (Mission Live's no-camera fallback).
#[derive(Clone, PartialEq)]
pub(crate) struct OverviewSources {
    pub board_status: Signal<Vec<BoardStatusEntry>>,
    pub network_topology: Signal<NetworkTopologyMsg>,
    pub flight_state: Signal<String>,
    pub layout_view: Option<String>,
    pub test_fire_mode: bool,
}

/// The station mode's System overview view alone (no view picker), filling
/// its container: the same live diagram as the tab, built once and updated
/// in place, idle while the page is hidden. `station` comes from the caller,
/// which decides from it whether the station has a diagram at all.
#[component]
pub(crate) fn EmbeddedOverview(
    theme: ThemeConfig,
    sources: OverviewSources,
    station: StationTopologies,
) -> Element {
    super::vehicle_geometry::use_station_geometry();
    let fullscreen = Fullscreen {
        on: use_signal(|| false),
    };
    let rssi = use_rssi();
    let mode = mode_view(
        sources.layout_view.as_deref(),
        sources.test_fire_mode,
        super::igt::current_active(),
    );
    let Some(current) = pick(&station.list.read(), None, &mode).cloned() else {
        return rsx! {};
    };
    let live = LiveSources {
        board_status: sources.board_status,
        network_topology: sources.network_topology,
        flight_state: sources.flight_state,
        rssi,
    };
    let vars = render::theme_vars(&theme);
    let key = view_key(&current);
    rsx! {
        style { {render::CSS} {PAGE_CSS} {summary::CSS} }
        div { class: "gs26-pid-page", "data-embedded": "true", style: "{vars}color:{theme.text_primary};",
            {live_view(key, true, current, live, false, fullscreen)}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pyro_text_reports_only_what_the_station_knows() {
        assert_eq!(
            pyro_text(false, "PadIdle", None, None),
            "Safe (FC arms after Launch)"
        );
        assert_eq!(
            pyro_text(false, "InFlight", Some("Coast"), None),
            "Armed by the FC in flight"
        );
        assert_eq!(
            pyro_text(false, "InFlight", Some("Descent"), None),
            "Fired (FC phase Descent)"
        );
        assert_eq!(
            pyro_text(true, "InFlight", Some("Descent"), None),
            "Armed by the FC in flight"
        );
        assert_eq!(
            pyro_text(true, "InFlight", Some("Reefing (SIMULATED)"), Some(true)),
            "Fired (FC phase Reefing) · DRY-RUN"
        );
    }

    #[test]
    fn a_view_is_rebuilt_only_when_what_it_draws_changed() {
        let bundled = topology::bundled();
        let flight = bundled.iter().find(|t| t.id == "flight").unwrap().clone();
        let key = view_key(&flight);
        assert!(key.starts_with("flight-"), "{key}");
        assert_eq!(
            key,
            view_key(&flight.clone()),
            "the same content: built once"
        );
        let (again, _) = merge_station(
            topology::bundled(),
            DiagramsReply {
                diagrams: vec![serde_json::to_value(&flight).unwrap()],
            },
        );
        assert_eq!(
            view_key(again.iter().find(|t| t.id == "flight").unwrap()),
            key,
            "the station serving the bundled copy does not rebuild it"
        );
        let mut moved = flight.clone();
        moved.title = "Flight (station edit)".into();
        assert_ne!(view_key(&moved), key, "a new title");
        let mut regulator = flight.clone();
        let node = regulator
            .nodes
            .iter_mut()
            .find(|n| n.id == "n2o_reg")
            .unwrap();
        node.sublabel = "set ≈700 psi".into();
        assert_ne!(
            view_key(&regulator),
            key,
            "a Settings value the station draws"
        );
        let other = bundled.iter().find(|t| t.id != "flight").unwrap();
        assert_ne!(view_key(other), key);
        // A new app build rebuilds the same topology; the same build reuses it.
        assert_eq!(view_key_for(&flight, "b43"), view_key_for(&flight, "b43"));
        assert_ne!(view_key_for(&flight, "b43"), view_key_for(&flight, "b44"));
    }

    #[test]
    fn station_topologies_replace_bundled_ones_and_invalid_files_are_ignored() {
        let mut fill: serde_json::Value = serde_json::from_str(topology::BUNDLED[0].1).unwrap();
        fill["title"] = "Flight (station edit)".into();
        let mut broken = fill.clone();
        broken["id"] = "broken".into();
        broken["edges"][0]["to"] = "nowhere".into();
        let (merged, problems) = merge_station(
            topology::bundled(),
            DiagramsReply {
                diagrams: vec![fill, broken],
            },
        );
        assert_eq!(
            merged.iter().find(|t| t.id == "flight").unwrap().title,
            "Flight (station edit)"
        );
        assert!(merged.iter().all(|t| t.id != "broken"));
        assert_eq!(problems.len(), 1);
        assert_eq!(merged.len(), topology::BUNDLED.len());
    }

    #[test]
    fn each_station_mode_gets_its_view_and_old_layouts_fall_back_to_the_mode_flags() {
        // The station's layout names the view (GroundStation `live_diagram`).
        assert_eq!(mode_view(Some("test_fire"), true, false), "test_fire");
        assert_eq!(
            mode_view(Some("flight"), false, true),
            "flight",
            "the layout wins"
        );
        // A layout without it (an older station or replay bundle).
        assert_eq!(mode_view(None, false, false), "flight");
        assert_eq!(mode_view(Some(" "), true, false), "test_fire");
        assert_eq!(mode_view(None, false, true), "ground_test");
        // A layout naming a per-system view of the old set.
        assert_eq!(mode_view(Some("stand"), true, false), "ground_test");
        assert_eq!(mode_view(Some("fill"), false, false), "flight");
        for (_, id) in [
            ("normal", "flight"),
            ("test_fire", "test_fire"),
            ("igt", "ground_test"),
        ] {
            assert!(
                topology::BUNDLED.iter().any(|(b, _)| *b == id),
                "{id} is bundled"
            );
        }
    }

    #[test]
    fn the_mode_view_comes_first_and_an_operator_pick_wins_while_it_exists() {
        let mut list = topology::bundled();
        // An old replay bundle also serves the per-system views.
        let mut legacy = list[0].clone();
        legacy.id = "fill".into();
        list.push(legacy);
        let order: Vec<String> = ordered(&list, "test_fire")
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(
            order,
            ["test_fire", "flight", "ground_test", "network", "fill"]
        );
        assert_eq!(pick(&list, None, "flight").unwrap().id, "flight");
        assert_eq!(
            pick(&list, Some("network"), "flight").unwrap().id,
            "network"
        );
        assert_eq!(
            pick(&list, Some("gone"), "test_fire").unwrap().id,
            "test_fire"
        );
        assert_eq!(
            pick(&list, None, "missing").unwrap().id,
            "flight",
            "first available"
        );
    }
}
