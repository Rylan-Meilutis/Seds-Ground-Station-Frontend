# Saved cameras in Replay

Open a saved recording, then use a pane’s **Choose view** button to select an archived camera or main stream. The name comes from the saved source. A main stream appears only when the archive identifies a recorded program segment. The workspace shares one camera index across its panes. Each visible video uses the same recording time, play state and speed as the timeline.

The station index is a read-only request to `GET /api/recordings/{id}/replay/video`. It requires permission to view data and manage streams. The index supplies the recording ID, its time bounds and descriptors for archived MP4 segments. The selected pane reads its segment through the existing authorized media reader. Switching panes, seeking and changing speed reuse the index.

If the station asks you to sign in or denies access, playback stops in every camera pane for that recording. If a single clip was denied, each pane explains the shared stop and still offers **Choose view**. The player releases each video and its temporary address as soon as it receives the refusal status. It skips the diagnostic body. The player skips clips advertised above 64 MiB without downloading them. An oversized, missing or unreadable clip leaves the rest of the timeline available. Seek to another clip to keep watching.

An included file video uses the selected bundle’s media index and MP4 bytes. Opening a plain replay document or a bundle without video leaves the camera view unavailable. Camera preferences keep a role and source ID. Video bytes and addresses stay out of preferences.

## Time and gaps

The start of a segment is inclusive and its end is exclusive. Playback offsets use the segment’s original start, including when a segment begins before the selected recording. A change of track or segment retires the old decoder. Only the visible selected streams decode video.

Current station and bundle exports identify their time basis as `name_local_time_and_last_write` when the archived start and end can be aligned. An estimated, missing or unrecognized basis supplies no synchronized frames. An overlap on one track clears the frame for the ambiguous span. During a gap the pane shows the next usable video time, if known, in the timeline’s network-time format. A shorter decoded MP4 clears its last frame when its own media duration ends. The existing playback limit is 64 MiB per segment.

Each camera fits the whole recorded image into its share of the split and keeps the original proportions. Resize the divider or choose a single camera view for more detail. The preset checks place a marker inside the top left and a border near every edge, so a cropped video is visible in the captured frames.

The synthetic browser driver uses a generated two-colour clip to compare actual decoded frames before and after seeking, play/pause, speed changes and track switching. The file adapter tests use invented in-memory entries for timing provenance, program identity, overlap and gaps. [Browser driver](../tests/r1-cameras-browser.mjs) · [File adapter cases](../src/telemetry_dashboard/replay/workspace/cameras/catalog_tests.rs)

The original saved-video test entry now runs the same workspace cases. These also hold an index or a segment read open, return an empty index, truncate a clip, and disconnect a peer displaying two synchronized videos. The last case checks that the old elements stop playing and both object URLs are revoked. Set `GS_VIDEO_STEADY=1` for the additional six-second paused-clock check without screenshots. [Original runner entry](../tests/saved-video-browser.mjs) · [Synthetic media routes](../tests/fixtures/saved-video/peer.mjs)

The former **Recorded video** disclosure, its expanded state, the checkbox picker and the deferred first index read belonged to the #438 player. To reproduce its historical before-controls images, use the runner and fixture from revision `9776ea03` with the corresponding historical bundle. The workspace now reads one authorized index when the recording opens and its **Cameras** menu controls which saved feeds are visible.
