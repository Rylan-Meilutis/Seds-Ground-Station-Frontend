"""Floating notices: the station link and the map's location float over the page.

docs/ui-text.md "Floating notices". The station-disconnected notice and the
map's "User location unavailable" notice used to be blocks in the layout that
pushed the page (and the map) down. They now float in one fixed stack at the
bottom of the screen, minimize to a chip and re-expand for a new problem. The
geometry is checked in tests/dashboard-connection-banner.mjs and the real app
in tests/station-disconnect-popup-browser.mjs; this checks the wiring.
"""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
DASH = ROOT / "src/telemetry_dashboard"


class FloatingNotices(unittest.TestCase):
    def setUp(self):
        self.notice = (DASH / "floating_notice.rs").read_text()
        self.css = (DASH / "floating_notice.css").read_text()
        self.dashboard = (DASH / "dashboard_component.rs").read_text()
        self.map = (DASH / "map/map_tab.rs").read_text()

    def test_the_station_notice_floats_in_the_shared_stack(self):
        stack = self.dashboard[self.dashboard.index("floating_notice::FloatingStack {"):]
        stack = stack[:stack.index("ToastFrame")]
        self.assertIn("if station_notice_shown {", stack)
        self.assertIn("&& (!*WS_CONNECTED_SIGNAL.read() || layout_cached_error_banner.is_some());", self.dashboard)
        self.assertIn("floating_notice::StationNotice {", stack)
        self.assertNotIn('class:"gs26-connection-notice gs26-layout-notice"', self.dashboard,
                         "no station banner left in the layout")

    def test_the_station_notice_keeps_everything_the_banner_had(self):
        station = self.notice[self.notice.index("pub(crate) fn StationNotice("):]
        station = station[:station.index("pub(crate) fn LocationNotice(")]
        for text in ("Station connection", "disconnected. Reconnecting automatically; displayed data may be stale.",
                     "Connecting to {station}…", "Using a saved dashboard.", "Connection details",
                     "Reconnect now", "{connect_button}", "{reload_button}", "DismissButton",
                     "Next attempt in {s} s."):
            self.assertIn(text, station)

    def test_the_location_warning_floats_over_the_map(self):
        self.assertNotIn('"{warning_text}"', self.map, "no strip above the map")
        self.assertNotIn("floating_notice::LocationNotice {", self.dashboard)
        self.assertIn("floating_notice::LocationNotice {", self.map)
        self.assertIn("MAP_OVERLAY.write() = overlay", self.map)
        self.assertIn("use_drop(", self.map, "leaving the map clears its notice")
        # The notice and the dot read the same position (docs/native-map-and-gse.md).
        self.assertIn("!user_location_manual && rendered_user_coords.is_none()", self.map)
        self.assertIn('role: "status"', self.notice, "the location notice stays warn-only")

    def test_a_minimize_holds_only_for_its_problem(self):
        self.assertIn("minimized_for == Some(episode)", self.notice)
        self.assertIn('format!("lost:{links}")', self.notice)
        self.assertIn("links_established()", self.notice)
        self.assertIn("episode,", self.notice)

    def test_the_stack_takes_no_layout_and_keeps_clear(self):
        # In the fixed toast dock, lowest (column-reverse: first child at the bottom).
        dock = self.notice[self.notice.index("pub(crate) fn NoticeDock("):]
        dock = dock[:dock.index("pub(crate) fn FloatingStack(")]
        self.assertIn('class: "gs26-toast-dock"', dock)
        self.assertIn("position:fixed; bottom:16px; right:16px; z-index:2200;", dock)
        self.assertIn("flex-direction:column-reverse", dock)
        body = self.dashboard[self.dashboard.index("floating_notice::NoticeDock {"):]
        self.assertLess(body.index("floating_notice::FloatingStack {"), body.index("ToastFrame"))
        self.assertNotIn('div { class:"gs26-toast-dock"', self.dashboard, "one dock")
        stack = re.search(r"\.gs26-floating-stack\{([^}]*)\}", self.css).group(1)
        self.assertIn("max-height:min(50vh,520px)", stack)
        self.assertIn(".gs26-toast-dock[data-floating-over=fullscreen]{z-index:10000 !important}", self.css)
        mapped = re.search(r"\.gs26-toast-dock\[data-floating-map=true\]\{([^}]*)\}", self.css).group(1)
        self.assertIn("right:max(72px", mapped, "clear of the map's 44 px control column")

    def test_the_disconnect_toast_does_not_repeat_the_notice(self):
        dock = self.dashboard[self.dashboard.index("floating_notice::NoticeDock {"):]
        self.assertIn(".filter(|n|!super::transport::network_metrics::is_ws_disconnect_notification(n))", dock)

    def test_the_reconnect_loop_publishes_its_countdown(self):
        loop = (DASH / "dashboard_transport/ws_connect.rs").read_text()
        self.assertIn("floating_notice::set_retry_at(Some(wait_until_ms))", loop)
        self.assertIn("floating_notice::set_retry_at(None)", loop)

    def test_documented(self):
        doc = (ROOT / "docs/ui-text.md").read_text()
        self.assertIn("## Floating notices", doc)
        self.assertIn("Disconnected · retry N s", doc)


if __name__ == "__main__":
    unittest.main()
