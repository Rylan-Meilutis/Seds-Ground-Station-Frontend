# GroundStation iOS scroll-update patch

Source: crates.io Tao 0.34.8, retaining upstream licenses and source.
The original functional patch changes src/platform_impl/ios/event_loop.rs.
Additional macOS maintenance removes unused private helpers/state, uses typed
NSEvent/NSWindow constants and NSURL pasteboard reads, and removes unnecessary
unsafe blocks. The public windowing API and iOS tracking-mode behavior remain.

The three control-flow observers use common modes, like Tao's existing event
source and wakeup timer, so UITrackingRunLoopMode does not starve user events
and redraws while a scroll is active. Mode entry is a no-op rather than a panic;
normal wakeup/before-waiting transitions remain unchanged.

Reference: https://developer.apple.com/documentation/corefoundation/cfrunloop

Device validation: hold and drag a long dashboard page for at least 30 seconds
while receiving changing telemetry; confirm the clock and readings continue,
release into momentum scrolling, repeat in both directions, and background/resume.
Also test modal presentation during scrolling for nested run-loop regressions.
An iOS compile check alone does not validate this behavior. Re-evaluate this patch
on every Tao/Dioxus update and remove it once the upstream dependency handles
tracking mode.

## Linux main-context channels

Window requests and X11 device events use `async_channel::unbounded`, with
nonblocking `try_send` producers and `MainContext::spawn_local` consumers. This
replaces the deprecated GLib Sender/Receiver API rather than suppressing warnings.
GTK callbacks remain on their owning main-context thread, and FIFO delivery and
closed-channel handling are preserved. A consumer yields at idle priority after
every 64 events so a sustained producer cannot monopolize the GTK main loop.

Headless main-context tests exercise cross-thread wakeup, FIFO bursts, channel
closure, callback cancellation and fairness. Compile/test both default X11 and
`--no-default-features --features rwh_06` Linux configurations when updating this patch.

Validated on ARM64 Linux with Rust 1.99.1: all five tests pass under Xvfb,
including actual cross-thread GTK window updates. Without X11, four channel
tests pass (the display test is intentionally ignored). Neither build emits
compiler warnings. macOS and WebAssembly frontend checks also pass.

```sh
xvfb-run -a cargo test --manifest-path vendor-tao/Cargo.toml --lib platform_impl::platform::channel::tests -- --include-ignored --test-threads=1
cargo test --manifest-path vendor-tao/Cargo.toml --no-default-features --features rwh_06 --lib platform_impl::platform::channel::tests -- --test-threads=1
```

## iOS scene lifecycle

A physical iOS 27.0.1 crash from build 36 stopped in UIKit's
`_UIApplicationEvaluateRuntimeIssueForNoSceneLifecycleAdoption` before the first
Dioxus render. The matching executable UUID and launch milestones establish this
as a native scene-lifecycle failure, not a Rust panic or telemetry failure.

The iOS implementation registers `TaoSceneDelegate` as a `UIWindowSceneDelegate`.
The bundle patcher declares one application `UIWindowScene`, with multiple scenes
disabled. Tao starts its event loop when that scene connects, attaches windows to
it before showing them, and forwards scene activation, suspension, URL and
universal-link events. App termination remains application-scoped. Reconnecting
the single scene reuses existing windows instead of re-running launch.

The manifest and implementation must ship together. Merely setting a plist key
or suppressing the runtime diagnostic does not supply the required lifecycle.
Reference: https://developer.apple.com/documentation/uikit/transitioning-to-the-uikit-scene-based-life-cycle

Qualification requires an actual iOS 27 device launch through `app_rendered`,
background/resume, rotation, and foreground relaunch. Device/simulator Mach-O
checks and plist idempotence tests remain required before signing; they do not
replace physical validation.

## iOS opened-document security scope

`handle_deep_link` (src/platform_impl/ios/view.rs) calls
`startAccessingSecurityScopedResource` on a file URL before turning it into
`Event::Opened`. The app declares `LSSupportsOpeningDocumentsInPlace`, so a
`.gsreplay` opened from Files or iCloud Drive arrives as a URL to the
original document, readable only through that URL object's security scope; a
path rebuilt from the event's `url::Url` cannot regain it. The access is kept
for the process, since the app reads the file once, at once. Copied (Inbox)
files and ordinary links return NO, harmlessly. See docs/replay-bundle.md,
"Opening files from other apps".

Device validation: open a bundle stored in iCloud Drive and one in "On My
iPhone" from Files, with the app closed and running; both must reach the
offline replay view.

## Android monitor size before API 30

`MonitorHandle::size` called `WindowManager.getCurrentWindowMetrics`, which
exists from API 30; on Android 7-10 the Java call threw and the `unwrap`s
panicked during `dioxus_desktop::launch`, so the app never rendered (found by
the API 24 launch smoke test, scripts/android_launch_smoke.py). The patch tries
the API 30 call, clears the Java exception, falls back to
`Display.getRealSize` (API 17+), and returns 0x0 rather than panicking if JNI
fails. Re-check on every Tao update; remove once upstream handles old APIs.

## iOS scene connection with nil URL contexts

A plain launch calls `scene:willConnectToSession:options:` with nil
`URLContexts`, and `userActivities` can be nil too. Messaging nil is a no-op in
release builds, but objc2's debug checks panic ("messsaging objectEnumerator to
nil"), and a panic inside an `extern "C"` delegate callback cannot unwind, so a
debug build aborted at launch. `for_each_object` in `platform_impl/ios/view.rs`
returns early for a nil collection; `scene_connect` and `scene_continue` also
return on nil options or activity. `tests/test_vendor_tao_ios_nil.py` keeps the
scene callbacks from messaging a collection directly.

Device validation: launch a debug build on the iPhone simulator with no URL,
then open a file the app accepts (e.g. a shared recording) from Files so a
scene connects with URL contexts.
