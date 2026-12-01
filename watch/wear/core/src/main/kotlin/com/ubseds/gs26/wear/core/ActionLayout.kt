package com.ubseds.gs26.wear.core

// Layout and confirm-step logic of the watch's action buttons (Actions tab,
// dashboard highlights, data-card buttons) and the layout editor's list
// helpers. Presentation only: the station decides what is offered and
// whether a press is admitted. Mirrors WatchCore ActionLayout.swift; the
// unit tests use the same vectors as ActionLayoutTests.swift.

object ActionLayout {
    /** Buttons on one Actions-tab screen: a 2 x 3 grid that fits a small round screen without scrolling. */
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
    /** At most [ActionLayout.PER_GRID_PAGE], in the phone's order. */
    val actions: List<PageAction>,
    /** 1-based part of a section that spans several pages, and how many. */
    val part: Int,
    val parts: Int,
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
    val groups = mutableListOf<Pair<String?, MutableList<PageAction>>>()
    for (action in actions) {
        val last = groups.lastOrNull()
        if (last != null && last.first == action.section) last.second += action
        else groups += action.section to mutableListOf(action)
    }
    val pages = mutableListOf<ActionGridPage>()
    for ((section, list) in groups) {
        val chunks = list.chunked(perPage)
        chunks.forEachIndexed { index, chunk ->
            pages += ActionGridPage(pages.size, section, chunk, index + 1, chunks.size)
        }
    }
    return pages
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
        .map { ActionSettingsRow(it, it, "Not offered now", hidden = true) }
}

/**
 * The notes Settings › Actions shows (the Actions tab itself shows only the
 * buttons, each disabled one with its short reason): why actions cannot be
 * sent now and how presses work.
 */
fun actionsSettingsNotes(snapshot: Snapshot?, rows: List<ActionSettingsRow>, directConfigured: Boolean): List<String> {
    if (snapshot == null) return listOf("No update from the phone yet: the actions arrive with it.")
    val notes = mutableListOf<String>()
    if (snapshot.mode == Mode.NO_STATION) notes += "The phone is not connected to a station: actions cannot be sent now."
    val signedIn = snapshot.account?.signedIn == true
    if (!signedIn) {
        notes += "Not signed in on the phone: actions are shown but cannot be sent. Sign in: ${DirectLinkRow.SIGN_IN_PLACE}."
    } else if (!directConfigured) {
        notes += "The watch's access to the station is being set up on the phone (Direct link)."
    }
    val blocked = rows.count { it.unavailable != null && !it.hidden }
    if (signedIn && blocked > 0) notes += "$blocked shown disabled: not permitted for your account."
    if (rows.isEmpty()) notes += "The station has listed no watch actions yet."
    notes += "Every press asks to confirm; the station checks it like a phone press."
    return notes
}

// Actions on/off switch (the Actions tab's header); same as WatchCore.

/** Where the watch keeps its own values (SharedPreferences; in memory in tests). */
interface LocalStore {
    fun getBoolean(key: String): Boolean?
    fun putBoolean(key: String, value: Boolean)
}

/**
 * The watch's own "Actions on/off" switch. Stored on the watch only (never
 * in the synced settings document), so it works without the phone, survives
 * restarts and no phone push or settings sync can change it. Off is the safe
 * state: every action button is disabled ("Actions off") and [commandGate]
 * refuses every press before anything is sent, on any path. On by default.
 */
class ActionsSwitch(private val store: LocalStore) {
    val enabled: Boolean get() = store.getBoolean(STORAGE_KEY) ?: true

    fun set(enabled: Boolean) = store.putBoolean(STORAGE_KEY, enabled)

    companion object {
        const val STORAGE_KEY = "gs26_actions_enabled"
        /** Note on every action button while the switch is off. */
        const val OFF_NOTE = "Actions off"

        /** The header switch's confirmation: a deliberate tap, then this (title, button). */
        fun prompt(turningOn: Boolean): Pair<String, String> =
            if (turningOn) "Turn watch actions on?" to "Turn on" else "Turn watch actions off?" to "Turn off"
    }
}

/**
 * The last check before a command leaves the watch: null lets it go,
 * otherwise the refusal to show. The watch sends commands only itself
 * (`POST /api/command` with its token); the phone relays none.
 */
fun commandGate(actionsEnabled: Boolean): ActionResult? =
    if (actionsEnabled) null else ActionResult(ActionOutcome.REFUSED, "Not sent: actions are off on this watch.")
