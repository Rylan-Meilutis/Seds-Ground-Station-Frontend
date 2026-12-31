# UBSEDS Ground Station Frontend

This repository contains the Dioxus-based frontend for the UBSEDS ground station UI.

## Settings and calibration

The account page is one page, opened from **Sign in** (signed out) or
**Account** (signed in) in the sidebar, or from the **Account** row in
**Settings → Client**: the same page either way. It opens above the current
page (and above Settings), filling the screen on a phone. It shows who is
signed in and whether the account can send commands, **Sign in** / **Sign
out**, and, on a station's dashboard, **This device** for the proximity lock.
Close, Escape, a tap outside it or the system Back close it, and so does
signing in or out; the page under it stays as it was. Settings keeps only the row that opens it. A station
that requires sign-in to view its data opens the sign-in screen first. Tab
and Shift+Tab move the visible focus outline between the two fields in
either form.

If a sign-in fails, the previous session stays active until the station reports
otherwise. Changing stations discards outstanding replies from the prior station.

When a session expires, the app checks guest access again. A public station
keeps the dashboard open and offers **Signed out — sign in again**. Changes
to your permissions refresh the page list in place. A page that you can no
longer view closes. A station update prompts the app to check the session
again. If that read fails, the next regular check for the same login picks up
the update, including changes to individual permissions like deleting saved
data. The app refreshes setting labels and confirmation requirements with
the account. While waiting, it asks for confirmation for any station setting
whose current requirements are unknown.

A paused recording keeps its position while the app reloads its data.
If its duration has changed, the cursor stops at the new end.

An open Ground Station Settings page reloads the settings you can access.
Signing in again starts a fresh editor. A delayed reply from an earlier
login or retry cannot replace the current settings list.

**Tools → Antenna aim** opens
alignment. With voice access, **Tools → Mic controls** opens the existing voice
panel below the header. Closing it keeps your voice connection.

**Settings → Client → Tools** chooses which tools the Tools menu shows and in
what order. Each tool has a switch and ↑/↓ buttons to move it; the row says
what the tool uses while open (motion sensors, location, the microphone, a
timer). A tool that is off is gone from the menu, and its view never opens, so
it uses no sensor, location, microphone or timer. Switching off an open tool
closes it; switching off Split view leaves one pane. **Reload** is always on:
its row says so instead of showing a switch. **Antenna aim** needs a working
compass (motion sensors) on the device and uses the device's location when it
has one. The app listens for one orientation reading for up to 3 s at start
(iPhone and iPad report only after a permission tap, so when no reading came a
touch device offering that permission counts); without a compass Antenna aim
has neither a switch nor a menu entry. Defaults depend on the device: phones start with
Split view off (a phone is never wide enough for it), tablets and desktops with
every tool on; Mic controls and, where offered, Antenna aim start on
everywhere. The choice is kept on this device; **Reset to defaults** appears
once something differs from the defaults. Change station stays under
**Settings → Client → Station**. Abort, launch controls and anything that
sends a command or changes the station are never tools and cannot be switched
off.

**Settings → Client → About** shows version information and credits. The cards fit the available Settings width, including on phones with enlarged text.
Installed apps offer **Change station** under **Settings → Client → Station**. Select the
new target in the connection screen. **Settings → Client → General → Appearance
→ App icon** selects the icon on this device. [App icons](docs/app-icons.md)

Layout buttons, theme names and app icon names wrap when you enlarge the text. **Theme** is a grid of cards, one per theme (the Ground Station's own theme and the built-in themes). Each card previews that theme's background, card, text, accent and status colours, taken from the theme definitions themselves. The current theme is checked. The grid is a radio group: arrow keys move and choose, and Enter or Space chooses. **App icon** shows only where the system can change the app icon: never in a browser, and not on a device that reports it cannot.

Settings has two scopes. **Client** contains presentation, units, navigation,
maps, local history and cache preferences; existing user-account synchronization
is unchanged. **Ground Station** contains shared fill targets and cutoff source,
automatic zeroing, simulator weather sources, the DAQ loadcell input selector,
GSE limits, plumbing configuration, station clocks and paired-setting conflicts.
Station editors retain backend permissions, interlocks and explicit save controls.
The DAQ input selector is no longer duplicated in Data or Calibration. Loadcells
shows one input control per setting the station lists in `GET /api/calibration/inputs`
(today the 50 kg and the 1000 kg input), with the station's labels and choices.

Ground Station shows the station’s choices in their listed categories.
Readers see the current value. **Default** marks the option the station uses
when no selection is saved. The info button lists option names, IDs and
reasons for unavailable options. When the station grants editing, choose a
button or use the drop-down. If the station requires confirmation, review the
current and new choices and what the change affects. Choices with the same
name show their positions in the list. The new value appears after the station
accepts the change. A refusal keeps the last confirmed value. **Reload**
reads the current list again.

Settings is organised as pages, like a phone's own settings. On a station's dashboard the first page is the choice between **Client** and **Ground Station**. Away from a station, Settings opens straight on the Client list. Each side is a short list of single-line rows (icon and title) in groups with small headings. Client: Account and General; Device (Layout, Tools, Map, Keyboard, Watch); Data and telemetry (Telemetry, Data, History); App (Station, Maintenance, About). Ground Station: Fill & launch and Motor; Hardware; Flight and weather; Station; Administration. A row whose page has several parts has a caret (˅) that lists them in place; a part opens the page at that part. A row's tooltip names what the page holds.

On a phone each row opens its page. One thin header row holds Back (‹), the path (for example Settings › Client › General) and Close. Back, Escape and the system Back (Android's back gesture, a browser's Back button, and in the iOS and Android apps a swipe from the left edge: [Swipe from the edge to go back](docs/edge-swipe-back.md)) go up one level; on the first page they close Settings. On a wide window (900 px or more) the side's list stays on the left with the open page on the right. Entering a side opens no page by itself, on either side: the list shows nothing selected and the page area says "Pick a page" until a row is picked. There Back is not shown: "Settings" in the path returns to the choice, and Escape and the system Back still go up one level. A row in the list that leaves a page with typed values that are not saved asks first, like Back.

Close returns to the page Settings was opened from. Settings opens on its first page every time, unless **Settings → Client → General → Reopen Settings where I left off** is on. That keeps the open page for the next open while the app runs, but not across a restart (off by default). Settings stays open while the app is in the background. A station connection that starts or ends while Settings is open applies the next time Settings opens. Typed values that are not saved are never dropped silently: Back, the path, Close and a tap outside Settings ask first ("Keep editing" is the default). Once the station has reported one, a footnote on the first page names its operating mode. Where settings are kept is noted once, under **Settings → Client → Maintenance → Storage**: Client settings on this device, Ground Station settings on the station, shared by every client.

The
Ground Station categories are **Fill & launch** (flight profile, fill targets,
fill system supply), **Loadcells** (automatic zeroing, DAQ input,
fill cutoff source, MCP3564R reference), **Sequences & limits**, **Flight**,
**Motor** (motor file, grain, FlightForge version),
**Network & clocks**, **Safety**, **Mode** and, for administrators, **Users and
permissions**, **Station pairing**, **Station locations** (the pad and the FC launch
site), **Sequence access**, **Physical panel** and **Station power**, each with its
controls on its own page (there is no separate administration console; dashboard
views are arranged in Client settings → Layout); a setting has one home. For ordinary settings, only the settings the signed-in account may change are
shown: the station serves each setting's required permission and the account's
answer (`GET /api/station/settings/access`), a setting the account may not change
is not shown at all (no read-only, disabled or "needs permission" row) and a
category left empty is not listed; an administrator sees everything. A control
the account may change but the station's state or the header's Actions Disabled
toggle blocks stays visible, disabled, with its reason beneath it ("Apply
unavailable: Actions Disabled is on (header toggle)."), and so does an option it
may not pick within a select.

Settings are not actions: the header's **Actions Disabled** toggle (and the
station's board-recovery lock) blocks only commands to hardware such as re-zero
and captures. **Save fill targets** and the GSE sequences and limits need only
command permission while no sequence runs (the station's phase is Startup, Idle
or Landed); while a fill, an armed vehicle, an abort, Launch or flight is under
way, or before the station has reported its phase, they stay behind Actions,
with the reason shown. The station enforces the same. Every other setting
(automatic zero, load-cell
inputs, fill cutoff loadcell, DAQ reference, calibration, planner, weather,
clocks, station parameters, administration) needs only the account's permission;
the station still refuses input and calibration changes during a fill or launch
sequence, a zero capture or a recording. A setting that matters asks first: a
dialog names the setting, the current and new value and what the change affects
(the station's `affects` text); **Cancel** is focused, Enter, Space, Tab and
Escape never confirm, and only a pointer press on **Change setting** does. The
station logs each confirmed change with the user, this device's name and the old
and new value. Each station setting declares its level (`confirm`) in the
station's settings list; app-local settings declare theirs in one table
(`src/telemetry_dashboard/settings/setting_confirm.rs`): per-device display
preferences (theme, layout, map layers, units, filters) apply at once, the device
name asks first.

In **Settings → Ground Station → Station locations** every saved position (GroundStation,
RRLS, Pad, the FC **Launch site** and the manual Rocket position) has **Use this
device’s location** (one location request, the browser's or system's permission,
the accuracy shown in the row) and is saved to the station with **Save
positions**. The pad is the proximity lock's centre. A changed launch site is
confirmed first (what the FC is sent, where it came from and its accuracy); it
needs an altitude above sea level, and **Clear** returns the FC to its compiled
default.

Equipment values set ahead of an operation, such as the N2 and N2O regulator set
pressures and the N2 bottle pressure, come from the station as a generic list
(`GET /api/station/parameters`, [backend-api.md](docs/backend-api.md#get-apistationparameters)).
Before an operation, open **Settings → Ground Station → Fill & launch**, read the
regulator dials and the bottle gauge, enter them in the **Fill system supply**
card and press **Save**; the (i) button beside each value says what uses it.
Values outside the station's range are flagged before anything is sent, **Use
default** returns a value to the station's default, and accounts without command
permission do not see the card at all (Settings → Ground Station lists only the settings
the account may change, as the station says in `GET /api/station/settings/access`). A parameter the station adds appears in the
section it names without a UI change. When a fill target or GSE set point is above its
regulator's set pressure the station warns, and the section it names shows the
station's words with both values ("N2 fill target 1100 psi is above the N2
regulator set pressure 1000 psi; it can't be reached."); the open page re-reads
the list every 2 s, so the warning follows either value. It is a warning only.

Calibration keeps sensor selection, guided capture, points and fit review together.
Advanced fitting tools and temperature diagnostics are secondary sections.
Changing the page layout does not alter captured samples or calibration math.

Sequence buttons illuminate from fresh backend progress, independently of whether
the button can be pressed again. In-progress, paused and completed observations
have text labels; loss of status clears the indication. Sending a request does
not establish sequence completion or a physical valve position.

Operating mode selection belongs in **Settings → Ground Station → Mode**.
Its optional [backend-defined mode API](docs/station-modes.md) accepts custom IDs,
labels and explicit mode/Simulation pairs without SEDS board names or recovery endpoints.
Simulation is an independent draft; actual telemetry and actions use the backend-reported domain. A backend
that cannot actually switch modes displays its current mode with disabled change
controls; selecting a label never changes hardware policy.

### Motor

**Settings → Ground Station → Motor** shows the file and grain the station reports in use, including when it uses a default. The station supplies the option names and marks its defaults. For each choice the signed-in station response determines whether editing is available. Readers see the current value and the reason for read-only access. A change opens a confirmation showing the current and proposed choices and what the change affects. Cancel has initial focus. The app records the confirmation after the station accepts the change.

Below the Motor settings, **File details** lists the supplied source and provider build, including a release and short commit when available. It shows the first 12 characters of the file’s SHA-256. **Copy full hash** copies the full digest and **Details** reveals it. This device remembers the disclosure state. If the station declines a prediction, its reason appears above the available details.

## Checklists

On narrow screens with larger text, the page name can appear below the toolbar, also for an operator whose toolbar shows ABORT; it is never cut off. The navigation, ABORT and Tools buttons stay on the toolbar row. Checklist names and the buttons for managing and reading lists expand when their captions need another line.

A checklist marked as required before launch includes the station’s short
grain summary. When file information is available, **View file details**
opens the Motor section in Ground Station settings. Following this link
preserves checklist progress and the saved station choices.

Checklists is available when you sign in with permission to view station data.
This covers reading lists and updating progress. Signing a checklist requires
separate permission. Only an administrator can edit templates or resolve conflicts.

If your permissions change while you still have administrator access, you
can copy an unsaved checklist name. Cancel and reopen the template before
saving edits. Signing out or losing access clears the draft.

In **Checklists**, choose **Read only** to browse the station’s lists without changing them.
Choose a list to see its items in the station’s order with their recorded status. If two
lists share a name, the picker numbers the later ones in the station’s order ("Name (2)"). When the text is large or
the screen is narrow, the list buttons, selected name and conflict status wrap onto more lines.
**Update progress** returns to the
existing check, sign-off and administration controls. The two mode buttons appear
when the station supplies a current checklist document, including an empty one.
A temporary outage can leave the last received items available to read. A refusal
clears those items and shows the station’s reason, or the HTTP status when no
reason was supplied. The mode buttons return when the document is current again.

## Custom State dashboard

Live history uses indexed GPS and channel extrema lookups so those operations
do not scan the argo cleangrowing rolling buffer on every update. On reconnect/reload,
history is fetched from GroundStation and its receipt times are aligned using
the read-only `/api/system/time` endpoint; recorded source timestamps are not
modified. This prevents a skewed backend clock from making live updates evict
the restored history. The local offline cache is only a bounded startup preview
(5,000 rows), not a full recording; full restoration requires the backend.

Regression checks: `cargo test --bin groundstation_frontend` and
`cargo test --bin groundstation_frontend -- --ignored --nocapture --test-threads=1`
(the latter includes long-history profiling checks).

Open **Settings → Layout → Arrange dashboard** to add, hide, reorder or configure
telemetry cards (drag rows, or press and hold on a phone; ✎ opens a card's
source and display settings). Cards support numbers, bars, gauges, short trends and binary
state indicators. Labels are the only free-text card fields. Choose section,
source, board, named channel, unit label, precision, width and display range from
dropdowns. Changing source resets its board/channel/unit/range defaults. Existing
custom units, sections and ranges remain selectable; unit labels do not convert
measurements.
Layouts are saved locally per user and backend address; they do not synchronize
between computers. **Reset to defaults** restores the standard layout.

Defaults group both loadcells, pressure, fill percentage, valve states and
fill-system batteries under **Fill System**, and battery/GPS/barometer readings
under **Avionics**. Missing data remains marked unavailable; readings older than
10 seconds are marked stale. These displays do not replace safety controls or
board connection status. Card rendering samples the existing telemetry cache at
5 Hz and trends retain at most 150 samples; acquisition and CSV data are unchanged.

Voice chat and recording tools open inside the app with a return button, not in
external browser tabs. The Pi-compatible raster map supports dragging to pan,
wheel or +/- buttons to zoom, and keyboard +/- when focused. Tiles are reused
between telemetry updates. 3D views use a reduced-detail wireframe of the actual
model when WebGL2 is unavailable. Rendering is capped at 30 FPS (12 FPS for the
software fallback) and pauses when the view is hidden.

## Deleting saved data

Use **Delete** next to a saved recording, simulator run or fire archive entry.
For several items, check **Select** on each and choose **Delete selected**.
On the Recordings page, older session files are under **Other saved recordings**.
Long names wrap so you can check the full filename before selecting it.
Selecting records here leaves the current download and replay unchanged.

The station must grant permission to delete saved data. Review the file names,
sizes, linked items and anything the station will keep. Each record and linked
item is named by the station's label; its id is shown only when it has no label. A protected record
needs a second confirmation. For an accepted fire, read and acknowledge the
effect the station describes. The acknowledgement stays beside the buttons
as you scroll the list of files. **Cancel** has focus when the review opens.
The review keeps the station header accessible and takes the covered lists
out of both keyboard and screen reader navigation. Tab and Shift+Tab visit
the Tools heading and skip its choices while the menu is closed. Closing the review restores
the collection’s previous accessibility settings. If a permission update removes
the control that has focus, focus returns to the list heading. When you move to
another control first, focus stays there.
Escape cancels until the deletion has been sent. Enter and Space never
confirm deletion. If two records share a file, cancel and select just one of
them. The result lists each record separately. If the station requires new
confirmation at the last step, the item was not deleted. Its links still
describe the plan. Close the result and review the item again. If a reply is
lost, check the refreshed list before another attempt. When the station changes
delete permission after a request was sent, you may still have permission to view
the list. In that case the app refreshes it when the reply arrives. It never
resends the deletion. If a permission check
fails or the station refuses access during a review, all open panels withdraw
deletion controls. A permission update from the station also closes the review
and clears the selection while the app checks access again, even when the
same person stays signed in. If an individual item becomes unavailable at the final check,
the review shows the station’s reason and stops before deleting any item.
**Check permission again** reads access without reopening a review or
submitting a deletion. When space is tight, this button appears below the
permission message. If another device removes a selected run, clear the
selection before trying again. When a different run disappears above the
focused checkbox, keyboard focus and the check mark stay on the same run.

When you close the results, focus returns to the collection heading. If the
station confirms it deleted a linked report, the app closes that report in
other open panes. A missing entry or a failed refresh leaves an open report
in place.

FlightForge owns its saved runs. Its standalone catalogue uses the worker’s
run-management permission (`run_simulations`) to delete one selected run.
The station’s bulk deletion and file preview cover station-owned records.
In the worker confirmation, **Keep run** receives focus. Escape cancels before
submission. Enter and Space cannot activate **Delete run**.

## Data capture downloads

If a list cannot be read, the fire archive in **Data Export** and the saved
reports in **Motor & flight** show the station’s reason under the affected
heading. At larger text sizes the recording chooser and export buttons wrap
their captions.

If the station refuses a recording list refresh, the picker clears its saved
titles and selection. Refresh and select the recording again after access
returns. During a temporary outage the current account keeps its last list.

**Data Export** opens with the recording picker. Download the full recording CSV
beside the picker, or load the recording’s graphs, choose channels, a time
window and a file format, then select **Export selected data**. Portable replay
files and the selected recording’s SD files and diagnostics follow. Recordings
and the fire archive retain their own sections. Under **Burn reports**, choose
**Open reports** to browse the saved reports in **Motor & flight**. The
summary button beneath a saved reading grows to fit larger text. **Other exports**
contains recovery history, checklists and the date-range CSV. Preview graphs use
fewer samples. The preview shows the selected recording’s name when supplied.
If the name is missing, the full recording ID wraps to fit the available space.
A channel with no numeric samples shows a short message. A single numeric sample,
including zero, appears as a point. Downloads include the selected recorded data. Excel contains
charts and data sheets. PDF contains graphs and full selected data tables.
Reports include recorded regression coefficients/tare/provenance,
or explicitly labelled inferred/unavailable metadata for older recordings.

Install the backend report libraries with `python3 scripts/setup-report-export.py`
in GroundStation26. Native clients need no Python libraries and save all formats
to Downloads/Documents without opening browser tabs. Selection limits and backend
setup are documented in GroundStation26's `docs/backend/data-capture.md`.

The panel also offers **Start/End (UTC)** for exporting across all saved backend
recordings automatically. The interval includes start and excludes end; data is
selected by stored receive timestamps, not database filenames.

**GroundStation system date/time** allows users with the separate
`set_system_time` permission to set the Linux host clock from their device,
manually selected UTC, or complete network UTC (RF GPS when available). This
changes future timestamps for all logs, not only CSV. It requires backend OS
authorization; it never silently disables NTP. Correct time before active
operations and sign in again if a large correction expires the session. Old
incorrect timestamps are not rewritten. The permission is off by default and
cannot be granted to anonymous users.

The station records all the time (a rolling store with a size budget); there
are no start/pause/stop buttons. Launches, aborts and every station sequence
are also saved as protected event captures. Open the **Data Export** tab: the
Recordings panel shows the rolling store, the captures grouped by event type
(download, select for CSV/report/replay, administrators can delete) and the
recording settings. Choose a recording and select **Download CSV**. Data Export
and recorded broadcast use the catalogue dialog. In Recordings it groups event
captures by local day and kind, followed by other recordings and rolling segments
(collapsed by day). Replay’s picker lists kept captures and older saved recordings
by date, newest first. Search by name or type. The picker
shows the saved station time in the local time zone and the chosen 12- or
24-hour clock. The recording catalogue has no historical network clock offset.
A legacy recording whose only time is in its file name shows “from file name”. Entries with no usable date stay under “Date unknown”.
The picker keeps saved names and groups HITL captures under Test fire when
the station identifies that purpose. Other HITL captures keep their station
label. A selected title belongs to the station and sign-in that supplied it. In a Data chart, the numeric scale has its own column beside the graph. The time axis stays aligned with the graph as text grows. Use **Full screen** to expand a Data chart
or its chart panel and **Exit full screen** to return. The panel controls wrap onto another line when larger text needs more room. Browsers
save through their download manager; native clients save to Downloads (or
Documents) and display the path. The segment being written exports the rows
committed when requested. Administrators can power off or reboot the connected
station from **Administration › Station power**.

The matching backend must provide authenticated GET /api/recordings and
GET /api/recordings/{id}/csv endpoints. Exports include all recorded telemetry,
source identities, receive/source timestamps, decoded values and payload bytes,
without graph downsampling or extra calibration. Browser downloads buffer the
CSV; use the native client for large captures. This does not fetch board SD files.

Board SD files (DAQ, flight computer, HTFP) are uploaded in **Data Export ›
Recordings › Upload board SD files**; the station matches each to its fire.
Administrators issue and revoke **board data upload tokens** there (also linked
from **Settings › Ground Station › Users and permissions**). A token holds only
`upload_board_data`: an unattended client such as the HTFP UI uploads its SD
files and streams HTFP live ingest with it, and can read its matches and its
stream status, nothing else. The list marks tokens that expire within 7 days
(Expires soon, warn tone) and expired ones.

**Edit simulator settings** (`simulator_settings`, in Users and permissions)
lets an account change the live predictor's weather inputs (Settings › Ground
Station › Weather, or the Simulator page's "Edit weather inputs" sheet)
without any command or action access. Accounts that may send hardware
commands hold it already (the checkbox shows it on and fixed).

**HTFP stream status.** Data › Loadcell › HTFP shows a status card above the
HTFP values, placed by the station layout (a data subtab's
`live_ingest_status`). It polls `GET /api/ingest/live/HTFP` once a second while
the subtab is open and the page is on screen: Streaming, **Stale** (no batch
for more than 2 s, warn), or **Never connected**; the last batch age, clock
skew (warn outside the station's silent window, 5 s late or 0.25 s ahead),
pressure role, whether the 50 kg cell is absent, refused batches (warn, with
the station's count per reason), the current gap (nothing received for over
2 s, warn) and the last gap with its length, start and how many samples the
HTFP backfilled into it (warn when none), the station's recorder queue (warn
over half full), **SIMULATED** (danger badge and notice when the last batch was simulated data: the station records and charts it as sender `HTFP_SIM`, on the layout's HTFP SIMULATED subtab), sample totals, the tank and chamber pressure source in use with the station's
reason, the temporary stand-in of the HTFP chamber PT for the silent DAQ
chamber channel (warn), and the stream id (one per HTFP boot).

Fill start/pause/cancel, nitrogen-test, and valve self-test macros remain in
**Actions**, even for older/custom layouts, with existing safety interlocks and
permissions. CSV viewing does not grant permission to operate valves.

The station's fill mass limit: while the station refuses to open the fill valve at
its limit, a notice shows its reason and note, with the station's switch to ignore
the limit (an account that may send Nitrous; the station's confirmation first).
While the limit is ignored, every page shows the station's red notice, with the
switch to turn the limit back on. When the station cannot watch the limit (the
50 kg cell is dead or frozen), its note shows too, also while nothing is locked.
While the station locks Nitrous it offers its reopen button (GroundStation26:
"Allow Nitrous again"), shown disabled with the station's reason until the mass
allows it; a press asks the station's confirmation, then posts the station's route.
The switch is shown disabled with the station's reason while the station says it is
unavailable. Both buttons need the station's permission (Nitrous); without it they
are hidden. All texts come from the station.

**Actions** is one system (`actions/actions_tab.css`): a single status area at the
top with one line per real problem (Actions disabled, software controls off by the
station, a send error, not recording, the RRLS link, the launch latch, recovery
relay), detail behind (i); one section header; one grid; one card per action with
just its name and a badge (Disabled, Locked, Unconfirmed, a sequence state) in the
same place on every card; panels (launch readiness, radio test, ground test,
overrides) in the same card style; empty sections hidden. A card never carries a
reason sentence: trying a disabled card shows one short line under it, and a
control the proximity lock alone disables shows the station's refusal line only
when tried. The station's colour for an action selects only the danger variant
(red); other colours are not used as tints. ABORT in the header is unchanged.
When the station asks for a confirmation on an action (for example a supply
open during an FC post-launch hold from the recording), pressing it opens the
station's dialog with its title, message and button text; **Cancel** sends
nothing, and only the station's button sends the press, with the station's
confirmation. That dialog is the only one shown for the press. The watch shows
such an action disabled ("… Confirm in the app").
Cards keep the same column width through the last row. The state badge and tint identify unconfirmed cards. All card states have solid borders.

An enabled card is painted like metallic car paint in its role colour (a gloss
over the top half, the colour shading from a lighter upper left to a deeper lower
right, a lit edge); a disabled card is matte (flat, no gloss, no edge light).
Pressed or held, a card loses the gloss and sinks in. An open valve keeps its glow.
Abort is never greyed out, matte or disabled, in any state: always red with its
ring and bloom, and it always takes the press. Without a connection to the station
a short line beside the label says so, in the header and on its card, and a press
says "ABORT not sent: (reason)". Only the look changes (`--gs-paint-*` in
`design_system.css`, `tests/action-paint-browser.mjs`).

## Dashboard

Dashboard opens on a customizable telemetry and live-camera card layout. Layout
is edited only from **Settings → Layout**: **Arrange pages** chooses which pages
appear as tabs and their order. The sidebar groups available pages by section
and the tab menu lists them in your order. Both use your current station access.
If a saved tab or split pane loses access, the app shows an available page.
The page menu and layout editor apply the current permissions to both station
pages and built-in pages, even when the saved order still lists a hidden page.
You can add back pages you hid while you still have access. **Arrange dashboard** adds cards, picks data/camera
sources, resizes cards and changes their order and visibility. **Arrange data**
orders and hides the charts of each Data tab view (charts a view gains appear
there automatically). The editor shows a
live preview, lists the changes before saving, and has a short guide on first use
(the **?** button shows it again). Layouts are saved per user and station.
On a phone (900 px wide or less) the sidebar button opens the pages as a
pop-out over a light veil; tapping anywhere outside it (page or header) only
closes it, without pressing what is underneath, and Escape or the Android back
button/gesture closes it too, staying on the current page. Choosing a page or
Settings closes it at once, and it is always closed when the app starts,
reconnects or is turned to a wide view. On a wider screen the sidebar is a column
beside the page: it stays expanded or compact as you left it, also when you
choose a page and after a restart. Opening the phone menu with the keyboard or
making the window shorter keeps the focused link visible above Settings.
The header and the sidebar outline the focused control for keyboard users only,
not after a tap or click. Telemetry values can be
pinned to the centered status bar.
In the read-only sidebar view, long page names wrap at word boundaries. On narrow
screens and at large text sizes the name appears on a line below the toolbar.
On a phone (860 px wide or less) the status card is two rows on one left edge:
**Status** with its Errors, Warnings and Clear warnings buttons (small pills
inside a 44 px target, wrapping as one group), the time of day small at the
right (hidden below 380 px); then **State** with the T- clock at the right.
Large text wraps the buttons. When the state label and value need more room,
they wrap inside the left cell beside the clock
(`tests/status-card-layout-browser.mjs`: 320, 375, 430 px, 200 % text, desktop). The boxed active-tab selector opens the tab
picker without pushing content down. The previous
“My Dashboard” tab now maps to Dashboard and retains its saved cards.

**Tools → Split view** shows two pages side by side; the item reads On or Off
and the menu closes once it is chosen. While it is on, the **Left** and
**Right** pickers above the panes choose each page and **×** closes the second
pane. Split view needs a window at least 1024 px wide (desktop, iPad landscape
or iPad Split View), so the item is left out on phones, in phone landscape and
beside Mission, Stream manager, Voice chat or Share camera. The choice is kept
per account and station.

The 3D model is confined to the delayed stream: it appears when no cameras are
available, or when a stream operator selects **3D model** or **Cameras + 3D model**.
**Settings → General → Viewing mode** can add ground controls beneath dashboard
cards or enable Streamer (delayed audience video). Live camera cards require
operator or stream-management access. Viewing the audience stream does not require
stream-management permission.

See the [current API contract](docs/backend-api.md) and [JSON example index](docs/api-examples/README.md).
Deploy the matching backend and frontend `dev` versions together; the backend's default
build may select the stable frontend unless `--frontend-dev` is requested.

The dashboard reconnects automatically after a backend restart. While its
WebSocket is offline, a visible banner warns that data may be stale and offers
Reconnect now. Replacing a connection cannot let the old event pump remove the
new one; regression tests cover that ownership race.

Current release:

- Frontend version: `0.3.1`
- App build: `36`
- Dioxus line: `0.7.10` (CLI `0.7.12`)
- Targets: web, macOS desktop, Windows desktop, Linux desktop, Android, iOS

Backend compatibility note:

- The current frontend contract has been checked against the sibling `GroundStation26/backend/src/web.rs`, `state.rs`, `types.rs`, `auth.rs`, `media/contract.rs`, and `media/program.rs`.
- In addition to the older dashboard routes, this frontend now expects backend support for shared alert acknowledgement state, message history, board `packet_count`, and the `ActionPolicy` / `FillTargets` / `RecordingStatus` WebSocket snapshots.

If your goal is to build a backend that works with this frontend, start here:

- **Building a backend (start here):** [`docs/building-a-backend.md`](docs/building-a-backend.md): a step-by-step guide for teams writing their own backend, with a small runnable example ([`docs/examples/minimal-backend`](docs/examples/minimal-backend/server.py)) and troubleshooting
- **Backend contract (full reference):** [`docs/backend-contract.md`](docs/backend-contract.md): every route and WebSocket message the UI uses, the minimum backend, what degrades when something is missing, what the backend configures versus what is hard-coded, offline replay files and the demo station
- Per-route schemas: [`docs/backend-api.md`](docs/backend-api.md)
- Example payloads: [`docs/api-examples`](docs/api-examples)
- Build helper: [`build.py`](build.py)
- [App icons and sizes, including the UBSEDS wordmark in the watch app grid](docs/app-icons.md)
- Streaming `/api/recent` notes: [`docs/backend-recent-streaming.md`](docs/backend-recent-streaming.md)

## What The Frontend Expects

The app talks to a Ground Station over both HTTP and WebSocket.

- HTTP base URL: configured by the user in the app, for example `https://backend.example.com`
- WebSocket URL: derived automatically from the HTTP base as `{ws_scheme}://{host}/ws`
- HTTP auth: `Authorization: Bearer <token>` when logged in
- WebSocket auth: `?token=<token>` query parameter when logged in
- Default native backend URL when none is configured: `http://localhost:3000`

The app uses HTTP for:

- initial page and dashboard data loads
- layout/config fetches
- auth
- telemetry reseed/history loading
- launch clock snapshots
- calibration and setup editor writes
- dismissing persistent notifications

The app uses WebSocket for:

- live telemetry
- flight state updates
- warnings and errors
- network and board status
- action policy updates
- command sends from the UI to the Ground Station

## Current App Features

- App-wide built-in themes, including `default`, `light`, `sunset`, `forest`, `high_contrast`, and `backend`
- Theme presets defined in JSON and compiled into the app at build time
- Local Python theme editor for adding and editing theme presets
- Global theme propagation across the full window shell and dashboard tabs
- Native connect screen with route probing, TLS-skip testing, and WebSocket handshake diagnostics
- Ground Station colors only apply when the selected preset is `backend`
- Contrast normalization for text, buttons, alerts, and panel surfaces
- The Errors tab shows each board’s reported progress. A timed confirmation shows its source when the station identifies a board report or a readback.
- Emergency `Abort` button always rendered in red regardless of theme or Ground Station palette, with its ring and bloom, and always pressable: it is never greyed out or disabled, in any state (station switch, connection, board abort, software controls off, RRLS). When the live socket does not take a press (not connected, still connecting, or closed; never on an RRLS, which forwards it), the press goes once over `POST /api/command` with the same session instead, and a line beside the label says "No live link: one try over HTTP" (by the same checks the press makes). Only ABORT has this fallback. It is one request per press: no retry, no timer, and never both routes for one press (HTTP is used only after the socket refused that press); a new press is a new single try. The button then says what the station answered: "ABORT sent over HTTP, station accepted (HTTP 202): …" (the station's acceptance only; the Abort progress card says which boards have it), "ABORT refused over HTTP (HTTP 4xx): (reason)", "ABORT not confirmed: …" (no answer, a timeout, HTTP 408/429/5xx: it may have arrived), or "ABORT not sent: no connection to the station, also not over HTTP (…)" when no connection could be made. An RRLS that answers with its proxy status reads as a forwarded ABORT (its main-station wording), and a local station (demo, replay) as "ABORT not sent: (its text)", since nothing left the device. An answer that comes after a newer ABORT press is only logged: it never replaces that press's text or feedback. A lost connection never sends anything by itself. Without epoch fencing, the station's policy never holds a manual ABORT back: neither its Abort control (`enabled: false`, `disabled_reason`) nor the switch for all software controls (`abort_press::abort_sendable`: permission only; there is always a route); the station decides again. With epoch fencing on it does not either: every policy the app stores keeps the Abort control enabled (`set_action_policy`), so the emergency classification of `CommandOwner::capture` holds. The red button shows a line only for what capture would still refuse (`command_owner::capture_refusal`, its checks without capturing), such as a lost policy lease or a missing control origin. An account that may not send ABORT does not see it: not in the header, not as an Actions card, not on a watch
- Pressing ABORT: it is sent when the button is released, or by itself after it was held for 0.5 s; one press sends once, and every further press sends again at once. Sliding off or scrolling within the first 0.5 s cancels it. A press that began on another button never sends it, also if the list moves and ABORT is under the finger on release. Each press ends once, at the latest after 0.5 s: sent, or not sent; it is never sent later, also not when the connection comes back: press again. If a press was not sent, the button itself says so: "ABORT not sent: (reason)", until it was on the screen for 15 s, ABORT is sent or the station shows a new Abort. No message is not proof that the station received ABORT, because a dead connection can stay unnoticed for up to 15 s: check that the state shows Aborted. ABORT is never confirmed first, and it is sent also while the station has all software controls switched off or marks its Abort control disabled. On an RRLS it is sent also without a link to the main station; the button then says that the main station did not confirm it and that this station cannot reach the Valve Board and Actuator Board itself. It also says when the main station refused or did not answer a forwarded ABORT. All other command buttons keep their rules (a press of at most 0.65 s, no repeat within 0.45 s)
- Supply valves (Nitrogen, Nitrous) have one button that closes an open valve and opens a closed one. It opens only if it was shown as Open for 1 s before the press began, so a double tap on Close does not open the valve again; such a press sends nothing and the button says "Closed. Press again to open." Closing is never held back. A held press on Close still closes if another card comes or goes meanwhile, as long as the release is still on that button (with a mouse or pen the press ends without a message if the pointer leaves the button) and the station reported the valve open at the press, at the release and in every update between; otherwise the button says "Close not sent: valve state unknown. Press again." A press held longer than 0.65 s sends nothing, like every command button.
- Telemetry reseed support using either a JSON array or native streamed NDJSON from `/api/recent`
- Graph-level reseed status notices for running, success, and failure
- Offline native startup with locally cached layout/telemetry/GPS/map state when the configured Ground Station cannot be reached
- Per-Ground-Station cache isolation for layout, telemetry, GPS, and map tile state
- Calibration tab local draft persistence and offline restore of the last seen calibration layout/document per Ground Station URL
- Calibration zero-point editing toggle to preserve or recalculate the active regression
- Settings tabs for general, map, telemetry, history, and maintenance controls
- Maintenance settings for rotating frontend debug logs, per-log export/share/download/view, and clearing local logs
- Settings controls for data cache, map tile cache, map tile prefetch, cache storage budget, and manual map tile prefetch
- Launch clock badge and launch clock synchronization from both HTTP and WebSocket updates
- Sender-aware multi-series charts and per-series scaling for state/data graphs
- On **Connection**, Disconnected boards shows each current outage, when it began and whether an administrator has acknowledged it. Acknowledging records who saw that occurrence. The board stays marked disconnected until the station reports recovery. Refresh checks for notes recorded by another administrator.
- Network topology graph with configurable flow animation and layout direction
- System overview tab (id `live-diagrams`): P&ID-style flight, test fire, integrated ground test and network views with valve states, flow and stale ages, also selectable as audience programme scenes ([docs/live-diagrams.md](docs/live-diagrams.md))
- The dashboard has one simulator entry. It is named **FlightForge** when the station offers the FlightForge pages in its top-level provider field and **Simulator** otherwise. Both the sidebar and tab picker follow the same choice. Older stations open their built-in Simulator.
- The built-in Simulator distinguishes a missing catalog, an access refusal, an unreadable reply and a station outage. Failed status reads replace the loading message. A long station reason opens in the explanation dialog. The saved run list shows loading or the station’s refusal until it receives a valid list. An empty list shows “No runs yet.” Saved titles wrap inside their cards when text is enlarged.
- Simulator page, simulation runs (GroundStation26 `docs/simulator-runs.md`), labelled SIMULATION on saved runs, results, comparisons, charts, exports and replays. The page and form headings omit the duplicate badge: **Run a simulation** — what to run (the station's engines: flight, ground-test thrust; the FirmwareSimulator end to end listed disabled with the station's reason; hidden when the station lists none), a preset, the motor model from the station's list (a thrust-curve CSV pasted or chosen for the curve model), the fill or a target apogee, supercharge, tank temperature, the wind (else the planner's weather), the rail tilt and azimuth, the dispersion samples, the radio loss (the station's choices, 0/10/30/50 %, and always the chosen value: the station's default, else 0 %) and a radio cut; Run, Stop, the progress (also a floating SIMULATION notice that minimizes to a chip on any page) and Save preset. On a station flying real hardware (Normal, HITL, test fire, IGT) Run is disabled with the station's reason; a viewer cannot run. **A run's results** — stat tiles (apogee, time to apogee, max velocity and Mach, max acceleration, rail exit, drogue and main time and altitude, landing time, distance and bearing, the dispersion's apogee band; a ground test's impulse, peak thrust, burn, peak tank and chamber pressure, N₂O used, Isp, thrust batches filled), pass/fail checks, charts on one time axis (altitude, velocity, acceleration, thrust, tank pressure, N₂O mass; a ground test's chamber pressure) with the phases as bands and the events marked (liftoff, burnout, apogee, drogue, main, landing, radio cut, the loss-of-signal hand-over, thrust fallbacks), the radio link, a top-down landing-area map (cached tiles only, the no-tiles grid otherwise: the pad, the landing circle, the ground track by phase, apogee/drogue/main and landing points, the 95 % ellipse, the loss-of-signal estimate after a cut, the drift and bearing, a wind arrow, a scale bar) and a side profile (height against the distance downrange, the events, the apogee planner's planned ascent and target). Open in replay plays the run in the replay workspace; Export CSV, Export run (JSON), Export recording (.gsreplay). **Compare** two or more runs: the charts, the landing map and the profile overlaid and their figures side by side. **Runs** — the list with search, a kind/pinned filter and sort, pin, rename and note, delete with a confirm (also several at once: never a flight recording), import a run, the storage used and the retention (days, runs, the landing circle). Distances, altitudes, speeds, temperatures and masses follow the Map's metric/imperial setting.

- Simulator page, simulation runs (GroundStation26 `docs/simulator-runs.md`), labelled SIMULATION on saved runs, results, comparisons, charts, exports and replays. The page and form headings omit the duplicate badge: **Run a simulation** — what to run (the station's engines: flight, ground-test thrust; the FirmwareSimulator end to end listed disabled with the station's reason), a preset, the motor model from the station's list (a thrust-curve CSV pasted or chosen for the curve model), the fill or a target apogee, supercharge, tank temperature, the wind (else the planner's weather), the rail tilt and azimuth, the dispersion samples, the radio loss (the station's choices, 0/10/30/50 %) and a radio cut; Run, Stop, the progress (also a floating SIMULATION notice that minimizes to a chip on any page) and Save preset. On a station flying real hardware (Normal, HITL, test fire, IGT) Run is disabled with the station's reason; a viewer cannot run. **A run's results** — stat tiles (apogee, time to apogee, max velocity and Mach, max acceleration, rail exit, drogue and main time and altitude, landing time, distance and bearing, the dispersion's apogee band; a ground test's impulse, peak thrust, burn, peak tank and chamber pressure, N₂O used, Isp, thrust batches filled), pass/fail checks, charts on one time axis (altitude, velocity, acceleration, thrust, tank pressure, N₂O mass; a ground test's chamber pressure) with the phases as bands and the events marked (liftoff, burnout, apogee, drogue, main, landing, radio cut, the loss-of-signal hand-over, thrust fallbacks), the radio link, a top-down landing-area map (cached tiles only, the no-tiles grid otherwise: the pad, the landing circle, the ground track by phase, apogee/drogue/main and landing points, the 95 % ellipse, the loss-of-signal estimate after a cut, the drift and bearing, a wind arrow, a scale bar) and a side profile (height against the distance downrange, the events, the apogee planner's planned ascent and target). Open in replay plays the run in the replay workspace; Export CSV, Export run (JSON), Export recording (.gsreplay). **Compare** two or more runs: the charts, the landing map and the profile overlaid and their figures side by side. **Runs** — the list with search, a kind/pinned filter and sort, pin, rename and note, delete with a confirm (also several at once: never a flight recording), import a run, the storage used and the retention (days, runs, the landing circle). Distances, altitudes, speeds, temperatures and masses follow the Map's metric/imperial setting.
- Simulation progress (GroundStation26 `docs/backend-contract.md`, "Simulation progress"): while the station computes a simulation (a Simulator run with its landing dispersion, a FlightForge refine, the planner's Flight setup) the header's status row shows a small indicator ("Simulation 33 %", "2 simulations") on every page; it opens the Simulator. The Simulator page's **Simulations** card shows each one's bar, stage, parts done ("23 of 50 flights"), elapsed time and the time left, **Cancel** where the station allows it (operators and administrators), and how it ended: **Open result** when finished, the reason when it failed, was cancelled or was interrupted. Lists read again when the station pushes a change (a run finished, a recording saved, a refine completed): no refresh button, no timer.
- Simulator page tabs (GroundStation26 `docs/simulator-runs.md`, `docs/flightforge-worker.md`): **Runs** (the run form and list above), **Motors** (the ground-test runs as a grid of cards: date, name, impulse, peak thrust, burn time, a small thrust chart; Open shows the run), **Flight** (the flight runs the same way: apogee, max speed, drift, a small altitude chart; under each, its newest FlightForge flight: with a FlightForge that burns the motor in flight, the impulse in flight and at the pad, the gain and whether the passes converged; with an older one, a note that the run's pad thrust curve was flown and why; Fly in FlightForge and the result with thrust in flight against the pad), **Flight setup** (the planner's fill and supercharge for a target apogee, computed on the station without changing its plan; "Use as targets" copies it to the planning targets), **Targets** (the planning fill and pressure the runs start from, set, cleared, or taken from the Flight setup; the station's fill targets below, read only: they change only in Settings › Flight › Apogee planner), **Compare** (flights at liftoff or burns at ignition: finished runs, recordings from the recording picker, recorded fires; up to six on one chart and a table of each figure with its delta and percent against the recording) and **Refine** (a recorded flight and a flight run fitted by FlightForge on the station: drag, or drag and mass; each refine as a card with its error before and after; the chart of recorded, before and refined altitude; manual tries of chosen values; "Keep values" labels them refined, shown as "Values in use"; Motor by hand burns a FlightForge motor with typed factors against its newest accepted fire, as a comparison only). Pages read again when the station pushes a change. Accounts without command permission see the results only: no Compute, Save, Refine, Keep, Fly or Burn controls; Delete of a refine is for administrators. When the station's FlightForge cannot refine (none installed, or an older worker API) its reason shows instead.
- Simulator page, Flight simulation (below Run a simulation): the station's stored flight plans and the form that runs a new one (kind, label, motor model, fill sizing, target apogee, supercharge, tank temperature, weather, launch rail and site, Monte Carlo). It reads the plans when the page opens; only Run simulation starts one, with command permission. It is not on the Settings page.
- Simulator page, station predictor (view only): the station's live predictor — fill mass and pressure targets, the apogee estimated from the loaded fill next to the target, the predicted path in flight, the landing area after landing (rocket GPS first, else predicted drift), the inputs each run used, one card per input (the name and the value on one line, the value in tabular digits, the source and age under it, a long note behind (i); the vehicle and motor by the station's names, their file or setting behind the (i)) (the weather in detail: surface values and the winds-aloft table by height, each with its source — measured, estimated from the flight track, forecast, manual, the model's assumption — and age, the sources' states including disabled ones, pressure and density altitude; the collected fill, tank, rocket mass dry and wet, motor, vehicle and model version; in flight "Altitude: GPS X m / baro Y m"), and the run history; the map draws the layers `landing_area` and `predicted_path` (GroundStation26 `docs/live-prediction.md`). Its Motor section shows the station's motor prediction: the curves (thrust, chamber and tank pressure, mass flows, O/F, oxidiser left) with the liquid→vapour transition, an impulse bar (impulse needed for the target apogee against the impulse of this fill, with the margin), the liquid and vapour burn times, the motor and flight numbers ("Apogee if flown" in a test fire), the sensitivities, the measured thrust with its source label ("Measured: 1000 kg thrust cell (HTFP)" or "Derived from trajectory and weather") and predicted against measured, and the run kind select (automatic, flight, test fire: what is put first; disabled with the reason without `simulator_settings`). A test fire puts the Motor section first Accounts the station lets edit the simulator settings (`simulator_settings` or command permission) get an "Edit weather inputs" sheet there; everyone else sees no input
- **Map preview** opens inside Simulator or FlightForge. Switch the path, area, landing spot and distance labels in **Layers**. In the preview or location picker, use **+** and **−** to zoom. **Locate me** centers the view on this device. Press it again to return to the previous view. Neither changes the chosen location. A missing distance stays unavailable. Labels sit below the map so they can wrap. The main Map shares the first three choices. The app remembers which panels were open. Each saved plan remembers its own preview state.
- **Choose location** opens a local map that uses cached tiles. Tap or drag a pin, enter coordinates, find a saved place, or read the station GPS or current pad. Buttons grow with the text size and keep wrapped lines apart. A missing tile leaves the grid visible. Saved names belong to this device, station and account. Saving a place leaves station settings and the current pad unchanged.
- Settings › Ground Station › Flight › Apogee planner › **Launch weather**: the launch date, time (local, with the device's time zone for that date) and place (the station's saved places: FC launch site, pad, ground station, rocket GPS fix, an unusable one disabled with the reason; or typed latitude, longitude and altitude) whose weather the planner and Simulator runs fly, and typed values (temperature, site pressure in psia, wind speed and direction, humidity) that win over the fetched ones. It shows what the station pulled: the status and source line, the station's note when it could not fetch (offline, too far ahead, weather off), each value with its source (typed, weather service, standard atmosphere) and the wind by height. Accounts with `simulator_settings` (or command permission) save or clear the plan; others see it read-only. Temperature, wind and altitude follow the Map's metric/imperial setting. Advisory: it feeds predictions only
- Settings › Ground Station › Weather (accounts with `simulator_settings` or command permission): the station's generic list of weather sources (station-collected, weather provider, manual), provider refresh and the fill-system barometer channel, plus the manual weather entry (surface values and a winds-aloft table); saved with the user and time, inputs to predictions only
- Actions tab: while the station is between the fill and the launch, the status area shows "Est. apogee from current fill: X m (target Y m)" from the station's post-fill estimate (a prediction, read-only), and below it the impulse needed with the margin and the predicted liquid and vapour burn times
- Raw streams tab: every decoded stream with live values and rates, the external read-only feed's connection details and administrator-issued stream viewer tokens
- Version shows the app build, packages, runtime and credits supplied by the station.
- Detailed Info uses the same rows for app, session, network and cache readings. Map prefetch updates when you open Storage. Empty readings stay out of the list until a value arrives.
- In Client Settings, Maintenance lists storage by category and About lists build and runtime details. On narrow screens each value sits below its label. Paired settings use the same rows for each saved version under its station name. Open **Details** to see the selected version and its original saved data together. Closing the dialog returns focus to the version you were inspecting.
- Localized UI support through translation catalog and on-demand translation routes
- Ground Station / App wording in user-facing copy instead of internal `backend` / `frontend` terminology

## Minimum Compatible Backend

A minimal backend should implement at least:

- `GET /api/layout`
- `GET /api/recent`
- `GET /api/alerts`
- `GET /api/map_config`
- `GET /tiles/{z}/{x}/{y}.jpg`
- `GET /flightstate`
- `GET /api/auth/session`
- `POST /api/auth/login`
- `POST /api/auth/logout`
- `GET /ws` or equivalent WebSocket upgrade on `/ws`

`GET /api/gps` is not required: only the native connection test probes it
(`{"rocket": null}` is a valid answer).

The current model dashboard additionally requires `GET /api/vehicle_visualization`
and `GET /api/dashboard_status`; missing endpoints display unavailable state. Mission
and Streamer use `GET /api/live_streams` and its scoped program/player URLs. Directing
the broadcast uses `POST /api/live_streams/control`; assigning roles uses
`GET`/`POST /api/stream-roles` with stream-admin authorization.

On a small screen the recorded flight player places the preview note above
the picture and shows the source and time below it. Scroll on short screens
to reach the full set of camera controls and captions.

In Stream Manager, open **Broadcast settings → OBS browser source** to create an address for OBS. Copy it before closing the panel. The address survives station restarts and shows the current Programme. Replace a lost address or revoke it to stop future access. Opening the settings or copying an address leaves provider streaming idle.

The **Main stream** panel shows whether viewers see the programme or its waiting screen. Confirm **Start main stream** or **Stop main stream** to change what viewers see. Open **Stream history** to see who made each change and when. Reloading Stream Manager restores an open history and preserves the current publication state.

For a more complete dashboard, also implement:

- `GET /api/action_policy`
- `GET /api/launch_clock`
- `GET /api/network_time`
- `GET /api/network_topology`
- `GET /api/boards`
- `GET /api/messages`
- `GET /api/notifications`
- `POST /api/alerts/ack`
- `POST /api/notifications/{id}/dismiss`
- `GET/POST /api/fill_targets`
- `GET /api/calibration_config`
- `GET/POST /api/calibration`
- `POST /api/calibration/capture_zero`
- `POST /api/calibration/capture_span`
- `POST /api/calibration/refit`
- `GET /api/i18n/catalog?lang=<code>`
- `POST /api/i18n/translate`

Layout-sensitive behavior is backend-driven. Board ids, data tab labels, graph enablement, sender-split chart types, UI-only data display filter defaults, boolean labels, state widgets, state summary fill-target metadata, and calibration channel names/colors/regressions should be supplied by `/api/layout` and `/api/calibration_config`; avoid depending on frontend hardcoded telemetry names. Layout validation rejects duplicate tab ids, invalid known chart-series indexes, invalid chart-group channel references, and incomplete fill-target metadata. Display filters are for presentation only; raw telemetry remains unmodified for cache/history/export paths. Users can keep each data type on the groundstation default filter or override the filter kind and tuning values locally.

## Running The Frontend

**Open replay file** opens a replay bundle (`*.gsreplay`) or portable
`*.seds-replay.json` in the read-only Replay workspace. Playback starts paused at
the first saved instant. Open a file from connection setup, a connection-failure
card or another app, or drop it on the connection screen. The file supplies its
own data, even on a device that has never connected to the station.
The **Replay · Read only** label stays in view while a recording opens and
while you move the timeline. If opening fails, use **Try again** when
available or **Close replay**.
With large text on a narrow phone, **Choose recording** and **Close replay**
share a row below the recording name. This leaves room for the first line
of the name and the sensor reading with its sample time. You can scroll a
long recording title independently of the panes. On desktop, drag a divider
or focus it and use the arrow keys to resize the panes.

**Explore offline** opens the normal dashboard with a looping demo from a local
station. On the web, open `/preview` directly for the demo. [Demo mode and replay files](docs/offline-preview.md).

Web:

```bash
cargo install dioxus-cli --version 0.7.12
dx serve
```

Build via helper:

```bash
python3 build.py web
```

Running `python3 build.py` with no arguments now performs the default clean Android build. Use `python3 build.py --help` for the full build helper usage.

The dioxus library crates are pinned to `0.7.10` and the Dioxus CLI (`dx`) to `0.7.12`, the newest CLI-only patch release (`DIOXUS_CLI_VERSION` in `scripts/ci/frontend.py`; CI installs exactly that version). `build.py` accepts a `dx` that is patches ahead of the library on the same `0.7` line (dx's "versions are incompatible" notice becomes one Info line; any other skew is shown as dx prints it) and warns when the CLI differs from the pin.

## Android Build Notes

The Android build helper does more than just call `dx`:

- treats `python3 build.py` and `python3 build.py candroid` as clean Android builds
- patches the generated Android Gradle project after `dx bundle`
- applies repo-managed Android fixes on rebuild instead of requiring manual edits under `target/dx/...`
- emits context-aware error messages so downstream Gradle or Android failures are not mislabeled as missing `dx`
- can recover from corrupted repo-local Gradle cache state in `.gradle-user-home`

If Android bundling fails, read the Gradle error block first. The helper distinguishes between:

- missing tools such as `dx`, `cargo`, or `bash`
- generated Android project failures
- Gradle cache corruption
- upstream R8 / AGP warnings that do not come from this repo

Android native notes:

- the generated WebView client proxies `https://gs26.local/tiles/...` tile requests to the configured Ground Station and keeps an app-cache tile fallback keyed by Ground Station URL plus tile path
- Android MapLibre tile rendering uses that native WebView proxy directly so raster tiles render through the app-managed tile path instead of the JS protocol fallback
- Android tile cache entries for one Ground Station URL are not reused for another URL
- Android location uses both GPS and network providers with high-frequency updates, and heading uses the rotation-vector sensor

## Windows Build Notes

- Windows desktop builds target `x86_64-pc-windows-msvc`.
- Windows GPS uses the `windows` `0.62.x` async projection; WinRT async operations are waited with `join()` rather than the older `get()` helper.
- Building Windows from a non-Windows host still requires a working Windows/MSVC cross toolchain and Windows SDK headers. Missing headers such as `windows.h` are environment setup issues rather than frontend source errors.

## iOS Build And Signing Notes

The build helper owns iOS packaging after `dx bundle`:

- `python3 build.py ios` creates a distribution-signed IPA
- `python3 build.py ios_dist_sign [existing]` signs an existing app bundle as a distribution IPA
- `python3 build.py ios_deploy [debug] [existing]` uses development signing for connected-device install
- `python3 build.py watchos_deploy [debug] [existing]` dev-signs and installs only the Apple Watch app, directly on the watch; add `with_ios` to also install the iOS app with the watch app embedded (see "Deploy to a watch for testing")
- `python3 build.py ios_sign [debug] [existing]` signs an existing app bundle with development signing

Provisioning profile defaults are intentionally separate:

- development/device deploy: `Groundstation_dev.mobileprovision`, or `IOS_DEVELOPMENT_MOBILEPROVISION=/path/to/profile.mobileprovision`
- Apple Watch app development (`watchos_deploy`; the iOS profile is needed only with `with_ios`): `Groundstation_watch_dev.mobileprovision`, or `IOS_WATCH_DEVELOPMENT_MOBILEPROVISION=/path/to/profile.mobileprovision`
- distribution/TestFlight/App Store style package: `UBSEDS_GroundStation.mobileprovision`, or `IOS_DISTRIBUTION_MOBILEPROVISION=/path/to/profile.mobileprovision`

Distribution signing requires an `Apple Distribution:` identity that matches the distribution profile. Development signing requires an `Apple Development:` identity and a provisioning profile with provisioned devices.

## Map Gestures

The map tab's 2D and 3D views move the way Google Maps and Apple Maps do, the
same in both and in live view and replays:

- **One finger** (or a left mouse drag) pans: the ground under the finger stays
  under it, and a quick release flings the map on.
- **Pinch** zooms about your fingers; **twist** two fingers to turn the map
  (a pinch turns only once you twist on purpose); **slide two fingers up or
  down** to tilt it.
- **Double tap** zooms in where you tap; **tap with two fingers** to zoom out;
  **double tap and hold, then drag** down or up to zoom in or out.
- With a mouse or trackpad: **scroll** or pinch zooms at the cursor;
  **right-drag** (or Ctrl/Shift-drag) turns and tilts. Scrolling keeps the compass bearing and tilt.
  Arrow keys pan, Shift+arrows turn and tilt.
- Panning, turning or tilting stops following your location; zooming keeps it.
  The compass button puts north back up.

Switching between 2D and 3D keeps the existing map and terrain surfaces. The previous view stays visible while the next view loads its imagery. A Map tab that opens in 3D shows the 3D view at once, with no 2D map drawn under it. With reduced motion enabled, the switch and the 3D zoom buttons skip their animation. Leaving the Map tab frees its rendering resources; encoded imagery and terrain data stay in the app's caches.

The 2D map opens once on the rocket's first fix, else on your position, else
on the pad, unless you moved it or follow mode is on. Switching to 3D keeps the
2D map's centre, zoom, bearing and tilt; a 2D view more than 100 km from the
flight (the station's default view, say) shows the flight instead: the track,
the flight plan and the predictions, on flat ground when the station has no
terrain. Without tiles (none on the station, offline, not cached) the map is
never empty: the markers, the viewer and the paths draw on a plain base in the
theme's colours with a metric grid and a scale bar (docs/native-map-and-gse.md
"Without map tiles"). When the station serves no map imagery (or none around
its launch site), a "No map tiles from the station" notice sits over the map,
as on the watches; it goes away once the station has its map data
(`download_map.py` on the station).

Use the **2D/3D** button at the top right of the map to switch views. This
device remembers the view. Open **Layers** above it to show or hide buildings,
markers (the rocket, you, each station, the line from you to the rocket and
search teams' tracks), paths, landing areas, landing spots and searched areas.
Each switch shows the layer as the maps draw it: the station badges' icons (a
laptop for the ground station, a backpack for the RRLS, a rocket on its launch
stand for the pad) and swatches of the paths and areas in their map colours.
The choices apply to the 2D and 3D maps and are remembered on this device.
Hiding something only stops drawing it: tracking, recording and searching go
on. On a phone the sheet slides up from the bottom; Escape, the close button or
a tap outside closes it.

Without WebGL the 2D map falls back to plain tiles (the "Raster fallback"
badge) and moves the same way: pan with fling, pinch with smooth zoom about your
fingers, twist to turn, double tap, two-finger tap, double tap and drag, scroll
at the cursor and right-drag to turn, with the same zoom, locate and compass
buttons and the same following rules. It cannot tilt: tilting needs WebGL, so a
two-finger slide up or down does nothing there.

Open **Replay** in the sidebar or use `/dashboard?tab=replay` on your station.
The workspace replaces the former 3D replay page. Choose a kept recording or
open a file to review its 3D track, diagrams, readings, graphs and saved video
at one recorded time. For the current flight, open **Map**.
[Replay page guide](docs/replay-workspace.md).

The standalone replays (the exported file and the offline workspace's flight
replay) follow the rocket by default. Pinch, double tap or scroll
to zoom and keep following. Pan, twist, slide two fingers up or down, or
right-drag, and the view becomes a **free view**: the camera stays where you
put it and the rocket flies through the scene, so you can watch from the pad,
from the side or from below, while scrubbing or playing at any speed. In the
free view the gestures are the 3D map's. The follow button (the locate arrow:
filled while following, an outline in the free view) switches between the two,
and the camera buttons' **Free view** enters it too.

Details and thresholds: [`docs/backend-contract.md` §12](docs/backend-contract.md#12-terrain-and-the-3d-map).

### Shared station preferences

On the existing source setting, **Source unavailable** opens the station’s reason when it supplies one. The information button is available while the selector is disabled.

Open **Settings → Ground Station** and the category named by the station. For example, an ordinary shared display preference may appear under **Network**. The station supplies its label, units, range, choices and permission. The same app can show different choices and numeric fields on another station. A viewer can read the values when the station lists them. A change or **Use default** stays in the form until **Save**. The app checks the station's current values after saving. If the station refuses a change, the form shows its response. On longer messages, open the information button for the full explanation. **Reload** retrieves the current settings. Device theme and unit preferences remain in Client settings.

When an account changes, a choice waits for that account’s current permissions.
An open confirmation cannot authorize a selection from an earlier session.

The Loadcells source picker can also use station-authored names and help. Older stations keep the existing labels.

## Settings, Cache, And Map Prefetch

The Settings pages (Client side):

- `General` groups viewing mode, language, time format, reopening Settings where you left off, Appearance (theme cards with colour previews and, in the installed apps, the app icon) and, in the phone apps, lock screen status controls.
- `Map` groups map header, manual location/heading, and map tile prefetch controls.
- `Telemetry` groups network, remote alert acknowledgement, chart, and calibration capture controls.
- `Data` sets the display filter of each data group: one drop-down per group. Its first entry, "Groundstation default (Low-pass)", follows the station's filter for that group (named in brackets, its values shown read-only underneath; "Per view" when the group's views carry different ones); the other entries pick a filter on this device, with that filter's values (window, cutoff, alpha, deadband or rate) underneath. The line under each group's name always says what the station default is. The choice applies at once, without reload, wherever the group's data is shown: the Telemetry (Data) tab's charts, readouts and overviews and the dashboard's cards (value and trend); "Raw" turns the station's filter off. Min/max extremes, the launch aggregate, raw streams, calibration, alerts, exports and recordings stay unfiltered. How filters resolve: [docs/backend-api.md](docs/backend-api.md) ("Data display filters").
- `History` groups recent telemetry timeline settings.
- `Maintenance` groups storage inspection, rotating debug logs, cache controls, and reset actions.

The History tab includes two operator-facing telemetry timeline controls:

- `Keep recent data` sets how long recent telemetry is retained locally before older samples are dropped.
- `Show charts for` sets how much recent telemetry the charts show at once. It is automatically capped so it cannot exceed the retained data duration.
- Each is a drop-down of 5, 10, 20, 30 and 60 min plus `Custom…`, which shows a minutes field (`5` to `60` minutes; for `Show charts for`, up to the kept duration), applied on Enter or when leaving the field. A saved value that is not a preset opens on `Custom…` with the value in the field.
- In `Show charts for`, durations longer than `Keep recent data` are listed but disabled ("longer than kept data"). Shortening `Keep recent data` below the chart window shortens the chart window to match and says so under the control.

Number fields (settings, fill targets, station parameters, calibration, GSE and sequence limits, flight and launch site values, positions, history minutes, filter parameters and the other numeric inputs) keep exactly what is typed: a field can be emptied with select-all and Delete and retyped, and partial text such as `-`, `.` or `1.` is never replaced while typing. The value is checked on Enter, on leaving the field or on Save: an empty required field says `Required`, an out-of-range one says the range (`Enter 5 to 60`), and its Save stays disabled with that reason; nothing is written to this device or the station until the value is valid. Fields whose empty value has a meaning say so in their label or hint (for example `blank = default`, a data filter parameter returning to the station's value, an optional GSE limit disabling its feature). A value changed elsewhere (another client, the station) replaces the field only while it is not being edited. Shared control: `NumberWithUnit` (`src/telemetry_dashboard/settings/number_field.rs`) with its checks in `settings/numeric_draft.rs`; `tests/numeric-fields-browser.mjs` covers it in the browser.

Choice controls: a setting with more than three options is a drop-down; three or fewer may be a row of buttons, each marked pressed or not (`aria-pressed`). The one exception is a named visual picker, where each choice is its own picture: the App icon artwork and the Theme cards, which preview each theme's colours (`data-visual-picker`, listed in `tests/test_settings_choice_controls.py`). `tests/settings-choice-controls-browser.mjs` walks every Client and Ground Station settings page and fails on a larger button group; `tests/test_settings_choice_controls.py` checks the Client sources.

WebSocket connection handling:

- Incoming live WebSocket messages now also restore the connected state if a platform sleep/wake or network transition caused the open event path to desynchronize from actual live traffic.
- The dashboard includes a stale-activity watchdog. If the socket appears connected but no WebSocket activity is seen for a short interval, the frontend marks it disconnected and forces a reconnect.
- On web builds, browser online/offline state also feeds the same reconnect path so network loss is reflected faster.

The Maintenance tab includes separate storage, log, and cache controls:

- Used Storage shows a breakdown for frontend data cache, map tile cache, layout/settings cache, and related local storage.
- Frontend debug logs are rotated locally with a combined native cap of about `100 MB`.
- Logs are intended for frontend/runtime debugging only and exclude location coordinates, telemetry payload dumps, passwords, and auth tokens.
- Location and 3D map diagnostics go into the same logs, so a dropout leaves a trace in the export: `[location]` lines (native location started or stopped and why, authorization and precise/approximate changes, the first fix, CoreLocation and Android location errors, which source the map and the proximity lock used, a fix too old to use, proximity background location on or off with its reason) and `[3d-map]` lines (3D view ready, terrain requested and loaded per area with its DEM zoom, relief and the share of it from tiles at that zoom (`exact`; the rest came from coarser tiles) or why there is none, imagery and buildings loaded or missing, a camera that was invalid or under the ground, WebGL context lost or restored). Successes are logged once per area and session, failures at most once a minute each. Areas are described relative to the pad ("2.0 km S of the pad"), never as coordinates.
- The log action is per-file: operators choose an individual log artifact before using `Download Logs` on web, `Share Logs` on mobile, or `View Logs` on desktop.
- Clear Logs removes locally stored debug logs without touching cached data or saved settings.
- Clear Current Data removes the current live telemetry and persisted telemetry cache without reconnecting or reseeding. New live packets can begin filling the dashboard again immediately after that.
- Cache Storage Limit defaults to `500 MB`. It is a budget/warning gate for data and map caches, not a hard filesystem quota.
- Data Cache can be disabled independently. When disabled, telemetry/layout restore data is not written or restored from the local data cache.
- Map Tile Cache can be disabled independently. When disabled, map tiles are fetched for display but not written to the persistent tile cache.
- Map Tile Prefetch can be disabled independently from normal tile caching.
- Clear Cache clears only frontend data/telemetry cache.
- Clear Cache And Map Tiles clears data/telemetry cache plus map tile cache.
- Clear All Caches clears data/telemetry cache, map tile cache, and layout/settings cache.
- Prefetch Map Tiles manually triggers the current map/user/rocket tile prefetch plan.

Map prefetch behavior:

- prefetch radius settings are separate for user and rocket
- radius values are shown and edited in the selected distance units
- the UI estimates user-radius, rocket-radius, and combined tile/cache usage from the sampled tile size
- persistent high-resolution prefetch is limited by the configured cache budget estimate instead of a fixed tile-count cap
- fixed tile-count caps remain only for memory-sensitive paths such as live tracking prefetch and DOM map rendering
- native/web tile caches are keyed by tile URL/Ground Station URL, so changing the configured URL invalidates old tile cache use for the new URL
- if the Ground Station is reachable, `/api/recent` overwrites the cached telemetry snapshot; cached telemetry is only a fallback

The dashboard reload button refetches and reapplies layout/config for the active Ground Station. On native builds it also reuses cached layout only when live layout fetch fails.

## Editing Themes

Built-in theme presets live in [`assets/themes/presets.json`](assets/themes/presets.json). They are validated in `build.rs` and compiled into the app at build time, so there is no runtime file dependency.

For easier editing or adding presets, use the local Tkinter editor:

```bash
python3 scripts/theme_editor.py
```

The editor writes back to `assets/themes/presets.json`. After saving, rebuild the frontend normally and the updated theme catalog will be embedded into the app.

Theme notes:

- `backend` is the only preset that applies Ground Station-provided palette colors; the settings UI labels it as the Ground Station theme
- all other presets use the compiled app theme palette
- the full window shell, menus, tabs, chart panels, and major dashboard pages are intended to follow the active theme
- button and panel colors are normalized to keep borders and text readable across themes

## Reading a chart

Data charts and connection interval history show elapsed time relative to the right edge of the sample window. The axis selects regular ticks in milliseconds, seconds or minutes to fit the available space. Select a point on the axis to read its time. Drag across an interval, pinch, or hold Ctrl (Command on a Mac) and scroll over the axis to zoom. With the axis focused, use the arrow keys to move the cursor, Shift and an arrow to pan, plus or minus to zoom, and 0 to reset. The legend names each series beside its line sample and follows the selected theme. Full screen expands one chart. In Connection diagnostics and Network Topology, the **Full screen** button grows when its label wraps. Connection history lists the time of each return after a recorded gap under Events.

**Graph readout.** Every graph in the app (live data charts, connection history, dashboard trend cards, simulation results, burn and fire reports, Motor & flight review, prediction accuracy, flight plans, FlightForge results, the calibration fit, DAQ validation and preview, the recording preview and the Replay graphs) shows the exact values under the pointer. With a mouse, hover the graph: a pop-up follows the pointer. On a touch screen, tap the graph; tap the same point again or anywhere outside the graph to close it, or tap elsewhere on the graph to move it. Escape also closes it. The readout snaps to the nearest recorded sample (never an interpolated value) and marks it, so a local maximum or minimum is easy to land on. It shows the sample's time in the graph's own time base and units (for example "−3.24 s" before the window end on live charts, seconds from ignition on reports, the UTC clock on the recording preview, the network clock to the millisecond on Replay graphs; a graph whose x axis is not time shows its own unit) and each series' value with its unit and colour. A series whose nearest sample is far from the snapped one is left out; one whose sample is at a slightly different time shows that time beside its name. Live charts update the readout while it is open, and a zoomed time axis is followed. The pop-up sits beside the marked samples, never over them, and stays inside the graph; a graph too short and narrow for it on any side gets it just above the graph, or, where nothing above the graph is visible, inside it at the larger margin. It only reads the graph: it sends nothing to the station. Implementation: `src/telemetry_dashboard/graph_readout.rs` (one shared component), `assets/browser/graph_readout.js`; tests `graph_readout_tests.rs`, `data_chart/readout.rs`, `tests/graph-readout.test.cjs`, `tests/graph-readout-browser.mjs`.

**Zoom and pan.** Every graph listed above, except the dashboard trend cards, zooms and pans the same way. These are the standard gestures, shared with FlightForge on the Mac:

- Zoom with a pinch on a trackpad or touch screen, or hold Ctrl (Command on a Mac) and scroll with a mouse.
- Pan a zoomed graph by dragging it, or with a sideways scroll or Shift and scroll.
- With a graph focused (Tab), plus and minus zoom, the left and right arrows pan, and 0 resets. A time plot's axis takes the same keys, with Shift and an arrow to pan.

The zoom is on the time (x) axis: the value axis keeps its range. While a graph is zoomed or panned, a **Reset zoom** button shows in its upper-right corner and returns it to its default view. Zooming all the way out does the same.

Scrolling the page still works over every graph:

- A plain vertical scroll wheel over a graph scrolls the page, zoomed or not. Only Ctrl or Command and the wheel, or a pinch (which browsers report as Ctrl and the wheel), zooms.
- On a touch screen, a one-finger vertical drag scrolls the page. A one-finger sideways drag pans a zoomed graph, and two fingers pinch.
- A graph that is not zoomed ignores drags and sideways scrolls, so a horizontally scrolling row still scrolls.

Graphs on one time axis zoom and pan together:

- all live data charts;
- all boards' connection interval charts;
- a simulation run's time charts;
- the review charts with the same reference (for example "s from ignition");
- a flight plan's curves;
- a FlightForge run's graphs;
- the recording preview traces;
- the Replay graphs.

The thrust plot, the prediction-accuracy chart (its split axis zooms on its own), the calibration fit and the DAQ preview and validation graphs zoom alone.

Live data charts and connection intervals keep a zoomed view on the same network times while samples arrive. When those times leave the kept window, the view stays at its oldest part. The DAQ validation graph has no network time, so while zoomed it keeps the samples it had when the zoom began. Reset makes a live graph follow the newest samples again.

Excluded on purpose:

- the dashboard trend cards and the saved-report cards' small thrust previews: glance-size pictures inside cards that you tap or drag in the layout editor; the same data has full, zoomable graphs on the Data page and in the report;
- the exported review SVG, a file, not a screen.

Zooming only changes the view: it sends nothing to the station. Implementation: `src/telemetry_dashboard/graph_zoom.rs` (one shared layer), `assets/browser/graph_zoom.js` (gestures, linked views, reset button), `assets/browser/time_axis_view.js` (draws a time plot's view); tests `graph_zoom_tests.rs`, `tests/graph-zoom.test.cjs`, `tests/graph-zoom-browser.mjs`.

## Telemetry Reseed Behavior

When the app reconnects or explicitly reseeds, it keeps existing chart history visible while reseed is in progress.

- `/api/recent` may return the legacy JSON array response
- native builds also accept streamed NDJSON from `/api/recent`
- WebSocket reconnects trigger telemetry reseed and preserve live rows received during reseed
- reseed status is shown directly on graphs so operators can tell whether it is running, succeeded, or failed
- if reseed fails after data was already visible, the app keeps the existing visible history instead of blanking the graphs
- the live 20-minute history window is pruned using local receive time, not packet/network timestamp, so delayed or skewed packets do not incorrectly evict visible history
- native builds keep the last valid layout per Ground Station URL plus a compact local telemetry snapshot so a failed connection attempt can still open the dashboard with the last remembered data/GPS/map state. Without a cached layout for that URL, the app shows the connection failure page.

**Tools → Reload** starts the app over like a browser page reload on every platform (native apps reload their webview document and mount a fresh app); layout, diagrams and every other station definition are read again. It waits for a command being sent. Saved layouts, vehicle geometry and System overview views are keyed by the app build, so a new build (web bundle, desktop or app-store update) never shows an older build's cached copy; native webviews never cache the app's own files. Station-side edits to the layout and System overview diagrams also arrive without a reload (`GET /api/definitions/version`, polled every 10 s; see [`docs/live-diagrams.md`](docs/live-diagrams.md#changes-on-the-station)).

If you are implementing the backend streaming path, use [`docs/backend-recent-streaming.md`](docs/backend-recent-streaming.md).

## Calibration Behavior

- The Calibration tab fetches both `/api/calibration_config` and `/api/calibration`, then caches the last successful responses per Ground Station URL for offline reuse.
- If the backend disconnects later, the tab keeps showing the last cached calibration layout/document instead of rendering blank.
- Unsaved calibration edits are stored locally as a draft per Ground Station URL, so switching tabs or remounting the page does not discard a local refit/edit before it is saved to the backend.
- Saving calibration clears the local draft and refreshes the cached backend copy.
- Choosing **Low to high** or **High to low** changes only capture direction; it does not clear points, change the saved fit, or submit calibration. Only the explicitly confirmed first capture of **New sequence** replaces existing points.
- Within a high-to-low sequence, choose **Finish at zero…**, remove all load, then **Capture Zero** to finish. Weighted raw measurements are preserved (this final measurement is not a tare shift). Review and **Save** separately.
- Captures cannot overlap, and delayed save responses cannot overwrite newer local edits.
- Zero-point changes include a `Preserve regression when changing zero point` toggle so operators can choose whether the existing fit shape should shift with the new zero or be recalculated independently.
- Calibration sensor definitions, channel ids, labels, colors, and allowed regression modes still come entirely from `/api/calibration_config`.

## ADC Over Range

The backend marks a DAQ value whose ADC channel saturated: bit `i` of a
telemetry row's `over_range` means `values[i]` is over range (that value is
`null`), and bit `i` of `over_range_low` means it was below −full scale. Rows
derived from DAQ channels (load-cell weight and fill percent, chamber pressure,
...) carry the bits of their source. Both fields are omitted when zero.

- Every value display (Data tab cards, the personal dashboard, Calibration live
  metrics, system overview) shows **OVR** (**−OVR** when low) in the danger style
  (`.gs-ovr`) with the tooltip "ADC over range: reading is not valid" — never a
  number and never the previous number. A `null` without the bit keeps the
  usual no-data text. Shared helpers: `telemetry_dashboard/data/over_range.rs`
  (`OverRange`, `Reading`, `ValueText`) and `latest_telemetry_reading`.
- Charts break the line over an over-range span (no bridging), shade the span,
  and draw a tick in the series colour at the top (high) or bottom (low) edge of
  the plot. Over-range samples never move the autoscale.
- A live capture on the Calibration page stops with an error if the channel goes
  over range; the calibration is not changed.
- The saved recording player has one replay banner. If the station refuses a recording, the player shows its reason. Its System overview follows the recording cursor and shows available historical observations.
- On Motor & flight, **Choose run** opens the recording picker. Choosing a recording replaces the live summary with its read-only player. Choose another recording to switch, or use **Close replay** to return.
- Motor & flight groups saved report cards by UTC date. The cards display the station’s recorded peak values in their supplied units and a small recorded curve when the index includes its samples. “No burn detected” cards omit performance values. Select a card to open the full report. When no measurements were saved, the selection still shows its name, status and simulation marker when supplied. A populated report title includes the mode when the station supplies one. On narrow displays or with larger text, readings appear below their labels. Source rows appear for the saved readings. Choose **All reports** to return to the list.
- A recording's Motor & flight summary (from Recordings, the fire archive or
  the newest capture) has a **Load-cell FFT analysis** section when the burn
  has load-cell samples. It shows:
  - each load cell's spectrum over the chosen window (4-term Blackman-Harris,
    with its ENBW and effective resolution shown), with its peaks numbered;
  - a **Top peaks** table: frequency, amplitude, height above the local median,
    Q, whether a notch is on it, and **Likely stand** with the station's reason;
  - a spectrogram with a colour legend.

  The **Filter** choice is **Recommended** by default: the station's notches
  for likely stand resonances, and a low-pass well above the thrust's own
  bandwidth when broadband ripple remains. The line under it says what is
  applied and how much it changed the total impulse. **Off** shows the
  readings as recorded. **Manual** takes the notches you add with a peak's
  **Add notch** and an optional low-pass, then **Apply**. Recommended and Off
  apply at once. The effect on peak thrust, impulse, burn time and average
  thrust is listed, with raw against filtered thrust and load cells. A
  warning appears when the impulse changes by more than the station's limit.

  Display options:
  - **dB scale** and **Log frequency**;
  - **Harmonic markers** of a peak;
  - the quiet, burn and tail spectra overlaid;
  - a peak's **Zoom**, which shows the frequencies around it (**Show all
    frequencies** returns).

  The spectra zoom and pan like every graph (pinch, or Ctrl/Command and
  scroll; drag; **Reset zoom**), and hovering shows the values.
  **Save for this fire** and saving runs are shown only to accounts the
  station lets save, and ask before saving. **Download CSV** gets the
  analysis with the saved choice. **Export analysis (.zip)** gets every FFT
  bin, the readings, the thrust, the spectrograms, the saved runs and a
  README. The recorded samples are never changed.
- **Custom FFT runs**, in the same section, take:
  - the signal and its source (SD and network merged, SD only or network
    only; sources without samples say why);
  - the range;
  - the window;
  - single or Welch (segment and overlap);
  - zero-padding 1 to 8×;
  - detrend;
  - amplitude or PSD.

  The station's plan (samples, averages, bins, resolution, ENBW, effective
  resolution) shows before running. **Run FFT** waits while the station
  refuses the settings, and the reason is shown.

  **Advanced options** (remembered on this device) adds:
  - Kaiser, Dolph-Chebyshev and 7-term Blackman-Harris windows;
  - multitaper (NW, K, adaptive, eigenvalue or unweighted weights);
  - a chi-squared confidence band;
  - the ADC noise floor for a span and bits;
  - the measured pre-ignition floor;
  - coherence, phase and transfer magnitude against a second signal;
  - a zoom FFT over a band.

  Runs are overlaid with a legend; each has **Download CSV**.
- Burn reports and the Motor & flight tab show the total impulse as a lower bound
  ("≥ …") when a thrust load cell was over range above full scale, and an
  "ADC over range" row with the unbridged over-range time.
- Recordings → Fire archive lists accepted fires first. The cards show the
  station's review status and reason, name, local time, impulse and fill when
  saved. Current stations leave definite non-burns out of the list. They can
  still list an accepted record, an import or incomplete measurements. Each
  card keeps the station’s explanation and the readings it supplied. Older
  stations use the burn flag to hide records without a burn.
  Details opens the full readings in titled groups, the thrust chart and
  replay; under Review, "Recording ended" says how the burn report's
  recording ended (for example "Launch clock reset"). Stations with a review
  route grant review access through `fire_review`. Older stations use command
  permission. The archive checks review access on entry. Opening Settings
  first is unnecessary. If access cannot be read, the records remain visible
  and the review controls stay hidden.
- Recording storage shows the current state, duration and disk use separately.
  In the recording preview, the file format menu shows short names. Open
  the information button for the differences between formats.
- Burn reports, Motor & flight and recording previews put the main readings
  above the details. On a narrow screen each value sits below its label.
  Missing readings stay out of the report. A saved zero remains visible.
  A report the station marks as having no burn says “No burn detected”.
  Chart numbers refer to the timed event list under each graph.
- In Data Export choose Offline HTML to open a replay in a browser or
  Portable JSON to import it into Replay. Choosing a format does not
  start a download.
- Burn reports, the Motor & flight tab and each fire in the fire archive show the
  station's computed motor data: tank pressure start / end / max, the chamber
  peak, the burn phases (liquid → vapour transition ± σ with its confidence and
  the channels that showed it; total, liquid and vapour burn time; liquid and
  vapour impulse and average thrust when the thrust was measured; tank empty;
  the station's notes) and the environment at the fire (N2O temperature and its
  source, ambient temperature and pressure). The station's phase `markers` are
  marked on the thrust and pressure charts with captions below. Both also show the
  measured-thrust label and the station's prediction against the measured burn
  (total impulse, burn time, liquid and vapour burn, transition, peak thrust)
  with the error.
- Settings → board health, DAQ input health, lists the channels over range now
  or within the last 10 minutes (now / latched, counts in the last 60 s and since
  DAQ boot, current episode length) and the DAQ's +3V3A (VDDA): warning outside
  3.15–3.45 V, danger above 3.6 V. It also shows the MCP3564R reference the DAQ
  applies and its source (station / flash / default), warning outside
  2.35–2.45 V or when the DAQ is on its default while the station's setting
  differs. The station setting is edited in Settings → Ground Station →
  Loadcells ("MCP3564R reference (V)", 1.9–2.6 V; loaded from
  `/api/calibration` `mcp_vref_v`, saved to `/api/calibration/mcp_vref`).

## Notes For Backend Authors

- Route paths are hardcoded in the frontend. Matching them exactly is the easiest path to compatibility.
- Some routes can safely return empty data structures. For example, `/api/recent` can return `[]` and `/api/gps` can return `{ "rocket": null }`.
- `/api/recent` can also stream newline-delimited JSON rows on native builds for faster reseed startup.
- The map uses `/tiles/{z}/{x}/{y}.jpg` by default. If you expose the map tab, provide that route or an equivalent reverse-proxied path.
- The map persists the last effective tile `max_native_zoom` per tile URL in browser/native storage and reuses it offline. Prefetch warms tiles around the viewport, user, and rocket from the effective minimum zoom through the remembered native max so zooming out can stay cached. Display zoom can overzoom above native tile zoom, but tile requests stay capped at native max zoom so cached high-zoom native tiles can still be restored after a backend disconnect.
- Map tile and offline data caches are isolated by configured Ground Station URL. Changing the URL prevents stale tile/data reuse from the previous URL.
- WebSocket message tags are case-sensitive because they are deserialized from Rust enum variant names.
- Commands are sent over WebSocket as JSON objects like `{ "cmd": "Abort" }`.
- Layout drives a large part of the UI. If your backend returns a small valid layout, the frontend can still function without the full production config.
- Raw `KG1000` is treated as raw-only telemetry. Backends should publish `LOADCELL_WEIGHT_KG` and `LOADCELL_FILL_PERCENT` explicitly if they want calibrated loadcell values and fill percentage to appear in labels/charts.
- `LOADCELL_FILL_PERCENT` should use the active fill target for the current flight state. Current behavior is nitrogen target during `PreFill`, `FillTest`, and `NitrogenFill`, and nitrous target otherwise.
- When `/api/fill_targets` is edited and saved, the frontend recomputes visible loadcell fill-percentage displays immediately from the latest calibrated mass and the new target snapshot.
- Ground Station-provided theme colors are optional and are only used when the user explicitly selects the `backend` preset.

## Regression Checks

Run the fast Rust regression suite before shipping layout, telemetry, chart, or reconnect changes:

```bash
cargo test
```

The current suite covers layout parsing/validation, sender-aware chart series, launch-clock monotonic behavior, and state/data chart regressions, including current loadcell display behavior.

Run `tests/check-web-build.sh` from the repository root to compile the app for
`wasm32-unknown-unknown` with the web feature and treat app warnings as errors.

Run the browser suite (real Wasm against synthetic stations; no hardware):

```bash
PLAYWRIGHT_MODULE=/path/to/node_modules/playwright/index.mjs CHROME_BINARY=/path/to/chrome \
  scripts/run-browser-suite.sh [--media] [--jobs N] [--skip-build] [--gs ../GroundStation26]
```

It builds the release bundle and the preview examples, produces the inputs some
tests need (Rust-exported replay HTML, GroundStation's display-history fixture,
its chamber layout), serves the previews, runs every test in `tests/` and stops
everything it started. `--media` also starts the isolated media fixture (Docker
MediaMTX, synthetic AAC cameras, `serve_synthetic_media`, a debugging Chrome and
a recording clip) for the broadcast, model and voice chat tests; without it those
are reported as skipped. See GroundStation26 `docs/backend/broadcast-studio.md`.

**Before any push that touches the Actions page, the press script
(`static/activation_gesture_guard.js`) or the command confirmation**, run the press
comparison on the build that is pushed, with nothing else running beside it:

```bash
PLAYWRIGHT_MODULE=... CHROME_BINARY=... GS_UI_BUNDLE=<public folder of the build> \
  node tests/actions-press-comparison-browser.mjs
```

It presses Launch, Igniter, Pilot, Dump, Start fill and Nitrous with mouse, pen,
touch, Space and Enter, also while cards come, go and move, and compares every
result with the app before the cards got fixed keys
(`tests/fixtures/actions-press-before.json`). ABORT must be sent in all of these
cases. A held Close of a supply valve is kept although the old app lost it, if the
valve was reported open the whole time. A difference is a change of how a command is sent: it needs a decision,
never a new recording.

Run the performance and battery smoke (the release bundle against a synthetic
station streaming at flight rates):

```bash
PLAYWRIGHT_MODULE=/path/to/node_modules/playwright/index.mjs CHROME_BINARY=/path/to/chrome \
  scripts/run-perf-smoke.sh [--skip-build] [--scenarios dashboard,map-3d] [--timers] [--mutations]
```

Each scenario (dashboard with live graphs, Telemetry charts, 2D map, 3D map,
network topology, layout editor, live diagrams) is measured live, idle and with
the page hidden. It counts what the page asks the browser to do (animation
frames, timer callbacks, DOM mutations, WebGL and canvas draws, layouts, style
recalcs) rather than wall time, so a busy machine does not fail it, and compares
them with `scripts/perf/baseline.json`; idle and hidden pages also have absolute
ceilings. `--timers` and `--mutations` show which loops and elements the work
comes from; `--mutations` also splits the WebGL and 2D canvas draws by canvas
(the 3D view, the 2D map under it, offscreen imagery textures). `--tile-delay MS`
answers every map tile late, so the maps are still loading in the measured
windows as on a slow runner or link. The `perf-smoke` CI job runs it on the web release build with
`--baseline scripts/perf/baseline-ci.json`: the runner draws WebGL in software
with its own Chrome, so GL-heavy windows (maps, orbit) cost differently there
than on a developer machine. That file holds the medians of the job's own
`perf-smoke` artifacts and the same absolute ceilings as `baseline.json`. After
an intended change in cost, download the artifact of a few CI runs
(`gh run download RUN_ID -n perf-smoke -D ci-perf/RUN_ID`) and rebuild it with
`node scripts/perf/update-ci-baseline.mjs ci-perf`.
`node scripts/perf/map-bench.mjs --bundle A=DIR,B=DIR [--runs N] [--cpu-throttle N]`
benchmarks the 2D map alone, for comparing builds (say two MapLibre versions)
on one machine: per phone (430x932 at 3x) and desktop size it times loading the
Recovery Map tab, a drag, wheel zooms, eased camera moves and live telemetry,
and reports MapLibre's main-thread ms per frame, frame intervals, WebGL draws
per frame, script and task ms per second (medians and p95s), the JS heap and
the loaded bundle's size. Bundles run interleaved so a busy machine slows each
alike; it gates nothing.
`cargo test alloc_budget -- --nocapture` prints the allocation counts of the
hot telemetry decode and trend paths, which have budgets of their own.

Backend contract tests decode real GroundStation26 replies and websocket frames
(copied into `tests/fixtures/backend-contract/`) with the UI's own types:

```bash
cargo test backend_contract -- --test-threads=1
python3 scripts/check_backend_contract_fixtures.py   # copy matches ../GroundStation26? --update refreshes it
GS_CONTRACT_FIXTURES_DIR=../GroundStation26/backend/tests/contract-fixtures cargo test backend_contract -- --test-threads=1
```

The backend regenerates its fixtures with
`GS_UPDATE_CONTRACT_FIXTURES=1 cargo test -p groundstation_backend contract_fixtures`.
See [`docs/backend-contract-tests.md`](docs/backend-contract-tests.md).

## Reference Files

- Acceleration graph screening and peak preservation: [`docs/acceleration-display.md`](docs/acceleration-display.md)
- Startup screen (the dark loading screen while the web app downloads, Retry when it cannot start, and the dark native window, webview and launch screens): [`docs/startup-screen.md`](docs/startup-screen.md)
- Desktop window (maximised on first launch, then the size and place it was left at): [`docs/native-persistence.md`](docs/native-persistence.md#desktop-window)
- Map tile pre-cache (what is cached in the background so the map works without the station, and its limits): [`docs/map-tile-precache.md`](docs/map-tile-precache.md)
- API reference: [`docs/backend-api.md`](docs/backend-api.md)
- Backend contract tests: [`docs/backend-contract-tests.md`](docs/backend-contract-tests.md)
- Streaming notes: [`docs/backend-recent-streaming.md`](docs/backend-recent-streaming.md)
- Minimal layout example: [`docs/api-examples/layout.minimal.json`](docs/api-examples/layout.minimal.json)
- WebSocket examples: [`docs/api-examples/websocket-messages.json`](docs/api-examples/websocket-messages.json)

### Explicit targets and Docker builds

```sh
python3 build.py --target list
python3 build.py --target web,linux-arm64 --docker --release
python3 build.py --target android --docker --package-type apk
python3 build.py --target all --no-sign
python3 build.py --target all,sims --docker --no-sign
python3 build.py --target web,linux --docker --dry-run
```

`all` selects every listed device/desktop/web target; `all,sims` adds iOS and Android simulator builds. Builds run sequentially, retain per-target output in `artifacts/<target>`, and report failures together. These are builds, not simulator launches or device installs.

### Watch companion targets

```sh
python3 build.py --target watchos --no-sign          # iOS app + embedded Apple Watch app (macOS)
python3 build.py --target watchos_sim,watchos_sim_intel --debug
python3 build.py --target wearos,wearos_sim           # Wear OS APK (Linux/macOS, or --docker)
python3 build.py --target watchos,wearos --dry-run    # print the Xcode/Gradle commands only
```

| Target | Builds | Watch architectures | Runner |
| --- | --- | --- | --- |
| `watchos` | `ios` app with `GS26Watch.app` embedded at `GS26.app/Watch/` | `arm64_32`, `arm64` | macOS + Xcode + XcodeGen |
| `watchos_sim` | `ios_sim` app with the watchOS Simulator app embedded | `arm64` | macOS (Apple silicon) |
| `watchos_sim_intel` | `ios_sim_intel` app with the watchOS Simulator app embedded | `x86_64` | macOS (Intel) |
| `wearos` | Wear OS APK (`dist/GS26-WearOS.apk`) | `arm64-v8a`, `armeabi-v7a` | JDK 17/21 + Android SDK 36, or `--docker` |
| `wearos_sim` | the same APK for the Wear OS emulator | `x86_64` | as `wearos` |

The watch apps contain no Rust, so no extra `rustup` targets are needed: the
watchOS targets add the phone app's iOS triple and build the Swift app from
`watch/apple` with `xcodegen` and `xcodebuild` (unsigned, `CODE_SIGNING_ALLOWED=NO`).
Simulator builds are ad-hoc sealed after embedding. A signed `watchos` build
embeds the watch app and signs it first with its own profile, set in
`IOS_WATCH_DISTRIBUTION_MOBILEPROVISION` (bundle id `com.UBSEDS.GS26.watchkitapp`).
The Wear app is Kotlin only, so one ABI-neutral APK serves every watch and
emulator ABI; `wearos*` run `watch/wear/gradlew :core:test :app:assemble<Debug|Release>`
with the phone's application id from `Dioxus.toml`. Release APKs are signed
with the phone app's key (`ANDROID_KEYSTORE_PATH`, `ANDROID_KEY_ALIAS`,
`ANDROID_KEYSTORE_PASSWORD`, or the CI development key), because the Wear Data
Layer only pairs apps signed with the same key. `--final` is not supported for
watch targets yet. `all` includes `watchos` and `wearos`; `sims` includes the
three watch simulator targets. See `docs/watch-companion.md`.

#### Deploy to a watch for testing

```sh
python3 build.py watchos_deploy [debug] [existing] [watch=<name|udid>]           # watch app only
python3 build.py watchos_deploy with_ios [debug] [existing] [watch=<name|udid|skip>] [phone=<udid>]
python3 build.py watchos_sim_deploy [debug] [existing] [with_ios]
python3 build.py wearos_deploy [debug] [existing] [serial=<ip:port>]
python3 build.py wearos_sim_deploy [debug] [existing] [serial=emulator-5554]
```

`watchos_deploy` builds only the watch app (xcodegen + xcodebuild), dev-signs it
with the watch development profile and installs it directly on the selected watch
with `xcrun devicectl device install app`; the iOS app is not built or touched. It
needs Xcode 15+, a watch development profile for `com.UBSEDS.GS26.watchkitapp`
(`Groundstation_watch_dev.mobileprovision`, `IOS_WATCH_DEVELOPMENT_MOBILEPROVISION`,
or an installed Xcode-managed profile) listing the watch's UDID, Developer Mode
on the watch, and the watch unlocked and on its charger. `watchos_deploy with_ios`
also builds the iOS app with the watch app embedded and installs **only the phone
app** with `ios-deploy` (needs `ios-deploy` and the iOS development profile above).
The iPhone's own companion install then delivers the embedded watch app; the deploy
waits (up to 900 s, `GS26_WATCH_COMPANION_TIMEOUT=<s>`) until
`xcrun devicectl device info apps` reports it on the watch at the phone's
version/build, and on timeout says where to read appconduitd's error. It never
installs the watch app directly as well: that races the companion install, which
later fails and marks the watch app not installed. `with_ios watch=skip` installs
the phone app and does not wait. Like `ios_deploy` it only installs; open GS26 on the watch.
`watchos_sim_deploy` uses the `(active, connected)` simulator pair (other pairings of
the same devices are reported with the `xcrun simctl unpair` command, never removed),
or creates one, boots both and installs and launches only the watch app; it stops if the
phone simulator's app embeds a different watch version/build. `with_ios` installs only the phone app, waits for the companion
install (up to 300 s) and confirms it with `xcrun simctl listapps`; if it has not landed, it says so, prints
appconduitd's errors (the `ACXErrorDomain` one first) and falls back to `xcrun simctl install <watch> <watch .app>`.
It launches both only when listapps then reports the build just made; a failed fallback install or another
version/build exits non-zero with the expected and reported build. The Wear OS actions
use `adb` (a watch over Wi-Fi debugging, or a running Wear OS emulator) and, like
`android_install`, install without launching. Every watch action and watch
`--target` checks for `xcodegen`, Xcode (`xcrun`/`xcodebuild`), `ios-deploy`
(`watchos_deploy with_ios` only) or the Android SDK and `adb` before building and prints the
install command (`brew install xcodegen ios-deploy`) if one is missing. Details
and troubleshooting: `docs/watch-companion.md`, "Deploy to a watch for testing".

Docker provides reproducible web, Linux x86-64/ARM64 and Android builders using `Dockerfile.builder`. Web builds use the host architecture because their Wasm output is architecture independent. Docker Buildx and cross-architecture emulation are required when the builder architecture differs from the host. Native macOS/iOS targets require macOS and Xcode; Windows requires a Windows worker with MSVC/WebView2 tooling. Those targets use the native worker even with `--docker`; unsupported host targets fail explicitly, so `all` across every OS requires the corresponding workers. `--no-sign` leaves iOS as an unsigned app bundle. `--docker-image` selects an existing compatible Linux/Android builder. Signing credentials are not copied into images.

### Choosing the Linux packages

A Linux build makes every package by default: AppImage, `.deb`, `.rpm`, Arch
(`.pkg.tar.*`) and Flatpak, each skipped with a warning when its tool
(`linuxdeploy`, `dpkg-deb`, `rpmbuild`, `makepkg`/`fakeroot`/`pacman`, `flatpak`)
is missing. `linux=LIST` chooses the steps:

```sh
python3 build.py linux linux=appimage,deb,rpm,arch   # e.g. the native build on the Raspberry Pi: no Flatpak
python3 build.py linux linux=deb                     # only the .deb
python3 build.py linux linux=none                    # binary only, no packages (its path is printed)
python3 build.py linux linux=all                     # the default
python3 build.py --target linux-arm64 --docker --linux deb,rpm
GS26_LINUX_PACKAGES=appimage,deb python3 build.py linux   # for wrapper scripts; linux= / --linux wins
```

Steps are `appimage`, `deb`, `rpm`, `arch` and `flatpak`, comma-separated, in any
order (they always run in that order); `all` and `none` stand alone. An unknown
name stops the build before anything is compiled and lists the valid ones. A
step named in the list is required: if its tool is missing the build fails
instead of skipping it. `--docker` passes the choice into the builder container.
Every Linux package in `dist/` is deleted before the build, so `dist/` holds only
the packages this run produced, never an older package left by an earlier run.
`existing` builds and packages nothing, so it is refused together with `linux=` or
`GS26_LINUX_PACKAGES`.

### Final signed releases

```bash
python3 build.py --target macos --final
python3 build.py --target ios --final
python3 build.py --target android --final --package-type aab
```

`--final` requires a release build and conflicts with `--debug` and `--no-sign`.
macOS signs with Developer ID, submits to Apple notarization, staples the ticket,
and verifies Gatekeeper acceptance. `NOTARY_PROFILE` overrides selection; otherwise
an explicitly configured Apple ID/team/password is used, or the sole stored
notarytool profile is detected from Keychain attributes (no password enumeration).
If several profiles exist, select one explicitly. iOS creates and verifies a
distribution-signed IPA with its matching profile. Android requires the release
keystore and signs/verifies the selected APK or AAB, including after Docker builds;
signing happens on the host and passwords are passed through the child environment.
Simulator targets skip final signing. Other targets build normally. Existing
platform signing defaults remain available without `--final`; the flag additionally
requires the complete distribution workflow. It does not upload to app stores.

### Prepare browser dependencies without a UI build

`python3 build.py --prepare-browser-assets` verifies or fetches the generated
MapLibre files used by both the UI and the backend asset catalog. It does not
install Rust tools, compile the UI, sign packages or select a platform. Frontend
Cargo builds and backend-only GroundStation Cargo builds call the same stager.
Python 3.10 or newer is required; `GS_PYTHON` can select its executable for Cargo.

MapLibre is pinned to **5.24.1**, the last 5.x (6.x ships only an ES module and
needs WebGL2). Out of the box 5.x drew 60% more WebGL calls per second on the
live 2D map (3914 vs 2468 in the perf smoke): it writes each tile's clipping mask
twice, a pass with borders for the globe's subdivided meshes and one without,
and under the flat projection both are the same quad. The 2D map skips the
first pass while the projection is not subdivided
(`skipRedundantClippingMaskPass`), which brings it back to 4.7.1's count (2495
vs 2471). 5.x also draws at once (`redraw`) when its container is resized, so a
2D map paused under the 3D view or off screen holds that call as it holds
`triggerRepaint`. Chrome's `ScriptDuration` reads higher on 5.x because 4.x drew
its frames inside promise callbacks, which that metric leaves out; task time
and MapLibre's own ms per frame are the comparable numbers
(`scripts/perf/map-bench.mjs`). The globe is not used: the map keeps the
default Mercator projection.
Its CSS/JS SHA256 pins were verified against
the official npm package after checking the package's published SHA512 integrity.
Existing source files and cached files are checked against those same pins.
`MAPLIBRE_GL_VERSION` still permits an explicit alternative version; its cache
receipt records the downloaded byte hashes, and is checked on reuse.

The stager uses the operating system's user cache by default. Set
`GS_BROWSER_ASSETS_CACHE` to a writable shared cache for offline/container builds,
or use `--cache PATH` with the preparation command. A cold offline checkout needs
a previously verified cache. Missing, partial or placeholder assets fail clearly;
they are never replaced by blank scripts/styles. Native advisory locks coordinate
parallel builds and release automatically after a killed build. Files are written
atomically and the version stamp is updated after both assets validate.

`MAPLIBRE_GL_BASE_URL` is an optional HTTPS mirror override. Credentials and query
strings are rejected; HTTP is restricted to loopback test fixtures. Generated
files remain under `static/vendor/maplibre-gl` in the selected frontend checkout,
not in the parent GroundStation source.


Warning and error indicators in the sidebar, tab navigation and status card pulse together using station network time. Before this device receives a clock sample, its indicators share one local rhythm. With reduced motion enabled, their highlight stays steady.

In **Warnings** and **Errors**, the station can group a duplicate warning with the related active error. If the station identifies a reviewable board disconnection there, an administrator may choose **Acknowledge board outage**. Both viewers then see who reviewed the outage. The error keeps its original message and active indication until the station reports a change.

When an outage needs review, the Errors button in the status header shows both the error count and the number of outages to review. At larger text sizes, this caption and the outage acknowledgement button wrap to keep their full labels readable.
### Desktop keyboard shortcuts

Open **Help → Keyboard shortcuts**, press **?**, or open **Settings → Client →
Keyboard** to see this device’s shortcuts. The desktop menu uses Command on
macOS and the Windows or Linux window convention on other systems. Search
focuses a visible search field. Page shortcuts follow the sidebar order.
Typing in a text field and handling a dialog keep their existing keys.
Enter or Space on a focused command button sends it like a click (with the
station's confirmation when it asks); no other key sends a command, and Cancel
has the focus when a confirmation dialog opens.

See [desktop keyboard shortcuts](docs/desktop-keyboard.md) for the platform
table and original desktop guidelines.

In [Replay](docs/replay-workspace.md), **Cameras** shows the saved feeds and
their playback intervals. Add a camera or a recorded program alongside another
view. Each uses the same timeline. A gap clears the previous frame.
If access ends, every open camera in that recording stops and explains why.
A missing clip or one over 64 MiB leaves other clips playable. The player
skips a clip that the station lists as too large before downloading it.
See [Saved cameras](docs/replay-cameras.md).
