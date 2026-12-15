"""Foreground map permission UI stays with the ordinary map status chips."""
import unittest
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1] / "src/telemetry_dashboard"
class MapLocationNotice(unittest.TestCase):
    def test_location_stays_with_the_map_status_instead_of_the_global_dock(self):
        dashboard = (ROOT / "dashboard_component.rs").read_text()
        self.assertFalse("floating_notice::LocationNotice {" in dashboard, "location still in dashboard dock")
        page = (ROOT / "map/map_tab.rs").read_text()
        column = page[page.index('class: "gs26-map-chips"'):page.index("{map_view_buttons(")]
        self.assertIn("LocationNotice {", column)
        self.assertIn("!replay", column[:column.index("LocationNotice {")])
    def test_location_offer_is_foreground_only(self):
        source = (ROOT / "map/map_tab.rs").read_text()
        self.assertTrue("foreground_map_location" in source, "missing explicit map foreground request")
        notice = (ROOT / "floating_notice.rs").read_text()
        notice = notice[notice.index("pub(crate) fn LocationNotice("):]
        self.assertIn("Allow location", notice)
        self.assertNotIn("proximity", notice)
        self.assertNotIn("send_command", notice)
