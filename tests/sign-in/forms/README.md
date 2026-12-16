# Browser sign-in form

The suite submits the app’s Username and Password form using newly generated, memory-only values. Three independent Chromium contexts exercise explicit sign-out, expiry during a public read, and a previously authorized session response delivered after sign-out. Assertions cover the Sign in and Account entries, the same dashboard instance, a public filter, focus on expiry and removal of the named test grant. On an older bundle the driver can reach the form through Settings while recording the missing sidebar entry as a failure.

Run `node tests/sign-in/forms/browser.mjs` inside the existing offline browser test sandbox. Use a temporary profile on tmpfs, the supplied managed Chromium policy, and a network namespace with no external interfaces. Playwright must support `routeWebSocket`. The browser preflight checks a secure context, WebAssembly and both browser crypto interfaces.

| Input | Expected value |
| --- | --- |
| `GS_UI_BUNDLE` | Local sealed public bundle directory |
| `GS_UI_ARTIFACTS` | Existing private output directory with no previous `receipt.json` |
| `PLAYWRIGHT_MODULE` | Installed Playwright package or local module file. Defaults to `playwright` |
| `CHROME_BINARY` | Optional local Chromium executable |
| `GS_UI_MANIFEST` | Optional SHA-256 manifest. Defaults to `served.sha256` beside the public directory |

Playwright intercepts HTTP and WebSocket requests before navigation. The test uses a reserved virtual HTTPS origin and starts no server. Only the armed challenge, sign-in and sign-out POSTs can change the in-memory fixture. Unsupported reads and translation lookups receive local refusals. A wrong proof, foreign origin, unrelated mutation, unexpected socket or application socket payload fails the test. The exact Dioxus Web 0.7 development probe to `wss://form-desk.invalid/_dioxus?build_id=0` is closed and counted separately. Already-retired fixture session tokens are also refused.

The only browser artifact is `receipt.json`, containing public environment information, assertion identifiers, booleans and counts. Keep Playwright debugging, traces, screenshots, HAR and persistent profiles off. Exit status 0 means pass, 1 means completed assertion failures, and 2 means an incomplete run or setup failure. The web test checks the absence of the native-only Change station entry. Native station switching and production authentication are outside its scope.

The setup regression runs with `node --test tests/sign-in/forms/setup.test.mjs`.
It uses stub contexts to check early route, page and navigation failures.
A failed setup closes the context and keeps a fixed failure label and integer
counts for each scenario. Browser error messages are never part of the receipt.
