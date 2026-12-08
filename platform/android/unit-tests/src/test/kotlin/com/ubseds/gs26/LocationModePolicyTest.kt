package com.ubseds.gs26

import com.ubseds.gs26.LocationModePolicy.Mode
import com.ubseds.gs26.LocationModePolicy.State
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LocationModePolicyTest {
    private fun run(visible: Boolean, vararg fixes: Pair<Long, Double?>, from: State = State()): State =
        fixes.fold(from) { s, (t, v) -> LocationModePolicy.next(s, visible, v, t) }

    @Test
    fun hiddenWhileNoLocationViewIsOnScreen() {
        assertEquals(State(Mode.HIDDEN), run(false, 0L to 3.0))
        assertEquals(State(Mode.HIDDEN), LocationModePolicy.next(State(Mode.MOVING, 5L), false, 2.0, 10L))
        assertFalse(LocationModePolicy.headingSensor(Mode.HIDDEN))
        assertTrue(LocationModePolicy.headingSensor(Mode.STILL))
    }

    @Test
    fun aWalkSwitchesToOneFixASecondAndAStopBackAfterTwentySeconds() {
        assertEquals(State(Mode.STILL), run(true, 0L to 0.0))
        assertEquals(State(Mode.STILL), run(true, 0L to 0.6))
        assertEquals(State(Mode.MOVING), run(true, 0L to 0.0, 1_000L to 1.2))
        val moving = State(Mode.MOVING)
        assertEquals(State(Mode.MOVING, 0L), run(true, 0L to 0.1, 19_999L to 0.0, from = moving))
        assertEquals(State(Mode.STILL), run(true, 0L to 0.1, 20_000L to 0.0, from = moving))
        assertEquals(State(Mode.MOVING), run(true, 0L to 0.1, 10_000L to 0.6, from = moving))
        assertEquals(State(Mode.MOVING, 4L), LocationModePolicy.next(State(Mode.MOVING, 4L), true, null, 100_000L))
    }

    @Test
    fun visibleModesAreTimeBasedOnGpsAndNetwork() {
        assertEquals(1_000L, LocationModePolicy.minTimeMs(Mode.MOVING))
        assertEquals(5_000L, LocationModePolicy.minTimeMs(Mode.STILL))
        for (mode in listOf(Mode.MOVING, Mode.STILL)) {
            assertEquals(0.0f, LocationModePolicy.minDistanceM(mode))
            assertNull(LocationModePolicy.refreshMs(mode))
            assertTrue(LocationModePolicy.gps(mode))
        }
    }

    @Test
    fun hiddenIsFiveMetresOrTenSecondsWithoutGps() {
        // Balanced power (network provider) with a 5 m filter between refreshes,
        // and one single fix 10 s after the last fix: whichever comes first.
        assertEquals(5.0f, LocationModePolicy.minDistanceM(Mode.HIDDEN))
        assertEquals(10_000L, LocationModePolicy.refreshMs(Mode.HIDDEN))
        assertFalse(LocationModePolicy.gps(Mode.HIDDEN))
        assertTrue(LocationModePolicy.minTimeMs(Mode.HIDDEN) < LocationModePolicy.refreshMs(Mode.HIDDEN)!!)
    }
}
