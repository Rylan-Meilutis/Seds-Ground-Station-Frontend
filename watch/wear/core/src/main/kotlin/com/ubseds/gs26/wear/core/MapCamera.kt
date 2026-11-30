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
 * [panMode]: one-finger drags move the map only in pan mode, turned on with
 * the pan button; otherwise every swipe belongs to the page pager, so the map
 * page can always be left like any other page. Pan mode ends with the pan
 * button, the locate button, on leaving the page, or after [PAN_IDLE_MS]
 * without touching the map ([panTouchedMs], the last toggle or drag).
 */
data class MapCamera(
    val follow: Boolean = true,
    val orientation: MapOrientation = MapOrientation.HEADING,
    /** Centre while not following. */
    val center: LatLon? = null,
    val heldRotationDeg: Double = 0.0,
    val zoomOffset: Double = 0.0,
    val panMode: Boolean = false,
    val panTouchedMs: Long = 0,
) {
    /** The pan button: pan mode on or off. */
    fun togglePanMode(nowMs: Long): MapCamera = copy(panMode = !panMode, panTouchedMs = nowMs)

    /** A drag in pan mode keeps it on. */
    fun touchPan(nowMs: Long): MapCamera = if (panMode) copy(panTouchedMs = nowMs) else this

    /** Pan mode has been idle for [PAN_IDLE_MS]. */
    fun panIdle(nowMs: Long): Boolean = panMode && nowMs - panTouchedMs >= PAN_IDLE_MS

    /** Ends an idle pan mode (checked about once a second). */
    fun endPanIfIdle(nowMs: Long): MapCamera = if (panIdle(nowMs)) copy(panMode = false) else this

    /** Leaving the page (or TalkBack on) ends pan mode. */
    fun endPanMode(): MapCamera = if (panMode) copy(panMode = false) else this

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

    /** Turns the map by [deg] (clockwise, as the fingers turned): free. */
    fun rotate(deg: Double, headingTrueDeg: Double?): MapCamera = copy(
        heldRotationDeg = Geodesy.normalizeDeg(rotationDeg(headingTrueDeg) + deg),
        orientation = MapOrientation.FREE,
    )

    /** The orientation button: north-up to heading-up (with a compass; it follows the watch again), heading-up or free to north-up. */
    fun tapOrientation(headingAvailable: Boolean): MapCamera = when (orientation) {
        MapOrientation.NORTH ->
            if (headingAvailable) copy(orientation = MapOrientation.HEADING, follow = true, center = null) else this
        MapOrientation.HEADING, MapOrientation.FREE -> copy(orientation = MapOrientation.NORTH)
    }

    /** The locate button: back to the watch and following; while already following, back to the fitted zoom. Either way pan mode ends. */
    fun tapLocate(): MapCamera =
        if (follow) copy(zoomOffset = 0.0, panMode = false) else copy(follow = true, center = null, panMode = false)

    /** Another target: back to its fitted zoom. */
    fun targetChanged(): MapCamera = copy(zoomOffset = 0.0)

    companion object {
        /** Pan mode ends this long after the last drag (or the toggle). */
        const val PAN_IDLE_MS = 10_000L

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
        if (watch != null) return UserPosition(watch, PositionSource.WATCH)
        val fix = phoneFix ?: return null
        val pos = LatLon(fix.lat, fix.lon)
        val age = fix.ageMs.coerceAtLeast(0) + (nowMs - receivedAtMs).coerceAtLeast(0)
        if (!pos.valid() || age > PHONE_FIX_MAX_AGE_MS) return null
        return UserPosition(pos, PositionSource.PHONE, age)
    }
}
