package com.ubseds.gs26.wear.core

import kotlin.math.roundToInt

/** Everything the compass page shows for one target, computed from plain inputs. */
data class CompassTarget(
    val id: String,
    val label: String,
    val source: String,
    /** Null until both the watch and the target have a usable position. */
    val distanceM: Double?,
    val distanceText: String,
    /** e.g. `165° S true`; null without a bearing. */
    val bearingText: String?,
    /** Clockwise from 12 o'clock; null without bearing/heading or when near. */
    val arrowDeg: Double?,
    /** True-north bearing from the watch to the target; null without one (also when near, unlike [arrowDeg]). */
    val bearingTrueDeg: Double? = null,
    val ageMs: Long,
    val ageText: String,
    val stale: Boolean,
    /** A saved (manual/fallback) position, not a live fix: the page shows the name alone. */
    val savedPosition: Boolean,
    /** "Within N m — look around" when closer than [Compass.NEAR_M]. */
    val nearText: String?,
    /** The station's predicted position (no signal), not a fix: drawn pink and hollow, never stale by age. */
    val predicted: Boolean = false,
) {
    /** Age line under the bearing: `fix 12s`, or `12s since last fix` for a predicted target. */
    val ageLine: String get() = if (predicted) "$ageText since last fix" else "fix $ageText"

    /** The line under the distance: bearing and fix age, `152° SE true · fix 1s` (`bearing_line` vectors). */
    val bearingLine: String get() = Compass.bearingLine(bearingText, ageLine)
}

/**
 * Direction cue on the compass map, in screen degrees clockwise from the top
 * of the face (`map_cue` vectors): [arrowDeg] from the watch dot toward the
 * target, [facingDeg] the heading wedge on the watch dot.
 */
data class MapCue(val arrowDeg: Double?, val facingDeg: Double?)

object Compass {
    const val NEAR_M = 30.0
    /** The station's predicted rocket position while the rocket is silent. */
    const val PREDICTED_ROCKET_ID = "rocket_predicted"

    /**
     * A landing target (the station's `landing_planned`, any id starting
     * with "landing"): drawn on the map in the landing area's colours
     * (docs/watch-companion.md "Map background"), not as a pink prediction.
     */
    fun isLandingTarget(id: String): Boolean = id.startsWith("landing")

    /**
     * Snapshot targets in the order configured in settings, skipping ones the
     * phone did not send. The predicted rocket position is never in settings
     * and follows `rocket`.
     */
    fun orderedTargets(snapshot: Snapshot, settings: WatchSettings): List<Target> {
        val byId = snapshot.targets.associateBy { it.id }
        return settings.compass.targets
            .filter { it != PREDICTED_ROCKET_ID }
            .flatMap { id -> if (id == "rocket") listOf(id, PREDICTED_ROCKET_ID) else listOf(id) }
            .mapNotNull { byId[it] }
    }

    /** Text for a true-north angle in the user's chosen reference. */
    fun angleText(trueDeg: Double, declinationDeg: Double, magnetic: Boolean): String {
        val shown = if (magnetic) Geodesy.trueToMagneticDeg(trueDeg, declinationDeg) else Geodesy.normalizeDeg(trueDeg)
        val whole = shown.roundToInt() % 360
        return "$whole° ${Geodesy.cardinal(shown)} ${if (magnetic) "mag" else "true"}"
    }

    /**
     * @param watch the watch's own fix, null while waiting for GPS
     * @param headingTrueDeg watch heading relative to true north, null without a heading
     * @param declinationDeg magnetic declination at the watch, east positive
     */
    fun view(
        target: Target,
        watch: LatLon?,
        headingTrueDeg: Double?,
        declinationDeg: Double,
        settings: WatchSettings,
        receivedAtMs: Long,
        nowMs: Long,
    ): CompassTarget {
        val pos = position(target, watch)
        val distance = if (watch != null && pos != null) Geodesy.distanceM(watch, pos) else null
        val bearing = if (watch != null && pos != null) Geodesy.initialBearingDeg(watch, pos) else null
        val near = distance != null && distance < NEAR_M
        val age = currentAgeMs(target.ageMs, receivedAtMs, nowMs)
        return CompassTarget(
            id = target.id,
            label = target.label.ifBlank { target.id },
            source = target.source,
            distanceM = distance,
            distanceText = distance?.let { Format.distance(it, settings.metric) } ?: "--",
            bearingText = bearing?.let { angleText(it, declinationDeg, settings.magneticNorth) },
            arrowDeg = if (bearing != null && headingTrueDeg != null && !near) {
                Geodesy.arrowRotationDeg(bearing, headingTrueDeg)
            } else null,
            bearingTrueDeg = bearing,
            ageMs = age,
            ageText = Format.age(age),
            // A prediction's age is the time since the last fix, so it never goes stale by age.
            stale = target.stale || (!target.predicted && age > settings.compass.staleAfterS * 1000L),
            savedPosition = target.fallback,
            nearText = if (near) "Within ${Format.distance(distance, settings.metric)} — look around" else null,
            predicted = target.predicted,
        )
    }

    /**
     * Cue for a map turned [mapRotationDeg] (the negated true heading while
     * heading-up, 0 north-up): no arrow without a bearing, no wedge without a
     * heading.
     */
    fun mapCue(bearingTrueDeg: Double?, headingTrueDeg: Double?, mapRotationDeg: Double): MapCue = MapCue(
        arrowDeg = bearingTrueDeg?.let { Geodesy.normalizeDeg(it + mapRotationDeg) },
        facingDeg = headingTrueDeg?.let { Geodesy.normalizeDeg(it + mapRotationDeg) },
    )

    /**
     * The screen angle (degrees clockwise from up) of a target's own arrow
     * (the rocket's heading, true degrees) on a map turned [mapRotationDeg];
     * null without a heading (the marker stays a dot).
     */
    fun markerArrowDeg(headingTrueDeg: Double?, mapRotationDeg: Double): Double? =
        headingTrueDeg?.takeIf { it.isFinite() }?.let { Geodesy.normalizeDeg(it + mapRotationDeg) }

    /**
     * Length of the map arrow: up to 10 px short of the target marker
     * ([targetPx] from the watch dot), at least 10 % and at most 20 % of the
     * face's smaller side ([facePx]) so it always reads as an arrow.
     */
    fun cueLengthPx(targetPx: Double, facePx: Double): Double =
        (targetPx - CUE_MARKER_GAP_PX).coerceIn(CUE_MIN_FRACTION * facePx, CUE_MAX_FRACTION * facePx)

    /** Bearing and fix age on one line (`bearing_line` vectors). */
    fun bearingLine(bearingText: String?, ageLine: String): String = listOfNotNull(bearingText, ageLine).joinToString(" · ")

    /**
     * The compass hint about the heading (`heading_hint` vectors): a
     * calibration prompt while the compass is uncalibrated; without a compass
     * on the map "No compass · map north up" (whatever the orientation button
     * was set to: without a heading the map is always drawn north-up), "No
     * compass" when turned by hand, and off the map "No compass on this
     * watch". Null with a working compass, also before its first reading.
     */
    fun headingHint(onMap: Boolean, compass: Boolean, calibrate: Boolean, orientation: MapOrientation): String? = when {
        compass -> if (calibrate) "Move your wrist in a figure-8" else null
        !onMap -> "No compass on this watch"
        orientation == MapOrientation.FREE -> "No compass"
        else -> "No compass · map north up"
    }

    private const val CUE_MARKER_GAP_PX = 10.0
    private const val CUE_MIN_FRACTION = 0.1
    private const val CUE_MAX_FRACTION = 0.2

    /** Target position; demo targets sit at the watch position plus their offset. */
    fun position(target: Target, watch: LatLon?): LatLon? = when {
        target.demoOffset != null -> watch?.validOrNull()
            ?.let { Geodesy.offset(it, target.demoOffset.northM, target.demoOffset.eastM).validOrNull() }
        else -> LatLon(target.lat, target.lon).validOrNull()
    }

    /** Age at send time plus the time since the snapshot arrived. */
    fun currentAgeMs(ageAtSendMs: Long, receivedAtMs: Long, nowMs: Long): Long =
        ageAtSendMs.coerceAtLeast(0) + (nowMs - receivedAtMs).coerceAtLeast(0)
}
