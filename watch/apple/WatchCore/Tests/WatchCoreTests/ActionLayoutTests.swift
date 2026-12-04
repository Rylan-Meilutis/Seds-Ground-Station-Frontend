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
        // The Actions page lists the catalog's actions but the hidden ones,
        // with the published confirmation text.
        XCTAssertEqual(pages[1].actions.map(\.cmd), ["Abort", "Dump", "Vent"])
        XCTAssertEqual(pages[1].actions[1].confirm?.button, "Dump")
        settings.setActionHidden("Vent", true)
        pages = resolvedPages(settings, catalog: catalog, published: snap.pages)
        XCTAssertEqual(pages[1].actions.map(\.cmd), ["Abort", "Dump"])
        settings.setActionHidden("Vent", false)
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

    /// The longest action names a station sends, from the repo's fixtures:
    /// layout labels from tests/cold-flow-sequence-placement-browser.mjs and
    /// tests/pinned-control-layout-browser.mjs, and commands from
    /// tests/fixtures/backend-contract/action-policy/get.json, which the
    /// watch shows as the name when the layout gives no label.
    static let longNames = ["Legacy custom Cold Flow", "Custom dry valve check", "ToggleAvBayUnderglow",
                            "ContinueFillSequence", "ToggleFlightBuzzer", "Deploy parachute", "Expand parachute"]
    /// Command names with no space: the only names that may shrink (never cut).
    static let commandNames: Set<String> = ["ToggleAvBayUnderglow", "ContinueFillSequence", "ToggleFlightBuzzer"]
    /// Labels of the station's own layouts (GroundStation26
    /// backend/layout/*.json), the longest ones and the flight computer's.
    static let stationNames = ["Ground station control", "Reinit threshold 50", "Abort threshold 250",
                               "Start DB Last 2 Min", "Consecutive Samples", "Revoke Monitor Alt", "Reinit Barometer",
                               "Monitor Altitude", "Reset Launch LED", "AV Bay Underglow", "Evaluation Relax",
                               "Launch Btn -> GS", "Deploy Parachute", "Expand Parachute", "Validate Measms",
                               "Reinit Sensors", "Flight Buzzer", "Igniter Seq", "Disable IMU", "Enable IMU",
                               "State +1", "State -1", "Postinit"]
    /// The flight computer's section (the screen with "Reinit Barometer").
    static let flightComputer = ["Reinit Sensors", "Reinit Barometer", "Enable IMU", "Disable IMU", "Deploy Parachute",
                                 "Expand Parachute", "Flight Buzzer", "AV Bay Underglow", "State +1", "State -1"]
    /// Everyday names (docs/api-examples/layout.full.json and the demo
    /// station's layout): these show at full size on every screen.
    static let shortNames = ["Abort", "Arm", "Ignite", "Dump", "Vent", "Nitrogen", "Nitrous", "Fill lines"]

    private func screen(_ s: (name: String, width: Double, height: Double, safeTop: Double, safeBottom: Double))
        -> CompassScreen {
        CompassScreen(width: s.width, height: s.height, round: false, safeTop: s.safeTop, safeBottom: s.safeBottom)
    }

    /// No cut names: on every watch (40-49 mm), every name gets a grid in
    /// which it is whole, at the fixed font size for every label a station
    /// lays out; only a command name with no space may shrink, never below
    /// `minimumScale`, and none is cut short.
    func testEveryNameIsWholeInsideItsButtonOnEveryScreen() {
        XCTAssertTrue(ActionTileMetrics.lineFitsRow, "one line plus its insets fits the fixed row")
        for s in ActionsLockTests.screens {
            let area = ActionsTabLayout.area(screen: screen(s))
            XCTAssertTrue(area.usable(ActionGridShape(columns: 2, rows: 2)), s.name)
            for name in Self.longNames + Self.stationNames + Self.shortNames {
                let shape = area.shape(for: [name])
                let lines = ActionTileMetrics.lines(rowHeight: area.rowHeight(shape))
                let text = ActionTileText.layout(name, room: area.textWidth(shape), lines: lines)
                let where_ = "\(name) on \(s.name)"
                XCTAssertTrue(area.usable(shape), where_)
                XCTAssertFalse(text.truncated, where_)
                XCTAssertGreaterThanOrEqual(text.scale, ActionTileMetrics.minimumScale, where_)
                XCTAssertLessThanOrEqual(text.width, area.textWidth(shape) + 1e-9, where_)
                if !Self.commandNames.contains(name) {
                    XCTAssertEqual(text.scale, 1, where_)
                    XCTAssertTrue(area.fits([name], shape), where_)
                }
            }
            // Everyday names: six to a screen wherever a 2 x 3 grid has one-line rows.
            let everyday = area.shape(for: Self.shortNames)
            XCTAssertEqual(everyday, area.usable(.sixUp) ? .sixUp : ActionGridShape(columns: 1, rows: 2), s.name)
        }
    }

    /// The flight computer's screen: six only where "Reinit Barometer" and
    /// the rest fit whole (two lines on 46 and 49 mm), fewer and larger
    /// buttons on the smaller watches, never a cut name.
    func testFlightComputerScreensShowEveryNameWhole() {
        let actions = Self.flightComputer.map { PageAction(cmd: $0, label: $0, abort: false, section: "Flight computer") }
        let expected: [String: (columns: Int, rows: Int)] = [
            "40 mm": (1, 2), "41 mm": (1, 3), "42 mm": (1, 3), "44 mm": (1, 3), "45 mm": (1, 3),
            "46 mm": (2, 3), "49 mm": (2, 3),
        ]
        for s in ActionsLockTests.screens {
            let area = ActionsTabLayout.area(screen: screen(s))
            let pages = actionGridPages(actions, area: area)
            let shape = pages[0].shape
            XCTAssertEqual(shape.columns, expected[s.name]?.columns, s.name)
            XCTAssertEqual(shape.rows, expected[s.name]?.rows, s.name)
            XCTAssertTrue(pages.allSatisfy { $0.shape == shape && $0.actions.count <= shape.capacity }, s.name)
            XCTAssertEqual(pages.count, (actions.count + shape.capacity - 1) / shape.capacity, s.name)
            XCTAssertEqual(pages.flatMap(\.actions).map(\.cmd), Self.flightComputer, s.name)
            XCTAssertTrue(area.fits(Self.flightComputer, shape), s.name)
        }
        // The old single-line 2 x 3 grid could not show it whole on 46 mm.
        XCTAssertLessThan(ActionTileText.layout("Reinit Barometer", screenWidth: 208).scale, 1)
        // A lone Abort keeps its own screen; sections never share one.
        let safety = [PageAction(cmd: "Abort", label: "Abort", abort: true, section: "Safety / Abort")]
        let pages = actionGridPages(safety + actions, area: ActionsTabLayout.area(screen: screen(ActionsLockTests.screens[5])))
        XCTAssertEqual(pages[0].actions.map(\.cmd), ["Abort"])
        XCTAssertEqual(pages[0].shape, .sixUp)
        XCTAssertEqual(pages[1].section, "Flight computer")
    }

    /// A name no grid shows whole goes to the last grid with tall enough rows.
    func testANameNoGridFitsGetsTheLargestButtons() {
        let area = ActionGridArea(width: 150, height: 130)
        XCTAssertEqual(area.shape(for: ["Abort", "Dump"]), .sixUp)
        XCTAssertEqual(area.shape(for: ["Supercalifragilisticexpialidocious"]), ActionGridShape(columns: 1, rows: 2))
        XCTAssertEqual(ActionTileMetrics.wrappedLines("Reinit Barometer", width: 80), 2)
        XCTAssertNil(ActionTileMetrics.wrappedLines("Supercalifragilisticexpialidocious", width: 80))
        XCTAssertEqual(ActionTileMetrics.lines(rowHeight: 34), 1)
        XCTAssertEqual(ActionTileMetrics.lines(rowHeight: 49), 2)
        XCTAssertEqual(ActionTileMetrics.lines(rowHeight: 200), ActionTileMetrics.maxLines)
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

/// The Actions tab is always there; actions this account cannot send are
/// shown disabled with the reason; the hide list lives in Settings ›
/// Actions.
final class ActionsTabVisibilityTests: XCTestCase {
    static let signedOut = #"""
    {"v":1,"mode":"live","account":{"signed_in":false,"sync":"local_only"},
     "pages":[{"id":"dashboard","kind":"dashboard","title":"Dashboard","items":[]},
              {"id":"actions","kind":"actions","title":"Actions","items":[],
               "actions":[{"cmd":"Abort","label":"Abort","abort":true,"unavailable":"Sign in on the phone"},
                          {"cmd":"Dump","label":"Dump","unavailable":"Sign in on the phone"}]}],
     "actions":{"Abort":{"enabled":false,"reason":"Sign in on the phone"},"Dump":{"enabled":false,"reason":"Sign in on the phone"}},
     "catalog":{"pages":[{"id":"actions","kind":"actions","title":"Actions","items":[],
               "actions":[{"cmd":"Abort","abort":true,"unavailable":"Sign in on the phone"},{"cmd":"Dump","unavailable":"Sign in on the phone"}]}]}}
    """#

    func testActionsTabPresentByDefaultAndWhenEmpty() throws {
        XCTAssertTrue(WatchSettings().pageEnabled(actionsPageId))
        XCTAssertEqual(Page.placeholderActions.pageKind, .actions)
        XCTAssertTrue(Page.placeholderActions.actions.isEmpty)
        // A snapshot with an empty Actions page keeps it (no permission yet).
        let empty = try XCTUnwrap(Snapshot.parse(#"{"v":1,"pages":[{"id":"actions","kind":"actions","title":"Actions","items":[]}]}"#))
        XCTAssertEqual(empty.pages.map(\.id), ["actions"])
        // Resolved locally with nothing offered: still there, empty.
        var settings = WatchSettings()
        settings.pages = [PageSetting(id: "actions", enabled: true)]
        let catalog = [Page(id: "actions", kind: "actions", title: "Actions")]
        XCTAssertEqual(resolvedPages(settings, catalog: catalog).map(\.id), ["actions"])
    }

    func testSignedOutActionsAreDisabledWithTheReasonAbortToo() throws {
        let snap = try XCTUnwrap(Snapshot.parse(Self.signedOut))
        let page = try XCTUnwrap(snap.pages.first { $0.pageKind == .actions })
        XCTAssertEqual(page.actions.map(\.cmd), ["Abort", "Dump"])
        for action in page.actions {
            let b = actionButton(abort: action.abort, state: snap.actions[action.cmd], fresh: true, token: false,
                                 unavailable: action.unavailable)
            XCTAssertFalse(b.enabled, action.cmd)
            XCTAssertEqual(b.note, "Sign in on the phone", action.cmd)
        }
        // Permission: a sendable Abort keeps its rule (never disabled by the policy).
        let ok = actionButton(abort: true, state: ActionState(enabled: false, reason: "Locked"), fresh: false, token: true)
        XCTAssertTrue(ok.enabled)
        let denied = actionButton(abort: false, state: nil, fresh: true, token: true, unavailable: "Not permitted for your account")
        XCTAssertEqual(denied, ActionButtonState(enabled: false, note: "Not permitted for your account", confirm: .hold))
        // Unavailable actions never become dashboard or card buttons.
        var settings = WatchSettings()
        settings.pages = [PageSetting(id: "dashboard", enabled: true, actions: ["Abort"]),
                          PageSetting(id: "actions", enabled: true)]
        let catalog = (snap.catalog?.pages ?? []) + [Page(id: "dashboard", kind: "dashboard", title: "Dashboard")]
        let pages = resolvedPages(settings, catalog: catalog, published: snap.pages)
        XCTAssertEqual(pages.first { $0.id == "dashboard" }?.actions, [])
        XCTAssertEqual(pages.first { $0.id == "actions" }?.actions.count, 2)
    }

    func testSettingsHideList() throws {
        let snap = try XCTUnwrap(Snapshot.parse(Self.signedOut))
        var settings = WatchSettings()
        settings.setActionHidden("Dump", true)
        settings.setActionHidden("Gone", true)
        let rows = actionsSettingsRows(settings: settings, catalog: snap.catalog?.pages ?? [], published: snap.pages)
        XCTAssertEqual(rows.map(\.cmd), ["Abort", "Dump", "Gone"])
        XCTAssertEqual(rows.map(\.hidden), [false, true, true])
        XCTAssertEqual(rows[0].unavailable, "Sign in on the phone")
        // Hiding on the watch takes the action off the tab; showing it again brings it back.
        var s = WatchSettings()
        s.pages = [PageSetting(id: "actions", enabled: true)]
        let catalog = snap.catalog?.pages ?? []
        XCTAssertEqual(resolvedPages(s, catalog: catalog, published: snap.pages)[0].actions.map(\.cmd), ["Abort", "Dump"])
        s.setActionHidden("Abort", true)
        XCTAssertEqual(resolvedPages(s, catalog: catalog, published: snap.pages)[0].actions.map(\.cmd), ["Dump"])
    }
}
