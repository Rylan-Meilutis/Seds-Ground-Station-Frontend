use super::*;

fn isolated(name: &str) -> bool {
    if std::env::var("GS_SETTINGS_MOUNT_CHILD").as_deref() == Ok(name) {
        std::fs::write(std::env::var("GS_SETTINGS_MOUNT_PROOF").unwrap(), name).unwrap();
        return false;
    }
    // Each test gets its own store. The tests start together on parallel
    // threads, and macOS clocks tick in microseconds, so a timestamp alone
    // gave two tests the same folder: one child then read the other's
    // settings and the first to finish deleted the folder under the other.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let turn = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "gs-settings-{}-{turn}-{unique}-{name}",
        std::process::id()
    ));
    assert!(!root.exists(), "isolated Settings folder already in use");
    std::fs::create_dir_all(&root).unwrap();
    let test_module = module_path!().split_once("::").unwrap().1;
    let proof = root.join("reached");
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &format!("{test_module}::{name}"),
            "--nocapture",
            "--test-threads=1",
        ])
        .env("GS_SETTINGS_MOUNT_CHILD", name)
        .env("GS_SETTINGS_MOUNT_PROOF", &proof)
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .spawn()
        .unwrap();
    let began = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if began.elapsed() > std::time::Duration::from_secs(30) {
            child.kill().unwrap();
            child.wait().unwrap();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let reached = std::fs::read_to_string(proof).ok();
    std::fs::remove_dir_all(root).unwrap();
    assert!(
        status.is_some_and(|status| status.success()),
        "isolated Settings test failed: {status:?}"
    );
    assert_eq!(
        reached.as_deref(),
        Some(name),
        "exact child test must execute"
    );
    true
}

#[test]
fn disconnected_native_settings_mounts_pin_preferences_without_dashboard_context() {
    if isolated("disconnected_native_settings_mounts_pin_preferences_without_dashboard_context") {
        return;
    }
    // The Connect route supplies no dashboard Card context. Mount the same
    // native Settings component directly, without a dashboard or WebView.
    let mut dom = VirtualDom::new(NativeSettingsPage);
    dom.in_scope(ScopeId::ROOT, || {
        super::settings_navigation::open_client_section("layout")
    });
    dom.rebuild_in_place();
    let html = dioxus::ssr::render(&dom);
    eprintln!("DISCONNECTED_NATIVE_SETTINGS_RENDER {html}");
    assert!(html.contains("Pin telemetry to the top bar"), "{html}");
    assert!(!html.contains("Encountered panic"), "{html}");
    // Disconnected Settings lists client preferences only.
    assert!(!html.contains("Settings scope"), "{html}");
    assert!(!html.contains("Ground Station settings"), "{html}");
    assert!(!html.contains("gs26-operating-mode"), "{html}");
}

fn existing_dashboard_pin_editor() -> Element {
    let cards = use_signal(custom_dashboard::load_cards);
    use_context_provider(|| cards);
    rsx! { custom_dashboard::HeaderPinSettings {} }
}

#[test]
fn saved_card_pin_edits_roundtrip_between_native_settings_and_dashboard() {
    if isolated("saved_card_pin_edits_roundtrip_between_native_settings_and_dashboard") {
        return;
    }
    let mut native = VirtualDom::new(NativeSettingsPage);
    let (key, mut expected) = native.in_scope(ScopeId::ROOT, || {
        let mut saved: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&custom_dashboard::load_cards()).unwrap())
                .unwrap();
        for card in saved.as_array_mut().unwrap() {
            card["pinned"] = false.into();
        }
        saved[0]["pinned"] = true.into();
        saved[0]["label"] = "Saved disconnected pin".into();
        let key = custom_dashboard::storage_key();
        persist::set_string(&key, &saved.to_string());
        persist::set_string(&format!("{key}_defaults_version"), "3");
        super::settings_navigation::open_client_section("layout");
        (key, saved)
    });
    native.rebuild_in_place();
    let html = dioxus::ssr::render(&native);
    assert!(html.contains("Saved disconnected pin"), "{html}");
    assert!(
        html.contains("Pin telemetry to the top bar (1/8)"),
        "{html}"
    );
    drop(native);

    // Existing dashboard pin controls must keep their current context and
    // actual persistence handler; a Settings-only fallback must not mask it.
    let mut dashboard = VirtualDom::new(existing_dashboard_pin_editor);
    let mutations = dashboard.rebuild_to_vec();
    let checkbox = mutations
        .edits
        .iter()
        .find_map(|edit| match edit {
            dioxus::core::Mutation::NewEventListener { name, id } if name == "change" => Some(*id),
            _ => None,
        })
        .expect("actual first card checkbox change handler");
    dioxus::html::set_event_converter(Box::new(dioxus::html::SerializedHtmlEventConverter));
    let data = dioxus::html::PlatformEventData::new(Box::new(
        dioxus::html::SerializedFormData::new("false".into(), Vec::new()),
    ));
    let event = Event::new(
        std::rc::Rc::new(data) as std::rc::Rc<dyn std::any::Any>,
        true,
    );
    dashboard.runtime().handle_event("change", event, checkbox);
    expected[0]["pinned"] = false.into();
    let persisted: serde_json::Value =
        serde_json::from_str(&persist::get_string(&key).unwrap()).unwrap();
    assert_eq!(persisted, expected);
    drop(dashboard);

    // Settings reopens at its root; go back to Layout, where the pins live.
    let mut reopened = VirtualDom::new(NativeSettingsPage);
    reopened.in_scope(ScopeId::ROOT, || {
        super::settings_navigation::open_client_section("layout")
    });
    reopened.rebuild_in_place();
    let html = dioxus::ssr::render(&reopened);
    assert!(html.contains("Saved disconnected pin"), "{html}");
    assert!(
        html.contains("Pin telemetry to the top bar (0/8)"),
        "{html}"
    );
    let persisted: serde_json::Value =
        serde_json::from_str(&persist::get_string(&key).unwrap()).unwrap();
    assert_eq!(persisted, expected);
}

#[test]
fn disconnected_settings_lists_station_and_about_and_keeps_chooser_in_station() {
    if isolated("disconnected_settings_lists_station_and_about_and_keeps_chooser_in_station") {
        return;
    }
    let render_section = |section: &str| {
        let mut dom = VirtualDom::new(NativeSettingsPage);
        dom.in_scope(ScopeId::ROOT, || {
            super::settings_navigation::open_client_section(section);
        });
        dom.rebuild_in_place();
        dioxus::ssr::render(&dom)
    };
    let root = render_section("");
    assert!(root.contains("data-settings-tab=\"about\""));
    assert!(root.contains("data-settings-tab=\"station\""));
    assert!(!root.contains(">Change station<"));
    let station = render_section("station");
    assert!(station.contains(">Station</h2>"));
    assert!(station.contains(">Change station</button>"));
    assert!(!station.contains("Settings scope"));
}

#[test]
fn away_from_a_station_settings_opens_on_the_client_list_even_with_a_kept_station_place() {
    if isolated(
        "away_from_a_station_settings_opens_on_the_client_list_even_with_a_kept_station_place",
    ) {
        return;
    }
    let mut dom = VirtualDom::new(NativeSettingsPage);
    dom.in_scope(ScopeId::ROOT, || {
        // "Reopen Settings where I left off" kept a Ground Station page.
        super::settings_navigation::set_reopen_where_left(true);
        super::settings_navigation::select_scope("station");
        super::settings_navigation::select_section(
            super::settings_navigation::StationSection::Safety,
        );
    });
    dom.rebuild_in_place();
    let html = dioxus::ssr::render(&dom);
    // The Client list, titled for its side: no choice page, no Back, no
    // operating mode (there is no station to report one).
    assert!(html.contains(">Client settings</h1>"), "{html}");
    assert!(html.contains("data-settings-tab=\"general\""), "{html}");
    assert!(!html.contains("Settings scope"), "{html}");
    assert!(!html.contains("data-settings-back=\"\""), "{html}");
    assert!(!html.contains("gs26-operating-mode"), "{html}");
    dom.in_scope(ScopeId::ROOT, || {
        // The kept Ground Station place is dropped, so Back acts on Client.
        assert_eq!(&*super::settings_navigation::SCOPE.peek(), "client");
        assert!(!*super::settings_navigation::SECTION_OPEN.peek());
        super::settings_navigation::set_reopen_where_left(false);
    });
    if let Some(folder) = std::env::var_os("GS_SETTINGS_ROOT_FIXTURE") {
        let page = format!(
            "<!doctype html><html lang=en><head><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>Settings</title></head><body style='margin:0;background:#0f172a;color:#e5edf7;font-family:system-ui,sans-serif'>{html}</body></html>"
        );
        std::fs::write(
            std::path::Path::new(&folder).join("disconnected-root.html"),
            page,
        )
        .unwrap();
    }
}
