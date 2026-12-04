package com.ubseds.gs26.wear.core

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

/** The grid of one Actions screen: [columns] x [rows] buttons. */
data class ActionGridShape(val columns: Int, val rows: Int) {
    val capacity: Int get() = columns * rows

    companion object {
        /** 2 x 3, the most per screen. */
        val SIX_UP = ActionGridShape(2, 3)
        /** The grids a section may get, most buttons first: 2 x 3, 2 x 2, then full-width buttons 1 x 3 and 1 x 2. */
        val LADDER = listOf(SIX_UP, ActionGridShape(2, 2), ActionGridShape(1, 3), ActionGridShape(1, 2))
    }
}

/**
 * The area the buttons of an Actions screen fill on one watch (below the
 * header row, down to just above the page dots or where the round face
 * closes in), and the grid each section gets there. Rule (no cut names): a
 * section gets the first grid of [ActionGridShape.LADDER] whose rows are at
 * least one line's row ([ActionTileMetrics.ROW_HEIGHT]) and in whose buttons
 * every one of its names fits whole at the fixed font size, wrapped at spaces
 * onto the lines the row holds. A section no grid fits whole gets the last
 * grid that has rows tall enough (its longest names shrink there).
 */
data class ActionGridArea(val width: Double, val height: Double) {
    /** Every row of [shape] here. */
    fun rowHeight(shape: ActionGridShape): Double {
        val rows = maxOf(1, shape.rows)
        return (height - ActionTileMetrics.SPACING * (rows - 1)) / rows
    }

    /** Width a name may take inside a button of [shape]. */
    fun textWidth(shape: ActionGridShape): Double {
        val cols = maxOf(1, shape.columns)
        return max(0.0, (width - ActionTileMetrics.SPACING * (cols - 1)) / cols - 2 * ActionTileMetrics.TEXT_INSET)
    }

    /** Rows of [shape] hold at least one line. */
    fun usable(shape: ActionGridShape): Boolean = rowHeight(shape) >= ActionTileMetrics.ROW_HEIGHT - 1e-9

    /** Every one of [labels] fits whole, at the fixed font size, in a button of [shape]. */
    fun fits(labels: List<String>, shape: ActionGridShape): Boolean {
        if (!usable(shape)) return false
        val lines = ActionTileMetrics.lines(rowHeight(shape))
        val room = textWidth(shape)
        return labels.all { label -> ActionTileMetrics.wrappedLines(label, room)?.let { it <= lines } ?: false }
    }

    /** The grid a section with these names gets (see the class). */
    fun shape(labels: List<String>): ActionGridShape {
        val ladder = ActionGridShape.LADDER
        return ladder.firstOrNull { fits(labels, it) } ?: ladder.lastOrNull { usable(it) } ?: ladder.last()
    }
}

/**
 * How the buttons of one Actions screen lie in its area: the section's grid,
 * every row the same height (the area split evenly, never below
 * [ActionTileMetrics.ROW_HEIGHT]), so screens of one section match and a short
 * last screen leaves its cells empty. A screen with a single button (Abort on
 * the Safety screen) gets one full-width button as tall as a row of a two-row
 * grid, centred in the area: large, not the whole screen.
 */
data class ActionGridLayout(val columns: Int, val rows: Int, val rowHeight: Double, val top: Double = 0.0) {
    /** Lines of a name each button holds. */
    val lines: Int get() = ActionTileMetrics.lines(rowHeight)

    /** The buttons' rectangles in an area starting at ([x], [y]), [width] wide, in reading order. */
    fun tiles(x: Double, y: Double, width: Double, count: Int): List<LayoutRect> {
        val spacing = ActionTileMetrics.SPACING
        val w = max(0.0, (width - spacing * (columns - 1)) / columns)
        return (0 until min(count, columns * rows)).map { i ->
            LayoutRect(x + (i % columns) * (w + spacing), y + top + (i / columns) * (rowHeight + spacing), w, rowHeight)
        }
    }

    companion object {
        fun of(shape: ActionGridShape, count: Int, height: Double, minRow: Double = ActionTileMetrics.ROW_HEIGHT): ActionGridLayout {
            if (count <= 0) return ActionGridLayout(shape.columns, 0, minRow)
            if (count == 1) {
                val row = max(minRow, (height - ActionTileMetrics.SPACING) / 2)
                return ActionGridLayout(1, 1, row, max(0.0, (height - row) / 2))
            }
            val rows = maxOf(1, shape.rows)
            val fill = (height - ActionTileMetrics.SPACING * (rows - 1)) / rows
            return ActionGridLayout(maxOf(1, shape.columns), rows, max(minRow, fill))
        }
    }
}

/**
 * Where everything on a Wear OS Actions screen goes (dp), to check that
 * nothing overlaps: the time at the top, the header row (lock glyph and
 * section title, centred: the lock never takes a row of its own), the
 * buttons, the horizontal page dots at the bottom. The screen composable
 * uses the same numbers ([ActionTileMetrics.TAB_TOP_PADDING],
 * [ActionTileMetrics.HEADER_HEIGHT], [ActionTileMetrics.SCREEN_MARGIN],
 * [headerRoom], [gridBottom], [area]).
 */
data class ActionsTabLayout(
    val time: LayoutRect,
    val lock: LayoutRect,
    val title: LayoutRect,
    /** The buttons' area (under the header row, down to [gridBottom]). */
    val grid: LayoutRect,
    val tiles: List<LayoutRect>,
    val pageDots: LayoutRect,
    /** Lines of a name each button holds. */
    val lines: Int,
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
         * Bottom of the button area on a round screen [size] dp across: just
         * above the page dots ([ActionTileMetrics.TAB_CHROME_BOTTOM]) and no
         * lower than where the grid's bottom corners still lie inside the face
         * (on most faces the circle closes in before the dots).
         */
        fun gridBottom(size: Double): Double {
            val r = size / 2
            val half = r - ActionTileMetrics.SCREEN_MARGIN
            val corner = r + sqrt(max(0.0, r * r - half * half))
            return min(size - ActionTileMetrics.TAB_CHROME_BOTTOM, corner)
        }

        /** The buttons' area on a round screen [size] dp across, which decides each section's grid. */
        fun area(size: Double): ActionGridArea =
            ActionGridArea(size - 2 * ActionTileMetrics.SCREEN_MARGIN, gridBottom(size) - ActionTileMetrics.TAB_CHROME_TOP)

        /**
         * A round screen [size] dp across, [count] buttons in a [shape] grid,
         * a title [titleWidth] dp wide when drawn whole.
         */
        fun wear(size: Double, count: Int, titleWidth: Double, shape: ActionGridShape = ActionGridShape.SIX_UP): ActionsTabLayout {
            val m = ActionTileMetrics
            val headerY = m.TAB_TOP_PADDING
            val room = headerRoom(size)
            val shownTitle = max(0.0, min(titleWidth, room - LOCK_SIZE - LOCK_GAP))
            val left = (size - (LOCK_SIZE + LOCK_GAP + shownTitle)) / 2
            val lock = LayoutRect(left, headerY, LOCK_SIZE, m.HEADER_HEIGHT)
            val title = LayoutRect(left + LOCK_SIZE + LOCK_GAP, headerY, shownTitle, m.HEADER_HEIGHT)
            val area = area(size)
            val gridRect = LayoutRect(m.SCREEN_MARGIN, m.TAB_CHROME_TOP, area.width, area.height)
            val grid = ActionGridLayout.of(shape, count, area.height)
            return ActionsTabLayout(
                time = LayoutRect(size / 2 - TIME_WIDTH / 2, 0.0, TIME_WIDTH, TIME_HEIGHT),
                lock = lock,
                title = title,
                grid = gridRect,
                tiles = grid.tiles(m.SCREEN_MARGIN, m.TAB_CHROME_TOP, area.width, count),
                pageDots = LayoutRect(size / 2 - DOTS_WIDTH / 2, size - DOTS_BOTTOM - DOTS_HEIGHT, DOTS_WIDTH, DOTS_HEIGHT),
                lines = grid.lines,
            )
        }
    }
}
