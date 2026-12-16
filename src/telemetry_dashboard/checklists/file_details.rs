//! Read-only file provenance from the selected station. Checklist progress has its own owner.
use super::{ExportOwner, Rc};
use crate::telemetry_dashboard::{incoming_epoch, recording_download, station_settings_request};
use dioxus::prelude::*;
use serde_json::Value;

const PATH: &str = "/api/station/motor-prediction";
const NOT_PROVIDED: &str = "Not provided";
const NO_DETAILS: &str = "This station does not provide file details.";
const UNREADABLE: &str = "The station’s file details could not be read.";

#[derive(Default, PartialEq, Debug)]
struct Details {
    grain: Option<String>,
    source: Option<String>,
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
        let grain = setup.get("grain").and_then(text);
        let motor = setup.get("motor");
        let version = motor
            .and_then(|file| text(&file["sha256"]))
            .filter(|value| {
                value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
            });
        let source = grain
            .and_then(|_| setup.get("grain_source").and_then(text))
            .map(|value| match value {
                "setting" => "Station setting",
                "record" => "Record",
                "motor_file_default" => "Motor file default",
                _ => "Source not identified",
            });
        Self {
            grain: grain.map(str::to_owned),
            source: source.map(str::to_owned),
            file: motor
                .and_then(|file| text(&file["name"]))
                .map(str::to_owned),
            version: version.map(str::to_owned),
            refusal: if grain.is_none() {
                setup.get("refusal").and_then(text).map(str::to_owned)
            } else {
                None
            },
        }
    }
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
    value
        .as_object()
        .ok_or(UNREADABLE)?
        .get("setup")
        .map(|setup| {
            setup
                .as_object()
                .map(Details::from_setup)
                .ok_or_else(|| UNREADABLE.to_owned())
        })
        .transpose()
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
        FileDetails { key:"{scope_key}" }
    } }
}

#[component]
fn FileDetails() -> Element {
    let mut response = use_signal(|| None);
    let mut fetch = use_future(move || async move {
        let owner = ExportOwner::capture_observer_selected(|| true);
        let result = match &owner {
            Ok(owner) => read(owner.clone()).await,
            Err(reason) => Err(reason.clone()),
        };
        response.set(Some((owner.ok(), result)));
    });
    let value = response.read();
    let loading = value.is_none();
    rsx! {
        section { "aria-label":"File details", "data-checklist-file-details":"", class:"gs26-checklist-file-details",
            div {class:"gs-section-header", h3 {"File details"}
                if !loading {
                    button {class:"gs-btn gs-btn--ghost", r#type:"button", onclick:move |_|{response.set(None);fetch.restart();}, "Refresh"}
                }
            }
            if let Some((owner,result))=&*value {
                if !owner.as_ref().is_some_and(|owner:&Rc<ExportOwner>| owner.is_current()) {
                    p {class:"gs-empty",role:"status","Station file details unavailable."}
                } else { match result {
                    Ok(Some(details))=>rsx!{dl {
                        dt {"Grain"} dd {{details.grain.as_deref().unwrap_or(NOT_PROVIDED)}}
                        dt {"Grain source"} dd {{details.source.as_deref().unwrap_or(NOT_PROVIDED)}}
                        dt {"Motor file"} dd {{details.file.as_deref().unwrap_or(NOT_PROVIDED)}}
                        dt {"File version (SHA-256)"} dd {
                            if let Some(version)=&details.version { code {class:"gs26-checklist-file-hash","{version}"} }
                            else {{NOT_PROVIDED}}
                        }
                    }
                    if let Some(reason)=&details.refusal {
                        if reason.chars().count() > 48 {
                            crate::telemetry_dashboard::info_modal::InfoHeading {title:"Station note".to_owned(),info:reason.clone(),level:4}
                        } else { p {class:"gs-empty","{reason}"} }
                    }},
                    Ok(None)=>rsx!{p {class:"gs-empty",role:"status","{NO_DETAILS}"}},
                    Err(reason)=>rsx!{p {class:"gs-empty",role:"status","{reason}"}},
                }}
            } else { p {class:"gs-empty",role:"status","Loading file details…"} }
        }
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
            assert_eq!(actual.source.as_deref(), Some(label));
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
