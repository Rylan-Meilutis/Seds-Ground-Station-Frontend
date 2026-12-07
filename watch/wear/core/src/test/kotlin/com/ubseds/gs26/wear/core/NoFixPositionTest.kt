package com.ubseds.gs26.wear.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * No fix means no position: 0,0, NaN, infinities and out-of-range points
 * never become a marker, a distance or a bearing ([isValidLatLon]).
 * NoFixPositionTests.swift checks the same on the Apple Watch.
 */
class NoFixPositionTest {
    /** Cooke Hall, Buffalo. */
    private val here = LatLon(42.9999829, -78.7915133)
    private val settings = WatchSettings()

    @Test
    fun validityRule() {
        assertTrue(isValidLatLon(42.9999829, -78.7915133))
        assertTrue(isValidLatLon(-90.0, 180.0))
        assertTrue("near but not at null island", isValidLatLon(0.0, 0.001))
        val bad = listOf(
            0.0 to 0.0, -0.0 to 0.0, 1e-9 to -1e-9, Double.NaN to 10.0, 10.0 to Double.NaN,
            Double.POSITIVE_INFINITY to 10.0, 10.0 to Double.NEGATIVE_INFINITY, 90.5 to 10.0, 10.0 to 180.5, -91.0 to 0.0,
        )
        for ((lat, lon) in bad) {
            assertFalse("$lat, $lon", isValidLatLon(lat, lon))
            assertFalse("$lat, $lon", LatLon(lat, lon).valid())
            assertNull("$lat, $lon", LatLon(lat, lon).validOrNull())
        }
    }

    @Test
    fun coordinateTextSaysNoFix() {
        assertEquals("42.999983, -78.791513", formatCoordinate(42.9999829, -78.7915133))
        assertEquals("No fix", formatCoordinate(null, null))
        assertEquals("No fix", formatCoordinate(42.9, null))
        assertEquals("No fix", formatCoordinate(0.0, 0.0))
        assertEquals("No fix", formatCoordinate(Double.NaN, 1.0))
        assertEquals("No fix", formatCoordinate(1.0, Double.POSITIVE_INFINITY))
    }

    @Test
    fun noDistanceOrBearingFromNullIsland() {
        val zero = LatLon(0.0, 0.0)
        assertNull(Geodesy.distanceM(zero, here))
        assertNull(Geodesy.distanceM(here, zero))
        assertNull(Geodesy.initialBearingDeg(zero, here))
        assertNull(Geodesy.initialBearingDeg(here, zero))
    }

    @Test
    fun snapshotTargetAtNullIslandOrMissingHasNoMarkerDistanceOrArrow() {
        val snapshot = Protocol.parseSnapshot(
            """{"v":1,"seq":1,"targets":[{"id":"rocket","label":"Rocket","lat":0,"lon":0},{"id":"rrls","label":"RRLS"}]}""",
        )!!
        for (target in snapshot.targets) {
            assertNull("no marker for ${target.id}", Compass.position(target, here))
            val view = Compass.view(target, here, 0.0, 0.0, settings, 0, 0)
            assertNull(view.distanceM)
            assertEquals("--", view.distanceText)
            assertNull(view.bearingText)
            assertNull(view.bearingTrueDeg)
            assertNull(view.arrowDeg)
        }
    }

    @Test
    fun watchWithoutAValidFixHasNoDistance() {
        val target = Target(id = "rocket", lat = 43.01, lon = -78.79)
        for (watch in listOf(null, LatLon(0.0, 0.0), LatLon(Double.NaN, Double.NaN))) {
            val view = Compass.view(target, watch, 0.0, 0.0, settings, 0, 0)
            assertNull(view.distanceM)
            assertEquals("--", view.distanceText)
            assertNull(view.bearingText)
            assertNull(view.arrowDeg)
        }
        val view = Compass.view(target, here, 0.0, 0.0, settings, 0, 0)
        assertNotNull(view.distanceM)
        assertNotNull(view.bearingText)
    }

    @Test
    fun userPositionIgnoresNullIslandFromWatchAndPhone() {
        val zeroFix = Protocol.parseSnapshot("""{"v":1,"seq":1,"phone_fix":{"lat":0,"lon":0,"age_ms":0}}""")!!.phoneFix
        assertNotNull(zeroFix)
        assertNull("no user marker", MapGeometry.userPosition(null, zeroFix, 0, 0))
        assertNull(MapGeometry.userPosition(LatLon(0.0, 0.0), null, 0, 0))
        assertNull(MapGeometry.userPosition(LatLon(0.0, 0.0), zeroFix, 0, 0))
        assertNull("a missing phone fix", MapGeometry.userPosition(null, PhoneFix(), 0, 0))
        // An invalid watch fix falls back to a valid phone fix.
        val got = MapGeometry.userPosition(LatLon(0.0, 0.0), PhoneFix(here.lat, here.lon), 0, 0)
        assertEquals(here, got?.position)
        assertEquals(PositionSource.PHONE, got?.source)
    }

    @Test
    fun demoTargetNeedsAValidWatchFix() {
        // The phone sends example targets at 0,0 with an offset from the watch.
        val demo = Target(id = "demo", lat = 0.0, lon = 0.0, demoOffset = DemoOffset(northM = 100.0))
        assertNull(Compass.position(demo, LatLon(0.0, 0.0)))
        assertNull(Compass.position(demo, null))
        assertNotNull(Compass.position(demo, here))
    }

    @Test
    fun searchTrackDropsNullIsland() {
        val info = SearchInfo(active = true, sessionId = "rs-1", sharing = true)
        val recorder = SearchRecorder(wantsToShare = true)
        assertEquals(recorder, recorder.record(0.0, 0.0, 5.0, 0, info))
        assertEquals(recorder, recorder.record(Double.NaN, 1.0, 5.0, 0, info))
        assertEquals(1, recorder.record(here.lat, here.lon, 5.0, 0, info).pending.size)
    }
}
