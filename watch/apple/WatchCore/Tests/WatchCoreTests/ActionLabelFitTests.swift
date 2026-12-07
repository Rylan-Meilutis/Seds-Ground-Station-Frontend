import Foundation
import XCTest
@testable import WatchCore

/// Every label the station can put on the watch's Actions tab is whole on
/// the smallest Apple Watches (40 and 41 mm) and the larger ones: each
/// section's header title beside the time, with its "n/m" part
/// (`ActionHeaderText`: one line shrunk at most to `titleMinimumScale`,
/// else two lines at that size, never cut with an ellipsis), and each
/// button's name on at most two lines of the button's text width
/// (`ActionTileText.layout`, shrunk at most to `minimumScale`, never cut).
///
/// Width model (conservative, a little wide for San Francisco semibold):
/// per-character advances in em, `ActionTileMetrics.estimatedWidth`:
/// i I l j . , : ; ' | ! and space 0.28; f t r J ( ) - / 0.40; m w 0.86;
/// M W 0.94; other capitals 0.68; digits 0.62; everything else 0.58.
///
/// The labels come from the GroundStation26 contract fixture
/// `watch/action-labels.json` (every mode's watch-eligible actions and every
/// section label; UI copy in tests/fixtures/backend-contract), so a label
/// added or lengthened at the station fails here. The pages are built from
/// all of them at once, more than any one mode serves, so the page counts in
/// the titles are an upper bound. Same checks as the Wear core
/// `ActionLabelFitTest.kt`.
final class ActionLabelFitTests: XCTestCase {
    struct Label: Decodable { let section: String; let label: String }
    struct Action: Decodable { let cmd: String; let label: String; let section: String }
    struct Fixture: Decodable { let section_labels: [Label]; let actions: [Action] }

    static func loadFixture() throws -> Fixture {
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let url = packageDir
            .appendingPathComponent("../../../tests/fixtures/backend-contract/watch/action-labels.json")
            .standardizedFileURL
        return try JSONDecoder().decode(Fixture.self, from: Data(contentsOf: url))
    }

    /// Every action, grouped by section in the served order (Safety first).
    static func actions(_ f: Fixture) -> [PageAction] {
        let order = f.section_labels.map(\.section)
        let label = Dictionary(uniqueKeysWithValues: f.section_labels.map { ($0.section, $0.label) })
        return f.actions
            .sorted { (order.firstIndex(of: $0.section) ?? order.count) < (order.firstIndex(of: $1.section) ?? order.count) }
            .map { PageAction(cmd: $0.cmd, label: $0.label, abort: $0.cmd == "Abort", section: label[$0.section]) }
    }

    private func screen(_ s: (name: String, width: Double, height: Double, safeTop: Double, safeBottom: Double))
        -> CompassScreen {
        CompassScreen(width: s.width, height: s.height, round: false, safeTop: s.safeTop, safeBottom: s.safeBottom)
    }

    func testTheFixtureHasTheStationsLabels() throws {
        let f = try Self.loadFixture()
        let labels = Dictionary(uniqueKeysWithValues: f.section_labels.map { ($0.section, $0.label) })
        XCTAssertEqual(labels["safety"], "Safety / Abort")
        XCTAssertEqual(labels["sequences"], "Launch")
        XCTAssertEqual(labels["flight_computer"], "FC")
        XCTAssertEqual(labels.count, 9)
        XCTAssertGreaterThanOrEqual(f.actions.count, 20)
    }

    func testEveryHeaderTitleIsWholeBesideTheTime() throws {
        let f = try Self.loadFixture()
        let all = Self.actions(f)
        XCTAssertTrue(ActionsLockTests.screens.contains { $0.name == "40 mm" })
        for s in ActionsLockTests.screens {
            let device = screen(s)
            let area = ActionsTabLayout.area(screen: device)
            let pages = actionGridPages(all, area: area)
            let shown = Set(pages.compactMap(\.section))
            // Sections with no watch action (Testing, Other) as a lone screen.
            let extra = f.section_labels.map(\.label).filter { !shown.contains($0) }.map {
                ActionGridPage(id: pages.count, section: $0, actions: [], part: 1, parts: 1, shape: area.shape)
            }
            for page in pages + extra {
                let layout = ActionsTabLayout.apple(screen: device, count: max(1, page.actions.count),
                                                    screens: pages.count, shape: area.shape)
                let text = layout.titleText(page.title)
                XCTAssertFalse(text.truncated, "\"\(page.title)\" is cut on \(s.name) (\(layout.title.width) pt)")
                XCTAssertGreaterThanOrEqual(text.scale, ActionTileMetrics.titleMinimumScale - 1e-9)
                XCTAssertLessThanOrEqual(text.lines, ActionTileMetrics.titleMaxLines)
            }
        }
        // Two lines at the smallest size fit the header's height.
        let m = ActionTileMetrics.self
        XCTAssertLessThanOrEqual(Double(m.titleMaxLines) * m.titleFontSize * m.titleMinimumScale * 1.2, m.titleHeight)
    }

    func testEveryButtonNameIsWholeOnAtMostTwoLines() throws {
        let all = Self.actions(try Self.loadFixture())
        for s in ActionsLockTests.screens {
            let area = ActionsTabLayout.area(screen: screen(s))
            let shape = area.shape
            let lines = min(ActionGridArea.wrapLines, area.lines(shape))
            XCTAssertEqual(lines, 2, s.name)
            let room = area.textWidth(shape)
            for action in all {
                let text = ActionTileText.layout(action.label, room: room, lines: lines)
                XCTAssertFalse(text.truncated, "\"\(action.label)\" is cut on \(s.name) (\(room) pt, \(lines) lines)")
                XCTAssertGreaterThanOrEqual(text.scale, ActionTileMetrics.minimumScale - 1e-9)
            }
        }
    }

    /// The phone's state badges (`tile_style::tile_state`, the timed
    /// operation's and the sequence's labels) go on a line of their own under
    /// a name only where the name stays whole at the same size on one line
    /// fewer: a badge never cuts or shrinks a name.
    func testAStateBadgeNeverCutsOrShrinksAName() throws {
        let all = Self.actions(try Self.loadFixture())
        let badges = ["Disabled", "Unconfirmed", "Complete", "In progress", "Paused", "Status unavailable",
                      "Sending", "Retracting", "Retracting?", "Retracted", "Failed"]
        XCTAssertLessThanOrEqual(ActionTileMetrics.badgeFontSize * 1.2, ActionTileMetrics.lineHeight)
        for s in ActionsLockTests.screens {
            let area = ActionsTabLayout.area(screen: screen(s))
            let shape = area.shape
            let lines = min(ActionGridArea.wrapLines, area.lines(shape))
            let room = area.textWidth(shape)
            var shown = 0
            for action in all {
                for badge in badges {
                    for locked in [false, true] {
                        let plain = ActionTileText.tile(action.label, room: room, lines: lines, locked: locked)
                        let text = ActionTileText.tile(action.label, room: room, lines: lines, locked: locked,
                                                       stateBadge: badge)
                        XCTAssertEqual(text.scale, plain.scale, "\(action.label) \(badge) \(s.name)")
                        XCTAssertEqual(text.truncated, plain.truncated, "\(action.label) \(badge) \(s.name)")
                        XCTAssertEqual(text.badge, plain.badge, "\(action.label) \(badge) \(s.name)")
                        if text.stateBadge != nil { shown += 1 }
                    }
                }
            }
            XCTAssertGreaterThan(shown, 0, s.name)
        }
    }

    func testTheHeaderWrapsBeforeItCutsAndTheCheckCatchesATooLongLabel() {
        // 40 mm: about 53 pt of title. "Safety / Abort" needs two lines there.
        let safety = ActionHeaderText.layout("Safety / Abort", room: 53)
        XCTAssertEqual(safety, ActionHeaderText(scale: ActionTileMetrics.titleMinimumScale, lines: 2, truncated: false))
        XCTAssertEqual(ActionHeaderText.layout("Launch", room: 53), ActionHeaderText(scale: 1, lines: 1, truncated: false))
        XCTAssertTrue(ActionHeaderText.layout("Sequences & launch 2/2", room: 53).truncated)
        XCTAssertTrue(ActionTileText.layout("Supercalifragilisticexpialidocious", room: 60, lines: 2).truncated)
    }
}
