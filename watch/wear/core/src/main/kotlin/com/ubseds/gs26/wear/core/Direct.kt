package com.ubseds.gs26.wear.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.net.URLEncoder

// Direct link to the station (docs/watch-companion.md "Direct link"). The
// phone provisions the station address and a scoped watch token; while the
// phone's data is not fresh the watch polls GET /api/watch/status itself and
// sends page actions to POST /api/command with the token. Checked against
// watch/test-vectors.json (link_route, action_outcome, action_button,
// provision, direct_status.merge), the same vectors as WatchCore (Swift).

/** Where the shown data comes from. */
enum class LinkRoute { PHONE, DIRECT, NONE }

object Direct {
    const val PATH = "/gs26/direct"

    /** At most one `direct_rejected` per provisioning and reason, and none within this long of the last. */
    const val REJECTED_MIN_INTERVAL_MS = 30_000L

    /**
     * Why the station refused the direct link, reported to the phone
     * (`direct_rejected`), or null for any other failure: `token` for HTTP
     * 401, `certificate` when the presented certificate is not the pinned one.
     */
    fun rejection(status: Int?, certificateRefused: Boolean): String? = when {
        certificateRefused -> "certificate"
        status == 401 -> "token"
        else -> null
    }

    /** The phone's data is fresh enough to prefer it: recent, and the phone has a station (or its demo). */
    fun phoneIsFresh(mode: String?, ageMs: Long?, freshMs: Long): Boolean =
        mode != null && ageMs != null && mode != Mode.NO_STATION && ageMs <= freshMs

    /** Prefer the phone while fresh; otherwise fresh direct data; otherwise whichever is newer. */
    fun chooseRoute(phoneMode: String?, phoneAgeMs: Long?, directAgeMs: Long?, freshMs: Long): LinkRoute {
        if (phoneIsFresh(phoneMode, phoneAgeMs, freshMs)) return LinkRoute.PHONE
        if (directAgeMs != null && directAgeMs <= freshMs) return LinkRoute.DIRECT
        return when {
            phoneAgeMs != null && directAgeMs != null -> if (directAgeMs < phoneAgeMs) LinkRoute.DIRECT else LinkRoute.PHONE
            phoneAgeMs != null -> LinkRoute.PHONE
            directAgeMs != null -> LinkRoute.DIRECT
            else -> LinkRoute.NONE
        }
    }

    /** Poll only in the foreground, when provisioned, while the phone's data is not fresh. */
    fun shouldPoll(phoneMode: String?, phoneAgeMs: Long?, freshMs: Long, foreground: Boolean, configured: Boolean): Boolean =
        foreground && configured && !phoneIsFresh(phoneMode, phoneAgeMs, freshMs)

    /** Three missed snapshots at the foreground rate, at least 6 s. */
    fun phoneFreshMs(power: String): Long = maxOf(
        6_000L,
        3 * when (power) {
            WatchSettings.POWER_SAVER -> 5_000L
            WatchSettings.POWER_RECOVERY -> 1_000L
            else -> 2_000L
        },
    )

    fun pollMs(power: String): Long = when (power) {
        WatchSettings.POWER_SAVER -> 5_000L
        WatchSettings.POWER_RECOVERY -> 2_000L
        else -> 3_000L
    }

    fun statusUrl(base: String, metric: Boolean, actions: List<String>, staleAfterS: Int): String {
        val q = buildList {
            add("units=" + if (metric) WatchSettings.UNITS_METRIC else WatchSettings.UNITS_IMPERIAL)
            add("stale_after_s=$staleAfterS")
            if (actions.isNotEmpty()) add("actions=" + actions.joinToString(",") { URLEncoder.encode(it, "UTF-8") })
        }
        return "$base/api/watch/status?" + q.joinToString("&")
    }

    fun commandUrl(base: String) = "$base/api/command"

    /** `POST /api/command` takes the command name as a JSON string. */
    fun commandBody(cmd: String): String = kotlinx.serialization.json.JsonPrimitive(cmd).toString()

    /** Every action on the shown pages, in page order. */
    fun pageActionCommands(pages: List<Page>): List<String> = pages.flatMap { p -> p.actions.map { it.cmd } }.distinct()
}

/** The phone's direct-link message (`type: direct`). */
@Serializable
data class DirectProvision(
    val enabled: Boolean = false,
    val addresses: List<String> = emptyList(),
    /** Kept in Keystore-encrypted storage only; null in any other stored copy. */
    val token: String? = null,
    @SerialName("expires_at_ms") val expiresAtMs: Long? = null,
    val username: String = "",
    val station: String = "",
    @SerialName("skip_tls") val skipTls: Boolean = false,
    val commands: List<String> = emptyList(),
    /** The token may join voice chat (`/api/voice/ws`). */
    val voice: Boolean = false,
    /**
     * Orders provisionings: the phone sends each one more than once, so an
     * older copy can arrive after a newer one ([supersedes]). Null from an
     * older phone.
     */
    val seq: Long? = null,
    /**
     * Lower-case hex SHA-256 of the station's leaf certificate: the direct
     * link accepts exactly that certificate for [base], whatever names it
     * carries ([StationTrust]; a pin wins over [skipTls]). Null while the
     * phone has not read it, and from an older phone.
     */
    @SerialName("tls_sha256") val tlsSha256: String? = null,
) {
    /** First address without a trailing slash. */
    val base: String get() = addresses.firstOrNull().orEmpty().trimEnd('/')

    /** The TLS rule for the direct link: the pinned certificate, else the phone's skip, for [base] only. */
    val trust: StationTrust? get() = StationTrust.of(base, tlsSha256, skipTls)

    /**
     * Whether this provisioning replaces the one applied last ([heldSeq],
     * null when none or from an older phone): not when it is older, which
     * would bring back a token the station already replaced. [heldRefused]:
     * the station refused the held one, so any provisioning is worth a try.
     */
    fun supersedes(heldSeq: Long?, heldRefused: Boolean = false): Boolean {
        if (seq == null || heldSeq == null || heldRefused) return true
        return seq >= heldSeq
    }

    /** host[:port] of [base]. */
    val address: String get() = base.substringAfter("://").substringBefore('/')

    /** The watch can reach the station by itself. */
    val configured: Boolean get() = enabled && !token.isNullOrEmpty() && base.isNotEmpty()

    companion object {
        /** Parses the phone's message; null for another version or type. */
        fun parse(text: String): DirectProvision? = runCatching {
            val obj = Protocol.json.parseToJsonElement(text).jsonObject
            if (obj["v"]?.jsonPrimitive?.intOrNull != Protocol.VERSION) return null
            if (obj["type"]?.jsonPrimitive?.content != "direct") return null
            Protocol.json.decodeFromJsonElement(serializer(), obj)
        }.getOrNull()
    }
}

enum class ActionOutcome { ACCEPTED, REFUSED, UNKNOWN }

data class ActionResult(val outcome: ActionOutcome, val text: String)

/** What a press ended in, from the HTTP reply of POST /api/command (or the network error). */
fun actionOutcome(status: Int?, body: String, error: String?): ActionResult {
    val detail = body.trim().take(120)
    if (error != null) return ActionResult(ActionOutcome.UNKNOWN, "Outcome unknown: $error. Check the station.")
    if (status == null) return ActionResult(ActionOutcome.UNKNOWN, "Outcome unknown. Check the station.")
    return when {
        status in 200..299 -> ActionResult(ActionOutcome.ACCEPTED, if (detail.isEmpty()) "Accepted" else "Accepted: $detail")
        status == 401 -> ActionResult(
            ActionOutcome.REFUSED,
            "Refused: the watch token was not accepted. Open the GS app on the phone.",
        )
        status == 408 || status == 429 || status >= 500 ->
            ActionResult(ActionOutcome.UNKNOWN, "Outcome unknown (HTTP $status). Check the station.")
        status in 400..499 -> ActionResult(ActionOutcome.REFUSED, if (detail.isEmpty()) "Refused (HTTP $status)" else "Refused: $detail")
        else -> ActionResult(ActionOutcome.UNKNOWN, "Outcome unknown (HTTP $status). Check the station.")
    }
}

enum class ConfirmStyle {
    /** Abort: tap, then confirm. */
    TAP,

    /** Everything else: confirm screen, then press and hold. */
    HOLD,
}

/**
 * [locked]: disabled only by the watch's Actions lock (dimmed with a lock badge; a tap asks to unlock).
 * [notSent]: an Abort that stays pressable but whose press cannot go out from
 * this watch now; the press shows [abortNotSent] with this reason and sends nothing.
 */
data class ActionButtonState(
    val enabled: Boolean,
    val note: String?,
    val confirm: ConfirmStyle,
    val locked: Boolean = false,
    val notSent: String? = null,
)

/** What a press on a pressable Abort that cannot go out shows ([ActionButtonState.notSent]). */
fun abortNotSent(reason: String): ActionResult =
    ActionResult(ActionOutcome.REFUSED, "ABORT not sent: ${reason.trimEnd('.')}")

/**
 * How a page action button looks. While the watch's Actions lock is locked
 * ([actionsUnlocked] false) every button but Abort is disabled: one that
 * could be pressed once unlocked shows the lock ([ActionButtonState.locked],
 * note [ActionsLock.LOCKED_NOTE]); one disabled for another reason keeps
 * that reason. Abort bypasses the lock (never dimmed, badged or asking to
 * unlock): a manual Abort is never delayed. An action this account cannot send ([unavailable]: not
 * signed in, no permission) is disabled with that reason. Abort is never
 * disabled (Rylan, 2026-12-29): while it is unavailable or the direct link is
 * not set up it stays pressable with that reason as its note, and a press
 * says "ABORT not sent: (reason)" ([ActionButtonState.notSent]); the policy
 * and stale data never hold it back (the station admits a manual Abort under
 * every policy). Everything else follows the station's enable state and needs
 * fresh data.
 */
fun actionButton(
    abort: Boolean,
    state: ActionState?,
    fresh: Boolean,
    token: Boolean,
    unavailable: String? = null,
    actionsUnlocked: Boolean = true,
): ActionButtonState {
    val open = unlockedButton(abort, state, fresh, token, unavailable)
    // The watch's own lock: nothing but Abort can be pressed until it is unlocked.
    if (!actionsUnlocked && !abort && open.enabled) return ActionButtonState(false, ActionsLock.LOCKED_NOTE, open.confirm, locked = true)
    return open
}

private fun unlockedButton(abort: Boolean, state: ActionState?, fresh: Boolean, token: Boolean, unavailable: String?): ActionButtonState {
    val confirm = if (abort) ConfirmStyle.TAP else ConfirmStyle.HOLD
    // Not sendable from this account (shown so the tab lists every action).
    // Abort stays pressable: its press says why it was not sent.
    if (unavailable != null) return ActionButtonState(abort, unavailable, confirm, notSent = unavailable.takeIf { abort })
    val noLink = "Direct link not set up on the phone"
    if (!token) return ActionButtonState(abort, noLink, confirm, notSent = noLink.takeIf { abort })
    if (abort) return ActionButtonState(true, state?.reason, confirm)
    if (!fresh) return ActionButtonState(false, "No fresh station data", confirm)
    if (state == null || !state.enabled) return ActionButtonState(false, state?.reason ?: "Disabled by the station", confirm)
    return ActionButtonState(true, null, confirm)
}

/**
 * The watch's "Use direct link" row. The setting ([pref]) asks the phone to
 * provision the link, which it does only for a named account the station
 * authorises. Without credentials the row never shows on: off and disabled
 * until the phone is signed in, keeping the user's choice (it turns on once
 * set up). `direct_link_setting` vectors; same as WatchCore
 * `directLinkRow`.
 */
data class DirectLinkRow(val shownOn: Boolean, val enabled: Boolean, val note: String?) {
    companion object {
        /** Where the phone signs in (Settings → Account on the GS phone app). */
        const val SIGN_IN_PLACE = "GS app on the phone → Settings → Account → Sign in"

        fun of(pref: Boolean, configured: Boolean, phoneSignedIn: Boolean): DirectLinkRow = when {
            configured -> DirectLinkRow(shownOn = pref, enabled = true, note = null)
            phoneSignedIn -> DirectLinkRow(
                shownOn = pref,
                enabled = true,
                note = if (pref) "Setting up with the station…" else "Off: the watch reads the station only through the phone.",
            )
            pref -> DirectLinkRow(false, false, "Not set up: turns on once you sign in ($SIGN_IN_PLACE).")
            else -> DirectLinkRow(false, false, "Not set up: sign in first ($SIGN_IN_PLACE), then turn it on here.")
        }
    }
}
