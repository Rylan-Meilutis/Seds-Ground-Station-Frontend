# Flight paths: shared rules

Every view that draws a flight path (Mission Live's trajectory view, the 2D
and 3D map path layers) uses one module for the path itself:
`station_ui/rendering/three/trajectory-path.js`. It has no DOM and no three.js:
numbers in, typed arrays out, so WebGL, MapLibre and a canvas can all use it
and node's test runner checks it (`tests/trajectory-path.test.mjs`). The app
serves it at `/assets/three/trajectory-path.js` (bundled in the native apps,
`src/native_assets.rs`; the station serves the same file).

Coordinates are local metres east/north/up (`localFrame(origin)`, normally
around the pad); times are milliseconds on the station's clock.

## The flown path (`FlownTrack`)

- **Smooth, never past the data.** Between samples the path is a
  shape-preserving cubic Hermite curve over time, per axis (PCHIP,
  Fritsch-Carlson tangents with the Fritsch-Butland weighting for uneven
  spacing). Sparse or irregular packets give a smooth arc with no straight
  segments or zigzags, and the curve never overshoots its samples: no loop at
  apogee, no dip under the ground. A sample's measured velocity, when there is
  one, is the tangent there (real tangents give the physical arc between sparse
  fixes), kept inside the same monotone region; without one the tangents are
  estimated. `sampleVelocity(point)` reads it from `vel` (east/north/up m/s) or
  `velocity_ned` (north/east/down m/s, as station track points will carry it
  from GPS fixes that report a velocity).
- **Frozen history.** Only the newest `settle` samples (2) can still move. A
  packet that arrives late but inside that tail is inserted in time order and
  the tail redrawn; an older one is kept aside (`lateFrozen`) and the drawn
  path does not change. The past never visibly redraws.
- **Incremental geometry.** The curve is written to a `PathBuffer` (positions
  in a `Float32Array` for the GPU, a time per vertex) that only changes at its
  end. An append rewrites the unconfirmed tail only (a few segments), never
  the whole path; `take()` says from which vertex to upload and whether the
  buffer grew. `positionAt(t)` and `velocityAt(t)` read the same curve.

## The prediction

- **Beyond real data only.** `clipAfter(points, t)` keeps the prediction after
  the last real sample (starting with its own point at that time): real data
  always wins.
- **Joined at the rocket.** `joinPrediction(points, head)` makes the
  prediction start exactly at the head of the flown path (C0) with its tangent
  (C1). The offset and the tangent difference fade out over a blend window
  (4 s of prediction) with a cubic Hermite blend, so neither end of the blend
  has a kink; the prediction is densified inside the window however sparse it
  is, and never goes under the ground.
- **Eased, not snapped.** `PredictionEaser` blends one prediction into the
  next over about 350 ms (time-keyed: the point for time t moves from the old
  prediction's t to the new one's). A new prediction arriving mid-blend starts
  from what is on screen. Ease the raw prediction, then join it to the head
  every frame, so the join stays exact while it moves.
- **Growing evenly.** `GrowthClock` is the displayed head time: each new
  sample is reached by running on over the time since the previous delivery
  (at most 600 ms), so the path grows smoothly instead of in steps. Draw the
  flown path up to that time (`buffer.indexAt(t)`) and join the prediction at
  `positionAt(t)`.

## The station's flight (`TrajectoryModel`)

`ingest(reply)` takes the programme state's `trajectory`
([backend-contract.md](backend-contract.md)) and keeps a `FlownTrack` per
stage track, the events and the prediction; `version` changes whenever there
is something new to draw. A separated stage's track starts where it left the
stack (its separation event). `placeEvents(t, joined)` gives the events to
draw at display time `t`: observed ones on their stage's track once the path
has reached them, then the prediction's events that have not happened yet,
beyond the last real point, as `state: 'predicted'`. Which recovery events
exist comes only from the station's configuration (`config.events`); liftoff,
apogee, separation and landing are the station's own observations.

`trajectoryActive({phase, testFire, altitudeAbovePadM, liftoffAltitudeM})` is
Mission Live's layout rule ([media-and-dashboard.md](media-and-dashboard.md#trajectory)).

## The maps' flight track (`PhasedTrack`)

The map tab's actual path (`GET /api/flight_phases`, and a recording's
`GET /api/recordings/{id}/replay/trajectory` with the replay cursor) is drawn
by both maps through `PhasedTrack`, so the 2D map, the 3D map and Mission Live
show the same curve through the same samples (`tests/map-track-path.test.mjs`):

- **One curve per recorded span.** Each span is a `FlownTrack` (the rules
  above); a point with `break_before` (a gap in the recording) starts a new
  one, so the path never joins across a gap. Points without a usable position
  (`usableTrackPoint`) or out of time order are left out; at most the first
  `MAX_TRACK_POINTS` (8192) points are drawn.
- **The station's phases.** `runs()` splits the vertices exactly as
  `phaseRuns` splits the points: the segment between two samples has the later
  sample's phase (the station's per-point `phase`, else its `phases`
  segments), consecutive runs share their boundary vertex, and each run is one
  line in the phase's colour (`PHASE_COLORS`, the same palette the 2D map
  carries).
- **Appended, not rebuilt.** `sync(doc, atMs)` compares the reply with what is
  drawn: the track drawn plus new points only adds those (`'appended'`: each
  span's `PathBuffer` rewrites its unconfirmed tail and grows), the same reply
  changes nothing (`'unchanged'`), and anything else starts again (`'reset'`:
  another flight, the replay cursor moved back, a thinned track, or new phase
  segments that recolour a drawn point; the live segment closing does not).
- **Each map's frame.** The 2D map's `PhasedTrack` uses `localFrame` around the
  first point and `geoRuns()` gives `[lon, lat]` lists for MapLibre, converting
  only the vertices written since the last call. The 3D map passes the scene's
  own frame (`gpsToLocal` around its origin, so the path sits on its terrain)
  and writes each phase line from its first changed vertex into a growing GPU
  buffer; earlier runs, the overlays and the stations are not touched. The
  whole track is lifted so that its lowest sample stands on the ground.

Overlay tracks (flight plans, the live predictor's `predicted_path`, loss of
signal predictions, search coverage) carry no times, so there is no curve to
fit: both maps draw them as lines through their points, as Mission Live draws
a prediction between its points.
