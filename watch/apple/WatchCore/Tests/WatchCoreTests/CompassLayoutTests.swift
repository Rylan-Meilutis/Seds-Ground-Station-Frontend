import Foundation
import XCTest
@testable import WatchCore

/// `compass_layout` vectors (the Wear OS core checks the same): at 41, 45
/// and 46 mm (and 40 mm) with the longest strings, no compass text crosses
/// a map button, the needle, the band of the watch dot or the screen edge.
final class CompassLayoutTests: XCTestCase {
    struct Controls: Decodable { let size: Double; let step: Double; let left: Double; let right: Double }
    struct Screen: Decodable {
        let name: String
        let width: Double
        let height: Double
        let round: Bool
        let safe_top: Double
        let safe_bottom: Double
        let dot_at_screen_centre: Bool
        let controls: Controls
        let heights: [String: Double]
        let expect_dropped: [String]
        let expect_dropped_without_banner: [String]
    }
    struct Block: Decodable { let lines: [String]; let longest: [String: StatusTests.AnyJSON]; let screens: [Screen] }
    struct Vectors: Decodable { let compass_layout: Block }

    static func loadVectors() throws -> Block {
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let url = packageDir.appendingPathComponent("../../test-vectors.json").standardizedFileURL
        return try JSONDecoder().decode(Vectors.self, from: Data(contentsOf: url)).compass_layout
    }

    func testNoTextOverlapsAButtonAtEveryWatchSize() throws {
        let block = try Self.loadVectors()
        XCTAssertTrue(["apple_41mm", "apple_45mm", "apple_46mm"].allSatisfy { n in block.screens.contains { $0.name == n } })
        XCTAssertEqual(block.lines, CompassLine.allCases.map(\.rawValue))
        for v in block.screens {
            let screen = CompassScreen(width: v.width, height: v.height, round: v.round, safeTop: v.safe_top,
                                       safeBottom: v.safe_bottom, dotAtScreenCentre: v.dot_at_screen_centre)
            let controls = CompassControls(size: v.controls.size, step: v.controls.step,
                                           leftMargin: v.controls.left, rightMargin: v.controls.right)
            var heights: [CompassLine: Double] = [:]
            for (k, h) in v.heights { heights[CompassLine(rawValue: k)!] = h }
            for (wanted, expect) in [(CompassLine.allCases, v.expect_dropped),
                                     (CompassLine.allCases.filter { $0 != .banner }, v.expect_dropped_without_banner)] {
                let layout = CompassLayout.make(screen: screen, controls: controls, wanted: wanted, heights: heights)
                let name = "\(v.name) \(wanted.count)"
                XCTAssertEqual(layout.dropped.map(\.rawValue).sorted(), expect.sorted(), name)
                XCTAssertNotNil(layout.rect(.title), name)
                XCTAssertNotNil(layout.rect(.distance), name)
                for b in layout.buttons {
                    XCTAssertTrue(screen.contains(b), "\(name): button inside the screen")
                    XCTAssertTrue(layout.controlZone.y <= b.y && b.maxY <= layout.controlZone.maxY, name)
                }
                for (i, item) in layout.lines.enumerated() {
                    let r = item.rect
                    XCTAssertTrue(screen.contains(r), "\(name): \(item.line) leaves the screen")
                    XCTAssertFalse(r.intersects(layout.controlZone), "\(name): \(item.line) in the button band")
                    for b in layout.buttons { XCTAssertFalse(r.intersects(b), "\(name): \(item.line) over a button") }
                    XCTAssertGreaterThanOrEqual(r.width, 90, "\(name): \(item.line) too narrow")
                    for other in layout.lines[(i + 1)...] {
                        XCTAssertFalse(r.intersects(other.rect), "\(name): \(item.line) over \(other.line)")
                    }
                    XCTAssertEqual(r.height, heights[item.line], name)
                }
                // Top lines above the buttons, bottom lines below, in order.
                let ys = layout.lines.map(\.rect.y)
                XCTAssertEqual(ys, ys.sorted(), name)
            }
        }
    }

    func testStatusFoldsIntoOneShortLineAndIcons() {
        XCTAssertNil(CompassLayout.statusText(stale: false, savedPosition: false, predicted: false))
        XCTAssertEqual(CompassLayout.statusText(stale: true, savedPosition: true, predicted: false), "Stale · saved position")
        XCTAssertEqual(CompassLayout.statusText(stale: false, savedPosition: true, predicted: false), "Saved position")
        XCTAssertEqual(CompassLayout.statusText(stale: false, savedPosition: false, predicted: true), "Predicted")
        XCTAssertEqual(CompassLayout.icons(tileHint: "No map tiles yet", compass: false), [.noTiles, .noCompass])
        XCTAssertEqual(CompassLayout.icons(tileHint: nil, compass: true), [])
        // No room for the status line: the stale name turns orange instead.
        let small = CompassLayout.make(screen: CompassScreen(width: 162, height: 197, round: false, safeTop: 28, safeBottom: 15),
                                       wanted: CompassLine.allCases)
        XCTAssertTrue(small.titleMarksStale(stale: true))
        XCTAssertFalse(small.titleMarksStale(stale: false))
        let big = CompassLayout.make(screen: CompassScreen(width: 198, height: 242, round: false, safeTop: 34, safeBottom: 18),
                                     wanted: CompassLine.allCases)
        XCTAssertFalse(big.titleMarksStale(stale: true))
    }
}
