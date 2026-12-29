const ACTIVATION_GESTURE_GUARD: &str = include_str!("../static/activation_gesture_guard.js");

const _CONNECTION_TIMEOUT_MS: u64 = 8000;
const _BODY_TRANSFER_TIMEOUT_MS: u64 = 10000;
const _WS_TIMEOUT_MS: u64 = 4500;
pub(crate) const APP_DISPLAY_NAME: &str = "UBSEDS GS";

use crate::auth::{self, SessionStatus as AuthSessionStatus};
pub(crate) mod session_view;
use crate::telemetry_dashboard::layout::ThemeConfig;
use dioxus::prelude::*;
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
use dioxus_desktop::use_window;
use dioxus_router::{Routable, Router, use_navigator};
use session_view::{Change, SessionView};

#[allow(unused_imports)]
use crate::telemetry_dashboard::{self, UrlConfig};

#[cfg(any(target_arch = "wasm32", not(target_os = "linux")))]
const INLINE_MAPLIBRE_CSS: &str = include_str!("../static/vendor/maplibre-gl/maplibre-gl.css");
#[cfg(any(target_arch = "wasm32", not(target_os = "linux")))]
const INLINE_MAPLIBRE_JS: &str = include_str!("../static/vendor/maplibre-gl/maplibre-gl.js");
#[cfg(any(target_arch = "wasm32", not(target_os = "linux")))]
const INLINE_GROUND_MAP_JS: &str = crate::ground_map_js::GROUND_MAP_JS;

// -------------------------
// Native-only keep-awake shims (mobile)
// -------------------------
#[cfg(not(target_arch = "wasm32"))]
mod keep_awake {
    #[cfg(target_os = "ios")]
    mod ios {
        use std::os::raw::c_int;

        unsafe extern "C" {
            fn gs26_set_idle_timer_disabled(disabled: c_int);
        }

        /// Toggles the iOS idle-timer suppression used while the app is active.
        pub fn set_enabled(enabled: bool) {
            // iOS API is "idle timer disabled", so enabled=true -> disabled=1
            unsafe { gs26_set_idle_timer_disabled(if enabled { 1 } else { 0 }) };
        }
    }

    #[cfg(target_os = "android")]
    mod android {
        /// Forwards the keep-awake request into the Android glue code.
        pub fn set_enabled(enabled: bool) {
            crate::telemetry_dashboard::gps_android::set_keep_screen_on(enabled);
        }
    }

    /// Enables or disables keep-awake on native platforms that support it.
    pub fn set_enabled(enabled: bool) {
        #[cfg(target_os = "ios")]
        ios::set_enabled(enabled);

        #[cfg(target_os = "android")]
        android::set_enabled(enabled);

        // Other native targets: no-op
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            let _ = enabled;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Returns whether every HTTP probe and the WebSocket handshake succeeded.
fn all_tests_passed(checks: &[RouteCheck], ws_probe: &WsProbeStatus) -> bool {
    let routes_ok = checks.iter().all(|c| c.ok);
    let ws_ok = ws_probe.ok;
    routes_ok && ws_ok
}

/// The left-edge back swipe of the phone apps (assets/browser/edge_swipe.js).
#[cfg(any(target_os = "ios", target_os = "android"))]
const EDGE_SWIPE_JS: &str = include_str!("../assets/browser/edge_swipe.js");

// App shell styling, injected web assets, and shared route-card helpers.
include!("app_shell.rs");

#[derive(Clone, Routable, PartialEq)]
pub enum Route {
    #[route("/")]
    Root {},

    #[route("/dashboard")]
    Dashboard {},

    #[route("/login")]
    Login {},

    #[cfg(not(target_arch = "wasm32"))]
    #[route("/connect")]
    Connect {},

    #[route("/preview")]
    Preview {},

    #[route("/version")]
    Version {},

    #[cfg(not(target_arch = "wasm32"))]
    #[route("/settings")]
    Settings {},
}

#[cfg(target_arch = "wasm32")]
/// Redirects the web build's root route to the dashboard entrypoint.
fn connect_route() -> Route {
    Route::Root {}
}

#[cfg(not(target_arch = "wasm32"))]
/// Returns the native-only connection setup route.
fn connect_route() -> Route {
    Route::Connect {}
}

// Native connection setup helpers and backend route probes.
include!("app_connection.rs");

// -------------------------
// App
// -------------------------
/// Logged when the root component first renders (scripts/android_launch_smoke.py).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const APP_RENDERED_LOG_LINE: &str = "[startup] app rendered";

#[component]
/// Top-level app component that installs global CSS and mounts the router.
pub fn App() -> Element {
    // Shows a notice if this app's code stops; it never sends anything.
    crate::app_stopped::use_app_stopped_notice();
    #[cfg(target_os = "ios")]
    crate::startup_diagnostics::mark(crate::startup_diagnostics::Stage::AppRendered);
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Once per document; the Android launch smoke test waits for this line.
        use_hook(|| crate::debug_log::append(APP_RENDERED_LOG_LINE));
        // App mounts once per document: after a recovery reload, helpers from
        // the old page and latches from the old virtual dom start over.
        use_hook(crate::webview_recovery::reset_document_scoped_state);
        crate::webview_recovery::use_webview_recovery();
        crate::app_visibility::use_app_visibility();
        crate::native_assets::use_station_assets();
        keep_awake::set_enabled(true);
    }
    // Phones: a swipe from the left edge goes back, like the system Back
    // (docs/edge-swipe-back.md). Once per document.
    #[cfg(any(target_os = "ios", target_os = "android"))]
    use_hook(|| {
        let _ = document::eval(EDGE_SWIPE_JS);
    });
    #[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
    {
        let window = use_window();
        use_effect(move || {
            window.set_title(APP_DISPLAY_NAME);
        });
        // Remembers the window's size and place for the next launch.
        crate::window_state::use_window_state_saver();
    }
    let theme = shell_theme();
    {
        let theme = theme.clone();
        use_effect(move || {
            telemetry_dashboard::apply_window_theme(&theme);
        });
    }
    // Watch companion: activate the watch session at launch and keep the
    // watch told what the phone is doing before any dashboard is mounted.
    telemetry_dashboard::use_watch_status_publisher();
    use_opened_file_navigation();

    #[cfg(target_arch = "wasm32")]
    {
        use_effect(move || {
            ensure_document_inline_script(
                "gs26-activation-gesture-guard",
                ACTIVATION_GESTURE_GUARD,
            );
            ensure_document_inline_style("gs26-design-system-css", DESIGN_SYSTEM_CSS);
            ensure_document_inline_style("gs26-global-css", GLOBAL_CSS);
            ensure_document_inline_style("gs26-maplibre-css", INLINE_MAPLIBRE_CSS);
            ensure_document_inline_script("gs26-maplibre-js", INLINE_MAPLIBRE_JS);
            ensure_document_inline_script("gs26-ground-map-js", INLINE_GROUND_MAP_JS);
            ensure_document_inline_script(
                "gs26-station-discovery-js",
                include_str!("../static/station_discovery.js"),
            );
        });
    }

    #[cfg(all(
        not(target_arch = "wasm32"),
        any(target_os = "macos", target_os = "linux", target_os = "windows")
    ))]
    let keys = rsx! {crate::desktop_shortcuts::DesktopKeys{}};
    #[cfg(not(all(
        not(target_arch = "wasm32"),
        any(target_os = "macos", target_os = "linux", target_os = "windows")
    )))]
    let keys = rsx! {};
    rsx! { AppContent {} {keys} }
}

/// A replay file opened from another app (`crate::opened_file`) lands in the
/// offline replay view, which takes it from there.
fn use_opened_file_navigation() {
    crate::opened_file::use_opened_file_listener();
    let handled = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(0u64)));
    use_effect(move || {
        let revision = crate::opened_file::OPENED_FILE_REVISION();
        let Some(router) = dioxus_router::root_router() else {
            return;
        };
        if revision == 0 || handled.get() == revision {
            return;
        }
        handled.set(revision);
        if !matches!(router.current::<Route>(), Route::Preview {}) {
            router.push(Route::Preview {});
        }
    });
}

/// Cold start with an opened file: the root redirect goes to the replay view.
/// (Unit tests offer files concurrently with headless route tests.)
#[cfg(not(target_arch = "wasm32"))]
fn opened_file_waiting() -> bool {
    !cfg!(test) && crate::opened_file::has_pending()
}

#[component]
/// Router and document assets beneath the platform setup in `App`. Headless
/// tests mount this directly because `App` needs a real desktop context.
fn AppContent() -> Element {
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "linux")))]
    let document_assets: Element = rsx! {
        document::Script { "{ACTIVATION_GESTURE_GUARD}" }
        document::Style { "{DESIGN_SYSTEM_CSS}" }
        document::Style { "{GLOBAL_CSS}" }
        document::Style { "{INLINE_MAPLIBRE_CSS}" }
        document::Script { "{INLINE_MAPLIBRE_JS}" }
        document::Script { "{INLINE_GROUND_MAP_JS}" }
    };
    #[cfg(target_os = "linux")]
    let document_assets: Element = rsx! {
        document::Script { "{ACTIVATION_GESTURE_GUARD}" }
        document::Style { "{DESIGN_SYSTEM_CSS}" }
        document::Style { "{GLOBAL_CSS}" }
    };
    #[cfg(target_arch = "wasm32")]
    let document_assets: Element = rsx! { Fragment {} };

    rsx! {
        Meta { name: "viewport", content: "width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no" }
        {document_assets}

        div {
            style: "min-height: var(--gs26-app-height); width: 100%; background: var(--gs26-app-background); color: var(--gs26-app-text);",
            Router::<Route> {}
        }
    }
}

#[component]
/// Root route that redirects native builds to either connect or dashboard.
pub fn Root() -> Element {
    #[cfg(target_arch = "wasm32")]
    {
        return rsx! { Dashboard {} };
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let nav = use_navigator();

        use_effect(move || {
            let _ = nav.replace(route_for_configured_connection());
        });

        rsx! { div {} }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn route_for_configured_connection() -> Route {
    if opened_file_waiting() {
        Route::Preview {}
    } else if UrlConfig::_stored_base_url().is_some() {
        Route::Dashboard {}
    } else {
        connect_route()
    }
}

#[cfg(target_arch = "wasm32")]
fn route_for_configured_connection() -> Route {
    Route::Root {}
}

#[component]
/// One form for the required gate and voluntary sign-in from the dashboard.
pub(crate) fn SignInForm(back_route: Option<Route>) -> Element {
    let view = use_context::<SessionView>();
    let theme = shell_theme();
    let nav = use_navigator();
    let base = UrlConfig::base_http();
    let skip_tls = UrlConfig::_skip_tls_verify();
    let stored_username = auth::current_session()
        .and_then(|session| session.session.username)
        .unwrap_or_default();
    let mut username = use_signal(|| stored_username);
    let mut password = use_signal(String::new);
    let mut status = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut submit_login = move || {
        let base = UrlConfig::base_http();
        if base.trim().is_empty() {
            status.set("Configure the station address first.".to_string());
            return;
        }
        let username_value = username();
        let password_value = password();
        if username_value.trim().is_empty() || password_value.is_empty() {
            status.set("Enter both username and password.".to_string());
            return;
        }
        if busy() {
            return;
        }
        busy.set(true);
        status.set("Signing in...".to_string());
        spawn(async move {
            match auth::login(
                &base,
                skip_tls,
                username_value.trim(),
                &password_value,
                true,
            )
            .await
            {
                Ok(_) if UrlConfig::base_http() == base => {
                    busy.set(false);
                    password.set(String::new());
                    status.set(String::new());
                    view.accept(auth::current_status(), Change::SignIn);
                }
                Ok(_) => {
                    busy.set(false);
                    password.set(String::new());
                    status.set("The station changed. Sign in again.".to_string());
                }
                Err(err) => {
                    busy.set(false);
                    status.set(err);
                }
            }
        });
    };

    rsx! {
        form {
            class: "gs-fit gs26-sign-in",
            style: "display:grid; min-width:0; gap:var(--gs-space-3);",
                    onsubmit: move |evt| {
                        evt.prevent_default();
                        submit_login();
                    },
                    if base.trim().is_empty() {
                        div {
                            style: shell_warning_style(&theme),
                            "Configure the station address before logging in."
                        }
                    }

                    div {class:"gs-form-row", label { r#for: "gs26-login-username", "Username" }
                    input {
                        id: "gs26-login-username",
                        name: "username",
                        autocomplete: "username",
                        autocapitalize: "none",
                        spellcheck: "false",
                        style: shell_input_style(&theme, false),
                        placeholder: "Username",
                        value: "{username()}",
                        oninput: move |evt| username.set(evt.value()),
                    }

                    }
                    div {class:"gs-form-row", label { r#for: "gs26-login-password", "Password" }
                    input {
                        id: "gs26-login-password",
                        name: "password",
                        autocomplete: "current-password",
                        style: shell_input_style(&theme, false),
                        r#type: "password",
                        placeholder: "Password",
                        value: "{password()}",
                        oninput: move |evt| password.set(evt.value()),
                    }
                    }

                    if !status().is_empty() {
                        div {
                            class:"gs-notice", role:"status",
                            "{status()}"
                        }
                    }

                    div { class:"gs-btn-row",
                    if let Some(back_route) = back_route.clone() {
                        button {
                            class: "gs-btn",
                            r#type: "button",
                            onclick: move |_| {
                                let _ = nav.replace(back_route.clone());
                            },
                            "Back"
                        }
                    }

                    button {
                        r#type: "submit",
                        class: "gs-btn gs-btn--primary",
                        disabled: busy() || base.trim().is_empty(),
                        if busy() { "Signing in…" } else { "Sign in" }
                    }
                }
        }
    }
}

#[component]
fn ConnectionFailedCard(message: String, on_retry: EventHandler<()>) -> Element {
    let theme = shell_theme();
    let nav = use_navigator();
    let explore_button = rsx! {
        button {
            style: shell_button_alt_style(&theme),
            onclick: move |_| { let _ = nav.replace(Route::Preview {}); },
            "Explore offline"
        }
    };
    let replay_status = use_signal(String::new);
    let (on_dragover, on_drop) = replay_drop_target(replay_status);
    rsx! {
        div {
            class: "gs26-connection-failure",
            style: shell_page_style(&theme),
            ondragover: on_dragover,
            ondrop: on_drop,
            style { {include_str!("connection_failure.css")} }
            div {
                class: "gs26-connection-failure-card",
                style: format!("{} padding:clamp(18px, 4vw, 24px);", shell_card_style(&theme, "100%")),
                h1 { style: "margin:0 0 10px 0; font-size:22px;", "Failed to Connect" }
                p { style: "margin:0 0 12px 0; color:{theme.text_muted};", "The Ground Station could not be reached. Check the backend address and your network connection, then retry." }
                crate::telemetry_dashboard::RememberedDetails {
                    section_id: "connection_failure.details",
                    class: "gs26-connection-failure-details",
                    summary: rsx! { "Connection details" },
                    pre { "{message}" }
                }
                div { style: "display:flex; gap:12px; justify-content:flex-end; flex-wrap:wrap;",
                    button {
                        style: shell_button_style(&theme),
                        onclick: move |_| {
                            let _ = nav.replace(connect_route());
                        },
                        "Back to Connect"
                    }
                    {explore_button}
                    button {
                        style: shell_button_alt_style(&theme),
                        onclick: move |_| {
                            on_retry.call(());
                        },
                        "Retry"
                    }
                }
                div { class: "gs26-connection-failure-replay", style: "margin-top:12px; display:flex; flex-direction:column; gap:8px;",
                    p { style: "margin:0; font-size:13px; color:{theme.text_muted};", "Or watch a recording on this device, with no station:" }
                    OpenReplayFile { status: replay_status }
                }
            }
        }
    }
}

#[component]
pub fn Login() -> Element {
    let nav = use_navigator();
    // Old links must check the station's current guest policy first.
    use_effect(move || {
        #[cfg(not(target_arch = "wasm32"))]
        if UrlConfig::_stored_base_url().is_none() {
            let _ = nav.replace(connect_route());
            return;
        }
        session_view::request_account();
        let _ = nav.replace(Route::Dashboard {});
    });
    rsx! {}
}

// Native connection setup page.
include!("app_connect_page.rs");
include!("app_replay_launch.rs");

#[cfg(not(target_arch = "wasm32"))]
#[component]
pub fn Settings() -> Element {
    let theme = shell_theme();

    rsx! {
        div { class: "gs26-settings-overlay",
            style: format!(
                "min-height:var(--gs26-app-height); height:var(--gs26-app-height); overflow:hidden; display:flex; align-items:center; justify-content:center; padding:24px 16px; background:{}; color:{}; font-family:var(--gs-font);",
                theme.app_background, theme.text_primary
            ),
            div { class: "gs26-settings-dialog",
                style: format!(
                    "{} display:flex; flex-direction:column; width:min(980px, 94vw); height:min(900px, calc(var(--gs26-app-height) - 48px)); max-height:min(900px, calc(var(--gs26-app-height) - 48px)); overflow:hidden;",
                    shell_card_style(&theme, "min(980px, 94vw)")
                ),
                // Settings draws its own header (Back, path, Close) inside
                // the scrolling area, where it stays on top.
                div {
                    style: format!("--gs26-settings-header-bg:{}; flex:1 1 auto; min-height:0; overflow:auto; padding-right:4px;", theme.panel_background),
                    crate::telemetry_dashboard::NativeSettingsPage {}
                }
            }
        }
    }
}

#[component]
pub fn Version() -> Element {
    let theme = shell_theme();
    let nav = use_navigator();
    let can_go_back = nav.can_go_back();
    let back_action = move |_| {
        if can_go_back {
            nav.go_back();
        } else {
            let _ = nav.replace(route_for_configured_connection());
        }
    };

    rsx! {
        div {
            style: format!(
                "position:fixed; inset:0; overflow-y:auto; overflow-x:hidden; display:flex; align-items:flex-start; justify-content:center; padding:24px 16px; background:{}; color:{}; font-family:var(--gs-font); overscroll-behavior:contain; -webkit-overflow-scrolling:touch;",
                theme.app_background,
                theme.text_primary
            ),
            div {
                style: shell_card_style(&theme, "min(900px, 100%)"),
                div {
                    style: "display:flex; align-items:flex-start; justify-content:space-between; gap:12px; margin-bottom:12px; flex-wrap:wrap;",
                    h1 { style: "margin:0; font-size:20px;", {auth::station_app_name()} }
                    button {
                        style: shell_button_style(&theme),
                        onclick: back_action,
                        "Back"
                    }
                }
                crate::telemetry_dashboard::version_page::VersionTab { theme: theme.clone() }
            }
        }
    }
}

#[component]
pub fn Dashboard() -> Element {
    // The local station (demo, replay file) is dropped when /preview
    // unmounts: a station's dashboard never runs beside one or through it.
    #[cfg(debug_assertions)]
    use_effect(|| {
        debug_assert!(
            !telemetry_dashboard::station_link::is_local(),
            "local station selected on the dashboard route"
        );
        debug_assert_eq!(
            telemetry_dashboard::local_station::live_sessions(),
            0,
            "local session alive on the dashboard route"
        );
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        let nav = use_navigator();
        if UrlConfig::_stored_base_url().is_none() {
            let theme = shell_theme();
            return rsx! {
                div {
                    style: format!(
                        "height:var(--gs26-app-height); display:flex; align-items:center; justify-content:center; background:{}; color:{}; font-family:var(--gs-font);",
                        theme.app_background,
                        theme.text_primary
                    ),
                    div {
                        style: shell_card_style(&theme, "min(560px, 92vw)"),
                        h1 { style: "margin:0 0 12px 0; font-size:18px;", "Not connected" }
                        p { style: "margin:0 0 16px 0; color:{theme.text_muted};", "Please configure the station address on the Connect screen." }
                        button {
                            style: shell_button_style(&theme),
                            onclick: move |_| {
                                let _ = nav.replace(connect_route());
                            },
                            "Back to Connect"
                        }
                    }
                }
            };
        }
    }

    let base = UrlConfig::base_http();
    auth::init_from_storage(&base);
    let nav = use_navigator();
    let mut auth_state = use_signal(|| None::<Result<AuthSessionStatus, String>>);
    let view = session_view::use_session_view(auth_state);
    // Some station grants are top-level session fields. Their changes must
    // update the workspace even when the username and role list stay equal.
    let page_access = use_memo(move || {
        auth_state
            .read()
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .map(auth::PageAccess::from_session)
            .unwrap_or_default()
    });
    use_context_provider(move || page_access);
    // The station and an explicit retry are the only initial-read triggers.
    // The result must never start its own competing request or recovery.
    let mut retry = use_signal(|| 0u64);
    let mut attempt = use_signal(|| 0u64);
    use_effect(use_reactive((&base,), move |(base,)| {
        let _ = retry();
        let current = attempt.peek().wrapping_add(1);
        attempt.set(current);
        auth_state.set(None);
        // For `base` itself, without reading the live address signal: a read
        // here would subscribe this effect to it, and the dashboard re-saves
        // a stored address when it mounts (same value). That write restarted
        // this check and unmounted the dashboard, over and over ("Checking
        // session..." with a stored address: every native launch, and a web
        // tab opened after the address was saved).
        let skip_tls = UrlConfig::skip_tls_verify_for_base(&base);
        let mut check = match auth::SessionCheck::start(&base) {
            Ok(check) => check,
            Err(error) => {
                auth_state.set(Some(Err(error)));
                return;
            }
        };
        spawn(async move {
            let result = check.read(skip_tls).await;
            let pending = || *attempt.peek() == current && auth_state.peek().is_none();
            let selected = || pending() && UrlConfig::base_http() == base;
            if !selected() {
                return;
            }
            #[cfg(not(target_arch = "wasm32"))]
            let result = if result.is_err() && check.is_current() {
                recover_paired_station(&mut check, skip_tls, selected)
                    .await
                    .map(Ok)
                    .unwrap_or(result)
            } else {
                result
            };
            if !pending() || (result.is_err() && UrlConfig::base_http() != base) {
                return;
            }
            if !check.is_current() {
                // A competing login attempt can end without publishing a
                // session. Recheck only if this screen is still waiting.
                if selected() {
                    let next = retry.peek().wrapping_add(1);
                    retry.set(next);
                }
                return;
            }
            if check.lost_login() {
                view.note_expiry();
            }
            match result {
                Ok(status) => view.accept(status, Change::Initial),
                Err(error) => auth_state.set(Some(Err(error))),
            }
        });
    }));

    // Tell the watch what this screen is doing (the dashboard's own
    // publisher takes over once it mounts).
    use_effect(move || {
        let base = UrlConfig::base_http();
        let phase = match auth_state.read().as_ref() {
            None => telemetry_dashboard::WatchPhonePhase::Connecting { base },
            Some(Ok(status)) if status.permissions.view_data => {
                telemetry_dashboard::WatchPhonePhase::Connecting { base }
            }
            Some(Ok(_)) => telemetry_dashboard::WatchPhonePhase::SignInRequired { base },
            Some(Err(_)) => telemetry_dashboard::WatchPhonePhase::Unreachable { base },
        };
        telemetry_dashboard::set_watch_phone_phase(phase);
    });
    use_drop(|| {
        telemetry_dashboard::set_watch_phone_phase(
            telemetry_dashboard::WatchPhonePhase::ChoosingStation,
        )
    });

    // Keep local pane state while grants change, but never carry it to another station.
    let content = match auth_state.read().as_ref() {
        None => rsx! {
            div { style: format!("height:var(--gs26-app-height); display:flex; align-items:center; justify-content:center; background:{}; color:{}; font-family:var(--gs-font);", shell_theme().app_background, shell_theme().text_primary),
                div {
                    style: format!("padding:20px; border:1px solid {}; border-radius:16px; background:{}; width:min(560px, calc(100% - 32px)); min-width:0; box-sizing:border-box; overflow-wrap:anywhere;", shell_theme().border_strong, shell_theme().panel_background),
                    h1 { style: "margin:0 0 10px 0; font-size:22px;", "Checking session..." }
                    p { style: format!("margin:0 0 16px 0; color:{};", shell_theme().text_muted), "Contacting the station…" }
                    div { style: "display:flex; gap:12px; justify-content:flex-end; flex-wrap:wrap;",
                        button {
                            style: shell_button_style(&shell_theme()),
                            onclick: move |_| {
                                let _ = nav.replace(connect_route());
                            },
                            "Cancel"
                        }
                    }
                }
            }
        },
        Some(Ok(status)) if status.permissions.view_data => {
            rsx! { crate::telemetry_dashboard::TelemetryDashboard {key:"{base}"} }
        }
        Some(Ok(_)) => {
            let theme = shell_theme();
            #[cfg(target_arch = "wasm32")]
            let back = connect_route();
            #[cfg(not(target_arch = "wasm32"))]
            let back = if telemetry_dashboard::dashboard_has_prior_backend_connection() {
                Route::Dashboard {}
            } else {
                connect_route()
            };
            rsx! {
                div { style: shell_page_style(&theme),
                    div { style: shell_card_style(&theme, "min(560px, 92vw)"),
                        h1 {style:"margin:0 0 16px; font-size:var(--gs-text-lg);", "Sign in required"}
                        if (view.expired)() {
                            p {class:"gs-notice gs-notice--warn", role:"status","Signed out — sign in again"}
                        }
                        SignInForm {back_route:Some(back)}
                    }
                }
            }
        }
        Some(Err(err)) => rsx! {
            ConnectionFailedCard {
                message: format_session_load_error(err),
                on_retry: move |_| {
                    let next = retry.peek().wrapping_add(1);
                    retry.set(next);
                },
            }
        },
    };
    let station_name = auth::station_app_name();
    rsx! { document::Title { "{station_name}" } {content} }
}

#[component]
fn Preview() -> Element {
    let nav = use_navigator();
    // A flight plan's bundle from the dashboard opens on the replay page and
    // Exit returns to the dashboard.
    let pending = use_hook(telemetry_dashboard::offline_preview::take_pending_bundle);
    let from_dashboard = pending.is_some();
    rsx! {
        telemetry_dashboard::offline_preview::OfflinePreview {
            theme: shell_theme(),
            page: from_dashboard.then(|| "replay".to_string()),
            bundle: pending,
            exit_label: if from_dashboard { "Exit".to_string() } else { replay_exit_label().to_string() },
            on_exit: move |_| {
                let _ = if from_dashboard { nav.replace(Route::Dashboard {}) } else { nav.replace(connect_route()) };
            },
        }
    }
}

#[cfg(all(test, target_os = "linux", not(target_arch = "wasm32")))]
#[path = "connect_settings_transition_tests.rs"]
mod connect_settings_transition_tests;

#[cfg(all(test, target_os = "linux", not(target_arch = "wasm32")))]
#[path = "native_settings_route_mount_tests.rs"]
mod native_settings_route_mount_tests;

#[cfg(all(test, target_os = "linux", not(target_arch = "wasm32")))]
#[path = "native_dashboard_session_check_tests.rs"]
mod native_dashboard_session_check_tests;
