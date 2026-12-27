"""The app never launches or relaunches itself (docs/proximity-lock.md,
"In the background"; docs/watch-companion.md, "When the watch wakes the
phone app").

Background work runs only while the app runs (backgrounded, not closed).
Once the user closes it (swipes it away), nothing may start it again: no
significant-change, region, visit or CLMonitor location monitoring, no
BGTaskScheduler or background fetch, no remote or VoIP push, no Live
Activity push token, no geofence or boot receiver, no alarm or job, no
sticky service. The one exception is the watch asking on demand for data
or a sync only the phone has (the user opened the watch app without fresh
data, edited a setting, changed search sharing): that may launch the phone
app in the background, but such a launch only syncs and never starts
background location (it waits for the user to open the app). Heartbeats and
reports from the watch never launch it. These are static checks: no SDK,
device or Apple tool is used.
"""
import plistlib
import re
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ANDROID = "{http://schemas.android.com/apk/res/android}"

# APIs that start a closed iOS app (or keep a registration that does).
IOS_RELAUNCH_APIS = [
    "startMonitoringSignificantLocationChanges",
    "startMonitoringForRegion",
    "startMonitoring(for",
    "startMonitoringVisits",
    "CLCircularRegion",
    "CLBeaconRegion",
    "CLMonitor",
    "CLBackgroundActivitySession",
    "BGTaskScheduler",
    "BGAppRefreshTask",
    "BGProcessingTask",
    "setMinimumBackgroundFetchInterval",
    "performFetchWithCompletionHandler",
    "registerForRemoteNotifications",
    "didReceiveRemoteNotification",
    "PKPushRegistry",
    "pushType: .token",
    "pushToStartToken",
    "requestSceneSessionActivation",
]

# The background modes the iPhone app declares: standard location updates
# while the user takes part in the proximity lock or shares a recovery
# search track, and audio while the user is in a voice chat call (added
# 2026-12 by request: a call keeps its microphone and rejoins after a drop
# with the app in the background; it ends with Leave voice, a kick or a
# disable, and nothing starts it but a Join the user pressed). The audio
# mode only keeps a running app running while it records; it never launches
# or relaunches the app. Never fetch, processing, remote-notification or
# voip (VoIP push relaunches a closed app).
IOS_BACKGROUND_MODES = ["location", "audio"]


def phone_apple_sources():
    """iPhone-side native code: the shims and the Live Activity."""
    files = list((ROOT / "assets").glob("*.m"))
    files += list((ROOT / "liveactivity/apple").rglob("*.swift"))
    files += [ROOT / "scripts/patch_plist.sh"]
    return files


class IOSNeverRelaunches(unittest.TestCase):
    def test_no_relaunch_api_in_phone_code(self):
        for path in phone_apple_sources():
            text = path.read_text(encoding="utf-8")
            for api in IOS_RELAUNCH_APIS:
                self.assertNotIn(api, text, f"{path.relative_to(ROOT)} uses {api}")

    def test_no_relaunch_api_in_rust(self):
        for path in (ROOT / "src").rglob("*.rs"):
            text = path.read_text(encoding="utf-8")
            for api in ["startMonitoringSignificantLocationChanges", "startMonitoringForRegion",
                        "BGTaskScheduler", "registerForRemoteNotifications"]:
                self.assertNotIn(api, text, f"{path.relative_to(ROOT)} uses {api}")

    def test_patch_plist_declares_only_location_and_audio(self):
        script = (ROOT / "scripts/patch_plist.sh").read_text(encoding="utf-8")
        added = re.findall(r"Add :UIBackgroundModes:\$bg_idx string (\w+)", script)
        self.assertEqual(added, IOS_BACKGROUND_MODES)
        for key in ["BGTaskSchedulerPermittedIdentifiers", "aps-environment", "remote-notification",
                    "NSSupportsLiveActivitiesFrequentUpdates"]:
            self.assertNotIn(key, script)

    def test_shared_apple_plist_declares_only_location_and_audio(self):
        with (ROOT / "platform/macos/Info.plist").open("rb") as f:
            info = plistlib.load(f)
        self.assertEqual(info.get("UIBackgroundModes"), IOS_BACKGROUND_MODES)
        self.assertNotIn("BGTaskSchedulerPermittedIdentifiers", info)

    def test_entitlements_have_no_push(self):
        for path in [ROOT / "platform/macos/entitlements.plist", *ROOT.glob("liveactivity/apple/**/*.entitlements")]:
            if path.exists():
                with path.open("rb") as f:
                    ents = plistlib.load(f)
                self.assertNotIn("aps-environment", ents, path)
                self.assertNotIn("com.apple.developer.pushkit.unrestricted-voip", ents, path)

    def test_live_activity_is_updated_locally(self):
        bridge = (ROOT / "liveactivity/apple/Kit/LiveActivityBridge.swift").read_text(encoding="utf-8")
        self.assertIn("pushType: nil", bridge)

    def test_launch_cancels_triggers_older_builds_registered(self):
        """Builds before 2026-12 registered significant-change and region
        monitoring; iOS keeps those across launches. Every launch cancels
        them, with stop calls only."""
        shim = (ROOT / "assets/ProximityShim.m").read_text(encoding="utf-8")
        self.assertIn("+ (void)load", shim)
        self.assertIn("UIApplicationDidFinishLaunchingNotification", shim)
        cancel = shim[shim.index("- (void)cancelRelaunchTriggers"):shim.index("+ (void)load")]
        for call in ["stopMonitoringSignificantLocationChanges", "stopMonitoringVisits",
                     "stopMonitoringForRegion:region"]:
            self.assertIn(call, cancel)
        self.assertIn("m.monitoredRegions", cancel)

    def test_background_location_keeps_running_only_while_started(self):
        shim = (ROOT / "assets/ProximityShim.m").read_text(encoding="utf-8")
        start = shim[shim.index("- (void)startAtLat:"):shim.index("// Coarse and sparse")]
        for line in ["m.allowsBackgroundLocationUpdates = YES;",
                     "m.pausesLocationUpdatesAutomatically = NO;",
                     "m.showsBackgroundLocationIndicator = YES;",
                     "[m startUpdatingLocation];"]:
            self.assertIn(line, start)
        stop = shim[shim.index("- (void)stop {"):shim.index("- (void)cancelRelaunchTriggers")]
        self.assertIn("[self.mgr stopUpdatingLocation];", stop)
        self.assertIn("self.mgr.allowsBackgroundLocationUpdates = NO;", stop)

    def test_nothing_brings_the_app_forward_by_itself(self):
        """openURL only for the user's "Open Settings" button."""
        for path in (ROOT / "assets").glob("*.m"):
            text = path.read_text(encoding="utf-8")
            for match in re.finditer(r"openURL:", text):
                before = text[max(0, match.start() - 300):match.start()]
                self.assertIn("UIApplicationOpenSettingsURLString", before, path.name)


class WatchWakesThePhoneAppOnlyOnDemand(unittest.TestCase):
    """On watchOS `sendMessage` launches a closed iPhone app; isReachable
    only says the phone is in range."""

    def setUp(self):
        self.link = (ROOT / "watch/apple/GS26Watch/PhoneLink.swift").read_text(encoding="utf-8")

    def test_every_watch_send_message_is_gated_on_the_phone_heard_live(self):
        sources = list((ROOT / "watch/apple/GS26Watch").glob("*.swift"))
        for path in sources:
            text = path.read_text(encoding="utf-8")
            for match in re.finditer(r"\.sendMessage\(", text):
                self.assertEqual(path.name, "PhoneLink.swift", "watch → phone messages go through PhoneLink")
                before = text[max(0, match.start() - 500):match.start()]
                self.assertTrue("phoneDelivery(" in before, f"ungated sendMessage near offset {match.start()}")
                self.assertTrue("== .live" in before or "case .live:" in before)

    def test_policy_and_heard_live_marker(self):
        core = (ROOT / "watch/apple/WatchCore/Sources/WatchCore/PhoneWake.swift").read_text(encoding="utf-8")
        self.assertIn("public func phoneDelivery(queueable: Bool, demand: Bool, reachable: Bool, "
                      "heardLiveAgeMs: Int64?)", core)
        self.assertIn("public let phoneHeardLiveWindowMs: Int64 = 10_000", core)
        self.assertIn("public let phoneDemandHelloMinIntervalMs: Int64 = 60_000", core)
        self.assertIn("self.notePhoneHeardLive()", self.link)
        self.assertIn("session.transferUserInfo(payload)", self.link)
        # No unconditional reachability-gated live send left.
        self.assertNotIn("} else if session.isReachable {", self.link)

    def test_only_user_actions_are_demand(self):
        send = self.link[self.link.index("private func send(_ message: WatchMessage, demand"):]
        send = send[:send.index("private func phoneHeardLiveAgeMs")]
        self.assertIn("case .settings, .searchShare: demand = true", send)
        self.assertIn("default: demand = explicitDemand", send)
        # The activity heartbeat and the voice relay never launch the phone app.
        self.assertIn("send(.activity(foreground: linkAlive, page: currentPage, app: Self.appInfo))", self.link)
        self.assertIn("phoneDelivery(queueable: false, demand: false,", self.link)
        self.assertEqual(self.link.count("demand: true"), 1, "only the snapshot request on open")
        opened = self.link[self.link.index("private func requestSnapshotOnOpen()"):]
        opened = opened[:opened.index("private var lastDemandHelloMs")]
        self.assertIn("guard presence == .active", opened)
        self.assertIn("phoneDemandHelloMinIntervalMs", opened)
        self.assertIn("age <= phoneFreshMs(power)", opened)

    def test_a_launch_by_the_watch_starts_no_location(self):
        shim = (ROOT / "assets/ProximityShim.m").read_text(encoding="utf-8")
        start = shim[shim.index("- (void)startAtLat:"):shim.index("// Coarse and sparse")]
        self.assertLess(start.index("if (!atomic_load(&g_opened))"), start.index("[m startUpdatingLocation]"))
        self.assertIn("self.pendingStart = YES;", start)
        load = shim[shim.index("+ (void)load"):]
        self.assertIn("UIApplicationDidBecomeActiveNotification", load)
        self.assertIn("atomic_store(&g_opened, 1);", load)
        search = (ROOT / "assets/SearchTrackShim.m").read_text(encoding="utf-8")
        self.assertNotIn("startMonitoring", search)
        start = search[search.index("- (void)start {"):search.index("- (void)stop {")]
        self.assertLess(start.index("if (!atomic_load(&g_search_opened))"), start.index("[m startUpdatingLocation]"))
        self.assertIn("UIApplicationDidBecomeActiveNotification", search)

    def test_the_phone_opens_the_live_exchange(self):
        publisher = (ROOT / "src/telemetry_dashboard/watch_companion/publisher.rs").read_text(encoding="utf-8")
        self.assertEqual(publisher.count("rate.note_link(now, link.reachable);"), 2)

    def test_the_live_exchange_survives_a_dropped_heartbeat(self):
        # iOS: the phone stays live while the watch app is reachable and has
        # not said it is in the background, not only 30 s after a heartbeat
        # the watch may drop (docs "When the watch wakes the phone app").
        publisher = (ROOT / "src/telemetry_dashboard/watch_companion/publisher.rs").read_text(encoding="utf-8")
        self.assertIn('const LIVE_WHILE_REACHABLE: bool = cfg!(target_os = "ios");', publisher)
        active = publisher[publisher.index("fn active(&self, now: f64"):]
        active = active[:active.index("fn new(force: bool)")]
        self.assertIn("(now < self.active_until || (self.live_while_reachable && !self.watch_background))", active)
        self.assertIn("self.watch_background = !foreground;", publisher)
        self.assertEqual(publisher.count("let mut rate = Rate::new(true);"), 2)
        # The watch, on screen without fresh data, asks again once a minute.
        timer = self.link[self.link.index("activityTimer = Timer.scheduledTimer"):]
        timer = timer[:timer.index("\n            }")]
        self.assertIn("self?.requestSnapshotOnOpen()", timer)


class VoiceInTheBackgroundOnlyDuringACall(unittest.TestCase):
    """Background voice runs only while the user is in a call they joined."""

    def test_android_microphone_service_is_started_only_by_the_call(self):
        manifest = ET.parse(ROOT / "platform/android/AndroidManifest.xml").getroot()
        names = {e.get(ANDROID + "name") for e in manifest.findall("uses-permission")}
        self.assertIn("android.permission.FOREGROUND_SERVICE_MICROPHONE", names)
        service = next(s for s in manifest.find("application").findall("service")
                       if s.get(ANDROID + "name") == "com.ubseds.gs26.VoiceCallService")
        self.assertEqual(service.get(ANDROID + "foregroundServiceType"), "microphone")
        kotlin = ROOT / "platform/android/kotlin/com/ubseds/gs26"
        source = (kotlin / "VoiceCallService.kt").read_text(encoding="utf-8")
        self.assertIn("ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE", source)
        self.assertIn(".setOngoing(true)", source)
        started = [p.name for p in (ROOT / "platform/android/kotlin").rglob("*.kt")
                   if "VoiceCallService::class.java" in p.read_text(encoding="utf-8")]
        self.assertEqual(started, ["VoiceCallBridge.kt"])
        rust = (ROOT / "src/native_voice_call.rs").read_text(encoding="utf-8")
        self.assertIn('const CLASS: &str = "com.ubseds.gs26.VoiceCallBridge";', rust)

    def test_a_stop_never_reaches_a_service_before_it_is_in_the_foreground(self):
        kotlin = ROOT / "platform/android/kotlin/com/ubseds/gs26"
        bridge = (kotlin / "VoiceCallBridge.kt").read_text(encoding="utf-8")
        stop = bridge[bridge.index("fun stop("):]
        # Stopping a service that has not called startForeground crashes the
        # app: a starting one stops itself once in the foreground instead.
        self.assertLess(stop.index("if (VoiceCallService.instance == null) return"),
                        stop.index("stopService("))
        service = (kotlin / "VoiceCallService.kt").read_text(encoding="utf-8")
        command = service[service.index("fun onStartCommand("):service.index("fun onTaskRemoved(")]
        self.assertLess(command.index("startForeground(NOTIFICATION_ID"), command.index("if (!wanted)"))
        # Refused: on Android 8-11 it still reaches the foreground before it stops.
        refused = command[command.index("catch (t: Throwable)"):]
        self.assertIn("Build.VERSION.SDK_INT < Build.VERSION_CODES.S", refused)
        self.assertLess(refused.index("startForeground(NOTIFICATION_ID"), refused.index("stopSelf()"))
        # Ordered: one worker thread, no thread per request.
        rust = (ROOT / "src/native_voice_call.rs").read_text(encoding="utf-8")
        code = rust.split("#[cfg(test)]\nmod tests")[0]
        self.assertEqual(code.count("std::thread::Builder::new()"), 1)
        self.assertIn("while let Ok(request) = rx.recv()", code)

    def test_the_page_reports_the_call_and_ends_it_on_leave_kick_and_disable(self):
        voice = (ROOT / "station_ui/scripts/voice.js").read_text(encoding="utf-8")
        self.assertIn("type:'gs26-voice-call',active", voice)
        self.assertIn("const active=!!intent&&callJoined&&!callDisabled;", voice)
        self.assertIn("if(m.code==='disabled')setCallDisabled(true);", voice)

    def test_the_camera_stays_foreground_only(self):
        media = (ROOT / "station_ui/pages/media.html").read_text(encoding="utf-8")
        self.assertNotIn("gs26-voice-call", media)
        rust = (ROOT / "src/native_voice_call.rs").read_text(encoding="utf-8")
        self.assertNotIn("camera", rust.split("//! The camera stays foreground-only.")[1].split("#[cfg(test)]")[0].lower())


class AndroidNeverRestarts(unittest.TestCase):
    def setUp(self):
        self.manifest = ET.parse(ROOT / "platform/android/AndroidManifest.xml").getroot()
        self.app = self.manifest.find("application")
        self.kotlin = {p.name: p.read_text(encoding="utf-8")
                       for p in (ROOT / "platform/android/kotlin").rglob("*.kt")}

    def test_no_receivers_or_boot_permission(self):
        self.assertEqual(self.app.findall("receiver"), [])
        names = {e.get(ANDROID + "name") for e in self.manifest.findall("uses-permission")}
        for permission in ["android.permission.RECEIVE_BOOT_COMPLETED", "android.permission.SCHEDULE_EXACT_ALARM",
                           "android.permission.USE_EXACT_ALARM", "android.permission.SYSTEM_ALERT_WINDOW",
                           "android.permission.USE_FULL_SCREEN_INTENT"]:
            self.assertNotIn(permission, names)

    def test_services_stop_with_the_task(self):
        services = {s.get(ANDROID + "name"): s for s in self.app.findall("service")}
        self.assertEqual(set(services), {
            "com.ubseds.gs26.WatchLinkService",
            "com.ubseds.gs26.ProximityService",
            "com.ubseds.gs26.SearchTrackService",
            "com.ubseds.gs26.VoiceCallService",
        }, "no WearableListenerService or other entry point the system could start")
        for name, service in services.items():
            self.assertEqual(service.get(ANDROID + "stopWithTask"), "true", name)
            self.assertEqual(service.get(ANDROID + "exported"), "false", name)
            self.assertIsNone(service.find("intent-filter"), name)
            source = self.kotlin[name.rsplit(".", 1)[1] + ".kt"]
            removed = source[source.index("override fun onTaskRemoved"):]
            self.assertIn("stopSelf()", removed[:removed.index("\n    }")], name)

    def test_no_sticky_service_alarm_job_or_geofence(self):
        for name, text in self.kotlin.items():
            for api in ["START_STICKY", "START_REDELIVER_INTENT", "AlarmManager", "WorkManager",
                        "JobScheduler", "Geofenc", "BOOT_COMPLETED", "setExactAndAllowWhileIdle"]:
                self.assertNotIn(api, text, f"{name} uses {api}")


if __name__ == "__main__":
    unittest.main()
