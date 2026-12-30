package com.ubseds.gs26.wear.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Phone ⇄ watch wire format v1 (docs/watch-companion.md). */
object Protocol {
    const val VERSION = 1
    const val MAX_MESSAGE_BYTES = 32 * 1024

    const val SNAPSHOT_PATH = "/gs26/snapshot"
    const val WATCH_MESSAGE_PATH = "/gs26/watch"
    const val WATCH_SETTINGS_PATH = "/gs26/watch_settings"
    const val KEY_JSON = "json"
    /** Map background: tile-set manifest DataItem and the per-tile DataItem prefix. */
    const val MAP_PATH = "/gs26/map"
    const val TILE_PATH_PREFIX = "/gs26/tile/"
    const val KEY_SEQ = "seq"
    const val PHONE_CAPABILITY = "gs26_phone"
    /** Phone → watch relayed voice chat (MessageClient). */
    const val VOICE_PATH = "/gs26/voice"
    /** Watch → phone relayed voice chat (MessageClient, its own fast queue on the phone). */
    const val WATCH_VOICE_PATH = "/gs26/watch_voice"

    val json = Json {
        ignoreUnknownKeys = true
        coerceInputValues = true
        explicitNulls = false
        encodeDefaults = true
        isLenient = false
    }

    /** Parses a snapshot; null for malformed, oversized or wrong-version input. */
    fun parseSnapshot(text: String): Snapshot? {
        if (text.length > MAX_MESSAGE_BYTES) return null
        val s = runCatching { json.decodeFromString(Snapshot.serializer(), text) }.getOrNull() ?: return null
        if (s.v != VERSION) return null
        return s.copy(
            pages = s.pages.map(Page::limited),
            catalog = s.catalog.copy(pages = s.catalog.pages.map(Page::limited)),
            settings = s.settings.migrated(),
        )
    }

    // The watch only ever sends these messages. `hello` and `activity`
    // carry this app's version (the phone logs and shows it).
    // `direct`: this watch holds a direct-link token; false (a reinstalled or
    // reset app) makes the phone send its provisioning again.
    fun helloMessage(app: WatchAppInfo? = null, direct: Boolean? = null): String = buildJsonObject {
        put("v", VERSION); put("type", "hello")
        if (app != null) put("app", app.json())
        if (direct != null) put("direct", direct)
    }.toString()

    /**
     * The station refused the direct link ([Direct.rejection]: `token` or
     * `certificate`); [seq] is the provisioning the watch holds. The phone
     * resends a newer provisioning or issues a new token.
     */
    fun directRejectedMessage(reason: String, seq: Long?): String = buildJsonObject {
        put("v", VERSION); put("type", "direct_rejected"); put("reason", reason)
        if (seq != null) put("seq", seq)
    }.toString()

    fun activityMessage(foreground: Boolean, page: String?, app: WatchAppInfo? = null): String = buildJsonObject {
        put("v", VERSION); put("type", "activity"); put("foreground", foreground)
        if (page != null) put("page", page)
        if (app != null) put("app", app.json())
    }.toString()

    fun settingsMessage(settings: WatchSettings): String = JsonObject(
        mapOf(
            "v" to JsonPrimitive(VERSION),
            "type" to JsonPrimitive("settings"),
            "settings" to json.encodeToJsonElement(WatchSettings.serializer(), settings),
        )
    ).toString()

    /** The map tiles the watch holds, so the phone sends only missing ones. */
    fun tilesMessage(set: String?, have: Collection<String>): String = buildJsonObject {
        put("v", VERSION); put("type", "tiles")
        if (set != null) put("set", set)
        put("have", JsonArray(have.sorted().map { JsonPrimitive(it) }))
    }.toString()
}

/** This watch app's version: `versionName` and `versionCode`. */
data class WatchAppInfo(val version: String, val build: String, val platform: String = "wearos") {
    fun json(): JsonObject = buildJsonObject {
        put("platform", platform); put("version", version); put("build", build)
    }
}

object Mode {
    const val LIVE = "live"
    const val DEMO = "demo"
    const val NO_STATION = "no_station"
}

object PageKind {
    const val ITEMS = "items"
    const val CYCLE = "cycle"
    const val COMPASS = "compass"
    const val VOICE = "voice"
    /** Landing tab: state, T-clock, link, alerts, highlighted items/actions. */
    const val DASHBOARD = "dashboard"
    /** Every watch action the station offers, grouped by section. */
    const val ACTIONS = "actions"
    val KNOWN = setOf(ITEMS, CYCLE, COMPASS, VOICE, DASHBOARD, ACTIONS)
}

@Serializable
data class Snapshot(
    val v: Int = 0,
    val seq: Long = 0,
    val mode: String = Mode.LIVE,
    val station: Station? = null,
    val account: Account? = null,
    val items: Map<String, ItemValue> = emptyMap(),
    val pages: List<Page> = emptyList(),
    val targets: List<Target> = emptyList(),
    val settings: WatchSettings = WatchSettings(),
    val catalog: Catalog = Catalog(),
    /** Enable state of the page actions. */
    val actions: Map<String, ActionState> = emptyMap(),
    /** `phone` (relayed by the phone app) or `direct` (read from the station). */
    val source: String = "phone",
    @SerialName("link_timeout_s") val linkTimeoutS: Long = 15,
    /** Recovery search state for this watch (absent: no search data). */
    val search: SearchInfo? = null,
    /** The phone's location, for the compass map while the watch has no fix. */
    @SerialName("phone_fix") val phoneFix: PhoneFix? = null,
) {
    /**
     * A status read from the station itself (`GET /api/watch/status`), shown
     * with the pages, settings and catalog of the phone's last snapshot.
     * [address] is the host the watch used.
     */
    fun mergedDirect(base: Snapshot?, address: String): Snapshot = copy(
        source = "direct",
        pages = base?.pages.orEmpty(),
        settings = base?.settings ?: WatchSettings(),
        catalog = base?.catalog ?: Catalog(),
        account = base?.account,
        station = station?.let { if (it.address.isEmpty()) it.copy(address = address) else it },
    )
}

/** The station's confirmation text for a command (layout `confirm`). */
@Serializable
data class ActionConfirm(val title: String = "", val message: String = "", val button: String = "")

/**
 * An action button: opt-in on an items page (at most two), highlighted on
 * the dashboard (at most six), or one of the Actions page's.
 */
@Serializable
data class PageAction(
    val cmd: String,
    val label: String = "",
    /** Abort: never disabled on the watch; its Confirm needs no wait. */
    val abort: Boolean = false,
    /** Actions-tab section label ("Fill system"); null from older phones. */
    val section: String? = null,
    /** The station's (or phone's) confirmation text, shown in the confirm step. */
    val confirm: ActionConfirm? = null,
    /**
     * Shown but not sendable from this account (not signed in, no
     * permission, permissions still loading), with the reason the disabled
     * button shows. On Abort only while a signed-in account's list is
     * still loading ("Checking your permissions"); that Abort stays
     * pressable and its press says "ABORT not sent: (reason)" (`notSent`).
     */
    val unavailable: String? = null,
    /** The colour role (a key of [ActionRoles.all]), resolved by the phone; null from an older phone. */
    val role: String? = null,
) {
    /** The name the watch shows: the label, else the command name made readable ([actionDisplayLabel]). */
    val title: String get() = actionDisplayLabel(cmd, label)

    /** The button's colour role ([ActionRoles.role]). */
    val colourRole: ActionRole get() = ActionRoles.role(role, abort)
}

/**
 * The name an action shows: the station's label, else (no label, or one that
 * is just the command name) the command name made readable
 * ([humanizedCommand]), never the raw identifier. Same rule as the phone
 * (`display_label`) and the Apple Watch (`watch/test-vectors.json` `action_label`).
 */
fun actionDisplayLabel(cmd: String, label: String): String {
    val trimmed = label.trim()
    if (trimmed.isNotEmpty() && trimmed != cmd) return trimmed
    return humanizedCommand(cmd).ifEmpty { cmd }
}

/**
 * `ContinueFillSequence` -> `Continue fill`, `ReinitIMU` -> `Reinit IMU`:
 * words split at case changes (an acronym stays one word), `_` and `-`; the
 * first word capitalised, later ones lower case unless all capitals; a
 * trailing "Sequence" dropped when two or more words remain. A name that
 * already has spaces is returned trimmed.
 */
fun humanizedCommand(raw: String): String {
    val cmd = raw.trim()
    if (cmd.any { it.isWhitespace() }) return cmd
    val words = mutableListOf<String>()
    val cur = StringBuilder()
    for ((i, ch) in cmd.withIndex()) {
        if (ch == '_' || ch == '-') {
            if (cur.isNotEmpty()) { words += cur.toString(); cur.clear() }
            continue
        }
        if (ch.isUpperCase() && cur.isNotEmpty()) {
            val prev = cur.last()
            val nextLower = cmd.getOrNull(i + 1)?.isLowerCase() == true
            if (prev.isLowerCase() || prev.isDigit() || (prev.isUpperCase() && nextLower)) {
                words += cur.toString()
                cur.clear()
            }
        }
        cur.append(ch)
    }
    if (cur.isNotEmpty()) words += cur.toString()
    if (words.size >= 3 && words.last().equals("sequence", ignoreCase = true)) words.removeAt(words.size - 1)
    return words.mapIndexed { i, w ->
        val acronym = w.any { it.isLetter() } && w.none { it.isLowerCase() }
        when {
            i == 0 -> w.replaceFirstChar { it.uppercaseChar() }
            acronym -> w
            else -> w.lowercase()
        }
    }.joinToString(" ")
}

/**
 * The station's enable state for one page action, and how the phone's
 * Actions tab shows it: [active] lit (output confirmed on/open, sequence
 * running or done; also from the station's direct status), [badge] the
 * phone's badge ("Complete", "Unconfirmed", "Disabled", ...; null on the
 * direct link).
 */
@Serializable
data class ActionState(
    val enabled: Boolean = false,
    val reason: String? = null,
    val active: Boolean = false,
    val badge: String? = null,
    /** The output's state (`open`, `closed`, `unknown`), absent for a plain command and from an older phone. */
    val output: String? = null,
)

@Serializable
data class Station(
    val name: String = "",
    val role: String = "unknown",
    /** `connected`, `connecting`, `reconnecting`, `sign_in` or `offline`. */
    val link: String = "offline",
    /** Host[:port] of the phone's station; empty when none is chosen. */
    val address: String = "",
    /**
     * `scheme://host[:port]` of the phone's station (no credentials, no
     * path); empty when none is chosen. The watch fetches map tiles there
     * without a token when the direct link is not provisioned ([TileSource]).
     */
    val base: String = "",
    /**
     * Lower-case hex SHA-256 of the station's HTTPS leaf certificate, sent
     * when the phone skips TLS verification for it: the watch pins exactly
     * that certificate for that host ([StationTrust]). Empty otherwise.
     */
    @SerialName("tls_sha256") val tlsSha256: String = "",
    /** The phone skips TLS verification for the station and knows no fingerprint yet: that host only. */
    @SerialName("skip_tls") val skipTls: Boolean = false,
    @SerialName("telemetry_age_ms") val telemetryAgeMs: Long? = null,
)

@Serializable
data class Account(
    @SerialName("signed_in") val signedIn: Boolean = false,
    val sync: String = "local_only",
)

@Serializable
data class Clock(val kind: String = "idle", val ms: Long = 0)

object Level {
    const val NORMAL = "normal"
    const val WARN = "warn"
    const val ALERT = "alert"
    const val UNKNOWN = "unknown"
}

@Serializable
data class ItemValue(
    val label: String = "",
    val text: String = "--",
    val value: Double? = null,
    val unit: String = "",
    @SerialName("age_ms") val ageMs: Long? = null,
    val stale: Boolean = false,
    val level: String = Level.UNKNOWN,
    val clock: Clock? = null,
)

/** The phone's own location (`phone_fix`), relayed for the compass map while the watch has no GPS fix. */
@Serializable
data class PhoneFix(
    val lat: Double = Double.NaN,
    val lon: Double = Double.NaN,
    /** Age when the phone sent the snapshot. */
    @SerialName("age_ms") val ageMs: Long = 0,
    @SerialName("acc_m") val accM: Double? = null,
)

@Serializable
data class DemoOffset(
    @SerialName("north_m") val northM: Double = 0.0,
    @SerialName("east_m") val eastM: Double = 0.0,
)

@Serializable
data class Target(
    val id: String,
    val label: String = "",
    val lat: Double = Double.NaN,
    val lon: Double = Double.NaN,
    @SerialName("alt_m") val altM: Double? = null,
    @SerialName("age_ms") val ageMs: Long = 0,
    val stale: Boolean = false,
    val source: String = "",
    val fallback: Boolean = false,
    /**
     * Model estimate, not a fix: the station's loss-of-signal prediction
     * (`rocket_predicted`). Never stale by age; the age is the time since the
     * last real fix. Absent (older phones/stations) means false.
     */
    val predicted: Boolean = false,
    @SerialName("demo_offset") val demoOffset: DemoOffset? = null,
    /**
     * The live rocket's heading (true compass degrees) for its map arrow: the
     * station's vehicle attitude (also at rest on the pad), else a GPS course
     * ([headingSource] `attitude` / `gps_course`). Absent: a plain dot.
     */
    @SerialName("heading_deg") val headingDeg: Double? = null,
    @SerialName("heading_source") val headingSource: String? = null,
)

@Serializable
data class Page(
    val id: String,
    val kind: String = "",
    val title: String = "",
    val items: List<String> = emptyList(),
    val actions: List<PageAction> = emptyList(),
) {
    /** As decoded: at most [actionLimit] actions for the page's kind. */
    fun limited(): Page = if (actions.size <= actionLimit(kind)) this else copy(actions = actions.take(actionLimit(kind)))

    companion object {
        /**
         * The Actions tab while the phone has not sent one yet: always there,
         * its actions arrive with the phone's snapshot.
         */
        val PLACEHOLDER_ACTIONS = Page(WatchSettings.ACTIONS_PAGE_ID, PageKind.ACTIONS, "Actions")
    }
}

@Serializable
data class CatalogItem(val id: String, val label: String = "", val group: String = "")

@Serializable
data class CatalogTarget(val id: String, val label: String = "")

@Serializable
data class Catalog(
    val items: List<CatalogItem> = emptyList(),
    val pages: List<Page> = emptyList(),
    val targets: List<CatalogTarget> = emptyList(),
)
