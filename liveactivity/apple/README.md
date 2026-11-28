# GS26 Live Activity

The iPhone app's lock-screen and Dynamic Island Live Activity (iOS 16.2+).
Behaviour, data and build wiring: `docs/live-activity.md`; release signing:
`docs/releasing.md`, "The Live Activity in the IPA".

```
liveactivity/apple/
├── project.yml   XcodeGen spec: GS26LiveActivity (widget extension) and
│                 GS26LiveActivityKit (framework the app loads at run time)
├── Shared/       GS26LiveActivityAttributes: the one ActivityAttributes type
├── Kit/          C entry points (gs26_live_activity_state/update/end)
└── Widget/       ActivityConfiguration views + Info.plist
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
