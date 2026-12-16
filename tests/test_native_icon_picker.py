"""The native Settings picker and image generator share one set of packaged icons."""
import json
import unittest
from pathlib import Path

from tests.test_app_icons import icons

ROOT = Path(__file__).resolve().parents[1]


class NativeIconPicker(unittest.TestCase):
    def test_picker_catalog_matches_every_existing_icon_in_order(self):
        catalog = ROOT / "icons/app-icons.json"
        self.assertTrue(catalog.is_file(), "Native Settings has no icon catalog")
        entries = json.loads(catalog.read_text())["icons"]
        self.assertEqual([(row["id"], row["name"]["en"]) for row in entries],
                         list(icons.ICONS.items()))
        self.assertEqual([row["id"] for row in entries],
                         ["station", "light", "dish", "pad", "mono", "ubseds"])
        for row in entries:
            self.assertTrue(all(row["name"].get(lang) for lang in ("en", "es", "fr")))
            self.assertTrue((ROOT / "icons/app" / row["id"] / "preview.png").is_file())

    def test_client_appearance_mounts_a_native_only_picker(self):
        settings = ROOT / "src/telemetry_dashboard/settings"
        appearance = (settings / "layout_settings_tab.rs").read_text()
        self.assertTrue("app_icon_settings::AppIconSetting" in appearance, "Missing native App icon picker")
        modules = (ROOT / "src/main.rs").read_text()
        self.assertIn('#[cfg(not(target_arch = "wasm32"))]\nmod native_app_icon;', modules)
