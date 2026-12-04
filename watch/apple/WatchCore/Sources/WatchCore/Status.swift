import Foundation

// Status page, alerts page and the vertical auto-cycle. Checked against
// watch/test-vectors.json (connection_status, alerts, auto_cycle), the same
// vectors as the Wear OS core.

public enum StatusTone: String, Equatable {
    case ok, waiting, warn, alert
}

public struct StatusLine: Equatable {
    public var text: String
    public var tone: StatusTone

    public init(_ text: String, _ tone: StatusTone) {
        self.text = text
        self.tone = tone
    }
}

/// Settings' account-sync row. Each state has its own text, tone and icon,
/// so an error never looks done: `synced` is the only state with a check
/// mark, `error` shows a warning (WatchCore `AccountSyncState`, the same as
/// Wear OS core `AccountSyncState`).
public enum AccountSyncState: String, Equatable, CaseIterable {
    /// A local edit waits for the phone's echo.
    case syncing
    /// The phone saved the settings to the account.
    case synced
    /// The phone is saving them to the account.
    case saving
    /// The phone could not save them to the account.
    case error
    /// Not signed in: kept on the phone only.
    case phoneOnly

    /// From the snapshot's `account.sync` and the watch's own pending edit.
    public static func of(sync: String?, syncing: Bool) -> AccountSyncState {
        if syncing { return .syncing }
        switch sync ?? "" {
        case "synced": return .synced
        case "pending": return .saving
        case "error": return .error
        default: return .phoneOnly
        }
    }

    public var line: StatusLine {
        switch self {
        case .syncing: return StatusLine("Syncing with phone…", .waiting)
        case .synced: return StatusLine("Synced to account", .ok)
        case .saving: return StatusLine("Saving to account…", .waiting)
        case .error: return StatusLine("Account sync error", .alert)
        case .phoneOnly: return StatusLine("Saved on phone", .waiting)
        }
    }

    /// The row's icon says the same as its text.
    public var icon: StatusIcon {
        switch self {
        case .syncing, .saving: return .busy
        case .synced: return .done
        case .error: return .problem
        case .phoneOnly: return .phone
        }
    }
}

/// What a status row's icon shows; each watch draws its own glyph for it.
public enum StatusIcon: String, Equatable {
    case done, busy, problem, phone
}

/// The direct link's state for the status lines.
public struct DirectInfo: Equatable {
    /// The phone provisioned an address and a watch token.
    public var configured: Bool
    /// The watch is polling the station now.
    public var polling: Bool
    /// The last poll failed with this error.
    public var error: String?

    public init(configured: Bool, polling: Bool, error: String?) {
        self.configured = configured
        self.polling = polling
        self.error = error
    }

    public static let off = DirectInfo(configured: false, polling: false, error: nil)
}

/// What the watch knows about its data path ("via phone" or "direct to
/// GS") and the station.
public struct ConnectionStatus: Equatable {
    /// The data path in use and the data age.
    public var phone: StatusLine
    /// The station connection; nil before the first snapshot.
    public var station: StatusLine?
    /// Direct-link trouble or progress while the shown data is not fresh;
    /// nil otherwise or when the link is not set up.
    public var direct: StatusLine?
    /// Show "Open the GS app on your phone": only when the phone is not
    /// reachable and there is no fresh data.
    public var openPhoneApp: Bool

    public static let openPhoneAppText = "Open the GS app on your phone"

    /// `snapshot` and `ageMs` belong to `route` (for `.direct`, the merged
    /// direct status).
    public init(snapshot: Snapshot?, ageMs: Int64, phoneReachable: Bool, route: LinkRoute = .phone, direct: DirectInfo = .off) {
        guard let snap = snapshot else {
            phone = phoneReachable
                ? StatusLine("Phone app open · waiting for data", .waiting)
                : StatusLine(Self.openPhoneAppText, .alert)
            station = nil
            openPhoneApp = !phoneReachable
            self.direct = Self.directLine(direct)
            return
        }
        let age = max(0, ageMs)
        let lost = age > Int64(max(1, snap.linkTimeoutS)) * 1000
        if route == .direct {
            phone = lost
                ? StatusLine("Direct to GS · last update \(formatAge(age)) ago", .alert)
                : StatusLine("Direct to GS · updated \(formatAge(age)) ago", .ok)
        } else {
            switch (lost, phoneReachable) {
            case (false, _):
                phone = StatusLine("Via phone · updated \(formatAge(age)) ago", .ok)
            case (true, true):
                // In range but silent: the phone app is suspended, closed
                // or lost its watch link; it does not wake by itself.
                phone = StatusLine("Open GS on the phone · no update for \(formatAge(age))", .warn)
            case (true, false):
                phone = StatusLine("Phone not reachable · last update \(formatAge(age)) ago", .alert)
            }
        }
        station = Self.stationLine(snap)
        openPhoneApp = lost && !phoneReachable
        self.direct = lost ? Self.directLine(direct) : nil
    }

    static func directLine(_ d: DirectInfo) -> StatusLine? {
        guard d.configured else { return nil }
        if let error = d.error { return StatusLine("Can't reach GS directly: \(error)", .alert) }
        return d.polling ? StatusLine("Contacting GS directly…", .waiting) : nil
    }

    static func stationLine(_ snap: Snapshot) -> StatusLine {
        if snap.mode == .demo { return StatusLine("Demo data (offline preview)", .warn) }
        let name = snap.station?.name ?? ""
        let address = snap.station?.address ?? ""
        let label = !name.isEmpty ? name : !address.isEmpty ? address : "the station"
        switch snap.station?.link ?? "offline" {
        case "connected":
            return StatusLine("Connected to \(label)", .ok)
        case "connecting":
            return StatusLine("Connecting to \(address.isEmpty ? label : address)…", .waiting)
        case "reconnecting":
            return StatusLine("Reconnecting to \(label)…", .warn)
        case "sign_in":
            return StatusLine(address.isEmpty ? "Sign in on the phone" : "Sign in on the phone (\(address))", .warn)
        default:
            if !address.isEmpty { return StatusLine("Can't reach \(address)", .alert) }
            return StatusLine("Phone not connected to a station", .warn)
        }
    }
}

public struct AlertRow: Equatable, Identifiable {
    public var id: String
    public var label: String
    public var text: String
    public var level: Level
}

/// Items at `alert` level first, then `warn`, each group by label.
public func alertRows(_ snapshot: Snapshot?) -> [AlertRow] {
    guard let snap = snapshot else { return [] }
    let rank: (Level) -> Int = { $0 == .alert ? 0 : 1 }
    return snap.items
        .filter { $0.value.level == .alert || $0.value.level == .warn }
        .map { AlertRow(id: $0.key, label: snap.label(forItem: $0.key), text: $0.value.text, level: $0.value.level) }
        .sorted { (rank($0.level), $0.label, $0.id) < (rank($1.level), $1.label, $1.id) }
}

/// The vertical cycle pager: advances every `intervalS`; a manual move
/// (swipe or Digital Crown) restarts the wait so the item being read stays
/// for a full interval; tap pauses/resumes.
public struct AutoCycle: Equatable {
    public private(set) var index = 0
    public private(set) var isPaused: Bool
    /// Last automatic advance, manual move or resume.
    private var lastMoveMs: Int64

    public init(nowMs: Int64, autostart: Bool) {
        lastMoveMs = nowMs
        isPaused = !autostart
    }

    /// Advances when the interval has passed. Returns true when it moved.
    /// After a long gap (screen off) it moves one step, not several.
    @discardableResult
    public mutating func tick(nowMs: Int64, intervalS: Int, count: Int) -> Bool {
        guard count > 0 else { index = 0; return false }
        if index >= count { index = 0 }
        guard !isPaused, nowMs - lastMoveMs >= Int64(max(1, intervalS)) * 1000 else { return false }
        index = (index + 1) % count
        lastMoveMs = nowMs
        return true
    }

    /// The pager's selection changed. A selection equal to the current index
    /// is our own programmatic move echoing back; anything else is the user
    /// scrolling, which restarts the wait. Returns true for a user move.
    @discardableResult
    public mutating func observe(selection: Int, nowMs: Int64) -> Bool {
        guard selection != index else { return false }
        index = selection
        lastMoveMs = nowMs
        return true
    }

    public mutating func togglePause(nowMs: Int64) {
        isPaused.toggle()
        if !isPaused { lastMoveMs = nowMs }
    }

    /// "2/5" or "2/5 · paused"; empty without items. No countdown: a
    /// ticking number pulls the eye off the data.
    public func footer(count: Int) -> String {
        guard count > 0 else { return "" }
        let position = "\(min(index, count - 1) + 1)/\(count)"
        return isPaused ? position + " · paused" : position
    }
}
