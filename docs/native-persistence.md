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
sections such as the DAQ signal generator and Recovery search) keeps whether it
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
