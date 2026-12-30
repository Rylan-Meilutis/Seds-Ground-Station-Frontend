import Foundation

// Wire format v1 (docs/watch-companion.md). Decoding is tolerant: unknown
// keys are ignored, missing or mistyped optional fields fall back to
// defaults, and a malformed entry in a list is dropped instead of failing
// the whole snapshot.

public let protocolVersion = 1
/// WatchConnectivity dictionary keys.
public let phoneToWatchKey = "gs26"
public let watchToPhoneKey = "gs26_watch"

extension KeyedDecodingContainer {
    func soft<T: Decodable>(_ key: Key, _ fallback: T) -> T {
        (try? decodeIfPresent(T.self, forKey: key)) ?? fallback
    }

    func softOptional<T: Decodable>(_ key: Key) -> T? {
        (try? decodeIfPresent(T.self, forKey: key)) ?? nil
    }

    func lossyArray<T: Decodable>(_ key: Key) -> [T] {
        let raw = (try? decodeIfPresent([Lossy<T>].self, forKey: key)) ?? nil
        return raw?.compactMap(\.value) ?? []
    }

    func lossyMap<T: Decodable>(_ key: Key) -> [String: T] {
        let raw = (try? decodeIfPresent([String: Lossy<T>].self, forKey: key)) ?? nil
        return raw?.compactMapValues(\.value) ?? [:]
    }
}

struct Lossy<T: Decodable>: Decodable {
    let value: T?
    init(from decoder: Decoder) throws { value = try? T(from: decoder) }
}

public enum Mode: String, Codable {
    case live, demo, noStation = "no_station"
}

public enum Level: String, Codable {
    case normal, warn, alert, unknown
}

public struct Station: Decodable, Equatable {
    public var name: String
    public var role: String
    /// `connected`, `connecting`, `reconnecting`, `sign_in` or `offline`.
    public var link: String
    /// Host[:port] of the phone's station; empty when none is chosen.
    public var address: String
    /// `scheme://host[:port]` of the phone's station (no credentials, no
    /// path); empty when none is chosen. The watch fetches map tiles there
    /// without a token when the direct link is not provisioned (`TileSource`).
    public var base: String
    /// Lower-case hex SHA-256 of the station's HTTPS leaf certificate, sent
    /// when the phone skips TLS verification for it: the watch pins exactly
    /// that certificate for that host (`StationTrust`). Empty otherwise.
    public var tlsSHA256: String
    /// The phone skips TLS verification for the station and knows no
    /// fingerprint yet: the watch may skip it for that host only.
    public var skipTLS: Bool
    public var telemetryAgeMs: Int64?

    enum CodingKeys: String, CodingKey {
        case name, role, link, address, base, tlsSHA256 = "tls_sha256", skipTLS = "skip_tls",
             telemetryAgeMs = "telemetry_age_ms"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = c.soft(.name, "")
        role = c.soft(.role, "unknown")
        link = c.soft(.link, "offline")
        address = c.soft(.address, "")
        base = c.soft(.base, "")
        tlsSHA256 = c.soft(.tlsSHA256, "")
        skipTLS = c.soft(.skipTLS, false)
        telemetryAgeMs = c.softOptional(.telemetryAgeMs)
    }
}

public struct Account: Decodable, Equatable {
    public var signedIn: Bool
    public var sync: String

    enum CodingKeys: String, CodingKey { case signedIn = "signed_in", sync }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        signedIn = c.soft(.signedIn, false)
        sync = c.soft(.sync, "local_only")
    }
}

/// Launch clock. `kind` is `idle`, `tminus` or `tplus`; `ms` is remaining
/// (tminus) or elapsed (tplus) time at send, and for `idle` the countdown
/// length the next Launch runs (0: not known).
public struct LaunchClock: Decodable, Equatable {
    public var kind: String
    public var ms: Int64

    public init(kind: String, ms: Int64) {
        self.kind = kind
        self.ms = ms
    }

    enum CodingKeys: String, CodingKey { case kind, ms }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        kind = c.soft(.kind, "idle")
        ms = c.soft(.ms, 0)
    }
}

public struct ItemValue: Decodable, Equatable {
    public var label: String
    public var text: String
    public var value: Double?
    public var unit: String
    public var ageMs: Int64?
    public var stale: Bool
    public var level: Level
    public var clock: LaunchClock?

    enum CodingKeys: String, CodingKey { case label, text, value, unit, ageMs = "age_ms", stale, level, clock }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        label = c.soft(.label, "")
        text = c.soft(.text, "--")
        value = c.softOptional(.value)
        unit = c.soft(.unit, "")
        ageMs = c.softOptional(.ageMs)
        stale = c.soft(.stale, false)
        level = c.soft(.level, Level.unknown)
        clock = c.softOptional(.clock)
    }

    /// Text to show now: a ticking T-clock when the item carries one.
    public func displayText(elapsedMs: Int64) -> String {
        clock.flatMap { clockText($0, elapsedMs: elapsedMs) } ?? text
    }
}

/// The phone's own location (`phone_fix`), relayed for the compass map
/// while the watch has no GPS fix of its own.
public struct PhoneFix: Decodable, Equatable {
    public var lat: Double
    public var lon: Double
    /// Age when the phone sent the snapshot.
    public var ageMs: Int64
    public var accM: Double?

    enum CodingKeys: String, CodingKey { case lat, lon, ageMs = "age_ms", accM = "acc_m" }

    public init(lat: Double, lon: Double, ageMs: Int64 = 0, accM: Double? = nil) {
        self.lat = lat
        self.lon = lon
        self.ageMs = ageMs
        self.accM = accM
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        lat = try c.decode(Double.self, forKey: .lat)
        lon = try c.decode(Double.self, forKey: .lon)
        ageMs = c.soft(.ageMs, 0)
        accM = c.softOptional(.accM)
    }
}

public struct DemoOffset: Decodable, Equatable {
    public var northM: Double
    public var eastM: Double

    enum CodingKeys: String, CodingKey { case northM = "north_m", eastM = "east_m" }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        northM = c.soft(.northM, 0)
        eastM = c.soft(.eastM, 0)
    }
}

public struct Target: Decodable, Equatable {
    public var id: String
    public var label: String
    public var lat: Double
    public var lon: Double
    public var altM: Double?
    public var ageMs: Int64
    public var stale: Bool
    public var source: String
    /// Saved/manual position rather than a live GPS fix.
    public var fallback: Bool
    /// Model estimate, not a fix: the station's loss-of-signal prediction
    /// (`rocket_predicted`). Never stale by age; the age is the time since
    /// the last real fix. Absent (older phones/stations) means false.
    public var predicted: Bool
    public var demoOffset: DemoOffset?
    /// The live rocket's heading (true compass degrees) for its map arrow:
    /// the station's vehicle attitude (also at rest on the pad), else a GPS
    /// course (`headingSource` `attitude` / `gps_course`). Absent: a plain dot.
    public var headingDeg: Double?
    public var headingSource: String?

    enum CodingKeys: String, CodingKey {
        case id, label, lat, lon, altM = "alt_m", ageMs = "age_ms", stale, source, fallback, predicted
        case demoOffset = "demo_offset"
        case headingDeg = "heading_deg", headingSource = "heading_source"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        lat = try c.decode(Double.self, forKey: .lat)
        lon = try c.decode(Double.self, forKey: .lon)
        label = c.soft(.label, id)
        altM = c.softOptional(.altM)
        ageMs = c.soft(.ageMs, 0)
        stale = c.soft(.stale, false)
        source = c.soft(.source, "")
        fallback = c.soft(.fallback, false)
        predicted = c.soft(.predicted, false)
        demoOffset = c.softOptional(.demoOffset)
        headingDeg = (c.softOptional(.headingDeg) as Double?).flatMap { $0.isFinite ? $0 : nil }
        headingSource = c.softOptional(.headingSource)
    }
}

public enum PageKind: Equatable {
    case items, cycle, compass, voice
    /// Landing tab: state, T-clock, link, alerts, highlighted items/actions.
    case dashboard
    /// Every watch action the station offers, grouped by section.
    case actions
    case unknown(String)
}

/// The station's confirmation text for a command (layout `confirm`).
public struct ActionConfirm: Decodable, Equatable {
    public var title: String
    public var message: String
    public var button: String

    public init(title: String, message: String, button: String) {
        self.title = title
        self.message = message
        self.button = button
    }

    enum CodingKeys: String, CodingKey { case title, message, button }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        title = c.soft(.title, "")
        message = c.soft(.message, "")
        button = c.soft(.button, "")
    }
}

/// An action button: opt-in on an items page (at most two), highlighted on
/// the dashboard (at most six), or one of the Actions page's.
public struct PageAction: Decodable, Equatable, Identifiable {
    public var cmd: String
    public var label: String
    /// Abort: never disabled on the watch; its Confirm needs no wait.
    public var abort: Bool
    /// Actions-tab section label ("Fill system"); nil from older phones.
    public var section: String?
    /// The station's (or phone's) confirmation text, shown in the confirm step.
    public var confirm: ActionConfirm?
    /// Shown but not sendable from this account (not signed in, no
    /// permission, permissions still loading), with the reason the disabled
    /// button shows. On Abort only while a signed-in account's list is
    /// still loading ("Checking your permissions"); that Abort stays
    /// pressable and its press says "ABORT not sent: (reason)" (`notSent`).
    public var unavailable: String?
    /// The colour role (a key of `ActionRoles.all`), resolved by the phone;
    /// nil from an older phone (`ActionRoles.role` falls back).
    public var role: String?
    public var id: String { cmd }

    public init(cmd: String, label: String, abort: Bool, section: String? = nil, confirm: ActionConfirm? = nil,
                unavailable: String? = nil, role: String? = nil) {
        self.cmd = cmd
        self.label = actionDisplayLabel(cmd: cmd, label: label)
        self.abort = abort
        self.section = section
        self.confirm = confirm
        self.unavailable = unavailable
        self.role = role
    }

    /// The button's colour role.
    public var colourRole: ActionRole { ActionRoles.role(role, abort: abort) }

    enum CodingKeys: String, CodingKey { case cmd, label, abort, section, confirm, unavailable, role }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        cmd = try c.decode(String.self, forKey: .cmd)
        label = actionDisplayLabel(cmd: cmd, label: c.soft(.label, ""))
        abort = c.soft(.abort, cmd == "Abort")
        section = c.softOptional(.section)
        confirm = c.softOptional(.confirm)
        unavailable = c.softOptional(.unavailable)
        role = c.softOptional(.role)
    }
}

/// The name an action shows: the station's label, else (no label, or one
/// that is just the command name) the command name made readable
/// (`humanizedCommand`), never the raw identifier. Same rule as the phone
/// (`display_label`) and Wear OS (`watch/test-vectors.json` `action_label`).
public func actionDisplayLabel(cmd: String, label: String) -> String {
    let trimmed = label.trimmingCharacters(in: .whitespacesAndNewlines)
    if !trimmed.isEmpty && trimmed != cmd { return trimmed }
    let readable = humanizedCommand(cmd)
    return readable.isEmpty ? cmd : readable
}

/// `ContinueFillSequence` -> `Continue fill`, `ReinitIMU` -> `Reinit IMU`:
/// words split at case changes (an acronym stays one word), `_` and `-`;
/// the first word capitalised, later ones lower case unless all capitals; a
/// trailing "Sequence" dropped when two or more words remain. A name that
/// already has spaces is returned trimmed.
public func humanizedCommand(_ cmd: String) -> String {
    let cmd = cmd.trimmingCharacters(in: .whitespacesAndNewlines)
    if cmd.contains(where: { $0.isWhitespace }) { return cmd }
    let chars = Array(cmd)
    var words: [String] = []
    var cur = ""
    for (i, ch) in chars.enumerated() {
        if ch == "_" || ch == "-" {
            if !cur.isEmpty { words.append(cur); cur = "" }
            continue
        }
        if ch.isUppercase, let prev = cur.last {
            let nextLower = i + 1 < chars.count && chars[i + 1].isLowercase
            if prev.isLowercase || prev.isNumber || (prev.isUppercase && nextLower) {
                words.append(cur)
                cur = ""
            }
        }
        cur.append(ch)
    }
    if !cur.isEmpty { words.append(cur) }
    if words.count >= 3, words.last?.lowercased() == "sequence" { words.removeLast() }
    return words.enumerated().map { i, w in
        let acronym = w.contains(where: { $0.isLetter }) && !w.contains(where: { $0.isLowercase })
        if i == 0 { return w.prefix(1).uppercased() + w.dropFirst() }
        return acronym ? w : w.lowercased()
    }.joined(separator: " ")
}

/// The station's enable state for one page action.
public struct ActionState: Decodable, Equatable {
    public var enabled: Bool
    public var reason: String?
    /// Lit: output confirmed on/open, or its sequence running or done
    /// (phone, and the station's direct status). False when absent.
    public var active: Bool
    /// The phone's Actions-tab badge ("Complete", "Unconfirmed",
    /// "Disabled", ...); nil when none (and on the direct link).
    public var badge: String?
    /// The output's state (`open`, `closed`, `unknown`), nil for a plain
    /// command and from an older phone.
    public var output: String?

    public init(enabled: Bool, reason: String? = nil, active: Bool = false, badge: String? = nil,
                output: String? = nil) {
        self.enabled = enabled
        self.reason = reason
        self.active = active
        self.badge = badge
        self.output = output
    }

    enum CodingKeys: String, CodingKey { case enabled, reason, active, badge, output }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        enabled = c.soft(.enabled, false)
        reason = c.softOptional(.reason)
        active = c.soft(.active, false)
        badge = c.softOptional(.badge)
        output = c.softOptional(.output)
    }
}

public struct Page: Decodable, Equatable, Identifiable {
    public var id: String
    public var kind: String
    public var title: String
    public var items: [String]
    public var actions: [PageAction]

    public var pageKind: PageKind {
        switch kind {
        case "items": return .items
        case "cycle": return .cycle
        case "compass": return .compass
        case "voice": return .voice
        case "dashboard": return .dashboard
        case "actions": return .actions
        default: return .unknown(kind)
        }
    }

    enum CodingKeys: String, CodingKey { case id, kind, title, items, actions }

    public init(id: String, kind: String, title: String, items: [String] = [], actions: [PageAction] = []) {
        self.id = id
        self.kind = kind
        self.title = title
        self.items = items
        self.actions = actions
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        kind = c.soft(.kind, "")
        title = c.soft(.title, id)
        items = c.soft(.items, [])
        let decoded: [PageAction] = c.lossyArray(.actions)
        actions = []  // every stored property set before reading `pageKind`
        actions = Array(decoded.prefix(actionLimit(for: pageKind)))
    }

    /// The Actions tab while the phone has not sent one yet: always there,
    /// its actions arrive with the phone's snapshot.
    public static let placeholderActions = Page(id: actionsPageId, kind: "actions", title: "Actions")
}

public struct CatalogItem: Decodable, Equatable, Identifiable {
    public var id: String
    public var label: String
    public var group: String

    enum CodingKeys: String, CodingKey { case id, label, group }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        label = c.soft(.label, id)
        group = c.soft(.group, "")
    }
}

public struct CatalogTarget: Decodable, Equatable, Identifiable {
    public var id: String
    public var label: String

    enum CodingKeys: String, CodingKey { case id, label }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        label = c.soft(.label, id)
    }
}

public struct Catalog: Decodable, Equatable {
    public var items: [CatalogItem]
    public var pages: [Page]
    public var targets: [CatalogTarget]

    enum CodingKeys: String, CodingKey { case items, pages, targets }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        items = c.lossyArray(.items)
        pages = c.lossyArray(.pages)
        targets = c.lossyArray(.targets)
    }
}

public struct Snapshot: Decodable, Equatable {
    public var v: Int
    public var seq: Int64
    public var mode: Mode
    public var station: Station?
    public var account: Account?
    public var items: [String: ItemValue]
    public var pages: [Page]
    public var targets: [Target]
    public var settings: WatchSettings?
    public var catalog: Catalog?
    /// Enable state of the page actions.
    public var actions: [String: ActionState]
    /// `phone` (relayed by the phone app) or `direct` (read from the station).
    public var source: String
    /// Seconds without a snapshot after which the phone link counts as lost.
    public var linkTimeoutS: Int
    /// Recovery search state for this watch (absent: no search data).
    public var search: SearchInfo?
    /// The phone's location, for the compass map while the watch has no fix.
    public var phoneFix: PhoneFix?

    enum CodingKeys: String, CodingKey {
        case v, seq, mode, station, account, items, pages, targets, settings, catalog, actions, source, search
        case phoneFix = "phone_fix"
        case linkTimeoutS = "link_timeout_s"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        v = c.soft(.v, protocolVersion)
        seq = c.soft(.seq, 0)
        mode = c.soft(.mode, Mode.live)
        station = c.softOptional(.station)
        account = c.softOptional(.account)
        items = c.lossyMap(.items)
        pages = c.lossyArray(.pages)
        targets = c.lossyArray(.targets)
        settings = c.softOptional(.settings)
        catalog = c.softOptional(.catalog)
        actions = c.lossyMap(.actions)
        source = c.soft(.source, "phone")
        linkTimeoutS = max(1, c.soft(.linkTimeoutS, 15))
        search = c.softOptional(.search)
        phoneFix = c.softOptional(.phoneFix)
    }

    public static func parse(_ json: String) -> Snapshot? {
        try? JSONDecoder().decode(Snapshot.self, from: Data(json.utf8))
    }

    /// A status read from the station itself (`GET /api/watch/status`),
    /// shown with the pages, settings and catalog of the phone's last
    /// snapshot. `address` is the host the watch used.
    public func mergedDirect(base: Snapshot?, address: String) -> Snapshot {
        var s = self
        s.source = "direct"
        s.pages = base?.pages ?? []
        s.settings = base?.settings
        s.catalog = base?.catalog
        s.account = base?.account
        if var station = s.station, station.address.isEmpty {
            station.address = address
            s.station = station
        }
        return s
    }

    /// Catalog label for an item id, falling back to the item's own label.
    public func label(forItem id: String) -> String {
        if let l = items[id]?.label, !l.isEmpty { return l }
        return catalog?.items.first { $0.id == id }?.label ?? id
    }
}

/// This watch app's version, reported to the phone in `hello` and
/// `activity` (the phone logs it and shows it next to its own).
public struct WatchAppInfo: Encodable, Equatable {
    public var platform = "watchos"
    public var version: String
    public var build: String

    public init(version: String, build: String) {
        self.version = version
        self.build = build
    }

    /// `CFBundleShortVersionString` and `CFBundleVersion` of `bundle`.
    public static func fromBundle(_ bundle: Bundle = .main) -> WatchAppInfo {
        WatchAppInfo(version: bundle.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "",
                     build: bundle.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "")
    }
}

/// The only messages the watch sends.
public enum WatchMessage: Encodable, Equatable {
    /// `direct`: this watch holds a direct-link token; false (a reinstalled
    /// or reset app) makes the phone send its provisioning again.
    case hello(app: WatchAppInfo?, direct: Bool? = nil)
    case activity(foreground: Bool, page: String?, app: WatchAppInfo?)
    case settings(WatchSettings)
    /// The map tiles the watch holds (`z/x/y`), so the phone sends only
    /// missing ones; `set` is the manifest it last received.
    case tiles(set: String?, have: [String])
    /// Recovery search: the watch user turned sharing on or off.
    case searchShare(Bool)
    /// Recovery search: buffered fixes with the watch's sequence numbers.
    case searchTrack(sessionId: String, points: [SearchFix])
    /// The station refused the direct link (`directRejection`: `token` or
    /// `certificate`); `seq` is the provisioning the watch holds. The phone
    /// resends a newer provisioning or issues a new token.
    case directRejected(reason: String, seq: Int64?)

    enum CodingKeys: String, CodingKey {
        case v, type, foreground, page, settings, set, have, sharing, points, app, direct, reason, seq
        case sessionId = "session_id"
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(protocolVersion, forKey: .v)
        switch self {
        case let .hello(app, direct):
            try c.encode("hello", forKey: .type)
            try c.encodeIfPresent(app, forKey: .app)
            try c.encodeIfPresent(direct, forKey: .direct)
        case let .activity(foreground, page, app):
            try c.encode("activity", forKey: .type)
            try c.encode(foreground, forKey: .foreground)
            try c.encodeIfPresent(page, forKey: .page)
            try c.encodeIfPresent(app, forKey: .app)
        case let .settings(settings):
            try c.encode("settings", forKey: .type)
            try c.encode(settings, forKey: .settings)
        case let .tiles(set, have):
            try c.encode("tiles", forKey: .type)
            try c.encodeIfPresent(set, forKey: .set)
            try c.encode(have, forKey: .have)
        case let .searchShare(sharing):
            try c.encode("search_share", forKey: .type)
            try c.encode(sharing, forKey: .sharing)
        case let .searchTrack(sessionId, points):
            try c.encode("search_track", forKey: .type)
            try c.encode(sessionId, forKey: .sessionId)
            try c.encode(points, forKey: .points)
        case let .directRejected(reason, seq):
            try c.encode("direct_rejected", forKey: .type)
            try c.encode(reason, forKey: .reason)
            try c.encodeIfPresent(seq, forKey: .seq)
        }
    }

    public func json() -> String? {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        guard let data = try? encoder.encode(self) else { return nil }
        return String(decoding: data, as: UTF8.self)
    }
}

/// Wall-clock milliseconds; ages are always differences of two such values
/// taken on the watch.
public func currentTimeMs(_ date: Date = Date()) -> Int64 {
    Int64((date.timeIntervalSince1970 * 1000).rounded(.down))
}
