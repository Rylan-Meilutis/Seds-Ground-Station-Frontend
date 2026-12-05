# GS26 Live Activity

The iPhone app's lock-screen and Dynamic Island Live Activity (iOS 16.2+).
Behaviour, data and build wiring: `docs/live-activity.md`; release signing:
`docs/releasing.md`, "The Live Activity in the IPA".

```
liveactivity/apple/
├── project.yml   XcodeGen spec: GS26LiveActivity (widget extension) and
│                 GS26LiveActivityKit (framework the app loads at run time)
├── Shared/       GS26LiveActivityAttributes: the one ActivityAttributes type
├── Kit/          C entry points (gs26_live_activity_state/update/end/detail)
│                 and LiveActivityPolicy.swift (lifecycle decisions, Foundation only)
├── Widget/       ActivityConfiguration views + Info.plist
├── Package.swift `swift test`: LiveActivityPolicy.swift only
└── Tests/        LiveActivityCoreTests
```

`build.py` builds and embeds it for signed device builds when a profile for
`com.UBSEDS.GS26.liveactivity` exists. To open it in Xcode (macOS,
`brew install xcodegen`):

```sh
cd liveactivity/apple
xcodegen generate
open GS26LiveActivity.xcodeproj
```

Set the team (the one that signs `com.UBSEDS.GS26`) in Signing &
Capabilities or `DEVELOPMENT_TEAM`. The extension needs no capability.

## Testing

```sh
cd liveactivity/apple
swift test            # lifecycle policy (macOS, or Linux with a Swift toolchain)
```

On a device (or a simulator with a Live Activity build), with the logs from
`docs/live-activity.md` ("Logs") streaming:

1. Settings → General → Lock screen status: "While connected" selected; the
   line under it reads "Showing on the lock screen." once connected.
2. Connect to a station with the app open: `started <id>` and the activity
   on the lock screen / Dynamic Island showing "Connected" or the state.
3. Lock the phone (proximity lock on, so the blue location indicator keeps
   the app running), start a countdown from another client: the T-clock
   appears and ticks without new log lines; state changes update it.
4. Quit and reopen the app while it shows: `adopted running activity <id>`,
   no second activity, no `ending` line.
5. Swipe it off the lock screen: `phase dismissedByUser`; it stays away
   until the operation ends or you reconnect.
6. "During operations", app in the background when the countdown starts:
   `phase waitingForForeground: …` once, Settings says "Waiting to start…";
   opening the app starts it within a second.
