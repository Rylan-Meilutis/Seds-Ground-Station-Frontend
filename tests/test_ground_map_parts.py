"""The 2D map runtime lives in ordered parts under static/ground_map/.

src/ground_map_js.rs joins them, in file-name order, into the one inline
script the app injects; the JavaScript tests read the same parts in the same
order. A part added, renamed or dropped must change both.
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


class GroundMapParts(unittest.TestCase):
    def test_the_script_joins_every_part_in_file_name_order(self):
        parts = sorted(p.name for p in (ROOT / "static/ground_map").glob("*.js"))
        self.assertTrue(parts)
        source = (ROOT / "src/ground_map_js.rs").read_text(encoding="utf-8")
        joined = re.findall(r'include_str!\("\.\./static/ground_map/([^"]+)"\)', source)
        self.assertEqual(joined, parts)

    def test_parts_are_numbered_and_end_with_a_newline(self):
        for part in (ROOT / "static/ground_map").glob("*.js"):
            self.assertRegex(part.name, r"^\d{2}_[a-z_]+\.js$")
            self.assertTrue(part.read_text(encoding="utf-8").endswith("\n"), part.name)

    def test_the_old_single_file_is_gone(self):
        self.assertFalse((ROOT / "static/ground_map.js").exists())


if __name__ == "__main__":
    unittest.main()
