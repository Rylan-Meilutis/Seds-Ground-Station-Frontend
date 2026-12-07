package com.ubseds.gs26.wear.core

import kotlin.math.max

// Layout and confirm-step logic of the watch's action buttons (Actions tab,
// dashboard highlights, data-card buttons) and the layout editor's list
// helpers. Presentation only: the station decides what is offered and
// whether a press is admitted. Mirrors WatchCore ActionLayout.swift; the
// unit tests use the same vectors as ActionLayoutTests.swift.

object ActionLayout {
    /**
     * The most buttons on one Actions-tab screen: a 2 x 3 grid. A face whose
     * 2 x 3 rows cannot hold two lines of a name uses 2 x 2 on every screen
     * ([ActionGridArea.shape]).
     */
    const val PER_GRID_PAGE = 6

    /** The expanded confirm step closes by itself after this long without a tap. */
    const val CONFIRM_TIMEOUT_MS = 6_000L

    /** A shown result closes after this long. */
    const val RESULT_SHOW_MS = 4_000L

    /**
     * Confirm is inert this long after the button expands, so the second tap
     * of an accidental double tap cannot send. Abort's Confirm is live at
     * once (it is never slower than a phone Abort plus its confirm tap).
     */
    fun confirmArmDelayMs(abort: Boolean): Long = if (abort) 0L else 500L
}

/** One screen of the Actions tab. */
data class ActionGridPage(
    /** Position in the tab (0-based); stable while the action list is. */
    val id: Int,
    /** Section label shared by every action on the page; null when the phone sent no sections. */
    val section: String?,
    /** At most [shape]'s capacity, in the phone's order. */
    val actions: List<PageAction>,
    /** 1-based part of a section that spans several pages, and how many. */
    val part: Int,
    val parts: Int,
    /** The grid of this screen (the same for every screen on one watch). */
    val shape: ActionGridShape = ActionGridShape.SIX_UP,
) {
    /** "Fill system", "Fill system 2/3"; "Actions" without sections. */
    val title: String
        get() {
            val name = section ?: "Actions"
            return if (parts > 1) "$name $part/$parts" else name
        }
}

/**
 * Splits the Actions page into screens: consecutive actions of one section
 * (the phone already orders them like its Actions tab, Safety first) go on
 * pages of at most [perPage]; a new section starts a new page.
 */
fun actionGridPages(actions: List<PageAction>, perPage: Int = ActionLayout.PER_GRID_PAGE): List<ActionGridPage> {
    if (perPage <= 0) return emptyList()
    return actionGridPages(actions) { ActionGridShape.SIX_UP to perPage }
}

/**
 * The Actions tab's screens on a watch whose button area is [area]: every
 * screen of every section in the watch's one grid ([ActionGridArea.shape]),
 * screens of that many. The names never pick the grid.
 */
fun actionGridPages(actions: List<PageAction>, area: ActionGridArea): List<ActionGridPage> {
    val shape = area.shape
    return actionGridPages(actions) { shape to shape.capacity }
}

/** [grid] gives a section's grid and how many of its actions go on a screen. */
private fun actionGridPages(actions: List<PageAction>, grid: (List<PageAction>) -> Pair<ActionGridShape, Int>): List<ActionGridPage> {
    val groups = mutableListOf<Pair<String?, MutableList<PageAction>>>()
    for (action in actions) {
        val last = groups.lastOrNull()
        if (last != null && last.first == action.section) last.second += action
        else groups += action.section to mutableListOf(action)
    }
    val pages = mutableListOf<ActionGridPage>()
    for ((section, list) in groups) {
        val (shape, perPage) = grid(list)
        val chunks = list.chunked(maxOf(1, perPage))
        chunks.forEachIndexed { index, chunk ->
            pages += ActionGridPage(pages.size, section, chunk, index + 1, chunks.size, shape)
        }
    }
    return pages
}

// Action tiles (whole names, fixed font size); same rules as WatchCore ActionTileMetrics.

/**
 * Sizes of an action button (dp; the text is set in dp too, so the system
 * font size never changes the layout). A button shows only the action's
 * name at a fixed font size, wrapped at spaces onto as many lines as its row
 * holds ([lines], at most [MAX_LINES]); the watch's grid has rows of at
 * least two lines where the face allows it ([ActionGridArea]). A name that
 * still does not fit (a single word wider than the button, or more lines
 * than the row holds) shrinks slightly, to the size at which it fits
 * ([ActionTileText], never below [MINIMUM_SCALE]); a name is never cut short.
 * Rows never grow with their text, so a long name can never push a button
 * over its neighbours. A disabled button carries no reason text: tapping it
 * opens the confirm step, which shows the reason with Confirm disabled.
 */
object ActionTileMetrics {
    const val COLUMNS = 2
    /** Between buttons, both ways. */
    const val SPACING = 4.0
    /** Every row of the Actions tab's grid, on every screen. */
    const val ROW_HEIGHT = 25.0
    /** Every row of the dashboard's and the data cards' buttons (inside a scrolling list or under a card). */
    const val LIST_ROW_HEIGHT = 44.0
    /** The name's font size before shrinking. */
    const val FONT_SIZE = 12.0
    /** One line's height (set on the text, not left to the theme). */
    const val LINE_HEIGHT = 15.0
    /** A name that does not fit shrinks to at most this (9 dp). */
    const val MINIMUM_SCALE = 0.75
    /**
     * The lock badge in front of a locked button's name, with its gap. A
     * locked Actions-tab button shows it only where it costs the name no font
     * size ([ActionTileText.tile]); the dimming and the header's lock glyph
     * say "locked" either way.
     */
    const val LOCK_BADGE_WIDTH = 12.0
    /** The phone's state badge ("COMPLETE") on its own line under a name, at this size ([ActionTileText.tile]). */
    const val BADGE_FONT_SIZE = 9.0
    /** The most lines a name wraps onto inside its button. */
    const val MAX_LINES = 3
    /** Text inset from the button's left and right edges. */
    const val TEXT_INSET = 4.0
    /** Text inset from the button's top and bottom. */
    const val VERTICAL_INSET = 4.0
    /** The Actions screen's side padding around the grid (inset for the round face). */
    const val SCREEN_MARGIN = 24.0
    /** Section title line above the grid (its line height, set on the text). */
    const val TITLE_HEIGHT = 16.0
    /** The Actions screen's top padding: clear of the time at the top of the face. */
    const val TAB_TOP_PADDING = 26.0
    /** The header row: the lock glyph and the section title, side by side (nothing above it but the time). */
    const val HEADER_HEIGHT = 22.0
    /** The Actions tab above the grid: the top padding, the header row and the gap under it (3). */
    const val TAB_CHROME_TOP = TAB_TOP_PADDING + HEADER_HEIGHT + 3
    /** The Actions screen's bottom padding: just above the page dots (round face). */
    const val TAB_CHROME_BOTTOM = 22.0

    /** Width of one button on a screen [screenWidth] dp wide. */
    fun tileWidth(screenWidth: Double): Double =
        maxOf(0.0, (screenWidth - 2 * SCREEN_MARGIN - SPACING * (COLUMNS - 1)) / COLUMNS)

    /** Width the name may take inside the button. */
    fun textWidth(screenWidth: Double): Double = maxOf(0.0, tileWidth(screenWidth) - 2 * TEXT_INSET)

    /** Height of a grid of [rows] rows of [rowHeight]. */
    fun gridHeight(rows: Int, rowHeight: Double = ROW_HEIGHT): Double =
        if (rows <= 0) 0.0 else rows * rowHeight + (rows - 1) * SPACING

    /** One line plus its insets fits the fixed row. */
    val lineFitsRow: Boolean get() = LINE_HEIGHT + 2 * VERTICAL_INSET <= ROW_HEIGHT

    /** A button row that holds [lines] lines of a name. */
    fun rowHeight(lines: Int): Double = maxOf(1, lines) * LINE_HEIGHT + 2 * VERTICAL_INSET

    /** Lines of a name a button row [rowHeight] tall holds (1 to [MAX_LINES]). */
    fun lines(rowHeight: Double): Int =
        kotlin.math.floor((rowHeight - 2 * VERTICAL_INSET) / LINE_HEIGHT).toInt().coerceIn(1, MAX_LINES)

    /**
     * Lines [text] takes wrapped at its spaces into [width] at [fontSize];
     * null when a single word is wider than [width] (it would be broken).
     */
    fun wrappedLines(text: String, width: Double, fontSize: Double = FONT_SIZE): Int? {
        val space = estimatedWidth(" ", fontSize)
        var lines = 1
        var line = 0.0
        for (word in text.split(' ').filter { it.isNotEmpty() }) {
            val w = estimatedWidth(word, fontSize)
            if (w > width + 1e-9) return null
            if (line == 0.0) {
                line = w
            } else if (line + space + w <= width + 1e-9) {
                line += space + w
            } else {
                lines++
                line = w
            }
        }
        return lines
    }

    /**
     * Estimated width of [text] in the semibold system font at [fontSize]:
     * per-character advances (em), rounded up (the same table as WatchCore,
     * a little wide for Roboto). Only used to check the layout; the watch
     * measures the real text.
     */
    fun estimatedWidth(text: String, fontSize: Double = FONT_SIZE): Double {
        var em = 0.0
        for (ch in text) {
            em += when (ch) {
                'i', 'I', 'l', 'j', '.', ',', ':', ';', '\'', '|', '!', ' ' -> 0.28
                'f', 't', 'r', 'J', '(', ')', '-', '/' -> 0.40
                'm', 'w' -> 0.86
                'M', 'W' -> 0.94
                else -> when {
                    ch.isUpperCase() -> 0.68
                    ch.isDigit() -> 0.62
                    else -> 0.58
                }
            }
        }
        return em * fontSize
    }
}

/** How one action name is drawn in its button. */
data class ActionTileText(
    /** Font scale used (1 = full size, never below [ActionTileMetrics.MINIMUM_SCALE]). */
    val scale: Double,
    /** Still too long at the minimum scale (no station name is): drawn at that size. */
    val truncated: Boolean,
    /** Width the drawn text takes (never more than the button allows). */
    val width: Double,
    /** A locked button shows the lock badge in front of the name. */
    val badge: Boolean = false,
    /**
     * The phone's state badge, on its own line under the name; null where it
     * would cost the name a line or any size (the tile's colours still show
     * the state).
     */
    val stateBadge: String? = null,
) {
    companion object {
        /**
         * The name wrapped onto at most [lines] lines [room] wide: whole at the
         * fixed font size when it fits, else shrunk in small steps (to
         * [ActionTileMetrics.MINIMUM_SCALE] at most) until it does.
         */
        fun layout(label: String, room: Double, lines: Int): ActionTileText {
            val m = ActionTileMetrics
            val full = m.estimatedWidth(label)
            var scale = 1.0
            while (scale >= m.MINIMUM_SCALE - 1e-9) {
                val n = m.wrappedLines(label, room, m.FONT_SIZE * scale)
                if (n != null && n <= lines) return ActionTileText(scale, false, minOf(room, full * scale))
                scale -= 0.05
            }
            return ActionTileText(m.MINIMUM_SCALE, true, room)
        }

        /**
         * A button's name and lock badge: the badge goes in front of the name
         * only while [locked] and only where the name keeps its size beside
         * it (else the name keeps the room and the badge is left out).
         */
        fun tile(label: String, room: Double, lines: Int, locked: Boolean): ActionTileText {
            val plain = layout(label, room, lines)
            if (!locked) return plain
            val badged = layout(label, max(0.0, room - ActionTileMetrics.LOCK_BADGE_WIDTH), lines)
            return if (!badged.truncated && badged.scale >= plain.scale - 1e-9) badged.copy(badge = true) else plain
        }

        /**
         * [tile] plus the phone's state badge on a line of its own, only
         * where the name stays whole at the same size on one line fewer and
         * the badge fits the width: a badge never truncates or shrinks a name.
         */
        fun tile(label: String, room: Double, lines: Int, locked: Boolean, stateBadge: String?): ActionTileText {
            val text = tile(label, room, lines, locked)
            if (stateBadge.isNullOrEmpty() || lines < 2) return text
            val nameRoom = if (text.badge) max(0.0, room - ActionTileMetrics.LOCK_BADGE_WIDTH) else room
            val shorter = layout(label, nameRoom, lines - 1)
            val badgeWidth = ActionTileMetrics.estimatedWidth(stateBadge.uppercase(), ActionTileMetrics.BADGE_FONT_SIZE)
            if (shorter.truncated || shorter.scale < text.scale - 1e-9 || badgeWidth > room + 1e-9) return text
            return text.copy(stateBadge = stateBadge)
        }

        /** One line in a two-column button on a [screenWidth] screen. */
        fun layout(label: String, screenWidth: Double): ActionTileText =
            layout(label, ActionTileMetrics.textWidth(screenWidth), 1)
    }
}

/**
 * What the expanded confirm step shows: the exact command that will be
 * sent, the station's confirmation text and the Confirm button's title.
 */
data class ConfirmText(
    /** The action's label as on the button. */
    val label: String,
    /** "Sends Dump" (the GS command name, exactly as sent). */
    val command: String,
    /** The station's confirmation title and message, when it has them. */
    val title: String?,
    val message: String?,
    /** The station's button text, else "Send" ("ABORT" for Abort). */
    val button: String,
) {
    companion object {
        fun of(action: PageAction): ConfirmText {
            val confirm = action.confirm
            return ConfirmText(
                label = action.title,
                command = "Sends ${action.cmd}",
                title = confirm?.title?.ifEmpty { null },
                message = confirm?.message?.ifEmpty { null },
                button = confirm?.button?.ifEmpty { null } ?: if (action.abort) "ABORT" else "Send",
            )
        }
    }
}

/**
 * Entries the layout editor can add: [available] minus what the list
 * already holds, in [available] order; none once the list is full.
 */
fun <T> addableEntries(available: List<T>, id: (T) -> String, current: List<String>, limit: Int): List<T> {
    if (current.size >= limit) return emptyList()
    val have = current.toSet()
    return available.filter { id(it) !in have }
}

/**
 * The dashboard's highlighted data and actions as the editor starts them:
 * the shown page's (the station's defaults until the user arranges their own).
 */
fun dashboardEditorStart(page: Page?): Pair<List<String>, List<String>> =
    page?.items.orEmpty() to page?.actions.orEmpty().map { it.cmd }

/**
 * Moves [id] within [ids] by [steps] places (negative: earlier), clamped to
 * the list; the drag-to-reorder gesture and the move buttons call this.
 */
fun moved(ids: List<String>, id: String, steps: Int): List<String> {
    val from = ids.indexOf(id)
    if (from < 0 || steps == 0) return ids
    val to = (from + steps).coerceIn(0, ids.size - 1)
    return ids.toMutableList().apply {
        removeAt(from)
        add(to, id)
    }
}

// Settings › Actions (WatchCore ActionLayout.swift, same rules).

/** One row of Settings › Actions: an action and whether the Actions tab shows it. */
data class ActionSettingsRow(
    val cmd: String,
    val label: String,
    /** Why this account cannot send it, as on its disabled button. */
    val unavailable: String? = null,
    val hidden: Boolean,
)

/**
 * Every action the Actions tab can show, hidden ones included, in the
 * phone's order: the catalog's Actions page (it keeps hidden ones), else
 * the published page; then hidden commands the station does not offer now,
 * so they can be shown again.
 */
fun actionsSettingsRows(settings: WatchSettings, catalog: List<Page>, published: List<Page>): List<ActionSettingsRow> {
    val source = catalog.firstOrNull { it.kind == PageKind.ACTIONS }?.actions.orEmpty()
        .ifEmpty { published.firstOrNull { it.kind == PageKind.ACTIONS }?.actions.orEmpty() }
    val rows = source.map { ActionSettingsRow(it.cmd, it.title, it.unavailable, settings.actionHidden(it.cmd)) }
    return rows + settings.hiddenActions.filter { cmd -> rows.none { it.cmd == cmd } }
        .map { ActionSettingsRow(it, actionDisplayLabel(it, ""), "Not offered now", hidden = true) }
}
