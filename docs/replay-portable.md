# Portable files in the Replay workspace

Choosing or dropping a file on the connection screen opens Replay directly and pauses it at the first saved instant. Close replay returns to the opening screen. Opening a file from the demo stops the demo clock, and closing that file takes you back to the demo.

A portable replay uses its saved network timestamps. Drag the timeline or choose an event to inspect the file at that instant. The file supplies its display label, recording identity, saved layout labels and recorded mode when available. A file without a title uses its recording name or file name. A prediction keeps its saved provenance.

The file reader indexes each sender and data type once. At the cursor it selects the latest saved row up to that time, including its decoded fields, channel gaps and expiry. For rows at the same instant, the larger saved row ID wins. An exact tie uses the later entry in the file. A sensor has no sample before its first row. A supplied validity end lets the pane show when a sample has expired. An archive without validity ends supplies no explicit gap boundary for those rows.

Included trajectory points, state changes, alerts and named review events use their saved timestamps. The event list keeps distinct entries at the same instant. Terrain, map tiles and camera media come from the selected file. Graphs use the recording's time-aligned overlay when bundled. A file with only sensor rows can still be inspected when optional panes have no content.

The supported file formats and bundle contents are described in the [offline file contract](backend-contract.md#10-offline-replay-files) and [replay bundle format](replay-bundle.md).
