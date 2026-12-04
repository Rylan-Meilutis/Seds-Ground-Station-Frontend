package com.ubseds.gs26.wear.core

import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

// The watch's Actions lock and the Actions tab's layout; same rules as
// WatchCore ActionsLock.swift (docs/watch-companion.md "Page actions").

/**
 * The watch's Actions lock. Locked is the safe state and the state on every
 * launch: every action button but Abort is dimmed with a lock badge, and
 * [commandGate] refuses every press but Abort before anything is sent, on any
 * path. Abort bypasses the lock: a manual Abort is never delayed. The user unlocks
 * with a deliberate tap and the "Unlock actions?" prompt (from the lock glyph
 * or a locked button); it locks again by itself [RELOCK_AFTER_MS] after the
 * unlock, when the app leaves the screen, or with a tap on the glyph. Held in
 * memory only: never stored, never synced, so no restart, phone push or
 * settings sync can unlock it. Times are monotonic milliseconds (uptime), so
 * a wall-clock change cannot keep it unlocked.
 */
class ActionsLock {
    @Volatile private var unlockedAtMs: Long? = null

    /** Unlocked now: less than [RELOCK_AFTER_MS] since the unlock (a clock that went back locks). */
    fun isUnlocked(nowMs: Long): Boolean {
        val at = unlockedAtMs ?: return false
        val age = nowMs - at
        return age in 0 until RELOCK_AFTER_MS
    }

    /** After the user confirmed "Unlock actions?". */
    fun unlock(nowMs: Long) {
        unlockedAtMs = nowMs
    }

    /** The glyph tapped while unlocked, the app left the screen, or the time ran out. */
    fun lock() {
        unlockedAtMs = null
    }

    /** Milliseconds until it locks by itself; null while locked. */
    fun relocksInMs(nowMs: Long): Long? {
        val at = unlockedAtMs ?: return null
        return if (isUnlocked(nowMs)) RELOCK_AFTER_MS - (nowMs - at) else null
    }

    companion object {
        /** Locks again by itself this long after the unlock. */
        const val RELOCK_AFTER_MS = 60_000L
        /**
         * Where an earlier build stored its Actions on/off switch. Nothing
         * reads it: the app deletes it at start so an old "on" is not left behind.
         */
        const val LEGACY_STORAGE_KEY = "gs26_actions_enabled"
        /** The reason a locked button shows. */
        const val LOCKED_NOTE = "Actions locked"
        /** The unlock prompt: title, one line, button. */
        const val UNLOCK_TITLE = "Unlock actions?"
        const val UNLOCK_DETAIL = "Locks again after 60 s or when the app leaves the screen."
        const val UNLOCK_BUTTON = "Unlock"
    }
}

/**
 * The last check before a command leaves the watch: null lets it go,
 * otherwise the refusal to show. The watch sends commands only itself
 * (`POST /api/command` with its token); the phone relays none. Abort passes
 * whatever the lock: a manual Abort is never delayed.
 */
fun commandGate(actionsUnlocked: Boolean, abort: Boolean): ActionResult? =
    if (actionsUnlocked || abort) null else ActionResult(ActionOutcome.REFUSED, "Not sent: actions are locked on this watch.")

/**
 * How the buttons of one Actions screen fill the content area: a lone action
 * (Abort on the Safety screen) takes the whole area; otherwise two columns
 * and as many rows as needed (at most three), every row the same height,
 * sized to the area and never below [ActionTileMetrics.ROW_HEIGHT].
 */
data class ActionGridLayout(val columns: Int, val rows: Int, val rowHeight: Double) {
    /** The buttons' rectangles in an area starting at ([x], [y]), [width] wide, in reading order. */
    fun tiles(x: Double, y: Double, width: Double, count: Int): List<LayoutRect> {
        val spacing = ActionTileMetrics.SPACING
        val w = max(0.0, (width - spacing * (columns - 1)) / columns)
        return (0 until min(count, columns * rows)).map { i ->
            LayoutRect(x + (i % columns) * (w + spacing), y + (i / columns) * (rowHeight + spacing), w, rowHeight)
        }
    }

    companion object {
        fun of(count: Int, height: Double, minRow: Double = ActionTileMetrics.ROW_HEIGHT): ActionGridLayout {
            val maxRows = ActionLayout.PER_GRID_PAGE / ActionTileMetrics.COLUMNS
            if (count <= 0) return ActionGridLayout(ActionTileMetrics.COLUMNS, 0, minRow)
            val columns = if (count == 1) 1 else ActionTileMetrics.COLUMNS
            val rows = min(ceil(count / columns.toDouble()).toInt(), maxRows)
            val fill = (height - ActionTileMetrics.SPACING * (rows - 1)) / rows
            return ActionGridLayout(columns, rows, max(minRow, fill))
        }
    }
}

/**
 * Where everything on a Wear OS Actions screen goes (dp), to check that
 * nothing overlaps: the time at the top, the header row (lock glyph and
 * section title, centred), the buttons, the horizontal page dots at the
 * bottom. The screen composable uses the same numbers
 * ([ActionTileMetrics.TAB_TOP_PADDING], [ActionTileMetrics.HEADER_HEIGHT],
 * [ActionTileMetrics.SCREEN_MARGIN], [headerRoom], [gridBottom]).
 */
data class ActionsTabLayout(
    val time: LayoutRect,
    val lock: LayoutRect,
    val title: LayoutRect,
    val tiles: List<LayoutRect>,
    val pageDots: LayoutRect,
) {
    /** Every part by name. */
    fun parts(): List<Pair<String, LayoutRect>> =
        listOf("time" to time, "lock" to lock, "title" to title, "page dots" to pageDots) +
            tiles.mapIndexed { i, r -> "button ${i + 1}" to r }

    /** Pairs of parts that overlap (none in a good layout). */
    fun overlaps(): List<Pair<String, String>> {
        val all = parts()
        val out = mutableListOf<Pair<String, String>>()
        for (i in all.indices) for (j in i + 1 until all.size) {
            if (all[i].second.intersects(all[j].second)) out += all[i].first to all[j].first
        }
        return out
    }

    companion object {
        const val LOCK_SIZE = 22.0
        const val LOCK_GAP = 4.0
        /** The time (TimeText) at the top of the face. */
        const val TIME_WIDTH = 60.0
        const val TIME_HEIGHT = 22.0
        /** The horizontal page dots: this high, this far above the bottom edge. */
        const val DOTS_WIDTH = 60.0
        const val DOTS_HEIGHT = 12.0
        const val DOTS_BOTTOM = 6.0

        /**
         * Width the header row (lock glyph, gap, title) may take on a round
         * screen [size] dp across: the face's chord over the row, 4 dp in on
         * each side, and never wider than the grid. The screen limits the row
         * to this, so the title is cut short rather than run off the face.
         */
        fun headerRoom(size: Double): Double {
            val m = ActionTileMetrics
            val screen = CompassScreen(size, size, round = true, safeTop = 0.0, safeBottom = 0.0)
            val inset = screen.sideInset(m.TAB_TOP_PADDING, m.TAB_TOP_PADDING + m.HEADER_HEIGHT) + 4
            return max(0.0, min(size - 2 * inset, size - 2 * m.SCREEN_MARGIN))
        }

        /**
         * Bottom of the button area on a round screen [size] dp across: above
         * the page dots ([ActionTileMetrics.TAB_CHROME_BOTTOM]) and no lower
         * than where the grid's bottom corners still lie inside the face (on
         * larger faces the circle closes in before the dots).
         */
        fun gridBottom(size: Double): Double {
            val r = size / 2
            val half = r - ActionTileMetrics.SCREEN_MARGIN
            val corner = r + sqrt(max(0.0, r * r - half * half))
            return min(size - ActionTileMetrics.TAB_CHROME_BOTTOM, corner)
        }

        /** A round screen [size] dp across, [count] buttons, a title [titleWidth] dp wide when drawn whole. */
        fun wear(size: Double, count: Int, titleWidth: Double): ActionsTabLayout {
            val m = ActionTileMetrics
            val headerY = m.TAB_TOP_PADDING
            val room = headerRoom(size)
            val shownTitle = max(0.0, min(titleWidth, room - LOCK_SIZE - LOCK_GAP))
            val left = (size - (LOCK_SIZE + LOCK_GAP + shownTitle)) / 2
            val lock = LayoutRect(left, headerY, LOCK_SIZE, m.HEADER_HEIGHT)
            val title = LayoutRect(left + LOCK_SIZE + LOCK_GAP, headerY, shownTitle, m.HEADER_HEIGHT)
            val gridTop = m.TAB_CHROME_TOP
            val gridHeight = gridBottom(size) - gridTop
            val grid = ActionGridLayout.of(count, gridHeight)
            return ActionsTabLayout(
                time = LayoutRect(size / 2 - TIME_WIDTH / 2, 0.0, TIME_WIDTH, TIME_HEIGHT),
                lock = lock,
                title = title,
                tiles = grid.tiles(m.SCREEN_MARGIN, gridTop, size - 2 * m.SCREEN_MARGIN, count),
                pageDots = LayoutRect(size / 2 - DOTS_WIDTH / 2, size - DOTS_BOTTOM - DOTS_HEIGHT, DOTS_WIDTH, DOTS_HEIGHT),
            )
        }

    }
}
