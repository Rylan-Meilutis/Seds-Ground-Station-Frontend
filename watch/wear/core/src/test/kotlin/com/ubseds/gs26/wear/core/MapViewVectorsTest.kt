package com.ubseds.gs26.wear.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.double
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import kotlin.math.abs

/** The compass map camera against the `map_view` vectors (the Swift core checks the same ones). */
class MapViewVectorsTest {
    private val vectors: JsonObject by lazy {
        Json.parseToJsonElement(vectorFile().readText()).jsonObject["map_view"]!!.jsonObject
    }

    private fun vectorFile(): File {
        System.getProperty("gs26.testVectors")?.let { File(it) }?.takeIf { it.isFile }?.let { return it }
        var dir: File? = File("").absoluteFile
        while (dir != null) {
            listOf(File(dir, "test-vectors.json"), File(dir, "watch/test-vectors.json"))
                .firstOrNull { it.isFile }?.let { return it }
            dir = dir.parentFile
        }
        error("watch/test-vectors.json not found")
    }

    private fun cases(name: String) = vectors[name]!!.jsonArray.map { it.jsonObject }
    private fun JsonElement.d() = jsonPrimitive.double
    private fun JsonElement?.dOrNull() = if (this == null || this is JsonNull) null else jsonPrimitive.double
    private fun JsonElement.point() = (this as JsonArray).let { ScreenOffset(it[0].d(), it[1].d()) }
    private fun JsonElement.latLon() = (this as JsonArray).let { LatLon(it[0].d(), it[1].d()) }
    private fun JsonObject.name() = this["name"]!!.jsonPrimitive.content
    private fun close(a: Double, b: Double, tol: Double) = abs(a - b) <= tol
    private fun assertLatLon(name: String, want: LatLon, got: LatLon, tol: Double = 1e-9) {
        assertTrue("$name lat ${got.lat} != ${want.lat}", close(got.lat, want.lat, tol))
        assertTrue("$name lon ${got.lon} != ${want.lon}", close(got.lon, want.lon, tol))
    }

    @Test
    fun screenAndBack() {
        for (c in cases("screen")) {
            val center = c["center"]!!.latLon()
            val zoom = c["zoom"]!!.d()
            val rot = c["rotation"]!!.d()
            val p = MapGeometry.screenOffset(c["lat"]!!.d(), c["lon"]!!.d(), center.lat, center.lon, zoom, rot)
            assertTrue(c.name(), close(p.x, c["x"]!!.d(), 1e-6))
            assertTrue(c.name(), close(p.y, c["y"]!!.d(), 1e-6))
            val back = MapGeometry.unproject(p.x, p.y, center.lat, center.lon, zoom, rot)
            assertLatLon(c.name(), LatLon(c["lat"]!!.d(), c["lon"]!!.d()), back)
        }
    }

    @Test
    fun pan() {
        for (c in cases("pan")) {
            val center = c["center"]!!.latLon()
            val got = MapGeometry.panned(center.lat, center.lon, c["zoom"]!!.d(), c["rotation"]!!.d(), c["dx"]!!.d(), c["dy"]!!.d())
            assertLatLon(c.name(), c["new_center"]!!.latLon(), got)
        }
    }

    @Test
    fun anglesTwistAndTurn() {
        for (c in cases("twist")) {
            val got = MapGeometry.twistDeg(c["a1"]!!.point(), c["a2"]!!.point(), c["b1"]!!.point(), c["b2"]!!.point())
            assertTrue("${c.name()} $got", close(got, c["deg"]!!.d(), 1e-9))
        }
        for (c in cases("turn")) {
            val got = MapGeometry.turnDeg(c["pivot"]!!.point(), c["from"]!!.point(), c["to"]!!.point())
            assertTrue("${c.name()} $got", close(got, c["deg"]!!.d(), 1e-9))
        }
        for (c in cases("screen_bearing")) {
            assertTrue(c.name(), close(MapGeometry.screenAngleDeg(c["dx"]!!.d(), c["dy"]!!.d()), c["deg"]!!.d(), 1e-9))
        }
    }

    @Test
    fun zoom() {
        for (c in cases("zoom_range")) {
            val r = MapGeometry.viewZoomRange(c["keys"]!!.jsonArray.map { it.jsonPrimitive.content })
            assertEquals(c.name(), c["min"]!!.d(), r.start, 1e-9)
            assertEquals(c.name(), c["max"]!!.d(), r.endInclusive, 1e-9)
        }
        for (c in cases("view_zoom")) {
            val range = c["min"]!!.d()..c["max"]!!.d()
            val fit = c["fit"]!!.d()
            val cam = MapCamera(zoomOffset = c["zoom_offset"]!!.d())
            assertEquals(c.name(), c["zoom"]!!.d(), cam.viewZoom(fit, range), 1e-9)
            assertEquals(c.name(), c["clamped_offset"]!!.d(), MapCamera.clampedOffset(cam.zoomOffset, fit, range), 1e-9)
        }
    }

    private fun camera(o: JsonObject) = MapCamera(
        follow = o["follow"]!!.jsonPrimitive.boolean,
        orientation = MapOrientation.valueOf(o["orientation"]!!.jsonPrimitive.content.uppercase()),
        center = o["center"]?.takeIf { it !is JsonNull }?.latLon(),
        heldRotationDeg = o["held"]!!.d(),
        zoomOffset = o["zoom_offset"]!!.d(),
    )

    @Test
    fun cameraSequences() {
        for (c in cases("camera")) {
            val heading = c["heading"].dOrNull()
            val available = c["heading_available"]!!.jsonPrimitive.boolean
            var cam = camera(c["start"]!!.jsonObject)
            for (op in c["ops"]!!.jsonArray.map { it.jsonObject }) {
                cam = when (val kind = op["op"]!!.jsonPrimitive.content) {
                    "pan" -> cam.pan(op["dx"]!!.d(), op["dy"]!!.d(), op["from"]!!.latLon(), op["zoom"]!!.d(), heading)
                    "rotate" -> cam.rotate(op["deg"]!!.d(), heading, op["from"]!!.latLon())
                    "orientation" -> cam.tapOrientation(available)
                    "locate" -> cam.tapLocate()
                    "zoom" -> cam.copy(zoomOffset = cam.zoomOffset + op["by"]!!.d())
                    "target" -> cam.targetChanged()
                    "about" -> cam.moveAbout(
                        op["by"]!!.d(), op["deg"]!!.d(), op["from_px"]!!.point(), op["to_px"]!!.point(),
                        op["center"]!!.latLon(), op["fit"]!!.d(), op["min"]!!.d()..op["max"]!!.d(), heading,
                        release = op["release"]?.jsonPrimitive?.boolean ?: false,
                    )
                    else -> error("unknown op $kind")
                }
            }
            val want = c["expect"]!!.jsonObject
            val name = c.name()
            assertEquals(name, want["follow"]!!.jsonPrimitive.boolean, cam.follow)
            assertEquals(name, want["orientation"]!!.jsonPrimitive.content, cam.orientation.name.lowercase())
            assertEquals(name, want["held"]!!.d(), cam.heldRotationDeg, 1e-9)
            assertEquals(name, want["zoom_offset"]!!.d(), cam.zoomOffset, 1e-9)
            assertEquals(name, want["rotation"]!!.d(), cam.rotationDeg(heading), 1e-9)
            assertEquals(name, want["heading_up"]!!.jsonPrimitive.boolean, cam.headingUp(heading))
            val center = want["center"]
            if (center == null || center is JsonNull) {
                assertNull(name, cam.center)
            } else {
                assertLatLon(name, center.latLon(), cam.center!!)
            }
        }
    }

    /**
     * No rotation-vector sensor (or an unreliable one): the map still shows,
     * north-up, and heading-up is not in effect until a heading arrives.
     */
    @Test
    fun noHeadingKeepsTheMapNorthUp() {
        for (c in cases("show_map")) {
            assertEquals(
                c.name(),
                c["expect"]!!.jsonPrimitive.boolean,
                MapCamera.showsMap(
                    c["enabled"]!!.jsonPrimitive.boolean,
                    c["has_center"]!!.jsonPrimitive.boolean,
                ),
            )
        }
        assertTrue(MapCamera.showsMap(enabled = true, hasCenter = true))
        var cam = MapCamera()
        assertEquals(MapOrientation.HEADING, cam.orientation)
        assertEquals(0.0, cam.rotationDeg(null), 1e-9)
        assertFalse(cam.headingUp(null))
        // Tapping north-up with no heading cannot turn heading-up on.
        cam = cam.tapOrientation(headingAvailable = false)
        assertEquals(MapOrientation.NORTH, cam.orientation)
        cam = cam.tapOrientation(headingAvailable = false)
        assertEquals(MapOrientation.NORTH, cam.orientation)
        assertFalse(cam.headingUp(null))
        // No wedge without a heading; the arrow toward the target stays.
        val cue = Compass.mapCue(58.0, null, cam.rotationDeg(null))
        assertNull(cue.facingDeg)
        assertEquals(58.0, cue.arrowDeg!!, 1e-9)
        // The heading comes back: heading-up again (default choice kept).
        assertTrue(MapCamera().headingUp(90.0))
        assertEquals(270.0, MapCamera().rotationDeg(90.0), 1e-9)
    }

    @Test
    fun userPosition() {
        for (c in cases("user_position")) {
            val watch = c["watch"]?.takeIf { it !is JsonNull }?.latLon()
            val phone = c["phone_fix"]?.takeIf { it !is JsonNull }?.let {
                Protocol.json.decodeFromJsonElement(PhoneFix.serializer(), it)
            }
            val got = MapGeometry.userPosition(watch, phone, c["received_ms"]!!.jsonPrimitive.long, c["now_ms"]!!.jsonPrimitive.long)
            val want = c["expect"]
            if (want == null || want is JsonNull) {
                assertNull(c.name(), got)
                continue
            }
            val w = want.jsonObject
            assertNotNull(c.name(), got)
            assertLatLon(c.name(), LatLon(w["lat"]!!.d(), w["lon"]!!.d()), got!!.position)
            assertEquals(c.name(), w["source"]!!.jsonPrimitive.content, got.source.name.lowercase())
            w["age_ms"]?.let { assertEquals(c.name(), it.jsonPrimitive.long, got.ageMs) }
        }
    }

    @Test
    fun snapshotCarriesPhoneFix() {
        val s = Protocol.json.decodeFromString(
            Snapshot.serializer(),
            """{"v":1,"phone_fix":{"lat":32.99,"lon":-106.97,"age_ms":1500,"acc_m":4.5}}""",
        )
        assertEquals(PhoneFix(32.99, -106.97, 1500, 4.5), s.phoneFix)
        assertNull(Protocol.json.decodeFromString(Snapshot.serializer(), """{"v":1}""").phoneFix)
        // A broken fix never breaks the snapshot and is never used.
        val broken = Protocol.json.decodeFromString(Snapshot.serializer(), """{"v":1,"phone_fix":{"age_ms":3}}""")
        assertNull(MapGeometry.userPosition(null, broken.phoneFix, 0, 0))
    }

    /** A one-finger drag pans the map; one from the left or right edge is the pager's (Apple Watch MapDrag). */
    @Test
    fun mapDragPansAndEdgesPage() {
        for (c in cases("map_drag")) {
            assertEquals(
                c.name(),
                c["kind"]!!.jsonPrimitive.content,
                MapDrag.kind(c["start_x"]!!.d(), c["width"]!!.d()).name.lowercase(),
            )
        }
        // A pan stops following; locate follows again.
        val from = LatLon(10.0, 20.0)
        var cam = MapCamera().pan(20.0, 0.0, from, 15.0, null)
        assertFalse(cam.follow)
        assertNotNull(cam.center)
        cam = cam.tapLocate()
        assertTrue(cam.follow)
        assertNull(cam.center)
    }

    /** Interior drags move the map; edge swipes the right way page (Apple Watch MapDrag.route). */
    @Test
    fun mapDragRouteSendsEdgeSwipesToThePager() {
        val all = cases("map_drag_route")
        assertTrue(all.isNotEmpty())
        for (c in all) {
            val route = MapDrag.route(c["start_x"]!!.d(), c["width"]!!.d(), c["dx"]!!.d(), c["dy"]!!.d())
            assertEquals(c.name(), c["route"]!!.jsonPrimitive.content, route.key)
        }
        assertEquals(1, MapDragRoute.NEXT.step)
        assertEquals(-1, MapDragRoute.PREVIOUS.step)
        assertEquals(MapDragRoute.MAP, MapDrag.route(99.0, 198.0, 0.0, 60.0))
    }

    /** Rotary input zooms the map page, 240 px per level, with or without cached tiles (Apple Watch: one detent per level). */
    @Test
    fun rotaryZoomsTheMapWithOrWithoutTiles() {
        val all = cases("crown_zoom").filter { it["platform"]!!.jsonPrimitive.content == "wear" }
        assertTrue(all.isNotEmpty())
        for (c in all) {
            val range = c["min"]!!.d()..c["max"]!!.d()
            val got = MapCrown.rotaryOffset(c["start_offset"]!!.d(), c["px"]!!.d(), c["fit"]!!.d(), range)
            assertEquals(c.name(), c["zoom_offset"]!!.d(), got, 1e-9)
        }
        // Nothing cached: there is still a range to zoom over.
        val empty = MapGeometry.viewZoomRange(emptyList())
        assertEquals(1.0, MapCrown.rotaryOffset(0.0, MapCrown.ROTARY_PX_PER_LEVEL, 15.0, empty), 1e-9)
        assertEquals(0.5, MapCrown.rotaryOffset(0.5, Double.NaN, 15.0, empty), 0.0)
    }

    /** Rotary input zooms the compass page only, and that page shows no scroll or position indicator. */
    @Test
    fun pageCrownZoomsOnlyTheMapAndHidesItsIndicator() {
        val all = cases("page_crown")
        assertTrue(all.isNotEmpty())
        for (c in all) {
            val kind = c["page"]!!.jsonPrimitive.content
            assertEquals(kind, c["zooms_map"]!!.jsonPrimitive.boolean, MapCrown.zoomsMap(kind))
            assertEquals(kind, c["scroll_indicator"]!!.jsonPrimitive.boolean, MapCrown.showsScrollIndicator(kind))
        }
        assertTrue(MapCrown.zoomsMap(PageKind.COMPASS))
        assertFalse(MapCrown.showsScrollIndicator(PageKind.COMPASS))
    }

    /**
     * Turning by hand stops following where the view is; a tap on the
     * orientation button (switching north-up / heading-up) keeps it.
     */
    @Test
    fun manualTurnEndsFollowButOrientationTapKeepsIt() {
        val here = LatLon(32.99, -106.97)
        val turned = MapCamera().rotate(10.0, 80.0, here)
        assertFalse(turned.follow)
        assertEquals(here, turned.center)
        assertEquals(MapOrientation.FREE, turned.orientation)
        // The map does not jump: the rotation goes on from the one drawn.
        assertEquals(Geodesy.normalizeDeg(-80.0 + 10.0), turned.rotationDeg(80.0), 1e-9)
        val tapped = MapCamera().tapOrientation(headingAvailable = true)
        assertTrue(tapped.follow)
        assertEquals(MapOrientation.NORTH, tapped.orientation)
        assertTrue(tapped.tapOrientation(headingAvailable = true).follow)
    }

    @Test
    fun headingHint() {
        for (c in cases("heading_hint")) {
            val got = Compass.headingHint(
                onMap = c["on_map"]!!.jsonPrimitive.boolean,
                compass = c["compass"]!!.jsonPrimitive.boolean,
                calibrate = c["calibrate"]!!.jsonPrimitive.boolean,
                orientation = MapOrientation.valueOf(c["orientation"]!!.jsonPrimitive.content.uppercase()),
            )
            val want = c["expect"]?.takeIf { it !is JsonNull }?.jsonPrimitive?.content
            assertEquals(c.name(), want, got)
        }
    }

    @Test
    fun bearingLine() {
        for (c in cases("bearing_line")) {
            val text = c["bearing_text"]?.takeIf { it !is JsonNull }?.jsonPrimitive?.content
            assertEquals(c.name(), c["expect"]!!.jsonPrimitive.content, Compass.bearingLine(text, c["age_line"]!!.jsonPrimitive.content))
        }
    }

    /** The plain grid where no tile is cached (`map_grid` vectors; the Swift core checks the same). */
    @Test
    fun plainGrid() {
        for (c in cases("map_grid")) {
            val g = MapGrid.of(c["lat"]!!.d(), c["lon"]!!.d(), c["zoom"]!!.d(), c["metric"]!!.jsonPrimitive.boolean)!!
            assertEquals(c.name(), c["label"]!!.jsonPrimitive.content, g.label)
            assertTrue(c.name(), close(g.stepM, c["step_m"]!!.d(), 1e-9))
            assertTrue(c.name(), close(g.cellPx, c["cell_px"]!!.d(), 1e-6))
            assertTrue(c.name(), close(g.phaseX, c["phase_x"]!!.d(), 1e-6))
            assertTrue(c.name(), close(g.phaseY, c["phase_y"]!!.d(), 1e-6))
            assertTrue(c.name(), g.cellPx >= MapGrid.MIN_CELL_PX && g.phaseX <= 0 && g.phaseX > -g.cellPx)
        }
        assertNull(MapGrid.of(Double.NaN, 0.0, 15.0, true))
    }
}
