"""Phone and Wear launchers advertise the same six OS components."""
import copy
import json
from pathlib import Path
import unittest
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
A = '{http://schemas.android.com/apk/res/android}'
RETIRED = 'com.ubseds.gs26.retired'
ENTRY = 'com.ubseds.gs26.icons.LauncherEntry'
APP_ACTIVITY = 'com.ubseds.gs26.app_activity'
PHONE = 'platform/android/AndroidManifest.xml'
WATCH = 'watch/wear/app/src/main/AndroidManifest.xml'


class LauncherIconManifestTest(unittest.TestCase):
    def test_generated_phone_activity_recovers_its_launcher_without_a_watch(self):
        import build
        generated = build._forward_opened_files(build.ANDROID_MAIN_ACTIVITY_DECLARATION)
        on_create = generated.split("override fun onCreate", 1)[1].split("private fun", 1)[0]
        start = "com.ubseds.gs26.AppIconBridge.publishCurrent(applicationContext)"
        self.assertEqual(on_create.count(start), 1)
        self.assertLess(on_create.index(start), on_create.index("if (savedInstanceState == null)"))
        self.assertNotIn("Wearable.", on_create)
        # The task starts at the real activity, so it sets the chosen Recents icon itself.
        describe = "com.ubseds.gs26.icons.LauncherIcons.describeTask(this)"
        self.assertEqual(on_create.count(describe), 1)
        self.assertLess(on_create.index(start), on_create.index(describe))

    def test_incremental_android_package_adds_missing_startup_once(self):
        import build
        hook = "        com.ubseds.gs26.AppIconBridge.publishCurrent(applicationContext)\n"
        current = build._forward_opened_files(build.ANDROID_MAIN_ACTIVITY_DECLARATION)
        previous = current.replace(hook, "").replace("keepContentClearOfSystemBars()\n",
                                                     "keepContentClearOfSystemBars()\n        // Local overlay\n", 1)
        self.assertIn("OpenedFileBridge.accept", previous)
        upgraded = build._forward_opened_files(previous)
        self.assertEqual(upgraded.count(hook), 1)
        describe = "        com.ubseds.gs26.icons.LauncherIcons.describeTask(this)\n"
        self.assertEqual(upgraded.count(describe), 1)
        # An activity that already has the startup hook but no Recents description gets it once.
        self.assertEqual(build._forward_opened_files(current.replace(describe, "")).count(describe), 1)
        self.assertIn("// Local overlay", upgraded)
        self.assertEqual(build._forward_opened_files(upgraded), upgraded)

    def test_reachable_watch_republishes_the_phone_preference_once_per_arrival(self):
        source = (ROOT / "platform/android/kotlin/com/ubseds/gs26/WatchBridge.kt").read_text()
        startup = source.split("fun start(context: Context)", 1)[1].split("@JvmStatic", 1)[0]
        self.assertNotIn("AppIconBridge.publishCurrent", startup)
        handler = source.split("override fun onCapabilityChanged(info: CapabilityInfo)", 1)[1]
        self.assertIn("val newPeer = nodes.any { it !in watchNodeIds }", handler)
        self.assertLess(handler.index("val newPeer ="), handler.index("watchNodeIds = nodes"))
        self.assertIn("if (newPeer) AppIconBridge.publishCurrent(ctx)", handler)

    def check_manifest(self, app, activity, active, retired, launches=None):
        real = next(node for node in app.findall('activity') if node.get(A+'name') == activity)
        entry = next(node for node in app.findall('activity') if node.get(A+'name') == ENTRY)
        # Aliases open the real activity through LauncherEntry in a task of its own, so a disabled
        # alias never finishes the app's task.
        self.assertEqual(entry.get(A+'taskAffinity'), '')
        self.assertEqual(entry.get(A+'theme'), '@android:style/Theme.NoDisplay')
        self.assertEqual(entry.get(A+'excludeFromRecents'), 'true')
        self.assertEqual(entry.findall('intent-filter'), [])
        self.assertEqual([n.get(A+'value') for n in entry.findall('meta-data') if n.get(A+'name') == APP_ACTIVITY],
                         [launches or activity])
        aliases = app.findall('activity-alias')
        expected = {f'com.ubseds.gs26.launcher.{choice.capitalize()}': choice for choice in (*active, *retired)}
        self.assertEqual(active[0], 'station')
        self.assertFalse(set(active).intersection(retired))
        self.assertCountEqual([alias.get(A+'name') for alias in aliases], expected.keys())
        for alias in aliases:
            choice = expected[alias.get(A+'name')]
            self.assertLess(list(app).index(entry), list(app).index(alias))
            self.assertEqual(alias.get(A+'targetActivity'), ENTRY)
            self.assertEqual(alias.get(A+'enabled'), str(choice == 'station').lower())
            self.assertEqual(alias.get(A+'exported'), 'true')
            suffix = '' if choice == 'station' or choice in retired else '_' + choice
            self.assertEqual(alias.get(A+'icon'), '@mipmap/ic_launcher' + suffix)
            self.assertEqual([n.get(A+'value') for n in alias.findall('meta-data') if n.get(A+'name') == RETIRED],
                             ['true'] if choice in retired else [])
            self.assertEqual([n.get(A+'name') for n in alias.iter('action')], ['android.intent.action.MAIN'])
            self.assertEqual([n.get(A+'name') for n in alias.iter('category')], ['android.intent.category.LAUNCHER'])
        self.assertFalse(any(n.get(A+'name') == 'android.intent.category.LAUNCHER' for n in real.iter('category')))

    def test_each_package_has_one_fresh_install_launcher_and_preserves_retired_aliases(self):
        catalog = ROOT / 'icons/app-icons.json'
        data = json.loads(catalog.read_text())
        active = [icon["id"] for icon in data["icons"]]
        retired = data["retired"]
        for manifest, activity, launches in [(PHONE, 'dev.dioxus.main.MainActivity', None),
                                             (WATCH, '.MainActivity', 'com.ubseds.gs26.wear.MainActivity')]:
            with self.subTest(manifest=manifest):
                self.check_manifest(ET.parse(ROOT / manifest).getroot().find('application'), activity, active, retired,
                                    launches)

    def test_retiring_a_synthetic_choice_requires_its_default_artwork_and_marker(self):
        manifest = ET.parse(ROOT / PHONE).getroot().find('application')
        app = ET.Element('application')
        activity = 'dev.dioxus.main.MainActivity'
        app.append(ET.Element('activity', {A+'name': activity}))
        app.append(copy.deepcopy(next(node for node in manifest.findall('activity') if node.get(A+'name') == ENTRY)))
        default = copy.deepcopy(next(node for node in manifest.findall('activity-alias')
                                     if node.get(A+'name') == 'com.ubseds.gs26.launcher.Station'))
        app.append(default)
        retired = copy.deepcopy(default)
        retired.set(A+'name', 'com.ubseds.gs26.launcher.Former')
        retired.set(A+'enabled', 'false')
        for stage in ('missing alias', 'missing marker'):
            with self.subTest(stage=stage), self.assertRaises(AssertionError):
                self.check_manifest(app, activity, ['station'], ['former'])
            if stage == 'missing alias':
                app.append(retired)
        ET.SubElement(retired, 'meta-data', {A+'name': RETIRED, A+'value': 'true'})
        self.check_manifest(app, activity, ['station'], ['former'])
        retired.set(A+'icon', '@mipmap/ic_launcher_former')
        with self.assertRaises(AssertionError):
            self.check_manifest(app, activity, ['station'], ['former'])

    def test_notification_intents_and_restarts_use_the_real_activity(self):
        android = ROOT / 'platform/android'
        for path in ['kotlin/com/ubseds/gs26/LiveStatusBridge.kt', 'kotlin/com/ubseds/gs26/SearchTrackService.kt',
                     'kotlin/dev/dioxus/main/RustWebViewClient.kt']:
            with self.subTest(path=path):
                source = (android / path).read_text()
                self.assertTrue('PhoneAppIntent.open(context)' in source,
                                f'{path} must address the permanent activity')
                self.assertNotIn('getLaunchIntentForPackage(', source)
        overlay = (ROOT / 'build.py').read_text()
        self.assertTrue('PhoneAppIntent.open(this)' in overlay, 'Activity restart must use the permanent activity')
        self.assertIn('_merge_tree(overlay_root / "java", app_src_main / "java")', overlay)
        bridge = (android / 'java/com/ubseds/gs26/PhoneAppIntent.java').read_text()
        self.assertIn('new ComponentName(context, "dev.dioxus.main.MainActivity")', bridge)

    def test_wear_receives_only_cosmetic_data_path(self):
        app = ET.parse(ROOT / WATCH).getroot().find("application")
        listener = next(node for node in app.findall("service") if node.get(A + "name") == ".WatchAppIconListener")
        self.assertEqual([a.get(A + "name") for a in listener.iter("action")],
                         ["com.google.android.gms.wearable.DATA_CHANGED"])
        data = listener.find("intent-filter/data")
        self.assertEqual([data.get(A + key) for key in ("scheme", "host", "path")],
                         ["wear", "*", "/gs26/app_icon"])

    def test_transition_with_atomic_and_individual_component_updates(self):
        import shutil
        import subprocess
        import tempfile

        if not shutil.which("javac") or not shutil.which("java"):
            self.skipTest("Requires a local JDK")
        with tempfile.TemporaryDirectory() as out:
            source = ROOT / "platform/android/launcher/java/com/ubseds/gs26/icons/LauncherTransition.java"
            test = ROOT / "tests/android_launcher/LauncherTransitionTest.java"
            subprocess.run(["javac", "--release", "17", "-d", out, str(source.with_name("LauncherCatalog.java")), str(source), str(test)], check=True)
            result = subprocess.run(["java", "-cp", out, "com.ubseds.gs26.icons.LauncherTransitionTest"],
                                    capture_output=True, text=True, check=True)
            self.assertRegex(result.stdout, r"[1-9][0-9]* launcher assertions passed")
