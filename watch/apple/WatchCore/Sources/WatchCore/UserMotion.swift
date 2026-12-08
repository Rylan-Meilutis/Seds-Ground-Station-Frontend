import Foundation

/// A location sample: position and, when the OS gives them, the fix time (ms,
/// same clock as `now`), accuracy radius (m), speed (m/s) and course (degrees
/// true). docs/user-motion.md, `user_motion` vectors; the web map
/// (static/ground_map/15_user_motion.js) and Wear core `UserMotion` do the same.
public struct MotionFix: Equatable {
    public var lat: Double
    public var lon: Double
    public var atMs: Int64?
    public var accuracyM: Double?
    public var speedMps: Double?
    public var courseDeg: Double?

    public init(lat: Double, lon: Double, atMs: Int64? = nil, accuracyM: Double? = nil, speedMps: Double? = nil,
                courseDeg: Double? = nil) {
        self.lat = lat
        self.lon = lon
        self.atMs = atMs
        self.accuracyM = accuracyM
        self.speedMps = speedMps
        self.courseDeg = courseDeg
    }
}

/// The viewer drawn at a time; `moving`: the dot still changes, keep drawing frames.
public struct MotionPoint: Equatable {
    public var lat: Double
    public var lon: Double
    public var moving: Bool
}

/// The watch dot between fixes: dead reckoning along the last fix's course
/// at its speed for at most `horizonMs` and never past its accuracy radius,
/// and a new fix faded in (smoothstep, about one fix interval) instead of a
/// jump. The same fix again changes nothing, so a standing wearer draws no frames.
public struct UserMotion {
    public enum Added: String { case snap, blend, same }

    public static let horizonMs = 2000.0
    public static let blendMinMs = 250.0
    public static let blendMaxMs = 1200.0
    public static let minSpeedMps = 0.4
    public static let snapM = 120.0
    public static let stillM = 0.02
    public static let headingTauMs = 90.0
    public static let headingSettleDeg = 0.15
    private static let mPerDegLat = 111_320.0

    private struct Fix: Equatable {
        var lat: Double
        var lon: Double
        var atMs: Int64
        var accuracyM: Double?
        var vNorth: Double
        var vEast: Double
    }

    private struct Blend {
        var north: Double
        var east: Double
        var startMs: Int64
        var durMs: Double
    }

    private var fix: Fix?
    private var blend: Blend?
    private var intervalMs = 1000.0
    private var lastFixAtMs: Int64?

    public init() {}

    /// Takes `sample` arriving at `nowMs`; nil when it is no position.
    @discardableResult
    public mutating func add(_ sample: MotionFix, nowMs: Int64) -> Added? {
        guard let next = Self.normalize(sample, nowMs: nowMs) else { return nil }
        if let prev = fix, prev.lat == next.lat, prev.lon == next.lon, prev.vNorth == next.vNorth,
           prev.vEast == next.vEast {
            return .same
        }
        let drawn = position(at: nowMs)
        if let last = lastFixAtMs {
            let gap = Double(nowMs - last)
            if gap > 0, gap < 10_000 { intervalMs = intervalMs * 0.6 + gap * 0.4 }
        }
        lastFixAtMs = nowMs
        fix = next
        guard let drawn else {
            blend = nil
            return .snap
        }
        let start = Self.track(next, at: nowMs)
        let d = Self.offsetM(fromLat: start.lat, fromLon: start.lon, toLat: drawn.lat, toLon: drawn.lon)
        if hypot(d.north, d.east) >= Self.snapM {
            blend = nil
            return .snap
        }
        blend = Blend(north: d.north, east: d.east, startMs: nowMs,
                      durMs: min(max(intervalMs, Self.blendMinMs), Self.blendMaxMs))
        return .blend
    }

    /// Where the dot is at `tMs`; nil before the first fix.
    public func position(at tMs: Int64) -> MotionPoint? {
        guard let f = fix else { return nil }
        let base = Self.track(f, at: tMs)
        var p = MotionPoint(lat: base.lat, lon: base.lon, moving: base.extrapolating)
        if let b = blend {
            let u = min(max(Double(tMs - b.startMs) / b.durMs, 0), 1)
            let k = 1 - u * u * (3 - 2 * u)
            if hypot(b.north, b.east) * k >= Self.stillM {
                let m = Self.moveM(lat: base.lat, lon: base.lon, north: b.north * k, east: b.east * k)
                p = MotionPoint(lat: m.lat, lon: m.lon, moving: true)
            }
        }
        return p
    }

    private static func normalize(_ s: MotionFix, nowMs: Int64) -> Fix? {
        guard s.lat.isFinite, s.lon.isFinite, abs(s.lat) <= 90, abs(s.lon) <= 180 else { return nil }
        if abs(s.lat) < 1e-6 && abs(s.lon) < 1e-6 { return nil }
        var vNorth = 0.0, vEast = 0.0
        if let speed = s.speedMps, speed.isFinite, speed >= minSpeedMps, let course = s.courseDeg, course.isFinite,
           course >= 0 {
            let r = course * Double.pi / 180
            vNorth = speed * cos(r)
            vEast = speed * sin(r)
        }
        let accuracy = s.accuracyM.flatMap { $0.isFinite && $0 > 0 ? $0 : nil }
        return Fix(lat: s.lat, lon: s.lon, atMs: min(s.atMs ?? nowMs, nowMs), accuracyM: accuracy,
                   vNorth: vNorth, vEast: vEast)
    }

    private static func track(_ f: Fix, at tMs: Int64) -> (lat: Double, lon: Double, extrapolating: Bool) {
        let speed = hypot(f.vNorth, f.vEast)
        guard speed > 0 else { return (f.lat, f.lon, false) }
        let dt = min(max(Double(tMs - f.atMs), 0), horizonMs)
        var reach = speed * dt / 1000
        let cap = f.accuracyM ?? .infinity
        let capped = reach >= cap
        if capped { reach = cap }
        let p = moveM(lat: f.lat, lon: f.lon, north: f.vNorth / speed * reach, east: f.vEast / speed * reach)
        return (p.lat, p.lon, !capped && Double(tMs - f.atMs) < horizonMs)
    }

    private static func offsetM(fromLat: Double, fromLon: Double, toLat: Double, toLon: Double)
        -> (north: Double, east: Double) {
        var dLon = toLon - fromLon
        if dLon > 180 { dLon -= 360 }
        if dLon < -180 { dLon += 360 }
        return ((toLat - fromLat) * mPerDegLat, dLon * mPerDegLat * cos(fromLat * Double.pi / 180))
    }

    private static func moveM(lat: Double, lon: Double, north: Double, east: Double) -> (lat: Double, lon: Double) {
        let nLat = min(max(lat + north / mPerDegLat, -90), 90)
        var nLon = lon + east / (mPerDegLat * max(1e-6, cos(lat * Double.pi / 180)))
        if nLon > 180 { nLon -= 360 }
        if nLon < -180 { nLon += 360 }
        return (nLat, nLon)
    }

    /// The shortest signed turn from `a` to `b`, degrees in (-180, 180].
    public static func turnDeg(_ a: Double, _ b: Double) -> Double {
        let d = ((b - a).truncatingRemainder(dividingBy: 360) + 540).truncatingRemainder(dividingBy: 360) - 180
        return d == -180 ? 180 : d
    }

    /// One frame of the heading low-pass: `current` turns toward `target`
    /// over `dtMs` the short way round, never past it; settled: no more frames.
    public static func headingStep(_ current: Double?, toward target: Double, dtMs: Double,
                                   tauMs: Double = headingTauMs) -> (deg: Double, settled: Bool) {
        let t = (target.truncatingRemainder(dividingBy: 360) + 360).truncatingRemainder(dividingBy: 360)
        guard t.isFinite else { return (current ?? 0, true) }
        guard let current, current.isFinite else { return (t, true) }
        let diff = turnDeg(current, t)
        if abs(diff) < headingSettleDeg { return (t, true) }
        let alpha = 1 - exp(-max(0, dtMs) / max(1, tauMs))
        let next = ((current + diff * alpha).truncatingRemainder(dividingBy: 360) + 360)
            .truncatingRemainder(dividingBy: 360)
        if abs(turnDeg(next, t)) < headingSettleDeg { return (t, true) }
        return (next, false)
    }
}
