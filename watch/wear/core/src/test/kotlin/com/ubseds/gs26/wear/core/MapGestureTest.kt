package com.ubseds.gs26.wear.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.cos
import kotlin.math.sin

/** Two-finger gestures on the Wear OS compass map, with the phone's thresholds (map-3d.js). */
class MapGestureTest {
    /** Two fingers [r] px either side of ([cx], [cy]), the line between them turned [rad] clockwise. */
    private fun pair(r: Double, rad: Double, cx: Double = 0.0, cy: Double = 0.0) =
        ScreenOffset(cx - r * cos(rad), cy - r * sin(rad)) to ScreenOffset(cx + r * cos(rad), cy + r * sin(rad))

    private fun TwoFingers.move(p: Pair<ScreenOffset, ScreenOffset>) = move(p.first, p.second)
    private fun start(p: Pair<ScreenOffset, ScreenOffset>, pxPerDp: Double = 1.0) = TwoFingers(p.first, p.second, pxPerDp)

    @Test
    fun nothingMovesUntilDecided() {
        val g = start(pair(50.0, 0.0))
        assertNull(g.move(pair(54.0, 0.0)))
        assertNull(g.kind)
        // Decided past 10 px per finger: the motion so far is applied at once.
        val step = g.move(pair(62.0, 0.0))!!
        assertEquals(TwoFingers.Kind.PINCH, g.kind)
        assertEquals(kotlin.math.log2(62.0 / 50.0), step.levels, 1e-12)
    }

    @Test
    fun aPinchTurnsOnlyPast25PxOfArc() {
        val g = start(pair(50.0, 0.0))
        val pinch = g.move(pair(70.0, 0.2))!!
        assertEquals(TwoFingers.Kind.PINCH, g.kind)
        assertTrue(pinch.levels > 0)
        // 0.2 rad on the smaller 50 px half-spacing is 10 px of arc: no turn.
        assertEquals(0.0, pinch.deg, 0.0)
        assertFalse(pinch.release)
        assertFalse(g.move(pair(70.0, 0.45))!!.release) // 22.5 px
        // Past 25 px of arc it turns too (and stops following).
        val turn = g.move(pair(70.0, 0.6))!!
        assertTrue(g.turning)
        assertTrue(turn.release)
        assertEquals(Math.toDegrees(0.15), turn.deg, 1e-9)
    }

    @Test
    fun aTwistZoomsOnlyPastA7PercentSpread() {
        val g = start(pair(50.0, 0.0))
        val twist = g.move(pair(50.0, 0.4))!!
        assertEquals(TwoFingers.Kind.TWIST, g.kind)
        assertEquals(Math.toDegrees(0.4), twist.deg, 1e-9)
        assertTrue("a twist stops following", twist.release)
        assertEquals(0.0, twist.levels, 0.0)
        assertEquals(0.0, g.move(pair(53.0, 0.5))!!.levels, 0.0) // 6%
        val zoom = g.move(pair(54.0, 0.5))!! // 8%
        assertTrue(g.zooming)
        assertEquals(kotlin.math.log2(54.0 / 53.0), zoom.levels, 1e-12)
    }

    @Test
    fun aSlidePansWithTheMidpointAndStopsFollowing() {
        val g = start(pair(40.0, 0.0))
        val slide = g.move(pair(40.0, 0.0, cx = 0.0, cy = -15.0))!!
        assertEquals(TwoFingers.Kind.SLIDE, g.kind)
        assertTrue(slide.release)
        assertEquals(0.0, slide.levels, 0.0)
        assertEquals(0.0, slide.deg, 0.0)
        assertEquals(ScreenOffset(0.0, 0.0), slide.from)
        assertEquals(ScreenOffset(0.0, -15.0), slide.to)
    }

    @Test
    fun thresholdsAreInDp() {
        // At 2 px per dp a 12 px pinch (6 dp) is not decided yet.
        val g = start(pair(50.0, 0.0), pxPerDp = 2.0)
        assertNull(g.move(pair(62.0, 0.0)))
        assertNotNull(g.move(pair(72.0, 0.0)))
    }

    /** The ground under the fingers' midpoint stays under it, as it slides, zooms and turns. */
    @Test
    fun theGroundUnderTheMidpointStaysPut() {
        val center = LatLon(42.8864, -78.8784)
        var cam = MapCamera(follow = false, orientation = MapOrientation.NORTH, center = center)
        val fit = 14.0
        val range = 10.0..17.0
        val first = pair(40.0, 0.0, cx = 20.0, cy = 10.0)
        val g = start(first)
        val ground = MapGeometry.unproject(20.0, 10.0, center.lat, center.lon, cam.viewZoom(fit, range), 0.0)
        for (p in listOf(pair(60.0, 0.3, 26.0, 4.0), pair(70.0, 0.7, 30.0, 0.0), pair(55.0, 0.9, 22.0, 12.0))) {
            val step = g.move(p) ?: continue
            cam = cam.moveAbout(step.levels, step.deg, step.from, step.to, cam.center!!, fit, range, null, step.release)
            val at = MapGeometry.screenOffset(
                ground.lat, ground.lon, cam.center!!.lat, cam.center!!.lon, cam.viewZoom(fit, range), cam.rotationDeg(null),
            )
            val mid = TwoFingers.mid(p.first, p.second)
            assertEquals(mid.x, at.x, 1e-6)
            assertEquals(mid.y, at.y, 1e-6)
        }
        assertEquals(MapOrientation.FREE, cam.orientation)
    }

    /** While following, a pinch zooms about the watch and keeps following; a twist stops it. */
    @Test
    fun aPinchKeepsFollowingATwistEndsIt() {
        val here = LatLon(32.99, -106.97)
        val pinched = MapCamera().moveAbout(0.5, 0.0, ScreenOffset(30.0, 30.0), ScreenOffset(40.0, 20.0), here, 14.0, 10.0..17.0, 80.0)
        assertTrue(pinched.follow)
        assertNull(pinched.center)
        assertEquals(0.5, pinched.zoomOffset, 1e-12)
        val twisted = MapCamera().moveAbout(0.0, 5.0, ScreenOffset(0.0, 0.0), ScreenOffset(0.0, 0.0), here, 14.0, 10.0..17.0, 80.0)
        assertFalse(twisted.follow)
        assertEquals(here.lat, twisted.center!!.lat, 1e-9)
        assertEquals(here.lon, twisted.center!!.lon, 1e-9)
    }
}
