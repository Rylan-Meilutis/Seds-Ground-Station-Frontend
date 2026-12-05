import Foundation

// The Live Activity's lifecycle decisions, Foundation only so they are unit
// tested with `swift test` in liveactivity/apple (Package.swift, Tests/)
// without ActivityKit. LiveActivityBridge.swift maps ActivityKit's states and
// errors onto these types and does what the tracker decides.

/// What the app last saw of its Live Activity; Settings shows it
/// (`gs26_live_activity_detail`, Rust `native::RunPhase`).
public enum LiveActivityPhase: Int32 {
    /// Nothing asked for, or the app ended it.
    case idle = 0
    case showing = 1
    /// iOS refused to start it because the app was not in the foreground; the
    /// app asks again every second and it starts once the app is opened.
    case waitingForForeground = 2
    /// iOS refused it for another reason (in the detail text).
    case failed = 3
    /// The user swiped it off the lock screen; not shown again for that
    /// station until the app ends it (operation over, another station).
    case dismissedByUser = 4
    /// Live Activities are turned off for the app in iOS Settings.
    case turnedOff = 5
}

/// ActivityKit's `ActivityState`, without ActivityKit.
public enum LiveActivityStateKind: Equatable {
    case active, stale, pending, ended, dismissed, unknown

    /// On screen and updatable.
    public var isLive: Bool { self == .active || self == .stale || self == .pending }
}

/// Why `Activity.request` failed.
public enum LiveActivityRequestFailure: Equatable {
    /// `ActivityAuthorizationError.visibility`: the app was in the background.
    case notForeground
    /// `.denied`, or `areActivitiesEnabled` false.
    case turnedOff
    /// `.globalMaximumExceeded` / `.targetMaximumExceeded`.
    case tooMany
    case other(String)

    public var phase: LiveActivityPhase {
        switch self {
        case .notForeground: return .waitingForForeground
        case .turnedOff: return .turnedOff
        case .tooMany, .other: return .failed
        }
    }

    /// The detail text Settings shows after "Live Activity unavailable: ".
    public var reason: String {
        switch self {
        case .notForeground:
            return "iOS starts a Live Activity only while the app is open"
        case .turnedOff:
            return "Live Activities are off for this app in iOS Settings"
        case .tooMany:
            return "too many Live Activities are running on this iPhone"
        case let .other(text):
            return text
        }
    }
}

/// The lifecycle bookkeeping behind LiveActivityController. Every mutating
/// call returns a log line when the phase or reason changed (nil otherwise),
/// so a refusal repeated every second is logged once.
public struct LiveActivityTracker {
    public private(set) var phase: LiveActivityPhase = .idle
    public private(set) var reason = ""
    public private(set) var dismissedStation: String?
    /// Activities this app ended (or is ending). Kept for the process's life:
    /// their state updates may arrive after `end` returns and must not read
    /// as the user dismissing them, and they are never adopted again.
    private var endingIDs: Set<String> = []

    public init() {}

    /// Whether a running activity (left over from an earlier run of the app,
    /// or the current one) can be updated instead of starting another.
    public func adoptable(id: String, state: LiveActivityStateKind) -> Bool {
        state.isLive && !endingIDs.contains(id)
    }

    /// Whether to ask iOS for a new activity for `station`.
    public func mayRequest(station: String) -> Bool {
        dismissedStation != station
    }

    public mutating func shown() -> String? {
        set(.showing, "")
    }

    public mutating func requestFailed(_ failure: LiveActivityRequestFailure) -> String? {
        set(failure.phase, failure.reason)
    }

    /// The app ends these (another station, a duplicate); nothing else changes.
    public mutating func retire(ids: [String]) {
        endingIDs.formUnion(ids)
    }

    /// The app ends every activity (`gs26_live_activity_end`): back to idle,
    /// and a dismissed station may show again.
    public mutating func endAll(ids: [String]) -> String? {
        retire(ids: ids)
        dismissedStation = nil
        return set(.idle, "")
    }

    /// An activity's state changed (ActivityKit `activityStateUpdates`).
    public mutating func stateChanged(id: String, station: String,
                                      from previous: LiveActivityStateKind,
                                      to next: LiveActivityStateKind) -> String? {
        guard !endingIDs.contains(id) else { return nil }
        if next == .dismissed && previous.isLive {
            // Straight from the screen to gone, not ended by the app: the
            // user swiped it away.
            dismissedStation = station
            return set(.dismissedByUser, "")
        }
        if next == .ended || next == .dismissed {
            // iOS ended it (the 8-hour limit): the app starts a new one the
            // next time it is in the foreground.
            return set(.idle, "ended by iOS")
        }
        return nil
    }

    private mutating func set(_ phase: LiveActivityPhase, _ reason: String) -> String? {
        guard phase != self.phase || reason != self.reason else { return nil }
        self.phase = phase
        self.reason = reason
        return reason.isEmpty ? "phase \(phase)" : "phase \(phase): \(reason)"
    }
}

/// Copies `text` into a C buffer of `capacity` bytes, NUL terminated and cut
/// at a UTF-8 character boundary. Returns the bytes written without the NUL.
@discardableResult
public func liveActivityCopyCString(_ text: String, into buffer: UnsafeMutablePointer<CChar>?,
                                    capacity: Int) -> Int {
    guard let buffer = buffer, capacity > 0 else { return 0 }
    var bytes = Array(text.utf8)
    if bytes.count > capacity - 1 {
        var end = capacity - 1
        // Back off continuation bytes (10xxxxxx) to a character start.
        while end > 0 && (bytes[end] & 0xC0) == 0x80 {
            end -= 1
        }
        bytes = Array(bytes[..<end])
    }
    for (index, byte) in bytes.enumerated() {
        buffer[index] = CChar(bitPattern: byte)
    }
    buffer[bytes.count] = 0
    return bytes.count
}
