"""The watches draw the stations with the phone map's icons: a laptop for the ground station and a
backpack for the RRLS (SF Symbols on watchOS, Material icons on Wear OS), never a radio mast."""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SWIFT = ROOT / "watch/apple/GS26Watch/MapBackground.swift"
KOTLIN = ROOT / "watch/wear/app/src/main/kotlin/com/ubseds/gs26/wear/ui/MapLayer.kt"
WEB = ROOT / "static/ground_map/00_state_and_runtime.js"


class WatchStationIcons(unittest.TestCase):
    def test_apple_watch_uses_laptop_and_backpack_symbols(self):
        text = SWIFT.read_text()
        self.assertIn('static let stationSymbols = ["ground_station": "laptopcomputer", "rrls": "backpack.fill"]', text)
        self.assertNotRegex(text, r'systemName: "(antenna|dot\.radiowaves)')

    def test_wear_uses_the_material_laptop_and_backpack(self):
        text = KOTLIN.read_text()
        block = text[text.index("internal val StationIconPaths"):text.index("private val StationIcons")]
        self.assertEqual(re.findall(r'"(ground_station|rrls)" to', block), ["ground_station", "rrls"])
        # Material Laptop: the screen's inner rectangle; Backpack: the shoulder straps' tops.
        self.assertIn("M4,6h16v10H4V6z", block)
        self.assertIn("V2h3v2h4V2h3v2.14", block)

    def test_the_phone_map_badges_match(self):
        text = WEB.read_text()
        self.assertRegex(text, r"the ground station a laptop")
        self.assertRegex(text, r"the RRLS a backpack")


if __name__ == "__main__":
    unittest.main()
