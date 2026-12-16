//! Local desktop navigation. The native menu and the main document share an action allowlist.
use dioxus::prelude::*;
use dioxus_desktop::{use_muda_event_handler, use_window};
mod menu;
pub(crate) use menu::build;

#[component]
pub(crate) fn DesktopKeys() -> Element {
    let window = use_window();
    let mut help = use_signal(|| false);
    let active = window.clone();
    use_muda_event_handler(move |event| {
        let Some(action) = event.id.0.strip_prefix("gs26-desktop-") else {
            return;
        };
        if action == "quit" {
            active.close();
            return;
        }
        if !active.window.is_focused() {
            return;
        }
        if action == "close" {
            active.close();
            return;
        }
        if matches!(
            action,
            "settings"
                | "help"
                | "find"
                | "reload"
                | "fullscreen"
                | "tab-1"
                | "tab-2"
                | "tab-3"
                | "tab-4"
                | "tab-5"
                | "tab-6"
                | "tab-7"
                | "tab-8"
                | "tab-9"
        ) {
            let _ = active
                .webview
                .evaluate_script(&format!("window.gs26DesktopMenu?.('{action}')"));
        }
    });
    use_future(move || {
        let window = window.clone();
        async move {
            let script = format!(
                "const PLATFORM = '{}';\n{}\nawait new Promise(() => {{}});",
                menu::platform(),
                include_str!("desktop_shortcuts/keys.js")
            );
            let mut listener = document::eval(&script);
            while let Ok(action) = listener.recv::<String>().await {
                match action.as_str() {
                    "help" => help.set(true),
                    "dismiss-help" => {
                        help.set(false);
                        let _ = window
                            .webview
                            .evaluate_script("window.gs26DesktopMenu?.('restore-focus')");
                    }
                    "reload" => {
                        let _ = window.webview.reload();
                    }
                    "fullscreen" => window.set_fullscreen(window.window.fullscreen().is_none()),
                    _ => {}
                }
            }
        }
    });
    let close_help = move |_| {
        help.set(false);
        let _ = document::eval("window.gs26DesktopMenu?.('restore-focus')");
    };
    rsx! {
        if help() {aside {class:"gs-card",role:"dialog",aria_label:"Keyboard shortcuts","data-shortcut-help":"",
            style:"position:fixed;bottom:8px;right:8px;width:min(28rem,calc(100% - 16px));max-height:65vh;overflow:auto;box-sizing:border-box;z-index:30;padding:12px;background:var(--gs26-panel-background);color:var(--gs26-app-text);",
            h2 { "Keyboard shortcuts" }
            ShortcutList {}
            button {r#type:"button",class:"gs-btn gs-btn--ghost",autofocus:true,onclick:close_help,"Close"}
        }}
    }
}

#[component]
pub(crate) fn ShortcutList() -> Element {
    // Page numbers follow the visible rail, including personal ordering.
    let mut replay_position = use_signal(|| None::<u8>);
    use_future(move || async move {
        let mut script = document::eval("dioxus.send(window.gs26ReplayShortcut?.() ?? 0);");
        if let Ok(index @ 1..=9) = script.recv::<u8>().await {
            replay_position.set(Some(index));
        }
    });
    let os = menu::platform();
    let primary = if os == "mac" { "⌘" } else { "Ctrl+" };
    let settings = match os {
        "mac" => "⌘,",
        "gnome" => "Ctrl+,",
        "kde" => "Ctrl+Shift+,",
        _ => "File menu",
    };
    let fullscreen = if os == "mac" { "Control+⌘F" } else { "F11" };
    let reload = if os == "mac" { "⌘R" } else { "Ctrl+R or F5" };
    let quit = match os {
        "mac" => "⌘Q",
        "windows" => "Alt+F4",
        _ => "Ctrl+Q",
    };
    rsx! {dl {class:"gs26-keyboard-list",style:"display:grid;grid-template-columns:minmax(0,1fr) auto;gap:.4rem 1rem;margin:0 0 .75rem;",
        dt{"Settings"} dd{style:"margin:0","{settings}"}
        dt{"Reload"} dd{style:"margin:0","{reload}"}
        dt{"Close window"} dd{style:"margin:0","{primary}W"}
        dt{if os=="windows"{"Close active window"}else{"Quit"}} dd{style:"margin:0","{quit}"}
        dt{"Find on this page"} dd{style:"margin:0","{primary}F"}
        dt{"Sidebar pages"} dd{style:"margin:0","{primary}1–9"}
        if let Some(index) = replay_position() {
            dt{"Replay"} dd{style:"margin:0","{primary}{index}"}
        }
        dt{"Full screen"} dd{style:"margin:0","{fullscreen}"}
        dt{"Close dialog or graph"} dd{style:"margin:0","Esc"}
        dt{"Shortcut help"} dd{style:"margin:0","?"}
    }}
}
