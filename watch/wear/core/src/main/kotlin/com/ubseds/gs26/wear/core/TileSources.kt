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

    companion object {
        /** Largest tile accepted (as the tile cache). */
        const val MAX_TILE_BYTES = 512 * 1024

        /** Classifies a reply: [error] is the network error, null when the station answered with [status] and [bytes] of body. */
        fun of(status: Int?, bytes: Int, error: String?): TileFetchOutcome = when {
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

    /** The part of the "No map tiles" line; [detail] adds the failure reason (settings). */
    fun text(detail: Boolean): String = when (this) {
        NotSetUp -> "station not set up"
        Loading, Ok -> "loading from the station"
        NoTiles -> "station has none here"
        is Failed -> if (detail) "station unreachable ($reason)" else "station unreachable"
    }

    companion object {
        fun of(source: TileSource?, last: TileFetchOutcome?): StationTilePath = when {
            source == null -> NotSetUp
            last == null -> Loading
            last == TileFetchOutcome.Tile -> Ok
            last == TileFetchOutcome.Missing -> NoTiles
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
 * snapshot names, without a token.
 */
data class TileSource(
    /** `scheme://host[:port]`, no trailing slash. */
    val base: String,
    val token: String?,
    val skipTls: Boolean,
) {
    /** The tile's URL, null for a bad key. */
    fun url(key: String): String? = if (TileId.parse(key) == null) null else "$base/tiles/$key.jpg"

    companion object {
        /** [stationBase]: the snapshot's `station.base` (empty or null when the phone names none). */
        fun of(provision: DirectProvision?, stationBase: String?): TileSource? {
            if (provision != null && provision.configured) return TileSource(provision.base, provision.token, provision.skipTls)
            val base = stationBase.orEmpty().trim().trimEnd('/')
            val lower = base.lowercase()
            val rest = when {
                lower.startsWith("http://") -> base.substring(7)
                lower.startsWith("https://") -> base.substring(8)
                else -> return null
            }
            val host = rest.substringBefore('/').substringBefore('?').substringBefore('#').substringBefore(':')
            if (host.isEmpty() || '@' in rest.substringBefore('/')) return null
            return TileSource(base, null, false)
        }
    }
}
