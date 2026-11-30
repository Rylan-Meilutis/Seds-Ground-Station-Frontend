import Foundation
import XCTest
@testable import WatchCore

/// `settings_migration` vectors from watch/test-vectors.json (settings.rs and
/// the Wear OS core check the same cases): settings schema version 3, the
/// opt-in auto-cycle page, the Actions page for permitted accounts only and
/// the user-set flags.
final class SettingsMigrationTests: XCTestCase {
    struct Expect: Decodable {
        let version: Int
        let cycle: Bool
        let actions: Bool
        let user_set: [String]
        let pages: [String]
    }
    struct Case: Decodable {
        let name: String
        let stored: StatusTests.AnyJSON?
        let offered: [String]
        let edit: [String: Bool]?
        let expect: Expect
        /// Overrides of `expect` for the watch cores.
        let watch: WatchOverride?
    }
    struct WatchOverride: Decodable { let actions: Bool?; let pages: [String]? }
    struct Block: Decodable {
        let catalog_pages: StatusTests.AnyJSON
        let cases: [Case]
    }
    struct Vectors: Decodable { let settings_migration: Block }

    static func load() throws -> Block {
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let url = packageDir.appendingPathComponent("../../test-vectors.json").standardizedFileURL
        return try JSONDecoder().decode(Vectors.self, from: Data(contentsOf: url)).settings_migration
    }

    func testMigrationVectors() throws {
        let block = try Self.load()
        XCTAssertGreaterThanOrEqual(block.cases.count, 8)
        for c in block.cases {
            var settings = try c.stored.map { try JSONDecoder().decode(WatchSettings.self, from: Data($0.json.utf8)) }
                ?? WatchSettings()
            if let edit = c.edit {
                let before = settings
                for (id, on) in edit { settings.setPageEnabled(id, on) }
                settings.noteUserChanges(from: before)
            }
            XCTAssertEqual(settings.version, c.expect.version, c.name)
            XCTAssertEqual(settings.pageEnabled(cyclePageId), c.expect.cycle, c.name)
            XCTAssertEqual(settings.pageEnabled(actionsPageId), c.watch?.actions ?? c.expect.actions, c.name)
            XCTAssertEqual(settings.userSet, c.expect.user_set, c.name)
            // The catalog's Actions page carries the offered actions.
            let actionsJSON = "[" + c.offered.map { #"{"cmd":"\#($0)","label":"\#($0)","abort":\#($0 == "Abort")}"# }
                .joined(separator: ",") + "]"
            let offered = try JSONDecoder().decode([PageAction].self, from: Data(actionsJSON.utf8))
            var catalog = try JSONDecoder().decode([Page].self, from: Data(block.catalog_pages.json.utf8))
            for i in catalog.indices where catalog[i].pageKind == .actions { catalog[i].actions = offered }
            XCTAssertEqual(resolvedPages(settings, catalog: catalog).map(\.id), c.watch?.pages ?? c.expect.pages, c.name)
            // Encoding and decoding again changes nothing.
            let again = try JSONDecoder().decode(WatchSettings.self, from: JSONEncoder().encode(settings))
            XCTAssertEqual(again, settings, c.name)
        }
    }

    func testSnapshotDropsAnEmptyActionsPage() throws {
        let json = #"""
        {"v":1,"pages":[{"id":"actions","kind":"actions","title":"Actions","items":[]},
                        {"id":"compass","kind":"compass","title":"Recovery","items":[]}],
         "catalog":{"items":[],"targets":[],"pages":[{"id":"actions","kind":"actions","title":"Actions","items":[]}]}}
        """#
        let snapshot = try XCTUnwrap(Snapshot.parse(json))
        XCTAssertEqual(snapshot.pages.map(\.id), ["compass"])
        XCTAssertEqual(snapshot.catalog?.pages.count, 0)
    }

    func testFlagsAreStickyAndTheDashboardStaysOn() {
        var s = WatchSettings()
        XCTAssertFalse(s.cycleOn)
        var before = s
        s.setPageEnabled(cyclePageId, true)
        s.noteUserChanges(from: before)
        XCTAssertEqual(s.userSet, ["page:cycle"])
        before = s
        var dropped = s
        dropped.userSet = []
        dropped.setPageEnabled(dashboardPageId, false)
        dropped.noteUserChanges(from: before)
        XCTAssertEqual(dropped.userSet, ["page:cycle"])
        XCTAssertTrue(dropped.pageEnabled(dashboardPageId))
    }
}

/// `direct_link_setting` vectors (the Wear OS core checks the same).
final class DirectLinkRowTests: XCTestCase {
    struct Expect: Decodable { let shown_on: Bool; let enabled: Bool; let note: String? }
    struct Case: Decodable { let pref: Bool; let configured: Bool; let phone_signed_in: Bool; let expect: Expect }
    struct Block: Decodable { let cases: [Case] }
    struct Vectors: Decodable { let direct_link_setting: Block }

    func testDirectLinkSettingVectors() throws {
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let url = packageDir.appendingPathComponent("../../test-vectors.json").standardizedFileURL
        let cases = try JSONDecoder().decode(Vectors.self, from: Data(contentsOf: url)).direct_link_setting.cases
        XCTAssertEqual(cases.count, 8)
        for c in cases {
            let row = DirectLinkRow(pref: c.pref, configured: c.configured, phoneSignedIn: c.phone_signed_in)
            let name = "\(c.pref) \(c.configured) \(c.phone_signed_in)"
            XCTAssertEqual(row.shownOn, c.expect.shown_on, name)
            XCTAssertEqual(row.enabled, c.expect.enabled, name)
            XCTAssertEqual(row.note, c.expect.note, name)
            if !row.enabled { XCTAssertFalse(row.shownOn, name) }
        }
    }
}
