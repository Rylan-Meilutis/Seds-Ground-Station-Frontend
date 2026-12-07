package com.ubseds.gs26

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GeoPositionTest {
    @Test
    fun noFixZeroNonFiniteAndOutOfRangeAreNotPositions() {
        val bad = listOf(
            0.0 to 0.0, -0.0 to 0.0, 5e-7 to -5e-7, Double.NaN to -78.8, 43.0 to Double.NaN,
            Double.POSITIVE_INFINITY to 1.0, 1.0 to Double.NEGATIVE_INFINITY, 90.1 to 1.0, 1.0 to 180.1,
        )
        for ((lat, lon) in bad) {
            assertFalse("$lat,$lon", GeoPosition.isValidLatLon(lat, lon))
            assertFalse("$lat,$lon", SearchTrackPolicy.usable(lat, lon))
        }
        for ((lat, lon) in listOf(42.9999829 to -78.7915133, 0.0 to 32.5, 51.5 to 0.0)) {
            assertTrue("$lat,$lon", GeoPosition.isValidLatLon(lat, lon))
        }
    }

    @Test
    fun coordinateTextSaysNoFixNeverZero() {
        assertEquals("No fix", GeoPosition.format(null, null))
        assertEquals("No fix", GeoPosition.format(0.0, 0.0))
        assertEquals("No fix", GeoPosition.format(Double.NaN, 1.0))
        assertEquals("42.999983, -78.791513", GeoPosition.format(42.9999829, -78.7915133))
    }
}
