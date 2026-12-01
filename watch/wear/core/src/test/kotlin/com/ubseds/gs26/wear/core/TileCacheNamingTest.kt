package com.ubseds.gs26.wear.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Same checks as WatchCore `testReceivedTilesAreFoundByTheLoader`. */
class TileCacheNamingTest {
    @Test
    fun receivedTilesAreFoundByTheLoader() {
        assertEquals("15_5_9.jpg", MapTiles.fileName("15/5/9"))
        assertNull(MapTiles.fileName("nope"))
        assertEquals("15/5/9", MapTiles.keyOfFileName("15_5_9.jpg"))
        assertEquals("15/5/9", MapTiles.keyOfFileName("15_05_9.jpg"))
        assertNull(MapTiles.keyOfFileName("15_5_9.jpg.part"))
        assertNull(MapTiles.keyOfFileName("notes.txt"))
        val site = LatLon(32.9411, -106.9192)
        val plan = MapTiles.coverage(listOf(site), listOf(11 to 10_000.0, 13 to 2_500.0), 15, 200)
        assertTrue(plan.isNotEmpty())
        // What the cache holds after the transfers: the keys of its files.
        val stored = plan.mapNotNull { MapTiles.fileName(it.key) }.mapNotNull(MapTiles::keyOfFileName).toSet()
        assertEquals(plan.map { it.key }.toSet(), stored)
        assertTrue(MapTiles.covers(stored, site.lat, site.lon, 13.0))
        assertTrue("cut from an ancestor", MapTiles.covers(stored, site.lat, site.lon, 16.0))
        val view = MapTiles.visibleTiles(site.lat, site.lon, 13.0, 200.0, 240.0)
        assertTrue(view.tiles.any { it.tile.key in stored })
        // The report the watch sends names exactly those tiles.
        val report = Protocol.tilesMessage("abc", stored)
        stored.forEach { assertTrue(report.contains("\"$it\"")) }
    }
}
