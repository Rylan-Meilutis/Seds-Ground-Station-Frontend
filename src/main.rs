mod app;
mod app_stopped;
#[cfg(not(target_arch = "wasm32"))]
mod app_visibility;
mod auth;
#[cfg(test)]
mod backend_contract;
mod control_flags;
mod debug_log;
#[cfg(any(target_os = "linux", target_os = "windows"))]
#[path = "native_app_icon/desktop.rs"]
mod desktop_app_icon;
#[cfg(all(
    not(target_arch = "wasm32"),
    any(target_os = "macos", target_os = "windows", target_os = "linux")
))]
mod desktop_shortcuts;
mod geo_position;
mod ground_map_js;
mod log_redaction;
#[cfg(not(target_arch = "wasm32"))]
mod native_app_icon;
mod native_assets;
#[cfg(not(target_arch = "wasm32"))]
mod native_media;
#[cfg(not(target_arch = "wasm32"))]
mod native_navigation;
#[cfg(not(target_arch = "wasm32"))]
mod native_station;
mod native_storage;
mod native_voice_audio;
mod native_voice_call;
mod opened_file;
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
mod recent_replays;
#[cfg(any(target_os = "ios", test))]
mod startup_diagnostics;
mod telemetry_dashboard;
#[cfg(not(target_arch = "wasm32"))]
mod webview_recovery;
#[cfg(any(
    test,
    all(
        not(target_arch = "wasm32"),
        any(target_os = "macos", target_os = "windows", target_os = "linux")
    )
))]
mod window_state;

use dioxus::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use dioxus_desktop::RequestAsyncResponder;
#[cfg(not(target_arch = "wasm32"))]
use dioxus_desktop::tao::window::WindowBuilder;
#[cfg(not(target_arch = "wasm32"))]
use dioxus_desktop::wry::http::{Request as HttpRequest, Response as HttpResponse};
#[cfg(not(any(target_arch = "wasm32", target_os = "linux", target_os = "windows")))]
use image::ImageFormat;
#[cfg(not(target_arch = "wasm32"))]
use std::backtrace::Backtrace;
#[cfg(not(target_arch = "wasm32"))]
use std::borrow::Cow;
#[cfg(not(target_arch = "wasm32"))]
use std::fs::create_dir_all;
#[cfg(not(target_arch = "wasm32"))]
use std::hash::{Hash, Hasher};
#[cfg(not(target_arch = "wasm32"))]
use std::panic::{self, AssertUnwindSafe};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::{collections::hash_map::DefaultHasher, fs};

#[cfg(target_arch = "wasm32")]
/// Installs a browser panic hook so Rust panics appear in the JS console.
fn init_panic_hook() {
    console_error_panic_hook::set_once();
}

#[cfg(not(target_arch = "wasm32"))]
/// Installs a native panic hook that appends panic details to the frontend log file.
fn init_panic_hook() {
    panic::set_hook(Box::new(|panic_info| {
        // First, before anything that could block: shows "The app has
        // stopped" in this app's own page. Nothing is sent to the station.
        app_stopped::note_panic();
        #[cfg(target_os = "ios")]
        startup_diagnostics::panic_location(panic_info.location());
        let payload = if let Some(s) = panic_info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = panic_info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let location = panic_info
            .location()
            .map(|loc| format!("{}:{}", loc.file(), loc.line()))
            .unwrap_or_else(|| "unknown".to_string());
        let bt = Backtrace::force_capture();
        debug_log::append(&format!(
            "[panic] location={location} payload={payload}\n[panic] backtrace={bt:?}"
        ));
    }));
}

#[cfg(not(target_arch = "wasm32"))]
fn init_rustls_crypto_provider() {
    match rustls::crypto::aws_lc_rs::default_provider().install_default() {
        Ok(()) => debug_log::append("[startup] rustls crypto provider installed"),
        Err(_) => debug_log::append("[startup] rustls crypto provider already installed"),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn tile_cache_root() -> PathBuf {
    native_storage::tile_cache_root()
}

/// Desktop only: `--fullscreen` on the command line.
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
fn launch_fullscreen_requested() -> bool {
    std::env::args().skip(1).any(|arg| arg == "--fullscreen")
}

/// Android and iOS load the app as a library with no command line of its own.
/// Reading `std::env::args` there crashed the Android app at startup (SIGSEGV
/// in `args_os`), so the arguments are never read on mobile.
#[cfg(any(target_os = "android", target_os = "ios"))]
fn launch_fullscreen_requested() -> bool {
    false
}

/// The tile cache layout: one folder per station under it. Earlier builds kept
/// tiles straight under the root, made-up ones among them (see
/// [`tile_is_approximate`]); [`drop_unversioned_tile_folders`] removes those.
#[cfg(not(target_arch = "wasm32"))]
const TILE_CACHE_LAYOUT: &str = "tiles-v2";

/// The station's answer header naming where a tile came from: `exact`, or
/// `fallback:<z>` when it cut and scaled a coarser tile because it has none
/// there (a map download still running, or no imagery at that zoom).
#[cfg(not(target_arch = "wasm32"))]
const TILE_SOURCE_HEADER: &str = "x-gs26-tile-source";

/// Whether the station made this tile up from a coarser one. Such a tile is
/// shown but never written to the disk cache: kept, it was served instead of
/// the real tile long after the station had it (a blurry olive 3D ground whose
/// roofs, draped with the same imagery, vanished into it).
#[cfg(not(target_arch = "wasm32"))]
fn tile_is_approximate(source: Option<&str>) -> bool {
    source.is_some_and(|value| value.trim().to_ascii_lowercase().starts_with("fallback"))
}

/// Removes the station folders of the old cache layout (16 hex digits straight
/// under the root), which may hold made-up tiles. Other entries are kept.
#[cfg(not(target_arch = "wasm32"))]
fn drop_unversioned_tile_folders(root: &std::path::Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.len() == 16
            && name.chars().all(|c| c.is_ascii_hexdigit())
            && entry.file_type().is_ok_and(|t| t.is_dir())
        {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn tile_cache_path(base: &str, z: u32, x: u32, y: u32) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    base.hash(&mut hasher);
    let base_key = format!("{:016x}", hasher.finish());
    tile_cache_root()
        .join(TILE_CACHE_LAYOUT)
        .join(base_key)
        .join(z.to_string())
        .join(x.to_string())
        .join(format!("{y}.jpg"))
}

#[cfg(not(target_arch = "wasm32"))]
fn read_cached_tile(base: &str, z: u32, x: u32, y: u32) -> Option<Vec<u8>> {
    let path = tile_cache_path(base, z, x, y);
    fs::read(path).ok()
}

/// When the cached tile was stored, in Unix milliseconds.
#[cfg(not(target_arch = "wasm32"))]
fn cached_tile_stored_ms(base: &str, z: u32, x: u32, y: u32) -> Option<u128> {
    let modified = fs::metadata(tile_cache_path(base, z, x, y))
        .ok()?
        .modified()
        .ok()?;
    Some(
        modified
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis(),
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn write_cached_tile(base: &str, z: u32, x: u32, y: u32, bytes: &[u8]) {
    let path = tile_cache_path(base, z, x, y);
    if let Some(parent) = path.parent() {
        let _ = create_dir_all(parent);
    }
    let _ = fs::write(path, bytes);
}

#[cfg(not(target_arch = "wasm32"))]
/// One station map tile for the watch map background: the phone's tile
/// cache first, else `GET {base}/tiles/{z}/{x}/{y}.jpg` from the station
/// (written to the same cache the map uses). `Ok(None)` when the station has
/// no tile there, `Err` when it could not be reached. Blocking.
pub(crate) fn fetch_station_tile(
    base: &str,
    z: u32,
    x: u32,
    y: u32,
) -> Result<Option<Vec<u8>>, ()> {
    if let Some(cached) = read_cached_tile(base, z, x, y) {
        return Ok(Some(cached));
    }
    let skip_tls = telemetry_dashboard::persisted_skip_tls_for_base_for_native_io(base);
    let client = reqwest::blocking::Client::builder()
        .danger_accept_invalid_certs(skip_tls)
        .connect_timeout(std::time::Duration::from_secs(4))
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|_| ())?;
    let url = format!("{}/tiles/{z}/{x}/{y}.jpg", base.trim_end_matches('/'));
    let response = client.get(url).send().map_err(|_| ())?;
    let status = response.status().as_u16();
    if status == 204 || status == 404 {
        return Ok(None);
    }
    if !(200..300).contains(&status) {
        return Err(());
    }
    let approximate = tile_is_approximate(
        response
            .headers()
            .get(TILE_SOURCE_HEADER)
            .and_then(|v| v.to_str().ok()),
    );
    let bytes = response.bytes().map_err(|_| ())?.to_vec();
    if bytes.is_empty() {
        return Ok(None);
    }
    if !approximate {
        write_cached_tile(base, z, x, y, &bytes);
    }
    Ok(Some(bytes))
}

#[cfg(target_os = "android")]
/// Initializes rustls-platform-verifier with Android JVM/context handles.
fn init_android_platform_tls_verifier() {
    use ::jni::JavaVM;
    use ::jni::objects::JObject;

    let ctx = ndk_context::android_context();
    let vm = match unsafe { JavaVM::from_raw(ctx.vm().cast()) } {
        vm => vm,
    };

    match vm.attach_current_thread(|env| -> ::jni::errors::Result<()> {
        let context = unsafe { JObject::from_raw(env, ctx.context().cast()) };
        rustls_platform_verifier::android::init_with_env(env, context)?;
        Ok(())
    }) {
        Ok(_) => debug_log::append("[startup] android TLS verifier initialized"),
        Err(e) => debug_log::append(&format!("[startup] android TLS verifier init failed: {e}")),
    }
}

#[cfg(target_arch = "wasm32")]
/// Launches the web build of the frontend.
fn main() {
    init_panic_hook();

    // The router canonicalizes its path before the dashboard sees the browser URL.
    telemetry_dashboard::remember_replay_link();
    launch(app::App);
}

#[cfg(not(target_arch = "wasm32"))]
/// Launches the desktop build and wires in the custom tile proxy protocol.
fn main() {
    #[cfg(target_os = "ios")]
    startup_diagnostics::begin();
    init_panic_hook();
    #[cfg(target_os = "ios")]
    startup_diagnostics::mark(startup_diagnostics::Stage::PanicHookInstalled);
    init_rustls_crypto_provider();
    #[cfg(target_os = "ios")]
    startup_diagnostics::mark(startup_diagnostics::Stage::CryptoReady);
    debug_log::append("[startup] native main entered");
    // The old cache layout may hold made-up tiles: dropped once, off the start-up path.
    let _ = std::thread::Builder::new()
        .name("gs26-tile-cache-layout".to_string())
        .spawn(|| drop_unversioned_tile_folders(&tile_cache_root()));
    #[cfg(target_os = "android")]
    init_android_platform_tls_verifier();
    let mut cfg = dioxus_desktop::Config::new().with_external_browser_enabled(false);
    #[cfg(target_os = "ios")]
    startup_diagnostics::mark(startup_diagnostics::Stage::ConfigCreated);
    #[cfg(target_os = "android")]
    {
        cfg = cfg.with_custom_protocol("gs26", |_id, request| {
            debug_log::append("[startup] protocol request dispatched");
            handle_gs26_protocol_safely(request)
        });
    }
    #[cfg(not(target_os = "android"))]
    {
        cfg = cfg.with_asynchronous_custom_protocol("gs26", |_id, request, responder| {
            debug_log::append("[startup] protocol request dispatched");
            _handle_gs26_protocol_async(request, responder);
        });
    }
    cfg = cfg.with_in_app_navigation_handler(|url| {
        native_navigation::station_document_allowed_for_known_stations(
            url,
            &telemetry_dashboard::persisted_base_http_for_native_io(),
        )
    });
    #[cfg(target_os = "windows")]
    {
        let base = telemetry_dashboard::persisted_base_http_for_native_io();
        let skip_tls = telemetry_dashboard::persisted_skip_tls_for_base_for_native_io(&base);
        cfg = cfg.with_windows_browser_args(native_media::windows_browser_args(&base, skip_tls));
    }
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    match desktop_shortcuts::build() {
        Ok(menu) => cfg = cfg.with_menu(menu),
        Err(_) => debug_log::append("[startup] using the standard window menu"),
    }
    // The passive root listeners go in before the app adds any (scrolling).
    cfg = cfg.with_custom_head(format!(
        "{}<script id=\"gs26-passive-root-touch\">{}</script>",
        startup_custom_head(),
        include_str!("../static/passive_root_touch.js")
    ));
    // The app's dark background (app_shell GLOBAL_CSS `--gs26-app-background`)
    // behind the page from the first frame: the webview and, where tao
    // supports it (macOS, Windows, Linux), the window too (docs/startup-screen.md).
    cfg = cfg.with_background_color(STARTUP_BACKGROUND);
    // A dead or blank web content process is reloaded (see webview_recovery).
    cfg = cfg.with_webview_recovery_logger(debug_log::append);
    let mut window = WindowBuilder::new()
        .with_title(app::APP_DISPLAY_NAME)
        .with_background_color(STARTUP_BACKGROUND);
    let fullscreen = launch_fullscreen_requested();
    if fullscreen {
        debug_log::append("[startup] fullscreen launch requested");
    }
    // Desktop: maximised on first launch, then as the operator left it
    // (docs/native-persistence.md, "Desktop window"). The event loop is made
    // here, not inside the launch, so the monitors are known before the
    // window is created.
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        let event_loop =
            dioxus_desktop::tao::event_loop::EventLoopBuilder::with_user_event().build();
        let launch = window_state::launch_for(
            event_loop.available_monitors(),
            event_loop.primary_monitor(),
            fullscreen,
        );
        window = window_state::apply(window, &launch);
        cfg = cfg.with_event_loop(event_loop);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    if fullscreen {
        window = window.with_fullscreen(Some(dioxus_desktop::tao::window::Fullscreen::Borderless(
            None,
        )));
    }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let window = desktop_app_icon::startup_window(window);
    cfg = cfg.with_window(window);
    // Replay files opened from other apps (docs/replay-bundle.md): Finder,
    // Files, AirDrop and share sheets deliver them as tao `Opened` events,
    // file managers and shells as a launch argument.
    #[cfg(not(target_os = "android"))]
    {
        cfg = cfg.with_custom_event_handler(|event, _target| {
            if let dioxus_desktop::tao::event::Event::Opened { urls } = event {
                opened_file::offer_urls(urls);
            }
        });
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    opened_file::offer_launch_arguments();
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    if let Some(icon) = load_desktop_window_icon() {
        cfg = cfg.with_icon(icon);
    }
    debug_log::append("[startup] launching desktop app");
    #[cfg(target_os = "ios")]
    startup_diagnostics::mark(startup_diagnostics::Stage::Launching);
    LaunchBuilder::desktop().with_cfg(cfg).launch(app::App);
    #[cfg(target_os = "ios")]
    startup_diagnostics::mark(startup_diagnostics::Stage::LaunchReturned);
    debug_log::append("[startup] desktop launch returned");
}

/// Window and webview colour before the page draws (`#020617`).
#[cfg(not(target_arch = "wasm32"))]
const STARTUP_BACKGROUND: (u8, u8, u8, u8) = (0x02, 0x06, 0x17, 0xff);

#[cfg(not(target_arch = "wasm32"))]
fn handle_gs26_protocol_safely(request: HttpRequest<Vec<u8>>) -> HttpResponse<Cow<'static, [u8]>> {
    match panic::catch_unwind(AssertUnwindSafe(|| handle_gs26_protocol(request))) {
        Ok(resp) => resp,
        Err(_) => {
            debug_log::append("[protocol] panic while handling request");
            HttpResponse::builder()
                .status(500)
                .body(Cow::Owned(Vec::new()))
                .unwrap_or_else(|_| HttpResponse::new(Cow::Owned(Vec::new())))
        }
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "linux", target_os = "windows")))]
/// Loads the desktop window icon from the bundled PNG asset.
fn load_desktop_window_icon() -> Option<dioxus_desktop::tao::window::Icon> {
    let image =
        image::load_from_memory_with_format(include_bytes!("../assets/icon.png"), ImageFormat::Png)
            .ok()?
            .into_rgba8();
    let (width, height) = image.dimensions();
    dioxus_desktop::tao::window::Icon::from_rgba(image.into_raw(), width, height).ok()
}

#[cfg(all(
    not(target_arch = "wasm32"),
    not(target_os = "android"),
    not(target_os = "linux")
))]
fn startup_custom_head() -> String {
    String::from(
        r##"
<meta charset="utf-8"><meta name="theme-color" content="#020617">
<style>
html {
    background: #020617;
    color-scheme: dark;
}

html, body {
    margin: 0;
    min-height: 100%;
    background: #020617;
    color: #e5e7eb;
}

body, #main {
    background: #020617;
}
</style>
"##,
    )
}

#[cfg(target_os = "linux")]
fn startup_custom_head() -> String {
    // WebKitGTK does not consistently execute large inline scripts inserted after the
    // document has loaded. Put the self-contained map runtime in the initial document
    // head so Debian/Ubuntu (including Raspberry Pi) initializes MapLibre reliably.
    let mut head = String::from(
        r##"<meta charset="utf-8"><meta name="theme-color" content="#020617"><style>html,body,#main{margin:0;min-height:100%;background:#020617;color:#e5e7eb;color-scheme:dark}</style>"##,
    );
    let prefer_raster = prefer_native_raster_map(
        cfg!(any(target_arch = "aarch64", target_arch = "arm")),
        std::env::var("GS26_MAP_RENDERER").ok().as_deref(),
    );
    head.push_str(if prefer_raster {
        "<script>window.__gs26_prefer_raster_map=true;</script>"
    } else {
        "<script>window.__gs26_prefer_raster_map=false;</script>"
    });
    head.push_str("<style id=\"gs26-maplibre-css\">");
    head.push_str(include_str!("../static/vendor/maplibre-gl/maplibre-gl.css"));
    head.push_str("</style><script id=\"gs26-maplibre-js\">");
    head.push_str(include_str!("../static/vendor/maplibre-gl/maplibre-gl.js"));
    head.push_str("</script><script id=\"gs26-ground-map-js\">");
    head.push_str(ground_map_js::GROUND_MAP_JS);
    head.push_str("</script>");
    head
}

#[cfg(any(target_os = "linux", test))]
fn prefer_native_raster_map(arm_linux: bool, renderer: Option<&str>) -> bool {
    match renderer {
        Some("raster") => true,
        Some("webgl") => false,
        _ => arm_linux,
    }
}

#[cfg(target_os = "android")]
fn startup_custom_head() -> String {
    format!(
        "{}{}",
        startup_custom_head_base(),
        r#"
<script>
(() => {
    const normalizeInternalUrl = (value) => {
        if (typeof value !== "string") {
            return value;
        }
        return value
            .replace("https://dioxus.index.html//__events", "https://dioxus.index.html/__events")
            .replace("http://dioxus.index.html//__events", "http://dioxus.index.html/__events");
    };

    const originalXhrOpen = XMLHttpRequest.prototype.open;
    XMLHttpRequest.prototype.open = function(method, url, ...rest) {
        return originalXhrOpen.call(this, method, normalizeInternalUrl(url), ...rest);
    };
})();
</script>
"#
    )
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "android"))]
fn startup_custom_head_base() -> &'static str {
    r##"
<meta charset="utf-8"><meta name="theme-color" content="#020617">
<style>
html {
    background: #020617;
    color-scheme: dark;
}

html, body {
    margin: 0;
    min-height: 100%;
    background: #020617;
    color: #e5e7eb;
}

body, #main {
    background: #020617;
}
</style>
"##
}

#[cfg(not(target_arch = "wasm32"))]
/// The first range of a `Range: bytes=a-b` header, inclusive and within `len`.
fn byte_range(header: &str, len: usize) -> Option<(usize, usize)> {
    let spec = header
        .trim()
        .strip_prefix("bytes=")?
        .split(',')
        .next()?
        .trim();
    let (a, b) = spec.split_once('-')?;
    let last = len.checked_sub(1)?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", suffix) => (len.saturating_sub(suffix.parse().ok()?), last),
        (a, "") => (a.parse().ok()?, last),
        (a, b) => (a.parse().ok()?, b.parse::<usize>().ok()?.min(last)),
    };
    (start <= end).then_some((start, end))
}

#[cfg(not(target_arch = "wasm32"))]
/// Handles `gs26://` requests by proxying tile image reads to the configured backend.
fn handle_gs26_protocol(request: HttpRequest<Vec<u8>>) -> HttpResponse<Cow<'static, [u8]>> {
    /// Builds a protocol response while falling back to an empty 500 on builder failure.
    fn build_response(
        status: u16,
        content_type: Option<&str>,
        body: Vec<u8>,
    ) -> HttpResponse<Cow<'static, [u8]>> {
        let mut builder = HttpResponse::builder().status(status);
        builder = builder
            .header("Access-Control-Allow-Origin", "*")
            .header("Access-Control-Allow-Methods", "GET, OPTIONS")
            .header("Access-Control-Allow-Headers", "*")
            .header(
                "Access-Control-Expose-Headers",
                "x-gs26-cached-at, x-gs26-tile-source",
            )
            .header("Cross-Origin-Resource-Policy", "cross-origin");
        if let Some(ct) = content_type {
            builder = builder.header("Content-Type", ct);
        }
        builder.body(Cow::Owned(body)).unwrap_or_else(|_| {
            HttpResponse::builder()
                .status(500)
                .header("Access-Control-Allow-Origin", "*")
                .body(Cow::Owned(Vec::new()))
                .unwrap()
        })
    }

    if let Some((mime, bytes)) = native_assets::station_asset(request.uri().path()) {
        return build_response(200, Some(mime), bytes.to_vec());
    }
    let uri = request.uri().to_string();
    debug_log::append(&format!("[protocol] request uri={uri}"));
    let path = request.uri().path();
    let segs: Vec<&str> = path
        .trim_start_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();

    // A replay bundle's recorded clips: /local-media/<bundle path>, only
    // from the selected local station, with byte ranges for seeking.
    if let Some(at) = segs.iter().position(|s| *s == "local-media") {
        let key = segs[at + 1..].join("/");
        return match telemetry_dashboard::station_link::native_local_media(&key).flatten() {
            Some((mime, bytes)) => {
                let range = request
                    .headers()
                    .get("range")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|r| byte_range(r, bytes.len()));
                let mut response = match range {
                    Some((start, end)) => {
                        let mut response =
                            build_response(206, Some(&mime), bytes[start..=end].to_vec());
                        if let Ok(value) = format!("bytes {start}-{end}/{}", bytes.len()).parse() {
                            response.headers_mut().insert("Content-Range", value);
                        }
                        response
                    }
                    None => build_response(200, Some(&mime), bytes.as_ref().clone()),
                };
                response.headers_mut().insert(
                    "Accept-Ranges",
                    dioxus_desktop::wry::http::HeaderValue::from_static("bytes"),
                );
                response
            }
            None => build_response(404, None, Vec::new()),
        };
    }

    // Accept either:
    // - /tiles/{z}/{x}/{y}.jpg
    // - /{host}/tiles/{z}/{x}/{y}.jpg
    let parts: &[&str] = if segs.len() >= 4 && segs[segs.len() - 4] == "tiles" {
        &segs[segs.len() - 4..]
    } else {
        &[]
    };

    if parts.len() != 4 || !parts[3].ends_with(".jpg") {
        return build_response(404, None, Vec::new());
    }

    let z = match parts[1].parse::<u32>() {
        Ok(v) => v,
        Err(_) => return build_response(400, None, Vec::new()),
    };
    let x = match parts[2].parse::<u32>() {
        Ok(v) => v,
        Err(_) => return build_response(400, None, Vec::new()),
    };
    let y = match parts[3].trim_end_matches(".jpg").parse::<u32>() {
        Ok(v) => v,
        Err(_) => return build_response(400, None, Vec::new()),
    };

    // Demo mode and replay files: the local station's tiles only, never the station's.
    if let Some(local) = telemetry_dashboard::station_link::native_local_tile(z, x, y) {
        return match local {
            Some(bytes) => build_response(200, Some("image/jpeg"), bytes),
            None => build_response(404, None, Vec::new()),
        };
    }
    let base = telemetry_dashboard::persisted_base_http_for_native_io();
    let skip_tls = telemetry_dashboard::persisted_skip_tls_for_base_for_native_io(&base);
    let tile_url = format!("{}/tiles/{z}/{x}/{y}.jpg", base.trim_end_matches('/'));
    debug_log::append(&format!(
        "[protocol] tile fetch base={} skip_tls={} url={}",
        base, skip_tls, tile_url
    ));

    // Cache first: the station is asked only on a miss, or when the page's
    // pre-cache refreshes an old tile (`?refresh=1`). The page reads the
    // copy's age from `x-gs26-cached-at`.
    let refresh = request
        .uri()
        .query()
        .is_some_and(|query| query.split('&').any(|pair| pair == "refresh=1"));
    if !refresh && let Some(cached) = read_cached_tile(&base, z, x, y) {
        debug_log::append("[protocol] cache hit, serving tile without upstream fetch");
        let mut response = build_response(200, Some("image/jpeg"), cached);
        if let Some(stored) = cached_tile_stored_ms(&base, z, x, y)
            && let Ok(value) = stored.to_string().parse()
        {
            response.headers_mut().insert("x-gs26-cached-at", value);
        }
        return response;
    }

    let client = match reqwest::blocking::Client::builder()
        .danger_accept_invalid_certs(skip_tls)
        .connect_timeout(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(15))
        .build()
    {
        Ok(c) => c,
        Err(_) => return build_response(500, None, Vec::new()),
    };

    let upstream = match client.get(tile_url).send() {
        Ok(r) => r,
        Err(err) => {
            debug_log::append(&format!(
                "[protocol] upstream fetch failed, attempting cache fallback: {err}"
            ));
            if let Some(cached) = read_cached_tile(&base, z, x, y) {
                return build_response(200, Some("image/jpeg"), cached);
            }
            return build_response(502, None, Vec::new());
        }
    };

    let status = upstream.status().as_u16();
    let content_type = upstream
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let source = upstream
        .headers()
        .get(TILE_SOURCE_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let bytes = match upstream.bytes() {
        Ok(b) => b.to_vec(),
        Err(err) => {
            debug_log::append(&format!(
                "[protocol] upstream body read failed, attempting cache fallback: {err}"
            ));
            if let Some(cached) = read_cached_tile(&base, z, x, y) {
                return build_response(200, content_type.as_deref().or(Some("image/jpeg")), cached);
            }
            return build_response(502, None, Vec::new());
        }
    };

    if status == 404 {
        return build_response(204, content_type.as_deref(), Vec::new());
    }

    let approximate = tile_is_approximate(source.as_deref());
    if (200..300).contains(&status) && !bytes.is_empty() {
        // A made-up tile is shown, not kept: the real one is fetched next time.
        if !approximate {
            write_cached_tile(&base, z, x, y, &bytes);
        }
    } else if let Some(cached) = read_cached_tile(&base, z, x, y) {
        return build_response(200, content_type.as_deref().or(Some("image/jpeg")), cached);
    }

    debug_log::append(&format!(
        "[protocol] tile completed status={status} bytes={} source={}",
        bytes.len(),
        source.as_deref().unwrap_or("-")
    ));
    let mut response = build_response(status, content_type.as_deref(), bytes);
    if let Some(value) = source.and_then(|s| s.parse().ok()) {
        response.headers_mut().insert(TILE_SOURCE_HEADER, value);
    }
    response
}

#[cfg(not(target_arch = "wasm32"))]
/// Runs the custom protocol handler on a dedicated thread so blocking tile fetches do not stall the UI.
fn _handle_gs26_protocol_async(request: HttpRequest<Vec<u8>>, responder: RequestAsyncResponder) {
    let _ = std::thread::Builder::new()
        .name("gs26-proto-req".to_string())
        .spawn(move || {
            let response = handle_gs26_protocol_safely(request);
            if panic::catch_unwind(AssertUnwindSafe(|| responder.respond(response))).is_err() {
                debug_log::append("[protocol] panic while responding to request");
            }
        });
}

#[cfg(test)]
mod native_map_tests {
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_document_declares_utf8_before_inline_assets() {
        let head = super::startup_custom_head();
        assert!(head.trim_start().starts_with("<meta charset=\"utf-8\">"));
        let charset = head.find("<meta charset=\"utf-8\">").unwrap();
        assert!(charset < 1024, "HTML encoding must be declared early");
        if let Some(script) = head.find("<script") {
            assert!(charset < script, "inline assets must be decoded as UTF-8");
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn made_up_tiles_are_not_kept_and_the_old_layout_is_dropped() {
        assert!(super::tile_is_approximate(Some("fallback:13")));
        assert!(super::tile_is_approximate(Some(" Fallback:0")));
        assert!(!super::tile_is_approximate(Some("exact")));
        assert!(!super::tile_is_approximate(None));
        let root = std::env::temp_dir()
            .join("gs26-frontend-tests")
            .join(format!("tile-layout-{}", std::process::id()));
        let old = root.join("0123456789abcdef").join("17");
        let kept = [
            root.join(super::TILE_CACHE_LAYOUT).join("x"),
            root.join("terrain-3d"),
        ];
        for dir in kept.iter().chain([&old]) {
            std::fs::create_dir_all(dir).unwrap();
        }
        super::drop_unversioned_tile_folders(&root);
        assert!(!root.join("0123456789abcdef").exists());
        assert!(kept.iter().all(|dir| dir.exists()));
        let _ = std::fs::remove_dir_all(&root);
        assert!(
            super::tile_cache_path("http://station:3000", 17, 1, 2)
                .starts_with(super::tile_cache_root().join(super::TILE_CACHE_LAYOUT))
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn local_media_byte_ranges() {
        assert_eq!(super::byte_range("bytes=0-", 10), Some((0, 9)));
        assert_eq!(super::byte_range("bytes=2-4", 10), Some((2, 4)));
        assert_eq!(super::byte_range("bytes=8-99", 10), Some((8, 9)));
        assert_eq!(super::byte_range("bytes=-3", 10), Some((7, 9)));
        assert_eq!(super::byte_range("bytes=12-", 10), None);
        assert_eq!(super::byte_range("bytes=0-", 0), None);
        assert_eq!(super::byte_range("items=0-1", 10), None);
    }

    #[test]
    fn arm_linux_uses_raster_with_explicit_webgl_override() {
        assert!(super::prefer_native_raster_map(true, None));
        assert!(!super::prefer_native_raster_map(false, None));
        assert!(!super::prefer_native_raster_map(true, Some("webgl")));
        assert!(super::prefer_native_raster_map(false, Some("raster")));
        assert!(super::prefer_native_raster_map(true, Some("invalid")));
    }
}
