use super::*;
use crate::telemetry_dashboard::settings::settings_access::{Access, Known};
use std::path::Path;

/// The Client settings sections (layout_settings_tab).
const CLIENT_SECTIONS: [&str; 13] = [
    "account",
    "layout",
    "tools",
    "general",
    "map",
    "telemetry",
    "data",
    "history",
    "maintenance",
    "keyboard",
    "watch",
    "station",
    "about",
];

#[test]
fn every_app_local_setting_declares_a_level_and_every_client_section_has_one() {
    let mut seen = std::collections::BTreeSet::new();
    for row in LOCAL {
        assert!(row.id.starts_with(APP_PREFIX), "{}", row.id);
        assert!(seen.insert(row.id), "{} declared twice", row.id);
        assert!(
            !row.label.trim().is_empty() && !row.affects.trim().is_empty(),
            "{}",
            row.id
        );
    }
    for section in CLIENT_SECTIONS {
        let prefix = format!("{APP_PREFIX}{section}.");
        assert!(
            LOCAL.iter().any(|row| row.id.starts_with(&prefix)),
            "Client section {section} has no declared confirm level"
        );
    }
    // Display preferences apply at once; what others see asks first.
    let known = Known::Loading;
    assert_eq!(declared_in(&known, "app:general.theme").level, Level::None);
    assert_eq!(declared_in(&known, "app:map.layers").level, Level::None);
    assert_eq!(
        declared_in(&known, "app:account.device_name").level,
        Level::Required
    );
}

fn station_list() -> Access {
    crate::backend_contract::decode("settings-access/admin")
}

fn source_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            source_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every id the app asks about, as written at the call sites.
fn asked_ids() -> Vec<(String, String)> {
    let mut files = Vec::new();
    source_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut ids = Vec::new();
    for file in files {
        if file.ends_with("setting_confirm_tests.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        let calls = [
            "setting_confirm::ask(",
            "setting_confirm::confirmed_elsewhere(",
        ];
        let found = calls
            .iter()
            .flat_map(|call| text.match_indices(call).map(move |(at, _)| at + call.len()));
        for at in found.collect::<Vec<_>>() {
            let rest = &text[at..];
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('"') {
                let id = &rest[..rest.find('"').unwrap()];
                ids.push((id.to_owned(), file.display().to_string()));
            } else if let Some(rest) = rest.strip_prefix("&format!(\"") {
                // `&format!("parameter:{}", id)`: a station parameter.
                let id = &rest[..rest.find('"').unwrap()];
                ids.push((id.to_owned(), file.display().to_string()));
            } else {
                panic!("{}: pass the setting id as a literal", file.display());
            }
        }
    }
    ids
}

#[test]
fn every_setting_the_app_asks_about_is_declared() {
    let station = station_list();
    let asked = asked_ids();
    assert!(asked.len() >= 10, "call sites found: {asked:?}");
    for (id, file) in asked {
        if id.starts_with(APP_PREFIX) {
            assert!(
                LOCAL.iter().any(|row| row.id == id),
                "{file}: {id} is not in LOCAL"
            );
        } else if id.starts_with("parameter:") {
            assert!(
                station
                    .settings
                    .iter()
                    .any(|row| row.id.starts_with("parameter:")),
                "{file}: the station serves no parameters"
            );
        } else {
            assert!(
                station.settings.iter().any(|row| row.id == id),
                "{file}: {id} is not in the station's settings list"
            );
        }
    }
}

#[test]
fn every_station_setting_declares_a_level() {
    for row in station_list().settings {
        let level = row.confirm.as_deref();
        assert!(
            matches!(level, Some("required" | "none")),
            "{} has no confirm level",
            row.id
        );
        if level == Some("required") {
            assert!(!row.affects.trim().is_empty(), "{} affects nothing", row.id);
        }
    }
}

#[test]
fn the_station_audits_exactly_the_app_local_settings_that_ask_first() {
    // A required app-local setting posts its audit row; the station refuses
    // an `app:` id it does not list, so the two lists must match.
    let station = station_list().app_settings;
    let required: Vec<&str> = LOCAL
        .iter()
        .filter(|row| row.level == Level::Required)
        .map(|row| row.id)
        .collect();
    for id in &required {
        assert!(
            station.iter().any(|served| served == id),
            "{id} asks first but the station does not accept its audit row"
        );
    }
    for served in &station {
        assert!(
            required.contains(&served.as_str()),
            "the station audits {served}, which is not a required LOCAL row"
        );
    }
}

#[test]
fn the_station_declares_the_level_and_an_undeclared_setting_asks_first() {
    let access: Access = serde_json::from_value(serde_json::json!({"version":2,"settings":[
        {"id":"fill_source","section":"loadcells","label":"Fill cutoff loadcell","editable":true,"confirm":"required","affects":"Which loadcell ends the fill."},
        {"id":"quiet","section":"network","label":"Quiet","editable":true,"confirm":"none","affects":""},
        {"id":"old","section":"network","label":"Old station row","editable":true}
    ]}))
    .unwrap();
    let known = Known::Loaded(access);
    let fill = declared_in(&known, "fill_source");
    assert_eq!(fill.level, Level::Required);
    assert_eq!(fill.label, "Fill cutoff loadcell");
    assert_eq!(fill.affects, "Which loadcell ends the fill.");
    assert_eq!(declared_in(&known, "quiet").level, Level::None);
    let old = declared_in(&known, "old");
    assert_eq!(
        old.level,
        Level::Required,
        "an older station's row asks first"
    );
    assert!(!old.affects.is_empty());
    assert_eq!(declared_in(&known, "unknown").level, Level::Required);
    assert_eq!(
        declared_in(&Known::Loading, "fill_source").level,
        Level::Required
    );
}

fn shown() -> Shown {
    Shown {
        setting: "mcp_vref".into(),
        label: "DAQ ADC reference".into(),
        from: "2.200 V".into(),
        to: "2.400 V".into(),
        affects: "Every DAQ volt reading and the load-cell calibrations.".into(),
    }
}

#[test]
fn the_dialog_names_the_change_and_only_cancel_takes_the_keyboard() {
    fn app() -> Element {
        let armed = use_signal(|| false);
        rsx! { SettingConfirmDialog { shown: shown(), on_cancel: |_| {}, on_confirm: |_| {}, armed } }
    }
    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();
    let html = dioxus::ssr::render(&dom);
    for text in [
        "Change DAQ ADC reference?",
        "2.200 V",
        "2.400 V",
        "Every DAQ volt reading",
        "role=\"alertdialog\"",
        "logged on the station",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    // Cancel is the default (focused) button; the confirm button cannot take
    // focus, so Enter or Space cannot reach it.
    let tag = |marker: &str| -> (usize, String) {
        let at = html
            .find(marker)
            .unwrap_or_else(|| panic!("{marker}: {html}"));
        let start = html[..at].rfind("<button").expect("inside a button");
        let end = at + html[at..].find('>').unwrap();
        (start, html[start..end].to_string())
    };
    let (cancel, cancel_tag) = tag("data-setting-cancel");
    let (confirm, confirm_tag) = tag("data-testid=\"setting-confirm-button\"");
    assert!(cancel_tag.contains("autofocus"), "{cancel_tag}");
    assert!(confirm_tag.contains("tabindex=\"-1\""), "{confirm_tag}");
    assert!(!confirm_tag.contains("autofocus"), "{confirm_tag}");
    assert!(cancel < confirm, "Cancel comes first");
}

fn poll<F: std::future::Future>(future: std::pin::Pin<&mut F>) -> std::task::Poll<F::Output> {
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    future.poll(&mut context)
}

#[test]
fn ask_waits_for_the_answer_and_cancel_keeps_the_old_value() {
    fn app() -> Element {
        rsx! {}
    }
    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();
    dom.in_scope(ScopeId::ROOT, || {
        // Cancelled.
        let mut asked = std::pin::pin!(ask("fill_source", "50 kg", "1000 kg"));
        assert!(poll(asked.as_mut()).is_pending());
        let open = pending().expect("the dialog is open");
        assert_eq!((open.from.as_str(), open.to.as_str()), ("50 kg", "1000 kg"));
        answer(false);
        assert!(matches!(poll(asked.as_mut()), std::task::Poll::Ready(None)));
        assert!(pending().is_none());
        // Confirmed.
        let mut asked = std::pin::pin!(ask("fill_source", "50 kg", "1000 kg"));
        assert!(poll(asked.as_mut()).is_pending());
        answer(true);
        assert!(matches!(
            poll(asked.as_mut()),
            std::task::Poll::Ready(Some(_))
        ));
        // No dialog for a display preference or an unchanged value.
        let mut asked = std::pin::pin!(ask("app:general.theme", "Dark", "Light"));
        assert!(matches!(
            poll(asked.as_mut()),
            std::task::Poll::Ready(Some(_))
        ));
        let mut asked = std::pin::pin!(ask("fill_source", "50 kg", "50 kg"));
        assert!(matches!(
            poll(asked.as_mut()),
            std::task::Poll::Ready(Some(_))
        ));
        assert!(pending().is_none());
    });
}

#[test]
fn the_audit_row_is_sent_as_the_station_takes_it() {
    let fixture = crate::backend_contract::fixture("settings-access/confirmation");
    assert_eq!(fixture["path"], AUDIT_PATH);
    assert_eq!(fixture["method"], "POST");
    let keys: Vec<&str> = fixture["body"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["device", "from", "setting", "to"]);
    assert_eq!(fixture["status"], 204, "no body to read back");
}

fn phase_view(
    json: serde_json::Value,
) -> crate::telemetry_dashboard::mission_phase::MissionPhaseView {
    serde_json::from_value(json).unwrap()
}

/// A fill-target confirmation opened in Idle closes when a fill starts (it
/// answers Cancel, so nothing is saved), and a dropped link forgets the phase
/// so the save is back behind the Actions unlock.
#[tokio::test(flavor = "current_thread")]
async fn a_phase_change_cancels_an_open_fill_target_confirmation() {
    use crate::telemetry_dashboard::mission_phase::{
        MISSION_PHASE, SettingsGate, no_sequence_running, settings_gate,
        use_cancel_confirm_on_gate_change,
    };
    fn app() -> Element {
        use_cancel_confirm_on_gate_change("fill_targets");
        rsx! {}
    }
    let idle = phase_view(serde_json::json!({
        "phase": "idle", "label": "Idle", "detailed": "Idle", "since_ms": 1
    }));
    let fill = phase_view(serde_json::json!({
        "phase": "fill", "label": "Fill", "detailed": "Fill", "fill_activity": true, "since_ms": 2
    }));
    let mut dom = VirtualDom::new(app);
    dom.in_runtime(|| *MISSION_PHASE.write() = Some(idle.clone()));
    dom.rebuild_in_place();
    let settle = |dom: &mut VirtualDom| {
        let _ = futures_util::FutureExt::now_or_never(dom.wait_for_work());
        dom.render_immediate_to_vec();
    };
    settle(&mut dom);
    let reply = dom.in_scope(ScopeId::ROOT, || {
        let mut other = Box::pin(ask("gse_config", "a", "b"));
        assert!(poll(other.as_mut()).is_pending());
        // A newer question replaces it (as Cancel); this one is about fill targets.
        let mut asked = Box::pin(ask("fill_targets", "nitrous 8 kg", "nitrous 7.5 kg"));
        assert!(poll(asked.as_mut()).is_pending());
        // Cancelling another setting leaves it open.
        cancel_pending("gse_config");
        assert!(pending().is_some());
        asked
    });
    // The station reports a fill: the dialog closes as Cancel.
    dom.in_runtime(|| *MISSION_PHASE.write() = Some(fill.clone()));
    for _ in 0..20 {
        settle(&mut dom);
        if dom.in_runtime(pending).is_none() {
            break;
        }
        tokio::task::yield_now().await;
    }
    dom.in_scope(ScopeId::ROOT, || {
        assert!(pending().is_none(), "the dialog closed");
        let mut reply = reply;
        assert!(matches!(poll(reply.as_mut()), std::task::Poll::Ready(None)));
        assert_eq!(
            settings_gate(MISSION_PHASE.peek().as_ref()),
            SettingsGate::Running
        );
    });
    // A dropped websocket forgets the phase.
    dom.in_runtime(|| {
        *MISSION_PHASE.write() = Some(idle.clone());
        assert!(no_sequence_running(MISSION_PHASE.peek().as_ref()));
        crate::telemetry_dashboard::note_ws_connection_state(
            false,
            "ws://station/ws".into(),
            Some("closed".into()),
            1,
        );
        assert!(MISSION_PHASE.peek().is_none());
        assert_eq!(
            settings_gate(MISSION_PHASE.peek().as_ref()),
            SettingsGate::Unknown
        );
        assert!(!no_sequence_running(MISSION_PHASE.peek().as_ref()));
    });
}
