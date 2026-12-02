"""The watch compass pages place their text with the shared layout.

The geometry itself is unit-tested in both watch cores against the
`compass_layout` vectors (CompassLayoutTests.swift, CompassLayoutVectorsTest.kt);
these checks pin that the pages use it, so no text is stacked freely over
the map buttons again (docs/watch-companion.md "Compass").
"""

import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APPLE = ROOT / "watch/apple"
WEAR = ROOT / "watch/wear"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


class CompassLayoutUse(unittest.TestCase):
    def test_vectors_cover_the_apple_and_wear_sizes(self):
        block = json.loads(read(ROOT / "watch/test-vectors.json"))["compass_layout"]
        names = {s["name"] for s in block["screens"]}
        for name in ["apple_41mm", "apple_45mm", "apple_46mm", "wear_192dp", "wear_213dp", "wear_227dp"]:
            self.assertIn(name, names)
        self.assertEqual(block["lines"], ["banner", "title", "status", "hint", "distance", "bearing"])

    def test_apple_page_places_every_line_in_its_row(self):
        page = read(APPLE / "GS26Watch/CompassPage.swift")
        self.assertIn("CompassLayout.make(screen: screen, controls: Self.controls", page)
        self.assertIn(".position(x: CGFloat(item.rect.midX), y: CGFloat(item.rect.midY))", page)
        self.assertIn("CompassLayout.banner(", page)
        # No stacked banners, STALE badge or multi-line hint plate any more.
        self.assertNotIn("StatusBanners()", page)
        self.assertNotIn('Text("STALE")', page)
        self.assertNotIn("mapHints(", page)
        # The buttons use the layout's numbers.
        self.assertIn("Self.controls.leftMargin", page)

    def test_apple_map_pans_directly_and_the_crown_range_is_the_zoom_range(self):
        page = read(APPLE / "GS26Watch/CompassPage.swift")
        # A drag on the map pans it (no pan button or pan mode); an edge
        # swipe changes page through the root pager.
        self.assertNotIn("panButton", page)
        self.assertNotIn("panMode", page)
        self.assertIn(".highPriorityGesture(", page)
        self.assertIn("MapDrag.kind(startX:", page)
        self.assertIn("turnPage(step)", page)
        root = read(APPLE / "GS26Watch/RootView.swift")
        self.assertIn("MapDrag.page(tabOrder, from: selection, step: step)", root)
        self.assertIn("CompassPage(visible: visible, actions: page.actions, turnPage: turnPage)", root)
        # The crown runs exactly over the zoom range, with no indicator.
        self.assertIn("MapCamera.crownRange(fit:", page)
        self.assertIn("from: crown.lowerBound, through: crown.upperBound", page)
        self.assertIn(".digitalCrownAccessory(.hidden)", page)
        self.assertNotIn("MapTiles.maxFitZoom,", page)
        tests = read(APPLE / "WatchCore/Tests/WatchCoreTests/MapCameraTests.swift")
        self.assertIn("testCrownRangeHasNoDeadTravel", tests)
        self.assertIn("testMapDragPansAndEdgesChangePage", tests)

    def test_wear_page_places_every_line_in_its_row(self):
        page = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/CompassPage.kt")
        self.assertIn("CompassLayout.make(screen, MAP_CONTROLS, wanted)", page)
        self.assertIn("Modifier.offset(r.x.dp, r.y.dp).size(r.width.dp, r.height.dp)", page)
        self.assertNotIn('"STALE"', page)
        self.assertIn("banners.firstOrNull()", page)
        controls = read(WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear/ui/MapControls.kt")
        # MAP_CONTROLS matches the drawn buttons: 28 dp, 34 dp apart, 5 / 7 dp in.
        for needle in ["CONTROL = 28.dp", "CONTROL_STEP = 34.dp", "padding(start = 5.dp)", "padding(end = 7.dp)"]:
            self.assertIn(needle, controls)
        self.assertIn("size = 28.0, step = 34.0, leftMargin = 5.0, rightMargin = 7.0", page)


if __name__ == "__main__":
    unittest.main()
