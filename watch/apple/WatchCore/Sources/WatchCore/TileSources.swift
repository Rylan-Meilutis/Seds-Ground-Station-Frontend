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
    /// The station's TLS certificate was not trusted (not the pinned one,
    /// or not valid and no exception from the phone).
    case untrusted

    /// Largest tile accepted (as `TileStore`).
    public static let maxTileBytes = 512 * 1024

    /// Classifies a reply: `error` is the network error (its text), nil when
    /// the station answered with `status` and `bytes` of body.
    /// `untrusted`: the request failed on the station's certificate.
    public static func of(status: Int?, bytes: Int, error: String?, untrusted: Bool = false) -> TileFetchOutcome {
        if untrusted { return .untrusted }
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
    /// The station's certificate was not trusted.
    case untrusted

    public static func of(source: TileSource?, last: TileFetchOutcome?) -> StationTilePath {
        guard source != nil else { return .notSetUp }
        switch last {
        case nil: return .loading
        case .tile?: return .ok
        case .missing?: return .noTiles
        case let .failed(reason)?: return .failed(reason)
        case .untrusted?: return .untrusted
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
        case .untrusted: return "station certificate not trusted"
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
/// snapshot names, without a token, with the phone's trust for it
/// (`station.tls_sha256`, else `station.skip_tls`; `StationTrust`).
public struct TileSource: Equatable {
    /// `scheme://host[:port]`, no trailing slash.
    public var base: String
    public var token: String?
    public var skipTLS: Bool
    /// Lower-case hex SHA-256 of the one certificate accepted for `base`.
    public var tlsSHA256: String?

    public init(base: String, token: String?, skipTLS: Bool, tlsSHA256: String? = nil) {
        self.base = base
        self.token = token
        self.skipTLS = skipTLS
        self.tlsSHA256 = tlsSHA256
    }

    /// `stationBase`, `tlsSHA256`, `skipTLS`: the snapshot's `station.base`,
    /// `station.tls_sha256` and `station.skip_tls` (empty or nil when the
    /// phone names none). The pin and the skip apply only to an https base;
    /// a pin wins over the skip.
    public static func of(provision: DirectProvision?, stationBase: String?, tlsSHA256: String? = nil,
                          skipTLS: Bool = false) -> TileSource? {
        if let provision, provision.configured {
            return TileSource(base: provision.base, token: provision.token,
                              skipTLS: provision.tlsSHA256 == nil && provision.skipTLS,
                              tlsSHA256: provision.tlsSHA256)
        }
        var base = (stationBase ?? "").trimmingCharacters(in: .whitespaces)
        while base.hasSuffix("/") { base.removeLast() }
        let lower = base.lowercased()
        let rest: Substring
        let https: Bool
        if lower.hasPrefix("http://") {
            rest = base.dropFirst(7)
            https = false
        } else if lower.hasPrefix("https://") {
            rest = base.dropFirst(8)
            https = true
        } else {
            return nil
        }
        // No credentials; a host before any port, path, query or fragment.
        let authority = rest.prefix(while: { $0 != "/" && $0 != "?" && $0 != "#" })
        let host = authority.prefix(while: { $0 != ":" })
        guard !host.isEmpty, !rest.prefix(while: { $0 != "/" }).contains("@") else { return nil }
        let pin = https ? StationTrust.normalizedPin(tlsSHA256) : nil
        return TileSource(base: base, token: nil, skipTLS: https && pin == nil && skipTLS, tlsSHA256: pin)
    }

    /// The tile's URL, nil for a bad key.
    public func url(_ key: String) -> URL? { tileURL(base: base, key: key) }

    /// The TLS rule for `base`, nil when the station is verified normally.
    public var trust: StationTrust? { StationTrust.of(base: base, sha256: tlsSHA256, skipTLS: skipTLS) }
}

/// How the watch answers a station's TLS server-trust challenge.
public enum TrustDecision: String, Equatable {
    /// Not this rule's host (or nothing to change): the system verifies.
    case systemDefault = "default"
    /// Accept the presented certificate.
    case accept
    /// Refuse the connection.
    case reject
}

/// The phone's trust for one station, scoped to its host and port
/// (docs/watch-companion.md "Station trust"): with a pinned SHA-256 only the
/// certificate with exactly that leaf hash is accepted (any other is
/// refused, even one the system would trust); with `skipTLS` (the phone
/// skips verification there and knows no fingerprint) any certificate of
/// that host is accepted. Every other host is verified by the system as
/// usual: validation is never turned off globally.
public struct StationTrust: Equatable {
    /// Lower-case host.
    public var host: String
    public var port: Int
    public var sha256: String?
    public var skipTLS: Bool

    /// A 64-digit hex SHA-256, lower-cased; nil otherwise.
    public static func normalizedPin(_ text: String?) -> String? {
        guard let text else { return nil }
        let pin = text.trimmingCharacters(in: .whitespaces).lowercased()
        guard pin.count == 64, pin.allSatisfy({ $0.isHexDigit && $0.isASCII }) else { return nil }
        return pin
    }

    /// The rule for an https `base`; nil for http, a bad base, or nothing
    /// to change (no valid pin, no skip).
    public static func of(base: String, sha256: String?, skipTLS: Bool) -> StationTrust? {
        guard let url = URL(string: base), url.scheme?.lowercased() == "https",
              let host = url.host?.lowercased(), !host.isEmpty, url.user == nil
        else { return nil }
        let pin = normalizedPin(sha256)
        guard pin != nil || skipTLS else { return nil }
        return StationTrust(host: host, port: url.port ?? 443, sha256: pin, skipTLS: pin == nil && skipTLS)
    }

    /// The answer to a challenge from `host`:`port` presenting a leaf
    /// certificate whose SHA-256 is `presentedSHA256` (hex, nil when it
    /// could not be read).
    public func decide(host: String, port: Int, presentedSHA256: String?) -> TrustDecision {
        guard host.lowercased() == self.host, port == self.port else { return .systemDefault }
        if let sha256 {
            return presentedSHA256?.lowercased() == sha256 ? .accept : .reject
        }
        return skipTLS ? .accept : .systemDefault
    }

    /// The first rule that is not `systemDefault`, else `systemDefault`.
    public static func decide(_ rules: [StationTrust], host: String, port: Int,
                              presentedSHA256: String?) -> TrustDecision {
        for rule in rules {
            let d = rule.decide(host: host, port: port, presentedSHA256: presentedSHA256)
            if d != .systemDefault { return d }
        }
        return .systemDefault
    }
}
