# Recorded 3D map

Choose **3D flight** in a replay pane to see a saved track. The workspace scrubber selects the time for every pane. The line ends at the latest saved fix at or before that time. A known gap clears the position marker and breaks the line. Drag sideways or focus the map and press Left or Right to rotate it. Rotation leaves the replay time unchanged.

Use **Follow** to keep the current recorded position in view as the timeline advances. Turn it off to see the whole track. The pane indicates north and shows altitude and speed when the recording supplies them. In a gap, the pane clears those readings and pauses tracking until the next recorded position.

When you open a station recording, Replay reads the coverage list from that station’s C13 map cache. As you play or seek, the recorded position determines which saved heightmap, imagery and building footprints to show. An earlier read that finishes late cannot replace the area now in view. The optional finer heightmap uses the same cache. A portable replay uses the trajectory and map data retained in that file. Both paths use the map’s bundled terrain and building renderer. Map attribution is available below a textured scene.

A device without WebGL2 draws the same cached raster, saved building footprints and track on a top-down 2D map. The pane shows the recorded wireframe outside all cached areas or when the source lacks imagery, terrain or buildings. Entering a covered area restores the map, even if the recording started outside coverage. Reopen the recording to pick up newly cached areas. A recording without a saved fix shows an empty state. Switching recordings retires the preceding pane and its pending cache reads.

## Cache compatibility

C13 records a bounded index of its saved heightmap centres and data versions when the map reads them. The imagery and terrain bytes stay in their existing storage. A heightmap saved by an older build enters the index the next time C13 reads that area, including a regular cache hit. The replay view reads the index and existing cache only.

## Synthetic checks

- The Rust tests in `replay/workspace/terrain/cache.rs` cover the accepted heightmap key, coverage, station ownership and data version.
- `node --test tests/r1-terrain-cache.test.cjs tests/r1-terrain-panes.test.cjs` covers the original one-argument tile helper, explicit provider lookup, independent cursors, recording replacement and missing fixes.
- `node tests/r1-terrain-browser.mjs` uses the replay workspace’s closed Playwright peer and a compiled bundle supplied in `GS_UI_BUNDLE`. It builds two invented areas in memory with separate heightmaps, footprints and raster tiles. It checks initial gaps in coverage, seeks in both directions and a delayed response from the previous area. It exercises real C13 station-cache reuse and portable-file rendering, missing imagery and buildings, keyboard rotation, gap and rewind. A separate case disables WebGL2 and checks pixels from the synthesized raster and footprint, then checks leaving and returning to cached coverage. The harness accepts `GS_REPLAY_WIDTH`, `GS_REPLAY_THEME`, `PLAYWRIGHT_MODULE` and `CHROME_BINARY` like the other R1 browser checks.
