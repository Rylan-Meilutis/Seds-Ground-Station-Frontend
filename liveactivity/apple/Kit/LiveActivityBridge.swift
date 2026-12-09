import Foundation
import os

#if canImport(ActivityKit)
import ActivityKit
#endif

/// Console: subsystem com.UBSEDS.GS26, category LiveActivity; every line
/// starts "GS26 live activity:".
let liveActivityLog = Logger(subsystem: "com.UBSEDS.GS26", category: "LiveActivity")

// C entry points the Rust app finds with dlsym
// (src/telemetry_dashboard/live_activity/native.rs). The app sends the
// whole status as JSON each time; there is no push server: the station is on
// a local network and the app keeps running in the background while
// connected, so it updates the activity itself.

/// The status JSON (Rust `live_activity::LiveStatus`).
struct LiveStatusPayload: Decodable {
    struct Clock: Decodable {
        let kind: String
        let targetMs: Double?
        let text: String

        enum CodingKeys: String, CodingKey {
            case kind
            case targetMs = "target_ms"
            case text
        }
    }

    struct Reading: Decodable {
        let label: String
        let value: String
        let unit: String
    }

    let station: String
    let title: String
    let clock: Clock
    let abort: String?
    let link: String
    let readings: [Reading]
    let staleAfterS: Double

    enum CodingKeys: String, CodingKey {
        case station, title, clock, abort, link, readings
        case staleAfterS = "stale_after_s"
    }
}

/// 2: Live Activities allowed, 1: the user turned them off for this app,
/// 0: not available (iOS before 16.2).
@_cdecl("gs26_live_activity_state")
public func gs26LiveActivityState() -> Int32 {
    #if canImport(ActivityKit)
    if #available(iOS 16.2, *) {
        return ActivityAuthorizationInfo().areActivitiesEnabled ? 2 : 1
    }
    #endif
    return 0
}

/// Starts the activity or updates the running one. 1 when shown (or held
/// back because the user dismissed it for this station), 0 when the system
/// did not take it (not allowed, or started from the background: the app
/// tries again), -1 for unreadable JSON.
@_cdecl("gs26_live_activity_update")
public func gs26LiveActivityUpdate(_ json: UnsafePointer<CChar>?) -> Int32 {
    guard let json = json,
          let data = String(cString: json).data(using: .utf8),
          let payload = try? JSONDecoder().decode(LiveStatusPayload.self, from: data)
    else {
        liveActivityLog.error("GS26 live activity: unreadable status JSON")
        return -1
    }
    #if canImport(ActivityKit)
    if #available(iOS 16.2, *) {
        return LiveActivityController.shared.show(payload)
    }
    #endif
    return 0
}

/// Ends every activity of this app at once.
@_cdecl("gs26_live_activity_end")
public func gs26LiveActivityEnd() {
    #if canImport(ActivityKit)
    if #available(iOS 16.2, *) {
        LiveActivityController.shared.endAll()
    }
    #endif
}

/// What the app last saw (`LiveActivityPhase` raw value) for Settings; the
/// reason text, if any, goes into `buffer` (NUL terminated, UTF-8).
@_cdecl("gs26_live_activity_detail")
public func gs26LiveActivityDetail(_ buffer: UnsafeMutablePointer<CChar>?, _ capacity: Int32) -> Int32 {
    var phase = LiveActivityPhase.idle
    var reason = ""
    #if canImport(ActivityKit)
    if #available(iOS 16.2, *) {
        (phase, reason) = LiveActivityController.shared.detail()
    }
    #endif
    liveActivityCopyCString(reason, into: buffer, capacity: Int(max(capacity, 0)))
    return phase.rawValue
}

#if canImport(ActivityKit)
@available(iOS 16.2, *)
extension LiveStatusPayload {
    var contentState: GS26LiveActivityAttributes.ContentState {
        GS26LiveActivityAttributes.ContentState(
            title: title,
            clockKind: clock.kind,
            clockTarget: clock.targetMs.map { Date(timeIntervalSince1970: $0 / 1000) },
            clockText: clock.text,
            abort: abort,
            reconnecting: link == "reconnecting",
            readings: readings.map {
                GS26LiveActivityAttributes.Reading(label: $0.label, value: $0.value, unit: $0.unit)
            }
        )
    }
}

@available(iOS 16.2, *)
func liveActivityStateKind(_ state: ActivityState) -> LiveActivityStateKind {
    switch state {
    case .active: return .active
    case .stale: return .stale
    case .ended: return .ended
    case .dismissed: return .dismissed
    // The iOS 27 SDK adds `.pending` (requested, not yet shown); Xcode 26 jobs
    // don't know it, so match it by name and keep the switch exhaustive on both.
    default: return String(describing: state) == "pending" ? .pending : .unknown
    }
}

@available(iOS 16.2, *)
func liveActivityFailure(_ error: Error) -> LiveActivityRequestFailure {
    if let error = error as? ActivityAuthorizationError {
        switch error {
        case .visibility: return .notForeground
        case .denied: return .turnedOff
        case .globalMaximumExceeded, .targetMaximumExceeded: return .tooMany
        default: return .other("\(error) (\(error.localizedDescription))")
        }
    }
    return .other("\(error) (\(error.localizedDescription))")
}

/// Starts, adopts, updates and ends the app's one Live Activity. The
/// decisions are LiveActivityTracker's (LiveActivityPolicy.swift, tested);
/// this class talks to ActivityKit and logs.
@available(iOS 16.2, *)
final class LiveActivityController: @unchecked Sendable {
    static let shared = LiveActivityController()

    private let lock = NSLock()
    private var current: Activity<GS26LiveActivityAttributes>?
    private var tracker = LiveActivityTracker()
    private var observed: Set<String> = []

    private func note(_ line: String?, error: Bool = false) {
        guard let line = line else { return }
        if error {
            liveActivityLog.error("GS26 live activity: \(line, privacy: .public)")
        } else {
            liveActivityLog.notice("GS26 live activity: \(line, privacy: .public)")
        }
    }

    func detail() -> (LiveActivityPhase, String) {
        lock.lock()
        defer { lock.unlock() }
        return (tracker.phase, tracker.reason)
    }

    func show(_ payload: LiveStatusPayload) -> Int32 {
        lock.lock()
        defer { lock.unlock() }
        guard ActivityAuthorizationInfo().areActivitiesEnabled else {
            note(tracker.requestFailed(.turnedOff), error: true)
            return 0
        }
        let content = ActivityContent(
            state: payload.contentState,
            staleDate: Date().addingTimeInterval(max(payload.staleAfterS, 30))
        )
        // Running activities this app may update: the current one, or one
        // left over from an earlier run (they outlive the app), never one
        // the app is ending.
        let live = Activity<GS26LiveActivityAttributes>.activities.filter {
            tracker.adoptable(id: $0.id, state: liveActivityStateKind($0.activityState))
        }
        let matching = live.filter { $0.attributes.station == payload.station }
        let mine = matching.first(where: { $0.id == current?.id }) ?? matching.first
        // Another station's, or a duplicate: end it.
        let others = live.filter { $0.id != mine?.id }
        if !others.isEmpty {
            tracker.retire(ids: others.map(\.id))
            note("ending \(others.count) other activit\(others.count == 1 ? "y" : "ies")")
            Task {
                for activity in others {
                    await activity.end(nil, dismissalPolicy: .immediate)
                }
            }
        }
        if let mine = mine {
            if current?.id != mine.id {
                note("adopted running activity \(mine.id)")
            }
            current = mine
            observe(mine)
            Task { await mine.update(content) }
            note(tracker.shown())
            return 1
        }
        current = nil
        guard tracker.mayRequest(station: payload.station) else {
            // Swiped away by the user for this station: stay away.
            return 1
        }
        do {
            let activity = try Activity.request(
                attributes: GS26LiveActivityAttributes(station: payload.station),
                content: content,
                pushType: nil
            )
            current = activity
            observe(activity)
            note("started \(activity.id)")
            note(tracker.shown())
            return 1
        } catch {
            note(tracker.requestFailed(liveActivityFailure(error)), error: true)
            return 0
        }
    }

    /// Watches one activity's state so a swipe-away or iOS ending it (the
    /// 8-hour limit) is known; called with the lock held.
    private func observe(_ activity: Activity<GS26LiveActivityAttributes>) {
        guard observed.insert(activity.id).inserted else { return }
        let id = activity.id
        let station = activity.attributes.station
        let initial = liveActivityStateKind(activity.activityState)
        Task { [weak self] in
            var previous = initial
            for await state in activity.activityStateUpdates {
                let next = liveActivityStateKind(state)
                guard let self = self else { return }
                let line = self.lock.withLock {
                    self.tracker.stateChanged(id: id, station: station, from: previous, to: next)
                }
                self.note(line)
                previous = next
                if !next.isLive { break }
            }
        }
    }

    func endAll() {
        lock.lock()
        current = nil
        let activities = Activity<GS26LiveActivityAttributes>.activities
        let line = tracker.endAll(ids: activities.map(\.id))
        lock.unlock()
        note(line)
        guard !activities.isEmpty else { return }
        note("ending \(activities.count) activit\(activities.count == 1 ? "y" : "ies")")
        Task {
            for activity in activities {
                await activity.end(nil, dismissalPolicy: .immediate)
            }
        }
    }
}
#endif
