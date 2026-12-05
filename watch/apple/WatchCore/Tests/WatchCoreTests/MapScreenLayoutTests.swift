import Foundation
import XCTest
@testable import WatchCore

/// The compass map page on every Apple Watch size (the Wear OS core's
/// MapScreenLayoutTest checks the round faces): the map fills the whole
/// screen, both map buttons sit on the right, stacked, clear of the time and
/// the page dots; the orientation button's state machine (`orientation_tap`
/// vectors); the line under the name (the distance only when the distance
/// line found no room, else nothing).
final class MapScreenLayoutTests: XCTestCase {
    /// The page's buttons (CompassPage.controls).
    private let controls = CompassControls(size: 28, step: 34, leftMargin: 6, rightMargin: 6)

    func testTheMapFillsTheScreenAndTheButtonsSitRightClearOfTheChrome() {
        for s in ActionsLockTests.screens {
            let top = AppleWatchChrome.top(safeInset: s.safeTop)
            let bottom = AppleWatchChrome.bottom(safeInset: s.safeBottom)
            let screen = CompassScreen(width: s.width, height: s.height, round: false, safeTop: top, safeBottom: bottom)
            XCTAssertEqual(screen.mapRect, LayoutRect(x: 0, y: 0, width: s.width, height: s.height), s.name)
            let layout = CompassLayout.make(screen: screen, controls: controls, wanted: CompassLine.allCases)
            XCTAssertEqual(layout.buttons.count, 2, s.name)
            let orientation = layout.buttons[0], locate = layout.buttons[1]
            XCTAssertEqual(orientation.x, locate.x, accuracy: 1e-9, "\(s.name): one column")
            XCTAssertGreaterThan(orientation.x, s.width / 2, "\(s.name): on the right")
            XCTAssertLessThanOrEqual(orientation.maxY, locate.y, "\(s.name): orientation above locate")
            // The time in the top-trailing corner, the page dots at the bottom centre.
            let clock = LayoutRect(x: s.width - AppleWatchChrome.clockWidth, y: 0,
                                   width: AppleWatchChrome.clockWidth, height: max(AppleWatchChrome.clockHeight, s.safeTop))
            let dots = LayoutRect(x: s.width / 2 - AppleWatchChrome.pageDotsWidth / 2, y: s.height - bottom,
                                  width: AppleWatchChrome.pageDotsWidth, height: bottom)
            for b in layout.buttons {
                XCTAssertTrue(screen.contains(b), "\(s.name): button inside the screen")
                XCTAssertFalse(b.intersects(clock), "\(s.name): button under the time")
                XCTAssertFalse(b.intersects(dots), "\(s.name): button over the page dots")
                XCTAssertGreaterThanOrEqual(b.y, top, "\(s.name): below the time band")
                XCTAssertLessThanOrEqual(b.maxY, s.height - bottom, "\(s.name): above the page dots band")
                for (line, r) in layout.lines { XCTAssertFalse(r.intersects(b), "\(s.name): \(line) over a button") }
            }
        }
    }

    func testOrientationTapStateMachine() throws {
        let root = try TileSourcesTests.vectorRoot()
        let block = try XCTUnwrap(root["orientation_tap"] as? [String: Any])
        for c in try XCTUnwrap(block["cases"] as? [[String: Any]]) {
            let name = c["name"] as? String ?? ""
            let start = MapCamera(follow: c["follow"] as? Bool ?? false,
                                  orientation: try XCTUnwrap(MapOrientation(rawValue: c["orientation"] as? String ?? ""), name))
            let available = c["heading_available"] as? Bool ?? false
            XCTAssertEqual(start.orientationButton(headingAvailable: available).rawValue, c["button_before"] as? String, name)
            var after = start
            let tap = after.tapOrientation(headingAvailable: available)
            XCTAssertEqual(tap.rawValue, c["want_tap"] as? String, name)
            XCTAssertEqual(after.orientation.rawValue, c["want_orientation"] as? String, name)
            if let follow = c["want_follow"] as? Bool { XCTAssertEqual(after.follow, follow, name) }
            XCTAssertEqual(after.orientationButton(headingAvailable: available).rawValue, c["button_after"] as? String, name)
        }
        // Without a compass a tap never looks like nothing happened: it says so.
        var cam = MapCamera()
        XCTAssertEqual(cam.tapOrientation(headingAvailable: false), .noCompass)
        XCTAssertTrue(OrientationButton.noCompass.label.hasPrefix("No compass"))
        XCTAssertEqual(OrientationButton.noCompassNotice, "No compass · drag to turn")
    }

    func testSubtitleShowsTheDistanceOnlyWhenTheDistanceLineIsMissing() {
        // The distance under the name only when the big distance line is not
        // shown; while the watch has no position, nothing.
        XCTAssertEqual(CompassLayout.subtitleText(distance: "1.46 km", distanceShown: false), "1.46 km")
        XCTAssertNil(CompassLayout.subtitleText(distance: "1.46 km", distanceShown: true))
        XCTAssertNil(CompassLayout.subtitleText(distance: nil, distanceShown: false))
        XCTAssertNil(CompassLayout.subtitleText(distance: nil, distanceShown: true))
        XCTAssertNil(CompassLayout.subtitleText(distance: "", distanceShown: false))
        // No wording for a saved station position: the status has none.
        XCTAssertNil(CompassLayout.statusText(stale: false, predicted: false))
        XCTAssertEqual(CompassLayout.mapLines(banner: false, distanceKnown: false, hint: true, status: false),
                       [.title, .hint])
        // On every size the distance line fits, so `fitted` leaves the line
        // under the name out and the name keeps its place.
        for s in ActionsLockTests.screens {
            let screen = CompassScreen(width: s.width, height: s.height, round: false,
                                       safeTop: AppleWatchChrome.top(safeInset: s.safeTop),
                                       safeBottom: AppleWatchChrome.bottom(safeInset: s.safeBottom))
            for banner in [true, false] {
                let wanted = CompassLayout.mapLines(banner: banner, distanceKnown: true, hint: false, status: true)
                XCTAssertTrue(wanted.contains(.subtitle), s.name)
                let layout = CompassLayout.fitted(screen: screen, controls: controls, wanted: wanted)
                XCTAssertNotNil(layout.rect(.distance), s.name)
                XCTAssertNil(layout.rect(.subtitle), s.name)
                XCTAssertFalse(layout.dropped.contains(.subtitle), "\(s.name): left out, not dropped")
            }
        }
        // No room below the buttons for the distance line (a tall footer
        // under a dot at the screen's middle): the distance moves up under
        // the name instead.
        let tiny = CompassScreen(width: 198, height: 200, round: false, safeTop: 0, safeBottom: 60,
                                 dotAtScreenCentre: true)
        let layout = CompassLayout.fitted(screen: tiny, controls: controls,
                                          wanted: CompassLayout.mapLines(banner: false, distanceKnown: true,
                                                                         hint: false, status: false))
        XCTAssertNil(layout.rect(.distance))
        XCTAssertNotNil(layout.rect(.subtitle))
        XCTAssertEqual(CompassLayout.subtitleText(distance: "1.46 km", distanceShown: layout.rect(.distance) != nil),
                       "1.46 km")
    }
}
