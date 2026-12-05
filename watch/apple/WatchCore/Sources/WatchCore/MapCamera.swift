import Foundation

// Compass map camera (docs/watch-companion.md "Map background"): pan,
// rotate and zoom on the watch, with the station map's follow and
// orientation controls. Checked against the `map_view` vectors in
// watch/test-vectors.json, like the Kotlin core.

/// How the compass map turns, like the station map's orientation control:
/// north-up, heading-up (the watch's compass heading at the top) or free
/// (turned by hand).
public enum MapOrientation: String, Equatable {
    case north, heading, free
}

/// Where the watch dot comes from: the watch's own GPS, or the phone's
/// relayed fix while the watch has none (labelled on the map).
public enum PositionSource: String, Equatable {
    case watch, phone
}

public struct UserPosition: Equatable {
    public var position: LatLon
    public var source: PositionSource
    /// Age of a phone fix (ms), 0 for the watch's own.
    public var ageMs: Int64

    public init(position: LatLon, source: PositionSource, ageMs: Int64 = 0) {
        self.position = position
        self.source = source
        self.ageMs = ageMs
    }
}

/// The compass map's camera state. `follow` keeps the watch in the middle;
/// panning stops it, the locate button starts it again. `heldRotationDeg`
/// is the rotation while free, and the rotation kept while heading-up
/// without follow (panned away). `zoomOffset` is zoom levels from the
/// zoom fitted to the target (the crown changes it).
///
/// What a tap on the map's orientation button did.
public enum OrientationTap: String, Equatable {
    /// The map turns with the watch's heading (and follows the watch).
    case headingUp = "heading_up"
    /// Back to north-up (from heading-up or a turn by hand).
    case northUp = "north_up"
    /// Nothing to switch to: no heading. The page says "No compass" for a
    /// moment; dragging the button around still turns the map by hand.
    case noCompass = "no_compass"
}

/// The orientation button's look.
public enum OrientationButton: String, Equatable {
    /// Heading-up in effect: blue ring.
    case headingUp = "heading_up"
    /// North-up, heading-up available.
    case northUp = "north_up"
    /// Turned by hand: the needle shows north; a tap resets to north-up.
    case turned
    /// North-up without a heading: dimmed, struck through, "No compass".
    case noCompass = "no_compass"

    /// Spoken label and the short notice after a tap without a compass.
    public var label: String {
        switch self {
        case .headingUp: return "Heading up. Tap for north up"
        case .northUp: return "North up. Tap for heading up"
        case .turned: return "Map turned by hand. Tap for north up"
        case .noCompass: return "No compass. North up; drag the button around to turn the map"
        }
    }

    /// The notice shown for a moment after a tap that could not switch.
    public static let noCompassNotice = "No compass · drag to turn"
}

/// Gestures as on the phone's maps (docs/backend-contract.md §12): panning
/// and turning by hand stop following; zooming keeps it (about the watch,
/// which stays in the middle); switching orientation with the button keeps
/// it. A one-finger drag pans directly and an edge swipe changes page
/// (`MapDrag`); a double tap zooms in at the finger (`moveAbout`).
public struct MapCamera: Equatable {
    public var follow: Bool
    public var orientation: MapOrientation
    /// Centre while not following.
    public var center: LatLon?
    public var heldRotationDeg: Double
    public var zoomOffset: Double

    /// A double tap zooms in this many levels at the tapped point.
    public static let doubleTapLevels = 1.0

    public init(follow: Bool = true, orientation: MapOrientation = .heading, center: LatLon? = nil,
                heldRotationDeg: Double = 0, zoomOffset: Double = 0) {
        self.follow = follow
        self.orientation = orientation
        self.center = center
        self.heldRotationDeg = heldRotationDeg
        self.zoomOffset = zoomOffset
    }

    /// Rotation drawn, degrees clockwise: 0 north-up, the held angle while
    /// free, the negated true heading while heading-up and following, the
    /// held angle while heading-up and panned away. Heading-up without a
    /// heading (no compass, an uncalibrated one, no reading yet) is drawn
    /// north-up; it turns again when a heading arrives.
    public func rotationDeg(headingTrue: Double?) -> Double {
        switch orientation {
        case .north: return 0
        case .free: return normalizeDeg(heldRotationDeg)
        case .heading:
            guard let headingTrue else { return 0 }
            return follow ? normalizeDeg(-headingTrue) : normalizeDeg(heldRotationDeg)
        }
    }

    /// Heading-up is in effect (what the orientation button shows): chosen,
    /// and a heading to turn by. Otherwise the button shows north-up.
    public func headingUp(headingTrue: Double?) -> Bool {
        orientation == .heading && headingTrue != nil
    }

    /// The compass page draws the map when the map background is on, it
    /// has a centre, and some tiles are cached or the watch has no working
    /// compass (`compass` false: none, or uncalibrated). Without one the
    /// plain arrow cannot point, while the north-up map still shows the
    /// watch, the targets and the arrow toward the selected one.
    public static func showsMap(enabled: Bool, hasCenter: Bool, tilesCached: Bool, compass: Bool) -> Bool {
        enabled && hasCenter && (tilesCached || !compass)
    }

    /// The view's centre: `user` (the watch, or the target before a fix)
    /// while following, else where the map was panned to.
    public func viewCenter(user: LatLon?) -> LatLon? {
        follow ? user : (center ?? user)
    }

    /// Zoom drawn: the fitted zoom plus the crown's offset, within `range`.
    public func viewZoom(fit: Double, range: ClosedRange<Double>) -> Double {
        min(max(fit + zoomOffset, range.lowerBound), range.upperBound)
    }

    /// A drag of (dx, dy) px from the view centre `from` at `zoom`: the map
    /// moves with the finger and stops following (heading-up keeps the
    /// rotation it had).
    public mutating func pan(dx: Double, dy: Double, from: LatLon, zoom: Double, headingTrue: Double?) {
        let rotation = rotationDeg(headingTrue: headingTrue)
        if follow {
            heldRotationDeg = rotation
            follow = false
        }
        center = MapTiles.panned(centerLat: from.lat, centerLon: from.lon, zoom: zoom, rotationDeg: rotation,
                                 dx: dx, dy: dy)
    }

    /// Stops following where the view is now: the centre stays at `from`
    /// (the view centre) and heading-up keeps the rotation it had, as a pan
    /// does.
    public mutating func stopFollowing(from: LatLon, headingTrue: Double?) {
        guard follow else { return }
        heldRotationDeg = rotationDeg(headingTrue: headingTrue)
        follow = false
        center = from
    }

    /// Turns the map by `deg` (clockwise, as the finger turned) about the
    /// view centre `from`: free, and it stops following, as on the phone's
    /// map.
    public mutating func rotate(byDeg deg: Double, headingTrue: Double?, from: LatLon) {
        stopFollowing(from: from, headingTrue: headingTrue)
        heldRotationDeg = normalizeDeg(rotationDeg(headingTrue: headingTrue) + deg)
        orientation = .free
    }

    /// A zoom by `levels` and a turn by `deg` about a point, as a double tap
    /// (or, on Wear OS, a pinch or a twist): the ground under `from` (px
    /// from the view centre) ends up under `to`. `center` is the view centre
    /// now, `fit` and `range` the zoom's. A turn, or `release` (two fingers
    /// sliding), stops following; while still following only the zoom
    /// applies, about the watch in the middle, as the phone's map does. The
    /// zoom stays within `range` (`clampedOffset`); the anchor uses the zoom
    /// actually drawn.
    public mutating func moveAbout(levels: Double, deg: Double, from: (x: Double, y: Double),
                                   to: (x: Double, y: Double), center: LatLon, fit: Double,
                                   range: ClosedRange<Double>, headingTrue: Double?, release: Bool = false) {
        let zoomBefore = viewZoom(fit: fit, range: range)
        let rotationBefore = rotationDeg(headingTrue: headingTrue)
        if release { stopFollowing(from: center, headingTrue: headingTrue) }
        if deg != 0 { rotate(byDeg: deg, headingTrue: headingTrue, from: center) }
        if levels != 0 { zoomOffset = Self.clampedOffset(zoomOffset + levels, fit: fit, range: range) }
        guard !follow else { return }
        let ground = MapTiles.unproject(x: from.x, y: from.y, centerLat: center.lat, centerLon: center.lon,
                                        zoom: zoomBefore, rotationDeg: rotationBefore)
        self.center = MapTiles.unproject(x: -to.x, y: -to.y, centerLat: ground.lat, centerLon: ground.lon,
                                         zoom: viewZoom(fit: fit, range: range),
                                         rotationDeg: rotationDeg(headingTrue: headingTrue))
    }

    /// The orientation button: north-up to heading-up (with a compass; it
    /// follows the watch again), heading-up or free to north-up. Switching
    /// orientation is not a turn by hand: a tap keeps following. Without a
    /// heading (no compass, as in the simulator) heading-up cannot be
    /// chosen: the tap answers `noCompass` (the page shows "No compass" for
    /// a moment), and a map turned by hand still resets to north. Returns
    /// what the tap did (`orientation_tap` vectors).
    @discardableResult
    public mutating func tapOrientation(headingAvailable: Bool) -> OrientationTap {
        switch orientation {
        case .north:
            guard headingAvailable else { return .noCompass }
            orientation = .heading
            follow = true
            center = nil
            return .headingUp
        case .heading:
            orientation = .north
            // Heading-up without a heading was drawn north-up already.
            return headingAvailable ? .northUp : .noCompass
        case .free:
            orientation = .north
            return .northUp
        }
    }

    /// What the orientation button shows.
    public func orientationButton(headingAvailable: Bool) -> OrientationButton {
        switch orientation {
        case .free: return .turned
        case .heading where headingAvailable: return .headingUp
        default: return headingAvailable ? .northUp : .noCompass
        }
    }

    /// The locate button: back to the watch and following; while already
    /// following, back to the fitted zoom.
    public mutating func tapLocate() {
        if follow {
            zoomOffset = 0
        } else {
            follow = true
            center = nil
        }
    }

    /// Another target: back to its fitted zoom.
    public mutating func targetChanged() {
        zoomOffset = 0
    }

    /// Crown/rotary offset kept so the view zoom stays within `range`.
    public static func clampedOffset(_ offset: Double, fit: Double, range: ClosedRange<Double>) -> Double {
        min(max(offset, range.lowerBound - fit), range.upperBound - fit)
    }

    /// The Apple Watch crown's range: whole zoom levels from the fitted zoom
    /// (one detent each), exactly as far as the zoom still changes. The last
    /// detent at each end lands on the range's bound (`viewZoom` clamps a
    /// part level), so every detent changes the zoom and the crown stops
    /// where the zoom stops: no dead travel at either end. 0 (the fitted
    /// zoom) is a detent whenever the fitted zoom lies within `range`.
    public static func crownRange(fit: Double, range: ClosedRange<Double>) -> ClosedRange<Double> {
        let lo = (range.lowerBound - fit + crownSlack).rounded(.down)
        let hi = (range.upperBound - fit - crownSlack).rounded(.up)
        return lo...max(lo, hi)
    }

    /// Zoom levels closer to a bound than this count as on it, so float
    /// noise in the fitted zoom cannot add an end detent that moves nothing.
    public static let crownSlack = 1e-6

    /// A crown value as the zoom offset it stands for: a whole detent
    /// within `crownRange`.
    public static func crownOffset(_ value: Double, fit: Double, range: ClosedRange<Double>) -> Double {
        let crown = crownRange(fit: fit, range: range)
        return min(max(value.rounded(), crown.lowerBound), crown.upperBound)
    }
}

/// What a one-finger drag on the Apple Watch map does, decided where it
/// starts: anywhere but the outer `pageEdge` points it pans the map (and
/// leaves follow mode); from the left or right edge it is a page swipe,
/// like the system pager's, so the map page is left without a pan button.
/// The map's own drag takes every touch inside the map, so the page
/// change is made by the page itself (`route`, as soon as the edge drag
/// has gone `pageSwipeMin` sideways).
public enum MapDrag: Equatable {
    case pan
    /// Started at the left edge: a swipe right goes to the previous page.
    case leftEdge
    /// Started at the right edge: a swipe left goes to the next page.
    case rightEdge

    /// Width of the edge strips that page instead of panning.
    public static let pageEdge = 20.0
    /// A page swipe must travel this far, mostly sideways.
    public static let pageSwipeMin = 24.0
    /// A drag shorter than this is a tap (next target).
    public static let minimumDistance = 4.0

    public static func kind(startX: Double, width: Double) -> MapDrag {
        if startX <= pageEdge { return .leftEdge }
        if startX >= width - pageEdge { return .rightEdge }
        return .pan
    }

    /// The page change an edge drag asks for when it ends: -1 (previous),
    /// +1 (next) or nil (too short, too vertical, the wrong way, or a pan).
    public func pageStep(dx: Double, dy: Double) -> Int? {
        guard abs(dx) >= Self.pageSwipeMin, abs(dx) > abs(dy) else { return nil }
        switch self {
        case .pan: return nil
        case .leftEdge: return dx > 0 ? -1 : nil
        case .rightEdge: return dx < 0 ? 1 : nil
        }
    }

    /// The page `step` pages away from `current` in `order`, nil past
    /// either end (the pager does not wrap) or when `current` is not there.
    public static func page(_ order: [String], from current: String, step: Int) -> String? {
        guard let i = order.firstIndex(of: current) else { return nil }
        let j = i + step
        guard j >= 0, j < order.count, j != i else { return nil }
        return order[j]
    }

    /// Where a one-finger drag goes so far, from where it started
    /// (`startX` of `width`) and how far it moved (`dx`, `dy`): `.map` for a
    /// drag that started in the map's interior (it pans the map, or turns
    /// it on the orientation button), `.page(-1 / +1)` for an edge drag
    /// that has gone far enough sideways the right way (the page changes
    /// once, as soon as it does), else `.nothing` (an edge drag that does not
    /// page, yet or at all: it never moves the map).
    public static func route(startX: Double, width: Double, dx: Double, dy: Double) -> MapDragRoute {
        let kind = kind(startX: startX, width: width)
        if kind == .pan { return .map }
        guard let step = kind.pageStep(dx: dx, dy: dy) else { return .nothing }
        return .page(step)
    }
}

/// What a drag on the map does (`MapDrag.route`).
public enum MapDragRoute: Equatable {
    /// Pan (or turn) the map.
    case map
    /// Change page: -1 previous, +1 next.
    case page(Int)
    /// Nothing (an edge drag that does not page; vectors: "none").
    case nothing
}

/// The Digital Crown (Wear OS: rotary input) on the map page changes page:
/// turns add up and every `threshold` (one crown detent on the Apple Watch,
/// `ROTARY_PAGE_PX` on Wear OS) is one page, forward for a turn up. A turn
/// the other way starts over, so a small wobble never pages, and the sum
/// starts over after each page. The map's zoom is not on the crown (double
/// tap zooms in, the locate button returns to the fitted zoom).
public struct CrownPager: Equatable {
    /// One detent of `digitalCrownRotation(by: 1)`.
    public static let appleDetent = 1.0

    public let threshold: Double
    public private(set) var accumulated = 0.0

    public init(threshold: Double = CrownPager.appleDetent) {
        self.threshold = threshold
    }

    /// Adds a turn of `delta`: +1 (next page), -1 (previous) or 0.
    public mutating func turn(_ delta: Double) -> Int {
        guard delta.isFinite, delta != 0 else { return 0 }
        if accumulated != 0 && (accumulated > 0) != (delta > 0) { accumulated = 0 }
        accumulated += delta
        if accumulated >= threshold - 1e-9 {
            accumulated = 0
            return 1
        }
        if accumulated <= -threshold + 1e-9 {
            accumulated = 0
            return -1
        }
        return 0
    }

    public mutating func reset() { accumulated = 0 }
}

extension MapTiles {
    /// Screen offset (px, x right, y down) of a point from the view centre
    /// on a map turned `rotationDeg` clockwise.
    public static func screenOffset(lat: Double, lon: Double, centerLat: Double, centerLon: Double, zoom: Double,
                                    rotationDeg: Double) -> (x: Double, y: Double) {
        let d = project(lat: lat, lon: lon, centerLat: centerLat, centerLon: centerLon, zoom: zoom)
        let r = radians(rotationDeg)
        return (d.dx * cos(r) - d.dy * sin(r), d.dx * sin(r) + d.dy * cos(r))
    }

    /// The point at screen offset (x, y) from the view centre: the inverse
    /// of `screenOffset` (lat within the Mercator range, lon in [-180, 180)).
    public static func unproject(x: Double, y: Double, centerLat: Double, centerLon: Double, zoom: Double,
                                 rotationDeg: Double) -> LatLon {
        let r = radians(rotationDeg)
        let dx = x * cos(r) + y * sin(r)
        let dy = -x * sin(r) + y * cos(r)
        let c = tileXY(lat: centerLat, lon: centerLon, z: 0)
        let scale = tilePx * pow(2.0, zoom)
        let u = c.x + dx / scale
        let v = min(max(c.y + dy / scale, 0), 1)
        let lat = degrees(atan(sinh(Double.pi * (1 - 2 * v))))
        let lon = normalizeDeg(u * 360 - 180 + 180) - 180
        return LatLon(lat: lat, lon: lon)
    }

    /// The centre after dragging the finger (dx, dy) px: the map moves with it.
    public static func panned(centerLat: Double, centerLon: Double, zoom: Double, rotationDeg: Double,
                              dx: Double, dy: Double) -> LatLon {
        unproject(x: -dx, y: -dy, centerLat: centerLat, centerLon: centerLon, zoom: zoom, rotationDeg: rotationDeg)
    }

    /// Angle of a screen offset, degrees clockwise from the top, 0 for none.
    public static func screenAngleDeg(dx: Double, dy: Double) -> Double {
        normalizeDeg(degrees(atan2(dx, -dy)))
    }

    /// Two-finger twist: how far the line between the fingers turned from
    /// (a1, a2) to (b1, b2), clockwise positive, the short way round. Added
    /// to the map rotation, the map turns with the fingers.
    public static func twistDeg(a1: (x: Double, y: Double), a2: (x: Double, y: Double),
                                b1: (x: Double, y: Double), b2: (x: Double, y: Double)) -> Double {
        signedDeltaDeg(from: screenAngleDeg(dx: a2.x - a1.x, dy: a2.y - a1.y),
                       to: screenAngleDeg(dx: b2.x - b1.x, dy: b2.y - b1.y))
    }

    /// One finger on the rotate control: how far it turned around `pivot`.
    public static func turnDeg(pivot: (x: Double, y: Double), from: (x: Double, y: Double),
                               to: (x: Double, y: Double)) -> Double {
        signedDeltaDeg(from: screenAngleDeg(dx: from.x - pivot.x, dy: from.y - pivot.y),
                       to: screenAngleDeg(dx: to.x - pivot.x, dy: to.y - pivot.y))
    }

    /// Crown/rotary zoom range for the cached tile levels: half a level
    /// below the lowest (still drawn from it) to two above the highest
    /// (cut from ancestors), within 1–20; 10–17 with nothing cached.
    public static func viewZoomRange<S: Sequence>(keys: S) -> ClosedRange<Double> where S.Element == String {
        var lo: Int?
        var hi: Int?
        for key in keys {
            guard let z = TileId.parse(key)?.z else { continue }
            lo = min(lo ?? z, z)
            hi = max(hi ?? z, z)
        }
        guard let lo, let hi else { return minViewZoom...maxViewZoom }
        return max(Double(lo) - 0.5, 1)...min(Double(hi) + 2, 20)
    }
}

extension Compass {
    /// Oldest phone fix the map still uses while the watch has none.
    public static let phoneFixMaxAgeMs: Int64 = 120_000

    /// The watch's own fix, else the phone's relayed one while it is at
    /// most `phoneFixMaxAgeMs` old (`received` when the snapshot arrived).
    public static func userPosition(watch: LatLon?, phoneFix: PhoneFix?, receivedAtMs: Int64,
                                    nowMs: Int64) -> UserPosition? {
        if let watch { return UserPosition(position: watch, source: .watch) }
        guard let fix = phoneFix else { return nil }
        let position = LatLon(lat: fix.lat, lon: fix.lon)
        let age = max(0, fix.ageMs) + max(0, nowMs - receivedAtMs)
        guard position.isValid, age <= phoneFixMaxAgeMs else { return nil }
        return UserPosition(position: position, source: .phone, ageMs: age)
    }
}
