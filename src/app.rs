const ACTIVATION_GESTURE_GUARD: &str = include_str!("../static/activation_gesture_guard.js");

const _CONNECTION_TIMEOUT_MS: u64 = 8000;
const _BODY_TRANSFER_TIMEOUT_MS: u64 = 10000;
const _WS_TIMEOUT_MS: u64 = 4500;
pub(crate) const APP_DISPLAY_NAME: &str = "UBSEDS GS";

use crate::auth::{self, SessionStatus as AuthSessionStatus};
use crate::telemetry_dashboard::layout::ThemeConfig;
use dioxus::prelude::*;
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
use dioxus_desktop::use_window;
use dioxus_router::{Routable, Router, use_navigator};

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

#[cfg(target_arch = "wasm32")]
/// Returns the authenticated landing route for the web build.
fn authenticated_route() -> Route {
    Route::Root {}
}

#[cfg(not(target_arch = "wasm32"))]
/// Returns the authenticated landing route for native builds.
fn authenticated_route() -> Route {
    Route::Dashboard {}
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
    #[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
    {
        let window = use_window();
        use_effect(move || {
            window.set_title(APP_DISPLAY_NAME);
        });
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
/// Shared login card used by both the full login page and the overlay flow.
fn LoginCard(
    title: String,
    subtitle: String,
    back_route: Option<Route>,
    on_success_route: Route,
    #[props(default = false)] overlay_mode: bool,
) -> Element {
    let theme = shell_theme();
    let nav = use_navigator();
    let base = UrlConfig::base_http();
    auth::init_from_storage(&base);
    let effect_base = base.clone();
    let skip_tls = UrlConfig::_skip_tls_verify();
    let sign_in_route = on_success_route.clone();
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
        let success_route = sign_in_route.clone();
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
                Ok(_) => {
                    telemetry_dashboard::reconnect_and_reseed_after_auth_change();
                    busy.set(false);
                    status.set(String::new());
                    let _ = nav.replace(success_route);
                }
                Err(err) => {
                    busy.set(false);
                    status.set(err);
                }
            }
        });
    };

    use_effect({
        let effect_base = effect_base.clone();
        move || {
            auth::init_from_storage(&effect_base);
        }
    });

    rsx! {
        div {
            style: if overlay_mode {
                format!(
                    "width:min(560px, 92vw); color:{}; font-family:var(--gs-font);",
                    theme.text_primary
                )
            } else {
                shell_page_style(&theme)
            },
            div {
                style: shell_card_style(&theme, "min(560px, 92vw)"),
                h1 { style: "margin:0 0 10px 0; font-size:22px;", "{title}" }
                p { style: "margin:0 0 16px 0; color:{theme.text_muted};", "{subtitle}" }
                form {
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

                    label { r#for: "gs26-login-username", style: "display:block; margin-bottom:8px; font-size:13px; color:{theme.text_muted};", "Username" }
                    input {
                        id: "gs26-login-username",
                        name: "username",
                        autocomplete: "username",
                        autocapitalize: "none",
                        spellcheck: "false",
                        style: shell_input_style(&theme, true),
                        placeholder: "Username",
                        value: "{username()}",
                        oninput: move |evt| username.set(evt.value()),
                    }

                    label { r#for: "gs26-login-password", style: "display:block; margin-bottom:8px; font-size:13px; color:{theme.text_muted};", "Password" }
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

                    if !status().is_empty() {
                        div {
                            style: shell_notice_style(&theme),
                            "{status()}"
                        }
                    }

                    div { style: "display:flex; gap:12px; margin-top:16px; justify-content:flex-end; flex-wrap:wrap;",
                    if let Some(back_route) = back_route.clone() {
                        button {
                            style: shell_button_alt_style(&theme),
                            r#type: "button",
                            onclick: move |_| {
                                let _ = nav.replace(back_route.clone());
                            },
                            "Back"
                        }
                    }

                    button {
                        r#type: "submit",
                        style: shell_button_style(&theme),
                        disabled: busy() || base.trim().is_empty(),
                        if busy() { "Signing In..." } else { "Sign In" }
                    }
                }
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
fn LoginOverlay(
    title: String,
    subtitle: String,
    back_route: Option<Route>,
    on_success_route: Route,
) -> Element {
    // Sign-in is a standalone page. Mounting the live dashboard behind it let
    // dashboard bars and modals (many with z-index far above this card) show
    // through and stay interactive, and ran the dashboard without a session.
    rsx! {
        LoginCard {
            title: title.clone(),
            subtitle: subtitle.clone(),
            back_route: back_route.clone(),
            on_success_route: on_success_route.clone(),
        }
    }
}

#[component]
pub fn Login() -> Element {
    #[cfg(not(target_arch = "wasm32"))]
    if UrlConfig::_stored_base_url().is_none() {
        let nav = use_navigator();
        use_effect(move || {
            let _ = nav.replace(connect_route());
        });
        return rsx! {
            div {
                style: format!(
                    "height:var(--gs26-app-height); display:flex; align-items:center; justify-content:center; background:{}; color:{}; font-family:var(--gs-font);",
                    shell_theme().app_background,
                    shell_theme().text_primary
                ),
                div {
                    style: shell_card_style(&shell_theme(), "min(520px, 92vw)"),
                    h1 { style: "margin:0 0 10px 0; font-size:20px;", "Connect First" }
                    p { style: "margin:0 0 16px 0; color:{shell_theme().text_muted};", "Configure and connect to a station before signing in." }
                    button {
                        style: shell_button_style(&shell_theme()),
                        onclick: move |_| {
                            let _ = nav.replace(connect_route());
                        },
                        "Open Connect"
                    }
                }
            }
        };
    }

    #[cfg(target_arch = "wasm32")]
    let show_live_dashboard = false;
    #[cfg(not(target_arch = "wasm32"))]
    let show_live_dashboard = telemetry_dashboard::dashboard_has_prior_backend_connection();
    if show_live_dashboard {
        rsx! {
            LoginOverlay {
                title: "Sign In".to_string(),
                subtitle: "Sign in to this station to view protected data or send commands.".to_string(),
                back_route: Some(Route::Dashboard {}),
                on_success_route: authenticated_route(),
            }
        }
    } else {
        rsx! {
            LoginCard {
                title: "Sign In".to_string(),
                subtitle: "Sign in to this station to view protected data or send commands.".to_string(),
                back_route: Some(connect_route()),
                on_success_route: authenticated_route(),
            }
        }
    }
}

// Native connection setup page.
include!("app_connect_page.rs");
include!("app_replay_launch.rs");

#[cfg(not(target_arch = "wasm32"))]
#[component]
pub fn Settings() -> Element {
    let theme = shell_theme();
    let nav = use_navigator();

    rsx! {
        div {
            style: format!(
                "min-height:var(--gs26-app-height); height:var(--gs26-app-height); overflow:hidden; display:flex; align-items:center; justify-content:center; padding:24px 16px; background:{}; color:{}; font-family:var(--gs-font);",
                theme.app_background, theme.text_primary
            ),
            div { class: "gs26-settings-dialog",
                style: format!(
                    "{} display:flex; flex-direction:column; width:min(980px, 94vw); height:min(900px, calc(var(--gs26-app-height) - 48px)); max-height:min(900px, calc(var(--gs26-app-height) - 48px)); overflow:hidden;",
                    shell_card_style(&theme, "min(980px, 94vw)")
                ),
                div {
                    style: format!(
                        "display:flex; align-items:flex-start; justify-content:space-between; gap:12px; margin-bottom:12px; padding-bottom:12px; flex-wrap:wrap; border-bottom:1px solid {};",
                        theme.border_soft
                    ),
                    h1 { style: "margin:0; font-size:20px;", "Settings" }
                    button {
                        style: shell_button_style(&theme),
                        onclick: move |_| {
                            let _ = nav.push(Route::Connect {});
                        },
                        "Back"
                    }
                }
                div {
                    style: "flex:1 1 auto; min-height:0; overflow:auto; padding-right:4px;",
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
    let mut auth_state_base = use_signal(String::new);
    // A persisted login/address is not proof that this station is reachable on
    // the current Wi-Fi. Verify the origin before mounting dashboard workers.
    // The refresh loop below keeps an established dashboard mounted across a
    // transient outage; offline exploration remains an explicit Preview route.
    use_effect(move || {
        let base = UrlConfig::base_http();
        let current_auth_state_base = auth_state_base.read().clone();
        if current_auth_state_base != base {
            auth_state_base.set(base.clone());
            auth_state.set(None);
        }
        let skip_tls = UrlConfig::_skip_tls_verify();
        let auth_state_ready = auth_state.read().is_some();
        if auth_state_ready {
            return;
        }
        spawn(async move {
            let result = auth::fetch_session_status(&base, skip_tls).await;
            if UrlConfig::base_http() != base {
                return;
            }
            #[cfg(not(target_arch = "wasm32"))]
            let result = if result.is_err() {
                recover_paired_station(&base, skip_tls)
                    .await
                    .map(Ok)
                    .unwrap_or(result)
            } else {
                result
            };
            if result.is_err() && UrlConfig::base_http() != base {
                return;
            }
            auth_state.set(Some(result));
        });
    });

    // Refresh grants without tearing down a working dashboard on a transient outage.
    use_future(move || async move {
        loop {
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(5000).await;
            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let base = UrlConfig::base_http();
            if let Ok(status) =
                auth::fetch_session_status(&base, UrlConfig::_skip_tls_verify()).await
            {
                let changed = auth_state
                    .peek()
                    .as_ref()
                    .and_then(|value| value.as_ref().ok())
                    .and_then(|old| serde_json::to_value(old).ok())
                    != serde_json::to_value(&status).ok()
                    || *page_access.peek() != auth::PageAccess::from_session(&status);
                if changed {
                    auth_state.set(Some(Ok(status)));
                }
            }
        }
    });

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

    let access = auth::current_status();
    let access_key =
        serde_json::json!([access.username, access.roles, access.permissions]).to_string();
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
            rsx! { crate::telemetry_dashboard::TelemetryDashboard {key:"{access_key}"} }
        }
        Some(Ok(_)) => {
            #[cfg(target_arch = "wasm32")]
            {
                rsx! {
                    LoginCard {
                        title: "Sign In Required".to_string(),
                        subtitle: "This station requires a login. Sign in to continue.".to_string(),
                        back_route: Some(connect_route()),
                        on_success_route: authenticated_route(),
                    }
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            if telemetry_dashboard::dashboard_has_prior_backend_connection() {
                rsx! {
                    LoginOverlay {
                        title: "Sign In Required".to_string(),
                        subtitle: "This station requires a login. Sign in to continue.".to_string(),
                        back_route: Some(Route::Dashboard {}),
                        on_success_route: authenticated_route(),
                    }
                }
            } else {
                rsx! {
                    LoginCard {
                        title: "Sign In Required".to_string(),
                        subtitle: "This station requires a login. Sign in to continue.".to_string(),
                        back_route: Some(connect_route()),
                        on_success_route: authenticated_route(),
                    }
                }
            }
        }
        Some(Err(err)) => rsx! {
            ConnectionFailedCard {
                message: format_session_load_error(err),
                on_retry: move |_| {
                    let base = UrlConfig::base_http();
                    let skip_tls = UrlConfig::_skip_tls_verify();
                    auth_state.set(None);
                    spawn(async move {
                        auth_state.set(Some(auth::fetch_session_status(&base, skip_tls).await));
                    });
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
