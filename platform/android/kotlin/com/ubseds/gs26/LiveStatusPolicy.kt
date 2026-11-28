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

    /** Availability for Rust: 2 shown, 1 notifications off for this app. */
    fun availability(notificationsEnabled: Boolean): Int = if (notificationsEnabled) 2 else 1
}
