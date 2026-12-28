# Media tabs and personal dashboard

Use the boxed active-tab name to open the wrapping tab picker. **Customize** controls tab
visibility and order. The primary Dashboard remains available. **Dashboard**
lets each user add, remove and reorder telemetry cards, choose sections, sources,
board IDs, channel indices, units, precision, and number/bar/gauge/trend/state
formats. Add live-camera cards, choose a camera, and set normal, wide, or full-width sizes. Camera previews require operator or stream-management access; offline cameras show an explicit status rather than a model. Up to eight cards can be pinned to the status bar. Pins retain missing
and stale data indicators. Preferences are local to the user and Ground Station.

**Voice Chat** and **Cameras & Recordings** reuse the dashboard login. Their
embedded pages remain mounted after their first visit, so switching dashboard
tabs does not end voice or camera capture. Hiding voice releases push-to-talk;
open mic continues until muted or left. Logging out, changing sessions, closing
the dashboard, or stopping sharing releases media resources. Unmounting the
dashboard also releases its screen wake-lock owners; a hidden camera tab keeps
its capture lock until sharing stops. Operating systems
may suspend capture when the app itself is backgrounded.

The voice channel holds up to 32 people by default, and the station forwards
at most four talkers at once (both set on the Ground Station; see its
`docs/backend/crew-voice.md`, "Capacity and talk floor"). The count beside
**In the channel** shows the station's cap. While you talk the page shows
**Transmitting**; when four people are already on air it shows **Waiting for a
free channel · 4 of 4 talking**, sends no audio, and goes on air by itself
when a slot frees. The roster lists people as *On air*, *Waiting to talk* or
*Listening*. An administrator's request can take the slot of the person on air
longest, and someone on air who stays quiet for 1.5 s gives the slot to the
next person waiting; either way the page says why.

**Rejoining.** If the connection drops while you are in the call (out of
Wi-Fi range and back, a network switch, a station restart, the app losing its
link to the station), voice rejoins by itself with the same transmit mode,
mute, microphone and noise suppression, in the foreground or, where the
platform keeps the app running, the background. Nothing needs pressing; push to
talk is never pressed for you. **Leave voice**, signing out, being removed by
an admin or unplugging the microphone end it. What you chose is kept per
station and signed-in account, and only while the app runs: after the app is
relaunched nothing joins and no microphone opens until you press **Join
voice**. Signing in as another account never rejoins the previous account's
call (and signing out forgets it); a renewed session of the same account
keeps it. A full call
shows **Voice call is full (24/24)** (the station's numbers) for a new join
and a rejoin alike, and you join by yourself when a place frees.

**Voice in the background** (phone apps). While you are in a call (joined,
or rejoining after a drop) voice keeps your microphone and rejoins with the
app in the background, with the same mode and mute. Leave voice, being
removed or disabled by an admin, or signing out ends it; a first Join that is
still waiting for a place in a full call is not a call yet. Closing the app
(swiping it away) ends it and nothing restarts it. The camera stays
foreground-only.

| Platform | How | What you see |
| --- | --- | --- |
| Android 14+ (and older) | `VoiceCallService`: a foreground service of type `microphone` (`FOREGROUND_SERVICE_MICROPHONE`), started by `native_voice_call.rs` from the page's `gs26-voice-call` message while the app is open (kept per frame: it runs while any frame's page is in a call), stopped when the call ends, the voice frame goes (another station, a reload) or the dashboard signs out. Starts and stops reach Android in order on one thread, and a stop that comes while the service is still starting lets it reach the foreground first and then stop; a refused start on Android 8–11 also reaches the foreground (plain notification) before it stops, as those versions require. Needs the microphone permission; a start refused in the background is asked again when the app comes back to the foreground, and voice runs while the app is open meanwhile. | Ongoing "In a voice call" notification (opens the app). Without the notification permission (Android 13+) it still runs and shows in the task manager. |
| iOS | The `audio` background mode keeps the app running while WebKit records. A drop in the background parks the microphone (muted, not sending) instead of closing it, so the app stays running while it rejoins, and the rejoin reuses it; in the foreground a drop releases it as before. | The system's microphone indicator while in the call. |
| Browsers, desktop | No change: the page keeps running in a background tab as the browser allows. | — |

**Admin moderation.** An application administrator sees, on the row of
every participant who is not an administrator, **Mute**/**Unmute**, **Deafen**/**Undeafen**, **Remove from call**
and **Disable voice** for 5, 10, 30 or 60 minutes, and a **Voice disabled**
list with the time left and **Lift**. Nobody else sees these. The station
enforces them and logs each one. The person affected sees "Muted by an admin"
(their own Mute, push to talk and radio relay are hidden until an admin
unmutes; the notice says why),
"Deafened by an admin", "Removed from the call by an admin" (their app does
not rejoin) or "Voice disabled for 10 min by an admin" (their app rejoins when
it ends or is lifted; on Android only while the app is open, since the call's
microphone service cannot restart from the background, and the notice says
so). A disable restored after a station restart before the station's clock
is synced stays in force until the clock can judge it; administrators see
"ends at … (clock not yet synced)" and can lift it. Administrators cannot moderate each other or
themselves; a watch linked to an administrator counts as one (no controls on
its row). Mutes, deafens and disables stay in force across a station
restart; a disable that ends while the station is off is gone when it
starts again.

The same moderation reaches the stream and commentary: a deafened account's
programme sound has no crew audio (commentary stays) and its stream sound
label reads "Deafened by an admin · crew audio is off in the stream"; mute and
disable keep an account off programme commentary (see
[broadcast-studio.md](broadcast-studio.md)). An administrator can also deafen
the whole stream, and stream managers set the voice levels in the stream mix
(same page).

**Mission Live** displays only the broadcast stream (the delayed programme).
While the programme shows no camera (none is set up, none is started, or a
started one has not reached the programme yet), Mission Live covers the
programme's video area with the station mode's
[System overview](live-diagrams.md#mission-live) instead of the programme's
artwork and valve panel; the programme bar (clock, phase, stats, sound) stays
below it. A camera that plays takes the area back. A station that serves no
diagram of its own keeps the programme's artwork and valve panel. Streamer
mode and stream viewers see the programme only.

Below the programme an operator also gets the station's motor prediction
(GroundStation26 `motor_prediction`, docs/live-prediction.md), drawn only while
it is open. In a test fire (the station's run kind: the 1000 kg thrust cell
live, Test Fire mode or the operator's choice) it opens by itself and shows the
predicted thrust, tank-weight change and chamber pressure over the live
channels the station names, aligned at ignition with the predicted
liquid→vapour transition marked, the measured-thrust label and predicted
against measured (impulse, burn time, liquid and vapour burn). In a flight it
shows the impulse needed and the margin, the liquid and vapour burn times and
the predicted apogee.

### Trajectory

Once the rocket has left the ground, Mission Live shows the flight beside the
camera: a 3D side view over the map ground (the station's `/tiles` imagery
around the pad) so the path reads as an arc. Each stage's flown path is a solid
line; the station's prediction is a lighter dashed line drawn only beyond the
last real point, joined to the flown path at the rocket and eased (about
350 ms) from one prediction to the next; the rocket is a dot at the head. Events
appear on the path when the drawn path reaches them: liftoff, apogee, the
recovery devices the station is configured with (for the built-in design the
reefed parachute as drogue and the main), stage separations and the landing.
An observed event pops in; a predicted one is ghosted ("Predicted main
parachute") until the real one replaces it. A vehicle with several stages gets
one track per stage after its separation, named by the station in the legend.

**Live predicted apogee.** While the station is in flight (`stage_now`
`in_flight` in `GET /api/live_prediction`), Mission Live (under the programme,
for an operator), the Map tab and the Dashboard show a "Predicted apogee" card:
the station's live apogee from the newest rocket data in the altitude unit it
serves, with its 90 % band ("X (lo–hi, 90 %)", the band's inputs behind the
(i)), what it rests on ("Motor burning", "Coasting: apogee in N s", "Climb
over: the highest altitude measured"), and its age ("Updated N s ago"). It is
always badged "Prediction". With no new prediction for the station's
`stale_after_s` (3 s) it gets a "Stale" badge, the number dims and the line
says "No new prediction for N s". The FC's measured apogee shows below it once
the station has it. The path ahead is the station's predicted path (the dashed
line here and the map's `predicted_path` layer). After the flight, the flight
review's Prediction accuracy draws how this number converged on the actual
apogee (the band, the prediction and the actual, with the error at the
milestones).

**When it shows (the layout rule).** The programme's classic layouts (hero,
grid, tiles, interview) switch when the station's flight state says the rocket
is flying (InFlight), has landed (Landed, Recovery), or says Launch with the
rocket more than the station's `liftoff_altitude_m` (30 m) above the pad. A
test fire never switches. Before that the layout stays exactly as it was; when
the station returns to a ground state, the view goes and the layout returns.
With a camera playing the trajectory takes one side and the camera the other:
side by side when the video area is at least as wide as it is tall (desktop,
iPad and phone landscape), stacked (trajectory above, camera below) when it is
taller than wide (phone and iPad portrait). With no camera the trajectory fills the area and the System
overview does not cover it. Studio scenes, the map, diagram and
recorded-replay scenes, replays and the producer's rocket-graphic layout are
left alone, and monitors and studio sources never load it.

**Cost.** The page loads the view (`/assets/three/trajectory-view.js`) at the
first flight it sees, not before. The view draws only when something changed
or is moving (a new sample growing the path over the time to the next
delivery, a prediction easing, the camera reframing, which happens only when
the flight leaves the frame), at most 30 frames a second on every device,
never in a constant frame loop, and not at all while the page is hidden: the
3D views' shared pacer (`framePacer` in `replay-scene.js`,
[hidden-page.md](hidden-page.md)). Its ground tiles are not requested while
the page is hidden and end with the view. Samples are appended to the GPU buffers (only the
newest, still-settling part of the path is rewritten). The view is released
(GL context, textures, tile requests, observers) when the layout switches back,
on Back (`gs26-program-stop`) and on `pagehide`, with the rest of the page's
work. Data: the programme state's `trajectory`
([backend-contract.md](backend-contract.md), GroundStation26
`docs/backend/program-trajectory.md`); path rules:
[trajectory-paths.md](trajectory-paths.md).

Mission Live and Stream Manager fill the screen without the dashboard header.
They are pages, not a mode: **‹ Back to …** (top left) returns to the page you
opened them from, where the navigation is. Leaving stops everything they
started: Back first tells each programme frame (Mission Live, the manager's
monitors and live thumbnails, an open clean feed) to stop and waits up to
0.4 s for each to answer, then the page goes; nothing of theirs keeps
decoding, polling, redrawing or playing sound afterwards. Only the **Streamer** setting
(Settings → Layout) is a mode that stays on across pages and restarts; it
shows **Exit stream mode** instead. Stream viewers have neither. Logged-in users with command permission can open **Checklist** beside the tab selector from any tab. Checkmarks are saved per user and station and do not bypass interlocks.

**Stream Manager** is available to users with stream-management access
(`stream_master`, `stream_admin`, or the existing `StreamControl` grant, subject
to the backend's stream-viewer restriction). It is a visual vision mixer:
Preview and Program monitors, scene thumbnails, source tiles (cameras, live
diagrams and other telemetry views, overlays, graphics) dragged into a scene's
slots, a layout editor, Cut/Fade and hotkeys; see
[broadcast studio](broadcast-studio.md#stream-manager). **Broadcast settings**
holds delay, audience voice chat audio, label, rundown and replay controls. Stream
admins can assign stream-master roles there. Dashboard never renders the model.
The backend enforces every change.

In **Cameras & Recordings**, permitted users choose a camera and select **Start
sharing camera**. The browser asks for camera permission; video becomes a source
that the manager can select for the broadcast. Video uses H.264 for the delayed broadcast and MP4 recorder.
If the connection to the station drops while the page is in the foreground with
its preview open, the preview stays and sharing restarts by itself with the
same camera and name once the station is back. Camera sharing never runs in the
background: a drop while the app is in the background stops sharing as before,
and nothing restarts it on return. Nothing restarts after a relaunch, and
signing out or signing in as another account stops sharing with nothing to
restart. Camera audio is not captured;
voice chat audio uses the separate voice controls. Select **Stop sharing** to release
the device. Browser capture requires HTTPS or localhost. Native builds include
Apple usage descriptions and Android camera/audio permissions; device-specific
WebView support still applies.

## Voice chat in the native apps

The apps show the station's `/radio` page in an iframe, so voice runs on each
platform's web view: WKWebView (iOS, macOS), WebKitGTK (Linux), the Android
WebView and WebView2 (Windows). The dashboard's `gs26-session` message tells
the page which app it is in (`app.platform`, and on iOS the microphone
permission), so refusals name the right setting and the page never says
"this browser" inside an app.

**Noise suppression.** WebKit has no `noiseSuppression` microphone
constraint (Safari, the iOS and macOS apps and WebKitGTK all report it
unsupported; checked in WebKitGTK), so the page used to grey the control out
with "unavailable in this browser". Now the page uses the platform's own
suppression where the microphone reports it running (Chromium: browsers, the
Android WebView, WebView2) and otherwise the built-in suppressor in
`station_ui/scripts/voice-worklet.js` (spectral, 16 kHz, about 13 dB less
steady noise, 16 ms delay). The status says what runs: **Noise suppression:
on (system)**, **on (built-in)**, **off**, or **on (system; this device keeps
it on)** when a device refuses to turn its own off. The built-in one is never
stacked on a running system one.

**iOS audio.** WebKit owns the app's audio session while the microphone is
open and interrupts the page's AudioContext whenever the session changes
(the microphone opening, a call or Siri, some route changes, background). An
interrupted context stops the audio processor: the call looks connected but
nothing is sent or heard, and the old page never restarted it. The page now
resumes the context on every interruption and on the next touch, focus or
return to the page, and says "Voice audio was paused by the system. Tap this
page to resume." when WebKit wants a gesture. Every route change,
interruption, media-services reset and return to the foreground is logged as
`[voice-audio] ...` (category, mode, ports, sample rate, microphone
permission, the operator's output choice and any override applied), and the
page logs `[voice] audio context ...` to the Web Inspector console.

**Audio output.** The operator chooses where voice chat plays; the app never
routes on its own. On the iOS and Android apps the voice page shows **Audio
output: Phone (earpiece / headset) | Speaker**:

- **Phone** (the default) behaves like a call: the earpiece, or the headset
  that is connected (wired, USB, Bluetooth, hearing aid). It is the private
  choice and what a phone does for a call, so a new install never starts
  playing voice chat out loud.
- **Speaker** forces the loudspeaker, even with a headset connected.

The choice is kept per device (`voice_audio_output.json` beside the app's
settings) and applies to every station. The page posts it to the dashboard
(`gs26-audio-output`, from the voice frame's own origin only), and
`src/native_voice_audio.rs` applies it:

- iOS: WebKit sets play-and-record while the microphone is open;
  `assets/VoiceAudioShim.m` reports the session after every route change,
  interruption, media-services reset, return to the foreground and change of
  choice, and applies the port override Rust answers with
  (`ios_port_override`): `overrideOutputAudioPort(.speaker)` for Speaker,
  `.none` to undo it for Phone. The shim still never sets the category or
  mode. Because the answer is recomputed after each event, a headset arriving
  or a call ending does not silently change the choice.
- Android: `platform/android/kotlin/.../VoiceAudioBridge.kt` sets
  `MODE_IN_COMMUNICATION` while voice is joined, selects the communication
  device `android_pick` chooses (`setCommunicationDevice` on Android 12 /
  API 31 and later; `setSpeakerphoneOn` below, where Phone means the earpiece
  or a wired headset), re-applies it on every device change
  (`AudioDeviceCallback`), and gives the normal mode back when voice ends.

When the chosen output is not available (Phone on a tablet with no earpiece,
Speaker while AirPlay holds the audio) the page says what plays instead, for
example "The speaker is not available; playing through AirPlay." Otherwise it
shows the route ("Playing through the Bluetooth headset.").

On desktop apps and in browsers the page offers an **Audio output** device
list ("System default" plus the computer's outputs) only where the web view
can switch outputs (`AudioContext.setSinkId`: Chromium browsers and WebView2
on Windows). The device is remembered in that browser; a remembered device
that is unplugged falls back to the system default with a notice. WebKit
(Safari, the macOS app, WebKitGTK on Linux) cannot switch, so the control is
hidden there and the system output plays.

The watch voice relay through the phone plays nothing on the phone (the
phone's own voice page is held while its watch talks), so there is nothing
for the setting to route; the watch plays on its own speaker or headset.

### iOS device checklist

Use a release build on a phone (not the simulator), a station over HTTPS
(self-signed with TLS verification skipped is fine), and a second participant
on a laptop. Afterwards export the app's log from Settings (the log list
under maintenance) and check the `[voice-audio]` lines; Safari's Web
Inspector on a Mac shows the page's `[voice]` console lines live in a
debug build.

1. Fresh install: open Voice Chat, Join voice. iOS asks for the microphone
   once. The log shows `[voice-audio] install` then a `route
   (CategoryChange)` line with `category PlayAndRecord`.
2. Audio output shows **Phone (earpiece / headset)** selected on a fresh
   install. No headset: the laptop talks; the phone plays it from the
   earpiece. The page says "Playing through the earpiece."
3. Choose **Speaker**: the audio moves to the loudspeaker at once; the log
   shows `choice speaker -> speaker`. Close and reopen the app: Speaker is
   still selected and applied when you join.
4. Hold to talk on the phone: the laptop hears it; the input meter moves.
   With the ring/silent switch on silent, incoming voice still plays.
5. With **Speaker**, connect a Bluetooth or wired headset: audio stays on
   the speaker. Choose **Phone**: it moves to the headset ("Playing through
   the Bluetooth headset."). Disconnect the headset: it returns to the
   earpiece. Reconnect it: Phone follows the headset, as a call would.
6. Receive a phone call or invoke Siri during voice, then return: audio
   resumes by itself, or after one tap with the "paused by the system"
   notice, on the output you chose (check with Speaker selected). The log
   shows `interruption (began)` and `(ended)`.
7. Lock the phone for 10 s and unlock: voice resumes (one tap at most) or
   the page says it disconnected; it never stays silent while showing
   connected.
8. Deny the microphone in Settings → Privacy & Security → Microphone and join:
   the page says "Microphone access is off for this app" and names that
   setting. Allow it again and join.
9. Noise suppression: the status reads **Noise suppression: on (built-in)**
   (never "this browser"). With a fan near the phone, toggle it off and on
   while talking; the laptop hears the fan come and go. **off** shows when off.
10. macOS app: steps 4, 8 (System Settings wording) and 9; no output control (step 15).
11. Android app: the status reads **on (system)** on most phones; on a phone
    whose microphone ignores the setting it reads **on (built-in)**.
12. Linux and Windows apps: step 9; Windows reads **on (system)**.
13. Android app: Audio output shows Phone / Speaker. Repeat steps 2, 3 and
    5 (on Android 11 and earlier, Phone uses the earpiece or a wired headset;
    Bluetooth needs Android 12). Leave voice: other apps' audio is back to
    normal (the call-style audio mode is released). `adb logcat -s
    GsVoiceAudio` shows each selection.
14. A tablet without an earpiece (Android) or AirPlay while Speaker is chosen
    (iOS): the page explains that the choice is not available and names what
    plays instead.
15. Windows app or Chrome on a laptop: Audio output lists "System default"
    and the computer's outputs; pick a USB headset, rejoin, and audio plays
    there; unplug it and the page says it is playing through the system
    default. macOS and Linux apps and Safari show no output control.
16. With the phone's watch talking through the phone relay, the phone plays
    nothing whichever output is chosen; the watch plays the channel.

`node tests/station-voice_native.test.cjs` covers the page logic above
(noise choice and labels per platform, refusal text per platform, the
resume after an interruption); `node tests/station-voice_output.test.cjs`
covers the audio-output control per platform, the choice sent to the app
and the remembered output device; `node tests/station-voice_audio.cjs` covers
the built-in suppressor; `cargo test native_voice_audio` covers the iOS
override after interruptions and route changes, the Android device choice,
the saved choice and the report parsing; `tests/test_native_media_pages.py`
checks the shim is built for iOS only, never sets the category, and that the
Android bridge is kept and calls the communication-device APIs.

## Backend coordination

Deploy the matching GroundStation26 backend changes with this frontend. Embedded
`/radio?embedded=1` and `/media?embedded=1` accept a `gs26-session` message only
from their parent window. The frontend uses the configured backend origin as
`postMessage`'s target origin; bearer tokens never enter iframe URLs or storage.
The message contains `token` and `visible`. Session changes clear the old media
resources; repeated messages with the same token retain them.

The Mission Live programme frame (`#gs26-program-frame`) and its parent exchange
two messages, no credentials. The page posts `gs26-program-fallback`
(`fallback`: no camera on the programme, `viewport_height`: the video area's
height in CSS pixels, `covered`) to its parent on change and every 2 s; the
parent accepts it only from that frame and answers `gs26-program-covered`
(`covered`), sent to the frame's origin, while its System overview covers the
area. The page accepts that only from its parent and then leaves the fallback
artwork undrawn. Clean feeds and monitors post nothing.

Every programme frame the app shows (Mission Live, the Stream Manager's
Preview/Program monitors and live thumbnails, the clean feed) is marked
`data-gs26-program`. Before the app removes them (Back), it posts
`gs26-program-stop` to each, at its origin, and waits up to 0.4 s for
`gs26-program-stopped`; a view dropped another way posts the stop without
waiting. The page accepts the stop only from its parent and then ends, once
and for good: its state poll and request, the 100 ms redraw, every camera
(hls.js detached and destroyed, `<video>` paused, source removed and reloaded),
the map, diagram and recorded replay, its size observer, and the programme
audio (poll stopped, audio context closed). The same teardown runs on
`pagehide` (navigation, a removed frame; `pageshow` restarts it), each step on
its own so one failure cannot leave the rest running. A muted page (a monitor,
a thumbnail, a programme whose sound is off) also stops while its document is
hidden and starts again when shown; one playing sound keeps going.

Camera publishing uses authenticated, same-origin endpoints:

- `POST /api/video/publish`: `Content-Type: application/sdp`; returns an SDP answer
  and a relative `Location: /api/video/publish/{id}/{session}`.
- `POST` to that location renews the owner's 45-second lease. The client renews
  every 10 seconds and the server checks permission on every renewal.
- `DELETE` to that location stops the owner's publisher. Expired leases are
  cleaned up every five seconds.

The server generates `browser-…` stream names, caps publishing at two per user
and 64 total, and proxies WHIP using private MediaMTX camera credentials. It never
returns relay credentials to clients or permits callers to overwrite physical
camera stream names. Live stream discovery and recording use the existing relay
configuration.

## Regression checks

`cargo test --offline --bin groundstation_frontend` covers tab order/visibility,
legacy saved layouts, pin limits and telemetry cards. Build the web UI with
`dx build --platform web`, then run `node tests/dashboard-customization.mjs` for
the dashboard interaction and desktop/mobile layout checks.

In GroundStation26, run `cargo test -p groundstation_backend media::publishing::tests`
and `node tests/embedded_media.mjs`. The browser media test uses fake devices and
a local WebRTC receiver. Set `PLAYWRIGHT_MODULE` and `CHROME_BINARY` if Playwright
and Chrome are installed outside their default locations. These tests do not
connect to hardware or start a production Ground Station.

After building the web bundle, run
`node tests/media-surface-wake-lock-browser.mjs` to check dashboard unmount,
hidden capture, remount and independent wake-lock ownership with synthetic locks.

`node tests/program-trajectory-browser.mjs` drives the real programme page
through a scripted flight at 1440x900 and 430x932 against a synthetic station
(a live HLS camera, the station's trajectory replies): no trajectory before
liftoff or at the pad, then beside the camera (side by side, stacked), the
flown path growing, a prediction only beyond it and eased into the next,
apogee, drogue and main appearing as observed (predicted ones ghosted first),
the no-camera full view, a two-stage flight with two named tracks, no drawing
while nothing changes, and the view released when the station is back on the
ground. `TRAJECTORY_SCREENSHOTS=DIR` keeps a picture of each size.

`node tests/stream-surface-teardown-browser.mjs` opens Mission Live and the
Stream Manager at 430x932 against a synthetic station (a live HLS camera through
hls.js, programme audio, monitors and a live thumbnail), presses Back and checks
a 5 s window against the same page before the visit: no activity from any
programme frame (even a removed one), no broadcast/studio/programme polling, no
media playing or holding a source, every audio context closed, no window or
document listener left, no more timers or animation frames, each frame told to
stop while still attached, and the main thread answering within 50 ms. It also
hides the muted monitors and checks they idle and restart. The station is in
flight, so Mission Live also runs its trajectory view (WebGL, map tiles, its
redraws) beside the camera, and that must stop with the rest. `STREAM_TEARDOWN_BROWSER=webkit`
runs it in Playwright's WebKit (`WEBKIT_BINARY` for its executable).

Fill percentage in Telemetry follows the saved fill source from Actions. Its readout and chart appear only under the selected load cell in both Loadcell and DAQ. The percentage comes from backend telemetry, including calibration and source-selection rules.

Dashboard measurement extrema reuse the configured Data view's `show_min_max`: summary-item overrides subtab, subtab overrides tab, and an unspecified value defaults to true. Policies match the actual source, channel and sender scope; a sender-specific view does not configure a wildcard card. Conflicting matching views or an unconfigured source keep the existing dashboard fallback (extrema for trends only). Number, Gauge and Bar cards can show extrema without changing their display type. Binary/state cards and compact pins do not gain extrema. This adds no saved card setting. Live extrema use the existing Data history; launch extrema use only the source-timed admitted launch capture.

Live Data-history extrema summarize retained representative samples, not every raw or batched input value: the existing Data store retains one representative per source/sender receipt bucket. This presentation change does not alter that ingestion policy.

These shared visibility policies also apply to Trend extrema: a matching explicit `show_min_max:false` or boolean metadata suppresses its min/max text in both live and launch views. The Trend card, measurement and plot remain visible. This intentionally replaces the previous unconditional Trend extrema display; unconfigured or conflicting metadata retains the prior Trend-only fallback.

### Disconnected devices in Errors

An active loss has one row with the station's device name. On stations with disconnection notes, an administrator can acknowledge that occurrence. Other viewers see who acknowledged it and when. The row still reports the device as disconnected until the station records recovery. A later loss has its own review. Earlier stations retain their read-only condition row.

When the station supplies the same cause ID for an active warning and active error from the same issuing authority, the current notice list shows the error. Independent occurrences at the same severity remain visible. If the error clears while the warning is still active, the original warning reappears with its original time and occurrence. Ordinary history, receipts and station condition state remain available.
