//! Desktop window size and position across launches (macOS, Windows, Linux;
//! docs/native-persistence.md, "Desktop window").
//!
//! The first launch opens maximised. After that the app reopens the way it
//! was left: maximised again, or at the un-maximised size and position the
//! operator gave it. A saved place that no current monitor shows, a size
//! larger than its monitor, or an unreadable entry falls back to maximised on
//! the primary monitor. `--fullscreen` wins over all of it.
//!
//! Units: sizes are logical pixels (independent of the display scale). The
//! position is in the platform's desktop coordinates: logical points on macOS
//! (the system's own coordinate space across displays), physical pixels on
//! Windows and Linux (the space window managers use there). Monitors are
//! described in the same desktop coordinates, so the checks compare like with
//! like on mixed-DPI and multi-monitor setups.
//!
//! Frames: the position saved is the one the window builder takes back, so
//! a relaunch lands exactly where the window was ([`geometry_to_save`]). On
//! macOS tao creates the window from its content rectangle, so the content
//! (inner) top-left is saved; on Windows and Linux the builder places the
//! outer frame, so the outer top-left is saved. On macOS the webview replaces
//! tao's content view, after which tao's `inner_size` keeps reporting the
//! creation size, so the content size is taken from the window frame minus
//! the title bar instead.
//!
//! The decision is [`decide`], a pure function; [`use_window_state_saver`]
//! records the window while it runs.

use serde::{Deserialize, Serialize};

/// The app's per-user preference key (in `storage.json`).
pub(crate) const STORAGE_KEY: &str = "gs26_window_v1";

/// Smallest restored window, logical pixels.
pub(crate) const MIN_WIDTH: f64 = 480.0;
pub(crate) const MIN_HEIGHT: f64 = 360.0;
/// Un-maximised size used when nothing usable is saved, logical pixels
/// (never more than [`DEFAULT_MONITOR_SHARE`] of the monitor).
const DEFAULT_WIDTH: f64 = 1280.0;
const DEFAULT_HEIGHT: f64 = 800.0;
const DEFAULT_MONITOR_SHARE: f64 = 0.8;
/// The point that must be on a monitor: the middle of the window's top edge,
/// this far down (desktop units per logical pixel times this), where the
/// title bar is grabbed.
const TITLE_PROBE: f64 = 16.0;

/// What is stored: whether the window was maximised, and its un-maximised
/// geometry (never the maximised one).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedWindow {
    pub maximized: bool,
    /// Outer top-left in desktop coordinates; absent where the platform does
    /// not report window positions (Wayland).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<(i32, i32)>,
    /// Inner (content) size, logical pixels.
    pub width: f64,
    pub height: f64,
}

/// One monitor in desktop coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Monitor {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Desktop units per logical pixel: 1 on macOS, the monitor's scale
    /// factor on Windows and Linux.
    pub scale: f64,
}

impl Monitor {
    fn logical_size(&self) -> (f64, f64) {
        let scale = if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        };
        (self.width as f64 / scale, self.height as f64 / scale)
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x as f64
            && y >= self.y as f64
            && x < self.x as f64 + self.width as f64
            && y < self.y as f64 + self.height as f64
    }
}

/// The un-maximised geometry the window is created with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RestoreRect {
    pub position: Option<(i32, i32)>,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LaunchMode {
    Fullscreen,
    Maximized,
    Normal,
}

/// How the window opens: its mode, and the un-maximised geometry it returns
/// to when the operator leaves maximised or fullscreen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Launch {
    pub mode: LaunchMode,
    pub restore: RestoreRect,
}

impl Launch {
    /// What is stored before the window reports anything itself.
    pub(crate) fn as_saved(&self) -> SavedWindow {
        SavedWindow {
            maximized: self.mode != LaunchMode::Normal,
            position: self.restore.position,
            width: self.restore.width,
            height: self.restore.height,
        }
    }
}

/// Reads a stored entry; anything unreadable or implausible is `None`.
pub(crate) fn parse(stored: &str) -> Option<SavedWindow> {
    let saved: SavedWindow = serde_json::from_str(stored).ok()?;
    let plausible = |v: f64| v.is_finite() && v > 0.0 && v < 1.0e6;
    (plausible(saved.width) && plausible(saved.height)).then_some(saved)
}

/// The launch decision: `stored` is the saved entry (if any), `monitors` the
/// current monitors and `primary` the primary one, all in desktop
/// coordinates. With no monitor information the saved geometry is trusted.
pub(crate) fn decide(
    stored: Option<&str>,
    fullscreen: bool,
    monitors: &[Monitor],
    primary: Option<Monitor>,
) -> Launch {
    let primary = primary.or_else(|| monitors.first().copied());
    let fallback = default_restore(primary);
    let mode_or = |mode| {
        if fullscreen {
            LaunchMode::Fullscreen
        } else {
            mode
        }
    };
    let Some(saved) = stored.and_then(parse) else {
        return Launch {
            mode: mode_or(LaunchMode::Maximized),
            restore: fallback,
        };
    };
    let restore = RestoreRect {
        position: saved.position,
        width: saved.width.max(MIN_WIDTH),
        height: saved.height.max(MIN_HEIGHT),
    };
    let fits = |monitor: &Monitor| {
        let (width, height) = monitor.logical_size();
        restore.width <= width && restore.height <= height
    };
    let usable = if monitors.is_empty() {
        true
    } else {
        match restore.position {
            Some(position) => showing_monitor(position, restore.width, monitors)
                .is_some_and(|monitor| fits(&monitor)),
            None => primary.as_ref().is_none_or(fits),
        }
    };
    if !usable {
        return Launch {
            mode: mode_or(LaunchMode::Maximized),
            restore: fallback,
        };
    }
    let mode = if saved.maximized {
        LaunchMode::Maximized
    } else {
        LaunchMode::Normal
    };
    Launch {
        mode: mode_or(mode),
        restore,
    }
}

/// The monitor under the middle of the window's title bar, if any.
fn showing_monitor(position: (i32, i32), width: f64, monitors: &[Monitor]) -> Option<Monitor> {
    monitors.iter().copied().find(|monitor| {
        let scale = if monitor.scale.is_finite() && monitor.scale > 0.0 {
            monitor.scale
        } else {
            1.0
        };
        let x = position.0 as f64 + width * scale / 2.0;
        let y = position.1 as f64 + TITLE_PROBE * scale;
        monitor.contains(x, y)
    })
}

/// Which window frame the platform's window builder positions, and so which
/// one is saved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PositionFrame {
    /// The content (inner) top-left: macOS.
    Inner,
    /// The outer frame's top-left: Windows and Linux.
    Outer,
}

/// What the running window reports: positions in desktop coordinates, sizes
/// in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Observed {
    pub outer_position: Option<(i32, i32)>,
    pub inner_position: Option<(i32, i32)>,
    pub outer_size: (f64, f64),
    pub inner_size: (f64, f64),
}

/// The un-maximised geometry to store for `observed`, in the frame the
/// builder takes back. With [`PositionFrame::Inner`] (macOS, where desktop
/// units are logical points) the content height is the frame height minus
/// the title bar (inner top minus outer top) and the width is the frame
/// width, because the reported inner size is stale there.
pub(crate) fn geometry_to_save(observed: Observed, frame: PositionFrame) -> RestoreRect {
    match frame {
        PositionFrame::Outer => RestoreRect {
            position: observed.outer_position,
            width: observed.inner_size.0,
            height: observed.inner_size.1,
        },
        PositionFrame::Inner => {
            let (width, height) = match (observed.outer_position, observed.inner_position) {
                (Some(outer), Some(inner)) => {
                    let title_bar = f64::from(inner.1 - outer.1).max(0.0);
                    (observed.outer_size.0, observed.outer_size.1 - title_bar)
                }
                _ => observed.inner_size,
            };
            RestoreRect {
                position: observed.inner_position,
                width,
                height,
            }
        }
    }
}

/// A default un-maximised size, centred on `monitor` when one is known.
fn default_restore(monitor: Option<Monitor>) -> RestoreRect {
    let Some(monitor) = monitor else {
        return RestoreRect {
            position: None,
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
        };
    };
    let (monitor_width, monitor_height) = monitor.logical_size();
    let width = DEFAULT_WIDTH
        .min(monitor_width * DEFAULT_MONITOR_SHARE)
        .max(MIN_WIDTH);
    let height = DEFAULT_HEIGHT
        .min(monitor_height * DEFAULT_MONITOR_SHARE)
        .max(MIN_HEIGHT);
    let scale = monitor.width as f64 / monitor_width.max(1.0);
    let x = monitor.x as f64 + ((monitor.width as f64 - width * scale) / 2.0).max(0.0);
    let y = monitor.y as f64 + ((monitor.height as f64 - height * scale) / 2.0).max(0.0);
    RestoreRect {
        position: Some((x.round() as i32, y.round() as i32)),
        width,
        height,
    }
}

#[cfg(all(
    not(target_arch = "wasm32"),
    any(target_os = "macos", target_os = "windows", target_os = "linux")
))]
pub(crate) use desktop::*;

#[cfg(all(
    not(target_arch = "wasm32"),
    any(target_os = "macos", target_os = "windows", target_os = "linux")
))]
mod desktop {
    use super::*;
    use dioxus::prelude::*;
    use dioxus_desktop::tao::dpi::{LogicalPosition, LogicalSize, PhysicalPosition};
    use dioxus_desktop::tao::monitor::MonitorHandle;
    use dioxus_desktop::tao::window::{Fullscreen, Window, WindowBuilder};
    use futures_util::StreamExt;
    use std::sync::Mutex;

    /// Wait for the window to stop changing before saving it: the platform
    /// reports a drag or a resize as many events, and on Linux the maximised
    /// state can arrive after the size that goes with it.
    const SAVE_DEBOUNCE_MS: u64 = 600;

    /// What the next save writes; seeded with the launch decision so a window
    /// that only ever was maximised keeps its un-maximised geometry.
    static CURRENT: Mutex<Option<SavedWindow>> = Mutex::new(None);

    fn monitor(handle: &MonitorHandle) -> Monitor {
        let position = handle.position();
        let size = handle.size();
        let scale = handle.scale_factor();
        if cfg!(target_os = "macos") {
            let position = position.to_logical::<f64>(scale);
            let size = size.to_logical::<f64>(scale);
            Monitor {
                x: position.x.round() as i32,
                y: position.y.round() as i32,
                width: size.width.round() as u32,
                height: size.height.round() as u32,
                scale: 1.0,
            }
        } else {
            Monitor {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
                scale,
            }
        }
    }

    /// Decides how the window opens from the stored entry and the monitors
    /// the event loop sees, before the window exists.
    pub(crate) fn launch_for(
        monitors: impl Iterator<Item = MonitorHandle>,
        primary: Option<MonitorHandle>,
        fullscreen: bool,
    ) -> Launch {
        let monitors: Vec<Monitor> = monitors.map(|m| monitor(&m)).collect();
        let primary = primary.map(|m| monitor(&m));
        let stored = crate::telemetry_dashboard::get_device_string(STORAGE_KEY);
        let launch = decide(stored.as_deref(), fullscreen, &monitors, primary);
        if let Ok(mut current) = CURRENT.lock() {
            *current = Some(launch.as_saved());
        }
        launch
    }

    /// Applies the decision to the window builder. The restore geometry is
    /// always set, so leaving maximised or fullscreen lands somewhere sane.
    pub(crate) fn apply(mut window: WindowBuilder, launch: &Launch) -> WindowBuilder {
        window = window.with_inner_size(LogicalSize::new(
            launch.restore.width,
            launch.restore.height,
        ));
        if let Some((x, y)) = launch.restore.position {
            window = if cfg!(target_os = "macos") {
                window.with_position(LogicalPosition::new(x, y))
            } else {
                window.with_position(PhysicalPosition::new(x, y))
            };
        }
        match launch.mode {
            LaunchMode::Fullscreen => window.with_fullscreen(Some(Fullscreen::Borderless(None))),
            LaunchMode::Maximized => window.with_maximized(true),
            LaunchMode::Normal => window,
        }
    }

    /// The frame tao's window builder positions on this platform.
    const BUILDER_FRAME: PositionFrame = if cfg!(target_os = "macos") {
        PositionFrame::Inner
    } else {
        PositionFrame::Outer
    };

    /// A physical position in desktop coordinates (see the module notes).
    fn desktop_position(position: PhysicalPosition<i32>, scale: f64) -> (i32, i32) {
        if cfg!(target_os = "macos") {
            let position = position.to_logical::<f64>(scale);
            (position.x.round() as i32, position.y.round() as i32)
        } else {
            (position.x, position.y)
        }
    }

    fn observe(window: &Window) -> Observed {
        let scale = window.scale_factor();
        let outer_size = window.outer_size().to_logical::<f64>(scale);
        let inner_size = window.inner_size().to_logical::<f64>(scale);
        Observed {
            outer_position: window
                .outer_position()
                .ok()
                .map(|position| desktop_position(position, scale)),
            // Only the inner frame is saved on macOS; Windows' inner_position
            // panics when the window cannot report it, so it is not asked.
            inner_position: (BUILDER_FRAME == PositionFrame::Inner)
                .then(|| window.inner_position().ok())
                .flatten()
                .map(|position| desktop_position(position, scale)),
            outer_size: (outer_size.width, outer_size.height),
            inner_size: (inner_size.width, inner_size.height),
        }
    }

    /// Folds the window's current state into what is saved. Minimised and
    /// fullscreen windows change nothing; a maximised one keeps the last
    /// un-maximised geometry.
    fn record(window: &Window) {
        if window.is_minimized() || window.fullscreen().is_some() {
            return;
        }
        let Ok(mut current) = CURRENT.lock() else {
            return;
        };
        let mut saved = current.unwrap_or(SavedWindow {
            maximized: false,
            position: None,
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
        });
        if window.is_maximized() {
            saved.maximized = true;
        } else {
            let restore = geometry_to_save(observe(window), BUILDER_FRAME);
            saved.maximized = false;
            saved.position = restore.position;
            saved.width = restore.width;
            saved.height = restore.height;
        }
        *current = Some(saved);
    }

    /// Writes the recorded state to the per-user store.
    fn save() {
        let saved = CURRENT.lock().ok().and_then(|current| *current);
        if let Some(saved) = saved
            && let Ok(json) = serde_json::to_string(&saved)
        {
            crate::telemetry_dashboard::set_device_string(STORAGE_KEY, &json);
        }
    }

    /// Records the app window while it runs: debounced after moves, resizes
    /// and maximise changes (tao reports a user's drag-resize as `Resized`
    /// and a drag as `Moved`), and at once when it closes or the app quits.
    pub(crate) fn use_window_state_saver() {
        let context = dioxus_desktop::use_window();
        let changes = use_hook({
            let context = context.clone();
            move || {
                let (sender, mut receiver) = futures_channel::mpsc::unbounded::<()>();
                spawn(async move {
                    while receiver.next().await.is_some() {
                        loop {
                            crate::telemetry_dashboard::sleep_ms(SAVE_DEBOUNCE_MS).await;
                            let mut more = false;
                            while receiver.try_recv().is_ok() {
                                more = true;
                            }
                            if !more {
                                break;
                            }
                        }
                        record(&context.window);
                        save();
                    }
                });
                sender
            }
        });
        dioxus_desktop::use_wry_event_handler(move |event, _target| {
            use dioxus_desktop::tao::event::{Event, WindowEvent};
            match event {
                Event::WindowEvent {
                    window_id, event, ..
                } if *window_id == context.window.id() => match event {
                    WindowEvent::Resized(_)
                    | WindowEvent::Moved(_)
                    | WindowEvent::ScaleFactorChanged { .. } => {
                        let _ = changes.unbounded_send(());
                    }
                    WindowEvent::CloseRequested => {
                        record(&context.window);
                        save();
                    }
                    _ => {}
                },
                // Quitting the app (Cmd-Q) ends the loop without a close
                // request; the window still answers here.
                Event::LoopDestroyed => {
                    record(&context.window);
                    save();
                }
                _ => {}
            }
        });
    }
}

#[cfg(test)]
#[path = "window_state_tests.rs"]
mod tests;
