package com.ubseds.gs26.wear.core

import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.log2
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

// Compass map gestures (docs/watch-companion.md "Map background"), as on
// the phone's maps (docs/backend-contract.md §12, map-3d.js) and the Apple
// Watch (WatchCore MapDrag).

/**
 * What a one-finger drag on the compass map does, decided where it starts
 * (the Apple Watch's `MapDrag`, the same `map_drag` vectors): anywhere but
 * the outer [PAGE_EDGE] dp it pans the map (and stops following); from the
 * left or right edge it is a page swipe, so the map page is left without a
 * pan button. On Wear OS the map simply leaves an edge drag alone and the
 * pager takes it, following the finger, so the page changes once.
 */
enum class MapDrag {
    PAN,
    /** Started at the left edge (a swipe right goes to the previous page). */
    LEFT_EDGE,
    /** Started at the right edge (a swipe left goes to the next page). */
    RIGHT_EDGE;

    companion object {
        /** Width of the edge strips that page instead of panning (dp; Apple Watch: pt). */
        const val PAGE_EDGE = 20.0

        /** [startX] and [width] in dp. */
        fun kind(startX: Double, width: Double): MapDrag = when {
            startX <= PAGE_EDGE -> LEFT_EDGE
            startX >= width - PAGE_EDGE -> RIGHT_EDGE
            else -> PAN
        }

        /** A page swipe must travel this far (dp), mostly sideways. */
        const val PAGE_SWIPE_MIN = 24.0

        /**
         * Where a one-finger drag goes so far (the Apple Watch's
         * `MapDrag.route`, the `map_drag_route` vectors): [MapDragRoute.MAP]
         * from the interior (pan, or turn on the orientation button); from an
         * edge, [MapDragRoute.PREVIOUS] / [MapDragRoute.NEXT] once it has gone
         * [PAGE_SWIPE_MIN] sideways the right way, else [MapDragRoute.NONE]
         * (it never moves the map). On Wear OS the pager itself takes edge
         * drags; this pins the same rule on both watches.
         */
        fun route(startX: Double, width: Double, dx: Double, dy: Double): MapDragRoute {
            val kind = kind(startX, width)
            if (kind == PAN) return MapDragRoute.MAP
            if (abs(dx) < PAGE_SWIPE_MIN || abs(dx) <= abs(dy)) return MapDragRoute.NONE
            return when {
                kind == LEFT_EDGE && dx > 0 -> MapDragRoute.PREVIOUS
                kind == RIGHT_EDGE && dx < 0 -> MapDragRoute.NEXT
                else -> MapDragRoute.NONE
            }
        }
    }
}

/** What a drag on the map does ([MapDrag.route]); [step] is the page change. */
enum class MapDragRoute(val key: String, val step: Int) {
    MAP("map", 0),
    PREVIOUS("previous", -1),
    NEXT("next", 1),
    NONE("none", 0),
}

/**
 * What rotary input (crown or bezel; Apple Watch: the Digital Crown) does on
 * a page, and whether the page may show a scroll or position indicator (the
 * Apple Watch's `MapCrown`, the `page_crown` and `crown_zoom` vectors). On
 * the map (compass) page rotary input zooms the map, whether or not tiles
 * are cached (nothing cached: the 10-17 range), so the watch, the targets
 * and the arrow scale with or without a background; it never changes page
 * there (paging off the map page: the edge swipes, [MapDrag], and the page
 * dots). The map page shows no scroll or position indicator. Other pages
 * keep their own rotary use (scrolling, the Actions grid, volume).
 */
object MapCrown {
    /** Rotary px per zoom level (a haptic tick at every whole level). */
    const val ROTARY_PX_PER_LEVEL = 240.0

    /** Rotary input zooms the map on this page (the compass page only). */
    fun zoomsMap(kind: String): Boolean = kind == PageKind.COMPASS

    /** This page may show a scroll or position indicator: every page but the map page. */
    fun showsScrollIndicator(kind: String): Boolean = !zoomsMap(kind)

    /** The zoom offset after [px] of rotary input, within [range] ([MapCamera.clampedOffset]). */
    fun rotaryOffset(offset: Double, px: Double, fit: Double, range: ClosedFloatingPointRange<Double>): Double =
        if (!px.isFinite()) offset else MapCamera.clampedOffset(offset + px / ROTARY_PX_PER_LEVEL, fit, range)
}

/**
 * One step of a two-finger gesture for [MapCamera.moveAbout]: zoom by
 * [levels], turn by [deg] (clockwise), the ground under [from] moved to
 * [to] (the fingers' midpoint, px from the view centre); [release]: the
 * gesture stops following (a twist, or two fingers sliding together).
 */
data class TwoFingerStep(
    val levels: Double,
    val deg: Double,
    val from: ScreenOffset,
    val to: ScreenOffset,
    val release: Boolean,
)

/**
 * Two fingers on the compass map, as on the phone's maps (map-3d.js
 * `classifyTwoFinger`, `twoFingerJoins`; MapLibre's thresholds). Nothing
 * moves until the gesture is decided from the fingers' motion since they
 * went down ([DECIDE] per finger): a pinch, a twist or a slide, whichever
 * moved the fingers most (a twist counts [ROTATE_WEIGHT]; a tie is a
 * pinch). The motion so far is then applied, so none is lost. A pinch
 * zooms about the fingers' midpoint and turns too only past a
 * [ROTATE_JOIN] twist (arc on the smaller spacing); a twist turns about it
 * and zooms too only past a [ZOOM_JOIN_LOG2] spread (about 7%); a slide
 * pans with the midpoint, and joins either the same way. The ground under
 * the midpoint stays under it and slides with it. Positions are px from
 * the view centre; [pxPerDp] scales the thresholds (dp, like the phone's
 * CSS px).
 */
class TwoFingers(a: ScreenOffset, b: ScreenOffset, private val pxPerDp: Double = 1.0) {
    enum class Kind { PINCH, TWIST, SLIDE }

    private val startA = a
    private val startB = b
    private var prevA = a
    private var prevB = b

    var kind: Kind? = null
        private set
    var zooming = false
        private set
    var turning = false
        private set

    /** The fingers moved to [a] and [b]: the step to apply, null while undecided. */
    fun move(a: ScreenOffset, b: ScreenOffset): TwoFingerStep? {
        if (kind == null) {
            if (!settled(a, b)) return null
            kind = classify(a, b) ?: return null
        }
        val spanStart = spacing(startA, startB)
        val spanNow = spacing(a, b)
        val turnFromStart = abs(twistRad(startA, startB, a, b))
        zooming = zooming || kind == Kind.PINCH ||
            (spanStart > 1 && spanNow > 1 && abs(log2(spanNow / spanStart)) >= ZOOM_JOIN_LOG2)
        turning = turning || kind == Kind.TWIST ||
            turnFromStart * min(spanStart, spanNow) / 2 >= ROTATE_JOIN * pxPerDp
        val spanPrev = spacing(prevA, prevB)
        val step = TwoFingerStep(
            levels = if (zooming && spanPrev > 1 && spanNow > 1) log2(spanNow / spanPrev) else 0.0,
            deg = if (turning) MapGeometry.twistDeg(prevA, prevB, a, b) else 0.0,
            from = mid(prevA, prevB),
            to = mid(a, b),
            release = kind == Kind.SLIDE || turning,
        )
        prevA = a
        prevB = b
        return step
    }

    /** Both fingers moved, or one went well past the threshold (touch screens report fingers one at a time). */
    private fun settled(a: ScreenOffset, b: ScreenOffset): Boolean {
        val movedA = dist(startA, a)
        val movedB = dist(startB, b)
        return (movedA > 0 && movedB > 0) || max(movedA, movedB) >= 3 * DECIDE * pxPerDp
    }

    private fun classify(a: ScreenOffset, b: ScreenOffset): Kind? {
        val slide = dist(mid(startA, startB), mid(a, b))
        val pinch = abs(spacing(a, b) - spacing(startA, startB)) / 2
        val twist = abs(twistRad(startA, startB, a, b)) * max(spacing(startA, startB), spacing(a, b)) / 2 * ROTATE_WEIGHT
        val best = max(slide, max(pinch, twist))
        if (best < DECIDE * pxPerDp) return null
        return when (best) {
            pinch -> Kind.PINCH
            slide -> Kind.SLIDE
            else -> Kind.TWIST
        }
    }

    companion object {
        /** Per-finger travel (dp) before a two-finger gesture is decided. */
        const val DECIDE = 10.0
        /** A twist counts this much against a slide or a pinch. */
        const val ROTATE_WEIGHT = 0.75
        /** A pinch or slide also turns past this twist (dp of arc). */
        const val ROTATE_JOIN = 25.0
        /** A twist or slide also zooms past this spread (log2; about 7%). */
        const val ZOOM_JOIN_LOG2 = 0.1

        fun mid(a: ScreenOffset, b: ScreenOffset) = ScreenOffset((a.x + b.x) / 2, (a.y + b.y) / 2)
        private fun spacing(a: ScreenOffset, b: ScreenOffset) = dist(a, b)
        private fun dist(a: ScreenOffset, b: ScreenOffset) = hypot(b.x - a.x, b.y - a.y)

        /** How far the line a1→a2 turned to b1→b2, radians, the short way round. */
        private fun twistRad(a1: ScreenOffset, a2: ScreenOffset, b1: ScreenOffset, b2: ScreenOffset): Double {
            val d = atan2(b2.y - b1.y, b2.x - b1.x) - atan2(a2.y - a1.y, a2.x - a1.x)
            return atan2(sin(d), cos(d))
        }
    }
}
