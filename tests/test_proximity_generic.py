"""The proximity lock code holds no command names: the station decides which
commands the lock gates and which always run (GroundStation26
docs/proximity-lock.md), and the app renders only the lists it serves.
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SAFETY = ROOT / "src" / "telemetry_dashboard" / "safety"
# The proximity code itself, not its unit tests (which use placeholder names).
SOURCES = [
    SAFETY / "proximity_lock.rs",
    SAFETY / "proximity_lock_view.rs",
    SAFETY / "proximity_native.rs",
]
# Station command names (GroundStation26 `client_command_names`) that the
# lock can gate or always allows.
COMMANDS = [
    "Abort", "CancelFill", "PauseFill", "StartFill", "ContinueFillSequence",
    "NitrogenTest", "ValveSelfTest", "Turbocharge", "Postinit",
    "AdvanceFlightState", "IgtLivePyro", "KalmanStart", "Launch",
    "GroundStationLaunch", "IgniterSequence", "Igniter", "Nitrogen", "Nitrous",
    "Pilot", "NitrogenClose", "NitrousClose", "Dump", "NormallyOpen",
]


class ProximityIsGeneric(unittest.TestCase):
    def test_no_command_names_in_the_proximity_code(self):
        for path in SOURCES:
            text = path.read_text(encoding="utf-8")
            for name in COMMANDS:
                # A quoted name is a command literal; a bare CamelCase name
                # would be an enum or a match arm on commands.
                self.assertNotIn(f'"{name}"', text, f"{path.name} names {name}")
                if len(name) > 6 and name not in {"Nitrogen"}:
                    self.assertIsNone(
                        re.search(rf"\b{name}\b", text),
                        f"{path.name} names {name}",
                    )

    def test_the_lists_come_from_the_station_status(self):
        model = (SAFETY / "proximity_lock.rs").read_text(encoding="utf-8")
        for field in ["blocked_commands", "allowed_commands", "gateable_commands", "exempt_commands"]:
            self.assertIn(f"pub {field}:", model)

    def test_no_permanent_badge(self):
        view = (SAFETY / "proximity_lock_view.rs").read_text(encoding="utf-8")
        self.assertNotIn("data-proximity-banner", view)
        self.assertNotIn("PROXIMITY LOCK", view)


if __name__ == "__main__":
    unittest.main()
