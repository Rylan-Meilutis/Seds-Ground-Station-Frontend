# Saved readings and report graphs

In Replay, choose **Sensors**, **Valves**, **System overview**, or **Report graphs** in a pane. All four follow the same recording and time cursor. Changing pane or scrubbing backwards selects observations from that instant.

**Sensors** shows the readings named in the archived diagram and any additional named channels from the saved data layout. Values retain their archived units or channel labels. The sender and sample time identify the observation. A zero is a reading. A missing value, an expired sample and a reading beyond the sensor’s range have distinct labels. An unqualified diagram binding shared by several senders is marked ambiguous. An archived network membership observation says “Seen in recording.” An explicit health observation can supply a board status.

**Valves** shows the saved diagram’s labels and recorded position feedback as text. “Sampled” gives the time of an observation. A position transition can have occurred before that sample. A gap or an expired validity interval removes the position. A stale but retained observation is identified as stale. The source of the drawing appears above the rows, including when the archive reader uses a named mode template.

**System overview** uses the existing historical diagram. It shows its layout source, a drawing and accessible reading labels. When text grows, the drawing makes room for each full recorded reading and its unit. A short desktop pane scrolls through the drawing at its readable scale. A supported HITL profile selects a drawing while retaining the recorded samples and mode timeline. A recording with no usable drawing shows an unavailable state.

**Report graphs** shows saved, time-aligned series with their labels, units and any saved simulation marker. The dashed line follows the shared cursor across the recording interval. The value beside each series appears only for a sample at the selected time. Between observations the chart says “Between recorded samples.” A missing value breaks the line. Blank areas before or after available data remain blank. Coincident conflicting values, reversed timestamps and missing time bounds have explicit unavailable states.

When the station asks you to sign in or denies access while fetching another block of saved readings, Replay closes the recording, including saved cameras. Choose **Try again** to ask the station for fresh access. A temporary read failure leaves the recording open with a message in place of the missing readings. Files opened directly on your device need no station connection.

Small diagrams stay near their original scale on wide screens. If a split is too short for the drawing and its readings, scroll the pane to see the full list. On a smaller screen with enlarged type, scroll down past the replay banner to reach the drawing and the timeline.

At larger text sizes, a recorded rectangular label can use open space around it. Where adjacent markings leave no room, the drawing provides more space to pan. The recorded links keep their original positions.

## Inputs to the pane

The pane receives the selected recording context, historical display profile, channel labels, the frame at the shared cursor and its saved overlays. It performs no network requests. The established saved report field is `thrust.points`, with pairs of absolute network milliseconds and newtons. The workspace can also supply `series` entries with a label, optional unit, source and simulation flag, and ordered `[network_ms,value]` pairs. A null value represents a gap. An importer with offsets needs an explicit recorded network-time origin before supplying a series. Units and timestamps are used as supplied. Graph scaling changes the drawing coordinates only.

For example, an invented light meter can supply three observations with a gap.

```json
{"series":[{"label":"Desk light","unit":"lx","source":"Desk meter","points":[[1000,0],[2000,null],[4000,8]]}]}
```
