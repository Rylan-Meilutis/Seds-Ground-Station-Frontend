#!/usr/bin/env bash
set -euo pipefail

# scripts/patch_plist.sh
#
# iOS .app bundle post-processing (METADATA + SCENE CONFIGURATION):
#  - Copies Assets.car into the bundle (asset catalog icons)
#  - (Optionally) removes loose AppIcon*.png so Transporter doesn't get confused
#  - Patches Info.plist (display name, icon name, privacy strings)
#  - Adds required Xcode/SDK metadata keys commonly required by Transporter validation
#
# IMPORTANT:
#  - This script does NOT embed provisioning profiles
#  - This script does NOT extract entitlements
#  - This script does NOT codesign

debug=false

APP_NAME="UBSEDS GS"
ALT_APP_NAME="SEDS GS"
LEGACY_APP_NAME="GroundstationFrontend"
APP_DIR="${APP_DIR:-./dist/${APP_NAME}.app}"
PLIST="${APP_DIR}/Info.plist"
IOS_BUNDLE_PLATFORM="${GS26_IOS_BUNDLE_PLATFORM:-iphoneos}"
case "$IOS_BUNDLE_PLATFORM" in
  iphoneos) SUPPORTED_PLATFORM="iPhoneOS" ;;
  iphonesimulator) SUPPORTED_PLATFORM="iPhoneSimulator" ;;
  *) printf '[ERROR] Unsupported iOS bundle platform: %s\n' "$IOS_BUNDLE_PLATFORM" >&2; exit 1 ;;
esac
VERSION_INPUT="${1:-${APP_VERSION:-}}"
BUILD_INPUT="${2:-${APP_BUILD:-}}"

ICON_SRC_DIR="./assets"
ASSETS_CAR_SRC="${ICON_SRC_DIR}/Assets.car"

PB="/usr/libexec/PlistBuddy"

# If true, delete loose AppIcon*.png after copying Assets.car
# Recommended when you want Transporter to rely on the asset catalog only.
REMOVE_LOOSE_ICONS=true

if [[ "$debug" == true ]]; then
  exec 3>&1 4>&2
else
  exec 3>/dev/null 4>/dev/null
fi

log() { printf "[%s] %s\n" "$(date '+%H:%M:%S')" "$*" >&3; }
die() { printf "[ERROR] %s\n" "$*" >&2; exit 1; }

# shellcheck disable=SC2154
trap 'rc=$?; printf "\n[FAIL] line=%s rc=%s cmd: %s\n" "$LINENO" "$rc" "$BASH_COMMAND" >&2; exit $rc' ERR

[[ -x "$PB" ]] || die "PlistBuddy not found/executable at: $PB"

# Handle alternate/legacy bundle names if build produced a different folder name
if [[ ! -d "$APP_DIR" && -d "./dist/${ALT_APP_NAME}.app" ]]; then
  log "Renaming app bundle to ${APP_NAME}.app"
  mv "./dist/${ALT_APP_NAME}.app" "./dist/${APP_NAME}.app"
  APP_DIR="./dist/${APP_NAME}.app"
  PLIST="${APP_DIR}/Info.plist"
fi

if [[ ! -d "$APP_DIR" && -d "./dist/${LEGACY_APP_NAME}.app" ]]; then
  log "Renaming app bundle to ${APP_NAME}.app"
  mv "./dist/${LEGACY_APP_NAME}.app" "$APP_DIR"
fi

[[ -d "$APP_DIR" ]] || die "App bundle directory not found: $APP_DIR"
[[ -f "$PLIST" ]] || die "Info.plist not found: $PLIST"
[[ -d "$ICON_SRC_DIR" ]] || die "Missing icon source dir: $ICON_SRC_DIR"

pb() {
  local cmd="$1"
  log "PlistBuddy: $cmd"
  "$PB" -c "$cmd" "$PLIST" 1>&3 2>&4
}

pb_try() {
  local cmd="$1"
  log "PlistBuddy (try): $cmd"
  "$PB" -c "$cmd" "$PLIST" 1>&3 2>&4 || return 1
}

plist_has() {
  local key="$1"
  "$PB" -c "Print :$key" "$PLIST" >/dev/null 2>&1
}

ensure_dict() {
  local key="$1"
  if ! plist_has "$key"; then
    pb "Add :$key dict"
  fi
}

ensure_array() {
  local key="$1"
  if ! plist_has "$key"; then
    pb "Add :$key array"
  fi
}

# PlistBuddy "Set :Key value" expects unquoted scalars.
# We keep everything as a single-line token.
set_string() {
  local key="$1"
  local value="$2"

  local safe="$value"
  safe="${safe//$'\n'/ }"
  safe="${safe//\"/\\\"}"

  if plist_has "$key"; then
    pb "Set :$key $safe"
  else
    pb "Add :$key string $safe"
  fi
}

set_bool() {
  local key="$1"
  local value="$2" # true|false
  if plist_has "$key"; then
    pb "Set :$key $value"
  else
    pb "Add :$key bool $value"
  fi
}

set_int() {
  local key="$1"
  local value="$2"
  if plist_has "$key"; then
    pb "Set :$key $value"
  else
    pb "Add :$key integer $value"
  fi
}

# Only set if missing (so we don't stomp values injected elsewhere)
set_string_if_missing() {
  local key="$1"
  local value="$2"
  if ! plist_has "$key"; then
    set_string "$key" "$value"
  else
    log "Key already present (skip): :$key"
  fi
}

set_bool_if_missing() {
  local key="$1"
  local value="$2"
  if ! plist_has "$key"; then
    set_bool "$key" "$value"
  else
    log "Key already present (skip): :$key"
  fi
}

set_int_if_missing() {
  local key="$1"
  local value="$2"
  if ! plist_has "$key"; then
    set_int "$key" "$value"
  else
    log "Key already present (skip): :$key"
  fi
}

get_string() {
  local key="$1"
  "$PB" -c "Print :$key" "$PLIST" 2>/dev/null | tr -d '\r' || true
}

array_add_unique() {
  local array_key="$1"
  local value="$2"

  ensure_array "$array_key"

  if "$PB" -c "Print :$array_key" "$PLIST" 2>/dev/null | grep -Fxq "$value"; then
    log "Array already contains '$value' -> :$array_key"
    return 0
  fi

  local idx=0
  while "$PB" -c "Print :$array_key:$idx" "$PLIST" >/dev/null 2>&1; do
    idx=$((idx + 1))
  done

  log "Appending '$value' to :$array_key at index $idx"
  pb "Add :$array_key:$idx string $value"
}

dump_plist_sections() {
  [[ "$debug" == true ]] || return 0
  pb_try "Print :CFBundleIdentifier" || true
  pb_try "Print :CFBundleVersion" || true
  pb_try "Print :CFBundleShortVersionString" || true
  pb_try "Print :MinimumOSVersion" || true
  pb_try "Print :DTPlatformName" || true
  pb_try "Print :DTSDKName" || true
  pb_try "Print :CFBundleIcons" || true
  pb_try "Print :CFBundleIcons~ipad" || true
  pb_try "Print :CFBundleIconFiles" || true
  pb_try "Print :CFBundleIconFile" || true
}

# -----------------------------------------------------------------------------
# 1) Copy asset catalog (Assets.car)
# -----------------------------------------------------------------------------
[[ -f "$ASSETS_CAR_SRC" ]] || die "Missing Assets.car at: $ASSETS_CAR_SRC"
log "Copying Assets.car from $ASSETS_CAR_SRC into bundle"
cp -f "$ASSETS_CAR_SRC" "$APP_DIR/Assets.car"

# Optional: remove loose icons so Transporter uses the asset catalog
if [[ "$REMOVE_LOOSE_ICONS" == true ]]; then
  log "Removing loose AppIcon*.png from bundle (asset catalog only)"
  rm -f "$APP_DIR"/AppIcon*.png 2>/dev/null || true
fi

# -----------------------------------------------------------------------------
# 2) Patch Info.plist
# -----------------------------------------------------------------------------
dump_plist_sections

# Human-facing names
set_string "CFBundleDisplayName" "SEDS GS"
set_string "CFBundleName" "SEDS GroundStation"

# Versioning (optional)
if [[ -n "$VERSION_INPUT" ]]; then
  set_string "CFBundleShortVersionString" "$VERSION_INPUT"
else
  log "No version provided; skipping CFBundleShortVersionString"
fi
if [[ -n "$BUILD_INPUT" ]]; then
  set_string "CFBundleVersion" "$BUILD_INPUT"
elif [[ -n "$VERSION_INPUT" ]]; then
  set_string "CFBundleVersion" "$VERSION_INPUT"
fi

# Asset-catalog icons:
# With Assets.car, do NOT use CFBundleIconFiles / CFBundleIconFile.
# Instead, set the icon *name* to match the AppIcon set inside the asset catalog.
ensure_dict "CFBundleIcons"
ensure_dict "CFBundleIcons:CFBundlePrimaryIcon"
set_string "CFBundleIcons:CFBundlePrimaryIcon:CFBundleIconName" "AppIcon"

ensure_dict "CFBundleIcons~ipad"
ensure_dict "CFBundleIcons~ipad:CFBundlePrimaryIcon"
set_string "CFBundleIcons~ipad:CFBundlePrimaryIcon:CFBundleIconName" "AppIcon"

# iPad multitasking requires a launch screen.
# Since MinimumOSVersion >= 15, use UILaunchScreen dictionary (no storyboard file needed).
ensure_dict "UILaunchScreen"
# UIColorName is a colour *asset name* in Assets.car: LaunchBackground, #020617,
# from assets/Assets.xcassets (docs/startup-screen.md). Any other key or a name
# the catalog does not hold gives a white launch screen in light mode, and so
# can a storyboard name without a storyboard in the bundle.
"$PB" -c "Delete :UILaunchStoryboardName" "$PLIST" >/dev/null 2>&1 || true
"$PB" -c "Delete :UILaunchScreen:UILaunchScreenBackgroundColor" "$PLIST" >/dev/null 2>&1 || true
"$PB" -c "Delete :UILaunchScreen:UILaunchScreenRequiresPersistentWiFi" "$PLIST" >/dev/null 2>&1 || true
set_string "UILaunchScreen:UIColorName" "LaunchBackground"


# Clean up loose-icon keys if they exist (avoid validator ambiguity)
if plist_has "CFBundleIconFiles"; then
  pb "Delete :CFBundleIconFiles"
fi
if plist_has "CFBundleIconFile"; then
  pb "Delete :CFBundleIconFile"
fi
# Some builds may have added this under CFBundleIcons primary icon
if plist_has "CFBundleIcons:CFBundlePrimaryIcon:CFBundleIconFiles"; then
  pb "Delete :CFBundleIcons:CFBundlePrimaryIcon:CFBundleIconFiles"
fi
if plist_has "CFBundleIcons~ipad:CFBundlePrimaryIcon:CFBundleIconFiles"; then
  pb "Delete :CFBundleIcons~ipad:CFBundlePrimaryIcon:CFBundleIconFiles"
fi

# Use the actual scene delegate registered by vendored Tao. iOS 27 requires
# scene lifecycle adoption for apps linked with the current SDK; a manifest
# without a working delegate/window association is insufficient.
ensure_dict "UIApplicationSceneManifest"
set_bool "UIApplicationSceneManifest:UIApplicationSupportsMultipleScenes" "false"
ensure_dict "UIApplicationSceneManifest:UISceneConfigurations"
SCENE_CONFIG="UIApplicationSceneManifest:UISceneConfigurations:UIWindowSceneSessionRoleApplication"
if plist_has "$SCENE_CONFIG"; then pb "Delete :$SCENE_CONFIG"; fi
ensure_array "$SCENE_CONFIG"
pb "Add :$SCENE_CONFIG:0 dict"
set_string "$SCENE_CONFIG:0:UISceneConfigurationName" "Default Configuration"
set_string "$SCENE_CONFIG:0:UISceneClassName" "UIWindowScene"
set_string "$SCENE_CONFIG:0:UISceneDelegateClassName" "TaoSceneDelegate"

# Replay bundles opened from Files, AirDrop and share sheets
# (docs/replay-bundle.md, "Opening files from other apps"). The app exports
# the .gsreplay type and views it; vendored Tao starts security-scoped access
# for the delivered file URL (LSSupportsOpeningDocumentsInPlace, below).
# Rebuilt on every run so the declarations stay exactly these.
GSREPLAY_UTI="com.ubseds.gsreplay"
if plist_has "UTExportedTypeDeclarations"; then pb "Delete :UTExportedTypeDeclarations"; fi
pb "Add :UTExportedTypeDeclarations array"
pb "Add :UTExportedTypeDeclarations:0 dict"
set_string "UTExportedTypeDeclarations:0:UTTypeIdentifier" "$GSREPLAY_UTI"
set_string "UTExportedTypeDeclarations:0:UTTypeDescription" "Ground Station replay"
pb "Add :UTExportedTypeDeclarations:0:UTTypeConformsTo array"
pb "Add :UTExportedTypeDeclarations:0:UTTypeConformsTo:0 string public.zip-archive"
pb "Add :UTExportedTypeDeclarations:0:UTTypeConformsTo:1 string public.data"
pb "Add :UTExportedTypeDeclarations:0:UTTypeTagSpecification dict"
pb "Add :UTExportedTypeDeclarations:0:UTTypeTagSpecification:public.filename-extension array"
pb "Add :UTExportedTypeDeclarations:0:UTTypeTagSpecification:public.filename-extension:0 string gsreplay"
pb "Add :UTExportedTypeDeclarations:0:UTTypeTagSpecification:public.mime-type array"
pb "Add :UTExportedTypeDeclarations:0:UTTypeTagSpecification:public.mime-type:0 string application/vnd.seds.gsreplay+zip"
if plist_has "CFBundleDocumentTypes"; then pb "Delete :CFBundleDocumentTypes"; fi
pb "Add :CFBundleDocumentTypes array"
pb "Add :CFBundleDocumentTypes:0 dict"
set_string "CFBundleDocumentTypes:0:CFBundleTypeName" "Ground Station replay"
set_string "CFBundleDocumentTypes:0:CFBundleTypeRole" "Viewer"
set_string "CFBundleDocumentTypes:0:LSHandlerRank" "Owner"
pb "Add :CFBundleDocumentTypes:0:LSItemContentTypes array"
pb "Add :CFBundleDocumentTypes:0:LSItemContentTypes:0 string $GSREPLAY_UTI"

# Privacy strings
set_string "NSLocalNetworkUsageDescription" \
  "This app connects to devices on your local network to get data from the ground station."
set_string "NSLocationWhenInUseUsageDescription" \
  "Your location helps you locate the rocket. If the station uses its proximity lock, this phone tells the station only whether you are near the rocket; your location stays on this phone. In a recovery search, only if you choose to share your track, your track is sent to the station until you stop sharing or the search ends, also while the app is in the background."
set_string "NSLocationAlwaysAndWhenInUseUsageDescription" \
  "If the station uses its proximity lock, this phone keeps telling the station only whether you are near the rocket while the app is in the background, so arming and filling wait while people are at the pad. Your location stays on this phone. You can opt out in Settings > Proximity."
set_string "NSLocationAlwaysUsageDescription" \
  "If the station uses its proximity lock, this phone keeps telling the station only whether you are near the rocket while the app is in the background, so arming and filling wait while people are at the pad. Your location stays on this phone. You can opt out in Settings > Proximity."
set_string "NSCameraUsageDescription" \
  "Share your camera as a Ground Station stream when you choose Start sharing."
set_string "NSMicrophoneUsageDescription" \
  "Use your microphone for voice chat when you choose Join voice."
set_string "NSMotionUsageDescription" \
  "Use device orientation to help aim your antenna and orient the map."

set_bool "ITSAppUsesNonExemptEncryption" "false"

# Proximity lock (docs/proximity-lock.md): keep reporting in range / out of
# range while the app is in the background (CoreLocation background updates
# and region monitoring). Recovery search: keep recording a track the user
# chose to share while the search runs (SearchTrackShim.m, blue indicator).
# Idempotent: "location" is added once.
ensure_array "UIBackgroundModes"
bg_idx=0
bg_has=false
while bg_val="$("$PB" -c "Print :UIBackgroundModes:$bg_idx" "$PLIST" 2>/dev/null)"; do
  if [[ "$(printf '%s' "$bg_val" | tr -d '\r' | xargs)" == "location" ]]; then
    bg_has=true
  fi
  bg_idx=$((bg_idx + 1))
done
if [[ "$bg_has" != true ]]; then
  pb "Add :UIBackgroundModes:$bg_idx string location"
fi

# Voice, camera and recording pages load station documents (LAN HTTP or .local)
# in WKWebView, which App Transport Security would otherwise block.
ensure_dict "NSAppTransportSecurity"
set_bool "NSAppTransportSecurity:NSAllowsLocalNetworking" "true"
set_bool "NSAppTransportSecurity:NSAllowsArbitraryLoadsInWebContent" "true"

# -----------------------------------------------------------------------------
# 2b) Add required/expected bundle keys for iOS uploads
# -----------------------------------------------------------------------------
set_string_if_missing "CFBundlePackageType" "APPL"
set_bool_if_missing   "LSRequiresIPhoneOS" "true"
# Exposes only sandbox Documents, not Library auth/settings.
set_bool "UIFileSharingEnabled" "true"
set_bool "LSSupportsOpeningDocumentsInPlace" "true"

# Always set: App Store Connect refuses anything below 15.0 (ITMS-90068). It
# matches IOS_DEPLOYMENT_TARGET in scripts/ios_bundle.py, which the binary is
# linked for.
set_string "MinimumOSVersion" "15.0"

# -----------------------------------------------------------------------------
# 2c) Add Xcode/SDK metadata keys Transporter validates for some packages
# -----------------------------------------------------------------------------
set_string "DTPlatformName" "$IOS_BUNDLE_PLATFORM"

MIN_OS="$(get_string "MinimumOSVersion")"
SDK_VER_FALLBACK="${MIN_OS%%.*}.${MIN_OS#*.}"
if [[ "$SDK_VER_FALLBACK" == "$MIN_OS" ]]; then
  SDK_VER_FALLBACK="$MIN_OS"
fi

SDK_NAME_ENV="$IOS_BUNDLE_PLATFORM"
SDK_VER_ENV="${SDK_VERSION:-$SDK_VER_FALLBACK}"

CURRENT_SDK_NAME="$(get_string DTSDKName)"
case "$CURRENT_SDK_NAME" in
  "${SDK_NAME_ENV}"*) ;;
  iphoneos*) set_string "DTSDKName" "${SDK_NAME_ENV}${CURRENT_SDK_NAME#iphoneos}" ;;
  iphonesimulator*) set_string "DTSDKName" "${SDK_NAME_ENV}${CURRENT_SDK_NAME#iphonesimulator}" ;;
  *) set_string "DTSDKName" "${SDK_NAME_ENV}${SDK_VER_ENV}" ;;
esac
set_string_if_missing "DTPlatformVersion" "${SDK_VER_ENV}"

if [[ -n "${XCODE_VERSION_ACTUAL:-}" ]]; then
  set_string_if_missing "DTXcode" "${XCODE_VERSION_ACTUAL}"
fi
if [[ -n "${XCODE_PRODUCT_BUILD_VERSION:-}" ]]; then
  set_string_if_missing "DTXcodeBuild" "${XCODE_PRODUCT_BUILD_VERSION}"
fi

if [[ -n "${MACOSX_DEPLOYMENT_TARGET:-}" ]]; then
  set_string_if_missing "BuildMachineOSBuild" "${MACOSX_DEPLOYMENT_TARGET}"
fi

ensure_dict "UILaunchScreen"
set_string "UILaunchScreen:UIColorName" "LaunchBackground"

# Required by App Store validation for some non-Xcode bundles
# CFBundleSupportedPlatforms must match the validated device/simulator target.
if plist_has "CFBundleSupportedPlatforms"; then
  pb "Delete :CFBundleSupportedPlatforms"
fi
pb "Add :CFBundleSupportedPlatforms array"
pb "Add :CFBundleSupportedPlatforms:0 string $SUPPORTED_PLATFORM"

dump_plist_sections

# -----------------------------------------------------------------------------
# 3) Ensure we do NOT leave old signing artifacts around
# -----------------------------------------------------------------------------
rm -f "$APP_DIR/embedded.mobileprovision" 2>/dev/null || true
rm -rf "$APP_DIR/_CodeSignature" 2>/dev/null || true

log "✅ Patch complete (UNSIGNED)"
