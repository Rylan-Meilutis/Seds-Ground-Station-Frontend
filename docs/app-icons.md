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

The first entry of `ICONS` in `scripts/generate_app_icons.py` is the default icon.

## Changing them

```sh
pip install -r scripts/app_icons/requirements.txt   # skia-pathops and Pillow
python3 scripts/generate_app_icons.py
```

It also needs `rsvg-convert` (Arch `librsvg`, Debian and Ubuntu `librsvg2-bin`, Homebrew `librsvg`).
The same drawings and tool versions give the same bytes. The committed files were made with
rsvg-convert 2.63.4; another version can move single pixels.

Then, on a Mac, compile `assets/Assets.car` with the command in
[startup-screen.md](startup-screen.md#native-apps) and commit it: iOS and iPadOS show the
icons in that file, and it cannot be made on Linux or Windows.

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
| `watch/apple/…/AppIcon.png`, `watch/wear/…/ic_launcher*` | Watches: the default icon only |
| `assets/icon.png`, `assets/icon.ico`, `assets/AppIcon*.png`, `icons/*.png`, `icons/icon.*` | The default icon under the names the build uses |
| `icons/favicon.png` | Copied to `dist/public/icon.png`, which the station serves as `/favicon.ico` |
| `icons/menu/flightforge.svg` | Menu icon of the FlightForge page, drawn like the other menu icons |

UBSEDS is left out where it would be too small to read: below 64 px on Windows and Linux, below
128 px on macOS, up to xhdpi on Android, in themed icons and on watches.
