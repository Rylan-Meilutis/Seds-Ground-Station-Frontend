# Recorded timeline

The time beneath the Replay panes is the selected recording’s network timestamp. Drag the slider to seek. With the slider focused, the arrows step one second and Home and End jump to the first or last recorded instant. Play and the playback speed apply to the same cursor. The speed picker follows the app theme and uses the system control in forced colors. A one-instant recording shows its observed time and any recorded events.

The recording list keeps the duration and its unit together. In Sensors, AM or PM moves with the sample time when the caption wraps. For a recording that starts and ends on one day, the event list keeps that date together.

Open **Events** to see the full recorded names, times and supplied sources. Entries are ordered by recorded timestamp. Two entries at the same millisecond each have a Jump button. Jump moves the cursor to that millisecond and returns focus to Events. Close or Escape returns without seeking. The timeline keeps a mark for every listed entry and shows the captions that fit.

**Network time** uses the app’s saved 12- or 24-hour setting, including when a file opens directly from the connection screen. For recordings without a historical station time zone, the app displays each recorded instant in the device’s local time at that date, as on the recording picker. The cursor and the next recorded voice use the same clock and show milliseconds. Events spanning midnight show the date on each row. **Elapsed** is the difference between the cursor and the observed start, including gaps in the recording.

The workspace provides the recording bounds, selected time, playback state and events. The timeline emits absolute seek times and play or speed choices to that owner. Its labeled rail uses the shared chart tick intervals. Every event needs a timestamp, and the supplied provenance can be read from either `source` or `provenance`.

## Local synthetic coverage

The Rust timeline tests cover coincident events, recorded text, source aliases, absent timestamps, inclusive bounds, elapsed time and keyboard endpoints. The axis cases use invented timestamps and measured label widths. From the app root those cases can be run with `node --test tests/r1-timeline-axis.test.cjs`. The compiled Replay browser suite owns the interaction checks against the panes.
