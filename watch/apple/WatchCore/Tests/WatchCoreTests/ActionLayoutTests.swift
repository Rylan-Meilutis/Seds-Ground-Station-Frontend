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
        let fc = (1...2).map { action("Fc\($0)", "FC") }
        let pages = actionGridPages(safety + fill + fc)
        XCTAssertEqual(pages.map(\.actions.count), [1, 6, 2, 2])
        XCTAssertEqual(pages.map(\.title), ["Safety / Abort", "Fill system 1/2", "Fill system 2/2", "FC"])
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

    /// The names a station sends to the watch, by Actions-tab section (the
    /// GroundStation26 layouts and `layout/normalize.rs`, watch-eligible
    /// sections only), in the station's order.
    static let sections: [(section: String, names: [String])] = [
        ("Safety / Abort", ["Abort"]),
        ("Launch", ["Start fill", "Pause fill", "Cancel fill", "Nitrogen test", "Supercharge",
                                "Valve self-test", "Reset T-clock", "Continue fill"]),
        ("Fill system", ["Fill Lines", "Dump", "Pilot", "Vent", "Nitrogen", "Nitrous"]),
        ("FC", flightComputer),
        ("AV bay", ["AV Bay Underglow", "Flight Buzzer"]),
        ("Recovery", ["Reset flight state to Idle"]),
        ("Ground test", ["Dry-run", "Exit ground test"]),
    ]
    /// The flight computer's section as the HITL station serves it.
    static let flightComputer = ["Postinit", "State +1", "State -1", "Reinit Sensors", "Reinit Barometer", "Reinit IMU",
                                 "Disable IMU", "Kalman: stop", "Kalman: reset", "Kalman: start (HITL)", "Retry FC SD"]
    /// Other names from the repo's fixtures and layouts
    /// (tests/cold-flow-sequence-placement-browser.mjs,
    /// docs/api-examples/layout.full.json, the demo station).
    static let otherNames = ["Custom dry valve check", "Deploy parachute", "Expand parachute", "Arm", "Ignite",
                             "Fill lines", "Enable IMU"]
    /// Single words wider than a 2 x 3 button on 46 mm: the only names that
    /// shrink there at all, besides the few that need a third line.
    static let longWords: Set<String> = ["Supercharge"]

    private static var allNames: [String] { sections.flatMap { $0.names } + otherNames }

    private func screen(_ s: (name: String, width: Double, height: Double, safeTop: Double, safeBottom: Double))
        -> CompassScreen {
        CompassScreen(width: s.width, height: s.height, round: false, safeTop: s.safeTop, safeBottom: s.safeBottom)
    }

    private func actions(_ sections: [(section: String, names: [String])]) -> [PageAction] {
        sections.flatMap { section in
            section.names.map { PageAction(cmd: $0, label: $0, abort: $0 == "Abort", section: section.section) }
        }
    }

    /// One grid per watch, the same on every screen of every section (no
    /// mix of one- and two-column screens): 2 x 3 on 45-49 mm, whose rows
    /// hold two lines of a name, 2 x 2 on the smaller watches. On 46 mm the
    /// flight computer's eleven actions take two screens, not four.
    func testEveryScreenOfAWatchHasTheSameTwoColumnGrid() {
        let all = actions(Self.sections)
        for s in ActionsLockTests.screens {
            let area = ActionsTabLayout.area(screen: screen(s))
            let shape = area.shape
            XCTAssertEqual(shape, ActionsLockTests.expectedGrid[s.name], s.name)
            XCTAssertEqual(shape.columns, 2, s.name)
            XCTAssertGreaterThanOrEqual(area.lines(shape), ActionGridArea.wrapLines, s.name)
            let pages = actionGridPages(all, area: area)
            XCTAssertTrue(pages.allSatisfy { $0.shape == shape && $0.actions.count <= shape.capacity }, s.name)
            XCTAssertEqual(pages.flatMap(\.actions).map(\.cmd), all.map(\.cmd), s.name)
            let fc = pages.filter { $0.section == "FC" }
            XCTAssertEqual(fc.count, (Self.flightComputer.count + shape.capacity - 1) / shape.capacity, s.name)
            // Sections never share a screen; a lone Abort keeps its own.
            XCTAssertEqual(pages[0].actions.map(\.cmd), ["Abort"], s.name)
            XCTAssertEqual(Set(pages.map(\.section)).count, Self.sections.count, s.name)
        }
        let area46 = ActionsTabLayout.area(screen: screen(ActionsLockTests.screens[5]))
        let pages = actionGridPages(all, area: area46)
        XCTAssertEqual(pages.filter { $0.section == "FC" }.map(\.actions.count), [6, 5])
        XCTAssertEqual(pages.filter { $0.section == "Launch" }.map(\.actions.count), [6, 2])
        XCTAssertEqual(pages.count, 9)
        // The names never pick the grid.
        XCTAssertEqual(actionGridPages(actions([("X", ["Supercalifragilisticexpialidocious", "A"])]), area: area46)[0].shape,
                       .sixUp)
    }

    /// No cut names: on every watch every station name is whole. Names
    /// wrap at spaces onto the row's lines; one that still does not fit (a
    /// single word wider than the button, or a third line in a two-line row)
    /// shrinks, never below `minimumScale`. On 46 mm only a few shrink at
    /// all, and only slightly; "Reinit Barometer" is two lines at full size.
    func testEveryNameIsWholeInsideItsButtonOnEveryScreen() {
        XCTAssertTrue(ActionTileMetrics.lineFitsRow, "one line plus its insets fits the fixed row")
        for s in ActionsLockTests.screens {
            let area = ActionsTabLayout.area(screen: screen(s))
            for name in Self.allNames {
                for locked in [false, true] {
                    let text = area.text(name, shape: area.shape, locked: locked)
                    let where_ = "\(name) on \(s.name)\(locked ? ", locked" : "")"
                    XCTAssertFalse(text.truncated, where_)
                    XCTAssertGreaterThanOrEqual(text.scale, ActionTileMetrics.minimumScale - 1e-9, where_)
                    XCTAssertLessThanOrEqual(text.width, area.textWidth(area.shape) + 1e-9, where_)
                    // The badge never costs the name size.
                    XCTAssertEqual(text.scale, area.text(name, shape: area.shape).scale, accuracy: 1e-9, where_)
                    if !locked { XCTAssertFalse(text.badge, where_) }
                }
            }
        }
        for s in ActionsLockTests.screens where ["46 mm", "49 mm"].contains(s.name) {
            let area = ActionsTabLayout.area(screen: screen(s))
            for name in Self.sections.flatMap { $0.names } {
                let text = area.text(name, shape: area.shape)
                XCTAssertGreaterThanOrEqual(text.scale, 0.8 - 1e-9, "\(name) on \(s.name)")
                if text.scale < 1 {
                    // A long single word, or a name that needs a third line.
                    let wordTooWide = name.split(separator: " ").contains {
                        ActionTileMetrics.estimatedWidth(String($0)) > area.textWidth(area.shape)
                    }
                    XCTAssertTrue(wordTooWide || ActionTileMetrics.wrappedLines(name, width: area.textWidth(area.shape))
                        .map { $0 > area.lines(area.shape) } ?? true, "\(name) on \(s.name)")
                }
            }
            XCTAssertEqual(area.text("Reinit Barometer", shape: area.shape).scale, 1, s.name)
            XCTAssertEqual(ActionTileMetrics.wrappedLines("Reinit Barometer", width: area.textWidth(area.shape)), 2)
            XCTAssertLessThan(area.text("Supercharge", shape: area.shape).scale, 1, s.name)
            for name in Self.longWords { XCTAssertLessThan(area.text(name, shape: area.shape).scale, 1, s.name) }
        }
    }

    /// A short last screen: fewer, taller rows down to the page dots, and a
    /// name gets the lines its taller row holds (no shrinking there).
    func testAShortLastScreenGrowsItsRows() {
        let area = ActionsTabLayout.area(screen: screen(ActionsLockTests.screens[5]))
        let two = ActionGridLayout.of(shape: area.shape, count: 2, height: area.height)
        XCTAssertEqual(two.rows, 1)
        XCTAssertEqual(two.rowHeight, area.height, accuracy: 1e-9)
        XCTAssertEqual(two.lines, ActionTileMetrics.maxLines)
        let text = ActionTileText.tile("Exit ground test", room: two.textWidth(width: area.width), lines: two.lines,
                                       locked: true)
        XCTAssertEqual(text.scale, 1)
        XCTAssertTrue(text.badge)
        let four = ActionGridLayout.of(shape: area.shape, count: 4, height: area.height)
        XCTAssertEqual(four.rows, 2)
        XCTAssertEqual(four.rowHeight * 2 + ActionTileMetrics.spacing, area.height, accuracy: 1e-9)
    }

    /// A name no button holds whole at `minimumScale` is flagged, never cut
    /// by the model; the grid does not change for it.
    func testANameTooLongForAnyButtonIsFlaggedNotCut() {
        let area = ActionGridArea(width: 150, height: 150)
        XCTAssertEqual(area.shape, .sixUp)
        let text = area.text("Supercalifragilisticexpialidocious", shape: area.shape)
        XCTAssertTrue(text.truncated)
        XCTAssertEqual(text.scale, ActionTileMetrics.minimumScale)
        XCTAssertEqual(ActionTileMetrics.wrappedLines("Reinit Barometer", width: 80), 2)
        XCTAssertNil(ActionTileMetrics.wrappedLines("Supercalifragilisticexpialidocious", width: 80))
        XCTAssertEqual(ActionTileMetrics.lines(rowHeight: 34), 1)
        XCTAssertEqual(ActionTileMetrics.lines(rowHeight: 49), 2)
        XCTAssertEqual(ActionTileMetrics.lines(rowHeight: 200), ActionTileMetrics.maxLines)
        XCTAssertEqual(ActionTileMetrics.rowHeight(lines: 2), 2 * ActionTileMetrics.lineHeight + 8, accuracy: 1e-9)
        // Too small for two-line 2 x 3 rows: 2 x 2.
        XCTAssertEqual(ActionGridArea(width: 150, height: 100).shape, .fourUp)
    }

    /// Same `action_label` vectors as the phone (`display_label`) and Wear
    /// OS: a missing label, or one that is just the command name, becomes the
    /// readable command name ("ContinueFillSequence" -> "Continue fill").
    func testActionLabelVectors() throws {
        struct Case: Decodable { let cmd: String; let label: String; let text: String }
        struct Vectors: Decodable { let action_label: [Case] }
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let url = packageDir.appendingPathComponent("../../test-vectors.json").standardizedFileURL
        let cases = try JSONDecoder().decode(Vectors.self, from: Data(contentsOf: url)).action_label
        XCTAssertGreaterThanOrEqual(cases.count, 10)
        for c in cases {
            XCTAssertEqual(actionDisplayLabel(cmd: c.cmd, label: c.label), c.text, "\(c.cmd) / \(c.label)")
            XCTAssertEqual(PageAction(cmd: c.cmd, label: c.label, abort: false).label, c.text, c.cmd)
        }
        // From the wire: no label, or the raw command as the label.
        let json = #"{"v":1,"pages":[{"id":"actions","kind":"actions","title":"Actions","items":[],"actions":[{"cmd":"ContinueFillSequence"},{"cmd":"ContinueFillSequence","label":"ContinueFillSequence"}]}]}"#
        let snap = try XCTUnwrap(Snapshot.parse(json))
        XCTAssertEqual(snap.pages[0].actions.map(\.label), ["Continue fill", "Continue fill"])
        // A hidden action the station no longer offers is listed readably too.
        var settings = WatchSettings()
        settings.setActionHidden("ContinueFillSequence", true)
        XCTAssertEqual(actionsSettingsRows(settings: settings, catalog: [], published: []).map(\.label), ["Continue fill"])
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

    func testSignedOutActionsAreDisabledWithTheReasonAbortStaysPressable() throws {
        let snap = try XCTUnwrap(Snapshot.parse(Self.signedOut))
        let page = try XCTUnwrap(snap.pages.first { $0.pageKind == .actions })
        XCTAssertEqual(page.actions.map(\.cmd), ["Abort", "Dump"])
        for action in page.actions {
            let b = actionButton(abort: action.abort, state: snap.actions[action.cmd], fresh: true, token: false,
                                 unavailable: action.unavailable)
            // Abort is never disabled: pressable, and its press says why it was not sent.
            XCTAssertEqual(b.enabled, action.abort, action.cmd)
            XCTAssertEqual(b.note, "Sign in on the phone", action.cmd)
            XCTAssertEqual(b.notSent, action.abort ? "Sign in on the phone" : nil, action.cmd)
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
