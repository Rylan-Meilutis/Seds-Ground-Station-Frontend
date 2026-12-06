"""The motor prediction view stays generic (docs/backend-contract.md).

Every label, unit, curve id, channel id and measured-source label comes from
the station's `motor_prediction` block: the view names no vehicle, board,
sensor or telemetry channel of its own, and the run kind control is the
station's `run_kind` setting rendered as a select (three options).
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VIEW = ROOT / "src/telemetry_dashboard/flight/motor_prediction_view.rs"
# Channel, board and vehicle names the station owns.
FORBIDDEN = re.compile(
    r"LOADCELL|KG1000|KG50|HTFP|COMBUSTION_CHAMBER|OX_TANK|PRESSURE_TRANSDUCER|SWEET|\bDAQ\b|\bFC\b|\bRF\b"
)


def source_without_tests(text):
    return text.split("#[cfg(test)]", 1)[0]


class MotorPredictionGeneric(unittest.TestCase):
    def test_the_view_names_no_station_channel(self):
        text = source_without_tests(VIEW.read_text(encoding="utf-8"))
        found = sorted(set(FORBIDDEN.findall(text)))
        self.assertEqual(found, [], f"motor_prediction_view.rs names {found}")

    def test_the_run_kind_is_the_stations_select(self):
        text = VIEW.read_text(encoding="utf-8")
        self.assertIn('RUN_KIND_ID: &str = "run_kind"', text)
        self.assertIn("SettingSelect", text)
        # Disabled with the reason when the account may not edit it.
        self.assertIn("data-run-kind-disabled", text)

    def test_hidden_curves_cost_nothing(self):
        # Mission Live draws its charts only while the panel is open.
        text = VIEW.read_text(encoding="utf-8")
        panel = text[text.index("fn MissionMotorPanel"):]
        self.assertIn("if is_open {", panel)
        self.assertLess(panel.index("if is_open {"), panel.index("overlay_charts("))


if __name__ == "__main__":
    unittest.main()
