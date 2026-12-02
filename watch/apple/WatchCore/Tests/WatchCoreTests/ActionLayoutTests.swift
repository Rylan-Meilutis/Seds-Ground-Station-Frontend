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

    /// Screens (points) the Actions tab must fit: width, height and the
    /// safe area above and below (watch/test-vectors.json `compass_layout`;
    /// 49 mm is the Ultra's 205 x 251).
    static let screens: [(name: String, width: Double, height: Double, safeTop: Double, safeBottom: Double)] = [
        ("41 mm", 176, 215, 31, 16),
        ("45 mm", 198, 242, 34, 18),
        ("46 mm", 208, 248, 35, 18),
        ("49 mm", 205, 251, 35, 19),
    ]

    /// The longest action names a station sends, from the repo's fixtures:
    /// layout labels from tests/cold-flow-sequence-placement-browser.mjs and
    /// tests/pinned-control-layout-browser.mjs, and commands from
    /// tests/fixtures/backend-contract/action-policy/get.json, which the
    /// watch shows as the name when the layout gives no label.
    static let longNames = ["Legacy custom Cold Flow", "Custom dry valve check", "ToggleAvBayUnderglow",
                            "ContinueFillSequence", "ToggleFlightBuzzer", "Deploy parachute", "Expand parachute"]
    /// Everyday names (docs/api-examples/layout.full.json and the demo
    /// station's layout): these show at full size on every screen.
    static let shortNames = ["Abort", "Arm", "Ignite", "Dump", "Vent", "Nitrogen", "Nitrous", "Fill lines"]

    func testEveryNameIsOneLineInsideItsButtonOnEveryScreen() {
        XCTAssertTrue(ActionTileMetrics.lineFitsRow, "one line plus its insets fits the fixed row")
        for screen in Self.screens {
            let room = ActionTileMetrics.textWidth(screenWidth: screen.width)
            XCTAssertGreaterThan(room, 60, screen.name)
            // Two buttons and the gap fit the width.
            XCTAssertLessThanOrEqual(2 * ActionTileMetrics.tileWidth(screenWidth: screen.width) + ActionTileMetrics.spacing,
                                     screen.width - 2 * ActionTileMetrics.screenMargin + 1e-9, screen.name)
            // Three fixed rows fit under the switch and the title, so rows never overlap.
            let free = screen.height - screen.safeTop - screen.safeBottom - ActionTileMetrics.tabChromeHeight
            XCTAssertLessThanOrEqual(ActionTileMetrics.gridHeight(rows: actionsPerGridPage / ActionTileMetrics.columns), free,
                                     screen.name)
            for name in Self.longNames + Self.shortNames {
                let text = ActionTileText.layout(name, screenWidth: screen.width)
                let where_ = "\(name) on \(screen.name)"
                XCTAssertLessThanOrEqual(text.width, room + 1e-9, where_)
                XCTAssertGreaterThanOrEqual(text.scale, ActionTileMetrics.minimumScale, where_)
                XCTAssertLessThanOrEqual(text.scale, 1, where_)
                if !text.truncated {
                    // Not cut: the shrunk name fits whole.
                    XCTAssertLessThanOrEqual(ActionTileMetrics.estimatedWidth(name) * text.scale, room + 1e-9, where_)
                }
            }
            for name in Self.shortNames {
                XCTAssertEqual(ActionTileText.layout(name, screenWidth: screen.width).scale, 1, "\(name) on \(screen.name)")
            }
        }
        // The widest names are cut on the smallest screen rather than wrapped or shrunk below 9 pt.
        let small = ActionTileText.layout("Legacy custom Cold Flow", screenWidth: 176)
        XCTAssertTrue(small.truncated)
        XCTAssertEqual(small.scale, ActionTileMetrics.minimumScale)
        // A medium name shrinks to fit whole on the larger screens.
        let large = ActionTileText.layout("Deploy parachute", screenWidth: 208)
        XCTAssertFalse(large.truncated)
        XCTAssertLessThan(large.scale, 1)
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
/// shown disabled with the reason; its notes and the hide list live in
/// Settings › Actions.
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

    func testSettingsNotesAndHideList() throws {
        let snap = try XCTUnwrap(Snapshot.parse(Self.signedOut))
        var settings = WatchSettings()
        settings.setActionHidden("Dump", true)
        settings.setActionHidden("Gone", true)
        let rows = actionsSettingsRows(settings: settings, catalog: snap.catalog?.pages ?? [], published: snap.pages)
        XCTAssertEqual(rows.map(\.cmd), ["Abort", "Dump", "Gone"])
        XCTAssertEqual(rows.map(\.hidden), [false, true, true])
        XCTAssertEqual(rows[0].unavailable, "Sign in on the phone")
        let notes = actionsSettingsNotes(snapshot: snap, rows: rows, directConfigured: false)
        XCTAssertTrue(notes.contains { $0.hasPrefix("Not signed in on the phone") })
        XCTAssertTrue(notes.last!.contains("confirm"))
        XCTAssertEqual(actionsSettingsNotes(snapshot: nil, rows: [], directConfigured: false).count, 1)
        // Hiding on the watch takes the action off the tab; showing it again brings it back.
        var s = WatchSettings()
        s.pages = [PageSetting(id: "actions", enabled: true)]
        let catalog = snap.catalog?.pages ?? []
        XCTAssertEqual(resolvedPages(s, catalog: catalog, published: snap.pages)[0].actions.map(\.cmd), ["Abort", "Dump"])
        s.setActionHidden("Abort", true)
        XCTAssertEqual(resolvedPages(s, catalog: catalog, published: snap.pages)[0].actions.map(\.cmd), ["Dump"])
    }
}

/// The watch's own Actions switch: local, survives restarts and phone
/// syncs, and off means nothing can be sent.
final class ActionsSwitchTests: XCTestCase {
    final class MemoryStore: LocalStore {
        var values: [String: Bool] = [:]
        func bool(forKey key: String) -> Bool? { values[key] }
        func set(_ value: Bool, forKey key: String) { values[key] = value }
    }

    func testDefaultsOffAndWorksWithoutThePhone() {
        let store = MemoryStore()
        let sw = ActionsSwitch(store: store)
        // First launch: nothing stored, actions off until the user turns them on.
        XCTAssertFalse(ActionsSwitch.defaultEnabled)
        XCTAssertFalse(sw.enabled)
        XCTAssertTrue(store.values.isEmpty, "reading the default stores nothing")
        // No phone, no snapshot, no link: the switch is purely local.
        sw.set(true)
        XCTAssertTrue(sw.enabled)
        // A restart reads the stored value.
        XCTAssertTrue(ActionsSwitch(store: store).enabled)
        sw.set(false)
        XCTAssertFalse(ActionsSwitch(store: store).enabled)
    }

    func testAStoredChoiceIsKept() {
        // A watch that already has a choice stored (an earlier build, where
        // the default was on) keeps it: on stays on, off stays off.
        let on = MemoryStore()
        on.values[ActionsSwitch.storageKey] = true
        XCTAssertTrue(ActionsSwitch(store: on).enabled)
        let off = MemoryStore()
        off.values[ActionsSwitch.storageKey] = false
        XCTAssertFalse(ActionsSwitch(store: off).enabled)
        // Off by default also means no command leaves the watch.
        XCTAssertEqual(commandGate(actionsEnabled: ActionsSwitch(store: MemoryStore()).enabled)?.outcome, .refused)
    }

    func testAPhoneSyncNeverFlipsIt() throws {
        let store = MemoryStore()
        let sw = ActionsSwitch(store: store)
        sw.set(false)
        // A phone push with settings (even one naming the key) is not the switch.
        let json = #"{"v":1,"settings":{"version":4,"gs26_actions_enabled":true,"hidden_actions":[]},"pages":[]}"#
        let snap = try XCTUnwrap(Snapshot.parse(json))
        var settings = try XCTUnwrap(snap.settings)
        settings.setActionHidden("Dump", true)
        _ = try JSONEncoder().encode(settings)
        XCTAssertFalse(sw.enabled)
        XCTAssertFalse(String(decoding: try JSONEncoder().encode(WatchSettings()), as: UTF8.self)
            .contains(ActionsSwitch.storageKey))
    }

    func testOffMeansNoCommandOnAnyPath() {
        // Direct path: the gate refuses before anything is sent.
        XCTAssertEqual(commandGate(actionsEnabled: false)?.outcome, .refused)
        XCTAssertNil(commandGate(actionsEnabled: true))
        // Every button is disabled, Abort included, whatever the link says.
        for abort in [true, false] {
            let b = actionButton(abort: abort, state: ActionState(enabled: true), fresh: true, token: true,
                                 actionsEnabled: false)
            XCTAssertFalse(b.enabled)
            XCTAssertEqual(b.note, actionsOffNote)
        }
        // Phone path: no watch message can carry a command at all.
        let messages: [WatchMessage] = [.hello(app: nil, direct: true), .activity(foreground: true, page: "actions", app: nil),
                                        .settings(WatchSettings()), .tiles(set: nil, have: []), .searchShare(true)]
        for m in messages {
            let json = m.json() ?? ""
            XCTAssertFalse(json.contains("\"cmd\""), json)
            XCTAssertFalse(json.contains("command"), json)
        }
        XCTAssertEqual(actionsSwitchPrompt(turningOn: false).button, "Turn off")
    }
}
