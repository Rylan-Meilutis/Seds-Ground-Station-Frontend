import Foundation

#if canImport(ActivityKit)
import ActivityKit
#endif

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

/// Starts the activity or updates the running one. 1 when shown, 0 when
/// the system did not take it (not allowed, or started from the background:
/// the app tries again), -1 for unreadable JSON.
@_cdecl("gs26_live_activity_update")
public func gs26LiveActivityUpdate(_ json: UnsafePointer<CChar>?) -> Int32 {
    guard let json = json,
          let data = String(cString: json).data(using: .utf8),
          let payload = try? JSONDecoder().decode(LiveStatusPayload.self, from: data)
    else {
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
final class LiveActivityController: @unchecked Sendable {
    static let shared = LiveActivityController()

    private let lock = NSLock()
    private var current: Activity<GS26LiveActivityAttributes>?

    private func isLive(_ activity: Activity<GS26LiveActivityAttributes>) -> Bool {
        activity.activityState == .active || activity.activityState == .stale
    }

    func show(_ payload: LiveStatusPayload) -> Int32 {
        guard ActivityAuthorizationInfo().areActivitiesEnabled else { return 0 }
        let content = ActivityContent(
            state: payload.contentState,
            staleDate: Date().addingTimeInterval(max(payload.staleAfterS, 30))
        )
        lock.lock()
        defer { lock.unlock() }
        if let running = current ?? Activity<GS26LiveActivityAttributes>.activities.first(where: { self.isLive($0) }),
           isLive(running) {
            if running.attributes.station == payload.station {
                current = running
                Task { await running.update(content) }
                return 1
            }
            // Another station: a new activity.
            Task { await running.end(nil, dismissalPolicy: .immediate) }
        }
        current = nil
        do {
            current = try Activity.request(
                attributes: GS26LiveActivityAttributes(station: payload.station),
                content: content,
                pushType: nil
            )
            return 1
        } catch {
            return 0
        }
    }

    func endAll() {
        lock.lock()
        current = nil
        lock.unlock()
        let activities = Activity<GS26LiveActivityAttributes>.activities
        guard !activities.isEmpty else { return }
        Task {
            for activity in activities {
                await activity.end(nil, dismissalPolicy: .immediate)
            }
        }
    }
}
#endif
