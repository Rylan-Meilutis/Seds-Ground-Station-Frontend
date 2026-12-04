//! GSE fill/launch/nitrogen settings and their drafts.
use super::*;

// Capture at the actual gesture, never inside an async task's first poll.
pub(super) fn capture_fill_owner(alive: Arc<AtomicBool>) -> Result<Rc<ExportOwner>, String> {
    ExportOwner::capture_ordinary_selected(move || alive.load(Ordering::Acquire))
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Settings {
    #[serde(default)]
    pub(super) cold_flow_target_psi: Option<f32>,
    pub(super) nitrogen_target_psi: f32,
    #[serde(default = "default_pressure_step")]
    pub(super) pressure_step_psi: f32,
    #[serde(default)]
    pub(super) nitrogen_steps: Vec<NitrogenStep>,
    #[serde(default = "default_fill_overfill")]
    pub(super) fill_overfill_kg: f32,
    #[serde(default = "default_fill_tolerance")]
    pub(super) fill_tolerance_kg: f32,
    #[serde(default = "default_fill_settle")]
    pub(super) fill_settle_ms: u64,
    // Present only when the station supports the Launch mass window; an absent
    // field is never invented, so saves to older stations do not send it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) launch_mass_min_kg: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) launch_mass_max_kg: Option<f32>,
    #[serde(default)]
    pub(super) turbocharge_max_added_mass_kg: Option<f32>,
    #[serde(default = "default_turbocharge_deadband")]
    pub(super) turbocharge_pressure_deadband_psi: f32,
    pub(super) pressure_ceiling_psi: Option<f32>,
    pub(super) maximum_zero_offset_psi: Option<f32>,
    pub(super) dry_self_test_confirmed: bool,
    pub(super) grouped_panel: bool,
    #[serde(flatten)]
    pub(super) extra: std::collections::BTreeMap<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cold_flow_target_psi: None,
            nitrogen_target_psi: 0.0,
            pressure_step_psi: 0.0,
            nitrogen_steps: Vec::new(),
            fill_overfill_kg: 0.0,
            fill_tolerance_kg: 0.0,
            fill_settle_ms: 0,
            launch_mass_min_kg: None,
            launch_mass_max_kg: None,
            turbocharge_max_added_mass_kg: None,
            turbocharge_pressure_deadband_psi: default_turbocharge_deadband(),
            pressure_ceiling_psi: None,
            maximum_zero_offset_psi: None,
            dry_self_test_confirmed: false,
            grouped_panel: false,
            extra: std::collections::BTreeMap::new(),
        }
    }
}

pub(super) fn default_turbocharge_deadband() -> f32 {
    12.0
}

pub(super) fn default_pressure_step() -> f32 {
    50.0
}

pub(super) fn default_fill_overfill() -> f32 {
    0.05
}

pub(super) fn default_fill_tolerance() -> f32 {
    0.07
}

pub(super) fn default_fill_settle() -> u64 {
    3000
}

#[derive(Clone)]
pub(super) struct FillDraft {
    pub(super) overfill: String,
    pub(super) tolerance: String,
    pub(super) settle: String,
    pub(super) launch_min: String,
    pub(super) launch_max: String,
}

impl From<&Settings> for FillDraft {
    fn from(config: &Settings) -> Self {
        Self {
            overfill: config.fill_overfill_kg.to_string(),
            tolerance: config.fill_tolerance_kg.to_string(),
            settle: (config.fill_settle_ms as f64 / 1000.0).to_string(),
            launch_min: config
                .launch_mass_min_kg
                .map(|v| v.to_string())
                .unwrap_or_default(),
            launch_max: config
                .launch_mass_max_kg
                .map(|v| v.to_string())
                .unwrap_or_default(),
        }
    }
}

impl Default for FillDraft {
    fn default() -> Self {
        Self {
            overfill: "0.05".into(),
            tolerance: "0.07".into(),
            settle: "3".into(),
            launch_min: String::new(),
            launch_max: String::new(),
        }
    }
}

pub(super) fn validated_fill(draft: &FillDraft) -> Result<(f32, f32, u64), String> {
    let overfill = draft.overfill.parse::<f32>().unwrap_or(f32::NAN);
    if !overfill.is_finite() || !(0.0..=0.1).contains(&overfill) {
        return Err("Overfill allowance must be 0–0.1 kg.".into());
    }
    let tolerance = draft.tolerance.parse::<f32>().unwrap_or(f32::NAN);
    if !tolerance.is_finite() || tolerance <= 0.0 || tolerance > 0.07 {
        return Err("Mass tolerance must be greater than 0 and at most 0.07 kg.".into());
    }
    let settle = draft.settle.parse::<f64>().unwrap_or(f64::NAN);
    if !settle.is_finite() || !(1.0..=600.0).contains(&settle) {
        return Err("Fill settling wait must be 1–600 seconds.".into());
    }
    Ok((overfill, tolerance, (settle * 1000.0).round() as u64))
}

/// Mirrors the station's check (finite, 0 < minimum < maximum); the station
/// remains the authority. Returns None when the station lacks the window.
pub(super) fn validated_launch_window(
    draft: &FillDraft,
    supported: bool,
) -> Result<Option<(f32, f32)>, String> {
    if !supported {
        return Ok(None);
    }
    let min = draft.launch_min.trim().parse::<f32>().unwrap_or(f32::NAN);
    let max = draft.launch_max.trim().parse::<f32>().unwrap_or(f32::NAN);
    if !min.is_finite() || !max.is_finite() {
        return Err("Launch mass window minimum and maximum must both be numbers in kg.".into());
    }
    if min <= 0.0 {
        return Err("Launch mass window minimum must be greater than 0 kg.".into());
    }
    if min >= max {
        return Err("Launch mass window minimum must be less than the maximum.".into());
    }
    Ok(Some((min, max)))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct NitrogenStep {
    pub(super) target_psi: f32,
    pub(super) settle_ms: u64,
    pub(super) hold_ms: u64,
}

#[derive(Clone, PartialEq)]
pub(super) struct NitrogenStepDraft {
    pub(super) pressure: String,
    pub(super) settle: String,
    pub(super) hold: String,
}

impl From<&NitrogenStep> for NitrogenStepDraft {
    fn from(step: &NitrogenStep) -> Self {
        Self {
            pressure: step.target_psi.to_string(),
            settle: (step.settle_ms as f64 / 1000.0).to_string(),
            hold: (step.hold_ms as f64 / 1000.0).to_string(),
        }
    }
}

pub(super) fn nitrogen_drafts(config: &Settings) -> Vec<NitrogenStepDraft> {
    if !config.nitrogen_steps.is_empty() {
        return config
            .nitrogen_steps
            .iter()
            .map(NitrogenStepDraft::from)
            .collect();
    }
    if !config.nitrogen_target_psi.is_finite()
        || config.nitrogen_target_psi <= 0.0
        || !config.pressure_step_psi.is_finite()
        || config.pressure_step_psi <= 0.0
    {
        return Vec::new();
    }
    let count = (config.nitrogen_target_psi / config.pressure_step_psi).ceil();
    // Preserve legacy configuration rather than silently dropping/truncating steps.
    if count > 32.0 {
        return Vec::new();
    }
    (1..=count as u32)
        .map(|index| {
            NitrogenStepDraft::from(&NitrogenStep {
                target_psi: (index as f32 * config.pressure_step_psi)
                    .min(config.nitrogen_target_psi),
                settle_ms: 2000,
                hold_ms: 5000,
            })
        })
        .collect()
}

// A Cold Flow-only edit must preserve the legacy empty-plan representation.
pub(super) fn install_nitrogen_drafts(
    config: &mut Settings,
    rows: &[NitrogenStepDraft],
) -> Result<(), String> {
    if rows != nitrogen_drafts(config) {
        let steps = validated_nitrogen_steps(rows)?;
        config.nitrogen_target_psi = steps.last().unwrap().target_psi;
        config.nitrogen_steps = steps;
    }
    Ok(())
}

pub(super) fn validated_nitrogen_steps(
    rows: &[NitrogenStepDraft],
) -> Result<Vec<NitrogenStep>, String> {
    if rows.is_empty() || rows.len() > 32 {
        return Err("Add 1–32 pressure steps.".into());
    }
    let mut previous = 0.0;
    let mut total_ms = 0u64;
    let mut steps = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let pressure = row.pressure.parse::<f32>().unwrap_or(f32::NAN);
        if !pressure.is_finite() || pressure <= previous {
            return Err(format!(
                "Step {}: pressure must be positive and higher than the previous step.",
                index + 1
            ));
        }
        let wait = |text: &str| -> Option<u64> {
            let seconds = text.parse::<f64>().ok()?;
            if !seconds.is_finite() || !(1.0..=600.0).contains(&seconds) {
                return None;
            }
            Some((seconds * 1000.0).round() as u64)
        };
        let (Some(settle_ms), Some(hold_ms)) = (wait(&row.settle), wait(&row.hold)) else {
            return Err(format!(
                "Step {}: each wait must be 1–600 seconds.",
                index + 1
            ));
        };
        total_ms += settle_ms + hold_ms;
        if total_ms > 3_600_000 {
            return Err("Total settling and holding time must not exceed 1 hour.".into());
        }
        steps.push(NitrogenStep {
            target_psi: pressure,
            settle_ms,
            hold_ms,
        });
        previous = pressure;
    }
    Ok(steps)
}

#[component]
pub(in crate::telemetry_dashboard::actions) fn ControlHelp(
    title: String,
    paragraphs: Vec<String>,
    #[props(default = false)] compact: bool,
) -> Element {
    let mut open = use_signal(|| false);
    rsx! {
        button { r#type:"button",style:if compact {"min-height:44px;width:auto;justify-self:start;padding:6px 10px;background:transparent;border-color:transparent;font-size:13px;text-decoration:underline;text-underline-offset:3px;"} else {"min-height:44px;align-self:start;"},onclick:move |_|open.set(true),"About {title}" }
        if open() {
            div {style:"position:fixed;inset:0;z-index:6100;background:#000b;display:grid;place-items:center;padding:16px;",
                onkeydown:move |event| {if event.key()==Key::Escape {open.set(false);}},
                div {class:"gs26-modal",role:"dialog","aria-modal":"true","aria-label":"{title}",
                    style:"background:var(--gs26-panel-background,#122231);color:var(--gs26-app-text,#edf3fa);border:1px solid var(--gs26-border,#526579);border-radius:14px;padding:20px;width:min(100%,480px);max-height:80dvh;overflow:auto;box-sizing:border-box;display:grid;gap:12px;",
                    h3 {style:"margin:0;","{title}"}
                    for paragraph in paragraphs {p {style:"margin:0;line-height:1.5;","{paragraph}"}}
                    button {r#type:"button",autofocus:true,style:"min-height:44px;",onclick:move |_|open.set(false),"Close help"}
                }
            }
        }
    }
}

/// Inline disclosure for explanations that should stay available without
/// filling the page: a one-line summary that expands in place.
#[component]
pub(in crate::telemetry_dashboard::actions) fn InfoNote(
    summary: String,
    paragraphs: Vec<String>,
) -> Element {
    rsx! {
        crate::telemetry_dashboard::RememberedDetails { section_id: "gse.settings.info.{summary}", class: "gs-info", summary: rsx! { "{summary}" },
            div { for paragraph in paragraphs { p { style: "margin:0 0 6px;", "{paragraph}" } } }
        }
    }
}
