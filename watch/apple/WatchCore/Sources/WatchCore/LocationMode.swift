import Foundation

/// How hard the watch's location runs (docs/native-map-and-gse.md "Location
/// modes"; the Wear OS core `LocationMode.kt` is the same rule): off while no
/// location view (the compass/map page) is on screen; `.moving` (every fix,
/// best accuracy, so the watch dot moves smoothly) while the fixes say the
/// wearer is moving; `.still` (a 5 m distance filter: moving again wakes it)
/// once they have said "slow" for `stillAfterMs`. Only the system's own fixes
/// switch it (their speed): nothing polls. A fix without a speed keeps the
/// mode it had.
public enum LocationMode {
    public enum Mode: Equatable { case off, still, moving }

    /// At or above this the wearer is moving (a slow walk is about 1 m/s).
    public static let movingSpeedMps = 0.8
    /// Below this the wearer counts as slow; still after `stillAfterMs` of it.
    public static let stillSpeedMps = 0.4
    /// Slow this long before dropping to `.still` (a pause at a crossing stays moving).
    public static let stillAfterMs: Int64 = 20_000

    /// The mode and since when the fixes have said "slow" while moving.
    public struct State: Equatable {
        public var mode: Mode
        public var slowSinceMs: Int64?
        public init(mode: Mode = .off, slowSinceMs: Int64? = nil) {
            self.mode = mode
            self.slowSinceMs = slowSinceMs
        }
    }

    public static func next(_ state: State, visible: Bool, speedMps: Double?, nowMs: Int64) -> State {
        guard visible else { return State(mode: .off) }
        let base = state.mode == .off ? State(mode: .still) : state
        guard let speed = speedMps, speed.isFinite, speed >= 0 else { return base }
        if speed >= movingSpeedMps { return State(mode: .moving) }
        if speed < stillSpeedMps && base.mode == .moving {
            let since = base.slowSinceMs ?? nowMs
            return nowMs - since >= stillAfterMs ? State(mode: .still) : State(mode: .moving, slowSinceMs: since)
        }
        // In between (or already still): keep the mode, the slow run ends.
        return State(mode: base.mode)
    }
}
