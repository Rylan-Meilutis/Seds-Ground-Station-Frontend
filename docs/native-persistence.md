# Native connection and login storage

On Raspberry Pi/Linux, connection settings and preferences are in
`$XDG_DATA_HOME/gs26/storage.json`, or `~/.local/share/gs26/storage.json` when
XDG_DATA_HOME is not set to an absolute path. Remembered sessions are in the same
folder as `auth_session.json`. The location does not depend on the build version
or installation directory. Launching under a different account or data-directory
environment selects that account's separate store; use a consistent launch user
and environment across rebuilds.

Settings updates are serialized across threads and native app processes using
OS advisory locks on stable `.lock` sidecars. They are not PID files and need no
manual stale-lock cleanup: process exit releases the OS lock. Files are replaced
through same-directory temporaries, flushed before rename, and on Unix the parent
directory is flushed as well. Unix replacements use mode 0600. An interrupted
replacement does not truncate the previous complete file.

Invalid nonempty preference JSON is preserved rather than overwritten with an
empty map. A historical zero-byte settings file has no recoverable keys and can
be populated again by saving settings. Storage errors are recorded in the private
frontend log as an operation and OS error category, without values or tokens.

Signing out still clears the remembered session for that backend, including its
paired-token aliases. It leaves the backend address and other preferences in
place. Sessions remain scoped to the selected backend, and cached account data
never restores live command authority. Server expiry or revocation still requires
signing in again. Browser storage/profile configuration is separate from these
native files.

## Remembered sections

Every collapsible section (each `<details>` disclosure, and the Show/Hide
sections such as the DAQ signal generator) keeps whether it
is open across leaving and reopening its page and across app relaunch. One
mechanism does it, `RememberedDetails` in
`src/telemetry_dashboard/remembered_details.rs`; `tests/test_remembered_sections.py`
fails if a new disclosure bypasses it, has no stable id, or hides Abort or an
alert inside a section that could stay closed.

- Key: `gs26_section_open_v1.<section id>`, value `1` (open) or `0` (closed).
  No key means the section's default. Ids are written in code
  (`calibration.temperature`, `studio.rundown`); per-item disclosures add the
  item (`flight.fire_archive.fire.<fire id>`).
- Scope: the device. The choice is presentation only, so it is the same for
  every station and account on this device.
- Actions: the sections stay per operator and per mode (their order and
  defaults differ by mode), under
  `gs26_section_open_v1.actions.user_<username>.mode_<mode>.<section>`
  (`anonymous` without an account). The station's last reported mode is kept
  under `gs26_actions_last_mode_v1.<station URL>`, so after a relaunch the page
  shows that mode and the operator's choices before the first mode poll
  answers. Safety / Abort is never collapsible, whatever is stored.
- Where: the native apps keep the keys in `storage.json` (above). On iOS that is
  the app container's `Library/Application Support/gs26/storage.json`; on
  Android the app's files directory, `files/gs26/storage.json`. The WebView's
  own storage is not used for them, so the WebView's data store does not
  matter. The web build keeps them in the page origin's `localStorage`.
- Demo and replay (a local station) write to the scratch overlay like every
  other preference: choices made there last until the local station closes.
- Reset local app data clears them with everything else.

## Desktop window

The macOS, Windows and Linux apps open **maximised** the first time. After
that they reopen the way the window was left: maximised again, or at the
un-maximised size and position the operator gave it. Phones, tablets and the
web build are unchanged. `--fullscreen` on the command line still wins over
both. There is no setting for it. Reset local app data deletes the saved
entry, but the running window is recorded again when it next moves, resizes
or closes.

- Key: `gs26_window_v1` in `storage.json` (above), a JSON object
  `{"maximized": bool, "position": [x, y], "width": w, "height": h}`. The size
  is the window's content in logical pixels (the same on any display scale).
  The position is in the system's desktop coordinates: points on macOS,
  physical pixels on Windows and Linux. It is the corner the window is
  created from, so a relaunch lands exactly where the window was: the content
  area's top-left on macOS (below the title bar), the outer frame's top-left
  on Windows and Linux. On macOS the content size is read from the window
  frame minus the title bar, because the webview replaces the view whose size
  tao reports. Wayland reports no window position, so there only the size is
  kept.
- Only the un-maximised geometry is stored: maximising keeps the last normal
  size and place, so leaving maximised after a relaunch lands there. A
  minimised or fullscreen window changes nothing. macOS has no separate
  maximised state: tao reports a zoomed window (green button, or a frame
  exactly equal to the screen's usable area) as maximised; a window dragged
  to nearly full screen is saved as a normal window.
- Saved shortly (0.6 s) after the window stops moving or resizing, when it
  closes and when the app quits (Cmd-Q). It is a device setting, not a station one: it is also saved during a
  demo or replay (it bypasses the local-station scratch overlay).
- On launch the saved place is checked against the monitors connected now.
  If the middle of the title bar is on no monitor (a monitor was unplugged,
  the window was dragged above the top edge), or the size is larger than that
  monitor, or the entry is missing or unreadable, the app opens maximised on
  the primary monitor with a default un-maximised size (1280 x 800, at most
  80 % of the monitor, centred). A restored size is never smaller than
  480 x 360.
- Code: `src/window_state.rs` (the decision is the pure `decide`, tested in
  `src/window_state_tests.rs`); `src/main.rs` creates the event loop before
  the window so the monitors are known, and `src/app.rs` starts the saver.
  The vendored dioxus-desktop is unchanged: its own debug-build window file
  only applies when no size and position are given, and the app always gives
  both.
