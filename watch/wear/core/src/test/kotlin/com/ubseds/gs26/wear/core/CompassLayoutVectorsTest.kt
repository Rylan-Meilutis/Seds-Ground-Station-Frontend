package com.ubseds.gs26.wear.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.double
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * `compass_layout` vectors (CompassLayoutTests.swift checks the same): at
 * the common Wear OS face sizes (192, 213, 227 dp round) and the Apple Watch
 * sizes, with the longest strings, no compass text crosses a map button, the
 * needle, the band of the watch dot or the edge of the face.
 */
class CompassLayoutVectorsTest {
    private val block: JsonObject by lazy {
        var dir: File? = File("").absoluteFile
        var file: File? = System.getProperty("gs26.testVectors")?.let { File(it) }?.takeIf { it.isFile }
        while (file == null && dir != null) {
            file = listOf(File(dir, "test-vectors.json"), File(dir, "watch/test-vectors.json")).firstOrNull { it.isFile }
            dir = dir.parentFile
        }
        Json.parseToJsonElement(file!!.readText()).jsonObject["compass_layout"]!!.jsonObject
    }

    private fun JsonObject.d(key: String) = this[key]!!.jsonPrimitive.double
    private fun JsonObject.keys(key: String) = this[key]!!.jsonArray.map { it.jsonPrimitive.content }

    @Test
    fun noTextOverlapsAButtonAtEveryWatchSize() {
        assertEquals(CompassLine.entries.map { it.key }, block.keys("lines"))
        val screens = block["screens"]!!.jsonArray.map { it.jsonObject }
        assertTrue(listOf("wear_192dp", "wear_213dp", "wear_227dp").all { n -> screens.any { it["name"]!!.jsonPrimitive.content == n } })
        for (v in screens) {
            val screen = CompassScreen(
                v.d("width"), v.d("height"), v["round"]!!.jsonPrimitive.boolean, v.d("safe_top"), v.d("safe_bottom"),
                v["dot_at_screen_centre"]!!.jsonPrimitive.boolean,
            )
            val c = v["controls"]!!.jsonObject
            val controls = CompassControls(c.d("size"), c.d("step"), c.d("left"), c.d("right"))
            val heights = v["heights"]!!.jsonObject.entries.associate { (k, h) -> CompassLine.of(k) to h.jsonPrimitive.double }
            val cases = listOf(
                CompassLine.entries to v.keys("expect_dropped"),
                CompassLine.entries.filter { it != CompassLine.BANNER } to v.keys("expect_dropped_without_banner"),
            )
            for ((wanted, expect) in cases) {
                val layout = CompassLayout.make(screen, controls, wanted, heights)
                val name = "${v["name"]} ${wanted.size}"
                assertEquals(name, expect.sorted(), layout.dropped.map { it.key }.sorted())
                assertNotNull(name, layout.rect(CompassLine.TITLE))
                assertNotNull(name, layout.rect(CompassLine.DISTANCE))
                for (b in layout.buttons) {
                    assertTrue("$name: button inside the face", screen.contains(b))
                    assertTrue(name, layout.controlZone.y <= b.y && b.maxY <= layout.controlZone.maxY)
                }
                layout.lines.forEachIndexed { i, (line, r) ->
                    assertTrue("$name: $line leaves the face", screen.contains(r))
                    assertFalse("$name: $line in the button band", r.intersects(layout.controlZone))
                    for (b in layout.buttons) assertFalse("$name: $line over a button", r.intersects(b))
                    assertTrue("$name: $line too narrow", r.width >= 90)
                    for ((other, o) in layout.lines.drop(i + 1)) assertFalse("$name: $line over $other", r.intersects(o))
                    assertEquals(name, heights[line]!!, r.height, 1e-9)
                }
                val ys = layout.lines.map { it.second.y }
                assertEquals(name, ys.sorted(), ys)
            }
        }
    }

    @Test
    fun statusFoldsIntoOneShortLineAndIcons() {
        assertEquals(null, CompassLayout.statusText(stale = false, predicted = false))
        assertEquals("Stale", CompassLayout.statusText(stale = true, predicted = false))
        assertEquals("Predicted · Stale", CompassLayout.statusText(stale = true, predicted = true))
        assertEquals(listOf(CompassIcon.NO_TILES, CompassIcon.NO_COMPASS), CompassLayout.icons("No map tiles yet", compass = false))
        assertEquals(emptyList<CompassIcon>(), CompassLayout.icons(null, compass = true))
        // The smallest face has no room for the status line with a banner: the stale name turns amber.
        val small = CompassLayout.make(CompassScreen(192.0, 192.0, true, 26.0, 20.0), wanted = CompassLine.entries)
        assertTrue(small.titleMarksStale(stale = true))
        assertFalse(small.titleMarksStale(stale = false))
        val big = CompassLayout.make(CompassScreen(227.0, 227.0, true, 26.0, 20.0), wanted = CompassLine.entries - CompassLine.SUBTITLE)
        assertFalse(big.titleMarksStale(stale = true))
        // One banner: the phone warning when the station is fine.
        val status = ConnectionStatus(
            phone = StatusLine("Phone reachable · no update for 6m 36s", StatusTone.WARN),
            station = StatusLine("Connected to GroundStation", StatusTone.OK),
            openPhoneApp = false,
            direct = null,
        )
        assertEquals("Phone reachable · no update for 6m 36s", CompassLayout.banner(status, demo = false)?.text)
        assertEquals("No ground station · offline data", CompassLayout.banner(status, demo = true)?.text)
        assertEquals(null, CompassLayout.banner(status.copy(phone = StatusLine("Via phone", StatusTone.OK)), demo = false))
    }

    @Test
    fun theMapShowsOneShortStatusLineAtMost() {
        val bottom = listOf(CompassLine.HINT, CompassLine.STATUS, CompassLine.BEARING)
        for (banner in listOf(true, false)) for (known in listOf(true, false)) for (hint in listOf(true, false)) for (status in listOf(true, false)) {
            val lines = CompassLayout.mapLines(banner, known, hint, status)
            assertTrue(lines.count { it in bottom } <= 1)
            assertTrue(CompassLine.TITLE in lines)
            assertEquals(banner, CompassLine.BANNER in lines)
            assertEquals(known, CompassLine.DISTANCE in lines)
        }
        // Waiting for GPS: the hint, no "--" distance and no bearing.
        assertEquals(listOf(CompassLine.TITLE, CompassLine.HINT), CompassLayout.mapLines(false, false, true, true))
        // All well: name, distance, bearing (the subtitle is asked for;
        // `fitted` keeps it only where the distance line found no room).
        assertEquals(
            listOf(CompassLine.TITLE, CompassLine.SUBTITLE, CompassLine.DISTANCE, CompassLine.BEARING),
            CompassLayout.mapLines(false, true, false, false),
        )
        // Stale beats the bearing.
        assertEquals(
            listOf(CompassLine.TITLE, CompassLine.SUBTITLE, CompassLine.DISTANCE, CompassLine.STATUS),
            CompassLayout.mapLines(false, true, false, true),
        )
    }

    @Test
    fun subtitleShowsTheDistanceOnlyWhenTheDistanceLineIsMissing() {
        assertEquals("1.46 km", CompassLayout.subtitleText("1.46 km", distanceShown = false))
        assertEquals(null, CompassLayout.subtitleText("1.46 km", distanceShown = true))
        assertEquals(null, CompassLayout.subtitleText(null, distanceShown = false))
        assertEquals(null, CompassLayout.subtitleText(null, distanceShown = true))
        assertEquals(null, CompassLayout.subtitleText("", distanceShown = false))
        // On every round face the distance line fits: nothing under the name.
        for (side in listOf(192.0, 213.0, 227.0)) for (banner in listOf(true, false)) {
            val screen = CompassScreen(side, side, true, 26.0, 20.0, dotAtScreenCentre = true)
            val layout = CompassLayout.fitted(screen, wanted = CompassLayout.mapLines(banner, true, false, true))
            assertNotNull(layout.rect(CompassLine.DISTANCE))
            assertNull(layout.rect(CompassLine.SUBTITLE))
            assertFalse(CompassLine.SUBTITLE in layout.dropped)
        }
        // No room below the buttons (a tall footer): the distance moves up under the name.
        val tiny = CompassScreen(198.0, 200.0, false, 0.0, 60.0, dotAtScreenCentre = true)
        val layout = CompassLayout.fitted(tiny, wanted = CompassLayout.mapLines(false, true, false, false))
        assertNull(layout.rect(CompassLine.DISTANCE))
        assertNotNull(layout.rect(CompassLine.SUBTITLE))
        assertEquals("1.46 km", CompassLayout.subtitleText("1.46 km", layout.rect(CompassLine.DISTANCE) != null))
    }
}
