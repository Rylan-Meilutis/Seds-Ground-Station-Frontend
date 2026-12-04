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
     * The longest action names a station sends, from the repo's fixtures
     * (the same list as ActionLayoutTests.swift): layout labels from
     * tests/cold-flow-sequence-placement-browser.mjs and
     * tests/pinned-control-layout-browser.mjs, and commands from
     * tests/fixtures/backend-contract/action-policy/get.json, which the watch
     * shows as the name when the layout gives no label.
     */
    private val longNames = listOf(
        "Legacy custom Cold Flow", "Custom dry valve check", "ToggleAvBayUnderglow",
        "ContinueFillSequence", "ToggleFlightBuzzer", "Deploy parachute", "Expand parachute",
    )

    /** Command names with no space: the only names that may shrink (never cut). */
    private val commandNames = setOf("ToggleAvBayUnderglow", "ContinueFillSequence", "ToggleFlightBuzzer")

    /** Labels of the station's own layouts (GroundStation26 backend/layout JSON files), the longest ones and the flight computer's. */
    private val stationNames = listOf(
        "Ground station control", "Reinit threshold 50", "Abort threshold 250", "Start DB Last 2 Min",
        "Consecutive Samples", "Revoke Monitor Alt", "Reinit Barometer", "Monitor Altitude", "Reset Launch LED",
        "AV Bay Underglow", "Evaluation Relax", "Launch Btn -> GS", "Deploy Parachute", "Expand Parachute",
        "Validate Measms", "Reinit Sensors", "Flight Buzzer", "Igniter Seq", "Disable IMU", "Enable IMU",
        "State +1", "State -1", "Postinit",
    )

    /** The flight computer's section (the screen with "Reinit Barometer"). */
    private val flightComputer = listOf(
        "Reinit Sensors", "Reinit Barometer", "Enable IMU", "Disable IMU", "Deploy Parachute",
        "Expand Parachute", "Flight Buzzer", "AV Bay Underglow", "State +1", "State -1",
    )

    /** Everyday names (docs/api-examples/layout.full.json and the demo station's layout): full size on every screen. */
    private val shortNames = listOf("Abort", "Arm", "Ignite", "Dump", "Vent", "Nitrogen", "Nitrous", "Fill lines")

    /**
     * No cut names: on every face, every name gets a grid in which it is
     * whole, at the fixed font size for every label a station lays out; only
     * a command name with no space may shrink, never below the minimum
     * scale, and none is cut short.
     */
    @Test
    fun everyNameIsWholeInsideItsButtonOnEveryScreen() {
        assertTrue("one line plus its insets fits the fixed row", ActionTileMetrics.lineFitsRow)
        for ((name, size) in screens) {
            val area = ActionsTabLayout.area(size)
            assertTrue(name, area.usable(ActionGridShape.SIX_UP))
            for (label in longNames + stationNames + shortNames) {
                val shape = area.shape(listOf(label))
                val text = ActionTileText.layout(label, area.textWidth(shape), ActionTileMetrics.lines(area.rowHeight(shape)))
                val where = "$label on $name"
                assertTrue(where, area.usable(shape))
                assertFalse(where, text.truncated)
                assertTrue(where, text.scale >= ActionTileMetrics.MINIMUM_SCALE)
                assertTrue(where, text.width <= area.textWidth(shape) + 1e-9)
                if (label !in commandNames) {
                    assertEquals(where, 1.0, text.scale, 0.0)
                    assertTrue(where, area.fits(listOf(label), shape))
                }
            }
            // Everyday names: six to a screen.
            assertEquals(name, ActionGridShape.SIX_UP, area.shape(shortNames))
        }
        // The list rows (dashboard, cards) are at least as tall as the grid's.
        assertTrue(ActionTileMetrics.LIST_ROW_HEIGHT >= ActionTileMetrics.ROW_HEIGHT)
    }

    /**
     * The flight computer's screen: six only where "Reinit Barometer" and the
     * rest fit whole, fewer and larger buttons on the smallest face, never a
     * cut name.
     */
    @Test
    fun flightComputerScreensShowEveryNameWhole() {
        val actions = flightComputer.map { PageAction(cmd = it, label = it, section = "Flight computer") }
        val expected = mapOf(192.0 to ActionGridShape(2, 2), 213.0 to ActionGridShape.SIX_UP, 227.0 to ActionGridShape.SIX_UP)
        for ((name, size) in screens) {
            val area = ActionsTabLayout.area(size)
            val pages = actionGridPages(actions, area)
            val shape = pages[0].shape
            assertEquals(name, expected[size], shape)
            assertTrue(name, pages.all { it.shape == shape && it.actions.size <= shape.capacity })
            assertEquals(name, (actions.size + shape.capacity - 1) / shape.capacity, pages.size)
            assertEquals(name, flightComputer, pages.flatMap { it.actions }.map { it.cmd })
            assertTrue(name, area.fits(flightComputer, shape))
        }
        // The old single-line 2 x 3 grid could not show it whole on the smallest face.
        assertTrue(ActionTileText.layout("Reinit Barometer", 192.0).scale < 1.0)
        // A lone Abort keeps its own screen; sections never share one.
        val safety = listOf(PageAction(cmd = "Abort", label = "Abort", abort = true, section = "Safety / Abort"))
        val pages = actionGridPages(safety + actions, ActionsTabLayout.area(192.0))
        assertEquals(listOf("Abort"), pages[0].actions.map { it.cmd })
        assertEquals("Flight computer", pages[1].section)
    }

    /** A name no grid shows whole goes to the last grid with tall enough rows. */
    @Test
    fun aNameNoGridFitsGetsTheLargestButtons() {
        val area = ActionGridArea(150.0, 130.0)
        assertEquals(ActionGridShape.SIX_UP, area.shape(listOf("Abort", "Dump")))
        assertEquals(ActionGridShape(1, 2), area.shape(listOf("Supercalifragilisticexpialidocious")))
        assertEquals(2, ActionTileMetrics.wrappedLines("Reinit Barometer", 70.0))
        assertNull(ActionTileMetrics.wrappedLines("Supercalifragilisticexpialidocious", 70.0))
        assertEquals(1, ActionTileMetrics.lines(25.0))
        assertEquals(2, ActionTileMetrics.lines(38.0))
        assertEquals(ActionTileMetrics.MAX_LINES, ActionTileMetrics.lines(200.0))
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
