import SwiftUI
import WatchCore

/// Recovery compass: arrow to the selected target, distance, bearing and
/// fix age. Tap the target name to switch target. Location and heading are
/// the watch's own (CoreLocation, run by RootView only while this page is
/// on screen and the app is active, or while a search track is shared);
/// while the watch has no fix, the phone's relayed location (`phone_fix`,
/// at most 2 min old) stands in, labelled "Phone GPS".
///
/// With "Map background" on and tiles cached (or, on a watch without a
/// working compass, even with none: the plain arrow could not point), the
/// station map fills the screen edge to edge (under the time, the banners
/// and the page dots), with the station map's controls (WatchCore `MapCamera`): it follows the
/// watch (kept in the middle of the safe area) and turns heading-up with
/// the watch's compass, or north-up, or by hand. Without a heading (no
/// compass, as in the simulator, or an uncalibrated one) the map stays
/// north-up, the orientation button shows north-up and cannot turn
/// heading-up on, and the dot has no facing wedge; heading-up comes back
/// when a heading arrives. The Digital Crown zooms
/// (a detent and a haptic tick per zoom level, within the cached levels).
/// Swipes always belong to the page `TabView`, so the page is left like any
/// other: the map takes no drag until the pan button (3 o'clock, upper)
/// turns pan mode on; then a drag pans and stops following and dragging the
/// orientation button turns the map (watchOS has no two-finger rotation).
/// Pan mode ends with the same button (a check mark), the locate button,
/// leaving the page, or 10 s without a drag; with VoiceOver it is not
/// offered. The button at 9 o'clock shows north and switches north-up /
/// heading-up. The lower button at 3 o'clock re-centres on the
/// watch (while following: back to the fitted zoom). The watch dot carries
/// a wedge for the way the watch faces and an arrow toward the target on
/// screen; the text sits on dark plates at the top and the bottom, inside
/// the safe area. Switching target returns to the fitted zoom. Without the
/// map, a large arrow sits in the middle.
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
    @State private var camera = MapCamera()
    /// The crown: zoom levels from the fitted zoom, one detent per level.
    @State private var crownOffset = 0.0
    /// Pan: the drag's translation already applied.
    @State private var appliedDrag = CGSize.zero
    /// Rotate control: where the finger was last, nil before it moves.
    @State private var turnFrom: CGPoint?
    @FocusState private var crownFocused: Bool
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver

    private static let controlSize: CGFloat = 28
    /// Centre-to-centre distance of the pan and locate buttons (3 o'clock).
    private static let controlStep: CGFloat = 34
    private static let space = "compassMap"
    /// The smallest map frame drawn: the first layout pass can report a
    /// zero or partial size, which would put the watch dot off centre.
    private static let minMapSide: CGFloat = 40

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let nowMs = currentTimeMs(context.date)
            let user = userPosition(nowMs: nowMs)
            let targets = link.compassDisplays(reading: reading(user), nowMs: nowMs)
            let target = targets.first(where: { $0.id == selectedId }) ?? targets.first
            let onMap = target.map { mapDrawn(selected: $0, user: user) } ?? false
            let frame = target.flatMap { onMap ? mapFrame(selected: $0, user: user) : nil }
            ZStack {
                // Edge to edge; the text below stays in the safe area. The
                // watch dot sits in the middle of the safe area.
                if let target, let frame {
                    GeometryReader { geo in
                        let offsetY = Double(geo.safeAreaInsets.top - geo.safeAreaInsets.bottom) / 2
                        // Nothing until the layout knows the screen.
                        if geo.size.width >= Self.minMapSide && geo.size.height >= Self.minMapSide {
                            map(selected: target, frame: frame, user: user, size: geo.size, centerOffsetY: offsetY,
                                targets: targets)
                        }
                    }
                    .ignoresSafeArea()
                    .transaction { $0.animation = nil }
                }
                VStack(spacing: 2) {
                    Group {
                        StatusBanners()
                        if let target {
                            content(target, count: targets.count, onMap: onMap, user: user, frame: frame)
                                .contentShape(Rectangle())
                                .onTapGesture { selectNext(after: target.id, in: targets) }
                                .accessibilityAction(named: Text("Next target")) {
                                    selectNext(after: target.id, in: targets)
                                }
                        } else {
                            Text("No target positions yet")
                                .multilineTextAlignment(.center)
                                .foregroundStyle(.secondary)
                                .frame(maxHeight: .infinity)
                        }
                    }
                    // On the map, touches go through the text to the map
                    // (pan, tap for the next target) and its buttons.
                    .allowsHitTesting(!onMap)
                    if !actions.isEmpty {
                        ActionsRow(actions: actions, active: visible)
                    }
                }
            }
        }
        .focusable(mapAllowed)
        .focused($crownFocused)
        .digitalCrownRotation($crownOffset, from: zoomRange.lowerBound - MapTiles.maxFitZoom,
                              through: zoomRange.upperBound - MapTiles.minFitZoom, by: 1,
                              sensitivity: .low, isContinuous: false, isHapticFeedbackEnabled: true)
        .onChange(of: crownOffset) {
            // Only as far as the zoom still changes.
            camera.zoomOffset = MapCamera.clampedOffset(crownOffset, fit: fittedZoom(nowMs: currentTimeMs()),
                                                        range: zoomRange)
        }
        .onChange(of: camera.zoomOffset) {
            // Back to the fitted zoom (new target, locate): the crown too.
            if camera.zoomOffset == 0 { crownOffset = 0 }
        }
        .onAppear { crownFocused = visible }
        .onChange(of: visible) {
            crownFocused = visible
            if !visible { camera.endPanMode() }
        }
        .onChange(of: voiceOver) { if voiceOver { camera.endPanMode() } }
        // Pan mode ends 10 s after the last drag (restarted by every drag).
        .task(id: camera.panMode ? camera.panTouchedMs : -1) {
            guard camera.panMode else { return }
            try? await Task.sleep(for: .milliseconds(MapCamera.panIdleMs))
            camera.endPanIfIdle(nowMs: currentTimeMs())
        }
    }

    private func selectNext(after id: String, in targets: [TargetDisplay]) {
        guard let i = targets.firstIndex(where: { $0.id == id }), targets.count > 1 else { return }
        selectedId = targets[(i + 1) % targets.count].id
        camera.targetChanged()
    }

    /// The map is on and some tiles are cached, or the watch has no working
    /// compass (WatchCore `MapCamera.showsMap`); it also needs a centre.
    private var mapAllowed: Bool {
        MapCamera.showsMap(enabled: link.settings?.map.enabled ?? true, hasCenter: true,
                           tilesCached: !link.tiles.keys.isEmpty, compass: compassWorks)
    }

    /// The watch has a compass and its last reading was not invalid
    /// (uncalibrated). Until the first reading it counts as working.
    private var compassWorks: Bool {
        location.headingAvailable && !(location.needsCalibration && location.trueHeading == nil)
    }

    /// Crown range: the cached tile levels (WatchCore `viewZoomRange`).
    private var zoomRange: ClosedRange<Double> {
        MapTiles.viewZoomRange(keys: link.tiles.keys)
    }

    /// The watch's true heading, nil without a compass, a valid reading or
    /// a reading yet: the map is then drawn north-up.
    private var heading: Double? {
        location.headingAvailable ? location.trueHeading : nil
    }

    /// The watch's own fix, else the phone's relayed one (labelled).
    private func userPosition(nowMs: Int64) -> UserPosition? {
        Compass.userPosition(watch: location.reading.position, phoneFix: link.snapshot?.phoneFix,
                             receivedAtMs: link.receivedAtMs ?? nowMs, nowMs: nowMs)
    }

    private func reading(_ user: UserPosition?) -> CompassReading {
        var reading = location.reading
        reading.position = user?.position
        return reading
    }

    private func targetPosition(_ id: String, user: UserPosition?) -> LatLon? {
        link.snapshot?.targets.first { $0.id == id }.flatMap { Compass.position(of: $0, watch: user?.position) }
    }

    /// The point the camera follows: the watch, or the target before the first fix.
    private func followPoint(selected id: String, user: UserPosition?) -> LatLon? {
        user?.position ?? targetPosition(id, user: user)
    }

    /// The map sits under the text (then the text goes on plates).
    private func mapDrawn(selected: TargetDisplay, user: UserPosition?) -> Bool {
        mapAllowed && camera.viewCenter(user: followPoint(selected: selected.id, user: user)) != nil
    }

    /// One line of the hint plate on the map; `warn` draws it orange.
    struct MapHint: Hashable {
        var text: String
        var warn: Bool
        init(_ text: String, _ warn: Bool) {
            self.text = text
            self.warn = warn
        }
    }

    /// Where the map looks and how far in, and whether a cached tile lies
    /// under that point (else the map says why there is no imagery).
    struct MapFrame {
        var center: LatLon
        var zoom: Double
        var covered: Bool
    }

    private func mapFrame(selected: TargetDisplay, user: UserPosition?) -> MapFrame? {
        guard let center = camera.viewCenter(user: followPoint(selected: selected.id, user: user)) else { return nil }
        let zoom = camera.viewZoom(fit: fittedZoom(distanceM: selected.distanceM, user: user), range: zoomRange)
        return MapFrame(center: center, zoom: zoom,
                        covered: MapTiles.covers(keys: link.tiles.keys, lat: center.lat, lon: center.lon, zoom: zoom))
    }

    /// The target 36 pt (about 70 px, as on Wear OS) from the watch dot:
    /// inside the band between the text plates.
    private func fittedZoom(distanceM: Double?, user: UserPosition?) -> Double {
        guard let user, let distanceM else { return 15 }
        return MapTiles.autoFitZoom(distanceM: distanceM, lat: user.position.lat, radiusPx: 36,
                                    minZ: MapTiles.minFitZoom, maxZ: MapTiles.maxFitZoom)
    }

    /// The fitted zoom for the selected target now (crown clamping).
    private func fittedZoom(nowMs: Int64) -> Double {
        let user = userPosition(nowMs: nowMs)
        let targets = link.compassDisplays(reading: reading(user), nowMs: nowMs)
        let target = targets.first(where: { $0.id == selectedId }) ?? targets.first
        return fittedZoom(distanceM: target?.distanceM, user: user)
    }

    @ViewBuilder
    private func map(selected: TargetDisplay, frame: MapFrame, user: UserPosition?, size: CGSize, centerOffsetY: Double,
                     targets: [TargetDisplay]) -> some View {
        let follow = followPoint(selected: selected.id, user: user)
        let center = frame.center
        let zoom = frame.zoom
        let rotation = camera.rotationDeg(headingTrue: heading)
        let wanted = link.settings?.compass.targets ?? []
        let markers = (link.snapshot?.targets ?? []).compactMap { t -> MapMarker? in
            guard Compass.wants(t.id, wanted: wanted), let p = Compass.position(of: t, watch: user?.position)
            else { return nil }
            return MapMarker(id: t.id, position: p, selected: t.id == selected.id, stale: t.stale,
                             predicted: t.predicted)
        }
        let pivot = CGPoint(x: size.width / 2, y: size.height / 2 + centerOffsetY)
        ZStack {
            MapBackground(
                tiles: link.tiles,
                state: MapViewState(center: center, zoom: zoom, rotationDeg: rotation, user: user?.position,
                                    bearingTrue: selected.bearingTrue, headingTrue: heading,
                                    centerOffsetY: centerOffsetY, userFromPhone: user?.source == .phone),
                markers: markers,
                size: size,
                onVisible: { keys in if visible { link.fetchMissingTiles(keys) } }
            )
            if camera.panMode {
                // Pan mode (turned on with the pan button): a drag
                // moves the map with the finger and stops following.
                Color.clear
                    .contentShape(Rectangle())
                    .gesture(
                        DragGesture(minimumDistance: 4)
                            .onChanged { value in
                                let dx = value.translation.width - appliedDrag.width
                                let dy = value.translation.height - appliedDrag.height
                                appliedDrag = value.translation
                                camera.pan(dx: Double(dx), dy: Double(dy),
                                           from: camera.viewCenter(user: follow) ?? center, zoom: zoom,
                                           headingTrue: heading)
                                camera.touchPan(nowMs: currentTimeMs())
                            }
                            .onEnded { _ in appliedDrag = .zero }
                    )
                    .accessibilityHidden(true)
            } else {
                // No drag at all: every swipe goes to the page TabView,
                // so the page can always be left. A tap selects the
                // next target.
                Color.clear
                    .contentShape(Rectangle())
                    .onTapGesture { selectNext(after: selected.id, in: targets) }
                    .accessibilityHidden(true)
            }
            orientationButton(rotation: rotation, pivot: pivot)
                .position(x: 6 + Self.controlSize / 2, y: pivot.y)
            if !voiceOver {
                panButton
                    .position(x: size.width - 6 - Self.controlSize / 2, y: pivot.y - Self.controlStep / 2)
            }
            locateButton
                .position(x: size.width - 6 - Self.controlSize / 2,
                          y: voiceOver ? pivot.y : pivot.y + Self.controlStep / 2)
        }
        .coordinateSpace(name: Self.space)
    }

    /// Pan mode on (four arrows) or off (a check mark, filled blue while on).
    private var panButton: some View {
        Button { camera.togglePanMode(nowMs: currentTimeMs()) } label: {
            ZStack {
                Circle().fill(camera.panMode ? Color.userBlue : Color.black.opacity(0.75))
                Circle().strokeBorder(camera.panMode ? Color.userBlue : Color.white.opacity(0.5), lineWidth: 1)
                Image(systemName: camera.panMode ? "checkmark" : "arrow.up.and.down.and.arrow.left.and.right")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(camera.panMode ? Color.black : Color.white)
            }
            .frame(width: Self.controlSize, height: Self.controlSize)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(camera.panMode ? "Done moving the map" : "Move the map")
    }

    /// North on screen (red tip); tap: north-up ↔ heading-up, free →
    /// north-up; drag around the face: the map turns with the finger.
    /// Without a heading it shows north-up with a faint ring: heading-up is
    /// not available until a heading arrives.
    @ViewBuilder
    private func orientationButton(rotation: Double, pivot: CGPoint) -> some View {
        let face = orientationFace(rotation: rotation)
        if camera.panMode {
            // Pan mode: dragging the button around the face turns the map.
            face.gesture(
                DragGesture(minimumDistance: 0, coordinateSpace: .named(Self.space))
                    .onChanged { value in
                        let moved = hypot(value.location.x - value.startLocation.x,
                                          value.location.y - value.startLocation.y) > 4
                        guard moved || turnFrom != nil else { return }
                        let from = turnFrom ?? value.startLocation
                        let deg = MapTiles.turnDeg(pivot: (Double(pivot.x), Double(pivot.y)),
                                                   from: (Double(from.x), Double(from.y)),
                                                   to: (Double(value.location.x), Double(value.location.y)))
                        camera.rotate(byDeg: deg, headingTrue: heading)
                        camera.touchPan(nowMs: currentTimeMs())
                        turnFrom = value.location
                    }
                    .onEnded { _ in
                        if turnFrom == nil { camera.tapOrientation(headingAvailable: heading != nil) }
                        turnFrom = nil
                    }
            )
        } else {
            // A plain tap target: a swipe starting here still changes page.
            face.onTapGesture { camera.tapOrientation(headingAvailable: heading != nil) }
        }
    }

    private func orientationFace(rotation: Double) -> some View {
        let headingUp = camera.headingUp(headingTrue: heading)
        return ZStack {
            Circle().fill(Color.black.opacity(0.75))
            Circle().strokeBorder(headingUp ? Color.userBlue : Color.white.opacity(heading == nil ? 0.25 : 0.5),
                                  lineWidth: headingUp ? 2 : 1)
            Needle()
                .padding(6)
                .rotationEffect(.degrees(rotation))
        }
        .frame(width: Self.controlSize, height: Self.controlSize)
        .contentShape(Circle())
        .accessibilityElement()
        .accessibilityLabel(headingUp ? "Heading up" : camera.orientation == .free ? "Map turned" : "North up")
        .accessibilityHint(heading == nil ? "Heading up needs the compass" : "")
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { camera.tapOrientation(headingAvailable: heading != nil) }
    }

    /// Filled while following the watch; tap: re-centre and follow, or
    /// (already following) back to the fitted zoom; ends pan mode.
    private var locateButton: some View {
        Button { camera.tapLocate() } label: {
            ZStack {
                Circle().fill(Color.black.opacity(0.75))
                Circle().strokeBorder(camera.follow ? Color.userBlue : Color.white.opacity(0.5),
                                      lineWidth: camera.follow ? 2 : 1)
                Image(systemName: camera.follow ? "location.fill" : "location")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(camera.follow ? Color.userBlue : Color.white)
            }
            .frame(width: Self.controlSize, height: Self.controlSize)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(camera.follow ? "Following the watch, fit the target" : "Re-centre on the watch")
    }

    @ViewBuilder
    private func content(_ t: TargetDisplay, count: Int, onMap: Bool, user: UserPosition?,
                         frame: MapFrame?) -> some View {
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
                let hints = mapHints(t, user: user, frame: frame)
                if !hints.isEmpty {
                    VStack(spacing: 1) {
                        ForEach(hints, id: \.self) { hint in
                            Text(hint.text)
                                .foregroundStyle(hint.warn ? Color.orange : Color.onPlateSecondary)
                        }
                    }
                    .font(.footnote)
                    .multilineTextAlignment(.center)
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
                center(t, user: user).frame(maxHeight: .infinity)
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

    /// Bearing (`true` or `mag` spelled out) and fix age, one line, as on
    /// Wear OS (WatchCore `bearingLine`).
    private func bearingLine(_ t: TargetDisplay) -> some View {
        Text(t.bearingLine)
            .font(.caption2.monospacedDigit())
            .lineLimit(1)
            .minimumScaleFactor(0.7)
    }

    /// The hints above the distance on the map (the cue on the map
    /// replaces the big arrow), at most two: pan mode, the position, the
    /// "look around" radius, why no tiles show (WatchCore `tileHint`), and
    /// the heading (WatchCore `headingHint`: no compass, calibration).
    private func mapHints(_ t: TargetDisplay, user: UserPosition?, frame: MapFrame?) -> [MapHint] {
        var out: [MapHint] = []
        if camera.panMode { out.append(MapHint("Drag to move the map", false)) }
        if user?.source == .phone {
            out.append(MapHint(location.denied ? "Phone GPS · allow watch location in Settings" : "Phone GPS · no watch fix", true))
        } else if location.denied {
            out.append(MapHint("Allow location for GS26 in Settings › Privacy & Security", false))
        } else if user == nil {
            out.append(MapHint("Waiting for watch GPS", false))
        } else if let near = t.nearText {
            out.append(MapHint(near, true))
        }
        if let frame, let hint = MapTiles.tileHint(enabled: link.settings?.map.enabled ?? true, manifest: link.tiles.manifest,
                                                   cached: link.tiles.keys, viewCovered: frame.covered,
                                                   at: frame.center) {
            out.append(MapHint(hint, false))
        }
        if let hint = Compass.headingHint(onMap: true, compass: location.headingAvailable,
                                          calibrate: location.needsCalibration, orientation: camera.orientation) {
            out.append(MapHint(hint, location.headingAvailable))
        }
        return Array(out.prefix(2))
    }

    @ViewBuilder
    private func center(_ t: TargetDisplay, user: UserPosition?) -> some View {
        if location.denied && user == nil {
            HintText("Allow location for GS26 in Settings › Privacy & Security")
        } else if user == nil {
            HintText("Waiting for watch GPS")
        } else if let near = t.nearText {
            HintText(near)
        } else if !location.headingAvailable,
                  let hint = Compass.headingHint(onMap: false, compass: false, calibrate: false,
                                                 orientation: camera.orientation) {
            HintText(hint)
        } else {
            VStack(spacing: 2) {
                if let rotation = t.arrowRotation {
                    ArrowView(rotation: rotation, predicted: t.predicted)
                        .opacity(location.needsCalibration ? 0.4 : 1)
                }
                if let hint = Compass.headingHint(onMap: false, compass: true, calibrate: location.needsCalibration,
                                                  orientation: camera.orientation) {
                    HintText(hint)
                }
                if user?.source == .phone {
                    HintText("Phone GPS · no watch fix")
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
    /// The watch dot and the active map controls.
    static let userBlue = Color(red: 0.31, green: 0.76, blue: 0.97)
}

/// Compass needle for the orientation button: red tip to north.
private struct Needle: View {
    var body: some View {
        Canvas { context, size in
            let c = CGPoint(x: size.width / 2, y: size.height / 2)
            let half = min(size.width, size.height) / 2
            let w = half * 0.42
            var north = Path()
            north.move(to: CGPoint(x: c.x, y: c.y - half))
            north.addLine(to: CGPoint(x: c.x + w, y: c.y))
            north.addLine(to: CGPoint(x: c.x - w, y: c.y))
            north.closeSubpath()
            var south = Path()
            south.move(to: CGPoint(x: c.x, y: c.y + half))
            south.addLine(to: CGPoint(x: c.x + w, y: c.y))
            south.addLine(to: CGPoint(x: c.x - w, y: c.y))
            south.closeSubpath()
            context.fill(north, with: .color(Color(red: 1, green: 0.32, blue: 0.32)))
            context.fill(south, with: .color(.white))
        }
    }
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
