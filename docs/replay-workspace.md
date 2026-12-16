# Replay

The read-only workspace replaces the former 3D replay page. Open **Replay** in
the sidebar or bookmark `/dashboard?tab=replay`. Use **Map** for the current
flight. The [tab and bookmark guide](recorded-vehicle-replay.md#the-replay-page)
lists the earlier links that still open Replay.

Choose a saved recording here, or choose **Replay** on a recording.
The saved run picker opens the same page. A shared link starts at
`/dashboard?replay=<recording-id>` with a URL-encoded ID. The receiving person
needs access to the recording on that station.

Search by title or type. The list groups kept captures and older saved recordings
by local date, newest first. It leaves rolling segments, current writers and
attached files on the Recordings page. **Open file** accepts portable JSON and
replay bundles. A file opens paused and supplies its own history, map data and
included media. Missing content is identified in the affected pane.
**Explore offline** opens the separate demo dashboard. Opening a file from the
demo switches to Replay, and **Close replay** returns to the demo.

## One recorded instant

Each selection starts paused. Choose another recording to start a new timeline.
Closing the picker leaves the current recording open. **Close replay** returns to
the opening page or the saved list. A replaced recording loses its samples,
event list and video readers. The player exposes no station controls.

In an archived HITL session, **Recorded diagram** changes the drawing.
The source of a reading, the recorded mode and the time stay the same.
A saved empty drawing list stays empty. If a file carries only the vehicle
outline, the drawing follows the explicit mode at the cursor when available.

Use the [timeline](replay-timeline.md) to play, pause, change speed or jump to
an event. The arrow keys step one second. Home and End go to the limits.
Events use recorded network timestamps. Two events at one instant stay separate.
The display uses the device's local offset at each instant and the selected
12-hour or 24-hour clock. A station time zone is not stored with older recordings.

The player reads at most 30 seconds and 32 channel types per sample request.
It uses the recording's saved upper row ID. A seek into a new window clears the
previous readings while the new window loads. Gaps, expired samples and unknown
sources do not acquire current readings. A connection change rechecks the same
station and account before reopening history. An access change retires that view.

## Choose views

- [Arrange panes](replay-layout.md) side by side or above one another. Resize a
  divider or edit its size with the keyboard. Save a layout by name on this
  device. On phones choose Stack or Swipe.
- [3D flight](replay-terrain.md) uses the map's existing tile cache for imagery,
  terrain and buildings. Where coverage is missing the player labels the
  wireframe. A device without WebGL2 can show the cached map in 2D.
- [System overview, sensors, valves and report graphs](replay-observations.md)
  use the selected recording. Choosing another available drawing for a HITL
  recording changes the drawing alone. **Recorded details** shows more saved
  data for the same instant.
- [Cameras](replay-cameras.md) lists the available video intervals. Station
  video requires permission to view data and manage streams. A file supplies
  its included segments. Show or hide saved feeds without moving the cursor.
  A missing or ambiguous interval clears the image.
- [Opening files](replay-portable.md) uses the same workspace without a station.
