//! Fire archive review (GroundStation26 `docs/apogee-planner.md` section 9):
//! every measured burn becomes a pending record; an operator accepts or
//! rejects it, excludes it from the motor fit, and corrects its metadata
//! before the apogee planner's motor model is fitted from it.
use super::burn_report_view::{
    Environment, Flag, Phases, ThrustPlot, encode_segment, environment_rows, phase_markers,
    phase_rows, severity_class,
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

pub(crate) const PATH: &str = "/api/fire_archive";

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Review {
    pub status: String,
    pub exclude_from_fit: bool,
    pub notes: String,
    pub reviewed_by: Option<String>,
    pub reviewed_ms: Option<i64>,
    /// Why it was rejected (newer stations; older ones keep it in `notes`).
    pub reason: Option<String>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Fire {
    pub id: String,
    pub label: String,
    pub date: String,
    pub source: String,
    pub burn_report_id: Option<String>,
    pub fill_kg: Option<f64>,
    pub fill_before_kg: Option<f64>,
    pub fill_after_kg: Option<f64>,
    pub tank_psi_at_ignition: Option<f64>,
    pub tank_temp_c: Option<f64>,
    pub supercharge_psi: Option<f64>,
    pub ambient_c: Option<f64>,
    pub weather: Option<serde_json::Value>,
    pub impulse_ns: Option<f64>,
    pub impulse_sigma_ns: Option<f64>,
    pub burn_time_s: Option<f64>,
    pub peak_thrust_n: Option<f64>,
    pub chamber_valid: bool,
    pub result: Option<String>,
    pub applied_plan: Option<serde_json::Value>,
    pub quality_flags: Vec<Flag>,
    pub simulated: bool,
    pub review: Review,
    pub in_fit: bool,
    /// Derived by the station from the stored traces (docs/apogee-planner.md 8.1, 9).
    pub tank_psi_max: Option<f64>,
    pub chamber_peak_psi: Option<f64>,
    pub phases: Option<Phases>,
    /// Served: the conditions at the fire.
    pub environment: Environment,
    /// When the fire happened, in network time (ms since the Unix epoch).
    /// Newer stations send it; older ones only have it inside `label`.
    #[serde(alias = "ignition_ms", alias = "fired_at_ms", alias = "time_ms")]
    pub fired_ms: Option<i64>,
    /// Whether the station found a burn in the traces. Newer stations send it,
    /// and with it take reviews on `POST /api/fire_archive/{id}/review`.
    pub burn_detected: Option<bool>,
    /// A plain name without the time. Newer stations send it.
    #[serde(alias = "plain_label")]
    pub display_label: Option<String>,
}

/// A `YYYY-MM-DD HH:MM:SS UTC` or `YYYY-MM-DD HHMMSS UTC` time in an older label.
fn utc_in_label(label: &str) -> Option<(usize, usize, i64)> {
    let end = label.find(" UTC")?;
    let head = &label[..end];
    let digits = |t: &str| t.chars().all(|c| c.is_ascii_digit());
    let (before, clock) = head.rsplit_once(' ')?;
    let (lead, date) = before.rsplit_once(' ').unwrap_or(("", before));
    let clock = clock.replace(':', "");
    if clock.len() != 6 || !digits(&clock) {
        return None;
    }
    let mut ymd = date.split('-').map(|n| n.parse::<i64>().ok());
    let (y, m, d) = (ymd.next()??, ymd.next()??, ymd.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let (hh, mm, ss) = (
        clock[0..2].parse::<i64>().ok()?,
        clock[2..4].parse::<i64>().ok()?,
        clock[4..6].parse::<i64>().ok()?,
    );
    // Days from the civil date (proleptic Gregorian).
    let (yy, mm_) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * mm_ + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let ms = ((days * 86_400) + hh * 3_600 + mm * 60 + ss) * 1_000;
    let start = if lead.is_empty() { 0 } else { lead.len() + 1 };
    Some((start, end + 4, ms))
}

/// The fire's name for people: the station's plain label, else the older
/// label without its UTC time. A hardware-in-the-loop capture is a test fire.
pub(crate) fn display_name(fire: &Fire) -> String {
    let raw = fire
        .display_label
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| match utc_in_label(&fire.label) {
            Some((start, end, _)) => {
                let mut name = format!("{}{}", &fire.label[..start], &fire.label[end..]);
                name = name.replace("( ", "(").replace(" )", ")");
                for empty in ["()", "(GS recording)"] {
                    name = name.replace(empty, "");
                }
                name.trim().trim_end_matches(',').trim().to_owned()
            }
            None => fire.label.clone(),
        });
    match raw.strip_prefix("HITL run") {
        Some(rest) => format!("Test fire{rest}"),
        None => raw,
    }
}

/// When the fire happened, if the station said.
pub(crate) fn fired_ms(fire: &Fire) -> Option<i64> {
    fire.fired_ms
        .or_else(|| utc_in_label(&fire.label).map(|(_, _, ms)| ms))
}

/// The fire's computed motor data rows: pressures, phases and environment.
pub(crate) fn derived_rows(fire: &Fire) -> Vec<(String, String)> {
    let mut rows = vec![(
        "Tank max / chamber peak".to_owned(),
        format!(
            "{} / {}",
            num(fire.tank_psi_max, "psi", 0),
            num(fire.chamber_peak_psi, "psi", 0)
        ),
    )];
    rows.extend(phase_rows(fire.phases.as_ref()));
    rows.extend(environment_rows(&fire.environment));
    rows
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Archive {
    pub fires: Vec<Fire>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Curve {
    pub curve: Vec<[f64; 2]>,
}

/// `PATCH /api/fire_archive/{id}`: only the fields that change. With
/// `review` set, the status (and its reason) go to the station's review route.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct Patch {
    #[serde(skip)]
    pub review: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude_from_fit: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_kg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ambient_c: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tank_psi_at_ignition: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supercharge_psi: Option<f64>,
}
impl Patch {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Patch::default()
    }
}

pub(crate) fn record_path(id: &str) -> String {
    format!("{PATH}/{}", encode_segment(id))
}

/// `POST /api/fire_archive/{id}/review` `{status, reason}` on newer stations.
pub(crate) fn review_path(id: &str) -> String {
    format!("{}/review", record_path(id))
}

/// The station takes reviews on its review route (it reports `burn_detected`).
pub(crate) fn review_route(archive: &Archive) -> bool {
    archive.fires.iter().any(|f| f.burn_detected.is_some())
}

/// Why Accept cannot be pressed for this record, whoever is signed in.
pub(crate) fn accept_blocked(fire: &Fire) -> Option<&'static str> {
    if fire.burn_detected == Some(false) {
        Some("No burn was detected in this record.")
    } else if fire.simulated && fire.burn_detected.is_some() {
        Some("A simulated burn is not used by the motor fit.")
    } else {
        None
    }
}

/// The station's rejection reason: its own field, else the first line of the notes.
pub(crate) fn rejection_reason(fire: &Fire) -> Option<String> {
    fire.review
        .reason
        .clone()
        .filter(|r| !r.trim().is_empty())
        .or_else(|| {
            let notes = fire.review.notes.trim();
            (!notes.is_empty()).then(|| notes.lines().next().unwrap_or(notes).to_owned())
        })
}

pub(crate) fn thrust_path(id: &str) -> String {
    format!("{}/thrust", record_path(id))
}

fn num(v: Option<f64>, unit: &str, digits: usize) -> String {
    v.map_or_else(|| "—".to_owned(), |v| format!("{v:.digits$} {unit}"))
}

pub(crate) fn review_label(fire: &Fire) -> String {
    let base = match fire.review.status.as_str() {
        "accepted" => "Accepted",
        "rejected" => "Rejected",
        _ => "Pending review",
    };
    let mut label = base.to_owned();
    if fire.simulated {
        label.push_str(", simulated");
    }
    if fire.review.exclude_from_fit {
        label.push_str(", excluded from fit");
    }
    label.push_str(if fire.in_fit {
        " — used by the motor fit"
    } else {
        " — not in the fit"
    });
    label
}

/// The metadata edits typed in the form (text fields), as a patch against `fire`.
pub(crate) fn metadata_patch(
    fire: &Fire,
    label: &str,
    fill: &str,
    ambient: &str,
    tank: &str,
    supercharge: &str,
    notes: &str,
) -> Result<Patch, String> {
    let parse = |text: &str, name: &str, old: Option<f64>| -> Result<Option<f64>, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let v: f64 = text
            .parse()
            .ok()
            .filter(|v: &f64| v.is_finite())
            .ok_or_else(|| format!("{name} must be a number."))?;
        Ok((old.is_none_or(|o| (o - v).abs() > 1e-9)).then_some(v))
    };
    Ok(Patch {
        label: (label.trim() != fire.label && !label.trim().is_empty())
            .then(|| label.trim().to_owned()),
        fill_kg: parse(fill, "Fill", fire.fill_kg)?,
        ambient_c: parse(ambient, "Ambient temperature", fire.ambient_c)?,
        tank_psi_at_ignition: parse(tank, "Tank pressure", fire.tank_psi_at_ignition)?,
        supercharge_psi: parse(supercharge, "Supercharge pressure", fire.supercharge_psi)?,
        notes: (notes != fire.review.notes).then(|| notes.to_owned()),
        ..Patch::default()
    })
}

#[component]
pub(in crate::telemetry_dashboard) fn FireArchivePanel(
    theme: super::layout::ThemeConfig,
) -> Element {
    let factory = super::station_settings_request::use_factory();
    let mut archive = use_signal(|| None::<Result<Archive, String>>);
    let mut revision = use_signal(|| 0u64);
    let mut result = use_signal(|| None::<(bool, String)>);
    let mut busy = use_signal(|| false);
    use_effect(move || {
        let _ = revision();
        let request = factory.get::<Archive>(PATH);
        spawn(async move { archive.set(Some(request.await)) });
    });
    let new_route = archive
        .read()
        .as_ref()
        .and_then(|a| a.as_ref().ok())
        .is_some_and(review_route);
    let mut send = move |id: String, patch: Patch| {
        if *busy.peek() || patch.is_empty() {
            return;
        }
        busy.set(true);
        let owner = factory.capture();
        let (_, change) = super::setting_confirm::json_diff(&serde_json::json!({}), &patch);
        let (from, to) = (
            format!("fire {id} as saved"),
            format!("fire {id}: {change}"),
        );
        let work: std::pin::Pin<Box<dyn std::future::Future<Output = Result<Fire, String>>>> =
            if patch.review && new_route {
                #[derive(Serialize)]
                struct Review<'a> {
                    status: &'a str,
                    reason: &'a str,
                }
                let body = Review {
                    status: patch.status.as_deref().unwrap_or("pending"),
                    reason: patch.reason.as_deref().unwrap_or(""),
                };
                Box::pin(super::station_settings_request::post_captured::<_, Fire>(
                    &review_path(&id),
                    &body,
                    owner,
                ))
            } else {
                let mut patch = patch;
                // An older station keeps the reason in the notes.
                if let Some(reason) = patch.reason.take().filter(|r| !r.trim().is_empty()) {
                    patch.notes.get_or_insert(reason);
                }
                Box::pin(super::station_settings_request::patch_captured::<_, Fire>(
                    &record_path(&id),
                    &patch,
                    owner,
                ))
            };
        spawn(async move {
            let Some(asked) = super::setting_confirm::ask("fire_review", from, to).await else {
                busy.set(false);
                return;
            };
            match work.await {
                Ok(_) => {
                    asked.record();
                    result.set(Some((true, "Fire record updated.".into())))
                }
                Err(e) => result.set(Some((
                    false,
                    format!("Fire record not changed: {}", super::igt::refusal(&e)),
                ))),
            }
            busy.set(false);
            revision += 1;
        });
    };
    let review_reason: &'static str = if new_route {
        "Reviewing fires needs the fire review permission (an administrator)."
    } else {
        "Reviewing fires needs command permission (operator or administrator)."
    };
    rsx! {
        FireArchiveView { theme, archive: archive(),
            // Newer stations: the settings permission (fire_review). Older: command permission.
            can_review: if new_route { super::settings_access::can("fire_review") } else { crate::auth::can_view_actions() },
            review_reason,
            busy: busy(), result: result(),
            on_patch: move |(id, patch): (String, Patch)| send(id, patch) }
    }
}

#[component]
pub(super) fn FireArchiveView(
    theme: super::layout::ThemeConfig,
    archive: Option<Result<Archive, String>>,
    can_review: bool,
    #[props(default = "Reviewing fires needs command permission (operator or administrator).")]
    review_reason: &'static str,
    busy: bool,
    result: Option<(bool, String)>,
    on_patch: EventHandler<(String, Patch)>,
) -> Element {
    rsx! {
        section { class: "gs26-fire-archive", "data-fire-archive": "", style: "display:grid;gap:8px;min-width:0;margin-top:12px;",
            style { {FIRE_ARCHIVE_CSS} }
            super::info_modal::InfoHeading { title: "Fire archive",
                info: "Each measured burn is kept here. Accepted fires that are real and not excluded feed the apogee planner's motor fit." }
            match archive {
                None => rsx! { p { role: "status", "Reading the fire archive…" } },
                Some(Err(e)) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", "Cannot read the fire archive: {super::igt::refusal(&e)}" } },
                Some(Ok(a)) if a.fires.is_empty() => rsx! { p { role: "status", "No fires archived yet." } },
                Some(Ok(a)) => rsx! {
                    div { class: "gs26-fire-grid", role: "list",
                        for fire in a.fires.iter().cloned() {
                            FireRow { key: "{fire.id}", theme: theme.clone(), fire, can_review, review_reason, busy, on_patch }
                        }
                    }
                },
            }
            if let Some((ok, text)) = result {
                p { role: if ok { "status" } else { "alert" }, class: if ok { "gs-notice" } else { "gs-notice gs-notice--danger" }, style: "margin:0;", "{text}" }
            }
        }
    }
}

const FIRE_ARCHIVE_CSS: &str = ".gs26-fire-grid{display:grid;gap:var(--gs-space-2,8px);grid-template-columns:repeat(auto-fill,minmax(min(100%,18rem),1fr));align-items:start}
.gs26-fire-grid>.gs26-fire-card{max-inline-size:26rem;width:100%;box-sizing:border-box;min-width:0;display:grid;grid-template-columns:minmax(0,1fr);gap:6px;border-style:solid;overflow-wrap:anywhere}
.gs26-fire-card>*{min-width:0}
.gs26-fire-card .gs-badge{white-space:normal;max-width:100%;box-sizing:border-box;line-height:1.3}
.gs26-fire-card h3{margin:0;font-size:15px}
.gs26-fire-card .gs26-fire-figures{display:grid;grid-template-columns:max-content minmax(0,1fr);gap:2px 12px;margin:0}
.gs26-fire-card .gs26-fire-figures dd{margin:0;font-variant-numeric:tabular-nums}
.gs26-fire-card .gs-btn{height:auto;white-space:normal;line-height:1.3}";

/// The review state in a few words, for the card's pill.
pub(crate) fn state_pill(fire: &Fire) -> (&'static str, String) {
    match fire.review.status.as_str() {
        "accepted" if fire.in_fit => (
            "gs-badge gs-badge--ok",
            "Accepted · used by the motor fit".into(),
        ),
        "accepted" => (
            "gs-badge gs-badge--info",
            if fire.simulated {
                "Accepted · simulated, not in the fit".into()
            } else if fire.review.exclude_from_fit {
                "Accepted · excluded from the fit".into()
            } else {
                "Accepted · not in the fit".into()
            },
        ),
        "rejected" => (
            "gs-badge gs-badge--danger",
            match rejection_reason(fire) {
                Some(reason) => format!("Rejected · {reason}"),
                None => "Rejected".into(),
            },
        ),
        _ => ("gs-badge gs-badge--warn", "Pending review".into()),
    }
}

#[component]
fn FireRow(
    theme: super::layout::ThemeConfig,
    fire: Fire,
    can_review: bool,
    review_reason: &'static str,
    busy: bool,
    on_patch: EventHandler<(String, Patch)>,
) -> Element {
    let mut reject_reason = use_signal(String::new);
    let factory = super::station_settings_request::use_factory();
    let mut curve = use_signal(|| None::<Result<Curve, String>>);
    let label = use_signal(|| fire.label.clone());
    let fill = use_signal(|| fire.fill_kg.map(|v| format!("{v}")).unwrap_or_default());
    let ambient = use_signal(|| fire.ambient_c.map(|v| format!("{v}")).unwrap_or_default());
    let tank = use_signal(|| {
        fire.tank_psi_at_ignition
            .map(|v| format!("{v}"))
            .unwrap_or_default()
    });
    let supercharge = use_signal(|| {
        fire.supercharge_psi
            .map(|v| format!("{v}"))
            .unwrap_or_default()
    });
    let mut notes = use_signal(|| fire.review.notes.clone());
    let mut problem = use_signal(|| None::<String>);
    let mut replaying = use_signal(|| false);
    let mut reviewing = use_signal(|| false);
    let id = fire.id.clone();
    let state = review_label(&fire);
    let derived = derived_rows(&fire);
    let markers = phase_markers(fire.phases.as_ref());
    let result_text = fire.result.clone().unwrap_or_else(|| "—".to_owned());
    let disabled = !can_review || busy;
    let load_curve = {
        let id = id.clone();
        move |_| {
            if curve.peek().is_some() {
                return;
            }
            let request = factory.get::<Curve>(&thrust_path(&id));
            spawn(async move { curve.set(Some(request.await)) });
        }
    };
    let set_status = |status: &'static str| {
        let id = id.clone();
        move |_| {
            let reason = (status == "rejected")
                .then(|| reject_reason.peek().trim().to_owned())
                .filter(|r| !r.is_empty());
            on_patch.call((
                id.clone(),
                Patch {
                    review: true,
                    status: Some(status.into()),
                    reason,
                    ..Patch::default()
                },
            ))
        }
    };
    let toggle_exclude = {
        let id = id.clone();
        let exclude = !fire.review.exclude_from_fit;
        move |_| {
            on_patch.call((
                id.clone(),
                Patch {
                    exclude_from_fit: Some(exclude),
                    ..Patch::default()
                },
            ))
        }
    };
    let save_meta = {
        let id = id.clone();
        let fire = fire.clone();
        move |_| match metadata_patch(
            &fire,
            &label.peek(),
            &fill.peek(),
            &ambient.peek(),
            &tank.peek(),
            &supercharge.peek(),
            &notes.peek(),
        ) {
            Ok(patch) if patch.is_empty() => problem.set(Some("Nothing changed.".into())),
            Ok(patch) => {
                problem.set(None);
                on_patch.call((id.clone(), patch));
            }
            Err(e) => problem.set(Some(e)),
        }
    };
    let input_style = "font:inherit;min-height:32px;width:11ch;padding:2px 6px;";
    let name = display_name(&fire);
    let when = fired_ms(&fire)
        .map(crate::telemetry_dashboard::format_timestamp_ms_local_datetime)
        .unwrap_or_else(|| fire.date.clone());
    let (pill_class, pill_text) = state_pill(&fire);
    let permission_reason = (!can_review).then_some(review_reason);
    let accept_reason = accept_blocked(&fire);
    rsx! {
        article { class: "gs-card gs26-fire-card", role: "listitem", "data-fire": "{fire.id}",
            h3 { "{name}" }
            span { class: "{pill_class}", "data-review-state": "{fire.review.status}", style: "justify-self:start;", "{pill_text}" }
            dl { class: "gs26-fire-figures",
                dt { "Time" } dd { time { "{when}" } }
                dt { "Impulse" } dd { "{num(fire.impulse_ns, \"N·s\", 0)}" }
                dt { "Fill" } dd { "{num(fire.fill_kg, \"kg\", 2)}" }
                if let Some(burn) = fire.burn_detected {
                    dt { "Burn" } dd { "data-fire-burn": "{burn}", if burn { "Detected" } else { "Not detected" } }
                }
            }
            div { class: "gs-btn-row", "data-review-controls": "", style: "display:flex;flex-wrap:wrap;gap:6px;",
                button { r#type: "button", class: "gs-btn", "data-fire-accept": "{fire.id}", disabled: disabled || accept_reason.is_some() || fire.review.status == "accepted", title: permission_reason.or(accept_reason), onclick: set_status("accepted"), "Accept" }
                button { r#type: "button", class: "gs-btn", "data-fire-reject": "{fire.id}", disabled: disabled || fire.review.status == "rejected", title: permission_reason, onclick: set_status("rejected"), "Reject" }
            }
            if can_review && fire.review.status != "rejected" {
                label { style: "display:grid;gap:2px;font-weight:700;", "Reason for rejecting"
                    input { r#type: "text", "data-fire-reject-reason": "{fire.id}", value: "{reject_reason}", disabled, oninput: move |e| reject_reason.set(e.value()) }
                }
            }
            if let Some(reason) = accept_reason.filter(|_| can_review && fire.review.status != "accepted") {
                p { class: "gs-disabled-reason", "data-fire-accept-blocked": "", style: "margin:0;", "Accept: {reason}" }
            }
            if let Some(reason) = permission_reason {
                p { class: "gs-disabled-reason", style: "margin:0;", "{reason}" }
            }
            crate::telemetry_dashboard::RememberedDetails { section_id: "flight.fire_archive.fire.{fire.id}", on_open: load_curve, summary: rsx! { "Details" },
            dl { style: "display:grid;grid-template-columns:max-content minmax(0,1fr);gap:2px 12px;margin:6px 0;",
                dt { "Source" } dd { style: "margin:0;", "{fire.source}" }
                dt { "Fill before / at ignition / after" } dd { style: "margin:0;", "{num(fire.fill_before_kg, \"kg\", 2)} / {num(fire.fill_kg, \"kg\", 2)} / {num(fire.fill_after_kg, \"kg\", 2)}" }
                dt { "Tank at ignition" } dd { style: "margin:0;", "{num(fire.tank_psi_at_ignition, \"psi\", 0)}, {num(fire.tank_temp_c, \"°C\", 1)}" }
                dt { "Supercharge / ambient" } dd { style: "margin:0;", "{num(fire.supercharge_psi, \"psi\", 0)} / {num(fire.ambient_c, \"°C\", 1)}" }
                dt { "Impulse" } dd { style: "margin:0;", "{num(fire.impulse_ns, \"N·s\", 0)} ± {num(fire.impulse_sigma_ns, \"N·s\", 0)}, burn {num(fire.burn_time_s, \"s\", 2)}, peak {num(fire.peak_thrust_n, \"N\", 0)}" }
                dt { "Chamber PT" } dd { style: "margin:0;", if fire.chamber_valid { "valid" } else { "not valid" } }
                dt { "Result" } dd { style: "margin:0;", "{result_text}" }
                dt { "Review" } dd { style: "margin:0;", "{state}" }
                for (k, v) in derived {
                    div { key: "{k}", style: "display:contents;", "data-fire-derived": "{k}",
                        dt { "{k}" } dd { style: "margin:0;overflow-wrap:anywhere;", "{v}" }
                    }
                }
                if fire.applied_plan.is_some() { dt { "Applied plan" } dd { style: "margin:0;", "recorded" } }
            }
            for (i, f) in fire.quality_flags.iter().enumerate() {
                p { key: "{i}", class: severity_class(&f.severity), style: "margin:2px 0;", "{f.message}" }
            }
            match curve() {
                Some(Ok(c)) if !c.curve.is_empty() => rsx! { ThrustPlot { curve: c.curve, theme: theme.clone(), markers: markers.clone() } },
                Some(Err(e)) => rsx! { p { class: "gs-notice gs-notice--warn", "Cannot read the thrust curve: {super::igt::refusal(&e)}" } },
                _ => rsx! {},
            }
            div { class: "gs-btn-row", style: "display:flex;flex-wrap:wrap;gap:6px;",
                button { r#type: "button", class: "gs-btn", "data-fire-replay": "{fire.id}", onclick: move |_| replaying.set(!replaying()),
                    if replaying() { "Close replay" } else { "Replay this fire" } }
                button { r#type: "button", class: "gs-btn", "data-fire-review": "{fire.id}", onclick: move |_| reviewing.set(!reviewing()),
                    if reviewing() { "Close motor data" } else { "Motor data / export" } }
                if can_review {
                    button { r#type: "button", class: "gs-btn", disabled, onclick: toggle_exclude,
                        if fire.review.exclude_from_fit { "Include in fit" } else { "Exclude from fit" } }
                }
            }
            if replaying() {
                super::saved_replay::SavedReplayView { recording: super::saved_replay::fire_id(&fire.id), theme: theme.clone(), on_close: move |_| replaying.set(false) }
            }
            if reviewing() {
                super::flight_review_view::RecordingReviewPanel { recording: super::saved_replay::fire_id(&fire.id), theme: theme.clone(), on_close: move |_| reviewing.set(false) }
            }
            if can_review {
                div { style: "display:flex;flex-wrap:wrap;gap:6px;align-items:end;",
                    for (name, signal) in [("Label", label), ("Fill at ignition (kg)", fill), ("Ambient (°C)", ambient), ("Tank (psi)", tank), ("Supercharge (psi)", supercharge)] {
                        label { key: "{name}", style: "display:grid;gap:2px;font-weight:700;", "{name}"
                            input { r#type: "text", value: "{signal}", style: input_style, disabled, oninput: move |e| { let mut s = signal; s.set(e.value()); } }
                        }
                    }
                    label { style: "display:grid;gap:2px;font-weight:700;flex:1 1 220px;", "Notes (a rejection reason goes here)"
                        textarea { value: "{notes}", disabled, rows: "2", oninput: move |e| notes.set(e.value()) }
                    }
                    button { r#type: "button", class: "gs-btn gs-btn--primary", disabled, onclick: save_meta, "Save metadata" }
                }
                if let Some(p) = problem() {
                    p { role: "alert", class: "gs-notice gs-notice--warn", style: "margin:0;", "{p}" }
                }
            }
            if let Some(by) = fire.review.reviewed_by.clone() {
                p { style: "margin:0;color:{theme.text_muted};font-size:12px;",
                    match fire.review.reviewed_ms {
                        Some(at) => format!("Reviewed by {by} · {}", crate::telemetry_dashboard::format_timestamp_ms_local_datetime(at)),
                        None => format!("Reviewed by {by}."),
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
    use serde_json::json;

    fn fire(status: &str) -> Fire {
        serde_json::from_value(json!({
            "id": "2026-11-16_static", "label": "2026-11-16 static fire", "date": "2026-11-16", "source": "seed",
            "fill_kg": 5.65, "tank_psi_at_ignition": 404.0, "ambient_c": null, "impulse_ns": 9192.0, "impulse_sigma_ns": 900.0,
            "burn_time_s": 5.65, "peak_thrust_n": 3295.0, "result": "static fire",
            "quality_flags": [{"code": "kg50_slope_unverified", "severity": "warn", "message": "KG50 slope unverified"}],
            "review": {"status": status, "exclude_from_fit": false, "notes": ""}, "in_fit": status == "accepted"
        }))
        .unwrap()
    }

    #[test]
    fn decode_label_and_patch() {
        let f = fire("accepted");
        assert_eq!(review_label(&f), "Accepted — used by the motor fit");
        let mut p = fire("pending");
        p.simulated = true;
        p.review.exclude_from_fit = true;
        assert_eq!(
            review_label(&p),
            "Pending review, simulated, excluded from fit — not in the fit"
        );
        let empty: Archive = serde_json::from_value(json!({"fires": [{}]})).unwrap();
        assert_eq!(empty.fires[0].review.status, "");
        let patch =
            metadata_patch(&f, "2026-11-16 static fire", "5.65", "4", "404", "", "").unwrap();
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            json!({"ambient_c": 4.0})
        );
        assert!(
            metadata_patch(&f, "x", "abc", "", "", "", "")
                .unwrap_err()
                .contains("Fill")
        );
        let notes = metadata_patch(&f, "", "", "", "", "", "bad tare").unwrap();
        assert_eq!(
            serde_json::to_value(&notes).unwrap(),
            json!({"notes": "bad tare"})
        );
        assert!(
            metadata_patch(&f, "", "5.65", "", "404", "", "")
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            serde_json::to_value(Patch {
                status: Some("rejected".into()),
                ..Patch::default()
            })
            .unwrap(),
            json!({"status": "rejected"})
        );
        assert_eq!(thrust_path("a b"), "/api/fire_archive/a%20b/thrust");
    }

    #[test]
    fn older_labels_give_a_plain_name_and_a_local_time() {
        let mut f = fire("pending");
        f.label = "HITL run 2026-12-13 212233 UTC".into();
        assert_eq!(display_name(&f), "Test fire");
        assert_eq!(fired_ms(&f), Some(1_797_196_953_000));
        f.label = "Static fire 2026-11-16 (GS recording 2026-11-17 00:59:46 UTC)".into();
        assert_eq!(display_name(&f), "Static fire 2026-11-16");
        assert_eq!(fired_ms(&f), Some(1_794_877_186_000));
        f.label = "Bench burn".into();
        assert_eq!(
            (display_name(&f).as_str(), fired_ms(&f)),
            ("Bench burn", None)
        );
        // Newer stations send both; they win.
        let newer: Fire = serde_json::from_value(json!({"label": "HITL run 2026-12-13 212233 UTC",
            "display_label": "Test fire 3", "fired_ms": 5}))
        .unwrap();
        assert_eq!(
            (display_name(&newer).as_str(), fired_ms(&newer)),
            ("Test fire 3", Some(5))
        );
    }

    #[test]
    fn the_pill_says_what_the_review_means() {
        assert_eq!(
            state_pill(&fire("accepted")).1,
            "Accepted · used by the motor fit"
        );
        assert_eq!(state_pill(&fire("pending")).1, "Pending review");
        let mut rejected = fire("rejected");
        rejected.review.notes = "KG1000 did not take load\nmore".into();
        assert_eq!(
            state_pill(&rejected).1,
            "Rejected · KG1000 did not take load"
        );
    }

    /// The station's seeded archive with its derived data: both recorded
    /// fires carry their burn phases, the rows show them and the markers are
    /// the station's own.
    #[test]
    fn decodes_the_archive_with_its_burn_phases() {
        let a: Archive = crate::backend_contract::decode("fire-archive/list");
        assert_eq!(a.fires.len(), 2);
        for f in &a.fires {
            let p = f.phases.as_ref().expect("phases");
            assert!(p.transition_s.is_some() && p.detector_version >= 1, "{f:?}");
            let rows = derived_rows(f);
            assert!(
                rows.iter()
                    .any(|(k, v)| k == "Liquid → vapour" && v.contains("confidence")),
                "{rows:?}"
            );
            assert!(
                rows.iter()
                    .any(|(k, _)| k == "Burn time total / liquid / vapour")
            );
            assert!(
                rows.iter()
                    .any(|(k, v)| k == "N2O at ignition" && v.contains("saturation"))
            );
            let markers = phase_markers(f.phases.as_ref());
            assert_eq!(markers.len(), p.markers.len());
            assert!(markers.iter().all(|(t, l)| t.is_finite() && !l.is_empty()));
        }
        let nov = a
            .fires
            .iter()
            .find(|f| f.id == "2026-11-16_static_fire")
            .unwrap();
        let rows = derived_rows(nov);
        assert!(
            rows.iter()
                .any(|(k, v)| k == "Impulse liquid / vapour" && v.contains("% liquid")),
            "{rows:?}"
        );
        let oct = a
            .fires
            .iter()
            .find(|f| f.id == "2026-10-31_static_fire")
            .unwrap();
        assert!(oct.chamber_peak_psi.is_some());
        assert!(
            !derived_rows(oct)
                .iter()
                .any(|(k, _)| k == "Impulse liquid / vapour"),
            "no thrust: no impulse split"
        );
    }

    fn render(can_review: bool) -> String {
        let mut dom = VirtualDom::new_with_props(
            |can_review: bool| {
                rsx! {
                    FireArchiveView { theme: super::super::layout::ThemeConfig::default(),
                        archive: Some(Ok(Archive { fires: vec![fire("pending"), fire("accepted")] })),
                        can_review, busy: false, result: None, on_patch: |_| {} }
                }
            },
            can_review,
        );
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    }

    #[test]
    fn review_controls_only_with_command_permission() {
        let page = render(true);
        assert!(
            page.contains("data-review-controls")
                && page.contains("Exclude from fit")
                && page.contains("Save metadata"),
            "{page}"
        );
        assert!(page.contains("Pending review") && page.contains("KG50 slope unverified"));
        let viewer = render(false);
        // A viewer sees Accept and Reject disabled with the reason, and no editing controls.
        assert!(viewer.contains("data-review-controls") && viewer.matches("disabled").count() >= 2);
        assert!(!viewer.contains("Exclude from fit") && !viewer.contains("Save metadata"));
        assert!(
            viewer
                .contains("Reviewing fires needs command permission (operator or administrator).")
        );
    }

    #[test]
    fn newer_stations_review_on_their_route_and_refuse_records_without_a_burn() {
        let newer: Fire = serde_json::from_value(json!({
            "id": "f1", "label": "Test fire", "ignition_ms": 1_797_196_953_000_i64, "burn_detected": false,
            "simulated": false, "review": {"status": "rejected", "reason": "no burn detected", "reviewed_by": "station", "reviewed_ms": 1_797_196_960_000_i64, "notes": ""}
        }))
        .unwrap();
        assert_eq!(fired_ms(&newer), Some(1_797_196_953_000));
        assert_eq!(display_name(&newer), "Test fire");
        assert_eq!(state_pill(&newer).1, "Rejected · no burn detected");
        assert_eq!(
            accept_blocked(&newer),
            Some("No burn was detected in this record.")
        );
        let simulated = Fire {
            simulated: true,
            burn_detected: Some(true),
            ..newer.clone()
        };
        assert_eq!(
            accept_blocked(&simulated),
            Some("A simulated burn is not used by the motor fit.")
        );
        assert!(review_route(&Archive { fires: vec![newer] }));
        // An older station: no burn_detected, the reason lives in the notes, PATCH as before.
        let older = fire("rejected");
        assert!(!review_route(&Archive {
            fires: vec![older.clone()]
        }));
        assert_eq!(accept_blocked(&older), None);
        let mut noted = older;
        noted.review.notes = "KG1000 did not take load\nmore".into();
        assert_eq!(
            rejection_reason(&noted).as_deref(),
            Some("KG1000 did not take load")
        );
        assert_eq!(review_path("a b"), "/api/fire_archive/a%20b/review");
        // The review flag never reaches the PATCH body.
        let body = serde_json::to_value(Patch {
            review: true,
            status: Some("accepted".into()),
            ..Patch::default()
        })
        .unwrap();
        assert_eq!(body, json!({"status": "accepted"}));
    }
}
