package com.ubseds.gs26.wear.core

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

// Layout of the compass page's text around the map controls
// (docs/watch-companion.md "Compass"). Pure geometry, the same rules as
// WatchCore `CompassLayout.swift` and the `compass_layout` vectors.
//
// The map's two round buttons sit on the right, stacked about the watch
// dot's height: the orientation button (with the north needle) above the
// locate button. No text may cross the band they occupy: the text goes into
// a top band (the banner, the target name, the small subtitle line under
// it and one status line) and a bottom band (one hint, the
// distance and the bearing line), each line one line high and as wide as the
// round face allows at its height. Lines that do not fit are dropped, least
// important first, so text never runs into a button.

/** An axis-aligned rectangle in dp, origin top left. */
data class LayoutRect(val x: Double, val y: Double, val width: Double, val height: Double) {
    val maxX: Double get() = x + width
    val maxY: Double get() = y + height
    val midX: Double get() = x + width / 2
    val midY: Double get() = y + height / 2

    fun intersects(o: LayoutRect): Boolean = x < o.maxX && o.x < maxX && y < o.maxY && o.y < maxY
}

/** One line of compass text, in drawing order. */
enum class CompassLine(val key: String, val priority: Int, val top: Boolean) {
    /** The link banner ("Phone reachable · no update for 6m 36s"). */
    BANNER("banner", 2, true),

    /** The target name (tap for the next target). */
    TITLE("title", 1, true),

    /**
     * A small line under the name: the distance to the target, only when the
     * big distance line below found no room ([CompassLayout.subtitleText]);
     * else nothing is drawn there.
     */
    SUBTITLE("subtitle", 4, true),

    /** One short line: stale, predicted, and the no-tiles / no-compass icons. */
    STATUS("status", 5, true),

    /** One hint that needs the user (phone GPS, waiting for GPS, look around, calibrate). */
    HINT("hint", 6, false),
    DISTANCE("distance", 0, false),

    /** Bearing and fix age. */
    BEARING("bearing", 3, false),
    ;

    companion object {
        fun of(key: String): CompassLine = entries.first { it.key == key }
    }
}

/** Small icons on the status line instead of text lines. */
enum class CompassIcon { NO_TILES, NO_COMPASS }

/** The screen the page is drawn on. */
data class CompassScreen(
    val width: Double,
    val height: Double,
    /** Round face (Wear OS); otherwise a rounded rectangle (Apple Watch). */
    val round: Boolean,
    /** Space taken at the top (the time) and the bottom (the page dots). */
    val safeTop: Double,
    val safeBottom: Double,
    /** The watch dot and the buttons sit at the middle of the screen (Wear OS), not of the safe area. */
    val dotAtScreenCentre: Boolean = true,
) {
    /** The map draws edge to edge: the whole screen, under the time and the page dots. */
    val mapRect: LayoutRect get() = LayoutRect(0.0, 0.0, width, height)

    val dotY: Double get() = if (dotAtScreenCentre) height / 2 else height / 2 + (safeTop - safeBottom) / 2

    /** How far in from each side the shape is over the rows [y0]..[y1]. */
    fun sideInset(y0: Double, y1: Double): Double {
        if (round) {
            val r = min(width, height) / 2
            val cy = height / 2
            val dy = max(abs(y0 - cy), abs(y1 - cy))
            if (dy >= r) return width / 2
            return width / 2 - sqrt(r * r - dy * dy)
        }
        val r = width * CORNER_SHARE
        val dy = max(max(r - y0, y1 - (height - r)), 0.0)
        if (dy <= 0) return 0.0
        return r - sqrt(max(r * r - dy * dy, 0.0))
    }

    /** The rectangle lies inside the screen shape. */
    fun contains(rect: LayoutRect): Boolean {
        val e = 1e-9
        if (rect.x < 0 || rect.y < 0 || rect.maxX > width + e || rect.maxY > height + e) return false
        val inset = sideInset(rect.y, rect.maxY)
        return rect.x >= inset - e && rect.maxX <= width - inset + e
    }

    companion object {
        /** Corner radius of the Apple Watch display, as a share of its width. */
        const val CORNER_SHARE = 0.22
    }
}

/** The map buttons: size and spacing (MapControls uses the same numbers). */
data class CompassControls(
    val size: Double = 28.0,
    /** Centre-to-centre distance of the pan and locate buttons. */
    val step: Double = 34.0,
    val leftMargin: Double = 5.0,
    val rightMargin: Double = 7.0,
)

data class CompassLayout(
    /** Orientation (with the needle), pan, locate. */
    val buttons: List<LayoutRect>,
    /** The band of the buttons and the watch dot: no text in it. */
    val controlZone: LayoutRect,
    /** The lines shown, in drawing order, with their rectangles. */
    val lines: List<Pair<CompassLine, LayoutRect>>,
    /** Lines left out for lack of room. */
    val dropped: List<CompassLine>,
) {
    fun rect(line: CompassLine): LayoutRect? = lines.firstOrNull { it.first == line }?.second

    /** Without room for the status line, a stale target's name is drawn in the warning colour instead. */
    fun titleMarksStale(stale: Boolean): Boolean = stale && CompassLine.STATUS in dropped

    companion object {
        /** Line heights in dp: one line each. */
        val WEAR_HEIGHTS: Map<CompassLine, Double> = mapOf(
            CompassLine.BANNER to 14.0, CompassLine.TITLE to 17.0, CompassLine.SUBTITLE to 12.0, CompassLine.STATUS to 13.0,
            CompassLine.HINT to 13.0, CompassLine.DISTANCE to 28.0, CompassLine.BEARING to 13.0,
        )

        /** Gap kept between the text and the buttons, and inside the shape. */
        const val GAP = 3.0
        const val SIDE_PAD = 4.0

        /**
         * [make], then the subtitle rule: the subtitle (the distance under the
         * name) is left out again whenever the distance line itself found
         * room, so the distance is said once and the line under the name
         * stays empty.
         */
        fun fitted(
            screen: CompassScreen,
            controls: CompassControls = CompassControls(),
            wanted: Collection<CompassLine>,
            heights: Map<CompassLine, Double> = WEAR_HEIGHTS,
        ): CompassLayout {
            val layout = make(screen, controls, wanted, heights)
            if (CompassLine.SUBTITLE !in wanted || layout.rect(CompassLine.DISTANCE) == null) return layout
            return make(screen, controls, wanted.filter { it != CompassLine.SUBTITLE }, heights)
        }

        /** Lays out [wanted] lines on [screen] around [controls] centred at the watch dot. */
        fun make(
            screen: CompassScreen,
            controls: CompassControls = CompassControls(),
            wanted: Collection<CompassLine>,
            heights: Map<CompassLine, Double> = WEAR_HEIGHTS,
        ): CompassLayout {
            val cy = screen.dotY
            val s = controls.size
            // Orientation above locate, both on the right.
            val buttons = listOf(
                LayoutRect(screen.width - controls.rightMargin - s, cy - controls.step / 2 - s / 2, s, s),
                LayoutRect(screen.width - controls.rightMargin - s, cy + controls.step / 2 - s / 2, s, s),
            )
            val zoneTop = cy - controls.step / 2 - s / 2 - GAP
            val zoneBottom = cy + controls.step / 2 + s / 2 + GAP
            val zone = LayoutRect(0.0, zoneTop, screen.width, zoneBottom - zoneTop)
            val order = CompassLine.entries.filter { it in wanted }
            val top = order.filter { it.top }.toMutableList()
            val bottom = order.filter { !it.top }.toMutableList()
            val dropped = mutableListOf<CompassLine>()
            fun height(l: List<CompassLine>) = l.sumOf { heights[it] ?: 14.0 }
            fun fit(list: MutableList<CompassLine>, room: Double) {
                while (height(list) > room) {
                    val worst = list.maxByOrNull { it.priority } ?: break
                    list.remove(worst)
                    dropped += worst
                }
            }
            fit(top, max(0.0, zoneTop - screen.safeTop))
            fit(bottom, max(0.0, screen.height - screen.safeBottom - zoneBottom))
            val lines = mutableListOf<Pair<CompassLine, LayoutRect>>()
            var y = screen.safeTop
            for (l in top) {
                val h = heights[l] ?: 14.0
                lines += l to row(screen, y, h)
                y += h
            }
            y = screen.height - screen.safeBottom - height(bottom)
            for (l in bottom) {
                val h = heights[l] ?: 14.0
                lines += l to row(screen, y, h)
                y += h
            }
            return CompassLayout(buttons, zone, lines, dropped)
        }

        private fun row(screen: CompassScreen, y: Double, h: Double): LayoutRect {
            val inset = screen.sideInset(y, y + h) + SIDE_PAD
            return LayoutRect(inset, y, max(0.0, screen.width - 2 * inset), h)
        }

        /**
         * The small line under the name: the [distance] (null while the watch
         * has no position) when the big distance line is not shown
         * ([distanceShown] false: it found no room); otherwise nothing, so the
         * distance is said once. A saved (not live) station position is not
         * spelled out: the name alone.
         */
        fun subtitleText(distance: String?, distanceShown: Boolean): String? =
            distance?.takeIf { !distanceShown && it.isNotEmpty() }

        /** The status line's words: predicted and stale, short. */
        fun statusText(stale: Boolean, predicted: Boolean): String? {
            val parts = mutableListOf<String>()
            if (predicted) parts += "Predicted"
            if (stale) parts += "Stale"
            return parts.takeIf { it.isNotEmpty() }?.joinToString(" · ")
        }

        /**
         * The lines the map page asks for: the target name, the one banner
         * when there is one, the distance once it is known, and at most one
         * short status line: the [hint] (something needs the user, or the map
         * has nothing to draw here), else the [status] (stale, predicted,
         * the no-tiles / no-compass icons), else the bearing. The map stays
         * full-bleed; nothing else is drawn over it. With the distance known
         * the subtitle is asked for too; [fitted] keeps it only where the
         * distance line found no room.
         */
        fun mapLines(
            banner: Boolean,
            distanceKnown: Boolean,
            hint: Boolean,
            status: Boolean,
        ): List<CompassLine> = buildList {
            add(CompassLine.TITLE)
            if (distanceKnown) add(CompassLine.SUBTITLE)
            if (banner) add(CompassLine.BANNER)
            if (distanceKnown) add(CompassLine.DISTANCE)
            when {
                hint -> add(CompassLine.HINT)
                status -> add(CompassLine.STATUS)
                distanceKnown -> add(CompassLine.BEARING)
            }
        }

        /** The icons that replace the "no map tiles" and "no compass" lines (their text stays the label). */
        fun icons(tileHint: String?, compass: Boolean): List<CompassIcon> = buildList {
            if (tileHint != null) add(CompassIcon.NO_TILES)
            if (!compass) add(CompassIcon.NO_COMPASS)
        }

        /**
         * The one banner the compass page has room for, the first of the
         * banners the other pages stack: the offline-data banner, the station when not fine, the
         * phone link when warning, direct-link trouble.
         */
        fun banner(status: ConnectionStatus, demo: Boolean): StatusLine? {
            if (demo) return StatusLine(ConnectionStatus.OFFLINE_DATA, StatusTone.WARN)
            status.station?.takeIf { it.tone != StatusTone.OK }?.let { return it }
            if (status.phone.tone == StatusTone.ALERT || status.phone.tone == StatusTone.WARN) return status.phone
            return status.direct?.takeIf { it.tone == StatusTone.ALERT }
        }
    }
}
