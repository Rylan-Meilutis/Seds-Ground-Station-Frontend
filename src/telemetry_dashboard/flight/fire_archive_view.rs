//! Fire archive review (GroundStation26 `docs/apogee-planner.md` section 9):
//! every measured burn becomes a pending record; an operator accepts or
//! rejects it, excludes it from the motor fit, and corrects its metadata
//! before the apogee planner's motor model is fitted from it.
mod details;
use super::burn_report_view::{
    Environment, Flag, Phases, ThrustPlot, encode_segment, phase_markers, severity_class,
};
use crate::telemetry_dashboard::saved_data_delete::{self as deletion, Kind};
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
    pub chamber_valid: Option<bool>,
    pub result: Option<String>,
    pub applied_plan: Option<serde_json::Value>,
    pub quality_flags: Vec<Flag>,
    pub simulated: bool,
    pub review: Review,
    pub status_label: Option<String>,
    pub reason: Option<String>,
    pub in_fit: Option<bool>,
    /// Derived by the station from the stored traces (docs/apogee-planner.md 8.1, 9).
    pub tank_psi_max: Option<f64>,
    pub chamber_peak_psi: Option<f64>,
    pub phases: Option<Phases>,
    /// Per channel: sources, rates and the gaps no source covers.
    pub channels:
        Vec<crate::telemetry_dashboard::flight::burn_report_view::channels::ChannelRecord>,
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

/// Use the supplied display label verbatim. Older labels can include a timestamp.
pub(crate) fn display_name(fire: &Fire) -> String {
    if let Some(name) = fire
        .display_label
        .as_ref()
        .filter(|name| !name.trim().is_empty())
    {
        return name.clone();
    }
    let name = match utc_in_label(&fire.label) {
        Some((start, end, _)) => {
            let name = format!("{}{}", &fire.label[..start], &fire.label[end..])
                .replace("( ", "(")
                .replace(" )", ")")
                .replace("()", "")
                .replace("(GS recording)", "");
            name.trim().trim_end_matches(',').trim().to_owned()
        }
        None => fire.label.trim().to_owned(),
    };
    let date = time::macros::format_description!("[year]-[month]-[day]");
    if name.is_empty() || time::Date::parse(&name, date).is_ok() {
        return if fire.simulated {
            "Simulated burn"
        } else {
            "Test fire"
        }
        .into();
    }
    if name == "HITL run" && !fire.simulated {
        return "Test fire".into();
    }
    name
}

/// When the fire happened, if the station said.
pub(crate) fn fired_ms(fire: &Fire) -> Option<i64> {
    fire.fired_ms
        .or_else(|| utc_in_label(&fire.label).map(|(_, _, ms)| ms))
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

/// The default listing now excludes definite non-burns at the station and
/// supplies a top-level status label. It may still contain incomplete records,
/// imports and previous decisions where the detector could not confirm a burn.
/// Only the earlier response used the detection flag alone for visibility.
fn legacy_non_burn(fire: &Fire) -> bool {
    fire.burn_detected == Some(false)
        && fire
            .status_label
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
}

/// Why Accept cannot be pressed for this record, whoever is signed in.
pub(crate) fn accept_blocked(fire: &Fire) -> Option<&'static str> {
    if legacy_non_burn(fire) {
        Some("No burn was detected in this record.")
    } else if fire.burn_detected == Some(false) {
        Some("Accept requires a confirmed burn.")
    } else if fire.simulated && fire.burn_detected.is_some() {
        Some("A simulated burn is not used by the motor fit.")
    } else {
        None
    }
}

/// The older registry appended this literal to a reviewer’s text.
fn legacy_review_text(value: &str) -> &str {
    let text = value.trim();
    text.strip_suffix("(excluded as in FlightForge's fire registry)")
        .unwrap_or(text)
        .trim_end()
}

/// Older stations stored the rejection reason in the review or its first note.
pub(crate) fn rejection_reason(fire: &Fire) -> Option<String> {
    fire.review
        .reason
        .as_deref()
        .map(legacy_review_text)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            fire.review
                .notes
                .trim()
                .lines()
                .next()
                .map(legacy_review_text)
                .filter(|s| !s.is_empty())
        })
        .map(str::to_owned)
}

pub(crate) fn thrust_path(id: &str) -> String {
    format!("{}/thrust", record_path(id))
}

fn status_reason(fire: &Fire) -> Option<String> {
    fire.reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            if fire.review.status == "rejected" {
                rejection_reason(fire)
            } else {
                fire.review
                    .reason
                    .as_deref()
                    .map(legacy_review_text)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            }
        })
}

fn visible_fires(mut fires: Vec<Fire>) -> Vec<Fire> {
    fires.retain(|f| !legacy_non_burn(f));
    fires.sort_by_key(|f| f.review.status != "accepted");
    fires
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
    let removal = deletion::use_controls(Kind::FireArchive);
    let mut archive = use_signal(|| None::<Result<Archive, String>>);
    // The archive can be opened before Settings. Read its own grant under
    // the same session as the records, without borrowing another view's cache.
    let mut review_access = use_signal(|| None::<Result<bool, ()>>);
    let mut revision = use_signal(|| 0u64);
    let mut result = use_signal(|| None::<(bool, String)>);
    let mut busy = use_signal(|| false);
    use_effect(move || {
        let generation = revision();
        let request = factory.get::<Archive>(PATH);
        spawn(async move {
            let reply = request.await;
            if *revision.peek() != generation {
                return;
            }
            if !factory.current() {
                review_access.set(None);
                archive.set(Some(Err("The station session changed.".into())));
                return;
            }
            let check = reply.as_ref().is_ok_and(review_route);
            review_access.set(None);
            archive.set(Some(reply));
            if check {
                let access = factory
                    .get::<super::settings_access::Access>(super::settings_access::PATH)
                    .await;
                if *revision.peek() == generation && factory.current() {
                    review_access.set(Some(
                        access.map(|a| a.editable("fire_review")).map_err(|_| ()),
                    ));
                }
            }
        });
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
    let (can_review, review_reason) = if new_route {
        let reason = match review_access() {
            None => "Checking review access…",
            Some(Err(())) => "Review access unavailable.",
            Some(Ok(_)) => "Fire review access required.",
        };
        (
            matches!(review_access(), Some(Ok(true))) && factory.current(),
            reason,
        )
    } else {
        (
            crate::auth::can_view_actions(),
            "Command permission required to review.",
        )
    };
    rsx! {
        deletion::ReviewDialog {controls:removal, on_finished:move |_ids:Vec<String>|{
            result.set(None);
            revision+=1;
        }}
        FireArchiveView { theme, archive: archive(), removal,
            can_review, review_reason,
            busy: busy(), result: result(),
            on_patch: move |(id, patch): (String, Patch)| send(id, patch) }
    }
}

#[component]
pub(super) fn FireArchiveView(
    theme: super::layout::ThemeConfig,
    removal: Option<deletion::Controls>,
    archive: Option<Result<Archive, String>>,
    can_review: bool,
    #[props(default = "Reviewing fires needs command permission (operator or administrator).")]
    review_reason: &'static str,
    busy: bool,
    result: Option<(bool, String)>,
    on_patch: EventHandler<(String, Patch)>,
) -> Element {
    let archive = archive.map(|result| result.map(|archive| visible_fires(archive.fires)));
    rsx! {
        section { class: "gs26-fire-archive", "data-fire-archive": "", style: "display:grid;gap:8px;min-width:0;margin-top:12px;",
            style { {FIRE_ARCHIVE_CSS} }
            super::info_modal::InfoHeading { title: "Fire archive",
                info: "Each measured burn is kept here. Accepted fires that are real and not excluded feed the apogee planner's motor fit." }
            match archive {
                None => rsx! { p { role: "status", "Reading the fire archive…" } },
                Some(Err(e)) => rsx! { p { role: "status", class: "gs-notice gs-notice--warn", "{crate::telemetry_dashboard::review_details::read_problem(&e)}" } },
                Some(Ok(fires)) if fires.is_empty() => rsx! { p { role: "status", "No fires archived yet." } },
                Some(Ok(fires)) => rsx! {
                    if !can_review {
                        p { class: "gs-disabled-reason", role: "status", "{review_reason}" }
                    }
                    if let Some(controls)=removal {
                        {controls.toolbar(fires.iter().map(|fire|fire.id.clone()).collect(),busy)}
                    }
                    div { class: "gs26-fire-grid", role: "list",
                        for (fire_key, fire) in crate::telemetry_dashboard::list_keys::keyed(fires, |f| f.id.clone()) {
                            FireRow { key: "{fire_key}", theme: theme.clone(), fire, can_review, busy, on_patch, removal:removal }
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

const FIRE_ARCHIVE_CSS: &str = ".gs26-fire-archive{grid-template-columns:minmax(0,1fr)}
.gs26-fire-grid{display:grid;min-width:0;gap:var(--gs-space-2);grid-template-columns:repeat(auto-fill,minmax(min(100%,18em),1fr));align-items:stretch}
.gs26-fire-grid>.gs26-fire-card{max-inline-size:26em;width:100%;box-sizing:border-box;min-width:0;grid-template-columns:minmax(0,1fr);align-content:start;gap:var(--gs-space-2);border-style:solid;word-break:normal;overflow-wrap:normal}
.gs26-fire-grid>.gs26-fire-card:has(>details[open]){grid-column:1/-1;max-inline-size:none}
.gs26-fire-card>*{min-width:0}
.gs26-fire-card>.gs-badge{justify-self:start;white-space:normal;max-width:100%;box-sizing:border-box;text-transform:none;line-height:1.4}
.gs26-fire-card>h3{margin:0;font-size:var(--gs-text-md)}
.gs26-fire-card>details>[data-review-details]{margin-block-start:var(--gs-space-4)}
.gs26-fire-card>.gs-btn-row,.gs26-fire-card>details>.gs-btn-row{display:flex;flex-wrap:wrap}
.gs26-fire-card>.gs-btn-row>.gs-btn,.gs26-fire-card>details>.gs-btn-row>.gs-btn,.gs26-fire-card .gs26-fire-metadata>.gs-btn{box-sizing:border-box;width:auto;min-width:0;max-width:100%;height:auto!important;white-space:normal;line-height:1.4!important}
.gs26-fire-card label{min-width:0;max-width:100%}
.gs26-fire-card .gs26-fire-metadata{display:flex;flex-wrap:wrap;gap:var(--gs-space-2);align-items:end;min-width:0;max-width:100%}
.gs26-fire-metadata label{grid-template-columns:minmax(0,1fr)}
.gs26-fire-metadata :is(input,textarea){box-sizing:border-box;min-width:0;max-width:100%;height:auto;line-height:1.4}
.gs26-fire-metadata textarea{width:100%;resize:vertical}";

/// The listing supplies a short status label independently of the reviewer's reason.
fn state_pill(fire: &Fire) -> (&'static str, &str) {
    let (class, fallback) = match fire.review.status.as_str() {
        "accepted" => ("gs-badge gs-badge--ok", "Accepted"),
        "rejected" => ("gs-badge gs-badge--danger", "Rejected"),
        _ => ("gs-badge gs-badge--warn", "Pending review"),
    };
    (
        class,
        fire.status_label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback),
    )
}

#[component]
fn FireRow(
    #[props(!optional)] removal: Option<deletion::Controls>,
    theme: super::layout::ThemeConfig,
    fire: Fire,
    can_review: bool,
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
    let replay_page = use_context::<crate::telemetry_dashboard::replay::workspace::Navigation>();
    let replay_id = super::saved_replay::fire_id(&fire.id);
    let replay_name = display_name(&fire);
    let mut reviewing = use_signal(|| false);
    let id = fire.id.clone();
    let markers = phase_markers(fire.phases.as_ref());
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
    let input_style = "font:inherit;min-height:32px;width:11ch;max-width:100%;padding:2px 6px;";
    let name = display_name(&fire);
    let when = fired_ms(&fire)
        .map(crate::telemetry_dashboard::format_timestamp_ms_local_datetime)
        .unwrap_or_else(|| fire.date.clone());
    let (pill_class, pill_text) = state_pill(&fire);
    let accept_reason = accept_blocked(&fire);
    let show_accept = can_review && fire.review.status != "accepted" && accept_reason.is_none();
    let show_reject = can_review && fire.review.status != "rejected";
    let status_reason = status_reason(&fire).or_else(|| match fire.review.status.as_str() {
        "accepted" if can_review => Some("Already accepted.".into()),
        "rejected" if can_review => Some("Already rejected.".into()),
        _ => None,
    });
    rsx! {
        article { class: "gs-card gs26-fire-card", role: "listitem", "data-fire": "{fire.id}",
            h3 { "{name}" }
            span { class: "{pill_class}", "data-review-state": "{fire.review.status}", "{pill_text}" }
            if let Some(reason) = &status_reason {
                p { class: "gs-lead", "data-review-reason": "", "{reason}" }
            }
            if !when.trim().is_empty() { time { "{when}" } }
            if let Some(controls)=removal {
                {controls.row(&fire.id,&name,busy)}
            }
            {details::summary(&fire)}
            if show_accept || show_reject {
                div { class: "gs-btn-row", "data-review-controls": "",
                    if show_accept { button { r#type: "button", class: "gs-btn", "data-fire-accept": "{fire.id}", disabled, onclick: set_status("accepted"), "Accept" } }
                    if show_reject { button { r#type: "button", class: "gs-btn", "data-fire-reject": "{fire.id}", disabled, onclick: set_status("rejected"), "Reject" } }
                }
                if busy { p { class: "gs-disabled-reason", "Saving changes…" } }
            }
            if show_reject {
                label { style: "display:grid;gap:var(--gs-space-2);font-weight:700;", "Reason for rejecting"
                    input { r#type: "text", "data-fire-reject-reason": "{fire.id}", value: "{reject_reason}", disabled, oninput: move |e| reject_reason.set(e.value()) }
                }
            }
            if let Some(reason) = accept_reason.filter(|_| can_review && fire.review.status != "accepted") {
                p { class: "gs-disabled-reason", "data-fire-accept-blocked": "", "{reason}" }
            }
            crate::telemetry_dashboard::RememberedDetails { section_id: "flight.fire_archive.fire.{fire.id}", on_open: load_curve, summary: rsx! { "Details" },
            {details::sections(&fire)}
            for (i, f) in fire.quality_flags.iter().enumerate() {
                p { key: "{i}", class: severity_class(&f.severity), style: "margin:2px 0;", "{f.message}" }
            }
            match curve() {
                Some(Ok(c)) if !c.curve.is_empty() => rsx! { ThrustPlot { curve: c.curve, theme: theme.clone(), markers: markers.clone() } },
                Some(Err(e)) => rsx! { p { class: "gs-notice gs-notice--warn", "Cannot read the thrust curve: {crate::telemetry_dashboard::review_details::read_problem(&e)}" } },
                _ => rsx! {},
            }
            div { class: "gs-btn-row",
                button { r#type: "button", class: "gs-btn", "data-fire-replay": "{fire.id}", onclick: move |_| replay_page.open(replay_id.clone(),replay_name.clone()),
                    "Replay this fire" }
                button { r#type: "button", class: "gs-btn", "data-fire-review": "{fire.id}", onclick: move |_| reviewing.set(!reviewing()),
                    if reviewing() { "Close motor data" } else { "Motor data / export" } }
                if can_review {
                    button { r#type: "button", class: "gs-btn", disabled, onclick: toggle_exclude,
                        if fire.review.exclude_from_fit { "Include in fit" } else { "Exclude from fit" } }
                }
            }
            if reviewing() {
                super::flight_review_view::RecordingReviewPanel { recording: super::saved_replay::fire_id(&fire.id), theme: theme.clone(), on_close: move |_| reviewing.set(false) }
            }
            if can_review {
                div { class: "gs26-fire-metadata",
                    for (name, signal) in [("Label", label), ("Fill at ignition (kg)", fill), ("Ambient (°C)", ambient), ("Tank (psi)", tank), ("Supercharge (psi)", supercharge)] {
                        label { key: "{name}", style: "display:grid;gap:2px;font-weight:700;", "{name}"
                            input { r#type: "text", value: "{signal}", style: input_style, disabled, oninput: move |e| { let mut s = signal; s.set(e.value()); } }
                        }
                    }
                    label { style: "display:grid;gap:var(--gs-space-2);font-weight:700;flex:1 1 220px;", "Notes"
                        textarea { value: "{notes}", disabled, rows: "2", oninput: move |e| notes.set(e.value()) }
                    }
                    button { r#type: "button", class: "gs-btn gs-btn--primary", disabled, onclick: save_meta, "Save metadata" }
                }
                if let Some(p) = problem() {
                    p { role: "alert", class: "gs-notice gs-notice--warn", style: "margin:0;", "{p}" }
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
        assert_eq!(state_pill(&f).1, "Accepted");
        assert!(details_html(f.clone()).contains("Included"));
        let mut p = fire("pending");
        p.simulated = true;
        p.review.exclude_from_fit = true;
        assert_eq!(state_pill(&p).1, "Pending review");
        let details = details_html(p);
        assert!(details.contains("Simulation") && details.contains("Excluded"));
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
        let mut named = Fire {
            label: "HITL run".into(),
            display_label: Some("HITL run: archived sample".into()),
            ..Fire::default()
        };
        assert_eq!(display_name(&named), "HITL run: archived sample");
        named.display_label = Some("HITL run".into());
        assert_eq!(display_name(&named), "HITL run");
        named.display_label = None;
        named.label = "HITL run with observer".into();
        assert_eq!(display_name(&named), "HITL run with observer");
        named.label = "HITL run".into();
        named.simulated = true;
        assert_eq!(display_name(&named), "HITL run");
        named.label = "2030-03-11".into();
        assert_eq!(display_name(&named), "Simulated burn");
        named.simulated = false;
        assert_eq!(display_name(&named), "Test fire");
        named.label = "2030-03-11 12:30:45 UTC".into();
        assert_eq!(display_name(&named), "Test fire");
    }

    #[test]
    fn the_pill_and_its_reason_remain_separate() {
        let mut rejected = fire("rejected");
        rejected.review.notes = "Missing reading.\nOperator note.".into();
        assert_eq!(state_pill(&rejected).1, "Rejected");
        assert_eq!(
            status_reason(&rejected).as_deref(),
            Some("Missing reading.")
        );
        rejected.review.reason = Some("Older wording.".into());
        assert_eq!(status_reason(&rejected).as_deref(), Some("Older wording."));
        rejected.reason = Some("The stored reading was incomplete.".into());
        rejected.status_label = Some("Station review".into());
        assert_eq!(state_pill(&rejected).1, "Station review");
        assert_eq!(
            status_reason(&rejected).as_deref(),
            Some("The stored reading was incomplete.")
        );
    }

    fn details_html(fire: Fire) -> String {
        let mut dom = VirtualDom::new_with_props(|f: Fire| details::sections(&f), fire);
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    }

    #[test]
    fn legacy_registry_suffix_is_removed_only_from_displayed_legacy_text() {
        let suffix = "(excluded as in FlightForge's fire registry)";
        let mut record = Fire::default();
        record.review.status = "rejected".into();
        record.review.notes =
            format!("Reading unavailable. {suffix}\nOperator kept the sample.\n{suffix}");
        assert_eq!(
            status_reason(&record).as_deref(),
            Some("Reading unavailable.")
        );
        let detail = details_html(record.clone());
        assert!(detail.contains("Operator kept the sample.") && !detail.contains(suffix));
        assert!(record.review.notes.contains(suffix));
        assert!(
            metadata_patch(&record, "", "", "", "", "", &record.review.notes)
                .unwrap()
                .is_empty()
        );
        record.review.reason = Some(format!("Incomplete sample. {suffix}"));
        assert_eq!(
            status_reason(&record).as_deref(),
            Some("Incomplete sample.")
        );
        let literal = format!("Operator quoted {suffix} in a note.");
        record.review.notes = literal.clone();
        assert!(details_html(record.clone()).contains("in a note."));
        assert_eq!(legacy_review_text(&literal), literal.as_str());
        let server = format!("Station wording {suffix}");
        record.reason = Some(server.clone());
        assert_eq!(status_reason(&record), Some(server));
    }

    #[test]
    fn archive_card_metrics_preserve_zero_and_omit_missing_values() {
        let mut record = Fire::default();
        let metrics = |f: Fire| {
            let mut dom = VirtualDom::new_with_props(|f: Fire| details::summary(&f), f);
            dom.rebuild_in_place();
            dioxus::ssr::render(&dom)
        };
        assert!(!metrics(record.clone()).contains("data-review-metrics"));
        record.fill_kg = Some(0.0);
        let fill_only = metrics(record.clone());
        assert!(fill_only.contains("data-review-metrics") && fill_only.contains("0.00 kg"));
        assert!(!fill_only.contains("Impulse"));
        record.impulse_ns = Some(12.0);
        let card = render(false, vec![record]);
        assert!(
            card.contains("data-review-metrics")
                && card.contains("12 N·s")
                && card.contains("0.00 kg")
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
            let details = details_html(f.clone());
            for label in [
                "Liquid to vapour",
                "Transition confidence",
                "Total burn time",
                "Nitrous oxide at ignition",
                "saturation",
            ] {
                assert!(details.contains(label), "{label}");
            }
            let markers = phase_markers(f.phases.as_ref());
            assert_eq!(markers.len(), p.markers.len());
            assert!(markers.iter().all(|(t, l)| t.is_finite() && !l.is_empty()));
        }
        let nov = a
            .fires
            .iter()
            .find(|f| f.id == "2026-11-16_static_fire")
            .unwrap();
        let details = details_html(nov.clone());
        assert!(
            details.contains("Liquid impulse")
                && details.contains("Liquid share of impulse")
                && details.contains('%')
        );
        let oct = a
            .fires
            .iter()
            .find(|f| f.id == "2026-10-31_static_fire")
            .unwrap();
        assert!(oct.chamber_peak_psi.is_some());
        assert!(
            !details_html(oct.clone()).contains("Liquid impulse"),
            "no thrust: no impulse split"
        );
    }

    fn render(can_review: bool, fires: Vec<Fire>) -> String {
        let mut dom = VirtualDom::new_with_props(
            |(can_review, fires): (bool, Vec<Fire>)| {
                use crate::telemetry_dashboard::{
                    DashboardCustomization, MainTab, replay::workspace,
                };
                let active = use_signal(|| MainTab::Vehicle);
                let settings = use_signal(DashboardCustomization::default);
                let visible = use_memo(|| vec![MainTab::Vehicle]);
                workspace::use_navigation(active, settings, visible);
                rsx! {
                    FireArchiveView { theme: super::super::layout::ThemeConfig::default(),
                        archive: Some(Ok(Archive { fires })),
                        can_review, busy: false, result: None, on_patch: |_| {} }
                }
            },
            (can_review, fires),
        );
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    }

    #[test]
    fn review_controls_only_with_command_permission() {
        let record = |id: &str, status: &str| Fire {
            id: id.into(),
            ..fire(status)
        };
        let mut simulated = record("practice", "pending");
        simulated.simulated = true;
        simulated.burn_detected = Some(true);
        let records = vec![
            record("waiting", "pending"),
            record("approved", "accepted"),
            record("declined", "rejected"),
            simulated,
        ];
        let page = render(true, records.clone());
        assert!(page.contains("Exclude from fit") && page.contains("Save metadata"));
        assert!(page.contains("Pending review") && page.contains("KG50 slope unverified"));
        for (id, accept, reject) in [
            ("waiting", true, true),
            ("approved", false, true),
            ("declined", true, false),
            ("practice", false, true),
        ] {
            assert_eq!(
                page.contains(&format!("data-fire-accept=\"{id}\"")),
                accept,
                "{id}"
            );
            assert_eq!(
                page.contains(&format!("data-fire-reject=\"{id}\"")),
                reject,
                "{id}"
            );
            assert_eq!(
                page.contains(&format!("data-fire-reject-reason=\"{id}\"")),
                reject,
                "{id}"
            );
        }
        assert!(page.contains("A simulated burn is not used by the motor fit."));
        let viewer = render(false, records);
        assert!(
            !viewer.contains("data-review-controls") && !viewer.contains("data-fire-reject-reason")
        );
        assert!(!viewer.contains("Exclude from fit") && !viewer.contains("Save metadata"));
        assert_eq!(
            viewer
                .matches("Reviewing fires needs command permission (operator or administrator).")
                .count(),
            1,
            "Show the shared permission reason once, above the grid"
        );
    }

    #[test]
    fn archive_preserves_station_order_within_each_group_and_hides_only_explicit_non_burns() {
        let record = |id: &str, status: &str, detected| Fire {
            id: id.into(),
            burn_detected: detected,
            ..fire(status)
        };
        let hidden = record("omitted", "accepted", Some(false));
        let visible = visible_fires(vec![
            record("waiting", "pending", Some(true)),
            hidden.clone(),
            record("older", "accepted", None),
            record("another", "accepted", Some(true)),
            record("declined", "rejected", None),
        ]);
        assert_eq!(
            visible.into_iter().map(|fire| fire.id).collect::<Vec<_>>(),
            ["older", "another", "waiting", "declined"]
        );
        let empty = render(true, vec![hidden.clone()]);
        assert!(
            empty.contains("No fires archived yet.") && !empty.contains("data-fire=\"omitted\"")
        );
        let omitted = details_html(hidden);
        assert!(omitted.contains("No burn detected") && !omitted.contains("<dl"));
    }

    #[test]
    fn filtered_station_list_keeps_accepted_ambiguous_and_unmeasured_records() {
        let records: Archive = serde_json::from_value(json!({"fires":[
            {"id":"checked","label":"Reviewed sample","burn_detected":false,
                "status_label":"Accepted","reason":"The reviewer checked the original record.",
                "review":{"status":"accepted"}},
            {"id":"partial","label":"Partial record","burn_detected":false,
                "status_label":"Pending review","reason":"The second reading is missing.",
                "review":{"status":"pending","reason":"Older wording."},
                "fill_kg":0.0,"chamber_valid":false},
            {"id":"import","label":"Old notebook","source":"import","burn_detected":false,
                "status_label":"Pending review","reason":"No measurements were imported.",
                "review":{"status":"pending"}},
            {"id":"legacy","burn_detected":false,"status_label":" ",
                "review":{"status":"rejected","reason":"No burn detected"}}
        ]}))
        .unwrap();
        let visible = visible_fires(records.fires);
        assert_eq!(
            visible.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["checked", "partial", "import"]
        );
        assert_eq!(state_pill(&visible[1]).1, "Pending review");
        assert_eq!(
            status_reason(&visible[1]).as_deref(),
            Some("The second reading is missing.")
        );
        let sparse = details_html(visible[1].clone());
        assert!(sparse.contains("0.00 kg"));
        assert!(sparse.contains("The chamber pressure reading was invalid."));
        let imported = details_html(visible[2].clone());
        assert!(imported.contains("Imported record"));
        assert!(!imported.contains("Total impulse"));
        let reviewer = render(true, visible.clone());
        for record in &visible {
            assert!(reviewer.contains(&format!("data-fire=\"{}\"", record.id)));
            assert!(accept_blocked(record).is_some());
        }
        assert!(reviewer.contains("Accept requires a confirmed burn."));
        assert!(!reviewer.contains("data-fire-accept=\""));
        assert!(!reviewer.contains("No burn"));
        let reader = render(false, visible);
        assert!(reader.contains("The second reading is missing."));
        assert!(!reader.contains("data-review-controls"));
        assert!(!reader.contains("No burn"));
    }

    #[test]
    fn details_keep_notes_out_of_values_and_omit_absent_measurements() {
        let f: Fire = serde_json::from_value(json!({"source":"burn_report", "fill_before_kg":0.0,
            "peak_thrust_n":3.0, "result":"Launch clock reset", "review":{"status":"pending", "notes":"Local note."}})).unwrap();
        let html = details_html(f);
        for text in [
            "Burn report",
            "Before ignition",
            "0.00 kg",
            "Peak thrust",
            "3 N",
            "Local note.",
            "<dt>Recording ended</dt><dd>Launch clock reset</dd>",
        ] {
            assert!(html.contains(text), "{text}");
        }
        for text in [
            "burn_report",
            "Result</dt>",
            "At ignition",
            "After the burn",
            "Total impulse",
            "—",
            "<p>Launch clock reset</p>",
        ] {
            assert!(!html.contains(text), "{text}");
        }
        // An imported record's result is free text: a note, not a value.
        let imported: Fire = serde_json::from_value(json!({"source":"import", "peak_thrust_n":3.0,
            "result":"static fire", "review":{"status":"pending"}}))
        .unwrap();
        let html = details_html(imported);
        assert!(html.contains("<p>static fire</p>"), "{html}");
        assert!(!html.contains("Recording ended"), "{html}");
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
        assert_eq!(state_pill(&newer).1, "Rejected");
        assert_eq!(status_reason(&newer).as_deref(), Some("no burn detected"));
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
