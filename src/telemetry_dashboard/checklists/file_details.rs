//! Read-only file provenance from the selected station. Checklist progress has its own owner.
use super::{ExportOwner, Rc};
use crate::telemetry_dashboard::{
    incoming_epoch, recording_download, settings_navigation, station_settings_request,
};
use dioxus::prelude::*;
use serde_json::Value;

const PATH: &str = "/api/station/motor-prediction";
const NOT_PROVIDED: &str = "Not provided";
const NO_DETAILS: &str = "This station does not provide file details.";
const UNREADABLE: &str = "The station’s file details could not be read.";

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::telemetry_dashboard) enum FileMetadata {
    #[default]
    NotProvided,
    Provided(Details),
    Unavailable(String),
}

impl FileMetadata {
    /// Use the setup from this catalogue response, never an earlier read or a setting's draft.
    pub(in crate::telemetry_dashboard) fn from_setup(setup: Option<&Value>) -> Self {
        match parse_setup(setup) {
            Ok(Some(details)) => Self::Provided(details),
            Ok(None) => Self::NotProvided,
            Err(reason) => Self::Unavailable(reason),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum GrainSource {
    Record,
    Setting,
    File,
    Unknown,
}

impl GrainSource {
    fn from_wire(value: &str) -> Self {
        match value {
            "record" => Self::Record,
            "setting" => Self::Setting,
            "motor_file_default" => Self::File,
            _ => Self::Unknown,
        }
    }

    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Record => ("Record", ", from the record"),
            Self::Setting => ("Station setting", ", from the station setting"),
            Self::File => ("Motor file default", ", from the motor file"),
            Self::Unknown => ("Source not identified", " (source not identified)"),
        }
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub(in crate::telemetry_dashboard) struct Details {
    provider: Option<String>,
    grain: Option<String>,
    source: Option<GrainSource>,
    file: Option<String>,
    version: Option<String>,
    refusal: Option<String>,
}

fn text(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|text| !text.trim().is_empty() && !text.chars().any(char::is_control))
}

impl Details {
    fn from_setup(setup: &serde_json::Map<String, Value>) -> Self {
        let grain = setup
            .get("grain_label")
            .and_then(text)
            .or_else(|| setup.get("grain").and_then(text));
        let motor = setup.get("motor");
        let version = motor
            .and_then(|file| text(&file["sha256"]))
            .filter(|value| {
                value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
            });
        let source = grain
            .and_then(|_| setup.get("grain_source").and_then(text))
            .map(GrainSource::from_wire);
        let provider = match (
            setup.get("provider").and_then(text),
            setup.get("provider_label").and_then(text),
        ) {
            (Some("built-in"), None | Some("Built-in model")) => Some("Built-in motor model"),
            (_, label) => label,
        };
        Self {
            provider: provider.map(str::to_owned),
            grain: grain.map(str::to_owned),
            source,
            file: motor
                .and_then(|file| text(&file["label"]).or_else(|| text(&file["name"])))
                .map(str::to_owned),
            version: version.map(str::to_owned),
            refusal: if grain.is_none() {
                setup.get("refusal").and_then(text).map(str::to_owned)
            } else {
                None
            },
        }
    }

    fn summary(&self) -> String {
        match &self.grain {
            Some(grain) => format!(
                "Motor grain: {grain}{}",
                self.source.map_or("", |source| source.words().1)
            ),
            None => "Motor grain not provided.".into(),
        }
    }
}

fn parse_setup(setup: Option<&Value>) -> Result<Option<Details>, String> {
    setup
        .map(|value| {
            value
                .as_object()
                .map(Details::from_setup)
                .ok_or_else(|| UNREADABLE.to_owned())
        })
        .transpose()
}

fn received(status: u16, body: &str) -> Result<Option<Details>, String> {
    if status == 404 {
        return Ok(None);
    }
    if !(200..300).contains(&status) {
        return Err(read_failure(status, body));
    }
    // Some older stations serve the application's index page for unknown routes.
    let prefix = body
        .trim_start()
        .chars()
        .take(15)
        .collect::<String>()
        .to_ascii_lowercase();
    if prefix.starts_with("<!doctype html")
        || prefix.starts_with("<html>")
        || prefix.starts_with("<html ")
    {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(body).map_err(|_| UNREADABLE)?;
    parse_setup(value.as_object().ok_or(UNREADABLE)?.get("setup"))
}

async fn read(owner: Rc<ExportOwner>) -> Result<Option<Details>, String> {
    let context = incoming_epoch::context_for_path(PATH, owner.has_ordinary_policy());
    let request = recording_download::saved_response_captured(PATH, owner, context);
    let reply =
        station_settings_request::bounded(async { request.await.map_err(|error| error.message) })
            .await
            .map_err(|_| UNREADABLE.to_owned())?;
    received(reply.status, &reply.text)
}

fn read_failure(status: u16, body: &str) -> String {
    let parsed = serde_json::from_str::<Value>(body);
    let reason = match parsed.as_ref() {
        Ok(value) => text(&value["reason"])
            .or_else(|| text(&value["message"]))
            .or_else(|| text(value)),
        Err(_) => {
            let plain = body.trim();
            (!plain.is_empty() && !plain.starts_with(['<', '{', '['])).then_some(plain)
        }
    };
    reason
        .map(str::to_owned)
        .unwrap_or_else(|| format!("File details unavailable (HTTP {status})."))
}

/// A singleton keyed list makes Dioxus retire the old request and create a fresh
/// reader when the checklist accepts a different station, login or connection.
pub(super) fn for_owner(generation: Option<u64>) -> Element {
    rsx! { for (scope_key, _) in crate::telemetry_dashboard::list_keys::keyed(generation, |id| id.to_string()) {
        ChecklistFileSummary { key:"{scope_key}" }
    } }
}

#[component]
fn ChecklistFileSummary() -> Element {
    let mut response = use_signal(|| None);
    use_future(move || async move {
        let owner = ExportOwner::capture_observer_selected(|| true);
        let result = match &owner {
            Ok(owner) => read(owner.clone()).await,
            Err(reason) => Err(reason.clone()),
        };
        response.set(Some((owner.ok(), result)));
    });
    let value = response.read();
    let (message, available) = match &*value {
        None => ("Loading file details…".to_owned(), false),
        Some((Some(owner), Ok(Some(details)))) if owner.is_current() => (details.summary(), true),
        Some((Some(owner), Ok(None))) if owner.is_current() => (NO_DETAILS.into(), false),
        Some(_) => ("Station file details unavailable.".into(), false),
    };
    rsx! {
        p { "data-checklist-file-summary":"",
            span {role:"status", "{message}"}
            if available {
                a {href:"#station-file-details", onclick:move |event| {
                    event.prevent_default();
                    if response.peek().as_ref().is_some_and(|(owner, result)| {
                        owner.as_ref().is_some_and(|owner| owner.is_current()) && matches!(result, Ok(Some(_)))
                    }) {
                        settings_navigation::open_station_file_details();
                    }
                }, "View file details"}
            }
        }
    }
}

#[component]
pub(in crate::telemetry_dashboard) fn FileDetailsSection(metadata: FileMetadata) -> Element {
    rsx! {
        section {id:"station-file-details", "aria-label":"File details", "data-station-file-details":"", tabindex:"-1",
            onmounted:move |event| async move {
                if settings_navigation::take_file_details_focus() {
                    let target = event.data();
                    let _ = target.set_focus(true).await;
                    let _ = target.scroll_to(ScrollBehavior::Instant).await;
                }
            },
            h3 {"File details"}
            match metadata {
                FileMetadata::NotProvided => rsx! { p { role:"status", "{NO_DETAILS}" } },
                FileMetadata::Unavailable(reason) => rsx! { p { role:"status", "{reason}" } },
                FileMetadata::Provided(details) => rsx! {
                    dl {
                        if let Some(provider) = &details.provider {
                            dt {"Motor model"} dd {"{provider}"}
                        }
                        dt {"Grain"} dd {{details.grain.as_deref().unwrap_or(NOT_PROVIDED)}}
                        dt {"Grain source"} dd {{details.source.map_or(NOT_PROVIDED, |source| source.words().0)}}
                        dt {"Motor file"} dd {{details.file.as_deref().unwrap_or(NOT_PROVIDED)}}
                        dt {"File version (SHA-256)"} dd {
                            if let Some(version) = &details.version {
                                code {"data-file-short-hash":"", {&version[..12]}}
                            } else {{NOT_PROVIDED}}
                        }
                    }
                    for (version_key, version) in crate::telemetry_dashboard::list_keys::keyed(details.version, String::clone) {
                        HashDetails {key:"{version_key}", version:version.clone()}
                    }
                    if let Some(reason) = details.refusal {
                        if reason.chars().count() > 48 {
                            crate::telemetry_dashboard::info_modal::InfoHeading {title:"Station note".to_owned(),info:reason,level:4}
                        } else {p {role:"status", "{reason}"}}
                    }
                },
            }
        }
    }
}

#[component]
fn HashDetails(version: String) -> Element {
    use crate::telemetry_dashboard::remembered_details;
    const SECTION: &str = "settings.file.version";
    let expanded = remembered_details::is_open(SECTION, false);
    let mut feedback = use_signal(|| "");
    let digest = version.clone();
    rsx! {
        button {class:"gs-btn gs-btn--ghost", r#type:"button", "data-file-copy":"",
            onclick:move |_| {
                let task = document::eval("const hash = await dioxus.recv(); try { await navigator.clipboard.writeText(hash); return true; } catch { return false; }");
                let sent = task.send(&digest).is_ok();
                spawn(async move {
                    let copied = sent && task.join::<bool>().await.unwrap_or(false);
                    feedback.set(if copied {"Hash copied."} else {"Copy unavailable. Open Details to select the full hash."});
                });
            }, "Copy full hash"
        }
        button {class:"gs-btn gs-btn--ghost", r#type:"button", "aria-expanded":expanded.to_string(),
            onclick:move |_| remembered_details::save(SECTION,!expanded), "Details"}
        if expanded {p {code {"data-file-full-hash":"", "{version}"}}}
        if !feedback().is_empty() {p {role:"status", "{feedback}"}}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn details(value: &Value) -> Option<Details> {
        received(200, &value.to_string()).expect("valid fixture response")
    }

    #[test]
    fn grain_uses_only_the_returned_setup_and_keeps_its_source() {
        for (raw, label) in [
            ("record", "Record"),
            ("setting", "Station setting"),
            ("motor_file_default", "Motor file default"),
            ("future_kind", "Source not identified"),
        ] {
            let actual=details(&json!({"settings":[{"value":"unused"}],"setup":{"grain":"Paper sample","grain_source":raw}})).unwrap();
            assert_eq!(actual.grain.as_deref(), Some("Paper sample"));
            assert_eq!(actual.source.map(|source| source.words().0), Some(label));
        }
        assert_eq!(
            details(&json!({"setup":{"grain":" ","grain_source":"setting"}})),
            Some(Details::default())
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test(flavor = "current_thread")]
    async fn a_new_document_owner_replaces_the_mounted_reader_and_same_owner_does_not() {
        use dioxus::core::Mutation;
        use std::cell::Cell;

        #[derive(Clone, PartialEq, Props)]
        struct FixtureProps {
            generation: Rc<Cell<u64>>,
            renders: Rc<Cell<usize>>,
        }
        fn fixture(props: FixtureProps) -> Element {
            props.renders.set(props.renders.get() + 1);
            rsx! { main { {for_owner(Some(props.generation.get()))} } }
        }
        let generation = Rc::new(Cell::new(7));
        let renders = Rc::new(Cell::new(0));
        let mut dom = VirtualDom::new_with_props(
            fixture,
            FixtureProps {
                generation: generation.clone(),
                renders: renders.clone(),
            },
        );
        dom.rebuild_to_vec();
        assert!(dioxus::ssr::render(&dom).contains("Loading file details"));
        let new_elements = |dom: &mut VirtualDom| {
            let previous = renders.get();
            dom.mark_dirty(ScopeId::APP);
            let changes = dom
                .render_immediate_to_vec()
                .edits
                .into_iter()
                .filter(|op| matches!(op, Mutation::LoadTemplate { .. }))
                .count();
            assert_eq!(
                renders.get(),
                previous + 1,
                "Rerender the component which owns the selection"
            );
            changes
        };
        assert_eq!(
            new_elements(&mut dom),
            0,
            "Repeated checklist reads must keep their reader"
        );
        generation.set(8);
        assert!(
            new_elements(&mut dom) > 0,
            "A replacement owner must create a new reader and start its GET"
        );
    }

    #[test]
    fn sha256_is_the_only_source_of_the_file_version() {
        let hash = "0a".repeat(32);
        let value = json!({"program_version":"worker version","api_version":"api version","setup":{"motor":{"name":"Catalogue.txt","sha256":hash}}});
        let result = details(&value).unwrap();
        assert_eq!(result.file.as_deref(), Some("Catalogue.txt"));
        assert_eq!(result.version, Some(hash));
        for absent in [
            Value::Null,
            json!(" v1 "),
            json!("z".repeat(64)),
            json!(false),
        ] {
            let mut changed = value.clone();
            changed["setup"]["motor"]["sha256"] = absent;
            assert!(details(&changed).unwrap().version.is_none());
        }
    }

    #[test]
    fn returned_labels_precede_legacy_names_and_the_summary_omits_file_identity() {
        let hash = "c9".repeat(32);
        let mut setup = json!({
            "provider":"built-in", "provider_label":"Built-in model",
            "grain":"stock_011", "grain_label":"Dotted", "grain_source":"motor_file_default",
            "motor":{"name":"desk.txt","label":"Notebook file","sha256":hash}
        });
        let FileMetadata::Provided(labels) = FileMetadata::from_setup(Some(&setup)) else {
            panic!("the synthetic catalogue returned setup")
        };
        assert_eq!(labels.summary(), "Motor grain: Dotted, from the motor file");
        assert_eq!(labels.file.as_deref(), Some("Notebook file"));
        assert_eq!(labels.provider.as_deref(), Some("Built-in motor model"));
        setup["provider_label"] = json!("Station notebook");
        setup["grain_label"] = json!("  ");
        setup["motor"]["label"] = json!("unable\nto display");
        let legacy = parse_setup(Some(&setup)).unwrap().unwrap();
        assert_eq!(legacy.grain.as_deref(), Some("stock_011"));
        assert_eq!(legacy.provider.as_deref(), Some("Station notebook"));
        assert_eq!(legacy.file.as_deref(), Some("desk.txt"));
        assert_eq!(FileMetadata::from_setup(None), FileMetadata::NotProvided);
        assert_eq!(
            FileMetadata::from_setup(Some(&Value::Null)),
            FileMetadata::Unavailable(UNREADABLE.into())
        );
    }

    #[test]
    fn settings_starts_with_a_short_digest_and_no_copy_for_missing_or_invalid_hashes() {
        let hash = "0123456789ABCDEF".repeat(4);
        let render = |setup: Value| {
            let metadata = FileMetadata::from_setup(Some(&setup));
            dioxus::ssr::render_element(rsx! { FileDetailsSection { metadata } })
        };
        let rendered = render(json!({"grain":"Paper","motor":{"sha256":hash}}));
        assert!(rendered.contains("0123456789AB"));
        assert!(rendered.contains("Copy full hash"));
        assert!(rendered.contains(r#"aria-expanded="false""#));
        assert!(!rendered.contains(&hash));
        for value in [json!("not-a-digest"), Value::Null] {
            let partial = render(json!({"motor":{"name":"Notebook.txt", "sha256":value}}));
            assert!(partial.contains("Notebook.txt"));
            assert!(!partial.contains("Copy full hash"));
            assert!(!partial.contains("data-file-full-hash"));
        }
    }

    #[test]
    fn settings_preserves_read_outcomes_without_retained_file_data() {
        for (metadata, expected) in [
            (
                FileMetadata::Unavailable("Desk access refused.".into()),
                "Desk access refused.",
            ),
            (FileMetadata::NotProvided, NO_DETAILS),
        ] {
            let rendered = dioxus::ssr::render_element(rsx! { FileDetailsSection { metadata } });
            assert!(rendered.contains(expected));
            assert!(!rendered.contains("data-file-short-hash"));
        }
    }
    #[test]
    fn unavailable_fields_and_old_responses_carry_no_guessed_setup() {
        assert!(details(&json!({"settings":[],"program_version":"test"})).is_none());
        for value in [
            json!({}),
            json!({"grain":true,"motor":false}),
            json!({"grain":"a\nb","motor":{"name":null}}),
        ] {
            assert_eq!(details(&json!({"setup":value})), Some(Details::default()));
        }
        assert_eq!(
            read_failure(403, r#"{"reason":"Archive access denied."}"#),
            "Archive access denied."
        );
        assert_eq!(
            read_failure(503, ""),
            "File details unavailable (HTTP 503)."
        );
        assert_eq!(received(404, "Missing route"), Ok(None));
    }

    #[test]
    fn a_missing_field_or_legacy_shell_differs_from_malformed_metadata() {
        for body in [
            "{}",
            "  <!DOCTYPE html><html>Synthetic shell</html>",
            "<HTML lang='en'>",
        ] {
            assert_eq!(received(200, body), Ok(None));
        }
        for body in [
            "",
            "null",
            "[]",
            "{",
            "{\"setup\":null}",
            "{\"setup\":[]}",
            "{\"setup\":\"legacy\"}",
        ] {
            assert_eq!(received(200, body), Err(UNREADABLE.into()));
        }
        assert_eq!(
            received(403, "<html>Private fixture</html>"),
            Err("File details unavailable (HTTP 403).".into())
        );
    }

    #[test]
    fn a_station_refusal_preserves_independent_file_identity_and_absent_values() {
        let mut value = json!({"setup":{"refusal":"No sample entry on file.","motor":{"name":"Sample.txt","sha256":null}}});
        let result = details(&value).unwrap();
        assert_eq!(result.refusal.as_deref(), Some("No sample entry on file."));
        assert_eq!(result.file.as_deref(), Some("Sample.txt"));
        assert_eq!(
            (result.grain, result.source, result.version),
            (None, None, None)
        );
        value["setup"]["grain"] = json!("Station sample");
        assert!(details(&value).unwrap().refusal.is_none());
    }
}
