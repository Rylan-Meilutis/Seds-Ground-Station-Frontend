"""Every watch tab uses the whole screen (docs/watch-companion.md "Scrolling
lists", "Compass"): lists scroll behind the time and the page dots with the
system's scroll edge effect dimming what passes under them, and only the
resting position is inset; the compass map fills the screen edge to edge
with only its text and buttons inset.

The resting insets are unit-tested in both watch cores against the
`list_insets` vectors and the map geometry against `compass_layout`
(TileSourcesTests.swift / MapScreenLayoutTests.swift,
TileSourcesVectorsTest.kt / MapScreenLayoutTest.kt); these checks pin that
every list and the map page use them, one rule on both watches.
"""

import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APPLE_APP = ROOT / "watch/apple/GS26Watch"
WEAR_UI = ROOT / "watch/wear/app/src/main/kotlin/com/ubseds/gs26/wear/ui"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


class AppleLists(unittest.TestCase):
    def test_lists_are_full_screen_with_the_system_edges(self):
        chrome = read(APPLE_APP / "WatchChrome.swift")
        body = chrome[chrome.index("struct FullScreenList"):]
        self.assertIn(".contentMargins(.bottom, pageDots ? pageDotsInset : 0, for: .scrollContent)", body)
        self.assertIn("scrollEdgeEffectStyle(.soft, for: [.top, .bottom])", chrome)
        self.assertIn("#available(watchOS 26.0, *)", chrome)
        self.assertIn("let pageDotsInset = CGFloat(ListInsets.appleBottom)", chrome)
        # No hand-rolled fade, clip or opaque bar any more.
        for gone in (".mask", ".clipped()", "LinearGradient", "toolbarBackground", ".padding(.bottom"):
            self.assertNotIn(gone, chrome, gone)
        for name in ("DashboardTab.swift", "DataTab.swift", "SearchPage.swift", "SettingsView.swift"):
            self.assertIn(".fullScreenList()", read(APPLE_APP / name), name)

    def test_every_scrolling_list_is_full_screen(self):
        """Each ScrollView/List carries .fullScreenList (the Actions tab pages
        its grid instead of scrolling and keeps its own layout)."""
        exempt = {"ActionsPage.swift", "ActionsView.swift"}
        for path in sorted(APPLE_APP.glob("*.swift")):
            text = read(path)
            self.assertNotIn(".scrollFade()", text, path.name)
            self.assertNotIn(".clearOfWatchChrome()", text, path.name)
            if path.name in exempt:
                continue
            opened = len(re.findall(r"^\s*(?:ScrollView|List) \{", text, re.M))
            full = text.count(".fullScreenList(")
            self.assertGreaterEqual(full, opened, path.name)

    def test_the_map_fills_the_screen_and_only_overlays_are_inset(self):
        page = read(APPLE_APP / "CompassPage.swift")
        # The map's reader ignores the safe area (edge to edge); the text
        # reads the safe area outside it and keeps clear of the time and dots.
        self.assertIn(".ignoresSafeArea()", page)
        self.assertIn("AppleWatchChrome.top(safeInset:", page)
        self.assertIn("AppleWatchChrome.bottom(safeInset:", page)
        # Both buttons on the right, orientation above locate.
        self.assertIn(".position(x: buttonX, y: pivot.y - half)", page)
        self.assertIn(".position(x: buttonX, y: pivot.y + half)", page)
        self.assertNotIn("controls.leftMargin) + Self.controlSize", page)
        # Overlay text sits on a dark plate over imagery.
        self.assertIn("func onPlate(", page)


class WearLists(unittest.TestCase):
    def test_lists_use_resting_padding_only(self):
        chrome = read(WEAR_UI / "Chrome.kt")
        self.assertIn("fun fullScreenListPadding(pageDots: Boolean): PaddingValues", chrome)
        self.assertIn("ListInsets.wearBottom(pageDots)", chrome)
        for gone in ("BlendMode.DstIn", "clipToBounds", "drawWithContent", "scrollFade", "clearOfWatchChrome"):
            self.assertNotIn(gone, chrome, gone)

    def test_every_scaling_list_is_full_screen(self):
        for path in sorted(WEAR_UI.glob("*.kt")):
            text = read(path)
            self.assertNotIn("clearOfWatchChrome(", text, path.name)
            for match in re.finditer(r"ScalingLazyColumn\(", text):
                if text[:match.start()].rstrip().endswith("import androidx.wear.compose.foundation.lazy."):
                    continue
                call = text[match.start():match.start() + 400]
                self.assertIn("fullScreenListPadding(pageDots = ", call, path.name)
                self.assertIn("Modifier.fillMaxSize()", call, path.name)

    def test_map_buttons_sit_on_the_right(self):
        controls = read(WEAR_UI / "MapControls.kt")
        self.assertEqual(controls.count("Modifier.align(Alignment.CenterEnd).padding(end = 7.dp).offset(y = "), 2)
        self.assertNotIn("Alignment.CenterStart", controls)


class SharedNumbers(unittest.TestCase):
    def test_both_cores_use_the_same_resting_insets(self):
        swift = read(ROOT / "watch/apple/WatchCore/Sources/WatchCore/ListInsets.swift")
        kotlin = read(ROOT / "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core/ListInsets.kt")
        vectors = json.loads(read(ROOT / "watch/test-vectors.json"))["list_insets"]
        self.assertIn(f"public static let appleBottom = {vectors['apple_bottom']:.1f}", swift)
        self.assertIn(f"const val APPLE_BOTTOM = {vectors['apple_bottom']:.1f}", kotlin)
        self.assertIn(f"const val WEAR_TOP = {vectors['wear_top']:.1f}", kotlin)
        self.assertIn(f"const val WEAR_BOTTOM = {vectors['wear_bottom']:.1f}", kotlin)
        self.assertNotIn("scroll_fade", json.loads(read(ROOT / "watch/test-vectors.json")))


if __name__ == "__main__":
    unittest.main()
