import SwiftUI
import UIKit
import WatchCore

/// A target drawn on the map.
struct MapMarker: Equatable {
    var id: String
    var position: LatLon
    var selected: Bool
    var stale: Bool
    /// The station's predicted position (no signal): a dashed pink ring.
    var predicted = false
    /// A landing target (WatchCore `Compass.isLandingTarget`): a lavender
    /// point with a dark outline, the landing area's colours on the phone's map.
    var landing = false
    /// The rocket's heading (true degrees, the target's `heading_deg`): an
    /// arrow along it, turned with the map (WatchCore `Compass.markerArrowDeg`).
    var headingDeg: Double? = nil
}

/// What the map shows: centre, zoom, rotation (degrees clockwise; the
/// negated heading for heading-up, WatchCore `MapCamera`), the watch
/// position and, for the
/// direction cue, the true bearing to the selected target and the watch's
/// true heading (nil without one).
struct MapViewState: Equatable {
    var center: LatLon
    var zoom: Double
    var rotationDeg: Double
    var user: LatLon?
    var bearingTrue: Double? = nil
    var headingTrue: Double? = nil
    /// The centre sits this far below the middle of the screen (points):
    /// the middle of the safe area, between the text at the top and the
    /// bottom, when the map runs under unequal insets.
    var centerOffsetY: Double = 0
    /// `user` is the phone's relayed location (the watch has no fix): a
    /// grey dot.
    var userFromPhone = false
}

/// Station map tiles under the compass (docs/watch-companion.md "Map
/// background"), edge to edge: the cached tiles for the view (an ancestor
/// tile cut to size where a level is missing), lightly dimmed with darker
/// bands at the top and the bottom under the text, the targets, and on the
/// watch dot the direction cue (WatchCore `Compass.mapCue`): a wedge for
/// the way the watch faces and an arrow toward the selected target. Where
/// no cached tile covers the view (none cached, or far from the cached
/// area) the watch dot, the targets and the arrow still draw, on a dark
/// grid (WatchCore `MapGrid`). The
/// imagery credit is in Settings (the station's credits), not on the map.
/// `onVisible` gets the keys of the view's tiles (to fetch missing ones in
/// direct mode). `size` is the screen the map fills (the page's geometry):
/// a frame that does not match it yet (the first layout pass) draws
/// nothing, so the watch dot never flashes off centre.
struct MapBackground: View {
    @ObservedObject var tiles: TileStore
    let state: MapViewState
    let markers: [MapMarker]
    let size: CGSize
    let onVisible: ([String]) -> Void

    private struct Source {
        var left: Double
        var top: Double
        var image: UIImage
        var crop: AncestorCrop?
    }

    var body: some View { layer().allowsHitTesting(false) }

    private func layer() -> some View {
        // Tall enough to cover the screen around the shifted centre.
        let visible = MapTiles.visibleTiles(lat: state.center.lat, lon: state.center.lon, zoom: state.zoom,
                                            width: Double(size.width),
                                            height: Double(size.height) + 2 * abs(state.centerOffsetY))
        let keys = visible.tiles.map(\.tile.key)
        let sources = visible.tiles.compactMap { p -> Source? in
            if tiles.keys.contains(p.tile.key), let image = tiles.image(p.tile.key) {
                return Source(left: p.left, top: p.top, image: image, crop: nil)
            }
            guard let crop = MapTiles.ancestor(p.tile, available: { tiles.keys.contains($0) }),
                  let image = tiles.image(crop.key)
            else { return nil }
            return Source(left: p.left, top: p.top, image: image, crop: crop)
        }
        return Canvas { context, canvasSize in
            // Only at the size the page laid out: never a partial frame.
            guard abs(canvasSize.width - size.width) < 1, abs(canvasSize.height - size.height) < 1 else { return }
            draw(&context, size: canvasSize, sources: sources, tilePx: visible.tilePx)
        }
        .frame(width: size.width, height: size.height)
        .onAppear { onVisible(keys) }
        .onChange(of: keys) { onVisible(keys) }
    }

    /// The stations' SF Symbols, as the phone map's badges: the ground station a laptop, the RRLS
    /// a backpack (Wear OS: the same Material icons, MapLayer.kt).
    static let stationSymbols = ["ground_station": "laptopcomputer", "rrls": "backpack.fill"]

    private func color(_ id: String) -> Color {
        switch id {
        case "rocket": return Color(red: 1.0, green: 0.44, blue: 0.26)
        case "ground_station": return Color(red: 0.4, green: 0.73, blue: 0.42)
        case "rrls": return Color(red: 0.26, green: 0.65, blue: 0.96)
        default: return .white
        }
    }

    private func draw(_ context: inout GraphicsContext, size: CGSize, sources: [Source], tilePx: Double) {
        let c = CGPoint(x: Double(size.width) / 2, y: Double(size.height) / 2 + state.centerOffsetY)
        var map = context
        map.translateBy(x: c.x, y: c.y)
        map.rotate(by: .degrees(state.rotationDeg))
        // The plain base (WatchCore `MapGrid`): where no tile is cached the map is never empty,
        // the dot, the targets and the arrow draw on a dark grid that pans, zooms and turns with it.
        context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(Self.plainBackground))
        if let grid = MapGrid.of(centerLat: state.center.lat, centerLon: state.center.lon, zoom: state.zoom, metric: true) {
            drawGrid(&map, grid: grid, size: size)
        }
        let edge = tilePx + 1
        for s in sources {
            let rect = CGRect(x: s.left, y: s.top, width: edge, height: edge)
            if let crop = s.crop {
                // The ancestor scaled up so its sub-square fills this tile.
                let full = tilePx / crop.size
                let ancestorRect = CGRect(x: s.left - crop.x * full, y: s.top - crop.y * full, width: full, height: full)
                map.drawLayer { layer in
                    layer.clip(to: Path(rect))
                    layer.draw(Image(uiImage: s.image), in: ancestorRect)
                }
            } else {
                map.draw(Image(uiImage: s.image), in: rect)
            }
        }
        // Light dim overall, darker under the text plates and the time.
        let screenRect = Path(CGRect(origin: .zero, size: size))
        context.fill(screenRect, with: .color(.black.opacity(0.15)))
        context.fill(screenRect, with: .linearGradient(
            Gradient(stops: [
                .init(color: .black.opacity(0.55), location: 0),
                .init(color: .clear, location: 0.3),
                .init(color: .clear, location: 0.62),
                .init(color: .black.opacity(0.6), location: 1),
            ]),
            startPoint: .zero, endPoint: CGPoint(x: 0, y: size.height)))

        func screen(_ p: LatLon) -> CGPoint {
            let d = MapTiles.screenOffset(lat: p.lat, lon: p.lon, centerLat: state.center.lat,
                                          centerLon: state.center.lon, zoom: state.zoom, rotationDeg: state.rotationDeg)
            return CGPoint(x: c.x + d.x, y: c.y + d.y)
        }
        let user = state.user.map(screen)
        let face = Double(min(size.width, size.height))
        let chosen = markers.first(where: \.selected)
        // The selected target last, over the others; its cue under it.
        for m in markers.sorted(by: { !$0.selected && $1.selected }) {
            let at = screen(m.position)
            if m.selected, let user { cue(&context, user: user, target: at, marker: m, face: face) }
            drawMarker(&context, m, at: at)
        }
        if let user {
            if chosen == nil { cue(&context, user: user, target: nil, marker: nil, face: face) }
            context.fill(Path(ellipseIn: CGRect(x: user.x - 5.5, y: user.y - 5.5, width: 11, height: 11)), with: .color(.white))
            context.fill(Path(ellipseIn: CGRect(x: user.x - 4, y: user.y - 4, width: 8, height: 8)),
                         with: .color(state.userFromPhone ? Self.phoneGrey : Self.userBlue))
        }
    }

    /// The plain base under the tiles: the phone map's dark background and grid colours.
    private static let plainBackground = Color(red: 0x11 / 255, green: 0x18 / 255, blue: 0x27 / 255)
    private static let plainGrid = Color(red: 0x33 / 255, green: 0x41 / 255, blue: 0x55 / 255)

    /// Grid lines a cell apart across the whole (turned) face, through the grid's phase; `map` is
    /// already moved to the view centre and turned.
    private func drawGrid(_ map: inout GraphicsContext, grid: MapGrid, size: CGSize) {
        let reach = hypot(Double(size.width), Double(size.height)) / 2 + grid.cellPx
        var lines = Path()
        var x = grid.phaseX - ((reach + grid.phaseX) / grid.cellPx).rounded(.up) * grid.cellPx
        while x <= reach {
            lines.move(to: CGPoint(x: x, y: -reach))
            lines.addLine(to: CGPoint(x: x, y: reach))
            x += grid.cellPx
        }
        var y = grid.phaseY - ((reach + grid.phaseY) / grid.cellPx).rounded(.up) * grid.cellPx
        while y <= reach {
            lines.move(to: CGPoint(x: -reach, y: y))
            lines.addLine(to: CGPoint(x: reach, y: y))
            y += grid.cellPx
        }
        map.stroke(lines, with: .color(Self.plainGrid), lineWidth: 1)
    }

    private static let userBlue = Color.userBlue
    /// The dot while it shows the phone's location.
    private static let phoneGrey = Color(white: 0.62)
    private static let wedgeHalfDeg = 28.0

    private func drawMarker(_ context: inout GraphicsContext, _ m: MapMarker, at: CGPoint) {
        if m.landing {
            // Lavender over a dark outline: one of the two stands out on any imagery.
            let radius: CGFloat = m.selected ? 6 : 4.5
            let outer = radius + 2
            context.fill(Path(ellipseIn: CGRect(x: at.x - outer, y: at.y - outer, width: outer * 2, height: outer * 2)),
                         with: .color(Color.landingCasing))
            let dot = Path(ellipseIn: CGRect(x: at.x - radius, y: at.y - radius, width: radius * 2, height: radius * 2))
            context.fill(dot, with: .color(Color.landing.opacity(m.stale ? 0.6 : 1)))
            if m.selected { context.stroke(dot, with: .color(.white), lineWidth: 1.5) }
            return
        }
        if m.predicted {
            // Hollow dashed ring: an estimate, not a fix.
            let radius: CGFloat = m.selected ? 7 : 5
            let ring = Path(ellipseIn: CGRect(x: at.x - radius, y: at.y - radius, width: radius * 2, height: radius * 2))
            context.stroke(ring, with: .color(.black.opacity(0.6)), lineWidth: 3)
            context.stroke(ring, with: .color(Color.predicted), style: StrokeStyle(lineWidth: 2, dash: [4, 3]))
            return
        }
        if let symbol = Self.stationSymbols[m.id] {
            // A station: its icon (the phone map's badges: a laptop, a backpack) on its colour.
            let radius: CGFloat = m.selected ? 10 : 8.5
            let outer = radius + 1.5
            context.fill(Path(ellipseIn: CGRect(x: at.x - outer, y: at.y - outer, width: outer * 2, height: outer * 2)),
                         with: .color(.black))
            let disc = Path(ellipseIn: CGRect(x: at.x - radius, y: at.y - radius, width: radius * 2, height: radius * 2))
            context.fill(disc, with: .color(color(m.id).opacity(m.stale ? 0.5 : 1)))
            if m.selected { context.stroke(disc, with: .color(.white), lineWidth: 1.5) }
            var icon = context.resolve(Image(systemName: symbol))
            icon.shading = .color(.white)
            // Fitted inside the disc, its own proportions kept.
            let natural = icon.size, fit = radius * 1.3 / max(natural.width, natural.height, 1)
            let w = natural.width * fit, h = natural.height * fit
            context.draw(icon, in: CGRect(x: at.x - w / 2, y: at.y - h / 2, width: w, height: h))
            return
        }
        if let arrowDeg = Compass.markerArrowDeg(headingTrue: m.headingDeg, mapRotationDeg: state.rotationDeg) {
            // A heading: an arrow along it (the phone map's rocket glyph points the same way).
            let len: CGFloat = m.selected ? 9 : 7.5
            var arrow = Path()
            arrow.move(to: CGPoint(x: 0, y: -len))
            arrow.addLine(to: CGPoint(x: len * 0.62, y: len * 0.7))
            arrow.addLine(to: CGPoint(x: 0, y: len * 0.32))
            arrow.addLine(to: CGPoint(x: -len * 0.62, y: len * 0.7))
            arrow.closeSubpath()
            let turned = arrow.applying(CGAffineTransform(rotationAngle: CGFloat(arrowDeg * .pi / 180))
                .concatenating(CGAffineTransform(translationX: at.x, y: at.y)))
            context.stroke(turned, with: .color(.black), style: StrokeStyle(lineWidth: 3, lineJoin: .round))
            context.fill(turned, with: .color(color(m.id).opacity(m.stale ? 0.5 : 1)))
            if m.selected { context.stroke(turned, with: .color(.white), style: StrokeStyle(lineWidth: 1.5, lineJoin: .round)) }
            return
        }
        let radius: CGFloat = m.selected ? 6 : 4
        let outer = radius + 1.5
        context.fill(Path(ellipseIn: CGRect(x: at.x - outer, y: at.y - outer, width: outer * 2, height: outer * 2)),
                     with: .color(.black))
        let dot = Path(ellipseIn: CGRect(x: at.x - radius, y: at.y - radius, width: radius * 2, height: radius * 2))
        context.fill(dot, with: .color(color(m.id).opacity(m.stale ? 0.5 : 1)))
        if m.selected { context.stroke(dot, with: .color(.white), lineWidth: 1.5) }
    }

    /// The wedge (the way the watch faces, only with a heading, at its
    /// `Compass.mapCue` angle) and the arrow from the watch dot toward
    /// `target` (the selected marker on screen) along the line between them
    /// on screen, so both stay right however the map is turned or panned.
    private func cue(_ context: inout GraphicsContext, user: CGPoint, target: CGPoint?, marker: MapMarker?, face: Double) {
        let cue = Compass.mapCue(bearingTrue: state.bearingTrue, headingTrue: state.headingTrue,
                                 mapRotationDeg: state.rotationDeg)
        if let facing = cue.facingDeg {
            let reach = face * 0.2
            var wedge = Path()
            wedge.move(to: user)
            wedge.addArc(center: user, radius: reach,
                         startAngle: .degrees(facing - 90 - Self.wedgeHalfDeg),
                         endAngle: .degrees(facing - 90 + Self.wedgeHalfDeg), clockwise: false)
            wedge.closeSubpath()
            context.fill(wedge, with: .radialGradient(
                Gradient(colors: [Self.userBlue.opacity(0.9), Self.userBlue.opacity(0.15)]),
                center: user, startRadius: 0, endRadius: reach))
        }
        guard cue.arrowDeg != nil, let target, let marker else { return }
        let deg = MapTiles.screenAngleDeg(dx: Double(target.x - user.x), dy: Double(target.y - user.y))
        let targetPx = hypot(Double(target.x - user.x), Double(target.y - user.y))
        let length = Compass.cueLengthPx(targetPx: targetPx, facePx: face)
        let a = deg * Double.pi / 180
        let ux = sin(a), uy = -cos(a)
        let head = 10.0, half = 6.0
        func point(_ along: Double, _ side: Double = 0) -> CGPoint {
            CGPoint(x: Double(user.x) + ux * along - uy * side, y: Double(user.y) + uy * along + ux * side)
        }
        var arrowHead = Path()
        arrowHead.move(to: point(length))
        arrowHead.addLine(to: point(length - head, half))
        arrowHead.addLine(to: point(length - head, -half))
        arrowHead.closeSubpath()
        let fill: Color = marker.landing ? .landing : marker.predicted ? .predicted : .white.opacity(marker.stale ? 0.6 : 1)
        let outline = Color.black.opacity(0.6)
        if length > head + 8 {
            var shaft = Path()
            shaft.move(to: point(8))
            shaft.addLine(to: point(length - head))
            context.stroke(shaft, with: .color(outline), style: StrokeStyle(lineWidth: 6.5, lineCap: .round))
            context.stroke(shaft, with: .color(fill),
                           style: StrokeStyle(lineWidth: 3.5, lineCap: .round, dash: marker.predicted ? [5, 4] : []))
        }
        context.stroke(arrowHead, with: .color(outline), style: StrokeStyle(lineWidth: 3, lineJoin: .round))
        context.fill(arrowHead, with: .color(fill))
    }
}
