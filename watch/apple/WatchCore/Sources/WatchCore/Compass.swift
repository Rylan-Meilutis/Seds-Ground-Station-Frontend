import Foundation

/// What the watch knows about itself. Headings are degrees from TRUE north.
public struct CompassReading: Equatable {
    public var position: LatLon?
    public var trueHeading: Double?
    /// East-positive magnetic declination, when the watch reported both a
    /// true and a magnetic heading.
    public var declination: Double?

    public init(position: LatLon? = nil, trueHeading: Double? = nil, declination: Double? = nil) {
        self.position = position
        self.trueHeading = trueHeading
        self.declination = declination
    }
}

/// Everything the compass page shows for one target.
public struct TargetDisplay: Equatable, Identifiable {
    public var id: String
    public var label: String
    public var source: String
    public var distanceM: Double?
    public var distanceText: String
    /// Bearing in the selected north reference with it spelled out, e.g.
    /// `224° SW true` or `214° SW mag` (as on Wear OS).
    public var bearingText: String?
    /// North reference actually used for `bearingText` (magnetic falls back
    /// to true until the watch knows the declination).
    public var north: North
    /// Arrow angle clockwise from 12 o'clock; nil without heading, without a
    /// bearing, or when closer than `Compass.nearRadiusM`.
    public var arrowRotation: Double?
    /// "Within N m — look around" when the arrow is not trustworthy.
    public var nearText: String?
    public var stale: Bool
    public var ageMs: Int64
    public var ageText: String
    /// A saved (not live) station position (`fallback`): never stale by
    /// age; the page shows the name alone, no marker.
    public var savedPosition: Bool
    /// The station's predicted position (no signal), not a fix: drawn as a
    /// pink hollow ring, never stale by age.
    public var predicted: Bool = false
    /// True-north bearing from the watch to the target; nil without one
    /// (kept when near, unlike `arrowRotation`: the map still points there).
    public var bearingTrue: Double? = nil
    /// Age line under the bearing: `fix 12s`, or `12s since last fix` for a
    /// predicted target.
    public var ageLine: String { predicted ? "\(ageText) since last fix" : "fix \(ageText)" }
    /// The line under the distance: bearing and fix age, `152° SE true · fix 1s`
    /// (`bearing_line` vectors), the age alone without a bearing.
    public var bearingLine: String { Compass.bearingLine(bearingText: bearingText, ageLine: ageLine) }
}

/// Direction cue on the compass map, in screen degrees clockwise from the
/// top of the face (`map_cue` vectors): `arrowDeg` from the watch dot toward
/// the target, `facingDeg` the heading wedge on the watch dot.
public struct MapCue: Equatable {
    public var arrowDeg: Double?
    public var facingDeg: Double?

    public init(arrowDeg: Double?, facingDeg: Double?) {
        self.arrowDeg = arrowDeg
        self.facingDeg = facingDeg
    }
}

public enum Compass {
    /// Inside this radius GPS and compass error dominate the arrow.
    public static let nearRadiusM = 30.0
    /// The station's predicted rocket position while the rocket is silent.
    public static let predictedRocketId = "rocket_predicted"

    /// A landing target (the station's `landing_planned`, any id starting
    /// with "landing"): drawn on the map in the landing area's colours
    /// (docs/watch-companion.md "Map background"), not as a pink prediction.
    public static func isLandingTarget(_ id: String) -> Bool { id.hasPrefix("landing") }

    /// Whether the compass shows target `id` for the configured target ids:
    /// the predicted rocket position is never in settings and rides on
    /// `rocket`.
    public static func wants(_ id: String, wanted: [String]) -> Bool {
        wanted.isEmpty || wanted.contains(id) || (id == predictedRocketId && wanted.contains("rocket"))
    }

    /// Cue for a map turned `mapRotationDeg` (the negated true heading while
    /// heading-up, 0 north-up): no arrow without a bearing, no wedge without
    /// a heading.
    public static func mapCue(bearingTrue: Double?, headingTrue: Double?, mapRotationDeg: Double) -> MapCue {
        MapCue(arrowDeg: bearingTrue.map { normalizeDeg($0 + mapRotationDeg) },
               facingDeg: headingTrue.map { normalizeDeg($0 + mapRotationDeg) })
    }

    /// The screen angle (degrees clockwise from up) of a target's own arrow
    /// (the rocket's heading, true degrees) on a map turned `mapRotationDeg`;
    /// nil without a heading (the marker stays a dot). Wear OS:
    /// `Compass.markerArrowDeg`; `rocket_arrow` vectors.
    public static func markerArrowDeg(headingTrue: Double?, mapRotationDeg: Double) -> Double? {
        guard let h = headingTrue, h.isFinite else { return nil }
        return normalizeDeg(h + mapRotationDeg)
    }

    /// Length of the map arrow: up to 10 px short of the target marker
    /// (`targetPx` from the watch dot), at least 10 % and at most 20 % of the
    /// face's smaller side (`facePx`) so it always reads as an arrow.
    public static func cueLengthPx(targetPx: Double, facePx: Double) -> Double {
        min(max(targetPx - cueMarkerGapPx, cueMinFraction * facePx), cueMaxFraction * facePx)
    }

    /// Bearing and fix age on one line (`bearing_line` vectors).
    public static func bearingLine(bearingText: String?, ageLine: String) -> String {
        [bearingText, ageLine].compactMap { $0 }.joined(separator: " · ")
    }

    /// The compass hint about the heading (`heading_hint` vectors): a
    /// calibration prompt while the compass is uncalibrated; without a
    /// compass on the map "No compass · map north up" (whatever the
    /// orientation button was set to: without a heading the map is always
    /// drawn north-up), "No compass" when turned by hand, and off the map
    /// "No compass on this watch". Nil with a working compass, also before
    /// its first reading.
    public static func headingHint(onMap: Bool, compass: Bool, calibrate: Bool,
                                   orientation: MapOrientation) -> String? {
        if compass { return calibrate ? "Move your wrist in a figure-8" : nil }
        guard onMap else { return "No compass on this watch" }
        return orientation == .free ? "No compass" : "No compass · map north up"
    }

    static let cueMarkerGapPx = 10.0
    static let cueMinFraction = 0.1
    static let cueMaxFraction = 0.2

    /// Target position; demo targets sit at the watch position plus offset.
    public static func position(of target: Target, watch: LatLon?) -> LatLon? {
        guard let offset = target.demoOffset else { return LatLon(lat: target.lat, lon: target.lon).valid }
        guard let watch = watch?.valid else { return nil }
        return displaced(watch, northM: offset.northM, eastM: offset.eastM).valid
    }

    /// Point `northM`/`eastM` metres from `p` on the mean sphere.
    public static func displaced(_ p: LatLon, northM: Double, eastM: Double) -> LatLon {
        let lat = min(max(p.lat + degrees(northM / earthRadiusM), -90), 90)
        let cosLat = cos(radians(p.lat))
        let dLon = abs(cosLat) < 1e-12 ? 0 : degrees(eastM / (earthRadiusM * cosLat))
        return LatLon(lat: lat, lon: normalizeDeg(p.lon + dLon + 180) - 180)
    }

    public static func display(
        _ target: Target, settings: WatchSettings, reading: CompassReading, receivedAtMs: Int64, nowMs: Int64
    ) -> TargetDisplay {
        let metric = settings.metric
        let ageMs = target.ageMs + max(0, nowMs - receivedAtMs)
        // A prediction's age is the time since the last fix, so it never
        // goes stale by age.
        let stale = target.stale || (!target.predicted && ageMs > Int64(settings.compass.staleAfterS) * 1000)
        var distance: Double?
        var bearing: Double?
        if let watch = reading.position?.valid, let pos = position(of: target, watch: watch) {
            distance = distanceM(watch, pos)
            bearing = initialBearingDeg(watch, pos)
        }
        let near = distance.map { $0 < nearRadiusM } ?? false

        var north = North.trueNorth
        var shown = bearing
        if settings.compass.north == .magnetic, let dec = reading.declination, let b = bearing {
            north = .magnetic
            shown = trueToMagneticDeg(b, dec)
        }
        var rotation: Double?
        if !near, let b = bearing, let h = reading.trueHeading {
            rotation = arrowRotationDeg(b, h)
        }
        return TargetDisplay(
            id: target.id,
            label: target.label,
            source: target.source,
            distanceM: distance,
            distanceText: distance.map { formatDistance($0, metric: metric) } ?? "--",
            bearingText: shown.map { "\(Int($0.rounded()) % 360)° \(cardinal($0)) \(north == .magnetic ? "mag" : "true")" },
            north: north,
            arrowRotation: rotation,
            nearText: near ? "Within \(formatDistance(distance ?? 0, metric: metric)) — look around" : nil,
            stale: stale,
            ageMs: ageMs,
            ageText: formatAge(ageMs),
            savedPosition: target.fallback,
            predicted: target.predicted,
            bearingTrue: bearing
        )
    }

    /// Targets in the order chosen in settings (only those the phone sent),
    /// with `rocket_predicted` right after `rocket`.
    public static func displays(
        targets: [Target], settings: WatchSettings, reading: CompassReading, receivedAtMs: Int64, nowMs: Int64
    ) -> [TargetDisplay] {
        let wanted = settings.compass.targets.filter { $0 != predictedRocketId }
        let ordered = wanted.isEmpty ? targets : wanted.flatMap { id -> [Target] in
            var ids = [id]
            if id == "rocket" { ids.append(predictedRocketId) }
            return ids.compactMap { i in targets.first { $0.id == i } }
        }
        return ordered.map {
            display($0, settings: settings, reading: reading, receivedAtMs: receivedAtMs, nowMs: nowMs)
        }
    }
}
