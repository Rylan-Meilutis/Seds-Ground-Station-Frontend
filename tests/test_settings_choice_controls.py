"""Settings choice rule, source side: more than three options is a <select>.

The browser test tests/settings-choice-controls-browser.mjs walks every settings
page and counts choice buttons (aria-pressed). This test keeps the Client
and Ground Station settings sources honest so that walk sees every toggle:

* every chip-styled toggle (style switches on ``chip_selected``) says whether
  it is pressed (``aria_pressed`` / ``"aria-pressed"``);
* a ``for`` loop that renders chip toggles iterates a literal list of at most
  three entries (a longer or open-ended list is a select).

Named visual pickers are the exception: a grid whose every choice is its own
picture (the App icon artwork, the Theme colour previews). They are listed in
``VISUAL_PICKERS`` and carry ``data-visual-picker``, and each has its own
accessibility and layout tests.
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MAX_BUTTON_CHOICES = 3
CLIENT_SETTINGS = [
    "src/telemetry_dashboard/settings/layout_settings_tab.rs",
    "src/telemetry_dashboard/settings/app_icon_settings.rs",
    "src/telemetry_dashboard/settings/data_filter_settings.rs",
    "src/telemetry_dashboard/settings/history_settings.rs",
    "src/telemetry_dashboard/settings/tools_settings.rs",
    "src/telemetry_dashboard/settings/form_controls.rs",
    "src/telemetry_dashboard/live_activity/settings.rs",
    "src/telemetry_dashboard/watch_companion/settings_section.rs",
    "src/telemetry_dashboard/settings/account_settings.rs",
    "src/telemetry_dashboard/media/obs_source.rs",
    "src/telemetry_dashboard/recovery/searched_area_view.rs",
]
# Settings > Ground Station: the category list and the pages it opens.
STATION_SETTINGS = [
    "src/telemetry_dashboard/settings/station_settings.rs",
    "src/telemetry_dashboard/settings/station_parameters.rs",
    "src/telemetry_dashboard/settings/station_parameters/site/view.rs",
    "src/telemetry_dashboard/settings/station_settings/select_readout.rs",
    "src/telemetry_dashboard/settings/paired_settings.rs",
    "src/telemetry_dashboard/actions/actions_tab/mission_settings.rs",
    # The apogee planner's launch weather card (Settings > Ground Station > Flight).
    "src/telemetry_dashboard/flight/launch_weather.rs",
]
FLIGHTFORGE_SOURCES = [
    "src/telemetry_dashboard/flightforge/mod.rs",
    "src/telemetry_dashboard/flightforge/run_view.rs",
    "src/telemetry_dashboard/flightforge/catalog.rs",
    "src/telemetry_dashboard/flightforge/settings.rs",
]
CHECKLIST_SOURCES = [
    "src/telemetry_dashboard/checklists.rs",
    "src/telemetry_dashboard/checklists/read_only.rs",
]
# Dynamic catalogues use the shared threshold in RunChoice before emitting buttons.
SIMULATOR_SOURCES = [
    "src/telemetry_dashboard/flight/simulator_page.rs",
    "src/telemetry_dashboard/flight/sim_run_view.rs",
    "src/telemetry_dashboard/flight/flight_plans_view.rs",
]
REPLAY_DIAGRAM_SOURCES = [
    "src/telemetry_dashboard/replay/diagrams/mod.rs",
    "src/telemetry_dashboard/replay/workspace/player.rs",
    "src/telemetry_dashboard/replay/workspace/panes.rs",
]
# Named visual pickers (file, the loop's iterable): each choice is a picture.
VISUAL_PICKERS = {
    "src/telemetry_dashboard/settings/app_icon_settings.rs": "ICONS.iter().zip(PICTURES.iter())",  # inside keyed(...)
    "src/telemetry_dashboard/settings/theme_picker.rs": "choices.into_iter().enumerate()",
}
CLIENT_SETTINGS.append("src/telemetry_dashboard/settings/theme_picker.rs")
SETTINGS_SOURCES = REPLAY_DIAGRAM_SOURCES + CLIENT_SETTINGS + STATION_SETTINGS + FLIGHTFORGE_SOURCES + CHECKLIST_SOURCES
# Literal iterables known to have at most three entries.
SHORT_CONSTANTS = {"Mode::ALL": 3}


def button_blocks(text):
    """(start, body) for each ``button {`` element, body up to its first child text."""
    for match in re.finditer(r"\bbutton\s*\{", text):
        start = match.end()
        depth, index = 1, start
        while index < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[index], 0)
            index += 1
        yield match.start(), text[start:index]


def literal_len(iterable):
    iterable = iterable.strip()
    if iterable in SHORT_CONSTANTS:
        return SHORT_CONSTANTS[iterable]
    if iterable.startswith("[") and iterable.endswith("]"):
        inner = iterable[1:-1].strip()
        if not inner:
            return 0
        depth, count = 0, 1
        for char in inner:
            if char in "([{":
                depth += 1
            elif char in ")]}":
                depth -= 1
            elif char == "," and depth == 0:
                count += 1
        return count - (1 if inner.rstrip().endswith(",") else 0)
    return None


class SettingsChoiceControlsTest(unittest.TestCase):
    def test_rule_is_documented_where_controls_live(self):
        controls = (ROOT / "src/telemetry_dashboard/settings/form_controls.rs").read_text()
        self.assertIn(f"MAX_BUTTON_CHOICES: usize = {MAX_BUTTON_CHOICES}", controls)
        self.assertTrue((ROOT / "tests/settings-choice-controls-browser.mjs").exists())
        self.assertIn("const MAX=3", (ROOT / "tests/settings-choice-controls-browser.mjs").read_text())

    def test_visual_pickers_are_named_and_marked(self):
        for rel, iterable in VISUAL_PICKERS.items():
            text = (ROOT / rel).read_text()
            self.assertIn(iterable, text, rel)
            self.assertIn("gs26-settings-icon-grid", text, rel)
        browser = (ROOT / "tests/settings-choice-controls-browser.mjs").read_text()
        self.assertIn('[data-visual-picker="app-icon"],[data-visual-picker="theme"]', browser)
        self.assertIn('"data-visual-picker": "theme"', (ROOT / "src/telemetry_dashboard/settings/theme_picker.rs").read_text())

    def test_chip_toggles_say_whether_they_are_pressed(self):
        missing = []
        for rel in SETTINGS_SOURCES:
            text = (ROOT / rel).read_text()
            for start, body in button_blocks(text):
                if "chip_selected" in body or "chip(" in body:
                    if "aria_pressed" not in body and '"aria-pressed"' not in body:
                        missing.append(f"{rel}:{text.count(chr(10), 0, start) + 1}")
        self.assertEqual(missing, [], "chip toggles without aria-pressed")

    def test_looped_chip_toggles_have_at_most_three_options(self):
        too_many = []
        for rel in SETTINGS_SOURCES:
            text = (ROOT / rel).read_text()
            for loop in re.finditer(r"\bfor\s+\S.*?\s+in\s+(.+?)\s*\{\s*\n\s*button\s*\{", text):
                start = loop.end()
                body = text[start:start + 600]
                if "aria_pressed" not in body and '"aria-pressed"' not in body:
                    continue
                if rel in VISUAL_PICKERS and VISUAL_PICKERS[rel] in loop.group(1):
                    # Each choice is a picture (artwork, colour preview), not a text chip.
                    continue
                length = literal_len(loop.group(1))
                if length is None or length > MAX_BUTTON_CHOICES:
                    too_many.append(f"{rel}:{text.count(chr(10), 0, loop.start()) + 1}: {loop.group(1).strip()}")
        self.assertEqual(too_many, [], "use a select for more than three options")

    def test_simulator_choices_share_the_button_limit_and_render_complete_labels(self):
        page, runs, plans = [(ROOT / f).read_text() for f in SIMULATOR_SOURCES]
        self.assertIn("fn RunChoice(", page)
        choice = page.split("fn RunChoice(", 1)[1].split("fn page_header(", 1)[0]
        self.assertIn("(1..=MAX_BUTTON_CHOICES).contains(&options.len())", choice)
        self.assertIn("aria_pressed:", choice)
        self.assertIn("choice_chip_style(", choice)
        self.assertIn("gs26-sim-caption", choice)
        self.assertIn("select {", choice)
        for form, fields in ((runs, ("motor_model", "fill_by", "preset")),
                             (plans, ("kind", "motor_model", "fill_mode", "weather_source"))):
            for field in fields:
                with self.subTest(field=field):
                    self.assertRegex(form, rf'RunChoice\s*\{{[^{{}}]*field:\s*"{field}"')

    def test_simulation_labels_stay_on_data_and_off_the_two_form_headings(self):
        page, runs, _ = [(ROOT / f).read_text() for f in SIMULATOR_SOURCES]
        header = page.split("fn page_header(", 1)[1].split("#[component]", 1)[0]
        self.assertNotIn("sim_badge(", header)
        self.assertNotRegex(runs, r'"Run a simulation"\s*}\s*\{sim_badge\(')
        self.assertIn('"data-sim-label"', runs)
        self.assertIn('"{sr::LABEL}"', runs)
        self.assertIn("sim_badge(&", runs)

    def test_ground_station_pages_use_the_shared_controls(self):
        # The station's own choice and number fields are the shared SettingSelect /
        # NumberWithUnit, so they look and name themselves like Client settings.
        for rel in [
            "src/telemetry_dashboard/settings/station_settings.rs",
            "src/telemetry_dashboard/settings/station_parameters.rs",
            "src/telemetry_dashboard/actions/actions_tab/mission_settings.rs",
        ]:
            text = (ROOT / rel).read_text()
            self.assertNotRegex(text, r"\bselect\s*\{", rel + ": use form_controls::SettingSelect")
            self.assertNotRegex(text, r'r#type\s*:\s*"number"', rel + ": use form_controls::NumberWithUnit")
        browser = (ROOT / "tests/settings-choice-controls-browser.mjs").read_text()
        self.assertIn("Back to all Ground Station settings", browser)

    def test_literal_lengths(self):
        self.assertEqual(literal_len('[("client", "Client"), ("station", "Ground Station")]'), 2)
        self.assertEqual(literal_len("Mode::ALL"), 3)
        self.assertIsNone(literal_len("TELEMETRY_HISTORY_PRESET_MINUTES"))


if __name__ == "__main__":
    unittest.main()
