package com.ubseds.gs26.wear.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The watch's Actions lock, the Actions screen layout and the map page's crown (same cases as ActionsLockTests.swift). */
class ActionsLockTest {
    /**
     * The map page: rotary input zooms (with or without cached tiles), no
     * scroll or position indicator is shown, and paging off it stays on the
     * 20 dp edge strips and the page dots.
     */
    @Test
    fun theMapPageRotaryZoomsWithNoScrollIndicator() {
        assertTrue(MapCrown.zoomsMap(PageKind.COMPASS))
        assertFalse(MapCrown.showsScrollIndicator(PageKind.COMPASS))
        for (kind in listOf(PageKind.ITEMS, PageKind.CYCLE, PageKind.VOICE, PageKind.DASHBOARD, PageKind.ACTIONS, "later")) {
            assertFalse(kind, MapCrown.zoomsMap(kind))
            assertTrue(kind, MapCrown.showsScrollIndicator(kind))
        }
        assertEquals(20.0, MapDrag.PAGE_EDGE, 0.0)
        assertEquals(MapDragRoute.PREVIOUS, MapDrag.route(5.0, 198.0, 40.0, 0.0))
        assertEquals(MapDragRoute.NEXT, MapDrag.route(190.0, 198.0, -40.0, 0.0))
        assertEquals(MapDragRoute.MAP, MapDrag.route(99.0, 198.0, 40.0, 0.0))
    }

    @Test
    fun startsLockedAndRelocksAfterSixtySeconds() {
        val lock = ActionsLock()
        // Every launch: locked, nothing but Abort can be sent.
        assertFalse(lock.isUnlocked(0))
        assertNull(lock.relocksInMs(0))
        assertEquals(ActionOutcome.REFUSED, commandGate(lock.isUnlocked(0), abort = false)?.outcome)
        assertNull(commandGate(lock.isUnlocked(0), abort = true))
        lock.unlock(1_000)
        assertTrue(lock.isUnlocked(1_000))
        assertNull(commandGate(lock.isUnlocked(1_000), abort = false))
        assertNull(commandGate(lock.isUnlocked(1_000), abort = true))
        assertEquals(60_000L, lock.relocksInMs(1_000))
        assertTrue(lock.isUnlocked(60_999))
        // 60 s after the unlock it is locked again by itself.
        assertFalse(lock.isUnlocked(61_000))
        assertNull(lock.relocksInMs(61_000))
        // A clock that went backwards locks rather than extends.
        lock.unlock(5_000)
        assertFalse(lock.isUnlocked(4_999))
    }

    @Test
    fun leavingTheScreenOrTheGlyphLocksAtOnce() {
        val lock = ActionsLock()
        lock.unlock(0)
        lock.lock()
        assertFalse(lock.isUnlocked(1))
        assertEquals(ActionOutcome.REFUSED, commandGate(false, abort = false)?.outcome)
        assertNull(commandGate(false, abort = true))
        assertEquals("Unlock actions?", ActionsLock.UNLOCK_TITLE)
    }

    @Test
    fun lockedButtonsShowTheLockAndAbortBypassesIt() {
        // Locked: every button but Abort is disabled with the lock badge, whatever the link says.
        val b = actionButton(false, ActionState(true), fresh = true, token = true, actionsUnlocked = false)
        assertFalse(b.enabled)
        assertTrue(b.locked)
        assertEquals(ActionsLock.LOCKED_NOTE, b.note)
        // Abort bypasses the lock: never dimmed, badged or asking to unlock,
        // even with the policy against it and stale data; Confirm live at once.
        val lockedAbort = actionButton(true, ActionState(false, "Fill in progress."), fresh = false, token = true, actionsUnlocked = false)
        assertTrue(lockedAbort.enabled)
        assertFalse(lockedAbort.locked)
        assertNotEquals(ActionsLock.LOCKED_NOTE, lockedAbort.note)
        assertEquals(ConfirmStyle.TAP, lockedAbort.confirm)
        for (abort in listOf(true, false)) {
            // Unlocked: exactly the rules without the lock.
            val open = actionButton(abort, ActionState(true), fresh = true, token = true, actionsUnlocked = true)
            assertTrue(open.enabled)
            assertFalse(open.locked)
        }
        // Abort, unlocked: never disabled by the policy or stale data; Confirm live at once.
        val abort = actionButton(true, ActionState(false, "Fill in progress."), fresh = false, token = true)
        assertTrue(abort.enabled)
        assertEquals(ConfirmStyle.TAP, abort.confirm)
        assertEquals(0L, ActionLayout.confirmArmDelayMs(true))
        // Disabled for another reason: that reason, no lock badge (unlocking would not help).
        val noAccount = actionButton(false, null, fresh = true, token = true, unavailable = "Sign in on the phone", actionsUnlocked = false)
        assertFalse(noAccount.enabled)
        assertFalse(noAccount.locked)
        assertEquals("Sign in on the phone", noAccount.note)
        // Abort is never disabled: pressable, and its press says why it was not sent.
        val abortNoAccount = actionButton(true, null, fresh = true, token = true, unavailable = "Sign in on the phone", actionsUnlocked = false)
        assertTrue(abortNoAccount.enabled)
        assertFalse(abortNoAccount.locked)
        assertEquals("Sign in on the phone", abortNoAccount.notSent)
    }

    @Test
    fun theLockIsNeverStoredOrSynced() {
        // A phone push naming the old switch's key changes nothing, and the
        // settings document never carries it.
        val snap = requireNotNull(Protocol.parseSnapshot("""{"v":1,"settings":{"version":4,"gs26_actions_enabled":true},"pages":[]}"""))
        WatchState().onSnapshot(snap, 1_000)
        assertFalse(ActionsLock().isUnlocked(1_000))
        assertFalse(Protocol.json.encodeToString(WatchSettings.serializer(), WatchSettings()).contains(ActionsLock.LEGACY_STORAGE_KEY))
        // No watch message can carry a command at all.
        for (json in listOf(Protocol.helloMessage(direct = true), Protocol.activityMessage(true, "actions"))) {
            assertFalse(json, json.contains("\"cmd\""))
            assertFalse(json, json.contains("command"))
        }
    }

    @Test
    fun aLoneAbortIsLargeButNotTheWholeAreaAndShortScreensGrow() {
        // A lone button: full width, as tall as a row of a two-row grid, centred.
        assertEquals(ActionGridLayout(1, 1, 51.5, 27.75), ActionGridLayout.of(ActionGridShape.SIX_UP, 1, 107.0))
        val six = ActionGridLayout.of(ActionGridShape.SIX_UP, 6, 107.0)
        assertEquals(2, six.columns)
        assertEquals(3, six.rows)
        assertEquals((107.0 - 2 * ActionTileMetrics.SPACING) / 3, six.rowHeight, 1e-9)
        // A short last screen keeps the two columns and has fewer, taller rows
        // that still fill the area: no empty space under the buttons.
        assertEquals(ActionGridLayout(2, 1, 107.0), ActionGridLayout.of(ActionGridShape.SIX_UP, 2, 107.0))
        assertEquals(ActionGridLayout(2, 2, 51.5), ActionGridLayout.of(ActionGridShape.SIX_UP, 3, 107.0))
        assertEquals(2, ActionGridLayout.of(ActionGridShape.SIX_UP, 4, 107.0).rows)
        assertEquals(six, ActionGridLayout.of(ActionGridShape.SIX_UP, 5, 107.0))
        assertEquals(51.5, ActionGridLayout.of(ActionGridShape.FOUR_UP, 3, 107.0).rowHeight, 1e-9)
        // Never below the one-line row.
        assertEquals(ActionTileMetrics.ROW_HEIGHT, ActionGridLayout.of(ActionGridShape.SIX_UP, 6, 10.0).rowHeight, 1e-9)
        assertEquals(0, ActionGridLayout.of(ActionGridShape.SIX_UP, 0, 107.0).rows)
        // Always two columns.
        assertEquals(listOf(ActionGridShape.SIX_UP, ActionGridShape.FOUR_UP), ActionGridShape.LADDER)
        assertTrue(ActionGridShape.LADDER.all { it.columns == 2 })
    }

    @Test
    fun anOddLastButtonSpansBothColumnsAtTheRowHeight() {
        val w = 180.0
        val sp = ActionTileMetrics.SPACING
        val half = (w - sp) / 2
        // Even pages: full rows of two, equal halves.
        for (count in listOf(2, 4, 6)) {
            val grid = ActionGridLayout.of(ActionGridShape.SIX_UP, count, 107.0)
            assertEquals("$count", (0 until count step 2).map { listOf(it, it + 1) }, grid.rowCells(count))
            for (t in grid.tiles(0.0, 0.0, w, count)) assertEquals("$count", half, t.width, 1e-9)
        }
        // Odd pages: the last button alone in its row, full width, as tall as the others.
        assertEquals(listOf(listOf(0, 1), listOf(2)), ActionGridLayout.of(ActionGridShape.SIX_UP, 3, 107.0).rowCells(3))
        assertEquals(listOf(listOf(0, 1), listOf(2, 3), listOf(4)), ActionGridLayout.of(ActionGridShape.SIX_UP, 5, 107.0).rowCells(5))
        assertEquals(listOf(listOf(0, 1), listOf(2)), ActionGridLayout.of(ActionGridShape.FOUR_UP, 3, 107.0).rowCells(3))
        for ((shape, count) in listOf(ActionGridShape.SIX_UP to 3, ActionGridShape.SIX_UP to 5, ActionGridShape.FOUR_UP to 3)) {
            val grid = ActionGridLayout.of(shape, count, 107.0)
            val tiles = grid.tiles(4.0, 10.0, w, count)
            assertEquals(count, tiles.size)
            val last = tiles.last()
            assertEquals(4.0, last.x, 1e-9)
            assertEquals(w, last.width, 1e-9)
            assertEquals(tiles[0].height, last.height, 1e-9)
            assertEquals(grid.rowHeight, last.height, 1e-9)
            assertEquals(10.0 + 107.0, last.maxY, 1e-9)
            for (t in tiles.dropLast(1)) assertEquals(half, t.width, 1e-9)
            for ((a, b) in tiles.zipWithNext()) if (a.y == b.y) assertEquals(sp, b.x - a.maxX, 1e-9)
            // Its name gets the full width's room.
            assertEquals(w - 2 * ActionTileMetrics.TEXT_INSET, grid.textWidth(w, 1), 1e-9)
            assertEquals(half - 2 * ActionTileMetrics.TEXT_INSET, grid.textWidth(w), 1e-9)
        }
        // A lone button (its own one-column layout) and none.
        val one = ActionGridLayout.of(ActionGridShape.SIX_UP, 1, 107.0)
        assertEquals(listOf(listOf(0)), one.rowCells(1))
        assertEquals(w, one.tiles(0.0, 0.0, w, 1).single().width, 1e-9)
        assertEquals(emptyList<List<Int>>(), ActionGridLayout.of(ActionGridShape.SIX_UP, 0, 107.0).rowCells(0))
        // Never more than the grid holds.
        assertEquals(listOf(listOf(0, 1), listOf(2, 3)), ActionGridLayout.of(ActionGridShape.FOUR_UP, 4, 107.0).rowCells(7))
    }

    /** Round Wear OS screens (dp): the `compass_layout` sizes in watch/test-vectors.json. */
    private val screens = listOf(192.0, 213.0, 227.0)

    /** The grid each face gets: 2 x 3 where its rows hold two lines of a name, else 2 x 2; the same on every screen. */
    private val expectedGrid = mapOf(192.0 to ActionGridShape.FOUR_UP, 213.0 to ActionGridShape.SIX_UP, 227.0 to ActionGridShape.SIX_UP)

    /**
     * The Apple Watch moved its Actions header beside the time; a round face
     * has no room there (it closes in at the top), so on every Wear face the
     * header stays the first row under the time, the grid spans the face's
     * width at the side margin and ends just above the page dots (or where
     * the face closes in).
     */
    @Test
    fun headerBesideTheTimeOnlyWhereTheFaceHasRoom() {
        for (size in screens) {
            assertFalse("$size dp", ActionsTabLayout.headerBesideTime(size))
            val layout = ActionsTabLayout.wear(size, 6, 400.0)
            assertTrue("$size dp", layout.lock.y >= layout.time.maxY)
            assertEquals("$size dp", ActionTileMetrics.SCREEN_MARGIN, layout.grid.x, 1e-9)
            assertEquals("$size dp", size - ActionTileMetrics.SCREEN_MARGIN, layout.grid.maxX, 1e-9)
            assertEquals("$size dp", ActionsTabLayout.gridBottom(size), layout.grid.maxY, 1e-9)
        }
    }

    /**
     * Nothing overlaps on any face, in either grid, short screens too, with one
     * button to a full screen: the lock glyph is in the header row with the
     * title (no row of its own), the buttons reach down to just above the
     * page dots (or where the face closes in), and a lone Abort is large but
     * not the whole area.
     */
    @Test
    fun nothingOverlapsOnAnyScreen() {
        for (size in screens) {
            val face = CompassScreen(size, size, round = true, safeTop = 0.0, safeBottom = 0.0)
            val area = ActionsTabLayout.area(size)
            assertEquals("$size dp", expectedGrid[size], area.shape)
            assertTrue("$size dp", area.wraps(area.shape))
            for (shape in ActionGridShape.LADDER.filter { area.usable(it) }) for (count in 1..shape.capacity) {
                // A long section title (cut to its room) and a short one.
                for (titleWidth in listOf(400.0, 40.0)) {
                    val layout = ActionsTabLayout.wear(size, count, titleWidth, shape)
                    val where = "$size dp, ${shape.columns}x${shape.rows}, $count buttons, title $titleWidth"
                    assertEquals(where, emptyList<Pair<String, String>>(), layout.overlaps())
                    assertEquals(where, count, layout.tiles.size)
                    // The header and every button lie inside the round face.
                    for ((name, r) in layout.parts().filter { it.first != "time" && it.first != "page dots" }) {
                        assertTrue("$name on $where", face.contains(r))
                    }
                    // The lock glyph shares the header row with the title, right before it.
                    assertEquals(where, layout.title.y, layout.lock.y, 0.0)
                    assertEquals(where, layout.title.height, layout.lock.height, 0.0)
                    assertTrue(where, layout.lock.maxX <= layout.title.x)
                    assertEquals(where, ActionTileMetrics.TAB_TOP_PADDING, layout.lock.y, 0.0)
                    assertTrue(where, layout.title.width > 0)
                    // The buttons' area: under the header, down to just above the
                    // page dots or the lowest row whose corners stay on the face.
                    assertEquals(where, ActionTileMetrics.TAB_CHROME_TOP, layout.grid.y, 1e-9)
                    assertEquals(where, ActionsTabLayout.gridBottom(size), layout.grid.maxY, 1e-9)
                    assertTrue(where, layout.pageDots.y - layout.grid.maxY >= 4 - 1e-9)
                    val r = size / 2
                    val half = r - ActionTileMetrics.SCREEN_MARGIN
                    val faceBottom = r + Math.sqrt(r * r - half * half)
                    assertTrue(where, layout.pageDots.y - layout.grid.maxY <= 4 + 1e-9 || layout.grid.maxY >= faceBottom - 1e-9)
                    for (t in layout.tiles) {
                        assertTrue(where, t.height >= ActionTileMetrics.ROW_HEIGHT - 1e-9)
                        assertTrue(where, t.y >= layout.grid.y - 1e-9 && t.maxY <= layout.grid.maxY + 1e-9)
                    }
                    if (count > 1) {
                        // Full or short, the buttons fill the area to its bottom in two columns.
                        assertEquals(where, layout.grid.maxY, layout.tiles.last().maxY, 1e-9)
                        assertEquals(where, layout.tiles[0].width, layout.tiles[1].width, 1e-9)
                        assertTrue(where, layout.tiles[0].width < layout.grid.width / 2)
                    }
                    if (count > 1 && count % 2 == 1) {
                        // An odd last button: both columns, the same row height.
                        val last = layout.tiles.last()
                        assertEquals(where, layout.grid.x, last.x, 1e-9)
                        assertEquals(where, layout.grid.width, last.width, 1e-9)
                        assertEquals(where, layout.tiles[0].height, last.height, 1e-9)
                    }
                    if (count == 1) {
                        // A lone Abort: full width, as tall as a row of a two-row grid, centred.
                        val abort = layout.tiles[0]
                        assertEquals(where, layout.grid.width, abort.width, 1e-9)
                        assertEquals(where, (layout.grid.height - ActionTileMetrics.SPACING) / 2, abort.height, 1e-9)
                        assertEquals(where, layout.grid.y + layout.grid.height / 2, abort.y + abort.height / 2, 1e-9)
                        assertTrue(where, abort.height < layout.grid.height * 0.6)
                        assertTrue(where, abort.height >= area.rowHeight(ActionGridShape.SIX_UP) - 1e-9)
                        assertTrue(where, abort.height >= 45)
                    }
                }
            }
        }
    }
}
