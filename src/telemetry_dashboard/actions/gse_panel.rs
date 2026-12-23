#[path = "gse_config_compatibility.rs"]
mod config_compatibility;
use super::recording_download::ExportOwner;
use super::{ActionPolicyMsg, UrlConfig, js_eval, layout::ThemeConfig};
use crate::auth;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

mod settings;
pub(in crate::telemetry_dashboard::actions) use settings::*;
mod qualification;
pub(in crate::telemetry_dashboard) use qualification::*;
mod abort;
pub(in crate::telemetry_dashboard) use abort::*;
mod configuration;
pub(in crate::telemetry_dashboard) use configuration::*;

#[cfg(test)]
mod visibility_tests {
    #[test]
    fn ground_equipment_is_hidden_from_launch_onward() {
        for phase in [
            "Startup",
            "Idle",
            "Fill",
            "PreFill",
            "FillTest",
            "NitrogenFill",
            "NitrousFill",
            "Armed",
        ] {
            assert!(super::ground_visible(phase));
        }
        for phase in [
            "Launch", "InFlight", "Ascent", "Coast", "Apogee", "Descent", "Reefing", "Landed",
            "Recovery", "Aborted", "Unknown", "",
        ] {
            assert!(!super::ground_visible(phase));
        }
    }
}
/// The station's own reason Launch is disabled, if it is.
pub(super) fn launch_block_reason(policy: &ActionPolicyMsg) -> Option<String> {
    let control = policy
        .controls
        .iter()
        .find(|control| control.cmd == "Launch")?;
    if control.enabled {
        return None;
    }
    Some(
        control
            .disabled_reason
            .clone()
            .filter(|reason| !reason.trim().is_empty())
            .unwrap_or_else(|| "disabled by GroundStation".into()),
    )
}
/// Ground equipment shows on the ground: Startup, Idle, Fill and Armed.
/// Retired fill names from older stations count as Fill.
pub(in crate::telemetry_dashboard) fn ground_visible(phase: &str) -> bool {
    super::mission_phase::network_state(phase)
        .is_some_and(|(network, _)| matches!(network, "Startup" | "Idle" | "Fill" | "Armed"))
}

#[derive(Clone, Default, Deserialize)]
struct Noise {
    average_psi: f32,
    min_psi: f32,
    max_psi: f32,
    noise_psi: f32,
    samples: usize,
}
#[derive(Clone, Deserialize)]
struct PrimaryObservation {
    fresh: bool,
    age_ms: u64,
}
#[derive(Clone, Default, Deserialize)]
struct Status {
    #[serde(default)]
    primary_observation: Option<PrimaryObservation>,
    phase: String,
    message: String,
    nitrogen_passed: bool,
    #[serde(default)]
    nitrogen_overridden: bool,
    self_test_locked: bool,
    current_step_psi: f32,
    pressure_psi: Option<f32>,
    #[serde(default)]
    valve_pressure: Option<serde_json::Value>,
    #[serde(default)]
    turbocharge: Option<serde_json::Value>,
    baseline: Option<Noise>,
    #[serde(default)]
    valves: [Option<bool>; 5],
    #[serde(default)]
    overpressure_latched: bool,
    #[serde(default)]
    overpressure: Option<serde_json::Value>,
}
/// True while a status accepted at `accepted_ms` may still be shown after a
/// failed read at `now_ms` (both monotonic).
fn fill_status_hold(accepted_ms: f64, now_ms: f64) -> bool {
    let age = now_ms - accepted_ms;
    age.is_finite() && (0.0..=super::FILL_DATA_STALE_MS as f64).contains(&age)
}
pub(in crate::telemetry_dashboard) async fn delay() {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(500).await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
}
/// The GSE scene model when `/api/vehicle_visualization` names none.
const DEFAULT_GSE_MODEL: &str = "/assets/models/gse-site.glb";

/// The station's `ground_model_url`, or the stock GSE model when it is absent.
fn gse_model_path(config: Option<&super::vehicle_tab::VehicleVisualizationConfig>) -> &str {
    config
        .map(|config| config.ground_model_url.trim())
        .filter(|url| !url.is_empty())
        .unwrap_or(DEFAULT_GSE_MODEL)
}

fn sync_scene(status: &Status, model_path: &str) {
    let url = serde_json::to_string(&super::vehicle_tab::backend_url(model_path)).unwrap();
    // With a local station the UI's own copy of the renderer serves.
    let base = if super::station_link::is_local() {
        String::new()
    } else {
        UrlConfig::base_http()
    };
    let renderer = serde_json::to_string(&format!("{base}/assets/model-viewer.min.js")).unwrap();
    let animation = match status.phase.as_str() {
        "raising" | "settling" | "holding" => "nitrogen-test",
        "filling" => "nitrous-fill",
        "dumping" | "cancel_setup" => "dumping",
        _ => "",
    };
    let clip = serde_json::to_string(animation).unwrap();
    let valves = serde_json::to_string(&status.valves).unwrap();
    js_eval(&format!(
        r#"(() => {{
        if(!document.getElementById('gs26-model-viewer-loader')) {{
            const script=document.createElement('script');script.id='gs26-model-viewer-loader';script.type='module';script.src={renderer};document.head.append(script);
        }}
        const model=document.getElementById('gs26-gse-model');if(!model)return;
        if(model.getAttribute('src')!=={url})model.setAttribute('src',{url});
        if(model.getAttribute('animation-name')!=={clip}){{model.setAttribute('animation-name',{clip});if({clip}){{model.setAttribute('autoplay','');model.play?.();}}else{{model.removeAttribute('autoplay');model.pause?.();}}}}
        const states={valves},names=['pilot','vent','dump','nitrogen','nitrous'];
        for(const [i,name] of names.entries()){{const material=model.model?.materials.find(m=>m.name==='valve-'+name);material?.pbrMetallicRoughness.setBaseColorFactor(states[i]===true?[.2,.8,.62,1]:states[i]===false?[.22,.27,.31,1]:[.7,.5,.16,1]);}}
    }})();"#
    ));
}
#[component]
pub(in crate::telemetry_dashboard) fn GsePanel(
    action_policy: Signal<ActionPolicyMsg>,
    abort_only_mode: bool,
    theme: ThemeConfig,
    #[props(default = true)] show_model: bool,
) -> Element {
    let mut status = use_signal(Status::default);
    let mut message = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut online = use_signal(|| false);
    let mut command_owner = use_signal(|| None::<Rc<ExportOwner>>);
    let mut observation_owner = use_signal(|| None::<Rc<ExportOwner>>);
    let alive = super::recording_download::use_export_lifetime();
    let polling_alive = alive.clone();
    use_future(move || {
        let alive = polling_alive.clone();
        async move {
            // Monotonic time of the last accepted status. A failed read inside the
            // fill-data window keeps showing it; only a longer outage blanks it.
            let mut last_ok_ms: Option<f64> = None;
            loop {
                if !alive.load(Ordering::Acquire) {
                    return;
                }
                if command_owner
                    .peek()
                    .as_ref()
                    .is_some_and(|owner| !owner.is_current())
                {
                    command_owner.set(None);
                    busy.set(false);
                    message.set(
                        "Station, login or connection changed; the previous request was retired."
                            .into(),
                    );
                }
                // Invalidate only the previously accepted observation's actual
                // context, independently of any pending response or its contents.
                if observation_owner
                    .peek()
                    .as_ref()
                    .is_some_and(|owner| !owner.is_current())
                {
                    observation_owner.set(None);
                    last_ok_ms = None;
                    online.set(false);
                    status.set(Status {
                        phase: "unknown".into(),
                        ..Status::default()
                    });
                }
                let owner = ExportOwner::capture_observer_selected({
                    let alive = alive.clone();
                    move || alive.load(Ordering::Acquire)
                });
                let response = match &owner {
                    Ok(owner) => {
                        super::recording_download::saved_json::<Status>(
                            "/api/gse/status",
                            owner.clone(),
                        )
                        .await
                    }
                    Err(error) => Err(error.clone()),
                };
                if !alive.load(Ordering::Acquire) {
                    return;
                }
                if owner.as_ref().is_ok_and(|owner| !owner.is_current()) {
                    // No response from a retired owner may publish or clear UI.
                    delay().await;
                    continue;
                }
                match response {
                    Ok(next)
                        if auth::current_status().station_role.as_deref() == Some("rrls")
                            && !next
                                .primary_observation
                                .as_ref()
                                .is_some_and(|source| source.fresh && source.age_ms <= 1500) =>
                    {
                        online.set(false);
                        status.set(Status {
                            phase: "unknown".into(),
                            ..Status::default()
                        });
                        message.set("Fresh primary GSE observations are unavailable; local RRLS settings are not primary evidence.".into());
                    }
                    Ok(next) => {
                        observation_owner.set(owner.as_ref().ok().cloned());
                        status.set(next);
                        online.set(true);
                        last_ok_ms = Some(super::monotonic_now_ms());
                        if message.peek().starts_with("GSE status unavailable") {
                            message.set(String::new());
                        }
                    }
                    Err(_)
                        if last_ok_ms
                            .is_some_and(|at| fill_status_hold(at, super::monotonic_now_ms())) =>
                    {
                        // Transient failure (loaded station, dropped poll): keep the
                        // last accepted status; the next read normally recovers it.
                    }
                    Err(err) => {
                        last_ok_ms = None;
                        online.set(false);
                        // Never keep stale confirmed valves or an active model animation
                        // after the primary observation expires or becomes unavailable.
                        status.set(Status {
                            phase: "unknown".into(),
                            ..Status::default()
                        });
                        message.set(format!("GSE status unavailable: {err}"));
                    }
                }
                // Pushed over /ws by a current station: wakes on change.
                super::status_push::wait("/api/gse/status", 500).await;
            }
        }
    });
    let snapshot = status.read().clone();
    let vehicle = use_resource(move || async move {
        if !show_model {
            return None;
        }
        super::http_get_json::<super::vehicle_tab::VehicleVisualizationConfig>(
            "/api/vehicle_visualization",
        )
        .await
        .ok()
    });
    use_effect(move || {
        if show_model {
            let config = vehicle.read().clone().flatten();
            sync_scene(&status.read(), gse_model_path(config.as_ref()));
        }
    });
    let pressure_label = snapshot
        .pressure_psi
        .map(|v| format!("{v:.1} psi"))
        .unwrap_or_else(|| "—".into());
    let valve_pressure_label = snapshot
        .valve_pressure
        .as_ref()
        .and_then(|p| {
            (p["age_ms"].as_u64()? <= super::FILL_DATA_STALE_MS).then_some(p["psi"].as_f64()?)
        })
        .map(|p| format!("{p:.1} psi"))
        .unwrap_or_else(|| "Unknown / stale".into());
    let turbo_enabled = *online.read()
        && !abort_only_mode
        && !*busy.read()
        && auth::can_send_command("Turbocharge")
        && action_policy
            .read()
            .controls
            .iter()
            .any(|c| c.cmd == "Turbocharge" && c.enabled);
    let turbo_reason = snapshot
        .turbocharge
        .as_ref()
        .and_then(|v| v["disabled_reason"].as_str())
        .unwrap_or(
            "Requires paused qualified fill, fresh valve-board pressure, routes and interlocks",
        )
        .to_string();
    rsx! {
        section { style:"border:1px solid {theme.border};border-radius:14px;overflow:hidden;background:{theme.panel_background};",
            div { style:"padding:18px 20px;border-bottom:1px solid {theme.border};display:flex;justify-content:space-between;gap:16px;align-items:center;",
                div { h3 {style:"margin:0;font-weight:600;letter-spacing:.02em;","Reconfigure GSE"}
                    p {style:"margin:6px 0 0;color:{theme.text_muted};font-size:12px;","Nitrogen · Nitrous · Fill manifold · Launch tower"}
                }
                span {style:"font-size:11px;letter-spacing:.08em;text-transform:uppercase;color:{theme.text_muted};",if !*online.read() {"Fill status unknown"}else if snapshot.nitrogen_overridden {"Fill unlocked · override"}else if snapshot.nitrogen_passed {"Fill unlocked"}else{"Fill locked"}}
            }
            if show_model {
            div {style:"height:360px;background:radial-gradient(ellipse at center,#202b34,#0b1016);",
                div {style:"width:100%;height:100%;",dangerous_inner_html:r#"<model-viewer id="gs26-gse-model" alt="Nitrogen and nitrous tanks, fill manifold, plumbing and launch tower" camera-controls camera-orbit="35deg 68deg auto" shadow-intensity="0.6" exposure="1" style="width:100%;height:100%;background:transparent"></model-viewer>"#}
            }
            }
            div {style:"padding:18px 20px;display:grid;gap:14px;",
                div {style:"display:flex;gap:16px;flex-wrap:wrap;font-size:11px;color:{theme.text_muted};",
                    for (i, label) in ["Pilot", "Vent", "Dump", "Nitrogen", "Nitrous"].iter().enumerate() {
                        { let value=match snapshot.valves[i] {Some(true)=>"OPEN",Some(false)=>"CLOSED",None=>"UNKNOWN"}; rsx! {span {"{label}: {value}"}} }
                    }
                    span {"Latest board observation"}
                    if show_model {span {"Animation indicates sequence activity, not measured flow"}}
                }
                if let Some(reason) = super::igt::launch_reason(launch_block_reason(&action_policy.read()).as_deref(), super::igt::current_launch_latch().as_deref()) {
                    p {role:"status","data-launch-blocked":"",style:"margin:0;overflow-wrap:anywhere;padding:8px 10px;border:1px solid #b77b18;border-radius:8px;background:#3b2c11;color:#ffdc8a;", "Launch blocked: {reason}"}
                }
                OverpressureAcknowledge {
                    latched: snapshot.overpressure_latched,
                    peak_psi: snapshot.overpressure.as_ref().and_then(|o| o["peak_psi"].as_f64()),
                    detail: snapshot.overpressure.as_ref().and_then(|o| o["message"].as_str()).unwrap_or_default().to_string(),
                }
                TankSensorFault { detail: snapshot.overpressure.as_ref().and_then(tank_sensor_fault).unwrap_or_default() }
                p {style:"margin:0;color:{theme.text_primary};", "{snapshot.message}"}
                p {style:"margin:0;", "Valve-board pressure (psi): {valve_pressure_label}"}
                button {r#type:"button",style:"justify-self:start;",disabled:!turbo_enabled,onclick:move |_| {
                    if !alive.load(Ordering::Acquire) || *busy.peek() || !*online.peek() || abort_only_mode || !auth::can_send_command("Turbocharge") || !action_policy.read().controls.iter().any(|c|c.cmd=="Turbocharge"&&c.enabled) {return;}
                    let owner = match capture_fill_owner(alive.clone()) {
                        Ok(owner) => owner,
                        Err(error) => {message.set(error); return;}
                    };
                    let request = super::station_settings_request::post_captured_no_redirect::<_,serde_json::Value>("/api/command", &"Turbocharge", Ok(owner.clone()));
                    let alive = alive.clone();
                    command_owner.set(Some(owner.clone()));
                    busy.set(true);
                    spawn(async move {
                        let result = request.await;
                        if !alive.load(Ordering::Acquire) {return;}
                        if !owner.is_current() {return;}
                        command_owner.set(None);
                        match result {
                            Ok(_)=>message.set("Supercharge requested; valve confirmations remain required".into()),
                            Err(error)=>message.set(error),
                        }
                        busy.set(false);
                    });
                },"Supercharge"}
                InfoNote {summary:"About Supercharge",paragraphs:vec!["Supercharge uses the configured nitrous pressure target. It confirms every valve closed, admits nitrogen only, then closes nitrogen and verifies settled mass. It never starts launch.".into()]}
                if !turbo_enabled {p {style:"margin:0;font-size:12px;","{turbo_reason}"}}
                div {style:"display:flex;gap:24px;flex-wrap:wrap;color:{theme.text_muted};font-size:12px;font-variant-numeric:tabular-nums;",
                    span {"GS-calibrated PT: {pressure_label}"}
                    if *online.read() {span {"Test step: {snapshot.current_step_psi:.0} psi"}}
                    else {span {"Test step: unknown"}}
                    if snapshot.self_test_locked {span {"Self-test locked for this fill session"}}
                }
                if let Some(noise)=snapshot.baseline {
                    p {style:"margin:0;font-size:12px;color:{theme.text_muted};","PT baseline {noise.average_psi:.2} psi · range {noise.min_psi:.2}–{noise.max_psi:.2} · noise ±{noise.noise_psi:.2} · {noise.samples} samples"}
                }
                if !message.read().is_empty() {p {role:"status",style:"margin:0;color:{theme.text_muted};font-size:12px;","{message}"}}
            }
        }
    }
}

#[cfg(test)]
mod nitrogen_settings_tests;

#[cfg(test)]
mod fill_status_hold_tests {
    #[test]
    fn failed_reads_keep_the_last_status_only_inside_the_fill_window() {
        let window = super::super::FILL_DATA_STALE_MS as f64;
        assert!(super::fill_status_hold(1_000.0, 1_000.0));
        assert!(super::fill_status_hold(1_000.0, 1_000.0 + window));
        assert!(!super::fill_status_hold(1_000.0, 1_001.0 + window));
        assert!(
            !super::fill_status_hold(1_000.0, 999.0),
            "monotonic time never runs backwards"
        );
        assert!(!super::fill_status_hold(f64::NAN, 1_000.0));
    }
}

#[cfg(test)]
mod scene_model_tests {
    use super::*;

    #[test]
    fn scene_model_comes_from_the_vehicle_visualization() {
        let station: super::super::vehicle_tab::VehicleVisualizationConfig =
            serde_json::from_value(
                crate::backend_contract::fixture("replay-export/flight")["view_config"].clone(),
            )
            .unwrap();
        assert_eq!(
            gse_model_path(Some(&station)),
            "/assets/models/gse-site.glb"
        );
        let mut other = station.clone();
        other.ground_model_url = "/assets/models/pad-b.glb".into();
        assert_eq!(gse_model_path(Some(&other)), "/assets/models/pad-b.glb");
        other.ground_model_url = "  ".into();
        assert_eq!(gse_model_path(Some(&other)), DEFAULT_GSE_MODEL);
        assert_eq!(gse_model_path(None), DEFAULT_GSE_MODEL);
    }
}
