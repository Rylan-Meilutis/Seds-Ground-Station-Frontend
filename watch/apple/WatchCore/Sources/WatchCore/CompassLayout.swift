import Foundation

// Layout of the compass page's text around the map controls
// (docs/watch-companion.md "Compass"). Pure geometry, the same rules as the
// Wear OS core `CompassLayout.kt` and the `compass_layout` vectors.
//
// The map's two round buttons sit on the right, stacked about the watch
// dot's height: the orientation button (with the north needle) above the
// locate button. No text may cross the band they occupy: the text goes into
// a top band (the banner, the target name, the small subtitle line under
// it and one status line) and a bottom band (one hint,
// the distance and the bearing line), each line one line high and as wide
// as the screen shape allows at its height. Lines that do not fit are
// dropped, least important first, so text never runs into a button.

/// An axis-aligned rectangle in points (dp on Wear OS), origin top left.
public struct LayoutRect: Equatable {
    public var x: Double
    public var y: Double
    public var width: Double
    public var height: Double

    public init(x: Double, y: Double, width: Double, height: Double) {
        self.x = x
        self.y = y
        self.width = width
        self.height = height
    }

    public var maxX: Double { x + width }
    public var maxY: Double { y + height }
    public var midX: Double { x + width / 2 }
    public var midY: Double { y + height / 2 }

    public func intersects(_ other: LayoutRect) -> Bool {
        x < other.maxX && other.x < maxX && y < other.maxY && other.y < maxY
    }
}

/// One line of compass text.
public enum CompassLine: String, CaseIterable {
    /// The link banner ("Phone reachable · no update for 6m 36s").
    case banner
    /// The target name (tap for the next target).
    case title
    /// A small line under the name: the distance to the target, only when
    /// the big distance line below found no room (`subtitleText`); else
    /// nothing is drawn there.
    case subtitle
    /// One short line: stale, predicted, and the small no-tiles /
    /// no-compass icons.
    case status
    /// One hint that needs the user (phone GPS, waiting for GPS, look
    /// around, calibrate).
    case hint
    case distance
    /// Bearing and fix age.
    case bearing

    /// Lower keeps its place longer when a band is too small.
    public var priority: Int {
        switch self {
        case .distance: return 0
        case .title: return 1
        case .banner: return 2
        case .bearing: return 3
        case .subtitle: return 4
        case .status: return 5
        case .hint: return 6
        }
    }

    /// Which band the line goes in.
    public var top: Bool { self == .banner || self == .title || self == .subtitle || self == .status }
}

/// Small icons on the status line instead of text lines.
public enum CompassIcon: String, CaseIterable {
    /// No map imagery at the view (none yet, none from the station, not here).
    case noTiles
    /// No compass: the map stays north up.
    case noCompass
}

/// The screen the page is drawn on.
public struct CompassScreen: Equatable {
    public var width: Double
    public var height: Double
    /// Round face (Wear OS); otherwise a rounded rectangle (Apple Watch).
    public var round: Bool
    /// Space taken at the top (the time) and the bottom (the page dots).
    public var safeTop: Double
    public var safeBottom: Double
    /// The watch dot and the buttons sit at the middle of the screen
    /// (Wear OS) rather than of the safe area (Apple Watch).
    public var dotAtScreenCentre: Bool

    public init(width: Double, height: Double, round: Bool, safeTop: Double, safeBottom: Double,
                dotAtScreenCentre: Bool = false) {
        self.width = width
        self.height = height
        self.round = round
        self.safeTop = safeTop
        self.safeBottom = safeBottom
        self.dotAtScreenCentre = dotAtScreenCentre
    }

    /// Height of the watch dot and the middle of the buttons.
    public var dotY: Double {
        dotAtScreenCentre ? height / 2 : height / 2 + (safeTop - safeBottom) / 2
    }

    /// Corner radius of the Apple Watch display, as a share of its width.
    static let cornerShare = 0.22

    /// How far in from each side the shape is over the rows `y0...y1`.
    public func sideInset(_ y0: Double, _ y1: Double) -> Double {
        if round {
            let r = min(width, height) / 2
            let cy = height / 2
            let dy = max(abs(y0 - cy), abs(y1 - cy))
            guard dy < r else { return width / 2 }
            return width / 2 - (r * r - dy * dy).squareRoot()
        }
        let r = width * Self.cornerShare
        let dy = max(r - y0, y1 - (height - r), 0)
        guard dy > 0 else { return 0 }
        return r - (max(r * r - dy * dy, 0)).squareRoot()
    }

    /// The map draws edge to edge: the whole screen, under the time and the
    /// page dots (only the text and the buttons keep clear of them).
    public var mapRect: LayoutRect { LayoutRect(x: 0, y: 0, width: width, height: height) }

    /// The rectangle lies inside the screen shape.
    public func contains(_ rect: LayoutRect) -> Bool {
        guard rect.x >= 0, rect.y >= 0, rect.maxX <= width + 1e-9, rect.maxY <= height + 1e-9 else { return false }
        let inset = sideInset(rect.y, rect.maxY)
        return rect.x >= inset - 1e-9 && rect.maxX <= width - inset + 1e-9
    }
}

/// The map buttons: size and spacing (the views use the same numbers).
public struct CompassControls: Equatable {
    public var size: Double
    /// Centre-to-centre distance of the pan and locate buttons.
    public var step: Double
    public var leftMargin: Double
    public var rightMargin: Double

    public init(size: Double = 28, step: Double = 34, leftMargin: Double = 6, rightMargin: Double = 6) {
        self.size = size
        self.step = step
        self.leftMargin = leftMargin
        self.rightMargin = rightMargin
    }
}

public struct CompassLayout: Equatable {
    /// Orientation (with the needle) above locate, both on the right.
    public var buttons: [LayoutRect]
    /// The band of the buttons and the watch dot: no text in it.
    public var controlZone: LayoutRect
    /// The lines shown, in drawing order, with their rectangles.
    public var lines: [(line: CompassLine, rect: LayoutRect)]
    /// Lines left out for lack of room.
    public var dropped: [CompassLine]

    public static func == (a: CompassLayout, b: CompassLayout) -> Bool {
        a.buttons == b.buttons && a.controlZone == b.controlZone && a.dropped == b.dropped
            && a.lines.map(\.line) == b.lines.map(\.line) && a.lines.map(\.rect) == b.lines.map(\.rect)
    }

    public func rect(_ line: CompassLine) -> LayoutRect? { lines.first { $0.line == line }?.rect }

    /// Line heights in points: one line each.
    public static let appleHeights: [CompassLine: Double] = [
        .banner: 15, .title: 19, .subtitle: 12, .status: 14, .hint: 14, .distance: 23, .bearing: 13,
    ]
    /// Gap kept between the text and the buttons, and inside the shape.
    public static let gap = 3.0
    public static let sidePad = 4.0

    /// `make`, then the subtitle rule: the subtitle (the distance under the
    /// name) is left out again whenever the distance line itself found
    /// room, so the distance is said once and the line under the name
    /// stays empty.
    public static func fitted(screen: CompassScreen, controls: CompassControls = CompassControls(),
                              wanted: [CompassLine], heights: [CompassLine: Double] = appleHeights) -> CompassLayout {
        let layout = make(screen: screen, controls: controls, wanted: wanted, heights: heights)
        guard wanted.contains(.subtitle), layout.rect(.distance) != nil else { return layout }
        return make(screen: screen, controls: controls, wanted: wanted.filter { $0 != .subtitle }, heights: heights)
    }

    /// Lays out `wanted` lines (any order) on `screen` around `controls`
    /// centred at the watch dot (the middle of the safe area).
    public static func make(screen: CompassScreen, controls: CompassControls = CompassControls(),
                            wanted: [CompassLine], heights: [CompassLine: Double] = appleHeights) -> CompassLayout {
        let cy = screen.dotY
        let s = controls.size
        let buttons = [
            LayoutRect(x: screen.width - controls.rightMargin - s, y: cy - controls.step / 2 - s / 2, width: s, height: s),
            LayoutRect(x: screen.width - controls.rightMargin - s, y: cy + controls.step / 2 - s / 2, width: s, height: s),
        ]
        let zoneTop = cy - controls.step / 2 - s / 2 - gap
        let zoneBottom = cy + controls.step / 2 + s / 2 + gap
        let zone = LayoutRect(x: 0, y: zoneTop, width: screen.width, height: zoneBottom - zoneTop)
        let order = CompassLine.allCases.filter { wanted.contains($0) }
        var top = order.filter(\.top)
        var bottom = order.filter { !$0.top }
        var dropped: [CompassLine] = []
        func height(_ l: [CompassLine]) -> Double { l.reduce(0) { $0 + (heights[$1] ?? 14) } }
        func fit(_ list: inout [CompassLine], room: Double) {
            while height(list) > room, let worst = list.max(by: { $0.priority < $1.priority }) {
                list.removeAll { $0 == worst }
                dropped.append(worst)
            }
        }
        fit(&top, room: max(0, zoneTop - screen.safeTop))
        fit(&bottom, room: max(0, screen.height - screen.safeBottom - zoneBottom))
        var lines: [(CompassLine, LayoutRect)] = []
        var y = screen.safeTop
        for l in top {
            let h = heights[l] ?? 14
            lines.append((l, row(screen, y, h)))
            y += h
        }
        y = screen.height - screen.safeBottom - height(bottom)
        for l in bottom {
            let h = heights[l] ?? 14
            lines.append((l, row(screen, y, h)))
            y += h
        }
        return CompassLayout(buttons: buttons, controlZone: zone, lines: lines, dropped: dropped)
    }

    private static func row(_ screen: CompassScreen, _ y: Double, _ h: Double) -> LayoutRect {
        let inset = screen.sideInset(y, y + h) + sidePad
        return LayoutRect(x: inset, y: y, width: max(0, screen.width - 2 * inset), height: h)
    }

    /// Without room for the status line, a stale target's name is drawn in
    /// the warning colour instead.
    public func titleMarksStale(stale: Bool) -> Bool { stale && dropped.contains(.status) }

    /// The small line under the name: the distance (`distance`, nil while
    /// the watch has no position) when the big distance line is not shown
    /// (`distanceShown` false: it found no room); otherwise nothing, so the
    /// distance is said once. A saved (not live) station position is not
    /// spelled out: the name alone.
    public static func subtitleText(distance: String?, distanceShown: Bool) -> String? {
        guard !distanceShown, let distance, !distance.isEmpty else { return nil }
        return distance
    }

    /// The status line's words: predicted and stale, short.
    public static func statusText(stale: Bool, predicted: Bool) -> String? {
        var parts: [String] = []
        if predicted { parts.append("Predicted") }
        if stale { parts.append("Stale") }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// The one banner the compass page has room for, the first of the
    /// banners the other pages stack: the offline-data banner, the station when not fine, the
    /// phone link when warning, direct-link trouble.
    public static func banner(_ status: ConnectionStatus, demo: Bool) -> StatusLine? {
        if demo { return StatusLine(ConnectionStatus.offlineDataText, .warn) }
        if let station = status.station, station.tone != .ok { return station }
        if status.phone.tone == .alert || status.phone.tone == .warn { return status.phone }
        if let direct = status.direct, direct.tone == .alert { return direct }
        return nil
    }

    /// The lines the map page asks for: the target name, the one banner when
    /// there is one, the distance once it is known, and at most one short
    /// status line: the `hint` (something needs the user, or the map has
    /// nothing to draw here), else the `status` (stale, predicted, the
    /// no-compass icon), else the bearing. The map stays full-bleed; nothing
    /// else is drawn over it. With the distance known the subtitle is asked
    /// for too; `fitted` keeps it only where the distance line found no
    /// room.
    public static func mapLines(banner: Bool, distanceKnown: Bool, hint: Bool, status: Bool) -> [CompassLine] {
        var lines: [CompassLine] = [.title]
        if distanceKnown { lines.append(.subtitle) }
        if banner { lines.append(.banner) }
        if distanceKnown { lines.append(.distance) }
        if hint {
            lines.append(.hint)
        } else if status {
            lines.append(.status)
        } else if distanceKnown {
            lines.append(.bearing)
        }
        return lines
    }

    /// The icons that replace the "no map tiles" and "no compass" lines
    /// (their text stays the icon's accessibility label).
    public static func icons(tileHint: String?, compass: Bool) -> [CompassIcon] {
        var out: [CompassIcon] = []
        if tileHint != nil { out.append(.noTiles) }
        if !compass { out.append(.noCompass) }
        return out
    }
}
