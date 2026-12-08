# The viewer's own dot and heading

The 2D map (web, and the iOS, Android and desktop apps, which run the same
map code) draws the viewer's own position and heading smoothly between
location and compass samples, and draws nothing while they stand still.

## Position

`static/ground_map/15_user_motion.js` is pure math with one question:
where is the viewer at time `t` (`userMotionPositionAt(track, t)`), after
the fixes given so far (`userMotionAddFix(track, fix, now)`). A fix is
`{lat, lon, atMs, accuracyM, speedMps, courseDeg}`; everything but the
position is optional.

* Between fixes the dot dead-reckons along the last fix's course at its
  speed, for at most 2 s (`USER_MOTION_HORIZON_MS`) and never further than
  the fix's accuracy radius. A speed under 0.4 m/s, a missing or invalid
  speed or course: the dot stays on the fix.
* A new fix never jumps the dot: the difference between where the dot was
  drawn and where the new fix puts it fades out (smoothstep) over about one
  fix interval (0.25–1.2 s). The path is continuous and ends on the new
  fix's own track. A fix 120 m or more from the dot (the first good fix, a
  new place) is drawn at once.
* The same fix again (a standing viewer's periodic refresh) changes nothing.

Where fixes come from: in the browser, the map's geolocation watch
(`map_tab/js_setup.rs`) hands each fix, with the browser's `speed`,
`heading` and `accuracy`, straight to the map (`GS26.pushGroundMapUserFix`)
and leaves the same fields in `window.__gs26_device_fix`
(`speed_mps`, `course_deg`, `accuracy_m`, `at`). The native apps' position,
polled by the map tab, arrives through `updateGroundMapMarkers`; a native
bridge that also sets `window.__gs26_device_fix` for the same position, or
calls `GS26.pushGroundMapUserFix`, gets dead reckoning too, otherwise the
dot glides from fix to fix.

## Heading

The arrow, the facing cone and the heading-up camera follow the compass
through one shortest-arc first-order low-pass (`userHeadingStep`, time
constant 90 ms; the camera 105 ms behind it): 359° to 1° turns through
north, a step turn settles within 0.7 s without overshoot, and once within
0.15° the arrow is set on the sample and no more frames are asked for. The
same heading again asks for no frame at all.

Every heading is true north. The browser's compass (`webkitCompassHeading`,
`360 - alpha`) is magnetic, so the map adds the declination at the viewer
(`window.__gs26_declination_deg`, which `map_tab.rs` sets from the WMM2025
model in `map/declination.rs`, to a tenth of a degree; about 10.9° W at
Buffalo); the native apps hand the map a true heading.

## Watches

The compass map on both watches uses the same math (Wear core
`UserMotion.kt`, WatchCore `UserMotion.swift`), checked against the
`user_motion` vectors in `watch/test-vectors.json`, which the web module
generated. The watch's own fix carries its speed, course, accuracy and time
(Wear `Location.hasSpeed`/`hasBearing`, Apple `CLLocation.speed`/`course`,
negative = none); the phone's relayed position has none and just glides.
The map follows the drawn dot and turns with the drawn heading. Frames:
Wear OS `withFrameMillis` while the dot or heading moves
(`ui/SmoothMotion.kt`); Apple Watch a `TimelineView(.animation)` at most
30 per second, paused unless `MotionSmoother.needsFrames`
(`GS26Watch/MotionSmoother.swift`). A heading change under 1° while
settled is sensor noise and draws nothing.

## Frames and power

Both are drawn on `requestAnimationFrame`, at most one update per 33 ms,
only while the dot or the arrow still moves on screen: no frames, timers
or redraws for a standing viewer or a steady heading, and none while the
map is hidden (covered by the 3D view, another tab, the page in the
background). A shared display-rate scheduler can drive the same functions:
`scheduleUserMotionFrames` (07_follow_camera.js) and
`scheduleHeadingAnimation` (08_heading_and_gestures.js) are the only frame
hooks.

Tests: `tests/map-user-motion.test.cjs` (the math, and the 2D runtime with
a fake clock: no frames standing still, frames only while gliding, heading
wrap, settling and no overshoot) and `tests/map-user-motion-browser.mjs`
(the web build with Playwright's geolocation: a 1.4 m/s walk is smooth and
ends on the last fix, standing still draws nothing; it prints the script
time per second walking and standing, `GS_USER_MOTION_WALK_S=600` for a
10-minute walk).
