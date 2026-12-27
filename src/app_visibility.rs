//! Whether the app's page is on screen, on every native platform
//! (docs/hidden-page.md).
//!
//! The web build reads `document.visibilityState` directly
//! (`telemetry_dashboard::dashboard_page_visible`). In the native apps the
//! page is hidden when any of these holds:
//!
//! - the app is in the background: tao `Suspended`/`Resumed`, which come from
//!   the Android activity's `onPause`/`onResume` and iOS
//!   `willResignActive`/`didBecomeActive`;
//! - the desktop window is minimized: checked on every resize and focus
//!   change (Windows reports a 0x0 resize, GTK an iconified state);
//! - the webview itself says its document is hidden (WKWebView on macOS
//!   follows window occlusion and minimizing, WebKitGTK and Android's WebView
//!   their own window visibility).
//!
//! Rust reads the combined state with [`page_visible`]. The page's scripts
//! see it too: the bridge script makes `document.visibilityState` and
//! `document.hidden` report "hidden" while the app or window is hidden, and
//! fires `visibilitychange` when that changes, so everything that already
//! pauses for a hidden browser tab (map, charts, network topology, the
//! Rust-side render loops) pauses in the apps as well. Only rendering and UI
//! work pauses: the WebSocket, telemetry ingest, notifications, the watch and
//! Live Activity, proximity reporting, voice and search track keep running.

use std::sync::atomic::{AtomicU8, Ordering};

/// Why the page counts as hidden. Several can hold at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HiddenReason {
    /// The app is in the background (mobile lifecycle).
    AppInBackground = 1,
    /// The desktop window is minimized.
    WindowMinimized = 2,
    /// The webview reports its document hidden.
    WebviewHidden = 4,
}

/// Reasons the app (not the webview) knows about; the page's scripts are told these.
const NATIVE_REASONS: u8 =
    HiddenReason::AppInBackground as u8 | HiddenReason::WindowMinimized as u8;

static HIDDEN_REASONS: AtomicU8 = AtomicU8::new(0);

/// A set of [`HiddenReason`]s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HiddenSet(u8);

impl HiddenSet {
    pub(crate) fn with(self, reason: HiddenReason, hidden: bool) -> Self {
        if hidden {
            Self(self.0 | reason as u8)
        } else {
            Self(self.0 & !(reason as u8))
        }
    }

    pub(crate) fn visible(self) -> bool {
        self.0 == 0
    }

    /// Hidden for a reason the webview cannot see by itself.
    pub(crate) fn natively_hidden(self) -> bool {
        self.0 & NATIVE_REASONS != 0
    }
}

fn current() -> HiddenSet {
    HiddenSet(HIDDEN_REASONS.load(Ordering::Acquire))
}

/// Whether the page is on screen (no hidden reason holds).
pub(crate) fn page_visible() -> bool {
    current().visible()
}

/// Whether the app or window is hidden, regardless of what the webview says.
pub(crate) fn natively_hidden() -> bool {
    current().natively_hidden()
}

/// What changed when a reason was set or cleared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Change {
    /// The combined visibility changed; the new value.
    pub(crate) visible: Option<bool>,
    /// What the page's scripts are told changed; the new value.
    pub(crate) natively_hidden: Option<bool>,
}

impl Change {
    fn between(before: HiddenSet, after: HiddenSet) -> Self {
        Self {
            visible: (before.visible() != after.visible()).then_some(after.visible()),
            natively_hidden: (before.natively_hidden() != after.natively_hidden())
                .then_some(after.natively_hidden()),
        }
    }

    pub(crate) fn is_empty(self) -> bool {
        self.visible.is_none() && self.natively_hidden.is_none()
    }
}

/// Sets or clears one reason.
pub(crate) fn set_hidden(reason: HiddenReason, hidden: bool) -> Change {
    set_hidden_in(&HIDDEN_REASONS, reason, hidden)
}

fn set_hidden_in(cell: &AtomicU8, reason: HiddenReason, hidden: bool) -> Change {
    let bit = reason as u8;
    let before = HiddenSet(if hidden {
        cell.fetch_or(bit, Ordering::AcqRel)
    } else {
        cell.fetch_and(!bit, Ordering::AcqRel)
    });
    Change::between(before, before.with(reason, hidden))
}

/// A platform event, reduced to what visibility needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlatformEvent {
    /// The app went to the background (Android `onPause`, iOS resign active).
    Suspended,
    /// The app came back to the foreground.
    Resumed,
    /// The window was resized; whether it is minimized now.
    #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
    Resized {
        width: u32,
        height: u32,
        minimized: bool,
    },
    /// The window gained or lost focus; whether it is minimized now.
    #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
    Focused { minimized: bool },
}

/// The reason an event sets or clears, if any.
pub(crate) fn hidden_update(event: PlatformEvent) -> Option<(HiddenReason, bool)> {
    match event {
        PlatformEvent::Suspended => Some((HiddenReason::AppInBackground, true)),
        PlatformEvent::Resumed => Some((HiddenReason::AppInBackground, false)),
        // Windows sends a 0x0 resize when it minimizes the window.
        PlatformEvent::Resized {
            width,
            height,
            minimized,
        } => Some((
            HiddenReason::WindowMinimized,
            minimized || width == 0 || height == 0,
        )),
        PlatformEvent::Focused { minimized } => Some((HiddenReason::WindowMinimized, minimized)),
    }
}

/// Runs in the page through a long-lived eval channel. Receives `true`/`false`
/// (the app or window hidden) and sends the webview's own visibility as
/// `true` (visible) or `false` (hidden).
pub(crate) const BRIDGE_JS: &str = r#"
(async function () {
  const w = window, d = document;
  const generation = (w.__gs26_visibility_bridge_generation || 0) + 1;
  w.__gs26_visibility_bridge_generation = generation;
  const proto = typeof Document !== "undefined" ? Document.prototype : Object.getPrototypeOf(d);
  const stateDesc = Object.getOwnPropertyDescriptor(proto, "visibilityState");
  const ownState = () => {
    try { return stateDesc && stateDesc.get ? String(stateDesc.get.call(d)) : "visible"; } catch (e) { return "visible"; }
  };
  const webviewHidden = () => ownState() === "hidden";
  let nativeHidden = w.__gs26_native_page_hidden === true;
  const effectiveHidden = () => nativeHidden || webviewHidden();
  try {
    Object.defineProperty(d, "visibilityState", {
      configurable: true,
      get() { return nativeHidden ? "hidden" : ownState(); },
    });
    Object.defineProperty(d, "hidden", {
      configurable: true,
      get() { return effectiveHidden(); },
    });
  } catch (e) {}
  let reported = null;
  const report = () => {
    if (w.__gs26_visibility_bridge_generation !== generation) return;
    const hidden = webviewHidden();
    if (hidden === reported) return;
    reported = hidden;
    try { dioxus.send(!hidden); } catch (e) {}
  };
  d.addEventListener("visibilitychange", report, { passive: true });
  w.addEventListener("pageshow", report, { passive: true });
  w.addEventListener("pagehide", report, { passive: true });
  report();
  while (w.__gs26_visibility_bridge_generation === generation) {
    let next;
    try { next = await dioxus.recv(); } catch (e) { return; }
    if (w.__gs26_visibility_bridge_generation !== generation) return;
    const hidden = next === true;
    if (hidden === nativeHidden) continue;
    const before = effectiveHidden();
    nativeHidden = hidden;
    w.__gs26_native_page_hidden = hidden;
    if (effectiveHidden() !== before) {
      try { d.dispatchEvent(new Event("visibilitychange")); } catch (e) {}
    }
  }
})();
"#;

static CHANGES: std::sync::Mutex<Option<futures_channel::mpsc::UnboundedSender<Change>>> =
    std::sync::Mutex::new(None);

fn publish(change: Change) {
    if change.is_empty() {
        return;
    }
    if let Ok(slot) = CHANGES.lock()
        && let Some(sender) = slot.as_ref()
    {
        let _ = sender.unbounded_send(change);
    }
}

/// Installs the visibility signal for this document: the platform event
/// handler, the page bridge and the hand-off to the dashboard. `App` calls it
/// once per document.
pub(crate) fn use_app_visibility() {
    use dioxus::prelude::*;
    use futures_util::StreamExt as _;

    use_hook(|| {
        // A new document starts visible as far as the webview is concerned;
        // the app's own reasons carry over.
        set_hidden(HiddenReason::WebviewHidden, false);
        let (sender, mut changes) = futures_channel::mpsc::unbounded::<Change>();
        if let Ok(mut slot) = CHANGES.lock() {
            *slot = Some(sender);
        }
        let mut bridge = document::eval(BRIDGE_JS);
        let _ = bridge.send(natively_hidden());
        spawn(async move {
            while let Ok(webview_visible) = bridge.recv::<bool>().await {
                let change = set_hidden(HiddenReason::WebviewHidden, !webview_visible);
                if let Some(visible) = change.visible {
                    crate::telemetry_dashboard::page_visibility_changed(visible);
                }
            }
        });
        spawn(async move {
            while let Some(change) = changes.next().await {
                if let Some(hidden) = change.natively_hidden {
                    let _ = bridge.send(hidden);
                }
                if let Some(visible) = change.visible {
                    crate::telemetry_dashboard::page_visibility_changed(visible);
                }
            }
        });
    });

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let window = dioxus_desktop::use_window();
    dioxus_desktop::use_wry_event_handler(move |event, _target| {
        use dioxus_desktop::tao::event::Event;
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        use dioxus_desktop::tao::event::WindowEvent;
        let platform_event = match event {
            Event::Suspended => PlatformEvent::Suspended,
            Event::Resumed => PlatformEvent::Resumed,
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            Event::WindowEvent {
                event: WindowEvent::Resized(size),
                ..
            } => PlatformEvent::Resized {
                width: size.width,
                height: size.height,
                minimized: window.window.is_minimized(),
            },
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            Event::WindowEvent {
                event: WindowEvent::Focused(_),
                ..
            } => PlatformEvent::Focused {
                minimized: window.window.is_minimized(),
            },
            _ => return,
        };
        let Some((reason, hidden)) = hidden_update(platform_event) else {
            return;
        };
        let change = set_hidden(reason, hidden);
        if platform_event == PlatformEvent::Resumed {
            // A voice call's service the platform refused in the background.
            crate::native_voice_call::resumed();
        }
        // WebView2 keeps rendering and running timers at full rate while its
        // window is minimized unless told it is not visible.
        #[cfg(target_os = "windows")]
        if reason == HiddenReason::WindowMinimized && change.natively_hidden.is_some() {
            let _ = window.webview.set_visible(!hidden);
        }
        publish(change);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_only_when_no_reason_holds() {
        let set = HiddenSet::default();
        assert!(set.visible());
        let set = set
            .with(HiddenReason::AppInBackground, true)
            .with(HiddenReason::WebviewHidden, true);
        assert!(!set.visible());
        let set = set.with(HiddenReason::AppInBackground, false);
        assert!(!set.visible(), "the webview still reports hidden");
        assert!(
            !set.natively_hidden(),
            "the page is not told about the webview's own state"
        );
        assert!(set.with(HiddenReason::WebviewHidden, false).visible());
    }

    #[test]
    fn setting_a_reason_twice_is_idempotent() {
        let once = HiddenSet::default().with(HiddenReason::WindowMinimized, true);
        assert_eq!(once.with(HiddenReason::WindowMinimized, true), once);
        assert_eq!(
            once.with(HiddenReason::WindowMinimized, false),
            HiddenSet::default()
        );
        assert_eq!(
            HiddenSet::default().with(HiddenReason::WindowMinimized, false),
            HiddenSet::default()
        );
    }

    #[test]
    fn changes_name_only_what_moved() {
        let none = HiddenSet::default();
        let bg = none.with(HiddenReason::AppInBackground, true);
        assert_eq!(
            Change::between(none, bg),
            Change {
                visible: Some(false),
                natively_hidden: Some(true)
            }
        );
        let both = bg.with(HiddenReason::WebviewHidden, true);
        assert!(Change::between(bg, both).is_empty(), "already hidden");
        let webview_only = both.with(HiddenReason::AppInBackground, false);
        assert_eq!(
            Change::between(both, webview_only),
            Change {
                visible: None,
                natively_hidden: Some(false)
            }
        );
        assert_eq!(
            Change::between(webview_only, none),
            Change {
                visible: Some(true),
                natively_hidden: None
            }
        );
    }

    #[test]
    fn lifecycle_events_map_to_reasons() {
        assert_eq!(
            hidden_update(PlatformEvent::Suspended),
            Some((HiddenReason::AppInBackground, true))
        );
        assert_eq!(
            hidden_update(PlatformEvent::Resumed),
            Some((HiddenReason::AppInBackground, false))
        );
        assert_eq!(
            hidden_update(PlatformEvent::Resized {
                width: 0,
                height: 0,
                minimized: false
            }),
            Some((HiddenReason::WindowMinimized, true)),
            "Windows minimizes with a 0x0 resize"
        );
        assert_eq!(
            hidden_update(PlatformEvent::Resized {
                width: 1280,
                height: 800,
                minimized: true
            }),
            Some((HiddenReason::WindowMinimized, true)),
            "GTK keeps the size and reports iconified"
        );
        assert_eq!(
            hidden_update(PlatformEvent::Resized {
                width: 1280,
                height: 800,
                minimized: false
            }),
            Some((HiddenReason::WindowMinimized, false))
        );
        assert_eq!(
            hidden_update(PlatformEvent::Focused { minimized: false }),
            Some((HiddenReason::WindowMinimized, false)),
            "an unfocused window on screen still renders"
        );
    }

    /// The state as the event handler and the bridge drive it (on a cell of
    /// its own, so parallel tests never see the app's global hidden).
    #[test]
    fn signal_follows_platform_events() {
        let cell = AtomicU8::new(0);
        let visible = || HiddenSet(cell.load(Ordering::Acquire)).visible();
        let apply = |event| {
            let (reason, hidden) = hidden_update(event).unwrap();
            set_hidden_in(&cell, reason, hidden)
        };
        assert!(visible());
        let change = apply(PlatformEvent::Suspended);
        assert_eq!(
            change,
            Change {
                visible: Some(false),
                natively_hidden: Some(true)
            }
        );
        assert!(!visible());
        // The webview notices too; nothing new to publish.
        assert!(set_hidden_in(&cell, HiddenReason::WebviewHidden, true).is_empty());
        let change = apply(PlatformEvent::Resumed);
        assert_eq!(
            change,
            Change {
                visible: None,
                natively_hidden: Some(false)
            }
        );
        assert!(!visible(), "until the webview shows its page again");
        assert_eq!(
            set_hidden_in(&cell, HiddenReason::WebviewHidden, false).visible,
            Some(true)
        );
        assert!(visible());
        apply(PlatformEvent::Resized {
            width: 0,
            height: 0,
            minimized: false,
        });
        assert!(!visible());
        apply(PlatformEvent::Resized {
            width: 900,
            height: 700,
            minimized: false,
        });
        assert!(visible());
    }

    #[test]
    fn the_app_starts_visible() {
        assert!(page_visible());
        assert!(!natively_hidden());
    }

    #[test]
    fn bridge_script_reports_and_overrides_visibility() {
        // The page side is exercised in tests/native-page-visibility.test.cjs;
        // here only its contract with this module.
        assert!(BRIDGE_JS.contains("dioxus.send(!hidden)"));
        assert!(BRIDGE_JS.contains("await dioxus.recv()"));
        assert!(BRIDGE_JS.contains("\"visibilitychange\""));
    }
}
