# Releasing the frontend

Pushing a tag `v<version>b<build>` runs `.github/workflows/release.yml`. It
builds the release apps, signs Android and macOS with the production
identities from repository secrets, and publishes a GitHub Release named
`Version <version> Build <build>`, like the earlier releases. When their
secrets exist it also uploads the iOS app to **TestFlight** (optionally into
named beta groups) and an Android App Bundle to a **Google Play testing
track**: internal by default, or alpha (closed) / beta (open). Nothing ever
goes to a public App Store or Play production release; see
[Testing tracks and groups](#testing-tracks-and-groups).

The run refuses to sign anything unless it comes from a protected ref and the
tag's commit is on `main` or `dev` (section 0).

| Job | Runner | Assets |
|---|---|---|
| `unsigned` linux | ubuntu-24.04 | `UBSEDS.GS_x86_64.AppImage`, `.flatpak`, `.pkg.tar.gz`, `UBSEDS.GS_amd64.deb`, `UBSEDS.GS_x86_64.rpm` |
| `unsigned` linux-arm64 | ubuntu-24.04-arm | `UBSEDS.GS_aarch64.AppImage`, `.flatpak`, `.pkg.tar.gz`, `UBSEDS.GS_arm64.deb`, `UBSEDS.GS_aarch64.rpm` |
| `unsigned` windows | windows-2022 | `UBSEDS.GroundStation.Installer.exe` (NSIS, no Authenticode signature) |
| `android` android | ubuntu-24.04 | `SEDS.GS.apk` (arm64-v8a, production-signed) |
| `android` android-armv7 | ubuntu-24.04 | `SEDS.GS_armv7.apk` (armeabi-v7a, production-signed) |
| `macos` macos | xcode-27 (Xcode 27.2) | `UBSEDS.GS.dmg` (Apple silicon, Developer ID, notarized and stapled) |
| `macos` macos-intel | macos-15-intel | `UBSEDS.GS_x86_64.dmg` (Intel, Developer ID, notarized and stapled) |
| `android-launch` | ubuntu-24.04 (KVM) | no asset: builds the x86_64 release APK (CI development key, no secrets) and launches it on an API 36 emulator; `publish`, `dry-run` and `play` need it to pass |
| `publish` | ubuntu-24.04 | all of the above, plus `SHA256SUMS` (not in a dry run) |
| `dry-run` | ubuntu-24.04 | manual dry runs only: checks the signed set, publishes nothing |
| `testflight` | xcode-27 (Xcode 27.2) | `UBSEDS GS.ipa` (App Store signed) uploaded to App Store Connect / TestFlight, then added to `TESTFLIGHT_GROUPS` if set; not a GitHub asset |
| `play` | ubuntu-24.04 | `SEDS GS.aab` (arm64-v8a, upload-key signed) uploaded to the `PLAY_TRACK` testing track (default **internal**), and `GS26-WearOS.aab` (the Wear OS app, same upload key) uploaded to the `PLAY_WEAR_TRACK` Wear OS track when that variable is set; not GitHub assets |

The names are the ones GitHub showed for v0.3.1b35 (GitHub turns spaces into
dots). There are a few differences:

- The Arch package is now `.pkg.tar.gz`; b35 had `.pkg.tar.zst`. build.py
  builds it with `PKGEXT=.pkg.tar.gz`.
- New assets: deb, rpm, Linux arm64, the armv7 APK and the Intel DMG.

iOS goes only to TestFlight. The Apple Watch app ships inside that IPA once
its App Store profiles exist (see "The Apple Watch app in the IPA" below);
there is no separate watchOS asset. The Wear OS app goes to Google Play only,
in the same listing as the phone app, on a Wear OS form-factor track (see
"The Wear OS app on Google Play" below); there is no Wear OS GitHub asset.

Store minimums the release checks:

- **App Store Connect:** the iOS 27 SDK (ITMS-90725; Xcode 27, a hard error
  from April 2027) and a deployment target of iOS 15.0 or later (ITMS-90068).
  `release-store-verify` refuses an IPA built with an older SDK, or whose
  executable or `MinimumOSVersion` is below 15.0. GitHub's `xcode-27` image
  is Apple silicon only, so the Intel DMG still builds with Xcode 26 on
  macos-15-intel; Developer ID notarisation sets no SDK minimum. On the
  macOS 27 image the Apple silicon DMG is made with `diskutil image` (APFS
  volume), since `hdiutil create` is deprecated there; the Intel DMG stays
  HFS+ from `hdiutil`.
- **Google Play:** target API 36 or higher (older targets are deprecated).
  `build.py` refuses `ANDROID_TARGET_SDK` below 36 or `ANDROID_COMPILE_SDK`
  below the target, and `tests/test_android_alignment.py` fails if the Wear OS
  app's `targetSdk` drops below 36. Also 16 KB page support for every 64-bit
  native library (NDK r28c plus `-z max-page-size=16384`). The release APK
  and the Play AAB both go through `scripts/check_android_alignment.py
  --release`, which also requires stripped native libraries (no `.debug_*`
  sections) and, in the AAB, their symbol tables under
  `BUNDLE-METADATA/com.android.tools.build.debugsymbols/` so Play can
  symbolicate native crashes. The manifest sets
  `android:enableOnBackInvokedCallback="false"`, so under target 36 the
  back button still reaches the WebView as before (no predictive back).

Every job runs the same `scripts/ci/frontend.py bootstrap` and `build.py`
code paths as the build-only CI (`platforms.yml`), with warnings fatal:

- Linux and Windows build with `build.py --target <t> --release --no-sign`.
- Android and macOS build with `--release --final`. That is the same
  finalisation used locally:
  - Android: `_configure_android_signing` sets up the Gradle signing config,
    then `_finalize_android_release` runs apksigner.
  - macOS: `sign_macos_app_and_dmg` signs the app and DMG (hardened runtime,
    secure timestamp, `platform/macos/entitlements.plist`), then
    `notarize_macos` runs `notarytool submit --wait`, `stapler staple`,
    `stapler validate` and spctl.

### Build once: the release signs main's build

The push to `main` that a release tag points at already builds every
platform with the release command. On `main` only, `platforms.yml` keeps
each release target's output as a `candidate-<target>` artifact for 30 days
(`python scripts/ci/frontend.py candidate`): unsigned, built without any
secret, with `candidate.json` naming the commit, version, build and each
file's SHA-256.

The release's `version` job (`release-source`) looks for the successful
`All frontend platforms` push run on `main` for the tag's exact commit
holding all seven candidates, and its summary says which way the run goes.
When it finds one:

| Platform | In the release |
|---|---|
| Linux, Linux arm64, Windows | published as main built them (never signed); the `unsigned` jobs run on ubuntu-24.04 and only download |
| Android APKs | main's APK (CI development signature, no JAR signature files) re-signed with the upload key by apksigner, exactly as `--final` signs bundletool's APK; `release-verify` checks signer, v2 scheme and 16 KB alignment as before |
| macOS DMGs | main's unsigned `.app` (kept as a tar so its symlinks survive) signed with Developer ID, packed into the DMG and notarized by `build.py macos_sign existing` / `macos_notarize existing`, the steps `--final` runs after compiling; `release-verify` as before |
| Play phone AAB | main's unsigned Gradle bundle signed with jarsigner, as `--final --package-type aab` does; `release-store-verify` checks signer, package, versionCode and alignment as before |
| Play Wear OS AAB | still built in the `play` job (Gradle only, a few minutes): platform CI builds the Wear APK, not the stamped Play bundle |
| TestFlight IPA, dSYM | still built in the `testflight` job: App Store signing needs the provisioning profiles while packaging (the embedded watch app and Live Activity are signed inside out with their own profiles), and the store build compiles with line tables for the dSYM that must match the shipped binary |

`android-launch` is skipped then: main's run of the same commit already
launched its release APK on API 36 and 24, and it had to pass for the run to
succeed. Each reused job checks the candidate's commit, version, build and
file hashes before signing anything.

The release builds everything itself, as before, when there is no such run:
the tag was pushed before main's CI finished, the candidates expired, the
tag is on a commit only `dev` has, or the API could not be read. Dispatch
with `rebuild` ticked to force that. A dry run dispatched from `main` reuses
main's build too, so it also proves the reuse path.

## 0. Protected refs (once)

The `version` job runs `frontend.py release-guard` before anything else. It
refuses the run unless all of these hold:

- it is a tag push of `refs/tags/<tag>`, or a `workflow_dispatch` started from
  `main` or `dev`;
- GitHub reports that ref as protected (`GITHUB_REF_PROTECTED`, which is
  `github.ref_protected`), so a ruleset must cover it;
- after fetching `origin/main` and `origin/dev`,
  `git merge-base --is-ancestor <tag commit> origin/<branch>` succeeds for one
  of them.

Every job that touches a secret (`android`, `macos`, `testflight`, `play`),
and `publish`, needs `version` to succeed with `guarded == 'true'`. Those jobs
run in the `release` environment.

On 2026-11-24 this repository had **no rulesets and no environments**, so the
guard refuses every release until the following are applied. They only add
settings. `R=Rylan-Meilutis/Seds-Ground-Station-Frontend`:

```sh
R=Rylan-Meilutis/Seds-Ground-Station-Frontend

# 1. Release tags: only admins create them; nobody moves or deletes them.
cat > /tmp/release-tags.json <<'JSON'
{"name": "Release tags", "target": "tag", "enforcement": "active",
 "conditions": {"ref_name": {"include": ["refs/tags/v*.*.*b*"], "exclude": []}},
 "rules": [{"type": "creation"}, {"type": "update"}, {"type": "deletion"}, {"type": "non_fast_forward"}],
 "bypass_actors": [{"actor_id": 5, "actor_type": "RepositoryRole", "bypass_mode": "always"}]}
JSON
gh api -X POST "repos/$R/rulesets" --input /tmp/release-tags.json

# 2. Release branches: no force-push, no deletion (direct pushes to dev still work).
cat > /tmp/release-branches.json <<'JSON'
{"name": "Release branches", "target": "branch", "enforcement": "active",
 "conditions": {"ref_name": {"include": ["refs/heads/main", "refs/heads/dev"], "exclude": []}},
 "rules": [{"type": "deletion"}, {"type": "non_fast_forward"}]}
JSON
gh api -X POST "repos/$R/rulesets" --input /tmp/release-branches.json

# 3. The release environment: deployable only from release tags, main and dev.
gh api -X PUT "repos/$R/environments/release" \
  -F 'deployment_branch_policy[protected_branches]=false' \
  -F 'deployment_branch_policy[custom_branch_policies]=true'
gh api -X POST "repos/$R/environments/release/deployment-branch-policies" -f name='v*.*.*b*' -f type=tag
gh api -X POST "repos/$R/environments/release/deployment-branch-policies" -f name=main -f type=branch
gh api -X POST "repos/$R/environments/release/deployment-branch-policies" -f name=dev -f type=branch

# Check
gh api "repos/$R/rulesets" --jq '.[] | {id, name, target, enforcement}'
gh api "repos/$R/environments/release/deployment-branch-policies" --jq '.branch_policies[] | {name, type}'
```

Actor 5 is the repository Admin role. Do not add required reviewers to
`release` unless you want to approve each signing job by hand.

Optional and stronger: move the signing secrets from repository secrets to
`release` environment secrets, so that only jobs passing the environment's
policy can read them. Set each one again from the Mac with
`gh secret set <NAME> --env release -R "$R"`, then delete the repository copy
with `gh secret delete <NAME> -R "$R"`. The workflow reads `secrets.<NAME>`
either way.

## Signing material: only in the release workflow, only from secrets

- `platforms.yml` (push/PR CI) never sees a secret. Android CI APKs are signed
  with a fresh throwaway key and labelled not-for-distribution. macOS CI builds
  are unsigned.
- `tests/test_ci_release.py` enforces where secrets can appear:
  - only in `release.yml` and `promote.yml`;
  - only in the `android`, `macos`, `testflight` and `play` jobs (in
    `promote.yml`, only the store API keys, in its `play` and `testflight`
    jobs);
  - only in step `env:`, never in `run:` text;
  - in each signing job, the last step is `release-cleanup` with `if: always()`.
- The signing files are decoded into `$RUNNER_TEMP/seds-release-signing/`
  (mode 0700, files 0600), never inside the checkout:
  - the keystore;
  - the `.p12` and `.p8`, which are deleted right after they are imported;
  - a temporary keychain with a random password.
- Only `release-assets/<target>/` is uploaded. Staging copies exactly the
  expected files and refuses keystores, `.p12`, `.p8` and keychains.
- Build logs (`ci-results/`) of the signing jobs are never uploaded.
- If the secrets are missing, the job fails with a message naming them. There
  is no fallback to a development key or to an unsigned DMG. The store jobs
  are the exception: with none of their store secrets set they skip with a
  notice, and `publish` does not depend on them. The Play job does wait for
  `android-launch`, so a build that does not start never reaches a track.
- The store jobs upload no workflow artifacts except the TestFlight build's
  dSYM (`testflight-dsym-<tag>`, kept 90 days; debug symbols only, no signing
  material). The `.p8` and the Play service-account key are written only for
  the upload command and deleted right after it.
- Each signing job writes the expiry of its certificate (and of the App Store
  profile) to the job summary. It adds a warning annotation when the expiry is
  under 30 days away, but never fails the job.

## 1. Bump the version

1. `Cargo.toml` `[package].version` (semver, each part at most 99) and
   `Dioxus.toml` `[application].build` (0–999). The Android `versionCode` is
   `major*10^7 + minor*10^5 + patch*10^3 + build`, so it must increase from one
   release to the next. For example, 0.3.1 build 36 is 301036.
2. Optional: write release notes in `docs/release-notes/v<version>b<build>.md`.
   Without that file the release uses GitHub's `--generate-notes`.
3. Merge to `main` or `dev`. The release guard refuses tags on any other
   branch. Earlier releases were tagged from `main`.

The `version` job refuses a tag that does not equal
`v<Cargo version>b<Dioxus build>`.

## 2. Add the secrets (once)

Set the secrets with `gh secret set` from the machine that holds the key
material. The Android keystore and the Developer ID certificate are on the
Mac. `R=Rylan-Meilutis/Seds-Ground-Station-Frontend`.

### Android

| Secret | Value |
|---|---|
| `ANDROID_UPLOAD_KEYSTORE_B64` | base64 of the keystore (JKS or PKCS12) |
| `ANDROID_KEYSTORE_PASSWORD` | store password |
| `ANDROID_KEY_PASSWORD` | optional; key password, defaults to the store password |
| `ANDROID_KEY_ALIAS` | optional; defaults to `upload` |

```sh
# macOS (the keystore lives on the Mac)
base64 -i ~/keys/groundstation-upload.jks | gh secret set ANDROID_UPLOAD_KEYSTORE_B64 -R "$R"
# Linux
base64 -w0 ~/keys/groundstation-upload.jks | gh secret set ANDROID_UPLOAD_KEYSTORE_B64 -R "$R"

gh secret set ANDROID_KEYSTORE_PASSWORD -R "$R"   # prompts; nothing in shell history
gh secret set ANDROID_KEY_PASSWORD -R "$R"        # only if it differs from the store password
gh secret set ANDROID_KEY_ALIAS -R "$R"           # only if not "upload"
```

The macOS keychain items `gs26-android-keystore-pass` and
`gs26-android-key-pass` are where build.py reads these passwords locally.

Recommended: pin the expected certificate as a repository **variable**. It is
not secret. The release then refuses to publish an APK signed by any other key:

```sh
gh variable set ANDROID_EXPECTED_CERT_SHA256 -R "$R" --body "<SHA-256 of the chosen certificate>"
```

### macOS

| Secret | Value |
|---|---|
| `MACOS_DEVELOPER_ID_P12_B64` | base64 of the Developer ID Application certificate and private key, exported as `.p12` |
| `MACOS_DEVELOPER_ID_P12_PASSWORD` | the `.p12` export password |
| `MACOS_SIGNING_IDENTITY` | optional; e.g. `Developer ID Application: Name (TEAMID)`. Derived from the `.p12` when it holds exactly one Developer ID Application identity |
| `APPLE_NOTARY_KEY_P8_B64` | preferred notarization: base64 of the App Store Connect API key `.p8` |
| `APPLE_NOTARY_KEY_ID` | the API key ID |
| `APPLE_NOTARY_ISSUER_ID` | the API issuer ID (UUID) |
| `APPLE_ID`, `APPLE_APP_SPECIFIC_PASSWORD`, `APPLE_TEAM_ID` | fallback notarization, used only if the three `APPLE_NOTARY_*` secrets are unset |

On the Mac:

1. Find the identity:
   `security find-identity -v -p codesigning`. Look for the line
   `"Developer ID Application: … (TEAMID)"`.
2. Export the certificate and its private key. In Keychain Access → login →
   My Certificates, expand "Developer ID Application: …", select the
   certificate **and** its key, then right-click → Export 2 items… →
   `developer-id.p12` with a strong password.
3. Set the secrets:

   ```sh
   base64 -i developer-id.p12 | gh secret set MACOS_DEVELOPER_ID_P12_B64 -R "$R"
   gh secret set MACOS_DEVELOPER_ID_P12_PASSWORD -R "$R"
   gh secret set MACOS_SIGNING_IDENTITY -R "$R" --body "Developer ID Application: … (TEAMID)"
   rm -P developer-id.p12
   ```

4. Create a notarization API key:
   1. Go to App Store Connect → Users and Access → Integrations → App Store
      Connect API → Team Keys → "+".
   2. Name it, e.g. "GS notarization", with the **Developer** role.
   3. Download `AuthKey_<KEYID>.p8`. It can only be downloaded once.
   4. Note the Key ID and the Issuer ID shown above the list.

   ```sh
   base64 -i AuthKey_<KEYID>.p8 | gh secret set APPLE_NOTARY_KEY_P8_B64 -R "$R"
   gh secret set APPLE_NOTARY_KEY_ID -R "$R" --body "<KEYID>"
   gh secret set APPLE_NOTARY_ISSUER_ID -R "$R" --body "<issuer uuid>"
   ```

   Keep the `.p8` somewhere safe, or delete it; it can be revoked and
   reissued.

In the job, `release-macos-signing` does the following:

1. Creates a keychain in `$RUNNER_TEMP` with a random password and imports the
   `.p12` into it.
2. Allows codesign to use the key.
3. Adds the keychain to the search list.
4. Stores a `notarytool` profile in that keychain.

build.py then uses `MACOS_SIGNING_IDENTITY`, `NOTARY_PROFILE` and
`NOTARY_KEYCHAIN`, so no credential is on a command line during the build.
The job summary records:

- the identity;
- the notarization submission ID and status;
- the `codesign --verify --deep --strict`, `stapler validate` and
  `spctl -a -vvv -t install` results.

Until the Apple secrets exist, run the workflow manually with "skip macOS"
(below). A tag push without them fails the macOS job and publishes nothing.
On 2026-11-24 `APPLE_NOTARY_KEY_P8_B64`, `APPLE_NOTARY_KEY_ID` and
`APPLE_NOTARY_ISSUER_ID` did not exist yet, so **releasing with "skip macOS"
is the default** until the App Store Connect key is created. `APPLE_TEAM_ID`
alone does not enable the Apple ID fallback; the error names the API-key
secrets first.

### iOS → TestFlight

| Secret | Value |
|---|---|
| `IOS_DISTRIBUTION_P12_B64` | base64 of the Apple Distribution certificate and private key, exported as `.p12` |
| `IOS_DISTRIBUTION_P12_PASSWORD` | the `.p12` export password |
| `IOS_APPSTORE_PROFILE_B64` | base64 of the **App Store** provisioning profile for `com.UBSEDS.GS26`, made with that certificate |
| `IOS_WATCH_DISTRIBUTION_MOBILEPROVISION_B64` | optional: base64 of the **App Store** profile for the watch app `com.UBSEDS.GS26.watchkitapp`, made with the same certificate |
| `IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION_B64` | optional: base64 of the **App Store** profile for the watch widget `com.UBSEDS.GS26.watchkitapp.widgets`, made with the same certificate |
| `IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION_B64` | optional: base64 of the **App Store** profile for the Live Activity widget extension `com.UBSEDS.GS26.liveactivity`, made with the same certificate |
| `APPLE_NOTARY_KEY_P8_B64`, `APPLE_NOTARY_KEY_ID`, `APPLE_NOTARY_ISSUER_ID` | the same App Store Connect API key as notarization. It also uploads builds (Developer role or higher) |

On the Mac (`R` as above):

```sh
base64 -i ios-distribution.p12 | gh secret set IOS_DISTRIBUTION_P12_B64 -R "$R"
gh secret set IOS_DISTRIBUTION_P12_PASSWORD -R "$R"
base64 -i GS26_AppStore.mobileprovision | gh secret set IOS_APPSTORE_PROFILE_B64 -R "$R"
```

The `testflight` job runs these steps:

1. `release-store-check --store testflight`: with none of the three `IOS_*`
   secrets set, it ends with a "TestFlight upload skipped" notice. With some
   set, any missing one (including the `APPLE_NOTARY_*` key) fails the job.
2. `release-ios-signing`: decodes the profile into `$RUNNER_TEMP` and refuses
   it unless it is an App Store profile whose `application-identifier` is
   `<team>.com.UBSEDS.GS26`: no device list, not enterprise, no
   `get-task-allow`, not expired. It imports the `.p12` into a temporary
   keychain, then requires exactly one Apple Distribution identity whose
   certificate the profile lists. Then the watch profiles and the Live
   Activity profile, if set (below).
3. `release-store-build`: `build.py --target ios --release --final`, or
   `--target watchos` when the watch profile was prepared (the same iPhone app
   with the watch app embedded). That is the existing distribution path.
   `package_ios_ipa_with_script` with `sign_kind="distribution"` runs
   `scripts/ios_package_sign.sh`, which chooses the identity from the keychain
   search list by the profile's certificates, signs the watch widget, the
   watch app and the Live Activity extension with their own profiles first
   (the extension is built and embedded only with its profile), applies each profile's
   entitlements and zips `dist/ipas/UBSEDS GS.ipa`. The Rust build runs with
   `CARGO_PROFILE_{RELEASE,IOS_RELEASE}_DEBUG=line-tables-only` and
   `..._SPLIT_DEBUGINFO=packed` (`dx bundle --release` builds with its own
   profile `ios-release`, which inherits `release`, into
   `target/aarch64-apple-ios/ios-release`, and forces `strip=false`): rustc
   writes a dSYM; the executable keeps its symbol table.
   `release-store-symbols` then copies the dSYM under
   `target/aarch64-apple-ios` whose UUID matches the IPA's executable (or,
   if rustc wrote none, runs `dsymutil` on the cargo executable with that
   UUID) to `dist/symbols/UBSEDS GS.app.dSYM` (no match fails the job),
   adds its App Store symbols (`xcrun symbols`) to the IPA as `Symbols/` beside
   `Payload/` so TestFlight crash reports symbolicate, and the job keeps
   `dist/symbols/` as the `testflight-dsym-<tag>` artifact before uploading.
4. `release-store-verify` checks:
   - the bundle id;
   - `CFBundleShortVersionString` is the Cargo version and `CFBundleVersion`
     is the Dioxus build;
   - the embedded App Store profile;
   - `codesign --verify --deep --strict`;
   - the Apple Distribution authority;
   - the embedded watch app, when there is one (below);
   - the embedded Live Activity, when its profile was prepared (below).
5. `release-store-upload`: `xcrun altool --upload-app --type ios --apiKey <id>
   --apiIssuer <issuer>`. `AuthKey_<id>.p8` is placed in
   `$RUNNER_TEMP/seds-release-signing/appstoreconnect-home/.appstoreconnect/private_keys`,
   which is `HOME` / `API_PRIVATE_KEYS_DIR` for that command only, and is
   deleted when altool exits. Rerunning a build number that App Store Connect
   already has ("Redundant Binary Upload") is reported, not failed.

The build shows up in App Store Connect → TestFlight after processing. It is
never submitted for App Store review; that stays a manual step.

#### The Apple Watch app in the IPA

The IPA carries the Apple Watch app the way other iPhone apps with a watch app
do: one App Store app, `com.UBSEDS.GS26`, with the watch app at
`Payload/GS26.app/Watch/GS26Watch.app` (`com.UBSEDS.GS26.watchkitapp`) and its
push-to-talk widget at `GS26Watch.app/PlugIns/GS26WatchWidgets.appex`
(`com.UBSEDS.GS26.watchkitapp.widgets`). TestFlight and the App Store install
the watch app on the paired watch from the iPhone app. Each part is signed
with `codesign` by `ios_package_sign.sh` using its own App Store profile, so
those two profiles have to exist as secrets; Xcode cloud signing does not
apply here.

What the job does with the two optional secrets:

| Watch secret | Widget secret | IPA | Job summary |
|---|---|---|---|
| not set | either | iPhone app only, as before; the release is not failed | "Apple Watch app: **not embedded**" (a set widget secret is ignored with a warning) |
| set | not set | watch app without its widget (complication) | "Apple Watch app: **embedded** … **without** its push-to-talk widget" |
| set | set | watch app with its widget | "Apple Watch app: **embedded** …, with its push-to-talk widget" |

A watch secret that is set but wrong fails the job. `release-ios-signing`
decodes each one to `$RUNNER_TEMP/seds-release-signing/watch-appstore.mobileprovision`
/ `watch-widgets-appstore.mobileprovision` (mode 600) and requires:

- an App Store profile (no device list, not enterprise, no `get-task-allow`)
  whose `application-identifier` is `<team>.com.UBSEDS.GS26.watchkitapp` /
  `<team>.com.UBSEDS.GS26.watchkitapp.widgets`;
- the same team as the iPhone profile;
- the Apple Distribution certificate from `IOS_DISTRIBUTION_P12_B64` in its
  certificate list;
- not expired. The expiry is reported like the iPhone profile's, with a
  warning under 30 days.

It exports `IOS_WATCH_DISTRIBUTION_MOBILEPROVISION` /
`IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION` for `build.py` and sets the
step output `watch`, which installs XcodeGen for the build. The profiles are
deleted with the rest of the signing directory by `release-cleanup`; nothing
is uploaded or cached. Build-only CI drops every `IOS_WATCH_*` variable.

`build.py --target watchos --final` needs `IOS_WATCH_DISTRIBUTION_MOBILEPROVISION`;
`--final` still refuses the ad hoc simulator watch targets, Wear OS, `--debug`
and `--no-sign`. When the watch app is embedded, it and the widget get the
iPhone app's `CFBundleShortVersionString` and `CFBundleVersion` (the watch
project's own version is 1.0 (1)); App Store Connect rejects a mismatch.

`release-store-verify` then also requires, when the watch profile was prepared:

- exactly `Watch/GS26Watch.app`, bundle id `com.UBSEDS.GS26.watchkitapp`,
  `WKCompanionAppBundleIdentifier` `com.UBSEDS.GS26`;
- the watch app's and the widget's version and build equal to the iPhone app's;
- for the watch app and the widget (the widget only when its profile was
  prepared, and then it must be there): an embedded App Store profile for its
  own bundle id and the iPhone app's team, signed by the same Apple
  Distribution identity and team as the iPhone app, and entitlements whose
  `application-identifier` and team match, without `get-task-allow`, and with
  no key its profile does not grant.

Without the watch profile it requires that there is no `Watch` folder, and the
summary says the watch app is not embedded.

**Owner steps, once** (on the Mac, `R` as above):

1. Developer portal → Certificates, Identifiers & Profiles → Identifiers:
   check that the App IDs `com.UBSEDS.GS26.watchkitapp` and
   `com.UBSEDS.GS26.watchkitapp.widgets` exist (they do if the development
   profiles in `docs/watch-companion.md` were made); otherwise **+** → App IDs →
   App, explicit bundle id, no extra capabilities.
2. Profiles → **+** → Distribution → **App Store Connect** (watchOS apps use
   iOS profiles) → App ID `com.UBSEDS.GS26.watchkitapp` → the **Apple
   Distribution** certificate that is in `IOS_DISTRIBUTION_P12_B64` → name it
   e.g. `GS26 Watch App Store` → download `GS26Watch_AppStore.mobileprovision`.
3. The same for `com.UBSEDS.GS26.watchkitapp.widgets` →
   `GS26WatchWidgets_AppStore.mobileprovision`.
4. Add the secrets, then delete the downloaded files:

   ```sh
   base64 -i GS26Watch_AppStore.mobileprovision | gh secret set IOS_WATCH_DISTRIBUTION_MOBILEPROVISION_B64 -R "$R"
   base64 -i GS26WatchWidgets_AppStore.mobileprovision | gh secret set IOS_WATCH_WIDGETS_DISTRIBUTION_MOBILEPROVISION_B64 -R "$R"
   ```

5. Check with a dry run of `release.yml` from dev: the `testflight` job summary
   says "Apple Watch app: **embedded**".

#### The Live Activity in the IPA

The lock-screen Live Activity (docs/live-activity.md) is a WidgetKit
extension at `Payload/GS26.app/PlugIns/GS26LiveActivity.appex`
(`com.UBSEDS.GS26.liveactivity`, iOS 16.2+) plus the framework the app opens
to drive ActivityKit, `Payload/GS26.app/Frameworks/GS26LiveActivityKit.framework`
(no profile of its own: frameworks are signed with the app's identity). The
app's Info.plist then carries `NSSupportsLiveActivities`. No capability,
entitlement, App Group or push certificate is involved: the app updates the
activity itself (`pushType: nil`).

| Live Activity secret | IPA | Job summary |
|---|---|---|
| not set | no Live Activity, as before; the release is not failed | "Live Activity: **not embedded**" |
| set | extension and framework embedded, `NSSupportsLiveActivities` set | "Live Activity: **embedded** …" |

A set but wrong secret fails the job. `release-ios-signing` decodes it to
`$RUNNER_TEMP/seds-release-signing/liveactivity-appstore.mobileprovision`
(mode 600) and checks it like the watch profiles (App Store profile for
`<team>.com.UBSEDS.GS26.liveactivity`, same team, the `.p12` certificate, not
expired, expiry reported). It exports
`IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION` for `build.py` and sets the
step output `live_activity`, which installs XcodeGen (once, also without the
watch app). `build.py` (`package_ios_ipa_with_script`, for `--target ios` and
`--target watchos`) builds `liveactivity/apple` unsigned with XcodeGen and
`xcodebuild`, embeds both products with the iPhone app's version and build,
and the signer signs the extension with `LIVE_ACTIVITY_PROVISION`. With the
profile present a failed extension build fails the store build. Build-only
CI drops every `IOS_LIVE_ACTIVITY_*` variable.

`release-store-verify` then also requires, when the profile was prepared:
exactly `PlugIns/GS26LiveActivity.appex` with the checks the watch widget gets
(bundle id, version and build equal to the iPhone app's, App Store profile of
the same team, same Apple Distribution signer and team, entitlements its
profile grants, no `get-task-allow`), a WidgetKit extension point,
`Frameworks/GS26LiveActivityKit.framework` signed by the same identity and
team, and `NSSupportsLiveActivities` in the app. Without the profile it
requires that neither is in the IPA.

**Owner steps, once** (on the Mac, `R` as above):

1. Developer portal → Identifiers → **+** → App IDs → App → explicit bundle id
   `com.UBSEDS.GS26.liveactivity`, description e.g. `GS26 Live Activity`, no
   capabilities (leave every box unticked; Push Notifications is not needed).
2. Profiles → **+** → Distribution → **App Store Connect** → App ID
   `com.UBSEDS.GS26.liveactivity` → the **Apple Distribution** certificate that
   is in `IOS_DISTRIBUTION_P12_B64` → name it e.g. `GS26 Live Activity App Store`
   → download `GS26LiveActivity_AppStore.mobileprovision`.
3. Add the secret, then delete the downloaded file:

   ```sh
   base64 -i GS26LiveActivity_AppStore.mobileprovision | gh secret set IOS_LIVE_ACTIVITY_DISTRIBUTION_MOBILEPROVISION_B64 -R "$R"
   ```

4. Check with a dry run of `release.yml` from dev: the `testflight` job summary
   says "Live Activity: **embedded**".

For local device builds, an optional development profile for the same App ID
(with the phone's UDID) as `Groundstation_liveactivity_dev.mobileprovision`
in the frontend directory, `IOS_LIVE_ACTIVITY_DEVELOPMENT_MOBILEPROVISION`, or
an installed Xcode-managed profile is picked up the same way.

When the Apple Distribution certificate is renewed, regenerate every App
Store profile (iPhone, watch, watch widget, Live Activity) with the new
certificate and update the profile secrets; a profile without the `.p12`'s
certificate fails the job.

### Android → Google Play testing track

| Secret | Value |
|---|---|
| `PLAY_SERVICE_ACCOUNT_JSON_B64` | base64 of a Google Cloud service-account JSON key that has access to the app in Play Console |
| `ANDROID_UPLOAD_KEYSTORE_B64` etc. | the same upload key as the APKs (above) |

Once:

1. Play Console: create the app `com.UBSEDS.GS26` and enrol it in Play App
   Signing with the upload key above. Upload the **first** AAB to internal
   testing by hand; the API cannot create an app. Build that AAB with
   `python build.py --target android --release --final --package-type aab`.
2. Google Cloud: in a project, enable the "Google Play Android Developer API",
   then create a service account and a JSON key for it.
3. Play Console → Users and permissions: invite the service account's email,
   with access to `com.UBSEDS.GS26` only and the "Release to testing tracks"
   permission (plus "View app information"). Do **not** grant "Release to
   production"; the workflow refuses production anyway, and without that
   permission Play refuses it too.
4. Set the secret, then delete the JSON file:
   `base64 -i play-uploader.json | gh secret set PLAY_SERVICE_ACCOUNT_JSON_B64 -R "$R"`.

The `play` job:

1. Builds `build.py --target android --release --final --package-type aab`
   (arm64-v8a). `_finalize_android_release` signs it with jarsigner and the
   upload key.
2. Checks:
   - with `jarsigner -verify` and `keytool -printcert -jarfile`, that the AAB
     is signed only by the upload certificate, and that this certificate
     matches `ANDROID_EXPECTED_CERT_SHA256`;
   - with bundletool, that the package is `com.UBSEDS.GS26` and the
     `versionCode` is the one derived from the tag.
3. Uploads through the Play Developer API directly, with stdlib plus `openssl`
   for the service-account JWT and no third-party action. In one edit it
   uploads the bundle, sets the selected track (`PLAY_TRACK`, default
   `internal`) to exactly that `versionCode` with status `completed`, adds the
   release notes, and commits.

Special cases:

- If Play still treats the app as a draft (never published), the release is
  created as a draft. Roll it out in Play Console.
- If the `versionCode` is already on the selected track (a rerun), nothing is
  uploaded.
- If the `versionCode` was used on another track, the job fails. Promote it
  with `promote.yml`, or bump the Dioxus build.

#### The Wear OS app on Google Play

On Android the counterpart of the watch app embedded in the IPA is a second
bundle in the **same Play listing**: the Wear OS app (`watch/wear`) has the
phone's package name `com.UBSEDS.GS26` and the phone's upload key (the Wear
Data Layer pairs only apps with the same id and signing key), and Play
delivers it to watches from a Wear OS form-factor track. Testers who have the
phone app from Play then install the watch app from the Play Store on the
watch (or from the phone's Play Store page, "Available on more devices").

Version scheme (Play needs a `versionCode` unique across every bundle of the
listing):

| | versionName | versionCode |
|---|---|---|
| Phone AAB | `Cargo.toml` version, e.g. `0.4.0` | major·10,000,000 + minor·100,000 + patch·1,000 + Dioxus build, e.g. `400041` for v0.4.0b41 |
| Wear OS AAB | the same as the phone | 1000000000 + the phone's code, e.g. `1000400041` |

The Wear code is above every possible phone code (the largest is 99.99.99
build 999 = 999,999,999) and grows with every release. `build.py --target
wearos --release --package-type aab` passes both to Gradle as
`-Pgs26.versionCode` / `-Pgs26.versionName`
(`scripts/build_targets.py` `wear_version`); plain Gradle and APK builds keep
the defaults in `watch/wear/app/build.gradle.kts` (versionCode 1, versionName
1.0) for local use.

What the `play` job does with it:

1. `release-store-build`, after the phone AAB, builds the Wear OS bundle with
   `build.py --target wearos --release --package-type aab`. Gradle signs it
   with the same job-local upload key (`ANDROID_KEYSTORE_PATH` written by
   `release-android-signing`, `ANDROID_KEYSTORE_PASSWORD`,
   `ANDROID_KEY_PASSWORD`, `ANDROID_KEY_ALIAS`, default `upload`), passed
   through the environment (never argv) as the project properties
   `gs26SigningStoreFile`, `…StorePassword`, `…KeyAlias`, `…KeyPassword` and
   optional `…StoreType` of the app's release `signingConfig`. The names are
   shell identifiers on purpose: `gradlew` runs under `/bin/sh`, and dash
   (Ubuntu's, on the runners) drops environment variables with dots in their
   names, which once left the bundle unsigned. `build.py` refuses a release
   bundle without a JAR signature.
   Warnings are fatal as for every build. Output: `dist/GS26-WearOS.aab`.
2. `release-store-verify` also checks the Wear OS bundle: signed only by the
   upload certificate (and `ANDROID_EXPECTED_CERT_SHA256`), package
   `com.UBSEDS.GS26`, the phone's versionName, the Wear versionCode above,
   a required `<uses-feature android:name="android.hardware.type.watch">`, and
   16 KB alignment of any native library. Its summary names the upload target,
   or says the upload will be skipped.
3. `release-store-upload`, after the phone's edit is committed, uses a second
   edit: uploads the Wear bundle, sets the `PLAY_WEAR_TRACK` track to exactly
   its versionCode (status `completed`, draft while the app was never
   published; the same release notes as the phone), and commits. The first
   upload to a new Wear OS track needs no earlier Wear release. The summary
   says **Wear OS app: uploaded to wear:internal (versionCode N)**, or **Wear OS
   app: skipped (PLAY_WEAR_TRACK unset)** with a `::warning::`. A rerun with
   the versionCode already on that track is a no-op.
4. Dry runs build and verify the Wear bundle but upload nothing.

If Play refuses the Wear bundle or track (the Wear OS form factor not added,
or the track does not exist), the job fails with the Play Console steps
below. The phone upload has already been committed at that point; the
message says so.

`PLAY_WEAR_TRACK` (repository **variable**, read only by the workflow) takes
a Play Developer API form-factor track id, `wear:` + the track name
(<https://developers.google.com/android-publisher/tracks>). The tracks the
API lists for `com.UBSEDS.GS26` are `internal`, `alpha`, `beta`,
`production`, `wear:internal`, `wear:beta` and `wear:production` (that page's
example `wear:qa` does not exist: Play answers "Track not found"):

| Value | Track |
|---|---|
| `wear:internal` | Wear OS internal testing |
| `wear:beta` | Wear OS open testing |
| `wear:<name>` | a Wear OS closed testing track, by its name in Play Console |

`wear:production`, or anything without the `wear:` prefix, fails
`release-store-check` before any build. Unset: the Wear OS app is built and
verified, not uploaded.

Once, in Play Console (app `com.UBSEDS.GS26`):

1. **Test and release → Advanced settings → Form factors → Add form factor →
   Wear OS.** Follow the steps: add the Wear OS store listing assets, then
   **opt in** to Wear OS and **accept the Wear OS review policy**. Play
   reviews Wear OS apps separately from the phone app (pending, approved or
   not approved; a rejection email lists what to fix, then opt in again).
2. Wear OS listing requirements (Wear OS apps that miss them are rejected):
   - at least one Wear OS screenshot that shows the current app on a watch:
     1:1, at least 384 × 384 px, app interface only: no device frame, no
     transparent background or masking (Android Studio's emulator
     screenshot of the round Wear OS AVD works); a screenshot of the
     push-to-talk tile is recommended;
   - the store listing text mentions "Wear OS" (and the tile);
   - the app renders correctly on round screens and meets the Wear OS app
     quality guidelines
     (<https://developer.android.com/docs/quality-guidelines/wear-app-quality>);
   - `com.google.android.wearable.standalone` is declared in the Wear
     manifest (it is).
3. Set up the Wear OS track to use: internal testing (`wear:internal`) needs the
   tester list; Google asks for a release on a Wear OS **closed testing**
   track before the opt-in can be submitted for review and before a
   production rollout.
4. Set the variable (Rylan or the Mac agent; the workflow never sets it):

   ```sh
   gh variable set PLAY_WEAR_TRACK -R "$R" --body wear:internal
   gh variable delete PLAY_WEAR_TRACK -R "$R"   # stop uploading the Wear OS app
   ```

The service account needs no extra permission: "Release to testing tracks"
covers the Wear OS testing tracks. Production for Wear OS, as for the phone,
is promoted by hand in Play Console.

### Store declarations for voice in the background

Voice chat keeps a call's microphone running with the app in the
background (docs/media-and-dashboard.md, "Voice in the background"). Before
the first release with it, by hand (CI does not set these):

- **Play Console → App content → Foreground service permissions:** declare
  `FOREGROUND_SERVICE_MICROPHONE` (type `microphone`), use "a voice call the
  user joined keeps its microphone and reconnects while the app is in the
  background; it stops when the user leaves the call". Play asks for a short
  video: join voice, background the app, show the "In a voice call"
  notification and voice still working, leave.
- **Play Console → Data safety:** audio ("Voice or sound recordings") is
  sent to the team's own ground station for live voice chat, not to the
  developer, not stored by the app; recording on the station is the
  deployment's opt-in (docs/backend/crew-voice.md). Already declared for
  foreground voice; check it says the same.
- **App Store Connect → App Review information (notes):** the `audio`
  background mode is used only while the user is in a voice chat call they
  joined; how to test it (sign in, Join voice, lock the phone).
- **App Store Connect → App Privacy:** audio data as above (unchanged from
  foreground voice).
- The microphone usage string (`NSMicrophoneUsageDescription`) now says the
  call keeps working in the background until the user leaves.

### Certificate expiry

| Credential | Expires |
|---|---|
| Developer ID Application (`MACOS_DEVELOPER_ID_P12_B64`) | 2027-02-01 |
| Apple Distribution (`IOS_DISTRIBUTION_P12_B64`) | 2027-02-04 |
| App Store profile (`IOS_APPSTORE_PROFILE_B64`) | 2027-02-04 |
| Android upload certificate | printed in the `android` and `play` job summaries |

The jobs warn starting 30 days before expiry. To renew: renew in the developer
portal, export again and update the secret. Regenerate the App Store profile
with the new distribution certificate.

## Testing tracks and groups

By default a release reaches only internal testers: the Play **internal**
track, and the TestFlight internal testers (who get every processed build).
Wider testing is opt-in and never reaches production.

| Setting | Where | Values | Default |
|---|---|---|---|
| `play_track` | Release run input (manual runs) | `internal`, `alpha` (closed testing), `beta` (open testing) | `internal` |
| `PLAY_TRACK` | repository **variable** (tag pushes) | the same three | `internal` when unset |
| `testflight_groups` | Release run input (manual runs) | comma-separated TestFlight beta group names; `none` for internal testers only | empty: use the variable |
| `TESTFLIGHT_GROUPS` | repository **variable** (tag pushes, and manual runs with an empty input) | the same | unset: internal testers only |

- `release-store-check` validates both before any build. `production`, or
  any other track name, fails the job. The Play calls themselves accept only
  the three testing tracks.
- A manual run uses its `play_track` input (default `internal`) and ignores
  the `PLAY_TRACK` variable. A tag push uses the variable.
- The workflows only read these variables. Rylan or the Mac agent sets them,
  for example:

  ```sh
  gh variable set PLAY_TRACK -R "$R" --body alpha
  gh variable set TESTFLIGHT_GROUPS -R "$R" --body "Launch Crew"
  gh variable delete TESTFLIGHT_GROUPS -R "$R"   # back to internal testers only
  ```

- Release notes: if `docs/release-notes/<tag>.md` exists, its text becomes
  the Play release notes (`en-US`, cut to 500 characters) and the TestFlight
  "What to Test" (`en-US`, cut to 4000 characters, set only when groups are
  named). Markdown is passed through as written, so keep the first 500
  characters readable as plain text.

### Play tracks

The `alpha` and `beta` tracks must exist and have testers set up in Play
Console (closed testing: a tester list or Google group; open testing: enabled
countries). An app that has never been published accepts only draft
releases, as on internal.

### TestFlight groups

With `TESTFLIGHT_GROUPS` set, after the altool upload (or a "Redundant Binary
Upload" rerun) `release-store-upload` uses the App Store Connect API with the
same `APPLE_NOTARY_KEY_*` key (an ES256 JWT signed by `openssl`; the `.p8` is
on disk only while it signs):

1. Finds the app by bundle id, then polls `GET /v1/builds` (app, build number,
   marketing version, iOS) every minute until the build is `VALID`. After 60
   minutes it gives up with a **warning**, not a failure; add the groups later
   with `promote.yml`. `FAILED` or `INVALID` processing fails the job.
2. Looks the names up in `GET /v1/betaGroups`. An unknown name fails the job
   and lists the app's groups.
3. If release notes exist, sets "What to Test" (`betaBuildLocalizations`).
4. Adds the build to all the groups
   (`POST /v1/builds/{id}/relationships/betaGroups`).
5. If any group is **external**, submits the build for *beta* app review
   (`POST /v1/betaAppReviewSubmissions`), unless it already was. External
   testers get it after Apple approves.

The driver refuses every App Store Connect call that is not on its allowlist,
so it cannot submit for App Store review or edit an App Store version.

Before the first external group:

- Fill in App Store Connect → TestFlight → Test Information (beta app
  description, feedback email, review contact).
- The app has no `ITSAppUsesNonExemptEncryption` in its Info.plist, so each
  build needs the export-compliance answer in App Store Connect. Until it has
  one, beta review cannot start (the job warns).
- The API key needs the App Manager (or Admin) role to manage beta groups and
  submit for beta review. Developer is enough only for the upload.

The `testflight` job timeout is 180 minutes, to fit the processing wait.

### Promotion (`promote.yml`)

Actions → Promote → Run workflow, **from `main` or `dev`**:

| Input | Effect |
|---|---|
| `tag` | the released tag, e.g. `v0.3.1b36` |
| `play_from_track` / `play_to_track` | put that tag's `versionCode` from `internal` or `alpha` onto a later track (`alpha`, `beta`). `none` (default) leaves Play alone. The source track keeps its release |
| `testflight_groups` | add that tag's TestFlight build to these groups (waits up to 10 minutes for processing). Empty leaves TestFlight alone |

```sh
gh workflow run promote.yml -R "$R" --ref dev -f tag=v0.3.1b36 -f play_from_track=internal -f play_to_track=alpha
gh workflow run promote.yml -R "$R" --ref dev -f tag=v0.3.1b36 -f testflight_groups="Launch Crew"
```

It is guarded like the release: `release-guard` (protected ref, tag on `main`
or `dev`), and its store jobs run in the `release` environment. It builds and
signs nothing, and needs only `PLAY_SERVICE_ACCOUNT_JSON_B64` or the
`APPLE_NOTARY_KEY_*` secrets. Promotion only goes up
(internal → alpha → beta). Play production and App Store review stay manual,
in the consoles.

## 3. Cut the release

```sh
git checkout main && git pull
git tag -a v0.3.1b36 -m "Version 0.3.1 Build 36"
git push origin v0.3.1b36
```

- The tag must be on `main` or `dev`, and only an admin can push it (tag
  ruleset).
- To re-run, or to release a tag without macOS, use Actions → Release → Run
  workflow **from `main` or `dev`**, with `tag` set to e.g. `v0.3.1b36`, "skip
  macOS" as needed and **"dry run" unticked**. Or:
  `gh workflow run release.yml -R "$R" --ref main -f tag=v0.3.1b36 -f skip_macos=true -f dry_run=false`.
  Add `-f play_track=alpha` and/or `-f testflight_groups="Launch Crew"` to
  widen testing for that run (see
  [Testing tracks and groups](#testing-tracks-and-groups)).
- A manual run is a **dry run by default**:
  - it builds and signs: Android, with the apksigner check against
    `ANDROID_EXPECTED_CERT_SHA256`, macOS unless skipped, and the TestFlight
    IPA and Play AAB, which it also verifies (signer, version, iOS SDK and
    deployment target, 16 KB page alignment);
  - it keeps the signed assets as the run's `release-<target>` artifacts for
    7 days;
  - it does not create or edit a GitHub Release, and does not upload to
    TestFlight or Play (the track and group inputs are ignored);
  - it builds the **head of the branch it was started from** (`main` or `dev`),
    so the tag does not have to exist yet. Pushing a tag would publish. The
    `tag` input still names the version and must match `Cargo.toml` and
    `Dioxus.toml`; the guard still requires a protected branch and that the
    commit is on `main` or `dev`.

  Use it to prove signing:
  `gh workflow run release.yml -R "$R" --ref dev -f tag=v0.3.1b36 -f skip_macos=true`.
  A tag push always publishes.
- A new release is created as a draft, every asset is uploaded, and only then
  is it published. Re-running for an existing release updates the title (and
  the notes, if the notes file exists) and replaces the assets with
  `--clobber`.

## 4. Check the APK certificate

```sh
gh release download v0.3.1b36 -R "$R" -p SEDS.GS.apk -D /tmp/apk
"$ANDROID_HOME"/build-tools/36.0.0/apksigner verify --print-certs /tmp/apk/SEDS.GS.apk
# certificate of the keystore, to compare:
keytool -list -v -keystore ~/keys/groundstation-upload.jks -alias upload | grep SHA256
```

`keytool -printcert -jarfile` only reads v1 (JAR) signatures. Our APKs are
v2/v3 only (minSdk 24), so it reports "Not a signed jar file"; use apksigner.

### Previous release (v0.3.1b35) certificate

`SEDS.GS.apk` of v0.3.1b35, read from its APK Signature Scheme v2 and v3
blocks:

- DN: `CN=Android Debug, O=Android, C=US`, serial 1, valid 2026-03-12 to 2056-03-04
- SHA-256: `41:BE:92:37:28:08:D8:9E:C0:01:3D:89:B5:2E:20:3D:8D:5A:A6:FD:0A:A7:F8:40:38:39:29:BC:D7:87:8F:0E`
- SHA-1: `2D:00:C6:60:5A:80:8E:F6:06:7E:F5:11:62:63:58:F7:22:DF:4B:3C`

**b35 was signed with a debug key, not with `groundstation-upload.jks`.** It
is the Android debug keystore of the machine that built it
(`~/.android/debug.keystore` on the Mac). bundletool signs the universal APK
with that keystore when it is given no key.

Android only installs an update signed by the same certificate. So the first
release signed with the upload key cannot be installed over b35: phones must
uninstall b35 first, which loses the app's local data. Choose one:

- **Production upload key (recommended going forward).** Use
  `groundstation-upload.jks` for the four secrets. Each phone uninstalls b35
  once. Pin the upload certificate's SHA-256 in `ANDROID_EXPECTED_CERT_SHA256`.
- **Keep update continuity with b35.** Put the Mac's `~/.android/debug.keystore`
  in the secrets instead (alias `androiddebugkey`, store and key password
  `android`). Set `ANDROID_EXPECTED_CERT_SHA256` to the b35 SHA-256 above.
  This keeps a publicly known password on the distribution key.

After the first production-signed release, record its certificate here and in
`ANDROID_EXPECTED_CERT_SHA256`. Every later release must match it.
