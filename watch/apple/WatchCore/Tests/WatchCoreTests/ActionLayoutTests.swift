import Foundation
import XCTest
@testable import WatchCore

final class ActionLayoutTests: XCTestCase {
    private func action(_ cmd: String, _ section: String? = nil, confirm: ActionConfirm? = nil) -> PageAction {
        PageAction(cmd: cmd, label: cmd + " label", abort: cmd == "Abort", section: section, confirm: confirm)
    }

    func testGridPagesHoldSixAndStartANewPageForEachSection() {
        let safety = [action("Abort", "Safety / Abort")]
        let fill = (1...8).map { action("Fill\($0)", "Fill system") }
        let fc = (1...2).map { action("Fc\($0)", "Flight computer") }
        let pages = actionGridPages(safety + fill + fc)
        XCTAssertEqual(pages.map(\.actions.count), [1, 6, 2, 2])
        XCTAssertEqual(pages.map(\.title), ["Safety / Abort", "Fill system 1/2", "Fill system 2/2", "Flight computer"])
        XCTAssertEqual(pages.map(\.id), [0, 1, 2, 3])
        XCTAssertTrue(pages.allSatisfy { $0.actions.count <= actionsPerGridPage })
        // No sections (older phone): plain pages of six titled "Actions".
        let plain = actionGridPages((1...7).map { action("A\($0)") })
        XCTAssertEqual(plain.map(\.title), ["Actions 1/2", "Actions 2/2"])
        XCTAssertTrue(actionGridPages([]).isEmpty)
    }

    func testConfirmTextShowsTheExactCommandAndTheStationsText() {
        let confirm = ActionConfirm(title: "Stop the filter?", message: "The FC stops its Kalman filter.", button: "Stop filter")
        let text = ConfirmText(action("KalmanStop", confirm: confirm))
        XCTAssertEqual(text.command, "Sends KalmanStop")
        XCTAssertEqual(text.label, "KalmanStop label")
        XCTAssertEqual(text.title, "Stop the filter?")
        XCTAssertEqual(text.message, "The FC stops its Kalman filter.")
        XCTAssertEqual(text.button, "Stop filter")
        let plain = ConfirmText(action("Dump"))
        XCTAssertNil(plain.title)
        XCTAssertNil(plain.message)
        XCTAssertEqual(plain.button, "Send")
        XCTAssertEqual(ConfirmText(action("Abort")).button, "ABORT")
    }

    func testAbortConfirmIsLiveAtOnceOthersWaitOutADoubleTap() {
        XCTAssertEqual(confirmArmDelayMs(abort: true), 0)
        XCTAssertGreaterThan(confirmArmDelayMs(abort: false), 0)
        XCTAssertLessThan(confirmArmDelayMs(abort: false), 1_000)
    }

    func testMovedAndAddable() {
        XCTAssertEqual(moved(["a", "b", "c"], "a", by: 1), ["b", "a", "c"])
        XCTAssertEqual(moved(["a", "b", "c"], "c", by: -5), ["c", "a", "b"])
        XCTAssertEqual(moved(["a", "b", "c"], "x", by: 1), ["a", "b", "c"])
        XCTAssertEqual(addableEntries(["a", "b", "c"], id: { $0 }, current: ["b"], limit: 3), ["a", "c"])
        XCTAssertEqual(addableEntries(["a", "b", "c"], id: { $0 }, current: ["a", "b"], limit: 2), [])
    }

    func testPagesDecodeTheirKindsActionLimits() throws {
        let many = (1...10).map { #"{"cmd":"C\#($0)","section":"Fill system"}"# }.joined(separator: ",")
        let json = """
        {"v":1,"pages":[{"id":"dashboard","kind":"dashboard","title":"Dashboard","items":["altitude"],"actions":[\(many)]},
                        {"id":"actions","kind":"actions","title":"Actions","items":[],"actions":[\(many)]},
                        {"id":"flight","kind":"items","title":"Flight","items":["altitude"],"actions":[\(many)]}]}
        """
        let s = try XCTUnwrap(Snapshot.parse(json))
        XCTAssertEqual(s.pages.map(\.pageKind), [.dashboard, .actions, .items])
        XCTAssertEqual(s.pages.map(\.actions.count), [maxDashboardActions, 10, maxPageActions])
        XCTAssertEqual(s.pages[1].actions[0].section, "Fill system")
        XCTAssertNil(s.pages[1].actions[0].confirm)
    }

    func testDashboardResolvesToTheStationDefaultsUntilArranged() throws {
        let json = """
        {"v":1,
         "pages":[{"id":"actions","kind":"actions","title":"Actions","items":[],
                   "actions":[{"cmd":"Abort","abort":true,"section":"Safety / Abort"},
                              {"cmd":"Dump","section":"Fill system","confirm":{"title":"Dump?","message":"Opens it.","button":"Dump"}}]}],
         "catalog":{"pages":[{"id":"dashboard","kind":"dashboard","title":"Dashboard","items":["altitude","velocity"],"actions":[{"cmd":"Abort","abort":true}]},
                             {"id":"actions","kind":"actions","title":"Actions","items":[],"actions":[{"cmd":"Abort","abort":true},{"cmd":"Dump"},{"cmd":"Vent"}]},
                             {"id":"flight","kind":"items","title":"Flight","items":["altitude"]}]}}
        """
        let snap = try XCTUnwrap(Snapshot.parse(json))
        let catalog = try XCTUnwrap(snap.catalog?.pages)
        var settings = WatchSettings()
        settings.pages = [PageSetting(id: "dashboard", enabled: true), PageSetting(id: "actions", enabled: true),
                          PageSetting(id: "flight", enabled: true)]
        var pages = resolvedPages(settings, catalog: catalog, published: snap.pages)
        XCTAssertEqual(pages[0].items, ["altitude", "velocity"])
        XCTAssertEqual(pages[0].actions.map(\.cmd), ["Abort"])
        // The Actions page follows the published one (with confirmation text).
        XCTAssertEqual(pages[1].actions.map(\.cmd), ["Abort", "Dump"])
        XCTAssertEqual(pages[1].actions[1].confirm?.button, "Dump")
        // The user's arrangement replaces the defaults; a highlight added on
        // the watch resolves from the catalog before the phone echoes it.
        settings.setPageItems("dashboard", ["velocity", "velocity"])
        settings.setDashboardActions(["Dump", "Vent", "Nope"])
        pages = resolvedPages(settings, catalog: catalog, published: snap.pages)
        XCTAssertEqual(pages[0].items, ["velocity"])
        XCTAssertEqual(pages[0].actions.map(\.cmd), ["Dump", "Vent"])
        XCTAssertEqual(pages[0].actions[0].confirm?.title, "Dump?")
        // Emptied: back to the defaults. An items page never empties.
        settings.setPageItems("dashboard", [])
        settings.setPageItems("flight", [])
        XCTAssertEqual(settings.pages[0].items, [])
        XCTAssertEqual(resolvedPages(settings, catalog: catalog, published: snap.pages)[0].items, ["altitude", "velocity"])
        XCTAssertEqual(settings.pages[2].items, [])  // unchanged (was the catalog default)
    }

    func testDataCardsKeepTheirSlotsAmongOtherPages() {
        var settings = WatchSettings()
        settings.pages = ["dashboard", "flight", "propulsion", "actions", "health", "compass"].map {
            PageSetting(id: $0, enabled: true)
        }
        settings.arrangePages(["health", "flight"], among: ["flight", "propulsion", "health"])
        XCTAssertEqual(settings.pages.map(\.id), ["dashboard", "health", "flight", "actions", "propulsion", "compass"])
        XCTAssertEqual(settings.pages.map(\.enabled), [true, true, true, true, false, true])
    }
}
