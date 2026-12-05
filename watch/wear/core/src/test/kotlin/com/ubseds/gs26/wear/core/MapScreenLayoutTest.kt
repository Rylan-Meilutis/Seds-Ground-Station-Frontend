package com.ubseds.gs26.wear.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The compass map page on every Wear OS face size (MapScreenLayoutTests.swift
 * checks the Apple Watch sizes): the map fills the whole screen, both map
 * buttons sit on the right, stacked, clear of the time and the page dots;
 * and the orientation button's state machine (`orientation_tap` vectors).
 */
class MapScreenLayoutTest {
    private val root: JsonObject by lazy {
        var dir: File? = File("").absoluteFile
        var file: File? = System.getProperty("gs26.testVectors")?.let { File(it) }?.takeIf { it.isFile }
        while (file == null && dir != null) {
            file = listOf(File(dir, "test-vectors.json"), File(dir, "watch/test-vectors.json")).firstOrNull { it.isFile }
            dir = dir.parentFile
        }
        Json.parseToJsonElement(file!!.readText()).jsonObject
    }

    /** Round faces in dp, with the TimeText band (26) and the page dots (20) as the page uses them. */
    private val faces = listOf(192.0, 213.0, 227.0)
    private val controls = CompassControls(size = 28.0, step = 34.0, leftMargin = 5.0, rightMargin = 7.0)

    @Test
    fun theMapFillsTheScreenAndTheButtonsSitRightClearOfTheChrome() {
        for (side in faces) {
            val screen = CompassScreen(side, side, true, safeTop = 26.0, safeBottom = 20.0)
            assertEquals("$side", LayoutRect(0.0, 0.0, side, side), screen.mapRect)
            val layout = CompassLayout.make(screen, controls, wanted = CompassLine.entries)
            assertEquals("$side: two buttons", 2, layout.buttons.size)
            val (orientation, locate) = layout.buttons
            // Same column, on the right, orientation above locate, not touching.
            assertEquals("$side", orientation.x, locate.x, 1e-9)
            assertTrue("$side: right side", orientation.x > side / 2)
            assertTrue("$side: orientation above locate", orientation.maxY <= locate.y)
            // The time (top centre, over the TimeText band) and the page dots
            // (bottom centre, 70 dp wide) stay clear.
            val clock = LayoutRect(side / 2 - 45, 0.0, 90.0, 26.0)
            val dots = LayoutRect(side / 2 - 35, side - 20, 70.0, 20.0)
            for (b in layout.buttons) {
                assertTrue("$side: button inside the face", screen.contains(b))
                assertFalse("$side: button under the time", b.intersects(clock))
                assertFalse("$side: button over the page dots", b.intersects(dots))
                for ((line, r) in layout.lines) assertFalse("$side: $line over a button", r.intersects(b))
            }
        }
    }

    @Test
    fun orientationTapStateMachine() {
        for (c in root["orientation_tap"]!!.jsonObject["cases"]!!.jsonArray.map { it.jsonObject }) {
            val name = c["name"]!!.jsonPrimitive.content
            val start = MapCamera(
                follow = c["follow"]!!.jsonPrimitive.boolean,
                orientation = MapOrientation.entries.first { it.name.lowercase() == c["orientation"]!!.jsonPrimitive.content },
            )
            val available = c["heading_available"]!!.jsonPrimitive.boolean
            assertEquals(name, c["button_before"]!!.jsonPrimitive.content, start.orientationButton(available).wire)
            assertEquals(name, c["want_tap"]!!.jsonPrimitive.content, start.orientationTap(available).wire)
            val after = start.tapOrientation(available)
            assertEquals(name, c["want_orientation"]!!.jsonPrimitive.content, after.orientation.name.lowercase())
            c["want_follow"]?.let { assertEquals(name, it.jsonPrimitive.boolean, after.follow) }
            assertEquals(name, c["button_after"]!!.jsonPrimitive.content, after.orientationButton(available).wire)
        }
        // Without a compass a tap never looks like nothing happened: it says so.
        assertEquals(OrientationTap.NO_COMPASS, MapCamera().orientationTap(headingAvailable = false))
        assertTrue(OrientationButton.NO_COMPASS.label.startsWith("No compass"))
    }
}
