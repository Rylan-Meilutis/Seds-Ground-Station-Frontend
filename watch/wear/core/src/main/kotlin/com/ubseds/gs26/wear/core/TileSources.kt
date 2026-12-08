package com.ubseds.gs26.wear.core

// Where the watch's map tiles come from (docs/watch-companion.md "Map
// background", "Tile paths"): the phone (Data Layer manifest and assets),
// or the station itself (`GET /tiles/{z}/{x}/{y}.jpg`), with the watch token
// when the direct link is provisioned, otherwise without one at the station
// address the phone's snapshot names (tiles are public on the station).
// When none is cached the map's hint and the settings line name the path
// that is missing (`tile_sources` vectors, like WatchCore TileSources.swift).

/** The phone path for map tiles. */
enum class PhoneTilePath(val wire: String, val text: String) {
    /** The phone app talks to the watch and is connected to a station; its set has not arrived (yet). */
    REACHABLE("reachable", "phone sent none yet"),

    /** No fresh data from the phone and the phone not reachable. */
    NOT_REACHABLE("not_reachable", "phone not reachable"),

    /** The phone app talks to the watch but is not connected to a station. */
    NO_STATION("no_station", "phone not connected to a station");

    companion object {
        /** [fresh]: the phone's snapshot is fresh; [stationLink]: its station link, null without a snapshot. */
        fun of(reachable: Boolean, fresh: Boolean, stationLink: String?): PhoneTilePath = when {
            !reachable && !fresh -> NOT_REACHABLE
            stationLink == "connected" -> REACHABLE
            else -> NO_STATION
        }
    }
}

/** One answer of the station's tile endpoint. */
sealed class TileFetchOutcome {
    /** A tile (status 200, a plausible size). */
    data object Tile : TileFetchOutcome()

    /** The station has no tile there (204 or 404). */
    data object Missing : TileFetchOutcome()

    /** No usable answer: the reason, short. */
    data class Failed(val reason: String) : TileFetchOutcome()

    /** The station's TLS certificate was not trusted (not the pinned one, or invalid without an exception). */
    data object Untrusted : TileFetchOutcome()

    companion object {
        /** Largest tile accepted (as the tile cache). */
        const val MAX_TILE_BYTES = 512 * 1024

        /** Classifies a reply: [error] is the network error, null when the station answered with [status] and [bytes] of body. */
        fun of(status: Int?, bytes: Int, error: String?, untrusted: Boolean = false): TileFetchOutcome = when {
            untrusted -> Untrusted
            error != null -> Failed(error)
            status == 200 -> if (bytes in 1..MAX_TILE_BYTES) Tile else Failed("bad tile")
            status == 204 || status == 404 -> Missing
            status == 401 || status == 403 -> Failed("not allowed")
            status != null -> Failed("HTTP $status")
            else -> Failed("no answer")
        }
    }
}

/** The station path for map tiles. */
sealed class StationTilePath {
    /** No direct link provisioned and no station address from the phone. */
    data object NotSetUp : StationTilePath()

    /** A station is known; no answer yet. */
    data object Loading : StationTilePath()

    /** The station served tiles. */
    data object Ok : StationTilePath()

    /** The station has no tile for the view. */
    data object NoTiles : StationTilePath()

    /** The last request failed. */
    data class Failed(val reason: String) : StationTilePath()

    /** The station's certificate was not trusted. */
    data object Untrusted : StationTilePath()

    /** The part of the "No map tiles" line; [detail] adds the failure reason (settings). */
    fun text(detail: Boolean): String = when (this) {
        NotSetUp -> "station not set up"
        Loading, Ok -> "loading from the station"
        NoTiles -> "station has none here"
        is Failed -> if (detail) "station unreachable ($reason)" else "station unreachable"
        Untrusted -> "station certificate not trusted"
    }

    companion object {
        fun of(source: TileSource?, last: TileFetchOutcome?): StationTilePath = when {
            source == null -> NotSetUp
            last == null -> Loading
            last == TileFetchOutcome.Tile -> Ok
            last == TileFetchOutcome.Missing -> NoTiles
            last == TileFetchOutcome.Untrusted -> Untrusted
            else -> Failed((last as TileFetchOutcome.Failed).reason)
        }
    }
}

/** Both paths, for [MapTiles.tileHint] / [MapTiles.tileStatusText]. */
data class TileSources(val phone: PhoneTilePath, val station: StationTilePath) {
    /** "phone not reachable, station not set up". */
    fun text(detail: Boolean): String = "${phone.text}, ${station.text(detail)}"
}

/**
 * Where the watch fetches tiles from the station: the provisioned direct
 * link (with its token and TLS exception), else the station the phone's
 * snapshot names, without a token, with the phone's trust for it
 * (`station.tls_sha256`, else `station.skip_tls`; [StationTrust]).
 */
data class TileSource(
    /** `scheme://host[:port]`, no trailing slash. */
    val base: String,
    val token: String?,
    val skipTls: Boolean,
    /** Lower-case hex SHA-256 of the one certificate accepted for [base]. */
    val tlsSha256: String? = null,
) {
    /** The tile's URL, null for a bad key. */
    fun url(key: String): String? = if (TileId.parse(key) == null) null else "$base/tiles/$key.jpg"

    /** The TLS rule for [base], null when the station is verified normally. */
    val trust: StationTrust? get() = StationTrust.of(base, tlsSha256, skipTls)

    companion object {
        /**
         * [stationBase], [tlsSha256], [skipTls]: the snapshot's `station.base`,
         * `station.tls_sha256` and `station.skip_tls`. The pin and the skip
         * apply only to an https base; a pin wins over the skip.
         */
        fun of(provision: DirectProvision?, stationBase: String?, tlsSha256: String? = null, skipTls: Boolean = false): TileSource? {
            if (provision != null && provision.configured) {
                val pin = StationTrust.normalizedPin(provision.tlsSha256)
                return TileSource(provision.base, provision.token, pin == null && provision.skipTls, pin)
            }
            val base = stationBase.orEmpty().trim().trimEnd('/')
            val lower = base.lowercase()
            val https = lower.startsWith("https://")
            val rest = when {
                lower.startsWith("http://") -> base.substring(7)
                https -> base.substring(8)
                else -> return null
            }
            val host = rest.substringBefore('/').substringBefore('?').substringBefore('#').substringBefore(':')
            if (host.isEmpty() || '@' in rest.substringBefore('/')) return null
            val pin = if (https) StationTrust.normalizedPin(tlsSha256) else null
            return TileSource(base, null, https && pin == null && skipTls, pin)
        }
    }
}

/** How the watch answers a station's TLS server-trust check. */
enum class TrustDecision(val wire: String) {
    /** Not this rule's host (or nothing to change): the system verifies. */
    SYSTEM_DEFAULT("default"),

    /** Accept the presented certificate. */
    ACCEPT("accept"),

    /** Refuse the connection. */
    REJECT("reject"),
}

/**
 * The phone's trust for one station, scoped to its host and port
 * (docs/watch-companion.md "Station trust"): with a pinned SHA-256 only the
 * certificate with exactly that leaf hash is accepted (any other is refused,
 * even one the system would trust); with [skipTls] (the phone skips
 * verification there and knows no fingerprint) any certificate of that host
 * is accepted. Every other host is verified by the system as usual:
 * validation is never turned off globally.
 */
data class StationTrust(val host: String, val port: Int, val sha256: String?, val skipTls: Boolean) {
    /** The answer to a check from [host]:[port] presenting a leaf certificate with SHA-256 [presentedSha256] (hex). */
    fun decide(host: String, port: Int, presentedSha256: String?): TrustDecision = when {
        host.lowercase() != this.host || port != this.port -> TrustDecision.SYSTEM_DEFAULT
        sha256 != null -> if (presentedSha256?.lowercase() == sha256) TrustDecision.ACCEPT else TrustDecision.REJECT
        skipTls -> TrustDecision.ACCEPT
        else -> TrustDecision.SYSTEM_DEFAULT
    }

    companion object {
        /** A 64-digit hex SHA-256, lower-cased; null otherwise. */
        fun normalizedPin(text: String?): String? {
            val pin = text?.trim()?.lowercase() ?: return null
            return pin.takeIf { p -> p.length == 64 && p.all { it in '0'..'9' || it in 'a'..'f' } }
        }

        /** The rule for an https [base]; null for http, a bad base, or nothing to change. */
        fun of(base: String, sha256: String?, skipTls: Boolean): StationTrust? {
            val lower = base.trim().lowercase()
            if (!lower.startsWith("https://")) return null
            val authority = lower.substring(8).substringBefore('/').substringBefore('?').substringBefore('#')
            if ('@' in authority) return null
            val host: String
            val port: Int
            if (authority.startsWith("[")) {
                host = authority.substring(1).substringBefore(']')
                port = authority.substringAfter("]", "").removePrefix(":").toIntOrNull() ?: 443
            } else {
                host = authority.substringBefore(':')
                port = if (':' in authority) authority.substringAfter(':').toIntOrNull() ?: return null else 443
            }
            if (host.isEmpty()) return null
            val pin = normalizedPin(sha256)
            if (pin == null && !skipTls) return null
            return StationTrust(host, port, pin, pin == null && skipTls)
        }

        /** The first rule that is not [TrustDecision.SYSTEM_DEFAULT], else that. */
        fun decide(rules: List<StationTrust>, host: String, port: Int, presentedSha256: String?): TrustDecision =
            rules.asSequence().map { it.decide(host, port, presentedSha256) }
                .firstOrNull { it != TrustDecision.SYSTEM_DEFAULT } ?: TrustDecision.SYSTEM_DEFAULT
    }
}
