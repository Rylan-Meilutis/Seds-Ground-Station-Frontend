package com.ubseds.gs26.wear.core

import kotlin.math.atan
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sinh

// Compass map camera (docs/watch-companion.md "Map background"): pan,
// rotate and zoom on the watch, with the station map's follow and
// orientation controls. Checked against the `map_view` vectors in
// watch/test-vectors.json, like the Swift core.

/**
 * How the compass map turns, like the station map's orientation control:
 * north-up, heading-up (the watch's compass heading at the top) or free
 * (turned by hand).
 */
enum class MapOrientation { NORTH, HEADING, FREE }

/** Where the watch dot comes from: the watch's own GPS, or the phone's relayed fix while the watch has none. */
enum class PositionSource { WATCH, PHONE }

data class UserPosition(val position: LatLon, val source: PositionSource, val ageMs: Long = 0)

/** Screen offset in px from the view centre, x right, y down. */
data class ScreenOffset(val x: Double, val y: Double)

/**
 * The compass map's camera state. [follow] keeps the watch in the middle;
 * panning stops it, the locate button starts it again. [heldRotationDeg] is
 * the rotation while free, and the rotation kept while heading-up without
 * follow (panned away). [zoomOffset] is zoom levels from the zoom fitted to
 * the target (rotary input changes it).
 *
 * Gestures as on the phone's maps (docs/backend-contract.md §12): panning
 * and turning by hand stop following; zooming keeps it (about the watch,
 * which stays in the middle); switching orientation with the button keeps
 * it. A one-finger drag pans directly, an edge swipe changes page
 * ([MapDrag]); two fingers zoom and turn about their midpoint ([TwoFingers],
 * [moveAbout]).
 */
data class MapCamera(
    val follow: Boolean = true,
    val orientation: MapOrientation = MapOrientation.HEADING,
    /** Centre while not following. */
    val center: LatLon? = null,
    val heldRotationDeg: Double = 0.0,
    val zoomOffset: Double = 0.0,
) {
    /**
     * Rotation drawn, degrees clockwise: 0 north-up, the held angle while
     * free, the negated true heading while heading-up and following, the
     * held angle while heading-up and panned away. Heading-up without a
     * heading (no rotation-vector sensor, an unreliable one, no reading yet)
     * is drawn north-up; it turns again when a heading arrives.
     */
    fun rotationDeg(headingTrueDeg: Double?): Double = when (orientation) {
        MapOrientation.NORTH -> 0.0
        MapOrientation.FREE -> Geodesy.normalizeDeg(heldRotationDeg)
        MapOrientation.HEADING -> when {
            headingTrueDeg == null -> 0.0
            follow -> Geodesy.normalizeDeg(-headingTrueDeg)
            else -> Geodesy.normalizeDeg(heldRotationDeg)
        }
    }

    /** Heading-up is in effect (what the orientation button shows): chosen, and a heading to turn by. Otherwise it shows north-up. */
    fun headingUp(headingTrueDeg: Double?): Boolean = orientation == MapOrientation.HEADING && headingTrueDeg != null

    /** The view's centre: [user] (the watch, or the target before a fix) while following, else where the map was panned to. */
    fun viewCenter(user: LatLon?): LatLon? = if (follow) user else center ?: user

    /** Zoom drawn: the fitted zoom plus the rotary offset, within [range]. */
    fun viewZoom(fit: Double, range: ClosedFloatingPointRange<Double>): Double =
        (fit + zoomOffset).coerceIn(range.start, range.endInclusive)

    /**
     * A drag of ([dx], [dy]) px from the view centre [from] at [zoom]: the map
     * moves with the finger and stops following (heading-up keeps the
     * rotation it had).
     */
    fun pan(dx: Double, dy: Double, from: LatLon, zoom: Double, headingTrueDeg: Double?): MapCamera {
        val rotation = rotationDeg(headingTrueDeg)
        val held = if (follow) rotation else heldRotationDeg
        return copy(
            follow = false,
            heldRotationDeg = held,
            center = MapGeometry.panned(from.lat, from.lon, zoom, rotation, dx, dy),
        )
    }

    /**
     * Stops following where the view is now: the centre stays at [from] (the
     * view centre) and heading-up keeps the rotation it had, as a pan does.
     */
    fun stopFollowing(from: LatLon, headingTrueDeg: Double?): MapCamera =
        if (!follow) this else copy(follow = false, heldRotationDeg = rotationDeg(headingTrueDeg), center = from)

    /**
     * Turns the map by [deg] (clockwise, as the fingers turned) about the view
     * centre [from]: free, and it stops following, as on the phone's map.
     */
    fun rotate(deg: Double, headingTrueDeg: Double?, from: LatLon): MapCamera =
        stopFollowing(from, headingTrueDeg).let {
            it.copy(heldRotationDeg = Geodesy.normalizeDeg(it.rotationDeg(headingTrueDeg) + deg), orientation = MapOrientation.FREE)
        }

    /**
     * A zoom by [levels] and a turn by [deg] about a point, as a pinch, a
     * twist or a double tap: the ground under [from] (px from the view
     * centre) ends up under [to] (the fingers' midpoint before and after, so
     * the map slides with it). [center] is the view centre now, [fit] and
     * [range] the zoom's. A turn, or [release] (two fingers sliding), stops
     * following; while still following only the zoom applies, about the
     * watch in the middle, as the phone's map does. The zoom stays within
     * [range] ([clampedOffset]); the anchor uses the zoom actually drawn.
     */
    fun moveAbout(
        levels: Double,
        deg: Double,
        from: ScreenOffset,
        to: ScreenOffset,
        center: LatLon,
        fit: Double,
        range: ClosedFloatingPointRange<Double>,
        headingTrueDeg: Double?,
        release: Boolean = false,
    ): MapCamera {
        val zoomBefore = viewZoom(fit, range)
        val rotationBefore = rotationDeg(headingTrueDeg)
        var cam = if (release) stopFollowing(center, headingTrueDeg) else this
        if (deg != 0.0) cam = cam.rotate(deg, headingTrueDeg, center)
        if (levels != 0.0) cam = cam.copy(zoomOffset = clampedOffset(cam.zoomOffset + levels, fit, range))
        if (cam.follow) return cam
        val ground = MapGeometry.unproject(from.x, from.y, center.lat, center.lon, zoomBefore, rotationBefore)
        return cam.copy(
            center = MapGeometry.unproject(
                -to.x, -to.y, ground.lat, ground.lon, cam.viewZoom(fit, range), cam.rotationDeg(headingTrueDeg),
            ),
        )
    }

    /**
     * The orientation button: north-up to heading-up (with a compass; it
     * follows the watch again), heading-up or free to north-up. Switching
     * orientation is not a turn by hand: a tap keeps following.
     */
    /** What [tapOrientation] does from here (`orientation_tap` vectors). */
    fun orientationTap(headingAvailable: Boolean): OrientationTap = when (orientation) {
        MapOrientation.NORTH -> if (headingAvailable) OrientationTap.HEADING_UP else OrientationTap.NO_COMPASS
        // Heading-up without a heading was drawn north-up already.
        MapOrientation.HEADING -> if (headingAvailable) OrientationTap.NORTH_UP else OrientationTap.NO_COMPASS
        MapOrientation.FREE -> OrientationTap.NORTH_UP
    }

    /** What the orientation button shows. */
    fun orientationButton(headingAvailable: Boolean): OrientationButton = when {
        orientation == MapOrientation.FREE -> OrientationButton.TURNED
        orientation == MapOrientation.HEADING && headingAvailable -> OrientationButton.HEADING_UP
        headingAvailable -> OrientationButton.NORTH_UP
        else -> OrientationButton.NO_COMPASS
    }

    fun tapOrientation(headingAvailable: Boolean): MapCamera = when (orientation) {
        MapOrientation.NORTH ->
            if (headingAvailable) copy(orientation = MapOrientation.HEADING, follow = true, center = null) else this
        MapOrientation.HEADING, MapOrientation.FREE -> copy(orientation = MapOrientation.NORTH)
    }

    /** The locate button: back to the watch and following; while already following, back to the fitted zoom. */
    fun tapLocate(): MapCamera =
        if (follow) copy(zoomOffset = 0.0) else copy(follow = true, center = null)

    /** Another target: back to its fitted zoom. */
    fun targetChanged(): MapCamera = copy(zoomOffset = 0.0)

    companion object {
        /** A double tap zooms in this many levels at the tapped point. */
        const val DOUBLE_TAP_LEVELS = 1.0

        /**
         * The compass page draws the map when the map background is on, it
         * has a centre, and some tiles are cached or the watch has no
         * working compass ([compass] false: no rotation-vector sensor, or an
         * unreliable one). Without one the plain arrow cannot point, while
         * the north-up map still shows the watch, the targets and the arrow
         * toward the selected one.
         */
        fun showsMap(enabled: Boolean, hasCenter: Boolean, tilesCached: Boolean, compass: Boolean): Boolean =
            enabled && hasCenter && (tilesCached || !compass)

        /** Rotary offset kept so the view zoom stays within [range]. */
        fun clampedOffset(offset: Double, fit: Double, range: ClosedFloatingPointRange<Double>): Double =
            offset.coerceIn(range.start - fit, range.endInclusive - fit)
    }
}

/** Screen geometry of the compass map (`map_view` vectors). */
object MapGeometry {
    /** Screen offset of a point from the view centre on a map turned [rotationDeg] clockwise. */
    fun screenOffset(lat: Double, lon: Double, centerLat: Double, centerLon: Double, zoom: Double, rotationDeg: Double): ScreenOffset {
        val (dx, dy) = MapTiles.project(lat, lon, centerLat, centerLon, zoom)
        val r = Math.toRadians(rotationDeg)
        return ScreenOffset(dx * cos(r) - dy * sin(r), dx * sin(r) + dy * cos(r))
    }

    /** The point at screen offset ([x], [y]) from the view centre: the inverse of [screenOffset]. */
    fun unproject(x: Double, y: Double, centerLat: Double, centerLon: Double, zoom: Double, rotationDeg: Double): LatLon {
        val r = Math.toRadians(rotationDeg)
        val dx = x * cos(r) + y * sin(r)
        val dy = -x * sin(r) + y * cos(r)
        val (cu, cv) = MapTiles.tileXY(centerLat, centerLon, 0)
        val scale = MapTiles.TILE_PX * 2.0.pow(zoom)
        val u = cu + dx / scale
        val v = (cv + dy / scale).coerceIn(0.0, 1.0)
        val lat = Math.toDegrees(atan(sinh(Math.PI * (1 - 2 * v))))
        val lon = Geodesy.normalizeDeg(u * 360 - 180 + 180) - 180
        return LatLon(lat, lon)
    }

    /** The centre after dragging the finger ([dx], [dy]) px: the map moves with it. */
    fun panned(centerLat: Double, centerLon: Double, zoom: Double, rotationDeg: Double, dx: Double, dy: Double): LatLon =
        unproject(-dx, -dy, centerLat, centerLon, zoom, rotationDeg)

    /** Angle of a screen offset, degrees clockwise from the top, 0 for none. */
    fun screenAngleDeg(dx: Double, dy: Double): Double = Geodesy.normalizeDeg(Math.toDegrees(atan2(dx, -dy)))

    /**
     * Two-finger twist: how far the line between the fingers turned from
     * ([a1], [a2]) to ([b1], [b2]), clockwise positive, the short way round.
     * Added to the map rotation, the map turns with the fingers.
     */
    fun twistDeg(a1: ScreenOffset, a2: ScreenOffset, b1: ScreenOffset, b2: ScreenOffset): Double =
        Geodesy.signedDeltaDeg(screenAngleDeg(a2.x - a1.x, a2.y - a1.y), screenAngleDeg(b2.x - b1.x, b2.y - b1.y))

    /** One finger on the rotate control: how far it turned around [pivot]. */
    fun turnDeg(pivot: ScreenOffset, from: ScreenOffset, to: ScreenOffset): Double =
        Geodesy.signedDeltaDeg(screenAngleDeg(from.x - pivot.x, from.y - pivot.y), screenAngleDeg(to.x - pivot.x, to.y - pivot.y))

    /**
     * Rotary zoom range for the cached tile levels: half a level below the
     * lowest (still drawn from it) to two above the highest (cut from
     * ancestors), within 1–20; 10–17 with nothing cached.
     */
    fun viewZoomRange(keys: Iterable<String>): ClosedFloatingPointRange<Double> {
        val zs = keys.mapNotNull { TileId.parse(it)?.z }
        val lo = zs.minOrNull() ?: return MapTiles.MIN_VIEW_ZOOM..MapTiles.MAX_VIEW_ZOOM
        val hi = zs.max()
        return (lo - 0.5).coerceAtLeast(1.0)..(hi + 2.0).coerceAtMost(20.0)
    }

    /** Oldest phone fix the map still uses while the watch has none. */
    const val PHONE_FIX_MAX_AGE_MS = 120_000L

    /** The watch's own fix, else the phone's relayed one while it is at most [PHONE_FIX_MAX_AGE_MS] old. */
    fun userPosition(watch: LatLon?, phoneFix: PhoneFix?, receivedAtMs: Long, nowMs: Long): UserPosition? {
        watch?.validOrNull()?.let { return UserPosition(it, PositionSource.WATCH) }
        val fix = phoneFix ?: return null
        val pos = LatLon(fix.lat, fix.lon)
        val age = fix.ageMs.coerceAtLeast(0) + (nowMs - receivedAtMs).coerceAtLeast(0)
        if (!pos.valid() || age > PHONE_FIX_MAX_AGE_MS) return null
        return UserPosition(pos, PositionSource.PHONE, age)
    }
}

/** What a tap on the map's orientation button did. */
enum class OrientationTap(val wire: String) {
    /** The map turns with the watch's heading (and follows the watch). */
    HEADING_UP("heading_up"),

    /** Back to north-up (from heading-up or a turn by hand). */
    NORTH_UP("north_up"),

    /** Nothing to switch to: no heading. The page says "No compass" for a moment; dragging still turns the map. */
    NO_COMPASS("no_compass"),
}

/** The orientation button's look. */
enum class OrientationButton(val wire: String, val label: String) {
    HEADING_UP("heading_up", "Heading up. Tap for north up"),
    NORTH_UP("north_up", "North up. Tap for heading up"),
    TURNED("turned", "Map turned by hand. Tap for north up"),
    NO_COMPASS("no_compass", "No compass. North up; drag the button around to turn the map"),
    ;

    companion object {
        /** The notice shown for a moment after a tap that could not switch. */
        const val NO_COMPASS_NOTICE = "No compass · drag to turn"
    }
}
