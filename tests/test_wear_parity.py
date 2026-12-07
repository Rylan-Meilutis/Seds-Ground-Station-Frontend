"""Wear OS parity with the Apple Watch tabs, Actions tab, layout editor and
link robustness (docs/watch-companion.md "Watch tabs", "Wear OS tabs").

The Kotlin itself is compiled and unit-tested by Gradle (watch/wear); these
checks pin the safety- and parity-relevant wiring next to the Swift checks
in test_watch_actions_layout.py.
"""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WEAR = ROOT / "watch/wear"
APP = WEAR / "app/src/main/kotlin/com/ubseds/gs26/wear"
CORE = WEAR / "core/src/main/kotlin/com/ubseds/gs26/wear/core"
CORE_TESTS = WEAR / "core/src/test/kotlin/com/ubseds/gs26/wear/core"
SWIFT_CORE = ROOT / "watch/apple/WatchCore/Sources/WatchCore"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


class Core(unittest.TestCase):
    def test_dashboard_and_actions_pages_are_shown(self):
        self.assertNotIn("APPLE_ONLY", read(CORE / "Protocol.kt"))
        self.assertNotIn("APPLE_ONLY", read(CORE / "WatchState.kt"))
        self.assertIn("val KNOWN = setOf(ITEMS, CYCLE, COMPASS, VOICE, DASHBOARD, ACTIONS)", read(CORE / "Protocol.kt"))

    def test_action_layout_mirrors_watchcore(self):
        kotlin = read(CORE / "ActionLayout.kt")
        swift = read(SWIFT_CORE / "ActionLayout.swift")
        self.assertIn("public let actionsPerGridPage = 6", swift)
        self.assertIn("const val PER_GRID_PAGE = 6", kotlin)
        self.assertIn("confirmTimeoutMs: Int64 = 6_000", swift)
        self.assertIn("CONFIRM_TIMEOUT_MS = 6_000L", kotlin)
        self.assertIn("resultShowMs: Int64 = 4_000", swift)
        self.assertIn("RESULT_SHOW_MS = 4_000L", kotlin)
        # Abort's Confirm is live at once; everything else waits out a double tap.
        self.assertIn("abort ? 0 : 500", swift)
        self.assertIn("if (abort) 0L else 500L", kotlin)
        settings = read(CORE / "Settings.kt")
        for limit in ["MAX_DASHBOARD_ACTIONS = 6", "MAX_ACTIONS_PAGE_ACTIONS = 64", "MAX_PAGE_ACTIONS = 2"]:
            self.assertIn(limit, settings)
        for helper in ["fun setPageItems(", "fun setDashboardActions(", "fun arrangePages("]:
            self.assertIn(helper, settings)

    def test_core_tests_use_the_swift_vectors(self):
        tests = read(CORE_TESTS / "ActionLayoutTest.kt")
        for vector in ['"Safety / Abort", "Fill system 1/2", "Fill system 2/2", "FC"',
                       '"Stop the filter?", "The FC stops its Kalman filter.", "Stop filter"',
                       '"dashboard", "health", "flight", "actions", "propulsion", "compass"']:
            self.assertIn(vector, tests)


class Actions(unittest.TestCase):
    def test_only_confirm_sends_and_abort_is_never_slowed(self):
        source = read(APP / "ui/Actions.kt")
        # One sender: the confirm step's send, guarded by the arm delay.
        self.assertEqual(source.count("ctx.link.direct.send("), 1)
        self.assertIn("if (!armed || sending || result != null || open?.cmd != action.cmd) return@send", source)
        self.assertIn("ActionLayout.confirmArmDelayMs(action.abort)", source)
        self.assertIn("ConfirmText.of(", source)
        self.assertIn("enabled = armed && state.enabled && !sending", source)
        # Haptics on send and on the answer; auto-collapse.
        for needle in ["Haptics.Kind.CLICK", "Haptics.Kind.SUCCESS", "Haptics.Kind.FAILURE", "Haptics.Kind.RETRY",
                       "ActionLayout.CONFIRM_TIMEOUT_MS", "ActionLayout.RESULT_SHOW_MS"]:
            self.assertIn(needle, source)
        # The section's grid per screen (at most six), paged vertically, never scrolling.
        self.assertIn("VerticalPager", source)
        self.assertIn("actionGridPages(page.actions, ActionsTabLayout.area(size))", source)
        self.assertIn("shape = screen.shape,", source)

    def test_disabled_buttons_open_the_step_but_never_send(self):
        source = read(APP / "ui/Actions.kt")
        send = source[source.index("val send: (PageAction) -> Unit"):source.index("Box(modifier)")]
        self.assertIn("if (!ctx.state(action).enabled) return@send", send)
        self.assertLess(send.index("if (!ctx.state(action).enabled) return@send"), send.index("ctx.link.direct.send("))

    def test_buttons_show_whole_names_in_fixed_rows(self):
        """Like the Apple Watch: the name only, whole, wrapped at spaces on the
        lines its row holds, at the size core ActionTileText gives (smaller
        only for a name that does not fit otherwise), in rows of fixed height,
        so text never overlaps; text in dp so the system font size changes
        nothing; the reason is shown by the confirm step (core
        ActionTileMetrics, ActionGridArea, ActionLayoutTest). One two-column
        grid per face, the same on every screen."""
        source = read(APP / "ui/Actions.kt")
        tile = source[source.index("private fun ActionTile("):source.index("/** The expanded step:")]
        # The name, and the phone's state badge on its own line only where it
        # costs the name nothing (core ActionTileText.tile stateBadge).
        self.assertEqual(tile.count("Text("), 2)
        self.assertIn("BasicText(\n                    action.title,", tile)
        self.assertIn("maxLines = if (look.badge != null) maxOf(1, lines - 1) else lines", tile)
        self.assertIn("actionTileLook(action.colourRole, state", tile)
        self.assertIn("lines: Int = 1", tile)
        self.assertIn("ActionTileMetrics.MINIMUM_SCALE", tile)
        self.assertIn("size.dp.toSp()", tile)
        self.assertIn("look.lockBadge && (fit?.badge ?: true)", tile)
        self.assertNotIn("FONT_SIZE.sp", tile)
        self.assertNotIn("state.note", tile.split(".semantics {")[0])
        self.assertNotIn("enabled = state.enabled", tile)
        grid = source[source.index("fun ActionsGrid("):source.index("private fun ActionTile(")]
        self.assertIn("ActionGridLayout.of(shape, actions.size, maxHeight.value.toDouble())", grid)
        self.assertIn("padding(top = grid.top.dp)", grid)
        self.assertIn("ActionTileText.tile(action.title, room, grid.lines, state.locked, live?.badge)", grid)
        self.assertIn("grid.lines, text) { tap(action) }", grid)
        self.assertIn("Row(Modifier.fillMaxWidth().height(grid.rowHeight.dp)", grid)
        self.assertIn("Modifier.weight(1f).height(LIST_ROW_HEIGHT)", grid)
        self.assertNotIn("heightIn(", source)
        core = read(CORE / "ActionLayout.kt")
        for needle in ["object ActionTileMetrics", "data class ActionTileText", "const val MINIMUM_SCALE = 0.75",
                       "fun tile(label: String, room: Double, lines: Int, locked: Boolean)", "val shape = area.shape"]:
            self.assertIn(needle, core)
        tests = read(CORE_TESTS / "ActionLayoutTest.kt")
        self.assertIn('listOf("192 dp" to 192.0, "213 dp" to 213.0, "227 dp" to 227.0)', tests)
        for name in ["fun everyNameIsWholeInsideItsButtonOnEveryScreen()", "fun everyScreenOfAWatchHasTheSameTwoColumnGrid()",
                     "fun aShortLastScreenGrowsItsRows()", "assertFalse(where, text.truncated)"]:
            self.assertIn(name, tests)
        # The same one-grid rule and lone-Abort rule as WatchCore.
        lock = read(CORE / "ActionsLock.kt")
        self.assertIn("val LADDER = listOf(SIX_UP, FOUR_UP)", lock)
        self.assertIn("public static let ladder = [ActionGridShape.sixUp, ActionGridShape.fourUp]",
                      read(SWIFT_CORE / "ActionsLock.swift"))
        self.assertIn("const val WRAP_LINES = 2", lock)
        self.assertIn("val row = max(minRow, (height - ActionTileMetrics.SPACING) / 2)", lock)
        self.assertIn("val rows = min(maxOf(1, shape.rows), (count + columns - 1) / columns)", lock)
        self.assertIn("const val MAX_LINES = 3", core)
        self.assertIn("public static let maxLines = 3", read(SWIFT_CORE / "ActionLayout.swift"))
        lock_tests = read(CORE_TESTS / "ActionsLockTest.kt")
        for needle in ["assertEquals(where, layout.title.y, layout.lock.y, 0.0)",
                       "assertTrue(where, abort.height < layout.grid.height * 0.6)",
                       "fun aLoneAbortIsLargeButNotTheWholeAreaAndShortScreensGrow()"]:
            self.assertIn(needle, lock_tests)

    def test_lock_is_locked_on_every_launch_and_never_stored(self):
        core = read(CORE / "ActionsLock.kt")
        self.assertIn("@Volatile private var unlockedAtMs: Long? = null", core)
        self.assertIn("const val RELOCK_AFTER_MS = 60_000L", core)
        tests = read(CORE_TESTS / "ActionsLockTest.kt")
        for name in ["fun startsLockedAndRelocksAfterSixtySeconds()", "fun lockedButtonsShowTheLockAndAbortBypassesIt()",
                     "fun nothingOverlapsOnAnyScreen()", "fun theLockIsNeverStoredOrSynced()"]:
            self.assertIn(name, tests)
        # The tab's context has no default that could unlock actions.
        self.assertIn("    val actionsUnlocked: Boolean,\n", read(APP / "ui/Actions.kt"))
        # Only the unlock prompt unlocks; nothing else (no phone push,
        # settings sync or migration) knows the lock.
        for path in sorted(APP.rglob("*.kt")):
            source = read(path)
            if path.name == "Actions.kt":
                self.assertEqual(source.count("ctx.link.direct.unlockActions()"), 2, path.name)
            elif path.name != "DirectLink.kt":
                self.assertNotIn("unlockActions(", source, path.name)
            self.assertNotIn("gs26_actions_enabled", source, path.name)
        direct = read(APP / "DirectLink.kt")
        self.assertIn("remove(ActionsLock.LEGACY_STORAGE_KEY)", direct)
        for path in sorted(CORE.glob("*.kt")):
            if path.name != "ActionsLock.kt":
                self.assertNotIn("gs26_actions_enabled", read(path), path.name)
        self.assertFalse((CORE_TESTS / "ActionsSwitchTest.kt").exists())

    def test_wear_tiles_come_straight_from_the_station_into_the_cache(self):
        link = read(APP / "PhoneLink.kt")
        fetch = link[link.index("suspend fun fetchMissingTiles("):]
        fetch = fetch[:fetch.index("\n    }\n")]
        self.assertNotIn("Direct.shouldPoll(", fetch)
        self.assertIn("tiles.put(key, bytes", fetch)

    def test_no_hold_to_confirm_or_separate_confirm_screen_left(self):
        source = read(APP / "ui/Actions.kt") + read(APP / "ui/WatchApp.kt")
        self.assertNotIn("HoldToConfirm", source)
        self.assertNotIn("ActionConfirmScreen", source)


class ActionLabels(unittest.TestCase):
    def test_a_missing_label_is_never_a_raw_identifier(self):
        """The phone and both watches show the station's label, else the
        command name made readable ("ContinueFillSequence" -> "Continue fill"),
        checked against the shared `action_label` vectors on all three."""
        import json
        vectors = json.loads(read(ROOT / "watch/test-vectors.json"))
        cases = {(c["cmd"], c["label"]): c["text"] for c in vectors["action_label"]}
        self.assertEqual(cases[("ContinueFillSequence", "")], "Continue fill")
        self.assertEqual(cases[("ContinueFillSequence", "ContinueFillSequence")], "Continue fill")
        swift = read(SWIFT_CORE / "Protocol.swift")
        self.assertIn("public func actionDisplayLabel(cmd: String, label: String) -> String", swift)
        self.assertIn('label = actionDisplayLabel(cmd: cmd, label: c.soft(.label, ""))', swift)
        kotlin = read(CORE / "Protocol.kt")
        self.assertIn("fun actionDisplayLabel(cmd: String, label: String): String", kotlin)
        self.assertIn("val title: String get() = actionDisplayLabel(cmd, label)", kotlin)
        rust = read(ROOT / "src/telemetry_dashboard/watch_companion/actions.rs")
        self.assertIn("pub fn display_label(cmd: &str, label: &str) -> String", rust)
        self.assertIn("a.label = display_label(&a.cmd, &a.label);", rust)
        self.assertIn('vectors["action_label"]', rust)
        self.assertIn("action_label", read(CORE_TESTS / "ActionLabelVectorsTest.kt"))
        self.assertIn("testActionLabelVectors",
                      read(ROOT / "watch/apple/WatchCore/Tests/WatchCoreTests/ActionLayoutTests.swift"))


class Editor(unittest.TestCase):
    def test_editor_has_no_checkboxes_or_order_numbers(self):
        source = read(APP / "ui/LayoutEditor.kt")
        for banned in ["ToggleChip", "Checkbox", "Switch(", "withIndex()", "forEachIndexed"]:
            self.assertNotIn(banned, source)
        for needle in ["moved(ids, id, steps)", "addableEntries(", "Save $what?", "Discard changes", "Keep editing",
                       "setPageItems(", "setDashboardActions(", "arrangePages("]:
            self.assertIn(needle, source)
        settings = read(APP / "ui/SettingsScreen.kt")
        self.assertNotIn("togglePage(", settings)
        self.assertNotIn("movePage(", settings)


class Link(unittest.TestCase):
    def test_link_is_kept_up_on_screen_ambient_and_in_background_work(self):
        activity = read(APP / "MainActivity.kt")
        self.assertIn("AmbientLifecycleObserver", activity)
        self.assertIn("link.onScreen(true)", activity)
        manifest = read(WEAR / "app/src/main/AndroidManifest.xml")
        self.assertIn("android.permission.WAKE_LOCK", manifest)
        link = read(APP / "PhoneLink.kt")
        self.assertIn("sendActivity(foreground = true)", link)
        self.assertIn("ACTIVITY_PERIOD_MS = 15_000L", link)
        for service in ["voice/VoiceService.kt", "SearchTrackService.kt"]:
            source = read(APP / service)
            self.assertIn("PhoneLink.get(this).start()", source.replace("link.start()", "PhoneLink.get(this).start()"))
            self.assertIn("Ongoing.notification(", source)
        self.assertIn("OngoingActivity.Builder", read(APP / "Ongoing.kt"))

    def test_resume_says_updating_for_ten_seconds(self):
        status = read(CORE / "Status.kt")
        self.assertIn("GRACE_MS = 10_000L", status)
        self.assertIn('"Updating · last data ${Format.age(ageMs.coerceAtLeast(0))} ago"', status)
        self.assertIn("Resume.status(", read(APP / "ui/WatchApp.kt"))

    def test_voice_redials_after_twelve_seconds_and_rebuilds_audio(self):
        self.assertIn("SILENCE_MS = 12_000L", read(CORE / "Voice.kt"))
        engine = read(APP / "voice/VoiceEngine.kt")
        self.assertIn("now - lastHeard > Voice.SILENCE_MS", engine)
        self.assertIn("registerAudioDeviceCallback", engine)
        self.assertIn("AudioFocusRequest", engine)
        self.assertIn("sessionLock.withLock", engine)
        self.assertIn("never keep a second socket", engine)


class Generic(unittest.TestCase):
    def test_no_crew_in_user_visible_wear_text(self):
        for path in sorted(APP.rglob("*.kt")):
            for literal in re.findall(r'"([^"\\]*(?:\\.[^"\\]*)*)"', read(path)):
                self.assertNotRegex(literal.lower(), r"\bcrew\b(?!_radio)", f"{path.name}: {literal}")


if __name__ == "__main__":
    unittest.main()
