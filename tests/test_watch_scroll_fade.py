"""Scrolling watch lists fade out at the bottom instead of cutting the last
visible row through its text (docs/watch-companion.md "Scrolling lists").

The fade geometry is unit-tested in both watch cores against the
`scroll_fade` vectors (TileSourcesTests.swift, TileSourcesVectorsTest.kt);
these checks pin that every list uses it, one rule on both watches.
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
    def test_tab_lists_fade_above_the_page_dots(self):
        chrome = read(APPLE_APP / "WatchChrome.swift")
        body = chrome[chrome.index("struct ClearOfWatchChrome"):chrome.index("struct ScrollFadeMask")]
        # The fade sits on the list itself, above the page-dot inset.
        self.assertLess(body.index(".scrollFade()"), body.index(".padding(.bottom, pageDotsInset)"))
        mask = chrome[chrome.index("struct ScrollFadeMask"):]
        self.assertIn("ScrollFade.opaqueUntil(height: height)", mask)
        self.assertIn(".contentMargins(.bottom, CGFloat(ScrollFade.fadeHeight), for: .scrollContent)", mask)
        for name in ["DashboardTab.swift", "DataTab.swift", "SearchPage.swift", "SettingsView.swift"]:
            self.assertIn(".clearOfWatchChrome()", read(APPLE_APP / name), name)

    def test_every_other_scrolling_list_fades_too(self):
        """Each ScrollView/List outside the tabs above carries .scrollFade()
        (the Actions tab pages its grid instead of scrolling; its detail
        sheet stays as it is)."""
        exempt = {"ActionsPage.swift", "ActionsView.swift"}
        for path in sorted(APPLE_APP.glob("*.swift")):
            if path.name in exempt:
                continue
            text = read(path)
            opened = len(re.findall(r"^\s*(?:ScrollView|List) \{", text, re.M))
            faded = text.count(".scrollFade()") + text.count(".clearOfWatchChrome()")
            self.assertGreaterEqual(faded, opened, path.name)


class WearLists(unittest.TestCase):
    def test_chrome_clip_fades_the_bottom(self):
        chrome = read(WEAR_UI / "Chrome.kt")
        self.assertIn(".clipToBounds().scrollFade()", chrome)
        self.assertIn("ScrollFade.opaqueUntil(", chrome)
        self.assertIn("BlendMode.DstIn", chrome)
        self.assertIn("CompositingStrategy.Offscreen", chrome)

    def test_every_scaling_list_uses_the_chrome(self):
        for path in sorted(WEAR_UI.glob("*.kt")):
            text = read(path)
            for match in re.finditer(r"ScalingLazyColumn\(", text):
                if text[:match.start()].rstrip().endswith("import androidx.wear.compose.foundation.lazy."):
                    continue
                call = text[match.start():match.start() + 400]
                self.assertIn("clearOfWatchChrome(", call, path.name)


class SharedNumbers(unittest.TestCase):
    def test_both_cores_use_twelve_points(self):
        swift = read(ROOT / "watch/apple/WatchCore/Sources/WatchCore/ScrollFade.swift")
        kotlin = read(ROOT / "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core/ScrollFade.kt")
        self.assertIn("public static let fadeHeight = 12.0", swift)
        self.assertIn("const val FADE_HEIGHT = 12.0", kotlin)
        vectors = json.loads(read(ROOT / "watch/test-vectors.json"))
        self.assertGreaterEqual(len(vectors["scroll_fade"]), 3)


if __name__ == "__main__":
    unittest.main()
