"""One page until the watch is synced, every status message said once, and
the phone's offline data without commands (docs/watch-companion.md "Before
the watch is synced", "Watch tabs").

The logic is unit-tested in both watch cores against the `watch_setup`
vectors (WatchSetupTests.swift, WatchSetupTest.kt); these checks pin the
view wiring, which the Swift side cannot run on Linux.
"""

import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APPLE = ROOT / "watch/apple/GS26Watch"
SWIFT_CORE = ROOT / "watch/apple/WatchCore/Sources/WatchCore"
WEAR_APP = ROOT / "watch/wear/app/src/main/kotlin/com/ubseds/gs26/wear"
WEAR_CORE = ROOT / "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core"
MESSAGES = [
    "Open the GS app on your phone",
    "Waiting for the phone app",
    "Connect the phone app to a ground station",
    "Sign in on your phone",
    "Waiting for the ground station",
]
OFFLINE = "No ground station · offline data"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def block(source: str, start: str) -> str:
    """From `start` to the next top-level declaration."""
    begin = source.index(start)
    rest = source[begin + len(start):]
    end = re.search(r"\n(?:struct|private fun|fun|@Composable|/\*\*|///|extension) ", rest)
    return start + (rest[: end.start()] if end else rest)


class Messages(unittest.TestCase):
    def test_both_cores_say_the_same(self):
        swift = read(SWIFT_CORE / "Status.swift")
        kotlin = read(WEAR_CORE / "Status.kt")
        for text in MESSAGES + [OFFLINE]:
            self.assertIn(text, swift + kotlin.replace("ConnectionStatus.OPEN_PHONE_APP", ""), text)
        self.assertNotIn("Demo data (offline preview)", swift + kotlin)

    def test_vectors_cover_every_state(self):
        cases = json.loads(read(ROOT / "watch/test-vectors.json"))["watch_setup"]
        states = {c["setup"] for c in cases}
        self.assertEqual(
            states,
            {None, "open_phone_app", "waiting_for_phone", "connect_station", "sign_in", "waiting_for_station"},
        )
        # Explore offline / a replay file is synced (shown with the banner).
        fresh_demo = [c for c in cases if c["snapshot"] and c["snapshot"]["mode"] == "demo" and c["age_ms"] <= 15000]
        self.assertTrue(fresh_demo)
        self.assertTrue(all(c["setup"] is None for c in fresh_demo))


class SinglePage(unittest.TestCase):
    def test_apple_shows_only_the_setup_page_until_synced(self):
        root = read(APPLE / "RootView.swift")
        content = block(root, "@ViewBuilder private var content")
        self.assertIn("if let setup {\n            SetupPage(setup: setup)\n        } else {\n            TabView", content)
        # Sync lost: the tabs start on the Dashboard next time.
        self.assertIn("if setup != nil { selection = Self.statusTag }", root)
        self.assertIn("WatchSetup.of(snapshot: snapshot", read(APPLE / "PhoneLink.swift"))

    def test_wear_shows_only_the_setup_screen_until_synced(self):
        app = read(WEAR_APP / "ui/WatchApp.kt")
        setup_at = app.index("setup != null -> SetupScreen(")
        self.assertLess(setup_at, app.index("else -> MainPager("))
        self.assertIn("WatchSetup.of(", app)
        self.assertIn("Resume.active(", app)

    def test_setup_page_has_no_page_dots(self):
        dashboard = read(APPLE / "DashboardTab.swift")
        self.assertIn(".fullScreenList(pageDots: false)", block(dashboard, "struct SetupPage"))
        wear = read(WEAR_APP / "ui/Dashboard.kt")
        self.assertIn("fullScreenListPadding(pageDots = false)", block(wear, "fun SetupScreen"))


class LastKnown(unittest.TestCase):
    def test_setup_page_shows_only_aged_alert_level_items(self):
        apple = block(read(APPLE / "DashboardTab.swift"), "struct SetupPage")
        self.assertIn("LastKnownAlertsCard(nowMs: now)", apple)
        self.assertNotIn("AlertsCard()", apple)
        card = block(read(APPLE / "DashboardTab.swift"), "struct LastKnownAlertsCard")
        self.assertIn("lastKnownAlertsTitle(ageMs:", card)
        wear = block(read(WEAR_APP / "ui/Dashboard.kt"), "fun SetupScreen")
        self.assertIn("lastKnownAlertsCard(state, setup, now)", wear)
        self.assertNotIn("alertsCard(state)", wear)

    def test_apple_setup_page_reaches_settings(self):
        page = block(read(APPLE / "DashboardTab.swift"), "struct SetupPage")
        self.assertIn(".sheet(isPresented: $settingsOpen) { SettingsView() }", page)

    def test_apple_selection_follows_the_shown_tabs(self):
        root = read(APPLE / "RootView.swift")
        self.assertIn("selection = keptSelection(selection, shown: tabOrder, home: Self.statusTag)", root)
        self.assertNotIn(".onChange(of: link.pages.map(\\.id))", root)

    def test_reachability_reaches_the_setup_state(self):
        self.assertIn("phoneReachable: phoneReachable", read(APPLE / "PhoneLink.swift"))
        self.assertIn("phoneReachable,\n", read(WEAR_APP / "ui/WatchApp.kt"))
        self.assertIn("phoneReachable = reachable", read(WEAR_APP / "StatusTileService.kt"))

    def test_search_hidden_on_offline_data(self):
        self.assertIn("searchSectionShown(", read(APPLE / "RootView.swift"))
        self.assertIn("searchSectionShown(", read(WEAR_APP / "ui/Dashboard.kt"))


class NoRepeats(unittest.TestCase):
    def test_alerts_card_has_only_flagged_items(self):
        apple = block(read(APPLE / "DashboardTab.swift"), "struct AlertsCard")
        wear = block(read(WEAR_APP / "ui/Dashboard.kt"), "private fun ScalingLazyListScope.alertsCard")
        for card in (apple, wear):
            self.assertIn("alertRows(", card)
            self.assertNotIn("status.phone", card)
            self.assertNotIn("status.station", card)
            self.assertNotIn("status.direct", card)

    def test_status_card_no_longer_repeats_the_open_phone_hint(self):
        self.assertNotIn("openPhoneAppText)", read(APPLE / "DashboardTab.swift"))
        self.assertNotIn("Text(ConnectionStatus.OPEN_PHONE_APP", read(WEAR_APP / "ui/Dashboard.kt"))


class OfflineData(unittest.TestCase):
    def test_no_commands_on_offline_data(self):
        self.assertIn("commandFreePages", read(APPLE / "PhoneLink.swift"))
        self.assertIn("offline: isOfflineData(link.snapshot)", read(APPLE / "RootView.swift"))
        for name in ("DashboardTab.swift", "DataTab.swift"):
            self.assertIn("link.shownPages", read(APPLE / name), name)
        self.assertIn("commandFreePages(pages())", read(WEAR_CORE / "WatchState.kt"))
        self.assertIn("state.shownPages()", read(WEAR_APP / "ui/Dashboard.kt"))

    def test_banner_says_offline_not_demo(self):
        sources = [read(p) for p in APPLE.glob("*.swift")] + [read(p) for p in (WEAR_APP / "ui").glob("*.kt")]
        for source in sources:
            self.assertNotIn('"DEMO"', source)


if __name__ == "__main__":
    unittest.main()
