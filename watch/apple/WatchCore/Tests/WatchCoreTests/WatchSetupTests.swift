import Foundation
import XCTest
@testable import WatchCore

/// The single page before the watch is synced, its message for each phone
/// state, the transition to the full pager and back, and the offline-data
/// pages without commands (the Wear OS core checks the same in
/// WatchSetupTest.kt; the cases come from watch/test-vectors.json `watch_setup`).
final class WatchSetupTests: XCTestCase {
    struct Vectors: Decodable {
        struct Line: Decodable { let text: String; let tone: String }
        struct Case: Decodable {
            let name: String
            let snapshot: StatusTests.AnyJSON?
            let age_ms: Int64
            let reachable: Bool
            let resuming: Bool
            let setup: String?
            let details: [Line]
        }
        let watch_setup: [Case]
    }

    static func loadVectors() throws -> Vectors {
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let url = packageDir.appendingPathComponent("../../test-vectors.json").standardizedFileURL
        return try JSONDecoder().decode(Vectors.self, from: Data(contentsOf: url))
    }

    private func snap(_ json: String) throws -> Snapshot {
        try XCTUnwrap(Snapshot.parse(json))
    }

    func testWatchSetupVectors() throws {
        let v = try Self.loadVectors()
        XCTAssertGreaterThanOrEqual(v.watch_setup.count, 10)
        var seen = Set<String>()
        for c in v.watch_setup {
            let snapshot = try c.snapshot.map { try XCTUnwrap(Snapshot.parse($0.json), c.name) }
            let setup = WatchSetup.of(snapshot: snapshot, ageMs: c.age_ms, resuming: c.resuming)
            XCTAssertEqual(setup?.rawValue, c.setup, c.name)
            seen.insert(setup?.rawValue ?? "synced")
            if let setup {
                let status = ConnectionStatus(snapshot: snapshot, ageMs: c.age_ms, phoneReachable: c.reachable)
                let want = c.details.map { StatusLine($0.text, StatusTone(rawValue: $0.tone)!) }
                let details = setup.details(snapshot: snapshot, status: status)
                XCTAssertEqual(details, want, c.name)
                // The message is never repeated in its own details.
                XCTAssertFalse(details.contains { $0.text == setup.text }, c.name)
            }
        }
        // Every state and the synced state are covered.
        XCTAssertEqual(seen, Set(WatchSetup.allCases.map(\.rawValue) + ["synced"]))
    }

    func testMessagesSayWhatIsMissing() {
        XCTAssertEqual(WatchSetup.openPhoneApp.text, "Open the GS app on your phone")
        XCTAssertEqual(WatchSetup.connectStation.text, "Connect the phone app to a ground station")
        XCTAssertEqual(WatchSetup.signIn.text, "Sign in on your phone")
        XCTAssertEqual(WatchSetup.waitingForStation.text, "Waiting for the ground station")
    }

    /// Not synced, synced when fresh data arrives, back to one page once it
    /// is older than the link timeout (unless just back on screen).
    func testTransitionFromSingleToFullAndBack() throws {
        XCTAssertEqual(WatchSetup.of(snapshot: nil, ageMs: 0), .openPhoneApp)
        let noStation = try snap(#"{"v":1,"mode":"no_station","station":{"link":"offline"}}"#)
        XCTAssertEqual(WatchSetup.of(snapshot: noStation, ageMs: 1_000), .connectStation)
        let live = try snap(#"{"v":1,"mode":"live","link_timeout_s":15,"station":{"link":"connected"}}"#)
        XCTAssertNil(WatchSetup.of(snapshot: live, ageMs: 0))
        XCTAssertNil(WatchSetup.of(snapshot: live, ageMs: 15_000))
        XCTAssertEqual(WatchSetup.of(snapshot: live, ageMs: 15_001), .openPhoneApp)
        XCTAssertNil(WatchSetup.of(snapshot: live, ageMs: 15_001, resuming: true))
        // A new snapshot syncs it again.
        XCTAssertNil(WatchSetup.of(snapshot: live, ageMs: 500))
    }

    private let pagesJSON = #"""
    "pages":[{"id":"dashboard","kind":"dashboard","title":"Dashboard","items":["flight_state"],"actions":[{"cmd":"Abort","label":"Abort","abort":true}]},
             {"id":"tanks","kind":"items","title":"Tanks","items":["ox_p"],"actions":[{"cmd":"Vent","label":"Vent"}]},
             {"id":"actions","kind":"actions","title":"Actions","items":[],"actions":[{"cmd":"Abort","label":"Abort","abort":true}]},
             {"id":"compass","kind":"compass","title":"Recovery","items":[],"actions":[{"cmd":"Vent","label":"Vent"}]}]
    """#

    func testOfflineDataHasNoCommandsAndKeepsTheData() throws {
        let demo = try snap(#"{"v":1,"mode":"demo","# + pagesJSON + "}")
        XCTAssertTrue(isOfflineData(demo))
        let shown = commandFreePages(demo.pages)
        XCTAssertEqual(shown.map(\.id), ["dashboard", "tanks", "compass"])
        XCTAssertTrue(shown.allSatisfy { $0.actions.isEmpty })
        XCTAssertEqual(shown.first?.items, ["flight_state"])
        // No Actions tab, not even the placeholder.
        XCTAssertEqual(tabPages(demo.pages, actionsWanted: true, offline: true).map(\.id), ["compass"])
        XCTAssertEqual(tabPages(demo.pages, actionsWanted: true, offline: true).first?.actions, [])

        let live = try snap(#"{"v":1,"mode":"live","# + pagesJSON + "}")
        XCTAssertFalse(isOfflineData(live))
        XCTAssertEqual(tabPages(live.pages, actionsWanted: true, offline: false).map(\.id), ["actions", "compass"])
        // A phone that sent no Actions page still gets the placeholder tab; switched off, none.
        XCTAssertEqual(tabPages([], actionsWanted: true, offline: false), [.placeholderActions])
        XCTAssertEqual(tabPages([], actionsWanted: false, offline: false), [])
        XCTAssertEqual(tabPages([], actionsWanted: true, offline: true), [])
    }

    func testOfflineDataIsMarkedAsOffline() throws {
        let demo = try snap(#"{"v":1,"mode":"demo","station":{"link":"connected"}}"#)
        let status = ConnectionStatus(snapshot: demo, ageMs: 0, phoneReachable: true)
        XCTAssertEqual(status.station, StatusLine("No ground station · offline data", .warn))
        XCTAssertEqual(CompassLayout.banner(status, demo: true)?.text, "No ground station · offline data")
    }

    /// The setup page keeps only alert-level items of the last data, titled with their age.
    func testLastKnownAlertsAreAlertLevelOnlyAndAged() throws {
        let s = try snap(#"""
        {"v":1,"mode":"live","items":{
         "abort":{"label":"Abort","text":"ABORTED","level":"alert"},
         "av_batt":{"label":"AV battery","text":"8.17","level":"warn"},
         "alt":{"label":"Altitude","text":"0","level":"normal"}}}
        """#)
        XCTAssertEqual(lastKnownAlerts(s).map(\.text), ["ABORTED"])
        XCTAssertEqual(alertRows(s).count, 2)
        XCTAssertTrue(lastKnownAlerts(nil).isEmpty)
        XCTAssertEqual(lastKnownAlertsTitle(ageMs: 18_000), "Last known alerts · 18s ago")
        XCTAssertEqual(lastKnownAlertsTitle(ageMs: -5), "Last known alerts · 0s ago")
    }

    /// No recovery-search section on offline data, except while this watch is sharing.
    func testSearchSectionHiddenOnOfflineData() {
        XCTAssertTrue(searchSectionShown(active: true, pending: false, recording: false, offline: false))
        XCTAssertTrue(searchSectionShown(active: false, pending: true, recording: false, offline: false))
        XCTAssertFalse(searchSectionShown(active: false, pending: false, recording: false, offline: false))
        XCTAssertFalse(searchSectionShown(active: true, pending: true, recording: false, offline: true))
        XCTAssertTrue(searchSectionShown(active: true, pending: false, recording: true, offline: true))
    }
}
