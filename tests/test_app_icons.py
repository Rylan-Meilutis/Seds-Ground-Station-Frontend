"""The committed app icons are complete and belong to the drawings (docs/app-icons.md)."""
import importlib.util
import json
import re
import shutil
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ANDROID = "{http://schemas.android.com/apk/res/android}"
try:
    import PIL  # noqa: F401
except ImportError:
    PIL = None


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


icons = load("generate_app_icons", "scripts/generate_app_icons.py")


class AppIcons(unittest.TestCase):
    @unittest.skipIf(PIL is None, "needs Pillow")
    def test_every_platform_has_every_icon_in_every_size(self):
        self.assertEqual(icons.check(), [])

    @unittest.skipIf(PIL is None, "needs Pillow")
    def test_check_finds_missing_wrong_and_left_over_files(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in icons.expected():
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(ROOT / name, root / name)
            self.assertEqual(icons.check(root), [])
            (root / "icons/app/dish/icon.icns").unlink()
            shutil.copyfile(root / "icons/app/pad/64.png", root / "icons/app/pad/128.png")
            shutil.copyfile(root / "icons/app/pad/64.png", root / "icons/app/pad/65.png")
            found = "\n".join(icons.check(root))
            self.assertIn("icons/app/dish/icon.icns missing", found)
            self.assertIn("icons/app/pad/128.png is (64, 64), not 128 px", found)
            self.assertIn("icons/app/pad/65.png belongs to no icon", found)

    @unittest.skipIf(PIL is None, "needs Pillow")
    def test_default_icon_is_dark_in_light_mode_too(self):
        from PIL import Image
        dark = tuple(bytes.fromhex(icons.DARK[1:]))
        self.assertNotIn(icons.DEFAULT, icons.TILE)
        catalog = ROOT / icons.CATALOG
        for icon in icons.DRAWN:
            folder = catalog / f"{icons.iconset(icon)}.appiconset"
            slots = json.loads((folder / "Contents.json").read_text())["images"]
            names = {s.get("appearances", [{"value": "any"}])[0]["value"]: s["filename"] for s in slots}
            self.assertEqual(names, {"any": "any.png", "dark": "any.png", "tinted": "tinted.png"})
        squares = [catalog / "AppIcon.appiconset/any.png", ROOT / icons.WATCHOS,
                   *(ROOT / f"assets/AppIcon{name}.png" for name in icons.LOOSE_IOS)]
        for path in squares:
            with Image.open(path) as image:
                self.assertEqual(image.convert("RGB").getpixel((0, 0)), dark, path)
        # These have transparent corners: look near the middle of the upper edge.
        for name in ["assets/icon.png", "icons/favicon.png", "icons/32x32.png", "assets/icon.ico"]:
            with Image.open(ROOT / name) as image:
                at = (image.width // 2, image.height // 24)
                self.assertEqual(image.convert("RGBA").getpixel(at), (*dark, 255), name)
        for colours in [f"{icons.ANDROID}/values/ic_launcher_colors.xml", f"{icons.WEAR}/values/colors.xml"]:
            text = (ROOT / colours).read_text()
            self.assertIn(f'<color name="ic_launcher_background">{icons.DARK}</color>', text)

    def test_android_icons_name_resources_that_exist(self):
        res = ROOT / icons.ANDROID
        colours = {c.get("name") for c in ET.parse(res / "values/ic_launcher_colors.xml").getroot()}
        for icon in icons.ICONS:
            root = ET.parse(res / f"mipmap-anydpi-v26/{icons.launcher(icon)}.xml").getroot()
            self.assertEqual([e.tag for e in root], ["background", "foreground", "monochrome"])
            for element in root:
                kind, name = element.get(f"{ANDROID}drawable").lstrip("@").split("/")
                if kind == "color":
                    self.assertIn(name, colours)
                else:
                    for density in icons.DENSITIES:
                        self.assertTrue((res / f"mipmap-{density}/{name}.webp").is_file(), name)
        manifest = (ROOT / "platform/android/AndroidManifest.xml").read_text(encoding="utf-8")
        self.assertIn(f'android:icon="@mipmap/{icons.launcher(icons.DEFAULT)}"', manifest)

    def test_svgs_are_self_contained(self):
        for name in icons.expected():
            if name.endswith(".svg"):
                text = (ROOT / name).read_text(encoding="utf-8")
                ET.fromstring(text)
                self.assertNotRegex(text, r"href|url\(|<image|<text|<script", name)

    def test_web_build_publishes_the_favicon(self):
        build = load("gs26_build_icons", "build.py")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "icons").mkdir()
            (root / "dist/public").mkdir(parents=True)
            shutil.copyfile(ROOT / "icons/favicon.png", root / "icons/favicon.png")
            build._copy_web_favicon(root)
            self.assertEqual((root / "dist/public/icon.png").read_bytes(),
                             (ROOT / "icons/favicon.png").read_bytes())

    def test_docs_name_every_icon(self):
        text = (ROOT / "docs/app-icons.md").read_text(encoding="utf-8")
        rows = dict(re.findall(r"^\| `(\w+)` \| ([^|]+?) \|", text, re.M))
        self.assertEqual(rows, icons.ICONS)


if __name__ == "__main__":
    unittest.main()
