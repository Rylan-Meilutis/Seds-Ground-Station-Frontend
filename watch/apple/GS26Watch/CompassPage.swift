import SwiftUI
import WatchKit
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
/// when a heading arrives. The Digital Crown zooms the map, whether or not
/// tiles are cached (WatchCore `MapCrown`; a detent and a haptic tick per
/// zoom level, its range exactly the zoom range, `MapCamera.crownRange`,
/// 10-17 with nothing cached), so the watch dot, the targets and the arrow
/// scale with or without a background; it never changes page. The page
/// shows no scroll bar and no crown indicator. Paging off the map is the
/// edge swipes and the page dots. Like a maps
/// app, a drag starting inside the map pans it and stops following
/// (WatchCore `MapDrag.route`; the map's drag wins over the page `TabView`
/// inside the map); a swipe starting within `MapDrag.pageEdge` (20 pt) of
/// the left or right edge changes page as soon as it has gone 24 pt
/// sideways (without the map, every swipe does, as on other pages). Zoom:
/// the crown, or a double tap one level in at the finger (a single tap, the next
/// target, waits for it); the locate button returns to the fitted zoom. Dragging the
/// orientation button around the face turns the map and stops following
/// (watchOS has no two-finger rotation). Both buttons sit on the right,
/// stacked about the watch dot: the upper one shows north and switches
/// north-up / heading-up (a tap keeps following; a map turned by hand goes
/// back to north-up; without a compass it is dimmed and struck through, and
/// a tap says "No compass · drag to turn" on the map for a moment). The
/// lower one re-centres on the watch (while following: back to the fitted
/// zoom). The watch dot carries
/// a wedge for the way the watch faces and an arrow toward the target on
/// screen. The text never crosses the buttons (WatchCore `CompassLayout`):
/// above them one banner, the target name (with the distance on a small
/// line under it only when the big distance line below found no room) and
/// one short status line (stale, predicted, and small icons for no map
/// tiles and no compass); below them one hint, the distance and the bearing
/// line,
/// each on a dark plate. Lines that do not fit a small screen are left out,
/// least important first. Switching target returns to the fitted zoom.
/// Without the map, a large arrow sits in the middle.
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
    /// Changes page by -1 / +1: an edge swipe on the map (which the pager
    /// does not see because the map's drag takes the touch). Never the
    /// crown: it zooms.
    var turnPage: (Int) -> Void = { _ in }

    @EnvironmentObject private var link: PhoneLink
    @EnvironmentObject private var location: LocationService
    @State private var selectedId: String?
    @State private var camera = MapCamera()
    /// The crown: zoom levels from the fitted zoom, one detent per level.
    @State private var crownOffset = 0.0
    /// Pan: the drag's translation already applied.
    @State private var appliedDrag = CGSize.zero
    /// The current edge swipe already changed page (once per swipe).
    @State private var dragPaged = false
    /// Rotate control: where the finger was last, nil before it moves.
    @State private var turnFrom: CGPoint?
    @FocusState private var crownFocused: Bool
    /// The view's tiles (`MapBackground`). Fetched when the view changes and
    /// also while it stands still: without a watch fix the map is centred on
    /// a target that never moves (the saved ground station), so a fetch
    /// skipped while the page was off screen (the pager lays out its
    /// neighbours) or before the direct link was set up, or a tile the
    /// station did not serve yet, would otherwise never be asked for again.
    @State private var viewTiles: [String] = []
    /// The dot and heading the map draws between samples (MotionSmoother).
    @State private var smoother = MotionSmoother()
    /// Until when the map says "No compass · drag to turn" (a tap on the
    /// orientation button that had nothing to switch to).
    @State private var noCompassNoticeUntil: Date?
    private static let noticeSeconds: TimeInterval = 2.5
    /// While the map is on screen, missing view tiles are asked for again
    /// this often (each tile at most once a minute, `fetchMissingTiles`).
    private static let tileRetrySeconds: UInt64 = 10

    /// The map buttons; `CompassLayout` keeps the text clear of them.
    private static let controls = CompassControls(size: 28, step: 34, leftMargin: 6, rightMargin: 6)
    private static let controlSize = CGFloat(controls.size)
    /// Room for the opt-in page buttons under the map.
    private static let footerHeight: CGFloat = 50
    private static let space = "compassMap"
    /// The smallest map frame drawn: the first layout pass can report a
    /// zero or partial size, which would put the watch dot off centre.
    private static let minMapSide: CGFloat = 40

    /// The map page shows no scroll bar or crown indicator (WatchCore
    /// `MapCrown.showsScrollIndicator`).
    private static let indicatorShown = MapCrown.showsScrollIndicator(page: .compass)
    private static let crownIndicator: Visibility = indicatorShown ? .automatic : .hidden
    private static let scrollIndicator: ScrollIndicatorVisibility = indicatorShown ? .automatic : .hidden

    var body: some View {
        let crown = crownRange
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let nowMs = currentTimeMs(context.date)
            let user = userPosition(nowMs: nowMs)
            let targets = link.compassDisplays(reading: reading(user), nowMs: nowMs)
            let target = targets.first(where: { $0.id == selectedId }) ?? targets.first
            let onMap = target.map { mapDrawn(selected: $0, user: user) } ?? false
            let frame = target.flatMap { onMap ? mapFrame(selected: $0, user: user) : nil }
            let banner = CompassLayout.banner(link.connectionStatus(nowMs: nowMs), demo: link.snapshot?.mode == .demo)
            // Opt-in page buttons take a row at the bottom; the map's
            // watch dot and its buttons sit in the middle of what is left.
            let footer: CGFloat = actions.isEmpty ? 0 : Self.footerHeight
            ZStack(alignment: .bottom) {
                if let target {
                    // The safe area is read outside the full-screen reader
                    // (inside `.ignoresSafeArea()` it reads zero), and the
                    // text keeps clear of the time and the page dots even
                    // where they reach past it (WatchCore `AppleWatchChrome`).
                    GeometryReader { safe in
                        let insets = safe.safeAreaInsets
                        GeometryReader { geo in
                            let top = AppleWatchChrome.top(safeInset: Double(insets.top))
                            let bottom = AppleWatchChrome.bottom(safeInset: Double(insets.bottom)) + Double(footer)
                            // Nothing until the layout knows the screen.
                            if geo.size.width >= Self.minMapSide && geo.size.height >= Self.minMapSide {
                                let screen = CompassScreen(width: Double(geo.size.width), height: Double(geo.size.height),
                                                           round: false, safeTop: top, safeBottom: bottom)
                                ZStack {
                                    if let frame {
                                        map(selected: target, frame: frame, user: user, size: geo.size,
                                            centerOffsetY: (top - bottom) / 2, targets: targets)
                                    }
                                    text(target, count: targets.count, onMap: onMap, user: user, frame: frame,
                                         banner: banner, screen: screen)
                                        // On the map, touches go through the text to
                                        // the map (pan, tap for the next target).
                                        .allowsHitTesting(!onMap)
                                }
                            }
                        }
                        .ignoresSafeArea()
                    }
                    .transaction { $0.animation = nil }
                } else {
                    VStack(spacing: 2) {
                        if let banner { CompassBanner(line: banner) }
                        Text("No target positions yet")
                            .multilineTextAlignment(.center)
                            .foregroundStyle(.secondary)
                            .frame(maxHeight: .infinity)
                    }
                }
                if !actions.isEmpty {
                    ActionsRow(actions: actions, active: visible)
                }
            }
        }
        // The crown zooms the map, tiles cached or not (WatchCore
        // `MapCrown`): whole zoom levels from the fitted zoom, exactly as far
        // as the zoom changes (no dead travel at either end), a haptic tick
        // per level. It never pages (the edge swipes and the page dots do).
        // No scroll bar and no crown indicator on this page.
        .focusable()
        .focused($crownFocused)
        .digitalCrownRotation($crownOffset, from: crown.lowerBound, through: crown.upperBound, by: 1,
                              sensitivity: .low, isContinuous: false, isHapticFeedbackEnabled: true)
        .digitalCrownAccessory(Self.crownIndicator)
        .scrollIndicators(Self.scrollIndicator)
        .onChange(of: crownOffset) {
            let next = MapCamera.crownOffset(crownOffset, fit: fittedZoom(nowMs: currentTimeMs()), range: zoomRange)
            if next != camera.zoomOffset { camera.zoomOffset = next }
        }
        .onChange(of: crown) { _, range in
            // The fitted zoom moved (walking, another target): stay inside.
            let kept = min(max(crownOffset, range.lowerBound), range.upperBound)
            if kept != crownOffset { crownOffset = kept }
        }
        .onChange(of: camera.zoomOffset) {
            // Zoomed another way (double tap, locate, a new target): the
            // crown follows, so its next detent goes on from there.
            let kept = MapCamera.crownOffset(camera.zoomOffset, fit: fittedZoom(nowMs: currentTimeMs()),
                                             range: zoomRange)
            if kept != crownOffset { crownOffset = kept }
        }
        .onAppear { crownFocused = visible }
        .onChange(of: visible) {
            crownFocused = visible
            if !visible { endDrag() }
        }
        // The view's tiles also when nothing moves (no watch GPS): on
        // screen, then every few seconds while some are missing.
        .task(id: visible) {
            while visible && !Task.isCancelled {
                let keys = viewTiles.isEmpty ? pendingTiles(nowMs: currentTimeMs()) : viewTiles
                if !keys.isEmpty { link.fetchMissingTiles(keys) }
                try? await Task.sleep(nanoseconds: Self.tileRetrySeconds * 1_000_000_000)
            }
        }
    }

    /// The tiles a map centred like this page's would need, for a page that
    /// draws no map yet (no tile cached and a working compass): centred on
    /// the watch, or without a fix on the selected target (the saved ground
    /// station), at the fitted zoom, the whole screen.
    private func pendingTiles(nowMs: Int64) -> [String] {
        guard link.settings?.map.enabled ?? true else { return [] }
        let user = userPosition(nowMs: nowMs)
        let targets = link.compassDisplays(reading: reading(user), nowMs: nowMs)
        guard let target = targets.first(where: { $0.id == selectedId }) ?? targets.first,
              let center = camera.viewCenter(user: followPoint(selected: target.id, user: user))
        else { return [] }
        let zoom = camera.viewZoom(fit: fittedZoom(distanceM: target.distanceM, user: user), range: zoomRange)
        let bounds = WKInterfaceDevice.current().screenBounds
        return MapTiles.visibleTiles(lat: center.lat, lon: center.lon, zoom: zoom, width: Double(bounds.width),
                                     height: Double(bounds.height)).tiles.map(\.tile.key)
    }

    /// Crown range for the selected target's fitted zoom now: whole levels
    /// over the zoom range (10-17 with nothing cached, so the crown zooms
    /// with or without tiles).
    private var crownRange: ClosedRange<Double> {
        MapCamera.crownRange(fit: fittedZoom(nowMs: currentTimeMs()), range: zoomRange)
    }

    private func endDrag() {
        dragPaged = false
        appliedDrag = .zero
        turnFrom = nil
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

    /// Zoom range: the cached tile levels (WatchCore `viewZoomRange`).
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

    /// The fitted zoom for the selected target now (the crown's range).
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
                             predicted: t.predicted, landing: Compass.isLandingTarget(t.id))
        }
        let pivot = CGPoint(x: size.width / 2, y: size.height / 2 + centerOffsetY)
        let fit = fittedZoom(distanceM: selected.distanceM, user: user)
        let _ = smoother.update(user: user, fix: location.location, nowMs: currentTimeMs())
        let _ = smoother.setHeading(heading)
        ZStack {
            // Animation frames only while the dot glides or the heading turns (MotionSmoother).
            TimelineView(.animation(minimumInterval: 1.0 / 30, paused: !smoother.needsFrames(nowMs: currentTimeMs()))) { tl in
                let drawn = smoother.frame(nowMs: currentTimeMs(tl.date), user: user)
                let drawnCenter = camera.follow && user != nil ? (drawn.user ?? center) : center
                MapBackground(
                    tiles: link.tiles,
                    state: MapViewState(center: drawnCenter, zoom: zoom,
                                        rotationDeg: camera.rotationDeg(headingTrue: drawn.heading),
                                        user: drawn.user, bearingTrue: selected.bearingTrue, headingTrue: drawn.heading,
                                        centerOffsetY: centerOffsetY, userFromPhone: user?.source == .phone),
                    markers: markers,
                    size: size,
                    onVisible: { keys in
                        viewTiles = keys
                        if visible { link.fetchMissingTiles(keys) }
                    }
                )
            }
            // One finger on the map, as in a maps app: a drag from the
            // interior pans it and stops following, a drag from the left or
            // right edge changes page as soon as it has gone far enough
            // (WatchCore `MapDrag.route`, once per swipe), a double tap zooms
            // in at the finger, a tap selects the next target (it waits for a
            // second tap, as SwiftUI's taps do). A high-priority drag, so
            // inside the map it wins over the page TabView.
            Color.clear
                .contentShape(Rectangle())
                .onTapGesture(count: 2, coordinateSpace: .named(Self.space)) { location in
                    zoomIn(at: location, pivot: pivot, viewCenter: camera.viewCenter(user: follow) ?? center,
                           fit: fit)
                }
                .onTapGesture { selectNext(after: selected.id, in: targets) }
                .highPriorityGesture(
                    DragGesture(minimumDistance: CGFloat(MapDrag.minimumDistance),
                                coordinateSpace: .named(Self.space))
                        .onChanged { value in
                            let route = MapDrag.route(startX: Double(value.startLocation.x), width: Double(size.width),
                                                      dx: Double(value.translation.width),
                                                      dy: Double(value.translation.height))
                            switch route {
                            case .page(let step):
                                // Only while still on screen, and once per swipe.
                                if !dragPaged && visible {
                                    dragPaged = true
                                    turnPage(step)
                                }
                                return
                            case .nothing:
                                return
                            case .map:
                                break
                            }
                            let dx = value.translation.width - appliedDrag.width
                            let dy = value.translation.height - appliedDrag.height
                            appliedDrag = value.translation
                            camera.pan(dx: Double(dx), dy: Double(dy),
                                       from: camera.viewCenter(user: follow) ?? center, zoom: zoom,
                                       headingTrue: heading)
                        }
                        .onEnded { _ in endDrag() }
                )
                .accessibilityHidden(true)
            // Both buttons on the right (WatchCore `CompassLayout.make`):
            // orientation above locate, clear of the time and the page dots.
            let buttonX = size.width - CGFloat(Self.controls.rightMargin) - Self.controlSize / 2
            let half = CGFloat(Self.controls.step) / 2
            orientationButton(rotation: rotation, pivot: pivot, viewCenter: camera.viewCenter(user: follow) ?? center)
                .position(x: buttonX, y: pivot.y - half)
            locateButton
                .position(x: buttonX, y: pivot.y + half)
        }
        .coordinateSpace(name: Self.space)
    }

    /// A double tap: one zoom level in at the finger (WatchCore
    /// `moveAbout`: the ground under it stays put; while following, about
    /// the watch, which stays in the middle), in whole levels from the
    /// fitted zoom up to the deepest cached level (`MapCamera.crownOffset`):
    /// one crown detent, so the crown stays in step. The locate button
    /// returns to the fitted zoom.
    private func zoomIn(at location: CGPoint, pivot: CGPoint, viewCenter: LatLon, fit: Double) {
        let range = zoomRange
        let next = MapCamera.crownOffset(camera.zoomOffset + MapCamera.doubleTapLevels, fit: fit, range: range)
        guard next != camera.zoomOffset else { return }
        let at = (x: Double(location.x - pivot.x), y: Double(location.y - pivot.y))
        camera.moveAbout(levels: next - camera.zoomOffset, deg: 0, from: at, to: at, center: viewCenter, fit: fit,
                         range: range, headingTrue: heading)
        crownOffset = next
    }

    /// North on screen (red tip); tap: north-up ↔ heading-up, free →
    /// north-up, which keeps following; drag around the face: the map turns
    /// with the finger and stops following (WatchCore `rotate`), as on the
    /// phone. Without a heading it shows north-up with a faint ring:
    /// heading-up is not available until a heading arrives.
    private func orientationButton(rotation: Double, pivot: CGPoint, viewCenter: LatLon) -> some View {
        // Tap: switch orientation; drag around the face: turn the map.
        orientationFace(rotation: rotation).highPriorityGesture(
            DragGesture(minimumDistance: 0, coordinateSpace: .named(Self.space))
                .onChanged { value in
                    let moved = hypot(value.location.x - value.startLocation.x,
                                      value.location.y - value.startLocation.y) > 4
                    guard moved || turnFrom != nil else { return }
                    let from = turnFrom ?? value.startLocation
                    let deg = MapTiles.turnDeg(pivot: (Double(pivot.x), Double(pivot.y)),
                                               from: (Double(from.x), Double(from.y)),
                                               to: (Double(value.location.x), Double(value.location.y)))
                    camera.rotate(byDeg: deg, headingTrue: heading, from: viewCenter)
                    turnFrom = value.location
                }
                .onEnded { _ in
                    if turnFrom == nil { tapOrientation() }
                    turnFrom = nil
                }
        )
    }

    /// A tap: north-up / heading-up / back to north from a turn by hand
    /// (WatchCore `MapCamera.tapOrientation`); without a compass it says
    /// "No compass · drag to turn" on the map for a moment and a light
    /// haptic marks that nothing could switch.
    private func tapOrientation() {
        let result = camera.tapOrientation(headingAvailable: heading != nil)
        if result == .noCompass {
            noCompassNoticeUntil = Date().addingTimeInterval(Self.noticeSeconds)
            WKInterfaceDevice.current().play(.failure)
        } else {
            noCompassNoticeUntil = nil
            WKInterfaceDevice.current().play(.click)
        }
    }

    private func orientationFace(rotation: Double) -> some View {
        let look = camera.orientationButton(headingAvailable: heading != nil)
        return ZStack {
            Circle().fill(Color.black.opacity(0.75))
            Circle().strokeBorder(look == .headingUp ? Color.userBlue : Color.white.opacity(look == .noCompass ? 0.25 : 0.5),
                                  lineWidth: look == .headingUp ? 2 : 1)
            Needle()
                .padding(6)
                .rotationEffect(.degrees(rotation))
                .opacity(look == .noCompass ? 0.45 : 1)
            if look == .noCompass {
                // Struck through: no compass to turn heading-up with.
                Image(systemName: "line.diagonal")
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(Color.white.opacity(0.7))
                    .rotationEffect(.degrees(90))
            }
        }
        .frame(width: Self.controlSize, height: Self.controlSize)
        .contentShape(Circle())
        .accessibilityElement()
        .accessibilityLabel(look.label)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { tapOrientation() }
    }

    /// Filled while following the watch; tap: re-centre and follow, or
    /// (already following) back to the fitted zoom.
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

    /// The lines the page wants now; `CompassLayout` keeps those that fit.
    private func wantedLines(_ t: TargetDisplay, banner: StatusLine?, status: String?, icons: [CompassIcon],
                             hint: MapHint?) -> [CompassLine] {
        var lines: [CompassLine] = [.title, .distance, .bearing]
        if t.distanceM != nil { lines.append(.subtitle) }
        if banner != nil { lines.append(.banner) }
        if status != nil || !icons.isEmpty { lines.append(.status) }
        if hint != nil { lines.append(.hint) }
        return lines
    }

    /// Every line in its own row of `CompassLayout`: above the buttons the
    /// banner, the name and the status line; below them the hint, the
    /// distance and the bearing. Without the map (no buttons) the big arrow
    /// or its hint fills the middle.
    @ViewBuilder
    private func text(_ t: TargetDisplay, count: Int, onMap: Bool, user: UserPosition?, frame: MapFrame?,
                      banner: StatusLine?, screen: CompassScreen) -> some View {
        let tileHint = frame.flatMap { frame in
            MapTiles.tileHint(enabled: link.settings?.map.enabled ?? true, manifest: link.tiles.manifest,
                              cached: link.tiles.keys, viewCovered: frame.covered, at: frame.center,
                              sources: link.tileSources(nowMs: currentTimeMs()))
        }
        // On the map, one short line: why the map is black first (no tiles
        // for the view), else a hint that needs the user.
        let icons = onMap ? CompassLayout.icons(tileHint: nil, compass: location.headingAvailable) : []
        // A tap on the orientation button without a compass says so for a
        // moment, before anything else.
        let notice = onMap && noCompassNoticeUntil.map { $0 > Date() } == true
        let hint = onMap
            ? (notice ? MapHint(OrientationButton.noCompassNotice, true)
                : tileHint.map { MapHint($0, true) } ?? mapHint(t, user: user))
            : nil
        let status = CompassLayout.statusText(stale: t.stale, predicted: t.predicted)
        let layout = textLayout(t, onMap: onMap, banner: banner, status: status, icons: icons, hint: hint,
                                screen: screen)
        let distanceShown = layout.rect(.distance) != nil
        ZStack {
            if !onMap, layout.rect(.title) != nil {
                // Between the title rows and the distance rows.
                let top = layout.lines.filter { $0.line.top }.map(\.rect.maxY).max() ?? screen.safeTop
                let bottom = layout.lines.filter { !$0.line.top }.map(\.rect.y).min() ?? screen.height
                center(t, user: user)
                    .frame(width: CGFloat(screen.width - 24), height: CGFloat(max(0, bottom - top)))
                    .position(x: CGFloat(screen.width / 2), y: CGFloat((top + bottom) / 2))
            }
            ForEach(layout.lines, id: \.line) { item in
                row(item.line, t, count: count, onMap: onMap, banner: banner, status: status, icons: icons,
                    tileHint: tileHint, hint: hint, staleTitle: layout.titleMarksStale(stale: t.stale),
                    distanceShown: distanceShown)
                    .frame(width: CGFloat(item.rect.width), height: CGFloat(item.rect.height))
                    .position(x: CGFloat(item.rect.midX), y: CGFloat(item.rect.midY))
            }
        }
        .contentShape(Rectangle())
        .onTapGesture { selectNext(after: t.id, in: link.compassDisplays(reading: reading(user), nowMs: currentTimeMs())) }
        .accessibilityElement(children: .contain)
        .accessibilityAction(named: Text("Next target")) {
            selectNext(after: t.id, in: link.compassDisplays(reading: reading(user), nowMs: currentTimeMs()))
        }
    }

    /// The lines that fit (WatchCore `CompassLayout.fitted`): the line under
    /// the name carries the distance only when the big distance line found
    /// no room, so the distance is said once and that line is usually empty.
    private func textLayout(_ t: TargetDisplay, onMap: Bool, banner: StatusLine?, status: String?,
                            icons: [CompassIcon], hint: MapHint?, screen: CompassScreen) -> CompassLayout {
        let wanted = onMap
            ? CompassLayout.mapLines(banner: banner != nil, distanceKnown: t.distanceM != nil, hint: hint != nil,
                                     status: status != nil || !icons.isEmpty)
            : wantedLines(t, banner: banner, status: status, icons: icons, hint: hint)
        return CompassLayout.fitted(screen: screen, controls: Self.controls, wanted: wanted)
    }

    /// One line, one line high (shrinks, then truncates).
    @ViewBuilder
    private func row(_ line: CompassLine, _ t: TargetDisplay, count: Int, onMap: Bool, banner: StatusLine?,
                     status: String?, icons: [CompassIcon], tileHint: String?, hint: MapHint?,
                     staleTitle: Bool, distanceShown: Bool) -> some View {
        switch line {
        case .banner:
            if let banner { CompassBanner(line: banner) }
        case .title:
            HStack(spacing: 3) {
                Text(t.label).font(.system(size: 15, weight: .semibold)).lineLimit(1).minimumScaleFactor(0.7)
                    .foregroundStyle(t.predicted ? Color.predicted : staleTitle ? Color.orange : Color.primary)
                if count > 1 { Image(systemName: "chevron.right.circle").font(.system(size: 11)) }
            }
            .onPlate(onMap)
        case .subtitle:
            if let subtitle = CompassLayout.subtitleText(distance: t.distanceM == nil ? nil : t.distanceText,
                                                         distanceShown: distanceShown) {
                Text(subtitle).font(.system(size: 10)).lineLimit(1).minimumScaleFactor(0.7)
                    .foregroundStyle(onMap ? Color.onPlateSecondary : Color.secondary)
                    .onPlate(onMap)
            }
        case .status:
            HStack(spacing: 4) {
                ForEach(icons, id: \.self) { icon in
                    // A struck-through map (no tiles) or compass (no compass).
                    Image(systemName: icon == .noTiles ? "map" : "safari")
                        .overlay(Image(systemName: "line.diagonal").rotationEffect(.degrees(90)))
                        .font(.system(size: 11))
                        .foregroundStyle(Color.onPlateSecondary)
                        .accessibilityLabel(icon == .noTiles ? (tileHint ?? "No map tiles") : "No compass · map north up")
                }
                if let status {
                    Text(status).font(.system(size: 11, weight: .semibold)).lineLimit(1).minimumScaleFactor(0.7)
                        .foregroundStyle(t.stale ? Color.orange : t.predicted ? Color.predicted : Color.onPlateSecondary)
                }
            }
            .onPlate(onMap)
        case .hint:
            if let hint {
                Text(hint.text).font(.system(size: 11)).lineLimit(1).minimumScaleFactor(0.6)
                    .foregroundStyle(hint.warn ? Color.orange : Color.onPlateSecondary)
                    .onPlate(onMap)
            }
        case .distance:
            Text(t.distanceText).font(.system(size: 19, weight: .semibold).monospacedDigit()).lineLimit(1)
                .minimumScaleFactor(0.7)
                .onPlate(onMap)
        case .bearing:
            bearingLine(t).foregroundStyle(onMap ? Color.onPlateSecondary : Color.secondary).onPlate(onMap)
        }
    }

    /// Bearing (`true` or `mag` spelled out) and fix age, one line, as on
    /// Wear OS (WatchCore `bearingLine`).
    private func bearingLine(_ t: TargetDisplay) -> some View {
        Text(t.bearingLine)
            .font(.system(size: 11).monospacedDigit())
            .lineLimit(1)
            .minimumScaleFactor(0.7)
    }

    /// The one hint line on the map (the cue on the map replaces the big
    /// arrow): the position, the "look around" radius, or calibration. No
    /// map tiles and no compass are icons on the status line.
    private func mapHint(_ t: TargetDisplay, user: UserPosition?) -> MapHint? {
        if user?.source == .phone {
            return MapHint(location.denied ? "Phone GPS · allow watch location" : "Phone GPS · no watch fix", true)
        }
        if location.denied { return MapHint("Allow location in Settings", false) }
        if user == nil { return MapHint("Waiting for watch GPS", false) }
        if let near = t.nearText { return MapHint(near, true) }
        if location.headingAvailable,
           let hint = Compass.headingHint(onMap: true, compass: true, calibrate: location.needsCalibration,
                                          orientation: camera.orientation) {
            return MapHint(hint, true)
        }
        return nil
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
    /// Dark rounded backing for text on the map (white text keeps at least
    /// 7:1 contrast on the brightest imagery); nothing off the map.
    @ViewBuilder
    func onPlate(_ onMap: Bool) -> some View {
        if onMap {
            padding(.horizontal, 6)
                .background(Color.black.opacity(0.72), in: RoundedRectangle(cornerRadius: 7, style: .continuous))
        } else {
            self
        }
    }
}

/// The one link banner the compass page has room for (WatchCore
/// `CompassLayout.banner`), one line.
struct CompassBanner: View {
    let line: StatusLine

    var body: some View {
        Text(line.text)
            .font(.system(size: 11, weight: .semibold))
            .lineLimit(1)
            .minimumScaleFactor(0.6)
            .padding(.horizontal, 6)
            .background(line.tone.color.opacity(0.85), in: Capsule())
    }
}

private struct HintText: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.system(size: 13))
            .multilineTextAlignment(.center)
            .minimumScaleFactor(0.7)
            .foregroundStyle(.secondary)
    }
}

extension Color {
    /// Loss-of-signal prediction pink (#f472b6), shared with the station map.
    static let predicted = Color(red: 244.0 / 255, green: 114.0 / 255, blue: 182.0 / 255)
    /// The landing area's colours (the phone's map: `#d8b4fe` over `#0f172a`).
    static let landing = Color(red: 216.0 / 255, green: 180.0 / 255, blue: 254.0 / 255)
    static let landingCasing = Color(red: 15.0 / 255, green: 23.0 / 255, blue: 42.0 / 255)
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
