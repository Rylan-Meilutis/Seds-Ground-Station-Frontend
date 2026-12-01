package com.ubseds.gs26.wear.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * Mirror of the phone's `WatchSettings` (settings.rs). Enum-like fields are
 * strings so a newer phone's values survive a round trip. The phone sanitizes
 * every document it receives, so these helpers only keep the obvious limits.
 */
@Serializable
data class WatchSettings(
    val version: Int = VERSION,
    @SerialName("updated_ms") val updatedMs: Long = 0,
    @SerialName("updated_by") val updatedBy: String = "phone",
    val pages: List<PageSetting> = DEFAULT_PAGES.map { PageSetting(it, it !in DEFAULT_OFF_PAGES, DEFAULT_PAGE_ITEMS[it].orEmpty()) },
    val cycle: CycleSetting = CycleSetting(),
    val compass: CompassSetting = CompassSetting(),
    val units: String = UNITS_METRIC,
    val power: String = POWER_BALANCED,
    /** The watch may read the station itself while the phone app is away. */
    @SerialName("direct_link") val directLink: Boolean = true,
    /** Map background under the compass. */
    val map: MapSetting = MapSetting(),
    /** Voice chat (push-to-talk) on the watch. */
    val voice: VoiceSetting = VoiceSetting(),
    /** Settings the user chose rather than took as defaults (`page:<id>`), sorted. */
    @SerialName("user_set") val userSet: List<String> = emptyList(),
    /**
     * Commands the user hid from the Actions tab (version 4). Opt-out: every
     * other action is shown, also ones the station adds later.
     */
    @SerialName("hidden_actions") val hiddenActions: List<String> = emptyList(),
) {
    val metric: Boolean get() = units != UNITS_IMPERIAL
    val magneticNorth: Boolean get() = compass.north == NORTH_MAGNETIC

    fun togglePage(id: String) = copy(pages = pages.map { if (it.id == id) it.copy(enabled = !it.enabled) else it })

    /** Switches a page on or off (the dashboard stays on). */
    fun withPageEnabled(id: String, enabled: Boolean) =
        if (id == DASHBOARD_PAGE_ID) this else copy(pages = pages.map { if (it.id == id) it.copy(enabled = enabled) else it })

    fun pageEnabled(id: String): Boolean = pages.any { it.id == id && it.enabled }

    /** The auto-cycle page is on (opt-in since version 3). */
    val cycleOn: Boolean get() = pageEnabled(CYCLE_PAGE_ID)

    /**
     * Moves a document from before version 3 to the version 3 defaults (the
     * auto-cycle page off, the Actions page on) unless the user chose
     * otherwise. Before version 3 every page was on by default and nothing
     * was flagged: a page still on takes the new default unless [userSet]
     * lists it; a page switched off stays off, flagged when that differs
     * from the new default. Same rules as settings.rs `migrate_to_v3`
     * (`settings_migration` vectors). Version 4 only adds [hiddenActions]
     * (empty for an older document; kept to valid, distinct names).
     */
    fun migrated(): WatchSettings {
        val hidden = hiddenActions.filter(::commandNameValid).distinct().take(MAX_HIDDEN_ACTIONS)
        if (version >= 3) {
            return if (version >= VERSION && hidden == hiddenActions) this
            else copy(version = maxOf(version, VERSION), hiddenActions = hidden)
        }
        val flags = userSet.toMutableList()
        val next = pages.map { p ->
            val newDefault = V3_PAGE_DEFAULTS[p.id] ?: return@map p
            val key = pageUserSetKey(p.id)
            when {
                key in flags -> p
                p.enabled -> p.copy(enabled = newDefault)
                else -> { if (newDefault) flags += key; p }
            }
        }
        return copy(version = VERSION, pages = next, userSet = flags.distinct().sorted(), hiddenActions = hidden)
    }

    /** The action is hidden from the Actions tab. */
    fun actionHidden(cmd: String): Boolean = cmd in hiddenActions

    /** Shows or hides one command on the Actions tab (settings.rs `set_action_hidden`). */
    fun withActionHidden(cmd: String, hidden: Boolean): WatchSettings = when {
        hidden && cmd !in hiddenActions && commandNameValid(cmd) && hiddenActions.size < MAX_HIDDEN_ACTIONS ->
            copy(hiddenActions = hiddenActions + cmd)
        !hidden && cmd in hiddenActions -> copy(hiddenActions = hiddenActions - cmd)
        else -> this
    }

    /**
     * Records the page switches this edit changed relative to [previous] as
     * the user's choice, keeping every earlier flag. Same as settings.rs
     * `note_user_changes`; the phone applies it again to every edit.
     */
    fun notingUserChanges(previous: WatchSettings): WatchSettings {
        val flags = (userSet + previous.userSet).toMutableSet()
        for (p in pages) {
            val before = previous.pages.firstOrNull { it.id == p.id } ?: continue
            if (before.enabled != p.enabled) flags += pageUserSetKey(p.id)
        }
        val sorted = flags.sorted()
        return if (sorted == userSet) this else copy(userSet = sorted)
    }

    fun movePage(id: String, up: Boolean) = copy(pages = moveIn(pages, up) { it.id == id })

    /** Adds or removes a cycle item; never empties the list, never exceeds [MAX_CYCLE_ITEMS]. */
    fun toggleCycleItem(id: String, known: (String) -> Boolean = { true }): WatchSettings {
        val items = cycle.items
        val next = when {
            id in items -> if (items.size > 1) items - id else items
            items.size < MAX_CYCLE_ITEMS && known(id) -> items + id
            else -> items
        }
        return copy(cycle = cycle.copy(items = next))
    }

    fun moveCycleItem(id: String, up: Boolean) = copy(cycle = cycle.copy(items = moveIn(cycle.items, up) { it == id }))

    fun withInterval(seconds: Int) = copy(cycle = cycle.copy(intervalS = seconds.coerceIn(MIN_INTERVAL_S, MAX_INTERVAL_S)))

    fun withStaleAfter(seconds: Int) =
        copy(compass = compass.copy(staleAfterS = seconds.coerceIn(MIN_STALE_S, MAX_STALE_S)))

    fun toggleTarget(id: String, known: (String) -> Boolean = { true }): WatchSettings {
        val t = compass.targets
        val next = when {
            id in t -> if (t.size > 1) t - id else t
            known(id) -> t + id
            else -> t
        }
        return copy(compass = compass.copy(targets = next))
    }

    /**
     * Adds or removes a row on an `items` page; never empties the page, never
     * exceeds [MAX_PAGE_ITEMS]. [defaults] are the page's rows when the
     * document has none yet (version 1).
     */
    fun togglePageItem(page: String, item: String, defaults: List<String>, known: (String) -> Boolean = { true }): WatchSettings =
        copy(pages = pages.map { p ->
            if (p.id != page) return@map p
            val items = p.items.ifEmpty { defaults }
            val next = when {
                item in items -> if (items.size > 1) items - item else items
                items.size < MAX_PAGE_ITEMS && known(item) -> items + item
                else -> items
            }
            p.copy(items = next)
        })

    fun movePageItem(page: String, item: String, up: Boolean, defaults: List<String>): WatchSettings =
        copy(pages = pages.map { p ->
            if (p.id != page) p else p.copy(items = moveIn(p.items.ifEmpty { defaults }, up) { it == item })
        })

    /**
     * Replaces a page's rows (the layout editor's result): duplicates
     * dropped, at most [MAX_PAGE_ITEMS]. An empty dashboard list means the
     * station's defaults; an items page keeps its rows instead of emptying.
     */
    fun setPageItems(page: String, items: List<String>): WatchSettings {
        val rows = items.distinct().take(MAX_PAGE_ITEMS)
        if (rows.isEmpty() && page != DASHBOARD_PAGE_ID) return this
        return copy(pages = pages.map { if (it.id == page) it.copy(items = rows) else it })
    }

    /** Replaces the dashboard's highlighted actions (empty: the station's defaults), at most [MAX_DASHBOARD_ACTIONS]. */
    fun setDashboardActions(cmds: List<String>): WatchSettings {
        val list = cmds.distinct().take(MAX_DASHBOARD_ACTIONS)
        return copy(pages = pages.map { if (it.id == DASHBOARD_PAGE_ID) it.copy(actions = list) else it })
    }

    /**
     * Shows [shown] (in that order) out of the pages in [among] and turns the
     * rest of [among] off. Those pages keep the slots they hold among the
     * others: arranging the Data tab's cards (items pages) leaves the tab
     * order alone, and arranging the tabs leaves the cards alone.
     */
    fun arrangePages(shown: List<String>, among: Set<String>): WatchSettings {
        val slots = pages.indices.filter { pages[it].id in among }
        val current = slots.map { pages[it] }
        val ordered = shown.mapNotNull { id -> current.firstOrNull { it.id == id }?.copy(enabled = true) } +
            current.filter { it.id !in shown }.map { it.copy(enabled = false) }
        val next = pages.toMutableList()
        for ((slot, page) in slots.zip(ordered)) next[slot] = page
        return copy(pages = next)
    }

    /** Removes an action button (adding is done on the phone, which knows what the station permits). */
    fun removePageAction(page: String, cmd: String): WatchSettings =
        copy(pages = pages.map { p -> if (p.id != page) p else p.copy(actions = p.actions - cmd) })

    fun withMapEnabled(enabled: Boolean) = copy(map = map.copy(enabled = enabled))

    fun withNorth(north: String) = copy(compass = compass.copy(north = north))
    fun withUnits(units: String) = copy(units = units)
    fun withPower(power: String) = copy(power = power)
    fun withVoice(voice: VoiceSetting) = copy(voice = voice.copy(volume = voice.volume.coerceIn(0, VoiceSetting.MAX_VOLUME)))

    /** Stamps a watch edit; time never goes backwards relative to [previousMs]. */
    fun stamped(previousMs: Long, nowMs: Long): WatchSettings {
        val floor = if (previousMs == Long.MAX_VALUE) previousMs else previousMs + 1
        return copy(updatedMs = maxOf(nowMs, floor), updatedBy = EDITOR_WATCH)
    }

    companion object {
        /** Settings schema version (settings.rs `SETTINGS_VERSION`); 4 adds [hiddenActions]. */
        const val VERSION = 4
        /** Most commands [hiddenActions] keeps (settings.rs `MAX_HIDDEN_ACTIONS`). */
        const val MAX_HIDDEN_ACTIONS = 64
        const val CYCLE_PAGE_ID = "cycle"
        const val ACTIONS_PAGE_ID = "actions"
        /** Pages whose default changed in version 3, with the new default. */
        val V3_PAGE_DEFAULTS = mapOf(CYCLE_PAGE_ID to false, ACTIONS_PAGE_ID to true)
        /** Pages off in a fresh document: the auto-cycle page is opt-in. */
        val DEFAULT_OFF_PAGES = setOf(CYCLE_PAGE_ID)
        fun pageUserSetKey(id: String) = "page:$id"

        const val MIN_INTERVAL_S = 2
        const val MAX_INTERVAL_S = 60
        const val MIN_STALE_S = 5
        const val MAX_STALE_S = 600
        const val MAX_CYCLE_ITEMS = 12
        const val MAX_PAGE_ITEMS = 8
        /** Action buttons on one items page. */
        const val MAX_PAGE_ACTIONS = 2
        /** Highlighted actions on the dashboard. */
        const val MAX_DASHBOARD_ACTIONS = 6
        /** Actions on the Actions page (the station's watch token limit). */
        const val MAX_ACTIONS_PAGE_ACTIONS = 64
        /** Settings id of the landing dashboard. */
        const val DASHBOARD_PAGE_ID = "dashboard"

        const val NORTH_TRUE = "true"
        const val NORTH_MAGNETIC = "magnetic"
        const val UNITS_METRIC = "metric"
        const val UNITS_IMPERIAL = "imperial"
        const val POWER_SAVER = "saver"
        const val POWER_BALANCED = "balanced"
        const val POWER_RECOVERY = "recovery"
        const val EDITOR_WATCH = "watch"

        /** The phone registry's pages in order. */
        val DEFAULT_PAGES = listOf("dashboard", "flight", "propulsion", "trajectory", "health", "actions", "cycle", "compass", "voice")

        /** Rows of each `items` page before page configuration existed (the phone registry's). */
        val DEFAULT_PAGE_ITEMS = mapOf(
            "flight" to listOf("flight_state", "t_clock", "altitude", "velocity"),
            "propulsion" to listOf("tank_pressure", "chamber_pressure", "loadcell_mass", "fill_percent"),
            "trajectory" to listOf("altitude", "velocity", "gps_altitude", "gps_sats"),
            "health" to listOf("station_link", "boards", "av_battery", "rocket_fix_age"),
        )
        val DEFAULT_TARGETS = listOf("rocket", "ground_station", "rrls")
        val DEFAULT_CYCLE = listOf("flight_state", "t_clock", "altitude", "velocity", "tank_pressure")
    }
}

@Serializable
data class PageSetting(
    val id: String,
    val enabled: Boolean = true,
    /** `items` pages: rows in order; empty (version 1) means the page's default rows. */
    val items: List<String> = emptyList(),
    /** Opt-in action buttons (GS command names), at most two. */
    val actions: List<String> = emptyList(),
)

/** A GS command name the watch may carry (settings.rs `command_name_valid`). */
fun commandNameValid(cmd: String): Boolean =
    cmd.length in 1..64 && cmd.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it == '_' }

/**
 * How many actions a page of this kind shows: six highlighted on the
 * dashboard, every offered one on the Actions page, two elsewhere.
 */
fun actionLimit(kind: String): Int = when (kind) {
    PageKind.DASHBOARD -> WatchSettings.MAX_DASHBOARD_ACTIONS
    PageKind.ACTIONS -> WatchSettings.MAX_ACTIONS_PAGE_ACTIONS
    else -> WatchSettings.MAX_PAGE_ACTIONS
}

/**
 * Pages to show for [settings], resolved against the phone's catalog (used
 * while a local edit has not been echoed yet; otherwise the snapshot's
 * `pages` are authoritative). Rows come from the settings (the catalog's
 * when none are set); actions are truncated to the page kind's limit, then
 * limited to those the phone published on some page or lists on the
 * catalog's Actions page, i.e. the ones the station permits. The dashboard
 * follows the station's defaults (the catalog page) until the user arranges
 * their own. The Actions page lists every action the phone sent for it
 * (the catalog's copy keeps hidden ones; sendable or `unavailable`) but the
 * hidden ones, and is shown whenever enabled, also empty. Only the Actions
 * page carries `unavailable` actions. Checked against the `page_layout` and
 * `settings_migration` vectors; mirrors WatchCore `resolvedPages`.
 */
fun resolvedPages(settings: WatchSettings, catalog: List<Page>, published: List<Page> = emptyList()): List<Page> {
    val permitted = LinkedHashMap<String, PageAction>()
    for (page in published) for (action in page.actions) permitted.putIfAbsent(action.cmd, action)
    // The catalog's Actions page lists every offered action (without
    // confirmation text): a dashboard highlight just added on the watch.
    for (page in catalog) if (page.kind == PageKind.ACTIONS) for (action in page.actions) permitted.putIfAbsent(action.cmd, action)
    return settings.pages.filter { it.enabled }.mapNotNull { s ->
        val page = catalog.firstOrNull { it.id == s.id } ?: return@mapNotNull null
        var items = page.items
        val wanted = when (page.kind) {
            PageKind.ITEMS -> {
                if (s.items.isNotEmpty()) items = s.items.take(WatchSettings.MAX_PAGE_ITEMS)
                s.actions
            }
            PageKind.DASHBOARD -> {
                if (s.items.isNotEmpty()) items = s.items.take(WatchSettings.MAX_PAGE_ITEMS)
                s.actions.ifEmpty { page.actions.map { it.cmd } }
            }
            PageKind.ACTIONS -> page.actions.ifEmpty { published.firstOrNull { it.id == s.id }?.actions.orEmpty() }
                .map { it.cmd }.filterNot(settings::actionHidden)
            else -> s.actions
        }
        val actions = wanted.take(actionLimit(page.kind)).distinct().mapNotNull { permitted[it] }
            .filter { it.unavailable == null || page.kind == PageKind.ACTIONS }
        page.copy(items = items, actions = actions)
    }
}

@Serializable
data class CycleSetting(
    val items: List<String> = WatchSettings.DEFAULT_CYCLE,
    @SerialName("interval_s") val intervalS: Int = 5,
    val autostart: Boolean = true,
)

/** Map background: station tiles under the compass, size cap in MB (1–5). */
@Serializable
data class MapSetting(
    val enabled: Boolean = true,
    @SerialName("cap_mb") val capMb: Int = 3,
) {
    val capBytes: Long get() = capMb.coerceIn(1, 5).toLong() * 1024 * 1024
}

@Serializable
data class CompassSetting(
    val north: String = WatchSettings.NORTH_TRUE,
    @SerialName("stale_after_s") val staleAfterS: Int = 30,
    val targets: List<String> = WatchSettings.DEFAULT_TARGETS,
)

private fun <T> moveIn(list: List<T>, up: Boolean, pred: (T) -> Boolean): List<T> {
    val i = list.indexOfFirst(pred)
    val j = if (up) i - 1 else i + 1
    if (i < 0 || j !in list.indices) return list
    return list.toMutableList().apply { this[i] = list[j]; this[j] = list[i] }
}

/**
 * Voice chat settings (docs/watch-companion.md "Voice"). Enum-like fields
 * are strings so a newer phone's values survive a round trip; unknown ones
 * act as the default.
 */
@Serializable
data class VoiceSetting(
    val enabled: Boolean = true,
    /** `crew` or `crew_radio` (also relay push-to-talk over the recovery radio). */
    val channel: String = CHANNEL_CREW,
    /** `hold` or `toggle`. */
    val ptt: String = PTT_HOLD,
    val haptics: Boolean = true,
    @SerialName("talker_haptics") val talkerHaptics: Boolean = false,
    /** `auto`, `speaker` or `bluetooth`. */
    val route: String = ROUTE_AUTO,
    /** Playback volume, percent (0–150). */
    val volume: Int = 100,
) {
    val toggle: Boolean get() = ptt == PTT_TOGGLE
    val radio: Boolean get() = channel == CHANNEL_CREW_RADIO
    val channelLabel: String get() = if (radio) "Voice chat + radio" else "Voice chat"

    companion object {
        const val CHANNEL_CREW = "crew"
        const val CHANNEL_CREW_RADIO = "crew_radio"
        const val PTT_HOLD = "hold"
        const val PTT_TOGGLE = "toggle"
        const val ROUTE_AUTO = "auto"
        const val ROUTE_SPEAKER = "speaker"
        const val ROUTE_BLUETOOTH = "bluetooth"
        const val MAX_VOLUME = 150
    }
}
