import Foundation

// Where the watch's map tiles come from (docs/watch-companion.md "Map
// background", "Tile paths"): the phone (WatchConnectivity manifest and file
// transfers), or the station itself (`GET /tiles/{z}/{x}/{y}.jpg`), with the
// watch token when the direct link is provisioned, otherwise without one at
// the station address the phone's snapshot names (tiles are public on the
// station). When none is cached the map's hint and the settings line name
// the path that is missing (`tile_sources` vectors, like the Kotlin core).

/// The phone path for map tiles.
public enum PhoneTilePath: String, Equatable {
    /// The phone app talks to the watch and is connected to a station; its
    /// set has not arrived (yet).
    case reachable
    /// No fresh data from the phone and WatchConnectivity not reachable.
    case notReachable = "not_reachable"
    /// The phone app talks to the watch but is not connected to a station.
    case noStation = "no_station"

    /// `fresh`: the phone's snapshot is fresh; `stationLink`: its station
    /// link (`connected`, ...), nil without a snapshot.
    public static func of(reachable: Bool, fresh: Bool, stationLink: String?) -> PhoneTilePath {
        guard reachable || fresh else { return .notReachable }
        return stationLink == "connected" ? .reachable : .noStation
    }

    /// The part of the "No map tiles" line.
    public var text: String {
        switch self {
        case .reachable: return "phone sent none yet"
        case .notReachable: return "phone not reachable"
        case .noStation: return "phone not connected to a station"
        }
    }
}

/// One answer of the station's tile endpoint.
public enum TileFetchOutcome: Equatable {
    /// A tile (status 200, a plausible size).
    case tile
    /// The station has no tile there (204 or 404).
    case missing
    /// No usable answer: the reason, short.
    case failed(String)

    /// Largest tile accepted (as `TileStore`).
    public static let maxTileBytes = 512 * 1024

    /// Classifies a reply: `error` is the network error (its text), nil when
    /// the station answered with `status` and `bytes` of body.
    public static func of(status: Int?, bytes: Int, error: String?) -> TileFetchOutcome {
        if let error { return .failed(error) }
        switch status {
        case 200?: return bytes > 0 && bytes <= maxTileBytes ? .tile : .failed("bad tile")
        case 204?, 404?: return .missing
        case 401?, 403?: return .failed("not allowed")
        case let code?: return .failed("HTTP \(code)")
        case nil: return .failed("no answer")
        }
    }
}

/// The station path for map tiles.
public enum StationTilePath: Equatable {
    /// No direct link provisioned and no station address from the phone.
    case notSetUp
    /// A station is known; no answer yet.
    case loading
    /// The station served tiles.
    case ok
    /// The station has no tile for the view.
    case noTiles
    /// The last request failed (reason).
    case failed(String)

    public static func of(source: TileSource?, last: TileFetchOutcome?) -> StationTilePath {
        guard source != nil else { return .notSetUp }
        switch last {
        case nil: return .loading
        case .tile?: return .ok
        case .missing?: return .noTiles
        case let .failed(reason)?: return .failed(reason)
        }
    }

    /// The part of the "No map tiles" line; `detail` adds the failure reason
    /// (settings), the map's one short line leaves it out.
    public func text(detail: Bool) -> String {
        switch self {
        case .notSetUp: return "station not set up"
        case .loading, .ok: return "loading from the station"
        case .noTiles: return "station has none here"
        case let .failed(reason): return detail ? "station unreachable (\(reason))" : "station unreachable"
        }
    }
}

/// Both paths, for `MapTiles.tileHint` / `tileStatusText`.
public struct TileSources: Equatable {
    public var phone: PhoneTilePath
    public var station: StationTilePath

    public init(phone: PhoneTilePath, station: StationTilePath) {
        self.phone = phone
        self.station = station
    }

    /// "phone not reachable, station not set up".
    public func text(detail: Bool) -> String {
        "\(phone.text), \(station.text(detail: detail))"
    }
}

/// Where the watch fetches tiles from the station: the provisioned direct
/// link (with its token and TLS exception), else the station the phone's
/// snapshot names, without a token.
public struct TileSource: Equatable {
    /// `scheme://host[:port]`, no trailing slash.
    public var base: String
    public var token: String?
    public var skipTLS: Bool

    public init(base: String, token: String?, skipTLS: Bool) {
        self.base = base
        self.token = token
        self.skipTLS = skipTLS
    }

    /// `stationBase`: the snapshot's `station.base` (empty or nil when the
    /// phone names none).
    public static func of(provision: DirectProvision?, stationBase: String?) -> TileSource? {
        if let provision, provision.configured {
            return TileSource(base: provision.base, token: provision.token, skipTLS: provision.skipTLS)
        }
        var base = (stationBase ?? "").trimmingCharacters(in: .whitespaces)
        while base.hasSuffix("/") { base.removeLast() }
        let lower = base.lowercased()
        let rest: Substring
        if lower.hasPrefix("http://") {
            rest = base.dropFirst(7)
        } else if lower.hasPrefix("https://") {
            rest = base.dropFirst(8)
        } else {
            return nil
        }
        // No credentials; a host before any port, path, query or fragment.
        let authority = rest.prefix(while: { $0 != "/" && $0 != "?" && $0 != "#" })
        let host = authority.prefix(while: { $0 != ":" })
        guard !host.isEmpty, !rest.prefix(while: { $0 != "/" }).contains("@") else { return nil }
        return TileSource(base: base, token: nil, skipTLS: false)
    }

    /// The tile's URL, nil for a bad key.
    public func url(_ key: String) -> URL? { tileURL(base: base, key: key) }
}
