import CoreLocation
import Foundation
import WatchCore

/// The watch dot and heading the map draws between samples
/// (docs/user-motion.md, WatchCore `UserMotion`): the dot glides onto each
/// new fix and dead-reckons from the watch's own speed and course; the
/// heading turns the short way round through a low-pass. `needsFrames` is
/// true only while either still moves, so a standing wearer with a steady
/// compass draws no animation frames. Held by the compass page (a reference
/// kept across its redraws); used on the main thread only.
final class MotionSmoother {
    /// A heading change under this, while settled, is sensor noise: no frames.
    static let steadyDeg = 1.0

    private var motion = UserMotion()
    private var lastPosition: LatLon?
    private var shownHeading: Double?
    private var headingTarget: Double?
    private var headingSettled = true
    private var lastFrameMs: Int64?

    /// A new position (the watch's own `fix` carries speed, course, accuracy and time; the phone's has none).
    func update(user: UserPosition?, fix: CLLocation?, nowMs: Int64) {
        guard let user else {
            lastPosition = nil
            return
        }
        guard user.position != lastPosition else { return }
        lastPosition = user.position
        let own = user.source == .watch ? fix : nil
        motion.add(MotionFix(
            lat: user.position.lat, lon: user.position.lon,
            atMs: own.map { Int64(($0.timestamp.timeIntervalSince1970 * 1000).rounded()) },
            accuracyM: own.flatMap { $0.horizontalAccuracy > 0 ? $0.horizontalAccuracy : nil },
            speedMps: own.flatMap { $0.speed >= 0 ? $0.speed : nil },
            courseDeg: own.flatMap { $0.course >= 0 ? $0.course : nil }
        ), nowMs: nowMs)
    }

    /// The compass's true heading (nil: none).
    func setHeading(_ target: Double?) {
        guard let target else {
            shownHeading = nil
            headingTarget = nil
            headingSettled = true
            return
        }
        guard let shown = shownHeading else {
            shownHeading = target
            headingTarget = target
            return
        }
        if headingSettled && abs(UserMotion.turnDeg(shown, target)) < Self.steadyDeg { return }
        headingTarget = target
        headingSettled = false
    }

    /// The dot or the heading still moves: keep drawing frames.
    func needsFrames(nowMs: Int64) -> Bool {
        !headingSettled || (motion.position(at: nowMs)?.moving ?? false)
    }

    /// One frame: the dot (`user`'s own position until the first fix) and the heading to draw.
    func frame(nowMs: Int64, user: UserPosition?) -> (user: LatLon?, heading: Double?) {
        let dt = lastFrameMs.map { Double(nowMs - $0) } ?? 16
        lastFrameMs = nowMs
        if !headingSettled, let target = headingTarget {
            let step = UserMotion.headingStep(shownHeading, toward: target, dtMs: min(max(dt, 0), 100))
            shownHeading = step.deg
            headingSettled = step.settled
        }
        guard let user else { return (nil, shownHeading) }
        let p = motion.position(at: nowMs).map { LatLon(lat: $0.lat, lon: $0.lon) }
        return (p ?? user.position, shownHeading)
    }
}
