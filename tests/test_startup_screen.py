"""Startup screen and dark native backgrounds (docs/startup-screen.md).

The web template stays inline and removes itself; every native layer that can
show before the page draws uses the app's dark background. The browser side is
tests/startup-screen-browser.mjs.
"""
import json
import re
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DARK = "#020617"
ANDROID = "{http://schemas.android.com/apk/res/android}"


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


class WebTemplate(unittest.TestCase):
    def setUp(self):
        self.html = read("index.html")
        self.script = re.search(r'<script id="gs26-boot-js">(.*?)</script>', self.html, re.S).group(1)

    def test_app_background_is_the_shell_token(self):
        token = re.search(r"--gs26-app-background:\s*(#[0-9a-fA-F]{6});", read("src/app_shell.rs")).group(1)
        self.assertEqual(token.lower(), DARK)

    def test_dark_from_the_first_byte_with_nothing_fetched(self):
        head = self.html.split("</head>")[0]
        self.assertIn('<meta name="color-scheme" content="dark">', head)
        self.assertIn(f'<meta name="theme-color" content="{DARK}">', head)
        self.assertIn(f"html,body{{margin:0;background:{DARK}", head)
        # Dioxus adds the app's own script and preload; the template asks for nothing.
        self.assertNotRegex(self.html, r"\b(src|href)\s*=|@import|url\(")
        self.assertLess(len(self.html.encode()), 6000, "the template stays small")
        self.assertIn("{app_title}", self.html)
        self.assertIn('<div id="main"></div>', self.html)

    def test_reduced_motion_does_not_spin(self):
        self.assertRegex(self.html, r"@media \(prefers-reduced-motion:reduce\)\{#gs26-boot i\{animation:gs26-boot-pulse")

    def test_everything_the_loader_sets_up_is_taken_down(self):
        done = re.search(r"function done\(\) \{(.*?)\n\s*\}", self.script, re.S).group(1)
        for added in re.findall(r'window\.addEventListener\("(\w+)", (\w+)(, true)?\)', self.script):
            event, handler, capture = added
            self.assertIn(f'window.removeEventListener("{event}", {handler}{capture})', done)
        self.assertEqual(self.script.count("setTimeout("), 1)
        self.assertIn("clearTimeout(timer)", done)
        self.assertIn("observer.disconnect()", done)
        for removal in ['getElementById("gs26-boot-css")', "css.remove()", "boot.remove()", "self.remove()"]:
            self.assertIn(removal, done)
        self.assertNotRegex(self.script, r"setInterval|requestAnimationFrame|window\.\w+\s*=")

    def test_retry_after_the_timeout_with_a_test_hook(self):
        self.assertIn("window.__gs26BootTimeoutMs || 20000", self.script)
        self.assertIn("location.reload()", self.script)


class NativeBackgrounds(unittest.TestCase):
    def test_webview_and_window_background(self):
        main = read("src/main.rs")
        self.assertIn("const STARTUP_BACKGROUND: (u8, u8, u8, u8) = (0x02, 0x06, 0x17, 0xff);", main)
        self.assertIn("cfg = cfg.with_background_color(STARTUP_BACKGROUND);", main)
        self.assertRegex(main, r"WindowBuilder::new\(\)\s*\.with_title\(app::APP_DISPLAY_NAME\)\s*\.with_background_color\(STARTUP_BACKGROUND\)")
        for head in re.findall(r'<meta name="theme-color" content="(#[0-9a-f]+)">', main):
            self.assertEqual(head, DARK)

    def test_android_theme_is_dark_with_a_dark_window_and_splash(self):
        colors = {}
        for folder in ["values", "values-v31"]:
            tree = ET.parse(ROOT / "platform/android/res" / folder / "styles.xml").getroot()
            colors.update({c.get("name"): c.text for c in tree.iter("color")})
            theme = next(s for s in tree.iter("style") if s.get("name") == "AppTheme")
            self.assertNotIn("Light", theme.get("parent"))
            items = {i.get("name"): i.text for i in theme.iter("item")}
            self.assertEqual(items["android:windowBackground"], "@color/gs26_startup_background")
            if folder == "values-v31":
                self.assertEqual(items["android:windowSplashScreenBackground"], "@color/gs26_startup_background")
        self.assertEqual(colors["gs26_startup_background"], DARK)
        self.assertIn('android:theme="@style/AppTheme"', read("platform/android/AndroidManifest.xml"))
        self.assertIn("content.setBackgroundColor(0xFF020617.toInt())", read("build.py"))

    def test_ios_launch_screen_names_a_dark_colour_asset(self):
        plist = read("scripts/patch_plist.sh")
        values = re.findall(r'"UILaunchScreen:UIColorName" "([^"]+)"', plist)
        self.assertTrue(values)
        self.assertEqual(set(values), {"LaunchBackground"}, "an asset name, never a hex value")
        self.assertNotIn('set_string "UILaunchScreen:UILaunchScreenBackgroundColor"', plist)
        self.assertIn("Delete :UILaunchStoryboardName", plist)
        # The compiled catalog the app ships, not only its source, holds the colour.
        self.assertIn(b"LaunchBackground", (ROOT / "assets/Assets.car").read_bytes())
        colorset = json.loads(read("assets/Assets.xcassets/LaunchBackground.colorset/Contents.json"))
        rgb = colorset["colors"][0]["color"]["components"]
        self.assertEqual("#" + "".join(f"{int(rgb[c], 16):02x}" for c in ["red", "green", "blue"]), DARK)


if __name__ == "__main__":
    unittest.main()
