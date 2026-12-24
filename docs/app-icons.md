# App icons

Every icon file is made by one script from the drawings in `scripts/app_icons/` and is committed, so
building the app needs neither the script nor its tools.

The planet-and-rings mark and the UBSEDS lettering belong to UB SEDS.

## The icons

| Id | Name | Notes |
| --- | --- | --- |
| `station` | Ground station | The default, on dark blue |
| `light` | Ground station, light | The same drawing on white |
| `dish` | Dish and planet | On dark blue. Windows, Linux and browser tabs also use this drawing for the ground station up to 24 px, where the station's parts run together |
| `pad` | Launch pad | On dark blue |
| `mono` | One colour | White on near-black |
| `ubseds` | UB SEDS | The icon used before these, from its original pictures |

An icon keeps its background when the system is in light or dark mode. Only the tinted icons of iOS
and the themed icons of Android change colour.

The first icon in `icons/app-icons.json` is the default.

## Choosing an icon

In the installed app, open **Settings → Client → General → Appearance → App icon**.
Choose one of the six named icon tiles. A check marks the choice confirmed by the device. With a keyboard, use Tab or Shift+Tab to reach a tile and Enter or Space to choose it.
An unsuccessful change shows the device’s reason. Reopen Settings to read the current choice again. The (i) next to App icon says what changes on this platform. App icon is not shown in a browser, or where the system reports that it has no icon control (`native_app_icon::UNSUPPORTED`).

The device keeps its setting across launches, app updates and account changes. If an update removes the selected design, it returns to the default. On Android the app stays open while the icon changes, and a Home Screen shortcut may move when the launcher switches icons. A browser keeps its packaged tab icon.
The list of names and IDs used for Settings and the image generator is `icons/app-icons.json`. Windows applies the choice to its window and taskbar. Linux applies it to the window and to the installed app’s launcher entry where available. [Desktop icon choice](desktop-icon-choice.md)

Wear OS Settings offers **Follow phone** by default and the same six icons as independent choices. A paired watch in Follow phone mode uses the last delivered choice, including after a reconnect. Apple Watch uses its bundled icon. [Android and Wear OS launcher icons](android-launcher-icons.md)

## Changing them

```sh
pip install -r scripts/app_icons/requirements.txt   # skia-pathops and Pillow
python3 scripts/generate_app_icons.py
```

It also needs `rsvg-convert` (Arch `librsvg`, Debian and Ubuntu `librsvg2-bin`, Homebrew `librsvg`).
The same drawings and tool versions give the same bytes. The committed files were made with
rsvg-convert 2.63.4; another version can move single pixels.

Packaging on a Mac compiles the catalog for the selected iOS device or simulator SDK. The generated catalog, loose icon images and both device families' property-list entries go into the unsigned bundle together.

`python3 scripts/generate_app_icons.py --check` needs only Pillow. It checks that every platform has
every icon in every size, that opaque icons are opaque, and, with the hashes in
`scripts/app_icons/files.json`, that the files belong to the current drawings.
`tests/test_app_icons.py` runs it. Neither looks inside `Assets.car`.

## Where the files are

| Files | Used by |
| --- | --- |
| `icons/app/<id>/symbol-{dark,light}.svg`, `symbol-no-text-*` | The app itself, on a dark or light background; without text below 64 px. Not for `ubseds` |
| `icons/app/<id>/preview.png` | Icon choice in the app: 256 px, the full square |
| `icons/app/<id>/favicon.svg`, `favicon.png` | Browser tab; `ubseds` has only the PNG |
| `icons/app/<id>/<size>.png`, `icon.ico` | Linux and Windows, 16 to 512 px; `ubseds` has no background |
| `icons/app/<id>/icon.icns` | macOS |
| `assets/Assets.xcassets/AppIcon.appiconset` | iOS and iPadOS, default icon: the same picture for light and dark mode, and a tinted one |
| `assets/Assets.xcassets/AppIcon-<id>.appiconset` | iOS and iPadOS, the other icons |
| `platform/android/res/mipmap-*/ic_launcher*` | Android, default icon: adaptive, themed (monochrome) and a plain picture for Android 7 |
| `platform/android/res/mipmap-*/ic_launcher_<id>*` | Android, the other icons |
| `watch/apple/…/AppIcon.png`, `watch/wear/…/ic_launcher*` | Apple Watch uses the bundled icon. Wear OS follows the phone or uses the icon selected on the watch. |
| `assets/icon.png`, `assets/icon.ico`, `assets/AppIcon*.png`, `icons/*.png`, `icons/icon.*` | The default icon under the names the build uses |
| `icons/favicon.png` | Copied to `dist/public/icon.png`, which the station serves as `/favicon.ico` |
| `icons/menu/flightforge.svg` | Menu icon of the FlightForge page, drawn like the other menu icons |

The UBSEDS lettering is omitted below 64 px on Windows and Linux, below 128 px on macOS, up to xhdpi on Android phones and in themed phone icons.

The default watch icon carries the same UBSEDS lettering on a larger station sign.
Xcode derives the watchOS sizes from the single opaque 1024 px catalog icon.
Wear OS ships foreground and monochrome adaptive layers and round legacy images
at mdpi, hdpi, xhdpi, xxhdpi and xxxhdpi. The monochrome sign cuts out the
letters so the launcher's chosen colours show through.

## Apple icon choices

On iPhone and iPad, choosing an alternate asks UIKit to change the Home Screen icon. The app reads the current choice from UIKit and waits for its completion before showing the new selection. Choosing Ground station restores the primary icon. The system can show its own confirmation. Apple documents the supported platforms and the catalog registration required for each alternate. [UIKit alternate icons](https://developer.apple.com/documentation/uikit/uiapplication/setalternateiconname(_:completionhandler:)) · [Xcode icon configuration](https://developer.apple.com/documentation/xcode/configuring-your-app-to-use-alternate-app-icons)

The phone packager takes the list of choices from the same catalog as Settings. It checks each iPhone and iPad registration and its referenced artwork before replacing the old icon files. A name-only registration must identify artwork inside the compiled catalog, and a phone-only rendition cannot satisfy an iPad entry. A missing source set or missing compiled image stops the unsigned build. The Mac packages its ICNS artwork directly from that same list.

On Mac, the choice changes the running application's Dock tile. The app saves a successful selection on the Mac and reapplies it on launch. Finder, the installed bundle and the Dock tile shown while the app is closed keep the packaged icon. [AppKit application icon](https://developer.apple.com/documentation/appkit/nsapplication/applicationiconimage)

Apple Watch uses the primary icon from its own asset catalog. The watch app has no in-app brand image or icon preference in its existing phone context. A phone selection therefore changes neither the watch launcher nor its current pages. Apple lists Home Screen alternates for iOS and iPadOS and does not provide the UIKit setter on watchOS. [Apple app icon guidance](https://developer.apple.com/design/human-interface-guidelines/app-icons/) · [UIKit availability](https://developer.apple.com/documentation/uikit/uiapplication/setalternateiconname(_:completionhandler:))
