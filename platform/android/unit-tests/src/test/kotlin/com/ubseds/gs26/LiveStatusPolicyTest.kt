package com.ubseds.gs26

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LiveStatusPolicyTest {
    private fun status(
        clockKind: String = "tminus",
        target: Long? = 60_000L,
        clockText: String = "T- 01:00",
        abort: String? = null,
        link: String = "connected",
    ) = LiveStatusPolicy.Status(
        station = "Pad",
        title = "Launch",
        clockKind = clockKind,
        clockTargetMs = target,
        clockText = clockText,
        abort = abort,
        link = link,
        readings = listOf(
            LiveStatusPolicy.Reading("Ox tank", "812", "psi"),
            LiveStatusPolicy.Reading("Fill", "--", ""),
        ),
    )

    @Test
    fun runningClocksAreChronometersCountingDownBeforeT0() {
        assertEquals(60_000L to true, LiveStatusPolicy.chronometer(status()))
        assertEquals(60_000L to false, LiveStatusPolicy.chronometer(status(clockKind = "tplus")))
        assertEquals("T-", LiveStatusPolicy.clockLabel(status()))
        assertEquals("T+", LiveStatusPolicy.clockLabel(status(clockKind = "tplus")))
        // Held or idle: no chronometer; a held clock's text is in the text line.
        assertNull(LiveStatusPolicy.chronometer(status(target = null)))
        assertNull(LiveStatusPolicy.chronometer(status(clockKind = "idle", target = 5L)))
        assertNull(LiveStatusPolicy.clockLabel(status(target = null)))
        assertEquals("T- 01:00 · Ox tank 812 psi · Fill --", LiveStatusPolicy.text(status(target = null)))
    }

    @Test
    fun textAndTitleCarryReadingsLinkAndAbort() {
        assertEquals("Ox tank 812 psi · Fill --", LiveStatusPolicy.text(status()))
        assertEquals("Reconnecting · Ox tank 812 psi · Fill --", LiveStatusPolicy.text(status(link = "reconnecting")))
        assertEquals("Launch", LiveStatusPolicy.title(status()))
        assertEquals("Abort: Flight computer · Launch", LiveStatusPolicy.title(status(abort = "Abort: Flight computer")))
        assertEquals("Launch", LiveStatusPolicy.title(status(abort = " ")))
    }

    @Test
    fun aSwipedAwayStatusReturnsOnlyWhenTheSituationChanges() {
        val key = LiveStatusPolicy.key(status())
        assertTrue(LiveStatusPolicy.repost(posted = false, visible = false, lastKey = null, key = key))
        assertTrue(LiveStatusPolicy.repost(posted = true, visible = true, lastKey = key, key = key))
        assertFalse(LiveStatusPolicy.repost(posted = true, visible = false, lastKey = key, key = key))
        val aborted = LiveStatusPolicy.key(status(abort = "Aborted"))
        assertTrue(LiveStatusPolicy.repost(posted = true, visible = false, lastKey = key, key = aborted))
        // Readings and the T-0 alone are not a new situation.
        assertEquals(key, LiveStatusPolicy.key(status(target = 61_000L)))
    }

    @Test
    fun availabilityCodesMatchRust() {
        assertEquals(2, LiveStatusPolicy.availability(true))
        assertEquals(1, LiveStatusPolicy.availability(false))
    }

    @Test
    fun liveUpdatesCodesMatchRust() {
        // Rust `live_activity::native::LiveUpdates::from_code`.
        assertEquals(0, LiveStatusPolicy.liveUpdates(35, canPostPromoted = true))
        assertEquals(1, LiveStatusPolicy.liveUpdates(36, canPostPromoted = false))
        assertEquals(2, LiveStatusPolicy.liveUpdates(36, canPostPromoted = true))
    }

    @Test
    fun liveUpdatesAreRequestedFromAndroid16() {
        assertFalse(LiveStatusPolicy.requestPromotion(35))
        assertTrue(LiveStatusPolicy.requestPromotion(36))
        assertEquals("android.requestPromotedOngoing", LiveStatusPolicy.EXTRA_REQUEST_PROMOTED_ONGOING)
    }

    @Test
    fun chipShowsAbortHeldClockOrStateAndLeavesRunningClocksToTheChronometer() {
        // A running clock: the chip shows the chronometer itself.
        assertNull(LiveStatusPolicy.chipText(status()))
        assertEquals("Abort", LiveStatusPolicy.chipText(status(abort = "Abort: Flight computer")))
        assertEquals("T-01:00", LiveStatusPolicy.chipText(status(target = null)))
        assertEquals("Launch", LiveStatusPolicy.chipText(status(clockKind = "idle", target = null, clockText = "")))
        assertNull(LiveStatusPolicy.chipText(status(target = null, link = "reconnecting")))
        val descent = status(clockKind = "idle", target = null, clockText = "").copy(title = "In flight · Descent")
        assertEquals("In flight", LiveStatusPolicy.chipText(descent))
        val long = descent.copy(title = "A very long operator state name")
        assertNull(LiveStatusPolicy.chipText(long))
        assertEquals("T+12:03", LiveStatusPolicy.compactClock("T+ 12:03"))
    }
}
