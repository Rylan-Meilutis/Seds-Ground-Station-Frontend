# Startup screen

While the app starts, every layer that can show before the app's first frame
is the app's dark background, `#020617` (`--gs26-app-background` in
`src/app_shell.rs`). The colour is the same whatever theme was chosen: the
theme is only known once the app runs.

## Web (the station's dashboard and the browser build)

`index.html` at the crate root is the page template `dx` builds the web bundle
from (Dioxus fills in the title, the preload link and the app's module
script). The station serves it from the selected frontend's
`dist/public/index.html`; there is no station-side copy.

The page is dark from its first byte: `<meta name="color-scheme" content="dark">`,
`<meta name="theme-color" content="#020617">` and a one-line inline
`html,body` background. Over it sits a centred spinner, the app name and
"Loading…", all inline (no request is made for them).

- **Removed once the app draws.** An inline script watches `#main`; when the
  app puts its first nodes there, the script disconnects its observer, clears
  its timer, removes its two window listeners and deletes the screen, its
  stylesheet (with the spin animation) and the script element. Nothing of it
  is left while the app runs; only the two meta tags and the one-line
  background rule stay (three static nodes; the app's own styles override the
  background). The screen sits right after `#main` with no whitespace around
  it, so removing it leaves no stray text nodes. The perf smoke
  (`scripts/run-perf-smoke.sh`) measures the same as without it.
- **Reduced motion.** With `prefers-reduced-motion: reduce` the ring pulses
  slowly instead of spinning.
- **Slow or failed start.** After 20 s without the app the screen adds "This
  is taking longer than usual. The station may be slow to reach." and a
  **Retry** button (reloads the page); the spinner keeps going because a slow
  link may still finish. If the app's script or a stylesheet fails to load,
  or start-up throws or rejects (for example a missing Wasm file), the spinner
  stops and the screen says "The app could not be loaded from the station.
  Check the connection, then retry." with **Retry**. If the app does draw
  after all, the screen goes away as usual.
- **Test hook.** `window.__gs26BootTimeoutMs`, set before the page's scripts
  run, replaces the 20 s (`tests/startup-screen-browser.mjs`).

## Native apps

The native apps load their page from inside the app, so they have no loading
screen; what matters is that nothing white shows before the page draws.

- **Webview and window** (`src/main.rs`, `STARTUP_BACKGROUND`): the webview's
  background (iOS: WKWebView non-opaque with this background and the root
  view's background; Android: `WebView.setBackgroundColor`) and, on macOS,
  Windows and Linux, the window's background. The startup `<head>` also sets
  the dark background, `color-scheme: dark` and `theme-color`. Desktop windows
  stay hidden until the app's first frame (except Linux, where the window
  background covers it).
- **Android** (`platform/android/res/values/styles.xml`,
  `values-v31/styles.xml`): `AppTheme` replaces the Dioxus template's light
  theme with a dark AppCompat theme whose window background, status and
  navigation bars and (Android 12+) system splash screen are `#020617`. The
  activity's content view, padded clear of the system bars, uses the same
  colour (`build.py`, `keepContentClearOfSystemBars`).
- **iOS launch screen** (`scripts/patch_plist.sh`): `UILaunchScreen`
  `UIColorName` names the colour asset `LaunchBackground`
  (`assets/Assets.xcassets/LaunchBackground.colorset`, `#020617`). The key
  takes an asset name, not a hex value; a name the bundle's `Assets.car` does
  not hold falls back to the system background (white in light mode). The
  script also removes `UILaunchStoryboardName`, as the bundle has no storyboard.
  `Assets.car` is compiled on a Mac from `assets/Assets.xcassets`:

  ```sh
  xcrun actool assets/Assets.xcassets --compile assets --platform iphoneos \
    --minimum-deployment-target 15.0 --app-icon AppIcon --include-all-app-icons \
    --output-partial-info-plist /tmp/gs26-assets-partial.plist
  ```

## Tests

- `tests/startup-screen-browser.mjs` (browser suite): with the Wasm held back
  the first paint is dark and the spinner shows; once the app draws the
  screen, its animation, timer, observer and listeners are all gone; a missing
  Wasm shows Retry; a slow start shows the slow-start message after the
  (shortened) timeout.
- `tests/test_startup_screen.py`: the template stays inline and self-removing,
  and the native background settings stay in place.
