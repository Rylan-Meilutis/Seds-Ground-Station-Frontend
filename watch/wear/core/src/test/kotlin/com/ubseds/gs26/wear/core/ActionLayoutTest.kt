package com.ubseds.gs26.wear.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The same vectors as WatchCore ActionLayoutTests.swift. */
class ActionLayoutTest {
    private fun action(cmd: String, section: String? = null, confirm: ActionConfirm? = null) =
        PageAction(cmd = cmd, label = "$cmd label", abort = cmd == "Abort", section = section, confirm = confirm)

    @Test
    fun gridPagesHoldSixAndStartANewPageForEachSection() {
        val safety = listOf(action("Abort", "Safety / Abort"))
        val fill = (1..8).map { action("Fill$it", "Fill system") }
        val fc = (1..2).map { action("Fc$it", "Flight computer") }
        val pages = actionGridPages(safety + fill + fc)
        assertEquals(listOf(1, 6, 2, 2), pages.map { it.actions.size })
        assertEquals(listOf("Safety / Abort", "Fill system 1/2", "Fill system 2/2", "Flight computer"), pages.map { it.title })
        assertEquals(listOf(0, 1, 2, 3), pages.map { it.id })
        assertTrue(pages.all { it.actions.size <= ActionLayout.PER_GRID_PAGE })
        // No sections (older phone): plain pages of six titled "Actions".
        val plain = actionGridPages((1..7).map { action("A$it") })
        assertEquals(listOf("Actions 1/2", "Actions 2/2"), plain.map { it.title })
        assertTrue(actionGridPages(emptyList()).isEmpty())
    }

    /**
     * Round Wear OS screens (dp) the Actions tab must fit: the
     * `compass_layout` screens in watch/test-vectors.json.
     */
    private val screens = listOf("192 dp" to 192.0, "213 dp" to 213.0, "227 dp" to 227.0)

    /**
     * The names a station sends to the watch, by Actions-tab section (the
     * GroundStation26 layouts and `layout/normalize.rs`, watch-eligible
     * sections only), in the station's order (the same lists as
     * ActionLayoutTests.swift).
     */
    private val sections = listOf(
        "Safety / Abort" to listOf("Abort"),
        "Sequences & launch" to listOf(
            "Start fill", "Pause fill", "Cancel fill", "Nitrogen test", "Turbocharge", "Valve self-test",
            "Reset T-clock", "Continue fill",
        ),
        "Fill system" to listOf("Fill Lines", "Dump", "Pilot", "Vent", "Nitrogen", "Nitrous"),
        "Flight computer" to listOf(
            "Postinit", "State +1", "State -1", "Reinit Sensors", "Reinit Barometer", "Reinit IMU", "Disable IMU",
            "Kalman: stop", "Kalman: reset", "Kalman: start (HITL)", "Retry FC SD",
        ),
        "AV bay" to listOf("AV Bay Underglow", "Flight Buzzer"),
        "Recovery / reset" to listOf("Reset flight state to Idle"),
        "Ground test" to listOf("Dry-run", "Exit ground test"),
    )

    /** Other names from the repo's fixtures and layouts. */
    private val otherNames = listOf(
        "Custom dry valve check", "Deploy parachute", "Expand parachute", "Arm", "Ignite", "Fill lines", "Enable IMU",
    )

    private val allNames get() = sections.flatMap { it.second } + otherNames

    private fun sectionActions() = sections.flatMap { (section, names) ->
        names.map { PageAction(cmd = it, label = it, abort = it == "Abort", section = section) }
    }

    /**
     * One grid per face, the same on every screen of every section (no mix
     * of one- and two-column screens): 2 x 3 on 213 and 227 dp, whose rows
     * hold two lines of a name, 2 x 2 on 192 dp.
     */
    @Test
    fun everyScreenOfAWatchHasTheSameTwoColumnGrid() {
        val all = sectionActions()
        val expected = mapOf(192.0 to ActionGridShape.FOUR_UP, 213.0 to ActionGridShape.SIX_UP, 227.0 to ActionGridShape.SIX_UP)
        for ((name, size) in screens) {
            val area = ActionsTabLayout.area(size)
            val shape = area.shape
            assertEquals(name, expected[size], shape)
            assertTrue(name, area.lines(shape) >= ActionGridArea.WRAP_LINES)
            val pages = actionGridPages(all, area)
            assertTrue(name, pages.all { it.shape == shape && it.actions.size <= shape.capacity })
            assertEquals(name, all.map { it.cmd }, pages.flatMap { it.actions }.map { it.cmd })
            val fc = pages.filter { it.section == "Flight computer" }
            assertEquals(name, (11 + shape.capacity - 1) / shape.capacity, fc.size)
            assertEquals(name, listOf("Abort"), pages[0].actions.map { it.cmd })
            assertEquals(name, sections.size, pages.map { it.section }.toSet().size)
        }
        // The names never pick the grid.
        val odd = listOf(PageAction(cmd = "X", label = "Supercalifragilisticexpialidocious", section = "X"), PageAction(cmd = "A", label = "A", section = "X"))
        assertEquals(ActionGridShape.SIX_UP, actionGridPages(odd, ActionsTabLayout.area(213.0))[0].shape)
        // The list rows (dashboard, cards) are at least as tall as the grid's.
        assertTrue(ActionTileMetrics.LIST_ROW_HEIGHT >= ActionTileMetrics.ROW_HEIGHT)
    }

    /**
     * No cut names: on every face every station name is whole; one that does
     * not fit wrapped at spaces shrinks, never below the minimum scale, and
     * the lock badge never costs a name its size.
     */
    @Test
    fun everyNameIsWholeInsideItsButtonOnEveryScreen() {
        assertTrue("one line plus its insets fits the fixed row", ActionTileMetrics.lineFitsRow)
        for ((name, size) in screens) {
            val area = ActionsTabLayout.area(size)
            for (label in allNames) for (locked in listOf(false, true)) {
                val text = area.text(label, area.shape, locked)
                val where = "$label on $name${if (locked) ", locked" else ""}"
                assertFalse(where, text.truncated)
                assertTrue(where, text.scale >= ActionTileMetrics.MINIMUM_SCALE - 1e-9)
                assertTrue(where, text.width <= area.textWidth(area.shape) + 1e-9)
                assertEquals(where, area.text(label, area.shape).scale, text.scale, 1e-9)
                if (!locked) assertFalse(where, text.badge)
            }
        }
        // 213 and 227 dp: "Reinit Barometer" is two lines at full size.
        for (size in listOf(213.0, 227.0)) {
            val area = ActionsTabLayout.area(size)
            assertEquals(1.0, area.text("Reinit Barometer", area.shape).scale, 0.0)
            assertEquals(2, ActionTileMetrics.wrappedLines("Reinit Barometer", area.textWidth(area.shape)))
        }
    }

    /** A short last screen: fewer, taller rows, and a name gets the lines its taller row holds. */
    @Test
    fun aShortLastScreenGrowsItsRows() {
        val area = ActionsTabLayout.area(213.0)
        val two = ActionGridLayout.of(area.shape, 2, area.height)
        assertEquals(1, two.rows)
        assertEquals(area.height, two.rowHeight, 1e-9)
        assertEquals(ActionTileMetrics.MAX_LINES, two.lines)
        val text = ActionTileText.tile("Exit ground test", two.textWidth(area.width), two.lines, locked = true)
        assertEquals(1.0, text.scale, 0.0)
        assertTrue(text.badge)
    }

    /** A name no button holds whole at the minimum scale is flagged, never cut by the model; the grid does not change for it. */
    @Test
    fun aNameTooLongForAnyButtonIsFlaggedNotCut() {
        val area = ActionGridArea(150.0, 130.0)
        assertEquals(ActionGridShape.SIX_UP, area.shape)
        val text = area.text("Supercalifragilisticexpialidocious", area.shape)
        assertTrue(text.truncated)
        assertEquals(ActionTileMetrics.MINIMUM_SCALE, text.scale, 0.0)
        assertEquals(2, ActionTileMetrics.wrappedLines("Reinit Barometer", 70.0))
        assertNull(ActionTileMetrics.wrappedLines("Supercalifragilisticexpialidocious", 70.0))
        assertEquals(1, ActionTileMetrics.lines(25.0))
        assertEquals(2, ActionTileMetrics.lines(38.0))
        assertEquals(ActionTileMetrics.MAX_LINES, ActionTileMetrics.lines(200.0))
        assertEquals(38.0, ActionTileMetrics.rowHeight(2), 1e-9)
        assertEquals(ActionGridShape.FOUR_UP, ActionGridArea(150.0, 100.0).shape)
    }

    @Test
    fun confirmTextShowsTheExactCommandAndTheStationsText() {
        val confirm = ActionConfirm("Stop the filter?", "The FC stops its Kalman filter.", "Stop filter")
        val text = ConfirmText.of(action("KalmanStop", confirm = confirm))
        assertEquals("Sends KalmanStop", text.command)
        assertEquals("KalmanStop label", text.label)
        assertEquals("Stop the filter?", text.title)
        assertEquals("The FC stops its Kalman filter.", text.message)
        assertEquals("Stop filter", text.button)
        val plain = ConfirmText.of(action("Dump"))
        assertNull(plain.title)
        assertNull(plain.message)
        assertEquals("Send", plain.button)
        assertEquals("ABORT", ConfirmText.of(action("Abort")).button)
    }

    @Test
    fun abortConfirmIsLiveAtOnceOthersWaitOutADoubleTap() {
        assertEquals(0L, ActionLayout.confirmArmDelayMs(abort = true))
        assertTrue(ActionLayout.confirmArmDelayMs(abort = false) > 0)
        assertTrue(ActionLayout.confirmArmDelayMs(abort = false) < 1_000)
        assertEquals(6_000L, ActionLayout.CONFIRM_TIMEOUT_MS)
        assertEquals(4_000L, ActionLayout.RESULT_SHOW_MS)
    }

    @Test
    fun movedAndAddable() {
        assertEquals(listOf("b", "a", "c"), moved(listOf("a", "b", "c"), "a", 1))
        assertEquals(listOf("c", "a", "b"), moved(listOf("a", "b", "c"), "c", -5))
        assertEquals(listOf("a", "b", "c"), moved(listOf("a", "b", "c"), "x", 1))
        assertEquals(listOf("a", "c"), addableEntries(listOf("a", "b", "c"), { it }, current = listOf("b"), limit = 3))
        assertEquals(emptyList<String>(), addableEntries(listOf("a", "b", "c"), { it }, current = listOf("a", "b"), limit = 2))
    }

    @Test
    fun pagesDecodeTheirKindsActionLimits() {
        val many = (1..10).joinToString(",") { """{"cmd":"C$it","section":"Fill system"}""" }
        val json = """
        {"v":1,"pages":[{"id":"dashboard","kind":"dashboard","title":"Dashboard","items":["altitude"],"actions":[$many]},
                        {"id":"actions","kind":"actions","title":"Actions","items":[],"actions":[$many]},
                        {"id":"flight","kind":"items","title":"Flight","items":["altitude"],"actions":[$many]}]}
        """
        val s = requireNotNull(Protocol.parseSnapshot(json))
        assertEquals(listOf(PageKind.DASHBOARD, PageKind.ACTIONS, PageKind.ITEMS), s.pages.map { it.kind })
        assertEquals(
            listOf(WatchSettings.MAX_DASHBOARD_ACTIONS, 10, WatchSettings.MAX_PAGE_ACTIONS),
            s.pages.map { it.actions.size },
        )
        assertEquals("Fill system", s.pages[1].actions[0].section)
        assertNull(s.pages[1].actions[0].confirm)
    }

    @Test
    fun dashboardResolvesToTheStationDefaultsUntilArranged() {
        val json = """
        {"v":1,
         "pages":[{"id":"actions","kind":"actions","title":"Actions","items":[],
                   "actions":[{"cmd":"Abort","abort":true,"section":"Safety / Abort"},
                              {"cmd":"Dump","section":"Fill system","confirm":{"title":"Dump?","message":"Opens it.","button":"Dump"}}]}],
         "catalog":{"pages":[{"id":"dashboard","kind":"dashboard","title":"Dashboard","items":["altitude","velocity"],"actions":[{"cmd":"Abort","abort":true}]},
                             {"id":"actions","kind":"actions","title":"Actions","items":[],"actions":[{"cmd":"Abort","abort":true},{"cmd":"Dump"},{"cmd":"Vent"}]},
                             {"id":"flight","kind":"items","title":"Flight","items":["altitude"]}]}}
        """
        val snap = requireNotNull(Protocol.parseSnapshot(json))
        val catalog = snap.catalog.pages
        var settings = WatchSettings(pages = listOf("dashboard", "actions", "flight").map { PageSetting(it, true) })
        var pages = resolvedPages(settings, catalog, snap.pages)
        assertEquals(listOf("altitude", "velocity"), pages[0].items)
        assertEquals(listOf("Abort"), pages[0].actions.map { it.cmd })
        // The Actions page lists the catalog's actions but the hidden ones,
        // with the published confirmation text.
        assertEquals(listOf("Abort", "Dump", "Vent"), pages[1].actions.map { it.cmd })
        assertEquals("Dump", pages[1].actions[1].confirm?.button)
        assertEquals(listOf("Abort", "Dump"), resolvedPages(settings.withActionHidden("Vent", true), catalog, snap.pages)[1].actions.map { it.cmd })
        // The user's arrangement replaces the defaults; a highlight added on
        // the watch resolves from the catalog before the phone echoes it.
        settings = settings.setPageItems("dashboard", listOf("velocity", "velocity"))
        settings = settings.setDashboardActions(listOf("Dump", "Vent", "Nope"))
        pages = resolvedPages(settings, catalog, snap.pages)
        assertEquals(listOf("velocity"), pages[0].items)
        assertEquals(listOf("Dump", "Vent"), pages[0].actions.map { it.cmd })
        assertEquals("Dump?", pages[0].actions[0].confirm?.title)
        // Emptied: back to the defaults. An items page never empties.
        settings = settings.setPageItems("dashboard", emptyList()).setPageItems("flight", emptyList())
        assertEquals(emptyList<String>(), settings.pages[0].items)
        assertEquals(listOf("altitude", "velocity"), resolvedPages(settings, catalog, snap.pages)[0].items)
        assertEquals(emptyList<String>(), settings.pages[2].items) // unchanged (was the catalog default)
    }

    @Test
    fun dataCardsKeepTheirSlotsAmongOtherPages() {
        var settings = WatchSettings(
            pages = listOf("dashboard", "flight", "propulsion", "actions", "health", "compass").map { PageSetting(it, true) },
        )
        settings = settings.arrangePages(listOf("health", "flight"), among = setOf("flight", "propulsion", "health"))
        assertEquals(listOf("dashboard", "health", "flight", "actions", "propulsion", "compass"), settings.pages.map { it.id })
        assertEquals(listOf(true, true, true, true, false, true), settings.pages.map { it.enabled })
    }

    @Test
    fun watchShowsDashboardAndActionsPages() {
        val snap = Snapshot(
            v = 1,
            pages = listOf(Page("dashboard", PageKind.DASHBOARD), Page("actions", PageKind.ACTIONS), Page("flight", PageKind.ITEMS)),
        )
        assertEquals(listOf("dashboard", "actions", "flight"), WatchState(snap, 0).pages().map { it.id })
        assertTrue(PageKind.DASHBOARD in PageKind.KNOWN && PageKind.ACTIONS in PageKind.KNOWN)
    }

    @Test
    fun resumeSaysUpdatingForTenSecondsWhileThePhoneOrStationCanAnswer() {
        val lost = ConnectionStatus(
            phone = StatusLine("Phone not reachable · last update 2m 05s ago", StatusTone.ALERT),
            station = null,
            openPhoneApp = true,
            direct = StatusLine("Direct link: polling", StatusTone.WAITING),
        )
        val shown = Resume.status(lost, resumedAtMs = 1_000, nowMs = 5_000, hasSnapshot = true, canAnswer = true, ageMs = 125_000)
        assertEquals(StatusLine("Updating · last data 2m 05s ago", StatusTone.WAITING), shown.phone)
        assertEquals(false, shown.openPhoneApp)
        assertNull(shown.direct)
        // After the grace period, without anyone to answer, or never backgrounded: unchanged.
        assertEquals(lost, Resume.status(lost, 1_000, 1_000 + Resume.GRACE_MS, true, true, 125_000))
        assertEquals(lost, Resume.status(lost, 1_000, 5_000, true, canAnswer = false, ageMs = 125_000))
        assertEquals(lost, Resume.status(lost, null, 5_000, true, true, 125_000))
        val fresh = lost.copy(phone = StatusLine("Via phone · updated 1s ago", StatusTone.OK))
        assertEquals(fresh, Resume.status(fresh, 1_000, 5_000, true, true, 1_000))
    }
}
