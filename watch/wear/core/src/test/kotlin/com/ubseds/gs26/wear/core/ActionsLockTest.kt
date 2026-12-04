package com.ubseds.gs26.wear.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The watch's Actions lock and the Actions screen layout (same cases as ActionsLockTests.swift). */
class ActionsLockTest {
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
        val noAccount = actionButton(true, null, fresh = true, token = true, unavailable = "Sign in on the phone", actionsUnlocked = false)
        assertFalse(noAccount.enabled)
        assertFalse(noAccount.locked)
        assertEquals("Sign in on the phone", noAccount.note)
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
    fun aLoneAbortFillsTheAreaAndSixFitInRows() {
        val one = ActionGridLayout.of(1, 107.0)
        assertEquals(1, one.columns)
        assertEquals(1, one.rows)
        assertEquals(107.0, one.rowHeight, 1e-9)
        val six = ActionGridLayout.of(6, 107.0)
        assertEquals(2, six.columns)
        assertEquals(3, six.rows)
        assertEquals((107.0 - 2 * ActionTileMetrics.SPACING) / 3, six.rowHeight, 1e-9)
        // Never below the one-line row, never more than three rows.
        assertEquals(ActionTileMetrics.ROW_HEIGHT, ActionGridLayout.of(6, 10.0).rowHeight, 1e-9)
        assertEquals(3, ActionGridLayout.of(9, 107.0).rows)
        assertEquals(0, ActionGridLayout.of(0, 107.0).rows)
    }

    /** Round Wear OS screens (dp): the `compass_layout` sizes in watch/test-vectors.json. */
    private val screens = listOf(192.0, 213.0, 227.0)

    @Test
    fun nothingOverlapsOnAnyScreen() {
        for (size in screens) {
            val face = CompassScreen(size, size, round = true, safeTop = 0.0, safeBottom = 0.0)
            for (count in 1..6) {
                // A long section title (cut to its room) and a short one.
                for (titleWidth in listOf(400.0, 40.0)) {
                    val layout = ActionsTabLayout.wear(size, count, titleWidth)
                    val where = "$size dp, $count buttons, title $titleWidth"
                    assertEquals(where, emptyList<Pair<String, String>>(), layout.overlaps())
                    assertEquals(where, count, layout.tiles.size)
                    // The header and every button lie inside the round face.
                    for ((name, r) in layout.parts().filter { it.first != "time" && it.first != "page dots" }) {
                        assertTrue("$name on $where", face.contains(r))
                    }
                    for (r in layout.tiles) assertTrue(where, r.height >= ActionTileMetrics.ROW_HEIGHT)
                    assertTrue(where, layout.title.width > 0)
                }
            }
        }
    }
}
