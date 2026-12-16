"""Android and Wear packaging derive their live launcher choices from the common catalog."""
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[1]
CATALOG = Path("icons/app-icons.json")
JAVA = Path("platform/android/launcher/java/com/ubseds/gs26/icons/LauncherCatalog.java")
PHONE = Path("platform/android/AndroidManifest.xml")
WATCH = Path("watch/wear/app/src/main/AndroidManifest.xml")
SCRIPT = Path("scripts/android_launcher_catalog.py")
ANDROID = "{http://schemas.android.com/apk/res/android}"


class AndroidIconCatalogTest(unittest.TestCase):
    def test_android_consumers_use_the_canonical_ids(self):
        rust = (ROOT / "src/native_app_icon/android.rs").read_text()
        transition = (ROOT / JAVA.with_name("LauncherTransition.java")).read_text()
        bridge = (ROOT / JAVA.with_name("LauncherIcons.java")).read_text()
        wear = (ROOT / "watch/wear/app/src/main/kotlin/com/ubseds/gs26/wear/ui/AppIconScreen.kt").read_text()
        self.assertNotIn('const IDS:', rust)
        self.assertIn('super::ICONS', rust)
        self.assertIn('LauncherCatalog.IDS', transition)
        self.assertNotIn('LEGACY_ORDER', bridge)
        self.assertIn('LauncherCatalog', wear)
        self.assertNotIn('IconChoice("station"', wear)

    def test_normal_phone_and_wear_builds_check_the_committed_projections(self):
        phone = (ROOT / "build.py").read_text().split("def patch_generated_android_project(", 1)[1].split("\ndef ", 1)[0]
        wear = (ROOT / "watch/wear/app/build.gradle.kts").read_text()
        self.assertIn("android_launcher_catalog", phone)
        self.assertIn("android_launcher_catalog.py", wear)
        self.assertIn('tasks.named("preBuild")', wear)
        self.assertNotIn('listOf("light", "dish"', wear)

    def test_changed_order_labels_new_and_retired_rows_reach_both_packages(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in (CATALOG, JAVA, PHONE, WATCH):
                dest = root / name
                dest.parent.mkdir(parents=True, exist_ok=True)
                if (ROOT / name).exists():
                    shutil.copyfile(ROOT / name, dest)
            def run(mode):
                return subprocess.run([sys.executable, str(ROOT / SCRIPT), mode, "--root", str(root)],
                                      capture_output=True, text=True, check=False)
            parsed = json.loads((root / CATALOG).read_text())
            entries = parsed["icons"]
            by_id = {item["id"]: item for item in entries}
            self.assertEqual([by_id[k].get("android_legacy_index") for k in
                              ("station","light","dish","pad","mono","ubseds")], list(range(6)))
            by_id["dish"]["name"]["en"] = 'Desk "lamp"'
            parsed["icons"] = [by_id["station"], by_id["dish"], {"id":"paper","name":{"en":"Paper"}}]
            parsed["retired"] = ["light","pad","mono","ubseds"]
            (root / CATALOG).write_text(json.dumps(parsed))
            self.assertNotEqual(run("--check").returncode, 0)
            generated = run("--write")
            self.assertEqual(generated.returncode, 0, generated.stderr)
            self.assertEqual(run("--check").returncode, 0)
            java = (root / JAVA).read_text()
            self.assertIn('Desk \\"lamp\\"', java)
            self.assertIn('"paper"', java)
            # The journal from the former app stores integers in its historical order.
            # Reordering or retiring a choice must never turn it into a different icon.
            if shutil.which("javac") and shutil.which("java"):
                probe = root / "Probe.java"
                probe.write_text(
                    "package com.ubseds.gs26.icons; class Probe { public static void main(String[] args) {"
                    "if (LauncherCatalog.fromLegacyIndex(2) != 1 || LauncherCatalog.fromLegacyIndex(1) != -1"
                    " || LauncherCatalog.fromLegacyIndex(-1) != -1 || LauncherCatalog.fromLegacyIndex(9) != -1)"
                    " throw new AssertionError(); }}")
                subprocess.run(["javac", "--release", "17", "-d", str(root), str(root / JAVA), str(probe)],
                               check=True)
                subprocess.run(["java", "-cp", str(root), "com.ubseds.gs26.icons.Probe"], check=True)
            for name in (PHONE, WATCH):
                app = ElementTree.parse(root / name).getroot().find("application")
                aliases = app.findall("activity-alias")
                self.assertEqual([row.get(ANDROID+"name").rsplit(".",1)[1] for row in aliases],
                                 ["Station","Dish","Paper","Light","Pad","Mono","Ubseds"])
                self.assertEqual([row.get(ANDROID+"enabled") for row in aliases], ["true"]+["false"]*6)
                self.assertEqual(aliases[2].get(ANDROID+"icon"), "@mipmap/ic_launcher_paper")
                for row in aliases[3:]:
                    self.assertEqual(row.get(ANDROID+"icon"), "@mipmap/ic_launcher")
                    self.assertEqual(row.find("meta-data").get(ANDROID+"value"), "true")
            drift = root / WATCH
            drift.write_text(drift.read_text().replace('ic_launcher_paper', 'ic_launcher_wrong', 1))
            self.assertNotEqual(run("--check").returncode, 0)
