import Foundation
import XCTest
@testable import WatchCore

/// The compass map camera against the `map_view` vectors (the Kotlin
/// MapViewVectorsTest checks the same ones).
final class MapCameraTests: XCTestCase {
    static func vectors() throws -> [String: Any] {
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent() // WatchCoreTests
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // WatchCore
        let url = packageDir.appendingPathComponent("../../test-vectors.json").standardizedFileURL
        let root = try JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any]
        return try XCTUnwrap(root?["map_view"] as? [String: Any])
    }

    private func cases(_ name: String) throws -> [[String: Any]] {
        try XCTUnwrap(Self.vectors()[name] as? [[String: Any]], name)
    }

    private func d(_ v: Any?) -> Double { (v as? NSNumber)?.doubleValue ?? .nan }
    private func dOpt(_ v: Any?) -> Double? { (v as? NSNumber)?.doubleValue }
    private func point(_ v: Any?) -> (x: Double, y: Double) {
        let a = (v as? [NSNumber]) ?? []
        return (a.first?.doubleValue ?? .nan, a.dropFirst().first?.doubleValue ?? .nan)
    }
    private func latLon(_ v: Any?) -> LatLon? {
        guard let a = v as? [NSNumber], a.count == 2 else { return nil }
        return LatLon(lat: a[0].doubleValue, lon: a[1].doubleValue)
    }
    private func assertLatLon(_ got: LatLon?, _ want: LatLon?, _ name: String, file: StaticString = #filePath, line: UInt = #line) {
        guard let got, let want else { return XCTFail("\(name): missing position", file: file, line: line) }
        XCTAssertEqual(got.lat, want.lat, accuracy: 1e-9, name, file: file, line: line)
        XCTAssertEqual(got.lon, want.lon, accuracy: 1e-9, name, file: file, line: line)
    }

    func testScreenAndBack() throws {
        for c in try cases("screen") {
            let name = c["name"] as? String ?? ""
            let center = try XCTUnwrap(latLon(c["center"]))
            let p = MapTiles.screenOffset(lat: d(c["lat"]), lon: d(c["lon"]), centerLat: center.lat, centerLon: center.lon,
                                          zoom: d(c["zoom"]), rotationDeg: d(c["rotation"]))
            XCTAssertEqual(p.x, d(c["x"]), accuracy: 1e-6, name)
            XCTAssertEqual(p.y, d(c["y"]), accuracy: 1e-6, name)
            let back = MapTiles.unproject(x: p.x, y: p.y, centerLat: center.lat, centerLon: center.lon,
                                          zoom: d(c["zoom"]), rotationDeg: d(c["rotation"]))
            assertLatLon(back, LatLon(lat: d(c["lat"]), lon: d(c["lon"])), name)
        }
    }

    func testPan() throws {
        for c in try cases("pan") {
            let center = try XCTUnwrap(latLon(c["center"]))
            let got = MapTiles.panned(centerLat: center.lat, centerLon: center.lon, zoom: d(c["zoom"]),
                                      rotationDeg: d(c["rotation"]), dx: d(c["dx"]), dy: d(c["dy"]))
            assertLatLon(got, latLon(c["new_center"]), c["name"] as? String ?? "")
        }
    }

    func testAngles() throws {
        for c in try cases("twist") {
            let got = MapTiles.twistDeg(a1: point(c["a1"]), a2: point(c["a2"]), b1: point(c["b1"]), b2: point(c["b2"]))
            XCTAssertEqual(got, d(c["deg"]), accuracy: 1e-9, c["name"] as? String ?? "")
        }
        for c in try cases("turn") {
            let got = MapTiles.turnDeg(pivot: point(c["pivot"]), from: point(c["from"]), to: point(c["to"]))
            XCTAssertEqual(got, d(c["deg"]), accuracy: 1e-9, c["name"] as? String ?? "")
        }
        for c in try cases("screen_bearing") {
            XCTAssertEqual(MapTiles.screenAngleDeg(dx: d(c["dx"]), dy: d(c["dy"])), d(c["deg"]), accuracy: 1e-9,
                           c["name"] as? String ?? "")
        }
    }

    func testZoom() throws {
        for c in try cases("zoom_range") {
            let r = MapTiles.viewZoomRange(keys: (c["keys"] as? [String]) ?? [])
            XCTAssertEqual(r.lowerBound, d(c["min"]), accuracy: 1e-9, c["name"] as? String ?? "")
            XCTAssertEqual(r.upperBound, d(c["max"]), accuracy: 1e-9, c["name"] as? String ?? "")
        }
        for c in try cases("view_zoom") {
            let range = d(c["min"])...d(c["max"])
            let camera = MapCamera(zoomOffset: d(c["zoom_offset"]))
            XCTAssertEqual(camera.viewZoom(fit: d(c["fit"]), range: range), d(c["zoom"]), accuracy: 1e-9)
            XCTAssertEqual(MapCamera.clampedOffset(camera.zoomOffset, fit: d(c["fit"]), range: range),
                           d(c["clamped_offset"]), accuracy: 1e-9)
        }
    }

    private func camera(_ o: [String: Any]) -> MapCamera {
        MapCamera(follow: o["follow"] as? Bool ?? false,
                  orientation: MapOrientation(rawValue: o["orientation"] as? String ?? "") ?? .north,
                  center: latLon(o["center"]),
                  heldRotationDeg: d(o["held"]),
                  zoomOffset: d(o["zoom_offset"]))
    }

    func testCameraSequences() throws {
        for c in try cases("camera") {
            let name = c["name"] as? String ?? ""
            let heading = dOpt(c["heading"])
            let available = c["heading_available"] as? Bool ?? false
            var cam = camera(try XCTUnwrap(c["start"] as? [String: Any]))
            for op in (c["ops"] as? [[String: Any]]) ?? [] {
                switch op["op"] as? String {
                case "pan":
                    cam.pan(dx: d(op["dx"]), dy: d(op["dy"]), from: try XCTUnwrap(latLon(op["from"])),
                            zoom: d(op["zoom"]), headingTrue: heading)
                case "rotate":
                    cam.rotate(byDeg: d(op["deg"]), headingTrue: heading, from: try XCTUnwrap(latLon(op["from"])))
                case "orientation": cam.tapOrientation(headingAvailable: available)
                case "locate": cam.tapLocate()
                case "zoom": cam.zoomOffset += d(op["by"])
                case "target": cam.targetChanged()
                case "about":
                    cam.moveAbout(levels: d(op["by"]), deg: d(op["deg"]), from: point(op["from_px"]),
                                  to: point(op["to_px"]), center: try XCTUnwrap(latLon(op["center"])),
                                  fit: d(op["fit"]), range: d(op["min"])...d(op["max"]), headingTrue: heading,
                                  release: op["release"] as? Bool ?? false)
                default: XCTFail("\(name): unknown op")
                }
            }
            let want = try XCTUnwrap(c["expect"] as? [String: Any])
            XCTAssertEqual(cam.follow, want["follow"] as? Bool, name)
            XCTAssertEqual(cam.orientation.rawValue, want["orientation"] as? String, name)
            XCTAssertEqual(cam.heldRotationDeg, d(want["held"]), accuracy: 1e-9, name)
            XCTAssertEqual(cam.zoomOffset, d(want["zoom_offset"]), accuracy: 1e-9, name)
            XCTAssertEqual(cam.rotationDeg(headingTrue: heading), d(want["rotation"]), accuracy: 1e-9, name)
            XCTAssertEqual(cam.headingUp(headingTrue: heading), want["heading_up"] as? Bool, name)
            if let center = latLon(want["center"]) {
                assertLatLon(cam.center, center, name)
            } else {
                XCTAssertNil(cam.center, name)
            }
        }
    }

    /// No compass (the watchOS simulator, watches without one) or an
    /// uncalibrated one: the map still shows, north-up, and heading-up is
    /// not in effect until a heading arrives.
    func testNoHeadingKeepsTheMapNorthUp() throws {
        for c in try cases("show_map") {
            XCTAssertEqual(MapCamera.showsMap(enabled: c["enabled"] as? Bool ?? false,
                                              hasCenter: c["has_center"] as? Bool ?? false),
                           c["expect"] as? Bool, c["name"] as? String ?? "")
        }
        XCTAssertTrue(MapCamera.showsMap(enabled: true, hasCenter: true))
        var cam = MapCamera()
        XCTAssertEqual(cam.orientation, .heading, "heading-up is the default choice")
        XCTAssertEqual(cam.rotationDeg(headingTrue: nil), 0, accuracy: 1e-9)
        XCTAssertFalse(cam.headingUp(headingTrue: nil))
        // Tapping north-up with no heading cannot turn heading-up on.
        cam.tapOrientation(headingAvailable: false)
        XCTAssertEqual(cam.orientation, .north)
        cam.tapOrientation(headingAvailable: false)
        XCTAssertEqual(cam.orientation, .north)
        XCTAssertFalse(cam.headingUp(headingTrue: nil))
        // No wedge without a heading; the arrow toward the target stays.
        let cue = Compass.mapCue(bearingTrue: 58, headingTrue: nil, mapRotationDeg: cam.rotationDeg(headingTrue: nil))
        XCTAssertNil(cue.facingDeg)
        XCTAssertEqual(try XCTUnwrap(cue.arrowDeg), 58, accuracy: 1e-9)
        // The heading comes back: heading-up again (default choice kept).
        let fresh = MapCamera()
        XCTAssertTrue(fresh.headingUp(headingTrue: 90))
        XCTAssertEqual(fresh.rotationDeg(headingTrue: 90), 270, accuracy: 1e-9)
    }

    /// Turning by hand (dragging the orientation button) stops following
    /// where the view is; a tap on it (north-up / heading-up) keeps it.
    func testManualTurnEndsFollowButOrientationTapKeepsIt() {
        let here = LatLon(lat: 32.99, lon: -106.97)
        var turned = MapCamera()
        turned.rotate(byDeg: 10, headingTrue: 80, from: here)
        XCTAssertFalse(turned.follow)
        XCTAssertEqual(turned.center, here)
        XCTAssertEqual(turned.orientation, .free)
        // The map does not jump: the rotation goes on from the one drawn.
        XCTAssertEqual(turned.rotationDeg(headingTrue: 80), normalizeDeg(-80 + 10), accuracy: 1e-9)
        var tapped = MapCamera()
        tapped.tapOrientation(headingAvailable: true)
        XCTAssertTrue(tapped.follow)
        XCTAssertEqual(tapped.orientation, .north)
        tapped.tapOrientation(headingAvailable: true)
        XCTAssertTrue(tapped.follow)
        XCTAssertEqual(tapped.orientation, .heading)
    }

    /// A double tap zooms in one level at the finger: the ground under it
    /// stays under it; while following, about the watch, which stays in the
    /// middle.
    func testDoubleTapZoomsInAtTheFinger() {
        let range = 10.0...17.0
        let here = LatLon(lat: 42.8864, lon: -78.8784)
        var cam = MapCamera(follow: false, orientation: .free, center: here, heldRotationDeg: 30)
        let tap = (x: 40.0, y: -30.0)
        let ground = MapTiles.unproject(x: tap.x, y: tap.y, centerLat: here.lat, centerLon: here.lon, zoom: 14,
                                        rotationDeg: 30)
        cam.moveAbout(levels: MapCamera.doubleTapLevels, deg: 0, from: tap, to: tap, center: here, fit: 14,
                      range: range, headingTrue: nil)
        XCTAssertEqual(cam.viewZoom(fit: 14, range: range), 15, accuracy: 1e-12)
        let center = cam.center ?? here
        let at = MapTiles.screenOffset(lat: ground.lat, lon: ground.lon, centerLat: center.lat, centerLon: center.lon,
                                       zoom: 15, rotationDeg: 30)
        XCTAssertEqual(at.x, tap.x, accuracy: 1e-6)
        XCTAssertEqual(at.y, tap.y, accuracy: 1e-6)
        var following = MapCamera()
        following.moveAbout(levels: MapCamera.doubleTapLevels, deg: 0, from: tap, to: tap, center: here, fit: 14,
                            range: range, headingTrue: 80)
        XCTAssertTrue(following.follow)
        XCTAssertNil(following.center)
        XCTAssertEqual(following.zoomOffset, 1, accuracy: 1e-12)
    }

    /// The crown's range is exactly the zoom range: every detent changes the
    /// zoom, the end detents land on the bounds, and none is left over.
    func testCrownRangeHasNoDeadTravel() {
        let ranges: [ClosedRange<Double>] = [MapTiles.minViewZoom...MapTiles.maxViewZoom, 10.5...18, 11.5...16, 13.5...14,
                                             MapTiles.viewZoomRange(keys: ["14/8000/6000", "16/32000/24000"])]
        let fits = [MapTiles.minFitZoom, 11.3, 12.5, 13.9999999, 14, 15.75, MapTiles.maxFitZoom]
        for range in ranges {
            for fit in fits {
                let name = "fit \(fit) in \(range)"
                let crown = MapCamera.crownRange(fit: fit, range: range)
                XCTAssertEqual(crown.lowerBound, crown.lowerBound.rounded(), name)
                XCTAssertEqual(crown.upperBound, crown.upperBound.rounded(), name)
                let zoom = { (k: Double) in MapCamera(zoomOffset: k).viewZoom(fit: fit, range: range) }
                // The end detents reach the bounds.
                XCTAssertEqual(zoom(crown.lowerBound), range.lowerBound, accuracy: 1e-5, name)
                XCTAssertEqual(zoom(crown.upperBound), range.upperBound, accuracy: 1e-5, name)
                // Every detent moves the zoom (strictly, one way).
                var k = crown.lowerBound
                while k < crown.upperBound {
                    XCTAssertGreaterThan(zoom(k + 1), zoom(k) + MapCamera.crownSlack / 2, "\(name) detent \(k)")
                    k += 1
                }
                // One detent past either end would move nothing: the range is not wider.
                XCTAssertEqual(zoom(crown.lowerBound - 1), zoom(crown.lowerBound), accuracy: 1e-5, name)
                XCTAssertEqual(zoom(crown.upperBound + 1), zoom(crown.upperBound), accuracy: 1e-5, name)
                // The fitted zoom is a detent when it lies in the range.
                if range.contains(fit) { XCTAssertTrue(crown.contains(0), name) }
                // Values from the crown become whole detents inside the range.
                XCTAssertEqual(MapCamera.crownOffset(crown.upperBound + 5, fit: fit, range: range), crown.upperBound, name)
                XCTAssertEqual(MapCamera.crownOffset(crown.lowerBound - 5, fit: fit, range: range), crown.lowerBound, name)
                XCTAssertEqual(MapCamera.crownOffset(0.2, fit: fit, range: range),
                               min(max(0, crown.lowerBound), crown.upperBound), name)
            }
        }
        // The old range (from the cached levels minus the fit bounds) was wider than the zoom moved.
        let range = 10.5...18.0
        let old = (range.lowerBound - MapTiles.maxFitZoom)...(range.upperBound - MapTiles.minFitZoom)
        let crown = MapCamera.crownRange(fit: 14, range: range)
        XCTAssertLessThan(old.lowerBound, crown.lowerBound)
        XCTAssertEqual(crown, -4...4)
    }

    /// Where a drag goes from its start point and direction: the interior
    /// moves the map, an edge swipe the right way pages (once it has gone
    /// far enough), anything else from the edge does nothing.
    func testMapDragRouteSendsEdgeSwipesToThePager() throws {
        let want: [String: MapDragRoute] = ["map": .map, "previous": .page(-1), "next": .page(1), "none": .nothing]
        let all = try cases("map_drag_route")
        XCTAssertFalse(all.isEmpty)
        for c in all {
            let name = c["name"] as? String ?? ""
            let route = MapDrag.route(startX: d(c["start_x"]), width: d(c["width"]), dx: d(c["dx"]), dy: d(c["dy"]))
            XCTAssertEqual(route, want[c["route"] as? String ?? ""], name)
        }
        // The interior always moves the map, whichever way the finger goes.
        for (dx, dy) in [(60.0, 0.0), (-60.0, 0.0), (0.0, 60.0), (2.0, 1.0)] {
            XCTAssertEqual(MapDrag.route(startX: 99, width: 198, dx: dx, dy: dy), .map)
        }
        // An edge drag never moves the map.
        for (dx, dy) in [(5.0, 0.0), (0.0, 60.0), (-40.0, 0.0)] {
            XCTAssertNotEqual(MapDrag.route(startX: 2, width: 198, dx: dx, dy: dy), .map)
        }
    }

    /// On the map page the crown zooms, one detent per level, whether or
    /// not tiles are cached (nothing cached: the 10-17 range); it never pages.
    func testCrownZoomsTheMapWithOrWithoutTiles() throws {
        let all = try cases("crown_zoom").filter { $0["platform"] as? String == "apple" }
        XCTAssertFalse(all.isEmpty)
        for c in all {
            let name = c["name"] as? String ?? ""
            let range = d(c["min"])...d(c["max"])
            XCTAssertEqual(MapCamera.crownOffset(d(c["crown"]), fit: d(c["fit"]), range: range), d(c["zoom_offset"]),
                           accuracy: 1e-9, name)
        }
        // Nothing cached: the crown still has a range to zoom over.
        let empty = MapTiles.viewZoomRange(keys: [String]())
        XCTAssertEqual(empty, MapTiles.minViewZoom...MapTiles.maxViewZoom)
        let crown = MapCamera.crownRange(fit: 15, range: empty)
        XCTAssertLessThan(crown.lowerBound, 0)
        XCTAssertGreaterThan(crown.upperBound, 0)
        XCTAssertEqual(MapCamera(zoomOffset: MapCamera.crownOffset(1, fit: 15, range: empty))
                        .viewZoom(fit: 15, range: empty), 16, accuracy: 1e-9)
    }

    /// The crown zooms the map on the compass page only, and that page
    /// shows no scroll bar or crown indicator (`page_crown` vectors).
    func testPageCrownZoomsOnlyTheMapAndHidesItsIndicator() throws {
        let kinds: [String: PageKind] = ["items": .items, "cycle": .cycle, "compass": .compass, "voice": .voice,
                                         "dashboard": .dashboard, "actions": .actions]
        let all = try cases("page_crown")
        XCTAssertFalse(all.isEmpty)
        for c in all {
            let raw = c["page"] as? String ?? ""
            let kind = kinds[raw] ?? .unknown(raw)
            XCTAssertEqual(MapCrown.zoomsMap(page: kind), c["zooms_map"] as? Bool, raw)
            XCTAssertEqual(MapCrown.showsScrollIndicator(page: kind), c["scroll_indicator"] as? Bool, raw)
        }
        XCTAssertTrue(MapCrown.zoomsMap(page: .compass))
        XCTAssertFalse(MapCrown.showsScrollIndicator(page: .compass))
    }

    /// A drag on the map pans it and leaves follow mode; one from the left or
    /// right edge changes page instead.
    func testMapDragPansAndEdgesChangePage() throws {
        // The shared vectors (the Wear OS core checks the same ones).
        for c in try cases("map_drag") {
            let kind: MapDrag = MapDrag.kind(startX: d(c["start_x"]), width: d(c["width"]))
            let want: [String: MapDrag] = ["pan": .pan, "left_edge": .leftEdge, "right_edge": .rightEdge]
            XCTAssertEqual(kind, want[c["kind"] as? String ?? ""], c["name"] as? String ?? "")
        }
        let width = 198.0
        XCTAssertEqual(MapDrag.kind(startX: 100, width: width), .pan)
        XCTAssertEqual(MapDrag.kind(startX: MapDrag.pageEdge + 1, width: width), .pan)
        XCTAssertEqual(MapDrag.kind(startX: 3, width: width), .leftEdge)
        XCTAssertEqual(MapDrag.kind(startX: width - 3, width: width), .rightEdge)
        XCTAssertEqual(MapDrag.leftEdge.pageStep(dx: 60, dy: 10), -1)
        XCTAssertEqual(MapDrag.rightEdge.pageStep(dx: -60, dy: 10), 1)
        XCTAssertNil(MapDrag.leftEdge.pageStep(dx: -60, dy: 0), "the wrong way")
        XCTAssertNil(MapDrag.rightEdge.pageStep(dx: -10, dy: 0), "too short")
        XCTAssertNil(MapDrag.leftEdge.pageStep(dx: 40, dy: 80), "mostly vertical")
        XCTAssertNil(MapDrag.pan.pageStep(dx: 80, dy: 0), "a pan never pages")
        let order = ["dashboard", "data", "actions", "compass", "settings"]
        XCTAssertEqual(MapDrag.page(order, from: "compass", step: 1), "settings")
        XCTAssertEqual(MapDrag.page(order, from: "compass", step: -1), "actions")
        XCTAssertNil(MapDrag.page(order, from: "settings", step: 1))
        XCTAssertNil(MapDrag.page(order, from: "dashboard", step: -1))
        XCTAssertNil(MapDrag.page(order, from: "gone", step: 1))
        // A pan leaves follow mode; locate follows again.
        var cam = MapCamera()
        XCTAssertTrue(cam.follow)
        cam.pan(dx: 20, dy: 0, from: LatLon(lat: 10, lon: 20), zoom: 15, headingTrue: nil)
        XCTAssertFalse(cam.follow)
        XCTAssertNotNil(cam.center)
        cam.tapLocate()
        XCTAssertTrue(cam.follow)
        XCTAssertNil(cam.center)
    }

    func testHeadingHint() throws {
        for c in try cases("heading_hint") {
            let got = Compass.headingHint(onMap: c["on_map"] as? Bool ?? false, compass: c["compass"] as? Bool ?? false,
                                          calibrate: c["calibrate"] as? Bool ?? false,
                                          orientation: MapOrientation(rawValue: c["orientation"] as? String ?? "") ?? .north)
            XCTAssertEqual(got, c["expect"] as? String, c["name"] as? String ?? "")
        }
    }

    func testBearingLine() throws {
        for c in try cases("bearing_line") {
            XCTAssertEqual(Compass.bearingLine(bearingText: c["bearing_text"] as? String, ageLine: c["age_line"] as? String ?? ""),
                           c["expect"] as? String, c["name"] as? String ?? "")
        }
    }

    func testUserPosition() throws {
        for c in try cases("user_position") {
            let name = c["name"] as? String ?? ""
            var fix: PhoneFix?
            if let raw = c["phone_fix"] as? [String: Any] {
                fix = try JSONDecoder().decode(PhoneFix.self, from: JSONSerialization.data(withJSONObject: raw))
            }
            let got = Compass.userPosition(watch: latLon(c["watch"]), phoneFix: fix,
                                           receivedAtMs: (c["received_ms"] as? NSNumber)?.int64Value ?? 0,
                                           nowMs: (c["now_ms"] as? NSNumber)?.int64Value ?? 0)
            guard let want = c["expect"] as? [String: Any] else {
                XCTAssertNil(got, name)
                continue
            }
            assertLatLon(got?.position, LatLon(lat: d(want["lat"]), lon: d(want["lon"])), name)
            XCTAssertEqual(got?.source.rawValue, want["source"] as? String, name)
            if let age = want["age_ms"] as? NSNumber { XCTAssertEqual(got?.ageMs, age.int64Value, name) }
        }
    }

    func testSnapshotCarriesPhoneFix() throws {
        let s = try XCTUnwrap(Snapshot.parse(#"{"v":1,"phone_fix":{"lat":32.99,"lon":-106.97,"age_ms":1500,"acc_m":4.5}}"#))
        XCTAssertEqual(s.phoneFix, PhoneFix(lat: 32.99, lon: -106.97, ageMs: 1500, accM: 4.5))
        XCTAssertNil(Snapshot.parse(#"{"v":1}"#)?.phoneFix)
        // A broken fix never breaks the snapshot.
        let broken = try XCTUnwrap(Snapshot.parse(#"{"v":1,"phone_fix":{"age_ms":3}}"#))
        XCTAssertNil(broken.phoneFix)
    }

    /// The plain grid where no tile is cached (`map_grid` vectors; the Kotlin test checks the same).
    func testPlainGrid() throws {
        for c in try cases("map_grid") {
            let name = c["name"] as? String ?? ""
            let g = try XCTUnwrap(MapGrid.of(centerLat: d(c["lat"]), centerLon: d(c["lon"]), zoom: d(c["zoom"]),
                                             metric: c["metric"] as? Bool ?? true), name)
            XCTAssertEqual(g.label, c["label"] as? String, name)
            XCTAssertEqual(g.stepM, d(c["step_m"]), accuracy: 1e-9, name)
            XCTAssertEqual(g.cellPx, d(c["cell_px"]), accuracy: 1e-6, name)
            XCTAssertEqual(g.phaseX, d(c["phase_x"]), accuracy: 1e-6, name)
            XCTAssertEqual(g.phaseY, d(c["phase_y"]), accuracy: 1e-6, name)
            XCTAssertTrue(g.cellPx >= MapGrid.minCellPx && g.phaseX <= 0 && g.phaseX > -g.cellPx, name)
        }
        XCTAssertNil(MapGrid.of(centerLat: .nan, centerLon: 0, zoom: 15, metric: true))
    }
}
