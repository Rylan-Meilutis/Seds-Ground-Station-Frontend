"""New lists take their keys from `list_keys::keyed`.

Two rows with the same key stop the app (a release build when the list
changes), and names from a station can repeat. The helper numbers a repeated name and otherwise keeps a key with its row.

BEFORE counts the keys each file had when the helper came: fixed tables, the
app's own ids, remount keys and lists not changed yet. A count may only fall.
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KEY = re.compile(r'\bkey:\s*(?:"((?:[^"\\]|\\.)*)"|format!)')
# `for (row_key, row) in ...keyed(...)`, then `key: "{row_key}"`.
HELPER = re.compile(r"for \((\w+_key), .*?list_keys::keyed\(")

BEFORE = {
    "app.rs": 1,
    "app_connect_page.rs": 2,
    "app_replay_launch.rs": 1,
    "telemetry_dashboard/actions/actions_tab.rs": 7,
    "telemetry_dashboard/actions/gse_panel/configuration.rs": 1,
    "telemetry_dashboard/admin/admin_console.rs": 1,
    "telemetry_dashboard/admin/host_power_admin.rs": 1,
    "telemetry_dashboard/admin/station_positions_admin.rs": 2,
    "telemetry_dashboard/boards/board_abort_readiness.rs": 1,
    "telemetry_dashboard/boards/daq_dac_panel.rs": 1,
    "telemetry_dashboard/boards/sd_board_download.rs": 1,
    "telemetry_dashboard/calibration/calibration_tab/rezero.rs": 1,
    "telemetry_dashboard/calibration/calibration_tab.rs": 3,
    "telemetry_dashboard/checklists.rs": 1,
    "telemetry_dashboard/dashboard_component.rs": 15,
    "telemetry_dashboard/dashboard_transport/notifications/notification_owner_tests.rs": 1,
    "telemetry_dashboard/data/custom_dashboard/editor.rs": 3,
    "telemetry_dashboard/data/custom_dashboard/special_cards.rs": 1,
    "telemetry_dashboard/data/custom_dashboard/telemetry_card.rs": 2,
    "telemetry_dashboard/data/custom_dashboard.rs": 1,
    "telemetry_dashboard/data/data_tab/panels.rs": 3,
    "telemetry_dashboard/data/data_tab/summary.rs": 1,
    "telemetry_dashboard/data/data_tab.rs": 1,
    "telemetry_dashboard/data/live_ingest_status.rs": 1,
    "telemetry_dashboard/data/raw_streams_tab.rs": 1,
    "telemetry_dashboard/firmware/dac_sim_patch.rs": 3,
    "telemetry_dashboard/firmware/firmware_recorded.rs": 1,
    "telemetry_dashboard/firmware/firmware_sim_panel.rs": 6,
    "telemetry_dashboard/flight/apogee_planner.rs": 12,
    "telemetry_dashboard/flight/burn_report_view.rs": 4,
    "telemetry_dashboard/flight/fire_archive_view.rs": 4,
    "telemetry_dashboard/flight/flight_plans_view.rs": 2,
    "telemetry_dashboard/flight/flight_review_view.rs": 9,
    "telemetry_dashboard/flight/igt_view.rs": 5,
    "telemetry_dashboard/flight/motor_prediction_view.rs": 7,
    "telemetry_dashboard/flight/prediction_accuracy_view.rs": 8,
    "telemetry_dashboard/flight/sim_charts.rs": 13,
    "telemetry_dashboard/flight/sim_run_view.rs": 14,
    "telemetry_dashboard/flight/sim_weather_settings.rs": 9,
    "telemetry_dashboard/flight/simulator_page.rs": 2,
    "telemetry_dashboard/flight/simulator_weather.rs": 4,
    "telemetry_dashboard/live_diagrams/mod.rs": 2,
    "telemetry_dashboard/live_diagrams/render.rs": 3,
    "telemetry_dashboard/map/map_tab/layers_sheet.rs": 2,
    "telemetry_dashboard/media/stream_rundown.rs": 1,
    "telemetry_dashboard/media/stream_switcher.rs": 11,
    "telemetry_dashboard/network/network_topology_tab/render.rs": 1,
    "telemetry_dashboard/network/network_topology_tab.rs": 2,
    "telemetry_dashboard/page_layout/info_panels.rs": 1,
    "telemetry_dashboard/page_layout/layout_editor.rs": 8,
    "telemetry_dashboard/page_layout/layout_targets.rs": 4,
    "telemetry_dashboard/page_layout/workspace.rs": 2,
    "telemetry_dashboard/recording/board_sd_upload.rs": 4,
    "telemetry_dashboard/recording/recording_diagnostics_view.rs": 1,
    "telemetry_dashboard/recording/recording_download/views.rs": 3,
    "telemetry_dashboard/recording/recording_store_view.rs": 9,
    "telemetry_dashboard/recording/report_studio.rs": 1,
    "telemetry_dashboard/recovery/recovery_search_view.rs": 1,
    "telemetry_dashboard/recovery/searched_area_view.rs": 1,
    "telemetry_dashboard/replay/offline_preview.rs": 1,
    "telemetry_dashboard/replay/recorded_media_view.rs": 3,
    "telemetry_dashboard/replay/saved_replay.rs": 7,
    "telemetry_dashboard/safety/about_safety.rs": 4,
    "telemetry_dashboard/safety/proximity_lock_view.rs": 2,
    "telemetry_dashboard/sequence/sequence_progress_host.rs": 1,
    "telemetry_dashboard/settings/data_filter_settings.rs": 1,
    "telemetry_dashboard/settings/device_pairing.rs": 1,
    "telemetry_dashboard/settings/form_controls.rs": 1,
    "telemetry_dashboard/settings/info_modal.rs": 1,
    "telemetry_dashboard/settings/layout_settings_tab.rs": 2,
    "telemetry_dashboard/settings/paired_settings.rs": 2,
    "telemetry_dashboard/settings/station_parameters/tests.rs": 1,
    "telemetry_dashboard/settings/station_parameters.rs": 1,
    "telemetry_dashboard/settings/station_settings.rs": 3,
    "telemetry_dashboard/version_page.rs": 1,
    "telemetry_dashboard/watch_companion/layout_target.rs": 4,
    "telemetry_dashboard/watch_companion/settings_section.rs": 3,
}

# `for note in notes { p { key: "{note}" } }`: the whole row is its own key, so two
# equal texts are two equal keys. Never for a new list, whatever BEFORE allows.
ROW = re.compile(r'\bfor &?(\w+) in ([^\n]*)')
# These were there. No entry is a warning or an error text; a list of one value
# ([...]), of fixed texts and a range of numbers are not searched.
ROW_BEFORE = {
    "telemetry_dashboard/data/custom_dashboard/editor.rs": ["section"],
    "telemetry_dashboard/firmware/firmware_sim_panel.rs": ["name"],
    "telemetry_dashboard/flight/igt_view.rs": ["note"],
    "telemetry_dashboard/flight/sim_run_view.rs": ["l"],
    "telemetry_dashboard/page_layout/info_panels.rs": ["id"],
    "telemetry_dashboard/page_layout/layout_targets.rs": ["id"],
    "telemetry_dashboard/recording/recording_store_view.rs": ["file"],
    "telemetry_dashboard/replay/saved_replay.rs": ["v"],
    "telemetry_dashboard/safety/proximity_lock_view.rs": ["name"],
    "telemetry_dashboard/settings/data_filter_settings.rs": ["param"],
    "telemetry_dashboard/watch_companion/layout_target.rs": ["id", "id", "id", "id"],
}


def row_keys(text):
    """Loop variables that are the whole key of their own row."""
    found = []
    for m in KEY.finditer(text):
        name = re.fullmatch(r"\{(\w+)\}", m.group(1) or "")
        loops = [loop for loop in ROW.finditer(text, max(0, m.start() - 900), m.start())
                 if name and loop.group(1) == name.group(1)]
        if loops and not re.match(r"\[|\d+\.\.", loops[-1].group(2)):
            found.append(name.group(1))
    return found


def own_keys(text):
    """Keys with a value in them that do not come from the helper."""
    helped = {"{" + name + "}" for name in HELPER.findall(text)}
    return [
        m.group(0)
        for m in KEY.finditer(text)
        if m.group(1) is None or ("{" in m.group(1) and m.group(1) not in helped)
    ]


class ListKeys(unittest.TestCase):
    def test_new_lists_use_the_helper(self):
        now = {}
        for path in sorted((ROOT / "src").rglob("*.rs")):
            if keys := own_keys(path.read_text()):
                now[path.relative_to(ROOT / "src").as_posix()] = keys
        for name, keys in now.items():
            with self.subTest(file=name):
                self.assertLessEqual(
                    len(keys), BEFORE.get(name, 0),
                    f"use crate::telemetry_dashboard::list_keys::keyed for the new list: {keys}")
        for name, count in BEFORE.items():
            with self.subTest(file=name):
                self.assertEqual(len(now.get(name, [])), count, "fewer keys: lower the number in BEFORE")

    def test_no_text_is_the_key_of_its_own_row(self):
        now = {path.relative_to(ROOT / "src").as_posix(): keys
               for path in sorted((ROOT / "src").rglob("*.rs")) if (keys := row_keys(path.read_text()))}
        self.assertEqual(now, ROW_BEFORE, "use list_keys::keyed; take a changed list out of ROW_BEFORE")

    def test_the_scan_sees_a_text_as_key(self):
        warnings = 'for w in plan.iter().flat_map(|p| p.warnings.iter()) {\n p { key: "{w}", "{w}" } }'
        self.assertEqual(row_keys(warnings), ["w"])
        self.assertEqual(row_keys('for s in ["1", "2"] { option { key: "{s}" } }'), [])
        self.assertEqual(row_keys('for i in 0..2_usize { div { key: "{i}" } }'), [])

    def test_the_scan_sees_a_list_without_the_helper(self):
        self.assertEqual(len(own_keys('for e in rows { div { key: "{e.source}" } }')), 1)
        self.assertEqual(own_keys(
            'for (e_key, e) in list_keys::keyed(rows, |e| e.id.clone()) { div { key: "{e_key}" } }'), [])


if __name__ == "__main__":
    unittest.main()
