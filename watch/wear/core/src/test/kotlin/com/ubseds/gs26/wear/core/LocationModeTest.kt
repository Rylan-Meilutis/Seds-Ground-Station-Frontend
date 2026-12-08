package com.ubseds.gs26.wear.core

import com.ubseds.gs26.wear.core.LocationMode.Mode
import com.ubseds.gs26.wear.core.LocationMode.State
import org.junit.Assert.assertEquals
import org.junit.Test

/** The location mode switches on the fixes' speed (LocationModeTests.swift checks the same cases). */
class LocationModeTest {
    private fun run(visible: Boolean, vararg fixes: Pair<Long, Double?>, from: State = State()): State =
        fixes.fold(from) { s, (t, v) -> LocationMode.next(s, visible, v, t) }

    @Test
    fun offWhileNoLocationViewIsOnScreen() {
        assertEquals(State(Mode.OFF), run(false, 0L to 3.0))
        assertEquals(State(Mode.OFF), LocationMode.next(State(Mode.MOVING, 5L), false, 2.0, 10L))
    }

    @Test
    fun aVisibleViewStartsStillAndAWalkSwitchesToMoving() {
        assertEquals(State(Mode.STILL), run(true, 0L to null))
        assertEquals(State(Mode.STILL), run(true, 0L to 0.0))
        assertEquals("between the thresholds stays still", State(Mode.STILL), run(true, 0L to 0.6))
        assertEquals(State(Mode.MOVING), run(true, 0L to 0.0, 1_000L to 1.2))
    }

    @Test
    fun movingDropsToStillOnlyAfterTwentySecondsSlow() {
        val moving = State(Mode.MOVING)
        // A short pause (a crossing) keeps the fast fixes.
        assertEquals(State(Mode.MOVING, 0L), run(true, 0L to 0.1, 10_000L to 0.0, 19_999L to 0.2, from = moving))
        assertEquals(State(Mode.STILL), run(true, 0L to 0.1, 10_000L to 0.0, 20_000L to 0.2, from = moving))
        // Walking again ends the slow run.
        assertEquals(State(Mode.MOVING, 30_000L), run(true, 0L to 0.1, 15_000L to 1.0, 30_000L to 0.1, from = moving))
        // A speed in between also ends it.
        assertEquals(State(Mode.MOVING), run(true, 0L to 0.1, 10_000L to 0.6, from = moving))
    }

    @Test
    fun aFixWithoutASpeedKeepsTheMode() {
        assertEquals(State(Mode.MOVING, 4L), LocationMode.next(State(Mode.MOVING, 4L), true, null, 100_000L))
        assertEquals(State(Mode.MOVING, 4L), LocationMode.next(State(Mode.MOVING, 4L), true, Double.NaN, 100_000L))
        assertEquals(State(Mode.MOVING, 4L), LocationMode.next(State(Mode.MOVING, 4L), true, -1.0, 100_000L))
    }
}
