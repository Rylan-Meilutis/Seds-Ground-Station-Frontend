package com.ubseds.gs26

/**
 * Pure decisions behind the lock-screen live status notification (no Android
 * types; unit-tested in platform/android/unit-tests). What it shows and when
 * it runs is Rust's decision (src/telemetry_dashboard/live_activity): Rust
 * hands [LiveStatusBridge] a JSON status while one should run and ends it
 * when the operation ends or the phone leaves the station.
 */
object LiveStatusPolicy {
    const val CHANNEL_ID = "gs26_live_status"
    const val CHANNEL_NAME = "Live flight status"
    const val CHANNEL_DESCRIPTION =
        "Flight state, T-clock and key readings while connected to a ground station during an operation"
    const val NOTIFICATION_ID = 2629

    /** Android 13 (Tiramisu) made notifications a runtime permission. */
    const val SDK_NOTIFICATION_PERMISSION = 33

    /**
     * Android 16 (Baklava) promotes an ongoing notification that asks for it
     * to a Live Update: expanded at the top of the shade and the lock screen,
     * with a status-bar chip. Older versions show the plain ongoing one.
     */
    const val SDK_LIVE_UPDATES = 36

    /**
     * [android.app.Notification.EXTRA_REQUEST_PROMOTED_ONGOING]. The constant
     * is public from API 36.1; android-36 (the compile SDK) only has the value.
     */
    const val EXTRA_REQUEST_PROMOTED_ONGOING = "android.requestPromotedOngoing"

    /** The status-bar chip fits about 7 characters before it shows only the icon. */
    const val CHIP_TEXT_MAX = 7

    /** The parts of a status this notification shows. */
    data class Status(
        val station: String,
        val title: String,
        val clockKind: String,
        val clockTargetMs: Long?,
        val clockText: String,
        val abort: String?,
        val link: String,
        val readings: List<Reading>,
    )

    data class Reading(val label: String, val value: String, val unit: String)

    /** Notification title: the abort first when one is active. */
    fun title(status: Status): String = when {
        !status.abort.isNullOrBlank() -> "${status.abort} · ${status.title}"
        else -> status.title
    }

    /** One reading as shown: "Ox tank 812 psi". */
    fun readingText(reading: Reading): String =
        listOf(reading.label, reading.value, reading.unit).filter { it.isNotBlank() }.joinToString(" ")

    /** The text line: a held clock's text, then the readings. */
    fun text(status: Status): String {
        val parts = mutableListOf<String>()
        if (status.clockTargetMs == null && status.clockKind != "idle" && status.clockText.isNotBlank()) {
            parts += status.clockText
        }
        if (status.link == "reconnecting") parts += "Reconnecting"
        parts += status.readings.map(::readingText)
        return parts.joinToString(" · ")
    }

    /** A running T-clock shows as a chronometer (counting down before T-0). */
    fun chronometer(status: Status): Pair<Long, Boolean>? {
        val target = status.clockTargetMs ?: return null
        return when (status.clockKind) {
            "tminus" -> target to true
            "tplus" -> target to false
            else -> null
        }
    }

    /** "T-" or "T+" before the chronometer, which shows no sign itself. */
    fun clockLabel(status: Status): String? = when {
        status.clockTargetMs == null -> null
        status.clockKind == "tminus" -> "T-"
        status.clockKind == "tplus" -> "T+"
        else -> null
    }

    /**
     * Android 14 lets the user swipe an ongoing notification away. Respect
     * that until the state, clock kind or abort changes, then post again.
     */
    fun repost(posted: Boolean, visible: Boolean, lastKey: String?, key: String): Boolean =
        !posted || visible || lastKey != key

    /** What counts as a new situation for [repost]. */
    fun key(status: Status): String = listOf(status.title, status.clockKind, status.abort ?: "").joinToString("|")

    /** Whether to ask Android to promote the status to a Live Update. */
    fun requestPromotion(sdk: Int): Boolean = sdk >= SDK_LIVE_UPDATES

    /**
     * The Live Update chip text (setShortCriticalText), or null to let the
     * chip show the running chronometer (or just the icon). An abort wins; a
     * held clock shows its text; otherwise the state's first part ("In
     * flight" of "In flight · Descent"). Text the chip cannot show at least
     * half of becomes the icon alone, so nothing longer is sent.
     */
    fun chipText(status: Status): String? {
        if (!status.abort.isNullOrBlank()) return "Abort"
        if (chronometer(status) != null) return null
        if (status.link == "reconnecting") return null
        val held = status.clockText.trim()
        if (status.clockKind != "idle" && held.isNotEmpty()) return compactClock(held)
        val state = status.title.substringBefore(" · ").trim()
        return state.takeIf { it.isNotEmpty() && it.length <= CHIP_TEXT_MAX * 2 }
    }

    /** "T- 01:00" → "T-01:00" so a held clock fits the chip. */
    fun compactClock(text: String): String = text.replace(Regex("^(T[-+])\\s+"), "$1")

    /** Availability for Rust: 2 shown, 1 notifications off for this app. */
    fun availability(notificationsEnabled: Boolean): Int = if (notificationsEnabled) 2 else 1

    /**
     * Live Updates for Rust (Settings note): 2 available, 1 turned off for
     * this app (the plain ongoing notification shows), 0 before Android 16.
     */
    fun liveUpdates(sdk: Int, canPostPromoted: Boolean): Int = when {
        sdk < SDK_LIVE_UPDATES -> 0
        canPostPromoted -> 2
        else -> 1
    }
}
