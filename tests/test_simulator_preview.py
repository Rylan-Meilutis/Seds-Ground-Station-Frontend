"""Guard the two read-only preview entry points and their request boundary."""
import unittest
from pathlib import Path

DASHBOARD = Path(__file__).resolve().parents[1] / "src" / "telemetry_dashboard"


class PreviewPlacement(unittest.TestCase):
    def test_standalone_flightforge_preview_includes_the_shared_place_module(self):
        example = DASHBOARD.parents[1] / "examples" / "flightforge_preview.rs"
        source = example.read_text()
        self.assertRegex(source, r"\bmod place_preview\s*\{")
        for name in ("editor", "model", "saved_site", "surface"):
            self.assertIn(f"mod {name};", source)

    def test_simulator_keeps_the_map_inside_the_page(self):
        page = (DASHBOARD / "flight/simulator_page.rs").read_text()
        self.assertNotIn('request_tab("map")', page, "the simulator still navigates away")
        self.assertIn("OverlayPreview {", page)
        self.assertIn("FlightSimPanel {", page)
        plan = (DASHBOARD / "flight/flight_plans_view.rs").read_text()
        self.assertIn("PlaceEditor {", plan)
        self.assertIn("OverlayPreview {", plan)

    def test_flightforge_uses_the_same_location_editor(self):
        view = (DASHBOARD / "flightforge/run_view.rs").read_text()
        live = (DASHBOARD / "flight/simulator_provider.rs").read_text()
        provider = live.split("Some(Availability::FlightForge(reason)) => rsx! {", 1)[1].split("other =>", 1)[0]
        # The provider wrapper also appears in Weather settings. Only the
        # dedicated Simulator page supplies a panel for the second provider.
        self.assertNotIn("PlaceEditor {", provider)
        self.assertNotIn("OverlayPreview {", provider)
        self.assertIn("if let Some(plans) = flight_plans", provider)
        self.assertIn("{plans}", provider)
        simulation = live.split("fn SimulatorPage(", 1)[1].split("#[component]", 1)[0]
        shared = simulation.split("flight_plans: Some(rsx! {", 1)[1]
        self.assertEqual(shared.count("FlightSimPanel {"), 1)
        self.assertNotIn("PlaceEditor {", shared)
        self.assertEqual(shared.count("OverlayPreview {"), 1)
        plan = (DASHBOARD / "flight/flight_plans_view.rs").read_text()
        self.assertEqual(plan.count("PlaceEditor {}"), 1)
        self.assertTrue("PlaceEditor {" in view, "FlightForge has no location picker")
        self.assertNotIn("Station location and weather are unavailable.", view)
        for path in (DASHBOARD / "settings").rglob("*.rs"):
            self.assertNotIn("PlaceEditor {", path.read_text(), path.name)

    def test_map_never_submits_a_change_to_the_station(self):
        module = DASHBOARD / "map" / "place_preview"
        bodies = [p.read_text() for p in sorted(module.glob("*.rs"))]
        self.assertTrue(bodies, "no local picker")
        body = "\n".join(bodies)
        self.assertIn("station_fix::STATUS_PATH", body)
        for text in ["post_captured", "put_captured", "send_command", "station_positions",
                     "/api/fc/", "https://", "job.submit", "window.fetch(", "innerHTML"]:
            self.assertNotIn(text, body)
