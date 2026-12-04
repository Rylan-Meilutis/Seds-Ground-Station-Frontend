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
            if (snap.mode == Mode.DEMO) return StatusLine("Demo data (offline preview)", StatusTone.WARN)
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
    fun status(
        status: ConnectionStatus,
        resumedAtMs: Long?,
        nowMs: Long,
        hasSnapshot: Boolean,
        canAnswer: Boolean,
        ageMs: Long,
    ): ConnectionStatus {
        val at = resumedAtMs ?: return status
        if (nowMs - at >= GRACE_MS || !canAnswer || !hasSnapshot) return status
        if (status.phone.tone != StatusTone.ALERT && status.phone.tone != StatusTone.WARN) return status
        return status.copy(
            phone = StatusLine("Updating · last data ${Format.age(ageMs.coerceAtLeast(0))} ago", StatusTone.WAITING),
            openPhoneApp = false,
            direct = null,
        )
    }
}
