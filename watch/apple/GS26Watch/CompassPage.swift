import SwiftUI
import WatchCore

/// Recovery compass: arrow to the selected target, distance, bearing and
/// fix age. Tap the target name to switch target.
///
/// With "Map background" on and tiles cached, the station map fills the
/// screen edge to edge (under the time, the banners and the page dots):
/// heading-up while the watch has a heading, north-up otherwise, centred on
/// the watch (or the target before the first fix) and zoomed to fit the
/// watch and the target. The watch dot carries a wedge for the way the watch
/// faces and an arrow toward the target (WatchCore `Compass.mapCue`); the
/// text sits on dark plates at the top and the bottom, inside the safe area.
/// The Digital Crown zooms in and out from the fitted zoom; switching target
/// returns to it. Without the map, a large arrow sits in the middle.
///
/// While the station predicts the rocket position after losing its signal,
/// `rocket_predicted` follows the rocket: pink, a hollow arrow and a dashed
/// ring on the map, labelled "Predicted: no signal", its age read as the
/// time since the last fix.
struct CompassPage: View {
    /// This page is the one on screen (crown focus).
    let visible: Bool
    /// The page's opt-in action buttons, pinned below the content.
    var actions: [PageAction] = []

    @EnvironmentObject private var link: PhoneLink
    @EnvironmentObject private var location: LocationService
    @State private var selectedId: String?
    /// Crown zoom offset from the fitted zoom, in zoom levels.
    @State private var zoomOffset = 0.0
    @FocusState private var crownFocused: Bool

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let targets = link.compassDisplays(reading: location.reading, nowMs: currentTimeMs(context.date))
            let target = targets.first(where: { $0.id == selectedId }) ?? targets.first
            ZStack {
                // Edge to edge; the text below stays in the safe area. The
                // watch dot sits in the middle of the safe area.
                if let target {
                    GeometryReader { geo in
                        map(selected: target,
                            centerOffsetY: Double(geo.safeAreaInsets.top - geo.safeAreaInsets.bottom) / 2)
                    }
                    .ignoresSafeArea()
                }
                VStack(spacing: 2) {
                    StatusBanners()
                    if let target {
                        content(target, count: targets.count, onMap: mapDrawn(selected: target))
                            .contentShape(Rectangle())
                            .onTapGesture { selectNext(after: target.id, in: targets) }
                    } else {
                        Text("No target positions yet")
                            .multilineTextAlignment(.center)
                            .foregroundStyle(.secondary)
                            .frame(maxHeight: .infinity)
                    }
                    if !actions.isEmpty {
                        ActionsRow(actions: actions, active: visible)
                    }
                }
            }
        }
        .focusable(showsMap)
        .focused($crownFocused)
        .digitalCrownRotation($zoomOffset, from: MapTiles.minViewZoom - MapTiles.maxFitZoom,
                              through: MapTiles.maxViewZoom - MapTiles.minFitZoom, by: nil,
                              sensitivity: .low, isContinuous: false, isHapticFeedbackEnabled: false)
        .onAppear { crownFocused = visible }
        .onChange(of: visible) { crownFocused = visible }
    }

    private func selectNext(after id: String, in targets: [TargetDisplay]) {
        guard let i = targets.firstIndex(where: { $0.id == id }), targets.count > 1 else { return }
        selectedId = targets[(i + 1) % targets.count].id
        zoomOffset = 0
    }

    /// The map is on and some tiles are cached.
    private var showsMap: Bool {
        (link.settings?.map.enabled ?? true) && !link.tiles.keys.isEmpty
    }

    /// The watch's true heading, nil without a compass or a reading yet.
    private var heading: Double? {
        location.headingAvailable ? location.trueHeading : nil
    }

    /// Where the map centres: the watch, or the target before the first fix.
    private func mapCenter(selected: TargetDisplay) -> LatLon? {
        let watch = location.reading.position
        let selectedTarget = link.snapshot?.targets.first { $0.id == selected.id }
        return watch ?? selectedTarget.flatMap { Compass.position(of: $0, watch: watch) }
    }

    /// The map sits under the text (then the text goes on plates).
    private func mapDrawn(selected: TargetDisplay) -> Bool {
        showsMap && mapCenter(selected: selected) != nil
    }

    @ViewBuilder
    private func map(selected: TargetDisplay, centerOffsetY: Double) -> some View {
        let watch = location.reading.position
        let targets = link.snapshot?.targets ?? []
        if showsMap, let center = mapCenter(selected: selected) {
            // The target 36 pt (about 70 px, as on Wear OS) from the watch
            // dot: inside the band between the text plates.
            let fit = (watch != nil ? selected.distanceM : nil).map {
                MapTiles.autoFitZoom(distanceM: $0, lat: center.lat, radiusPx: 36,
                                     minZ: MapTiles.minFitZoom, maxZ: MapTiles.maxFitZoom)
            } ?? 15
            let zoom = min(max(fit + zoomOffset, MapTiles.minViewZoom), MapTiles.maxViewZoom)
            let wanted = link.settings?.compass.targets ?? []
            let markers = targets.compactMap { t -> MapMarker? in
                guard Compass.wants(t.id, wanted: wanted), let p = Compass.position(of: t, watch: watch) else { return nil }
                return MapMarker(id: t.id, position: p, selected: t.id == selected.id, stale: t.stale,
                                 predicted: t.predicted)
            }
            MapBackground(
                tiles: link.tiles,
                state: MapViewState(center: center, zoom: zoom, rotationDeg: -(heading ?? 0), user: watch,
                                    bearingTrue: selected.bearingTrue, headingTrue: heading,
                                    centerOffsetY: centerOffsetY),
                markers: markers,
                onVisible: { keys in if visible { link.fetchMissingTiles(keys) } }
            )
        }
    }

    @ViewBuilder
    private func content(_ t: TargetDisplay, count: Int, onMap: Bool) -> some View {
        if onMap {
            // On the map: dark plates at the top and the bottom, the middle
            // left to the watch dot and its direction cue.
            VStack(spacing: 0) {
                VStack(spacing: 0) {
                    title(t, count: count)
                    if let saved = t.savedPositionLabel {
                        Text(saved).font(.caption2).foregroundStyle(Color.onPlateSecondary)
                    }
                }
                .plate()
                Spacer(minLength: 0)
                if let hint = mapHint(t) {
                    Text(hint.text)
                        .font(.footnote)
                        .multilineTextAlignment(.center)
                        .foregroundStyle(hint.warn ? Color.orange : Color.onPlateSecondary)
                        .plate()
                        .padding(.bottom, 2)
                }
                VStack(spacing: 0) {
                    Text(t.distanceText).font(.title3.monospacedDigit().weight(.semibold))
                    bearingLine(t).foregroundStyle(Color.onPlateSecondary)
                }
                .plate()
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            VStack(spacing: 2) {
                title(t, count: count)
                if let saved = t.savedPositionLabel {
                    Text(saved).font(.caption2).foregroundStyle(.secondary)
                }
                center(t).frame(maxHeight: .infinity)
                Text(t.distanceText).font(.title3.monospacedDigit().weight(.semibold))
                bearingLine(t).foregroundStyle(.secondary)
            }
        }
    }

    private func title(_ t: TargetDisplay, count: Int) -> some View {
        HStack(spacing: 4) {
            Text(t.label).font(.headline).lineLimit(1)
                .minimumScaleFactor(0.7)
                .foregroundStyle(t.predicted ? Color.predicted : Color.primary)
            if count > 1 { Image(systemName: "chevron.right.circle").font(.caption2) }
            if t.stale {
                Text("STALE")
                    .font(.caption2.weight(.bold))
                    .padding(.horizontal, 3)
                    .background(Color.orange, in: RoundedRectangle(cornerRadius: 3))
            }
        }
    }

    private func bearingLine(_ t: TargetDisplay) -> some View {
        HStack(spacing: 6) {
            if let bearing = t.bearingText {
                Text("\(bearing) \(t.north == .magnetic ? "M" : "T")")
            }
            Text(t.ageLine)
        }
        .font(.caption2.monospacedDigit())
        .lineLimit(1)
        .minimumScaleFactor(0.8)
    }

    /// The one hint shown above the distance on the map (the cue on the
    /// map replaces the big arrow).
    private func mapHint(_ t: TargetDisplay) -> (text: String, warn: Bool)? {
        if location.denied { return ("Allow location for GS26 in Settings › Privacy & Security", false) }
        if location.location == nil { return ("Waiting for watch GPS", false) }
        if let near = t.nearText { return (near, true) }
        if !location.headingAvailable { return ("No compass · map north up", false) }
        if location.needsCalibration { return ("Move your wrist in a figure-8", true) }
        return nil
    }

    @ViewBuilder
    private func center(_ t: TargetDisplay) -> some View {
        if location.denied {
            HintText("Allow location for GS26 in Settings › Privacy & Security")
        } else if location.location == nil {
            HintText("Waiting for watch GPS")
        } else if let near = t.nearText {
            HintText(near)
        } else if !location.headingAvailable {
            HintText("No compass on this watch")
        } else {
            VStack(spacing: 2) {
                if let rotation = t.arrowRotation {
                    ArrowView(rotation: rotation, predicted: t.predicted)
                        .opacity(location.needsCalibration ? 0.4 : 1)
                }
                if location.needsCalibration {
                    HintText("Move your wrist in a figure-8")
                }
            }
        }
    }
}

private extension View {
    /// Dark rounded backing for text on the map: white text keeps at least
    /// 7:1 contrast on the brightest imagery.
    func plate() -> some View {
        padding(.horizontal, 8)
            .padding(.vertical, 3)
            .background(Color.black.opacity(0.72), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
    }
}

private struct HintText: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.footnote)
            .multilineTextAlignment(.center)
            .foregroundStyle(.secondary)
    }
}

extension Color {
    /// Loss-of-signal prediction pink (#f472b6), shared with the station map.
    static let predicted = Color(red: 244.0 / 255, green: 114.0 / 255, blue: 182.0 / 255)
    /// Secondary text on a map plate (lighter than `.secondary`, which is
    /// for black backgrounds).
    static let onPlateSecondary = Color(white: 0.82)
}

/// Arrow that turns the short way round instead of spinning through 360.
/// A predicted target gets a hollow pink arrow.
struct ArrowView: View {
    let rotation: Double
    var predicted = false
    @State private var shown: Double = 0

    var body: some View {
        Image(systemName: predicted ? "location.north" : "location.north.fill")
            .resizable()
            .scaledToFit()
            .frame(width: 54, height: 54)
            .foregroundStyle(predicted ? AnyShapeStyle(Color.predicted) : AnyShapeStyle(.tint))
            .rotationEffect(.degrees(shown))
            .animation(.easeOut(duration: 0.25), value: shown)
            .onChange(of: rotation, initial: true) {
                shown += signedDeltaDeg(from: normalizeDeg(shown), to: rotation)
            }
    }
}
