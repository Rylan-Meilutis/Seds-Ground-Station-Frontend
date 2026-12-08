"""No fix, no dot: the viewer's dot shows only a fix of this session.

docs/native-map-and-gse.md "No fix, no dot". The map draws the viewer (2D dot,
heading cone, guide line, 3D marker) only while the location source holds a
fix measured in this app session, and drops it when the source goes away, so
the dot and the "User location unavailable" banner always agree. A held fix
(the viewer standing still) stays. The runtime rules are tested in
tests/map-no-fix.test.cjs (2D and the window position the 3D view reads) and
gps.rs (session rule, native poll); this checks every source applies them.
"""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
LOCATION = ROOT / "src/telemetry_dashboard/location"


class NoFixNoDot(unittest.TestCase):
    def test_no_previous_session_position_is_kept_or_restored(self):
        hydrate = (ROOT / "src/telemetry_dashboard/map/map_tab/js_setup.rs").read_text()
        self.assertIn('object.remove("userLat");', hydrate)
        self.assertIn('object.remove("userLon");', hydrate)
        state = (ROOT / "static/ground_map/04_tile_ranges_and_zoom.js").read_text()
        self.assertNotIn("parsed.userLat", state)
        self.assertNotIn("userLat:", state, "the map view is saved without the viewer")

    def test_ios_drops_a_cached_location_from_before_the_session(self):
        shim = (ROOT / "assets/LocationShim.m").read_text()
        update = shim[shim.index("     didUpdateLocations:"):]
        update = update[:update.index("\n}\n")]
        self.assertIn("g_gs26_session_start_unix_s - kSessionFixSlackS", update)
        self.assertLess(update.index("g_gs26_session_start_unix_s"), update.index("self.cb("))
        self.assertIn("__attribute__((constructor)) static void gs26_note_session_start", shim)
        apple = (LOCATION / "gps_apple.rs").read_text()
        self.assertIn("fix_of_this_session(", apple)
        self.assertIn("pub fn session_location()", apple)
        self.assertIn("AUTH_DENIED || status == AUTH_RESTRICTED", apple)

    def test_android_drops_last_known_locations_from_before_the_session(self):
        android = (LOCATION / "gps_android.rs").read_text()
        update = android[android.index("fn Java_com_ubseds_gs26_LocationShim_nativeOnLocationUpdate"):]
        self.assertLess(update.index("fix_of_this_session("), update.index("LAT_BITS.store(lat"))
        self.assertIn("EVENT_PERMISSION_MISSING | EVENT_PERMISSION_REFUSED", android)
        self.assertIn("pub fn session_location()", android)

    def test_the_native_poll_follows_the_source_both_ways(self):
        gps = (LOCATION / "gps.rs").read_text()
        self.assertIn("native_position_update(current, last_written, source)", gps)
        self.assertIn("gps_android::session_location()", gps)
        self.assertIn("gps_apple::session_location()", gps)

    def test_the_web_drops_the_dot_when_permission_goes(self):
        watch = (ROOT / "src/telemetry_dashboard/map/map_tab/js_setup.rs").read_text()
        denied = watch[watch.index("if (err && err.code === 1) {"):]
        denied = denied[:denied.index("return;")]
        self.assertIn("delete window.__gs26_user_lat;", denied)
        self.assertIn("gs26-map-markers", denied)
        tab = (ROOT / "src/telemetry_dashboard/map/map_tab.rs").read_text()
        self.assertIn("let next = js_read_user_latlon_from_window();", tab)

    def test_the_banner_and_the_dot_read_the_same_position(self):
        tab = (ROOT / "src/telemetry_dashboard/map/map_tab.rs").read_text()
        # The banner is shown when this is none; the markers effect sends it.
        self.assertIn("let rendered_user_coords = effective_user();", tab)
        self.assertIn("rendered_user_coords.is_none()", tab)
        markers = tab[tab.index("// --- 3) Update markers"):]
        markers = markers[:markers.index("js_update_markers(")]
        self.assertIn("let u = effective_user();", markers)
        bridge = (ROOT / "src/telemetry_dashboard/map/map_tab/js_bridge.rs").read_text()
        self.assertIn("const RUST_OWNS_USER_WINDOW: bool = !cfg!(target_arch = \"wasm32\");", bridge)


if __name__ == "__main__":
    unittest.main()
