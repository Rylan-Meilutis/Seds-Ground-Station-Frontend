package com.ubseds.gs26.wear.core

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/**
 * A location sample: position, and when the OS gives them, the fix time (ms,
 * same clock as `now`), accuracy radius (m), speed (m/s) and course (degrees
 * true). The phone's (docs/user-motion.md, `user_motion` vectors; the web map
 * static/ground_map/15_user_motion.js and WatchCore `UserMotion` do the same).
 */
data class MotionFix(
    val lat: Double,
    val lon: Double,
    val atMs: Long? = null,
    val accuracyM: Double? = null,
    val speedMps: Double? = null,
    val courseDeg: Double? = null,
)

/** The viewer drawn at a time; [moving]: the dot still changes, so keep drawing frames. */
data class MotionPoint(val lat: Double, val lon: Double, val moving: Boolean)

/**
 * The watch dot between fixes: dead reckoning along the last fix's course at
 * its speed for at most [HORIZON_MS] and never past its accuracy radius, and a
 * new fix faded in (smoothstep, about one fix interval) instead of a jump. The
 * same fix again changes nothing, so a standing wearer draws no frames.
 */
class UserMotion {
    private data class Fix(val lat: Double, val lon: Double, val atMs: Long, val accuracyM: Double?, val vNorth: Double, val vEast: Double)
    private data class Blend(val north: Double, val east: Double, val startMs: Long, val durMs: Double)

    private var fix: Fix? = null
    private var blend: Blend? = null
    private var intervalMs = 1000.0
    private var lastFixAtMs: Long? = null

    enum class Added { SNAP, BLEND, SAME }

    /** Takes [sample] arriving at [nowMs]; null when it is no position. */
    fun add(sample: MotionFix, nowMs: Long): Added? {
        val next = normalize(sample, nowMs) ?: return null
        val prev = fix
        if (prev != null && prev.lat == next.lat && prev.lon == next.lon && prev.vNorth == next.vNorth && prev.vEast == next.vEast) {
            return Added.SAME
        }
        val drawn = positionAt(nowMs)
        lastFixAtMs?.let { last ->
            val gap = (nowMs - last).toDouble()
            if (gap > 0 && gap < 10_000) intervalMs = intervalMs * 0.6 + gap * 0.4
        }
        lastFixAtMs = nowMs
        fix = next
        if (drawn == null) {
            blend = null
            return Added.SNAP
        }
        val start = trackAt(next, nowMs)
        val (north, east) = offsetM(start.first, start.second, drawn.lat, drawn.lon)
        if (hypot(north, east) >= SNAP_M) {
            blend = null
            return Added.SNAP
        }
        blend = Blend(north, east, nowMs, intervalMs.coerceIn(BLEND_MIN_MS, BLEND_MAX_MS))
        return Added.BLEND
    }

    /** Where the dot is at [tMs]; null before the first fix. */
    fun positionAt(tMs: Long): MotionPoint? {
        val f = fix ?: return null
        val base = trackAt(f, tMs)
        var lat = base.first
        var lon = base.second
        var moving = base.third
        blend?.let { b ->
            val u = ((tMs - b.startMs) / b.durMs).coerceIn(0.0, 1.0)
            val k = 1 - u * u * (3 - 2 * u)
            if (hypot(b.north, b.east) * k >= STILL_M) {
                val p = moveM(lat, lon, b.north * k, b.east * k)
                lat = p.first
                lon = p.second
                moving = true
            }
        }
        return MotionPoint(lat, lon, moving)
    }

    private fun normalize(s: MotionFix, nowMs: Long): Fix? {
        if (!s.lat.isFinite() || !s.lon.isFinite() || abs(s.lat) > 90 || abs(s.lon) > 180) return null
        if (abs(s.lat) < 1e-6 && abs(s.lon) < 1e-6) return null
        val speed = s.speedMps
        val course = s.courseDeg
        var vNorth = 0.0
        var vEast = 0.0
        if (speed != null && speed.isFinite() && speed >= MIN_SPEED_MPS && course != null && course.isFinite() && course >= 0) {
            val r = course * PI / 180
            vNorth = speed * cos(r)
            vEast = speed * sin(r)
        }
        val acc = s.accuracyM?.takeIf { it.isFinite() && it > 0 }
        return Fix(s.lat, s.lon, min(s.atMs ?: nowMs, nowMs), acc, vNorth, vEast)
    }

    /** (lat, lon, extrapolating) on the fix's own track at [tMs]. */
    private fun trackAt(f: Fix, tMs: Long): Triple<Double, Double, Boolean> {
        val speed = hypot(f.vNorth, f.vEast)
        if (speed <= 0) return Triple(f.lat, f.lon, false)
        val dt = (tMs - f.atMs).toDouble().coerceIn(0.0, HORIZON_MS)
        var reach = speed * dt / 1000
        val cap = f.accuracyM ?: Double.POSITIVE_INFINITY
        val capped = reach >= cap
        if (capped) reach = cap
        val p = moveM(f.lat, f.lon, f.vNorth / speed * reach, f.vEast / speed * reach)
        return Triple(p.first, p.second, !capped && (tMs - f.atMs) < HORIZON_MS)
    }

    companion object {
        const val HORIZON_MS = 2000.0
        const val BLEND_MIN_MS = 250.0
        const val BLEND_MAX_MS = 1200.0
        const val MIN_SPEED_MPS = 0.4
        const val SNAP_M = 120.0
        const val STILL_M = 0.02
        const val HEADING_TAU_MS = 90.0
        const val HEADING_SETTLE_DEG = 0.15
        private const val M_PER_DEG_LAT = 111_320.0

        private fun offsetM(aLat: Double, aLon: Double, bLat: Double, bLon: Double): Pair<Double, Double> {
            var dLon = bLon - aLon
            if (dLon > 180) dLon -= 360
            if (dLon < -180) dLon += 360
            return (bLat - aLat) * M_PER_DEG_LAT to dLon * M_PER_DEG_LAT * cos(aLat * PI / 180)
        }

        private fun moveM(lat: Double, lon: Double, north: Double, east: Double): Pair<Double, Double> {
            val nLat = (lat + north / M_PER_DEG_LAT).coerceIn(-90.0, 90.0)
            var nLon = lon + east / (M_PER_DEG_LAT * max(1e-6, cos(lat * PI / 180)))
            if (nLon > 180) nLon -= 360
            if (nLon < -180) nLon += 360
            return nLat to nLon
        }

        /** The shortest signed turn from [a] to [b], degrees in (-180, 180]. */
        fun turnDeg(a: Double, b: Double): Double {
            val d = ((b - a) % 360 + 540) % 360 - 180
            return if (d == -180.0) 180.0 else d
        }

        /**
         * One frame of the heading low-pass: [current] turns toward [target]
         * over [dtMs] the short way round, never past it; settled = no more frames.
         */
        fun headingStep(current: Double?, target: Double, dtMs: Double, tauMs: Double = HEADING_TAU_MS): Pair<Double, Boolean> {
            val t = ((target % 360) + 360) % 360
            if (!t.isFinite()) return (current ?: 0.0) to true
            if (current == null || !current.isFinite()) return t to true
            val diff = turnDeg(current, t)
            if (abs(diff) < HEADING_SETTLE_DEG) return t to true
            val alpha = 1 - exp(-max(0.0, dtMs) / max(1.0, tauMs))
            val next = ((current + diff * alpha) % 360 + 360) % 360
            if (abs(turnDeg(next, t)) < HEADING_SETTLE_DEG) return t to true
            return next to false
        }
    }
}
