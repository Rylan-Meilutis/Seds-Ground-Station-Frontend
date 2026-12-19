//! Select the station's simulator from its public package metadata.
use super::layout::ThemeConfig;
use super::*;
use crate::telemetry_dashboard::map::place_preview::OverlayPreview;
use dioxus::prelude::*;

const PROVIDER_PATH: &str = "/api/station/simulator";
const LEGACY_REASON: &str = "FlightForge availability was not reported.";

/// The station's names for the one sidebar entry and its page (`label`, e.g.
/// "FlightForge" when FlightForge runs the page; `title`, e.g. "Simulator ·
/// FlightForge"), with the owner they were read for.
static ENTRY_LABEL: GlobalSignal<Option<(String, Names)>> = Signal::global(|| None);

#[derive(Clone, Debug, Default, PartialEq)]
struct Names {
    label: Option<String>,
    title: Option<String>,
    model: Option<ProgramIdentity>,
}

/// Public build fields only. The top-level simulator provider names the
/// sidebar entry and can differ from the provider in Motor prediction.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::telemetry_dashboard) struct ProgramIdentity {
    pub id: String,
    pub version: Option<String>,
    pub release: Option<String>,
    pub commit: Option<String>,
}

impl ProgramIdentity {
    pub fn read(value: &serde_json::Value, id_key: &str) -> Option<Self> {
        let token = |key: &str| {
            let s = value.get(key)?.as_str()?.trim();
            (!s.is_empty()
                && s.len() <= 80
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c)))
            .then(|| s.to_owned())
        };
        let id = token(id_key)?;
        Some(Self {
            id,
            version: token("program_version"),
            release: token("program_release"),
            commit: token("program_commit").filter(|s| {
                (7..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_hexdigit())
            }),
        })
    }
}

/// Same cached response and station/account lifetime as the sidebar names.
pub(in crate::telemetry_dashboard) fn current_program() -> Option<ProgramIdentity> {
    current_names().and_then(|names| names.model)
}

/// The entry's name as the current station gives it, when it names one
/// other than the plain default (which stays translated).
pub(in crate::telemetry_dashboard) fn entry_label() -> Option<String> {
    current_names().and_then(|n| n.label)
}

/// The Simulator page's title as the current station gives it, when other
/// than the plain default.
pub(in crate::telemetry_dashboard) fn entry_title() -> Option<String> {
    current_names().and_then(|n| n.title)
}

fn current_names() -> Option<Names> {
    let owner = current_owner();
    ENTRY_LABEL
        .read()
        .as_ref()
        .filter(|(source, _)| *source == owner && auth::can_view_data())
        .map(|(_, names)| names.clone())
}

/// The response's `label` and `title`, each when it is a name other than the default.
fn station_names(status: u16, body: &str) -> Names {
    if !(200..300).contains(&status) {
        return Names::default();
    }
    let value = serde_json::from_str::<serde_json::Value>(body.trim()).unwrap_or_default();
    let name = |key: &str| {
        let text = value.get(key)?.as_str()?.trim();
        (!text.is_empty() && text != "Simulator" && text.chars().count() <= 60)
            .then(|| text.to_owned())
    };
    // Layout editing keeps the canonical simulator slot even when the
    // runtime page has its own provider tab. Use the same name there.
    let label = match value.get("provider").and_then(|v| v.as_str()) {
        Some("flightforge") => Some("FlightForge".to_owned()),
        Some("station") => name("label"),
        _ => None,
    };
    Names {
        label,
        title: name("title"),
        model: ProgramIdentity::read(&value["motor_provider"], "provider")
            .or_else(|| ProgramIdentity::read(&value["model"], "provider")),
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Availability {
    Station(String),
    /// The station's reason the built-in simulator is inactive, when it gives one.
    FlightForge(Option<String>),
    Unavailable(String),
}

fn availability(status: u16, body: &str) -> Availability {
    let body = body.trim();
    if status == 404 {
        return Availability::Station(LEGACY_REASON.into());
    }
    if !(200..300).contains(&status) {
        let reason = match serde_json::from_str::<serde_json::Value>(body) {
            Ok(serde_json::Value::String(text)) => Some(text),
            Ok(value) => ["reason", "message", "error"]
                .iter()
                .find_map(|key| value.get(*key).and_then(|v| v.as_str()).map(str::to_owned)),
            Err(_) if !body.starts_with('<') => Some(body.to_owned()),
            Err(_) => None,
        };
        return Availability::Unavailable(
            reason
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Could not load the simulator (HTTP {status}).")),
        );
    }
    // Older stations serve their application shell when a route is absent.
    let prefix = body
        .chars()
        .take(15)
        .collect::<String>()
        .to_ascii_lowercase();
    if prefix.starts_with("<!doctype html") || prefix.starts_with("<html") {
        return Availability::Station(LEGACY_REASON.into());
    }
    let value = serde_json::from_str::<serde_json::Value>(body).unwrap_or_default();
    let reason = value
        .get("inactive_reason")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty());
    match value.get("provider").and_then(|p| p.as_str()) {
        Some("station") => Availability::Station(
            reason
                .unwrap_or("This station uses the built-in simulator.")
                .into(),
        ),
        Some("flightforge") => Availability::FlightForge(reason.map(str::to_owned)),
        Some(_) => {
            Availability::Unavailable("This app does not support the station’s simulator.".into())
        }
        None => Availability::Unavailable("The station did not identify its simulator.".into()),
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn SimulatorPage(
    theme: ThemeConfig,
    selection: ProviderSelection,
) -> Element {
    if !auth::can_view_data() {
        return rsx! {
            section { class: "gs-card", aria_label: "Simulator availability",
                header { class: "gs-section-header", h2 { "Simulator" } }
                p { class: "gs-disabled-reason", "Viewing station data requires permission." }
            }
        };
    }
    rsx! {
        ProviderContent { title: "Simulator", selection,
            flight_plans: Some(rsx! {
                section { class: "gs-card", "data-flight-plans": "", style: "min-width:0;",
                    OverlayPreview {}
                    super::flight_plans_view::FlightSimPanel { theme: theme.clone() }
                }
            }),
            simulator_page::SimulatorTab { theme }
        }
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn StationSimulatorContent(
    title: &'static str,
    children: Element,
) -> Element {
    // Retire both the prior response and its pending request on a station or session change.
    let base = UrlConfig::base_http();
    let epoch = *WS_EPOCH.read();
    let clear = frontend_data_clear_epoch();
    let account = settings_access::identity();
    let owner = format!("{base}-{epoch}-{clear}-{account}");
    rsx! {
        for (owner_key, _) in crate::telemetry_dashboard::list_keys::keyed([owner], String::clone) {
            SelectedSimulator { key: "{owner_key}", title, {children.clone()} }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::telemetry_dashboard) struct ProviderSelection {
    response: Resource<(String, Availability)>,
}

pub(in crate::telemetry_dashboard) fn current_owner() -> String {
    format!(
        "{}:{}:{}:{}",
        UrlConfig::base_http(),
        *WS_EPOCH.read(),
        frontend_data_clear_epoch(),
        settings_access::identity()
    )
}

impl ProviderSelection {
    fn current(self) -> Option<Availability> {
        let owner = current_owner();
        self.response
            .read()
            .as_ref()
            .filter(|(source, _)| *source == owner && auth::can_view_data())
            .map(|(_, selected)| selected.clone())
    }

    pub(in crate::telemetry_dashboard) fn tab(self) -> MainTab {
        if matches!(self.current(), Some(Availability::FlightForge(_))) {
            MainTab::FlightForge
        } else {
            MainTab::Simulator
        }
    }
}

pub(in crate::telemetry_dashboard) fn use_provider_selection() -> ProviderSelection {
    let response = use_resource(move || {
        let source = current_owner();
        async move {
            let (selected, label) = if !auth::can_view_data() || station_link::is_local() {
                (
                    Availability::Unavailable("Station simulator details are unavailable.".into()),
                    Names::default(),
                )
            } else {
                read_provider().await
            };
            *ENTRY_LABEL.write() = Some((source.clone(), label));
            (source, selected)
        }
    });
    ProviderSelection { response }
}

async fn read_provider() -> (Availability, Names) {
    let Ok(owner) = recording_download::ExportOwner::capture_observer_selected(|| true) else {
        return (
            Availability::Unavailable("The station connection changed.".into()),
            Names::default(),
        );
    };
    let request = recording_download::saved_response_captured(PROVIDER_PATH, owner, Ok(None));
    #[cfg(target_arch = "wasm32")]
    let read = match futures_util::future::select(
        Box::pin(request),
        Box::pin(gloo_timers::future::TimeoutFuture::new(15_000)),
    )
    .await
    {
        futures_util::future::Either::Left((result, _)) => result,
        futures_util::future::Either::Right(_) => {
            return (
                Availability::Unavailable("The station did not respond.".into()),
                Names::default(),
            );
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    let read = request.await;
    match read {
        Ok(reply) => (
            availability(reply.status, &reply.text),
            station_names(reply.status, &reply.text),
        ),
        Err(_) => (
            Availability::Unavailable("Could not reach the station.".into()),
            Names::default(),
        ),
    }
}

#[component]
fn SelectedSimulator(title: &'static str, children: Element) -> Element {
    let selection = use_provider_selection();
    rsx! { ProviderContent {title, selection, {children}} }
}

#[component]
fn ProviderContent(
    title: &'static str,
    mut selection: ProviderSelection,
    flight_plans: Option<Element>,
    children: Element,
) -> Element {
    let value = selection.current();
    match value.as_ref() {
        Some(Availability::Station(_)) => rsx! {
            {children}
        },
        Some(Availability::FlightForge(reason)) => rsx! {
            section { class: "gs-card", aria_label: "Simulator availability",
                header { class: "gs-section-header", h2 { "FlightForge" } }
                if let Some(reason) = reason {
                    p { class: "gs-disabled-reason", "{reason}" }
                }
            }
            // The station's flight plans run whichever simulator it uses.
            if let Some(plans) = flight_plans {
                {plans}
            }
        },
        other => rsx! {
            section { class: "gs-card", aria_label: "Simulator availability",
                header { class: "gs-section-header", h2 { "{title}" } }
                if let Some(Availability::Unavailable(reason)) = other {
                    p { class: "gs-disabled-reason", role: "status", "{reason}" }
                    div { class: "gs-btn-row",
                        button { class: "gs-btn gs-btn--ghost", r#type: "button", onclick: move |_| selection.response.restart(), "Try again" }
                    }
                } else {
                    p { class: "gs-empty", role: "status", "Loading simulator…" }
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulator_provider_accepts_station_and_legacy_routes() {
        for (status, body) in [
            (404, ""),
            (200, "<!doctype html><html></html>"),
            (200, " <HTML lang=en>"),
        ] {
            assert_eq!(
                availability(status, body),
                Availability::Station(LEGACY_REASON.into())
            );
        }
        for (provider, capability, predictor, selected) in [
            (
                "station",
                "predict_burn",
                "flightforge",
                Availability::Station("Sample station selection.".into()),
            ),
            (
                "flightforge",
                "worker_rpc",
                "built-in",
                Availability::FlightForge(Some("Sample station selection.".into())),
            ),
        ] {
            let body = serde_json::json!({
                "provider": provider,
                "inactive_reason": "Sample station selection.",
                "capabilities": [capability],
                "motor_provider": {"provider": predictor},
            });
            assert_eq!(availability(200, &body.to_string()), selected);
        }
        assert_eq!(
            availability(200, r#"{"provider":"station"}"#),
            Availability::Station("This station uses the built-in simulator.".into())
        );
        // A station with nothing to say gives a null reason: no text at all.
        assert_eq!(
            availability(
                200,
                r#"{"provider":"flightforge","inactive_reason":null,"motor_provider":{"provider":"built-in","reason":null}}"#
            ),
            Availability::FlightForge(None)
        );
    }

    #[test]
    fn model_identity_is_independent_of_the_sidebar_and_omits_diagnostics() {
        let body = r#"{"provider":"station","motor_provider":{"provider":"sample","program_version":"1.4.0","program_release":"v1.4.0","program_commit":"a1b2c3d4","reason":"not for a build label"},"model":{"provider":"other"}}"#;
        assert_eq!(
            station_names(200, body).model,
            Some(ProgramIdentity {
                id: "sample".into(),
                version: Some("1.4.0".into()),
                release: Some("v1.4.0".into()),
                commit: Some("a1b2c3d4".into()),
            })
        );
        assert!(station_names(403, body).model.is_none());
        assert!(
            station_names(200, r#"{"provider":"station"}"#)
                .model
                .is_none()
        );
        let unsafe_fields = r#"{"motor_provider":{"provider":"sample","program_release":"/example/path","program_commit":"html?token","program_version":true}}"#;
        assert_eq!(
            station_names(200, unsafe_fields).model,
            Some(ProgramIdentity {
                id: "sample".into(),
                ..Default::default()
            })
        );
    }

    #[test]
    fn simulator_brand_requires_current_successful_provider_metadata() {
        for body in [
            r#"{"provider":"flightforge"}"#,
            r#"{"provider":"station","label":"FlightForge"}"#,
        ] {
            assert_eq!(
                station_names(200, body).label.as_deref(),
                Some("FlightForge")
            );
            assert_eq!(station_names(403, body).label, None);
        }
        for body in [
            r#"{"provider":"station","motor_provider":"flightforge"}"#,
            r#"{"provider":"unknown","label":"FlightForge"}"#,
            r#"{"label":"FlightForge"}"#,
        ] {
            assert_eq!(station_names(200, body).label, None);
        }
    }

    #[test]
    fn the_entry_is_named_by_the_station() {
        let body = r#"{"provider":"station","label":"Sample","title":"Simulator · Sample","model":{"provider":"sample"}}"#;
        assert_eq!(
            station_names(200, body),
            Names {
                label: Some("Sample".into()),
                title: Some("Simulator · Sample".into()),
                model: Some(ProgramIdentity {
                    id: "sample".into(),
                    ..Default::default()
                }),
            }
        );
        // The plain default stays translated; absent, empty, refused or odd names name nothing.
        for (status, body) in [
            (
                200,
                r#"{"provider":"station","label":"Simulator","title":"Simulator"}"#,
            ),
            (200, r#"{"provider":"station"}"#),
            (200, r#"{"provider":"station","label":"  "}"#),
            (200, r#"{"provider":"station","label":7}"#),
            (403, r#"{"label":"Sample"}"#),
            (200, "<!doctype html>"),
        ] {
            assert_eq!(station_names(status, body), Names::default(), "{body}");
        }
        let long = format!(r#"{{"label":"{}"}}"#, "x".repeat(61));
        assert_eq!(station_names(200, &long).label, None);
    }

    #[test]
    fn simulator_provider_reports_unavailable_or_refused_states() {
        for body in [
            "",
            "broken",
            "{}",
            "[]",
            r#"{"provider":"future"}"#,
            r#"{"provider":false}"#,
        ] {
            assert!(matches!(
                availability(200, body),
                Availability::Unavailable(_)
            ));
        }
        assert_eq!(
            availability(403, r#"{"reason":"Viewer access required."}"#),
            Availability::Unavailable("Viewer access required.".into())
        );
        assert_eq!(
            availability(503, ""),
            Availability::Unavailable("Could not load the simulator (HTTP 503).".into())
        );
    }
}
