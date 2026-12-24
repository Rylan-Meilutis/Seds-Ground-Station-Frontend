package com.ubseds.gs26.wear.core

// Status page, alerts page and the vertical auto-cycle. Checked against
// watch/test-vectors.json (connection_status, alerts, auto_cycle), the same
// vectors as the Apple Watch core (WatchCore/Status.swift).

enum class StatusTone { OK, WAITING, WARN, ALERT }

data class StatusLine(val text: String, val tone: StatusTone)

/**
 * Settings' account-sync row. Each state has its own text, tone and icon, so
 * an error never looks done: [SYNCED] is the only state with a check mark,
 * [ERROR] shows a warning (the same as WatchCore `AccountSyncState`).
 */
enum class AccountSyncState(val line: StatusLine, val icon: StatusIcon) {
    /** A local edit waits for the phone's echo. */
    SYNCING(StatusLine("Syncing with phone…", StatusTone.WAITING), StatusIcon.BUSY),
    /** The phone saved the settings to the account. */
    SYNCED(StatusLine("Synced to account", StatusTone.OK), StatusIcon.DONE),
    /** The phone is saving them to the account. */
    SAVING(StatusLine("Saving to account…", StatusTone.WAITING), StatusIcon.BUSY),
    /** The phone could not save them to the account. */
    ERROR(StatusLine("Account sync error", StatusTone.ALERT), StatusIcon.PROBLEM),
    /** Not signed in: kept on the phone only. */
    PHONE_ONLY(StatusLine("Saved on phone", StatusTone.WAITING), StatusIcon.PHONE);

    companion object {
        /** From the snapshot's `account.sync` and the watch's own pending edit. */
        fun of(sync: String?, syncing: Boolean): AccountSyncState = when {
            syncing -> SYNCING
            sync == "synced" -> SYNCED
            sync == "pending" -> SAVING
            sync == "error" -> ERROR
            else -> PHONE_ONLY
        }
    }
}

/** What a status row's icon shows; each watch draws its own glyph for it. */
enum class StatusIcon { DONE, BUSY, PROBLEM, PHONE }

/** The direct link's state for the status lines. */
data class DirectInfo(val configured: Boolean, val polling: Boolean, val error: String?) {
    companion object {
        val OFF = DirectInfo(configured = false, polling = false, error = null)
    }
}

/** What the watch knows about its data path ("via phone" or "direct to GS") and the station. */
data class ConnectionStatus(
    /** The data path in use and the data age. */
    val phone: StatusLine,
    /** The station connection; null before the first snapshot. */
    val station: StatusLine?,
    /** Show "Open the GS app on your phone": only when the phone is not
     *  reachable and there is no fresh data. */
    val openPhoneApp: Boolean,
    /** Direct-link trouble or progress while the shown data is not fresh. */
    val direct: StatusLine? = null,
) {
    companion object {
        const val OPEN_PHONE_APP = "Open the GS app on your phone"

        /** The phone shows its own offline data (Explore offline or a replay
         *  file): the banner on every page and the station line. */
        const val OFFLINE_DATA = "No ground station · offline data"

        /** [snapshot] and [ageMs] belong to [route] (for DIRECT, the merged direct status). */
        fun of(
            snapshot: Snapshot?,
            ageMs: Long,
            phoneReachable: Boolean,
            route: LinkRoute = LinkRoute.PHONE,
            direct: DirectInfo = DirectInfo.OFF,
        ): ConnectionStatus {
            if (snapshot == null) {
                return ConnectionStatus(
                    phone = if (phoneReachable) StatusLine("Phone app open · waiting for data", StatusTone.WAITING)
                    else StatusLine(OPEN_PHONE_APP, StatusTone.ALERT),
                    station = null,
                    openPhoneApp = !phoneReachable,
                    direct = directLine(direct),
                )
            }
            val age = ageMs.coerceAtLeast(0)
            val lost = age > snapshot.linkTimeoutS.coerceAtLeast(1) * 1000
            val phone = when {
                route == LinkRoute.DIRECT && lost ->
                    StatusLine("Direct to GS · last update ${Format.age(age)} ago", StatusTone.ALERT)
                route == LinkRoute.DIRECT -> StatusLine("Direct to GS · updated ${Format.age(age)} ago", StatusTone.OK)
                !lost -> StatusLine("Via phone · updated ${Format.age(age)} ago", StatusTone.OK)
                // In range but silent: the phone app is suspended, closed or lost its watch link.
                phoneReachable -> StatusLine("Open GS on the phone · no update for ${Format.age(age)}", StatusTone.WARN)
                else -> StatusLine("Phone not reachable · last update ${Format.age(age)} ago", StatusTone.ALERT)
            }
            return ConnectionStatus(phone, stationLine(snapshot), lost && !phoneReachable, if (lost) directLine(direct) else null)
        }

        private fun directLine(d: DirectInfo): StatusLine? = when {
            !d.configured -> null
            d.error != null -> StatusLine("Can't reach GS directly: ${d.error}", StatusTone.ALERT)
            d.polling -> StatusLine("Contacting GS directly…", StatusTone.WAITING)
            else -> null
        }

        private fun stationLine(snap: Snapshot): StatusLine {
            if (snap.mode == Mode.DEMO) return StatusLine(OFFLINE_DATA, StatusTone.WARN)
            val name = snap.station?.name.orEmpty()
            val address = snap.station?.address.orEmpty()
            val label = name.ifEmpty { address.ifEmpty { "the station" } }
            return when (snap.station?.link ?: "offline") {
                "connected" -> StatusLine("Connected to $label", StatusTone.OK)
                "connecting" -> StatusLine("Connecting to ${address.ifEmpty { label }}…", StatusTone.WAITING)
                "reconnecting" -> StatusLine("Reconnecting to $label…", StatusTone.WARN)
                "sign_in" -> StatusLine(
                    if (address.isEmpty()) "Sign in on the phone" else "Sign in on the phone ($address)",
                    StatusTone.WARN,
                )
                else -> if (address.isNotEmpty()) StatusLine("Can't reach $address", StatusTone.ALERT)
                else StatusLine("Phone not connected to a station", StatusTone.WARN)
            }
        }
    }
}

/**
 * What the watch still needs before it shows its pages. While one of these
 * holds, the watch shows one page only: this message, its details and any
 * alert rows from the last data (never hidden). Null from [of]: synced.
 * Same as WatchCore `WatchSetup`.
 */
enum class WatchSetup(val key: String, val text: String, val tone: StatusTone) {
    /** No data with the phone out of reach, or the shown data is older than
     *  the snapshot's `link_timeout_s` (the phone app is closed, suspended or
     *  out of range and the direct link has nothing fresher). */
    OPEN_PHONE_APP("open_phone_app", ConnectionStatus.OPEN_PHONE_APP, StatusTone.ALERT),

    /** No data yet, but the phone is reachable (its app may already be open):
     *  never "Open the GS app" then. */
    WAITING_FOR_PHONE("waiting_for_phone", "Waiting for the phone app", StatusTone.WAITING),

    /** The phone app runs but is not connected to a ground station (Connect
     *  screen, or the station could not be reached). */
    CONNECT_STATION("connect_station", "Connect the phone app to a ground station", StatusTone.WARN),

    /** The station needs a sign-in on the phone. */
    SIGN_IN("sign_in", "Sign in on your phone", StatusTone.WARN),

    /** The phone is connecting to the station and has no data from it yet. */
    WAITING_FOR_STATION("waiting_for_station", "Waiting for the ground station", StatusTone.WAITING),
    ;

    /**
     * The lines under the message: for [OPEN_PHONE_APP] the path line with the
     * data age (only once data arrived, and never the message again), else
     * the station address; then any direct-link line.
     */
    fun details(snapshot: Snapshot?, status: ConnectionStatus): List<StatusLine> = buildList {
        val address = snapshot?.station?.address.orEmpty()
        when (this@WatchSetup) {
            OPEN_PHONE_APP -> if (snapshot != null && status.phone.text != text) add(status.phone)
            WAITING_FOR_PHONE -> add(StatusLine(WAITING_FOR_PHONE_DETAIL, StatusTone.WAITING))
            CONNECT_STATION -> if (address.isNotEmpty()) add(StatusLine("Can't reach $address", StatusTone.ALERT))
            SIGN_IN -> if (address.isNotEmpty()) add(StatusLine(address, StatusTone.WAITING))
            WAITING_FOR_STATION -> if (address.isNotEmpty()) add(StatusLine("Connecting to $address…", StatusTone.WAITING))
        }
        status.direct?.let { add(it) }
    }

    companion object {
        /** The line under [WAITING_FOR_PHONE]. */
        const val WAITING_FOR_PHONE_DETAIL = "Phone in range · no data yet"

        /**
         * [snapshot] and [ageMs] are the shown data's (phone, or the direct
         * link's merged status). Synced (null): fresh data, at most
         * `link_timeout_s` old (the same rule that marks the link lost), or
         * any data while [resuming] (just back on screen, the first update is
         * on its way), in `live` mode with the station past its first
         * connection, or in `demo` (the phone's offline data, marked on every
         * page). Without any data, [phoneReachable] (a reachable node with the
         * GS phone app; Apple: `WCSession.isReachable`) makes it
         * [WAITING_FOR_PHONE].
         */
        fun of(snapshot: Snapshot?, ageMs: Long, phoneReachable: Boolean, resuming: Boolean = false): WatchSetup? {
            val snap = snapshot ?: return if (phoneReachable) WAITING_FOR_PHONE else OPEN_PHONE_APP
            val lost = ageMs.coerceAtLeast(0) > snap.linkTimeoutS.coerceAtLeast(1) * 1000
            if (lost && !resuming) return OPEN_PHONE_APP
            val link = snap.station?.link ?: "offline"
            return when (snap.mode) {
                Mode.DEMO -> null
                Mode.NO_STATION -> when (link) {
                    "connecting" -> WAITING_FOR_STATION
                    "sign_in" -> SIGN_IN
                    else -> CONNECT_STATION
                }
                else -> if (link == "connecting") WAITING_FOR_STATION else null
            }
        }
    }
}

/** Items that restate the connection (the phone registry's station link), which the setup message already says. */
val LINK_ITEM_IDS = setOf("station_link")

/**
 * The setup page's card of the last data's alerts. Only when the data is
 * genuinely old ([WatchSetup.OPEN_PHONE_APP]) and came from a station
 * (`live`): the `no_station` items are made from the phone's current state,
 * not last known values. Only `alert` level (the safety-relevant ones; `warn`
 * items are dropped) and no link items ([LINK_ITEM_IDS]), shown muted under
 * [lastKnownAlertsTitle] so old values never look current.
 */
fun lastKnownAlerts(snapshot: Snapshot?, setup: WatchSetup?): List<AlertRow> {
    if (setup != WatchSetup.OPEN_PHONE_APP || snapshot == null || snapshot.mode != Mode.LIVE) return emptyList()
    return alertRows(snapshot).filter { it.level == Level.ALERT && it.id !in LINK_ITEM_IDS }
}

/** "Last known alerts · 18s ago": the age of the data they come from. */
fun lastKnownAlertsTitle(ageMs: Long): String = "Last known alerts · ${Format.age(ageMs.coerceAtLeast(0))} ago"

/**
 * The recovery-search section is shown: while a search runs or track points
 * wait for the phone, but not on the phone's offline data (no ground station
 * to share with) unless this watch is sharing right now (so it can always be
 * stopped).
 */
fun searchSectionShown(active: Boolean, pending: Boolean, recording: Boolean, offline: Boolean): Boolean =
    recording || (!offline && (active || pending))

/** The phone's offline data (Explore offline, a replay file): no ground station, so nothing can be sent from the watch. */
fun isOfflineData(snapshot: Snapshot?): Boolean = snapshot?.mode == Mode.DEMO

/**
 * Pages as shown while the data is the phone's offline data: no Actions tab
 * and no buttons on any page (controls nobody can use are hidden). The
 * layout editors keep the full pages.
 */
fun commandFreePages(pages: List<Page>): List<Page> =
    pages.filter { it.kind != PageKind.ACTIONS }.map { if (it.actions.isEmpty()) it else it.copy(actions = emptyList()) }

data class AlertRow(val id: String, val label: String, val text: String, val level: String)

/** Items at `alert` level first, then `warn`, each group by label. */
fun alertRows(snapshot: Snapshot?): List<AlertRow> {
    val snap = snapshot ?: return emptyList()
    return snap.items
        .filter { (_, v) -> v.level == Level.ALERT || v.level == Level.WARN }
        .map { (id, v) ->
            val label = v.label.ifBlank { snap.catalog.items.firstOrNull { it.id == id }?.label ?: id }
            AlertRow(id, label, v.text, v.level)
        }
        .sortedWith(compareBy({ if (it.level == Level.ALERT) 0 else 1 }, { it.label }, { it.id }))
}

/**
 * The vertical cycle pager: advances every `intervalS`; a manual move
 * (swipe or rotary input) restarts the wait so the item being read stays
 * for a full interval; tap pauses/resumes.
 */
class AutoCycle(nowMs: Long, autostart: Boolean) {
    var index = 0
        private set
    var isPaused = !autostart
        private set

    /** Last automatic advance, manual move or resume. */
    private var lastMoveMs = nowMs

    /** Advances when the interval has passed; one step after a long gap. */
    fun tick(nowMs: Long, intervalS: Int, count: Int): Boolean {
        if (count <= 0) {
            index = 0
            return false
        }
        if (index >= count) index = 0
        if (isPaused || nowMs - lastMoveMs < intervalS.coerceAtLeast(1) * 1000L) return false
        index = (index + 1) % count
        lastMoveMs = nowMs
        return true
    }

    /** The pager settled on [selection]. Our own advance echoes back with the
     *  same index; anything else is the user, which restarts the wait. */
    fun observe(selection: Int, nowMs: Long): Boolean {
        if (selection == index) return false
        index = selection
        lastMoveMs = nowMs
        return true
    }

    fun togglePause(nowMs: Long) {
        isPaused = !isPaused
        if (!isPaused) lastMoveMs = nowMs
    }

    /** "2/5" or "2/5 · paused"; empty without items. No countdown: a ticking number pulls the eye off the data. */
    fun footer(count: Int): String {
        if (count <= 0) return ""
        val position = "${minOf(index, count - 1) + 1}/$count"
        return if (isPaused) "$position · paused" else position
    }
}

/**
 * Just back on screen (from the background or the watch face), the shown
 * data is old by design: for [GRACE_MS] say it is updating, still showing
 * it, instead of flashing "lost" while the first live snapshot or poll is on
 * its way. Same rule as the Apple Watch (`PhoneLink.connectionStatus`).
 */
object Resume {
    const val GRACE_MS = 10_000L

    /**
     * [resumedAtMs]: when the app came back on screen (null: not since
     * launch). [canAnswer]: the phone is reachable or the direct link is set
     * up. [ageMs]: the shown data's age.
     */
    /**
     * Within the grace period after coming back on screen, with data shown
     * and the phone or the station able to answer (Apple: `PhoneLink.resuming`).
     */
    fun active(resumedAtMs: Long?, nowMs: Long, hasSnapshot: Boolean, canAnswer: Boolean): Boolean {
        val at = resumedAtMs ?: return false
        return nowMs - at < GRACE_MS && canAnswer && hasSnapshot
    }

    fun status(
        status: ConnectionStatus,
        resumedAtMs: Long?,
        nowMs: Long,
        hasSnapshot: Boolean,
        canAnswer: Boolean,
        ageMs: Long,
    ): ConnectionStatus {
        if (!active(resumedAtMs, nowMs, hasSnapshot, canAnswer)) return status
        if (status.phone.tone != StatusTone.ALERT && status.phone.tone != StatusTone.WARN) return status
        return status.copy(
            phone = StatusLine("Updating · last data ${Format.age(ageMs.coerceAtLeast(0))} ago", StatusTone.WAITING),
            openPhoneApp = false,
            direct = null,
        )
    }
}
