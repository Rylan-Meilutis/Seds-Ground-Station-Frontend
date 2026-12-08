import Foundation
import XCTest
@testable import WatchCore

final class ModelTests: XCTestCase {
    // The example from docs/watch-companion.md, filled in, plus fields this
    // build does not know about.
    static let docSnapshot = """
    {"v":1,"seq":42,"mode":"live","future_top_level":{"x":1},
     "station":{"name":"GroundStation","role":"primary","link":"connected","telemetry_age_ms":350},
     "account":{"signed_in":true,"sync":"synced"},
     "items":{"flight_state":{"label":"Flight state","text":"Descent","unit":"","age_ms":0,"stale":false,"level":"normal"},
              "t_clock":{"label":"T-clock","text":"T+ 01:23","unit":"","age_ms":0,"stale":false,"level":"normal","clock":{"kind":"tplus","ms":83000}},
              "altitude":{"label":"Altitude","text":"1234","value":1234.0,"unit":"m","age_ms":200,"stale":false,"level":"normal","color":"red"},
              "velocity":{"label":"Velocity","text":"--","unit":"m/s","age_ms":null,"stale":true,"level":"unknown"}},
     "pages":[{"id":"flight","kind":"items","title":"Flight","items":["flight_state","t_clock","altitude","velocity"]},
              {"id":"cycle","kind":"cycle","title":"Cycle","items":[]},
              {"id":"compass","kind":"compass","title":"Recovery","items":[]}],
     "targets":[{"id":"rocket","label":"Rocket","lat":32.99,"lon":-106.97,"alt_m":1401.0,"age_ms":3000,"stale":false,"source":"Rocket GPS","fallback":false},
                {"id":"ground_station","label":"Ground station","lat":32.98,"lon":-106.98,"alt_m":null,"age_ms":0,"stale":false,"source":"Saved GroundStation (manual)","fallback":true}],
     "settings":{"version":1,"updated_ms":1730000000000,"updated_by":"phone",
                 "pages":[{"id":"flight","enabled":true},{"id":"propulsion","enabled":true},{"id":"trajectory","enabled":true},
                          {"id":"health","enabled":true},{"id":"cycle","enabled":true},{"id":"compass","enabled":true}],
                 "cycle":{"items":["flight_state","t_clock","altitude","velocity","tank_pressure"],"interval_s":5,"autostart":true},
                 "compass":{"north":"true","stale_after_s":30,"targets":["rocket","ground_station","rrls"]},
                 "units":"metric","power":"balanced"},
     "catalog":{"items":[{"id":"altitude","label":"Altitude","group":"Trajectory"}],
                "pages":[{"id":"flight","kind":"items","title":"Flight","items":["flight_state","t_clock","altitude","velocity"]},
                         {"id":"propulsion","kind":"items","title":"Propulsion","items":["tank_pressure"]},
                         {"id":"cycle","kind":"cycle","title":"Cycle","items":[]},
                         {"id":"compass","kind":"compass","title":"Recovery","items":[]}],
                "targets":[{"id":"rocket","label":"Rocket"}]},
     "link_timeout_s":15}
    """

    func testDecodesDocExample() throws {
        let s = try XCTUnwrap(Snapshot.parse(Self.docSnapshot))
        XCTAssertEqual(s.seq, 42)
        XCTAssertEqual(s.mode, .live)
        XCTAssertEqual(s.station?.telemetryAgeMs, 350)
        XCTAssertEqual(s.account?.signedIn, true)
        XCTAssertEqual(s.items.count, 4)
        XCTAssertEqual(s.items["altitude"]?.value, 1234)
        XCTAssertNil(s.items["velocity"]?.ageMs)
        XCTAssertEqual(s.items["velocity"]?.level, .unknown)
        XCTAssertEqual(s.items["t_clock"]?.clock, LaunchClock(kind: "tplus", ms: 83000))
        XCTAssertEqual(s.items["t_clock"]?.displayText(elapsedMs: 2000), "T+ 01:25")
        XCTAssertEqual(s.pages.map(\.pageKind), [.items, .cycle, .compass])
        XCTAssertEqual(s.targets.count, 2)
        XCTAssertNil(s.targets[1].altM)
        XCTAssertTrue(s.targets[1].fallback)
        XCTAssertFalse(s.targets[1].predicted, "absent means not predicted")
        XCTAssertEqual(s.settings?.updatedMs, 1_730_000_000_000)
        XCTAssertEqual(s.settings?.compass.north, .trueNorth)
        XCTAssertEqual(s.settings?.cycle.intervalS, 5)
        XCTAssertEqual(s.catalog?.pages.count, 4)
        XCTAssertEqual(s.linkTimeoutS, 15)
        XCTAssertEqual(s.label(forItem: "altitude"), "Altitude")
        XCTAssertEqual(s.label(forItem: "nope"), "nope")
    }

    func testUnknownPageKindAndTolerantDecoding() throws {
        let json = """
        {"v":1,"seq":1,"mode":"replay","items":{"a":{"text":"5"},"b":42},
         "pages":[{"id":"map","kind":"map","title":"Map","items":[]},{"kind":"items"},{"id":"x","kind":"items","title":"X","items":["a"]}],
         "targets":[{"id":"rocket","lat":1.0,"lon":2.0,"predicted":"yes","demo_offset":{"north_m":10,"east_m":-5}},{"id":"broken","lat":"n/a"}]}
        """
        let s = try XCTUnwrap(Snapshot.parse(json))
        XCTAssertEqual(s.mode, .live, "unknown mode falls back")
        XCTAssertEqual(s.items.keys.sorted(), ["a"])
        XCTAssertEqual(s.items["a"]?.level, .unknown)
        XCTAssertEqual(s.pages.map(\.id), ["map", "x"])
        XCTAssertEqual(s.pages[0].pageKind, .unknown("map"))
        XCTAssertEqual(s.targets.map(\.id), ["rocket"])
        XCTAssertEqual(s.targets[0].label, "rocket")
        XCTAssertEqual(s.targets[0].demoOffset?.eastM, -5)
        XCTAssertFalse(s.targets[0].predicted, "a malformed flag decodes softly")
        XCTAssertNil(s.settings)
        XCTAssertEqual(s.linkTimeoutS, 15)
        XCTAssertNil(Snapshot.parse("not json"))
    }

    func testOutgoingMessages() throws {
        XCTAssertEqual(WatchMessage.hello(app: nil).json(), #"{"type":"hello","v":1}"#)
        // A watch without its direct-link token says so (the phone resends it).
        XCTAssertEqual(WatchMessage.hello(app: nil, direct: false).json(), #"{"direct":false,"type":"hello","v":1}"#)
        let app = WatchAppInfo(version: "0.4.0", build: "43")
        XCTAssertEqual(WatchMessage.hello(app: app).json(),
                       #"{"app":{"build":"43","platform":"watchos","version":"0.4.0"},"type":"hello","v":1}"#)
        XCTAssertEqual(WatchMessage.activity(foreground: true, page: "compass", app: nil).json(),
                       #"{"foreground":true,"page":"compass","type":"activity","v":1}"#)
        XCTAssertEqual(WatchMessage.activity(foreground: false, page: nil, app: app).json(),
                       #"{"app":{"build":"43","platform":"watchos","version":"0.4.0"},"foreground":false,"type":"activity","v":1}"#)
        // The test bundle has no app version: empty strings, never a crash.
        XCTAssertEqual(WatchAppInfo.fromBundle(Bundle(for: ModelTests.self)).platform, "watchos")
        let s = WatchSettings().stamped(previousMs: 0, nowMs: 5)
        let json = try XCTUnwrap(WatchMessage.settings(s).json())
        let obj = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any])
        XCTAssertEqual(obj["type"] as? String, "settings")
        let inner = try XCTUnwrap(obj["settings"] as? [String: Any])
        XCTAssertEqual(inner["updated_by"] as? String, "watch")
    }

    func testSettingsEncodeWithDocKeys() throws {
        var s = WatchSettings()
        s.compass.north = .magnetic
        let enc = JSONEncoder()
        enc.outputFormatting = [.sortedKeys]
        let json = String(decoding: try enc.encode(s), as: UTF8.self)
        for key in ["\"version\":4", "\"hidden_actions\":[]", "\"direct_link\":true", "\"updated_ms\":0", "\"updated_by\":\"phone\"", "\"interval_s\":5", "\"autostart\":true",
                    "\"north\":\"magnetic\"", "\"stale_after_s\":30", "\"units\":\"metric\"", "\"power\":\"balanced\"",
                    "\"enabled\":true"] {
            XCTAssertTrue(json.contains(key), "\(key) missing in \(json)")
        }
        let back = try JSONDecoder().decode(WatchSettings.self, from: Data(json.utf8))
        XCTAssertEqual(back, s)
        // Missing fields take defaults; unknown values fall back.
        let partial = try JSONDecoder().decode(WatchSettings.self, from: Data(#"{"units":"imperial","power":"turbo","x":1}"#.utf8))
        XCTAssertEqual(partial.units, .imperial)
        XCTAssertEqual(partial.power, .balanced)
        XCTAssertEqual(partial.pages, WatchSettings().pages)
    }

    func testSettingsEditing() {
        var s = WatchSettings()
        s.movePage("flight", up: true)
        XCTAssertEqual(s.pages[0].id, "flight")
        // The voice page is last by default (appended after compass).
        s.movePage("voice", up: true)
        XCTAssertEqual(s.pages[s.pages.count - 2].id, "voice")
        s.movePage("voice", up: false)
        XCTAssertEqual(s.pages.last?.id, "voice")
        s.togglePage("propulsion")
        XCTAssertEqual(s.pages.first { $0.id == "propulsion" }?.enabled, false)

        s.cycle.items = ["altitude"]
        s.toggleCycleItem("altitude")
        XCTAssertEqual(s.cycle.items, ["altitude"], "never empties")
        s.toggleCycleItem("velocity")
        s.moveCycleItem("velocity", up: true)
        XCTAssertEqual(s.cycle.items, ["velocity", "altitude"])
        s.toggleCycleItem("unknown", known: ["altitude", "velocity"])
        XCTAssertEqual(s.cycle.items.count, 2)
        for i in 0..<20 { s.toggleCycleItem("item\(i)") }
        XCTAssertEqual(s.cycle.items.count, maxCycleItems)

        s.compass.targets = ["rocket"]
        s.toggleTarget("rocket")
        XCTAssertEqual(s.compass.targets, ["rocket"])
        s.toggleTarget("rrls", known: ["rocket", "rrls"])
        XCTAssertEqual(s.compass.targets, ["rocket", "rrls"])

        s.setIntervalS(0)
        XCTAssertEqual(s.cycle.intervalS, 2)
        s.setIntervalS(500)
        XCTAssertEqual(s.cycle.intervalS, 60)
        s.setStaleAfterS(1)
        XCTAssertEqual(s.compass.staleAfterS, 5)
        s.setStaleAfterS(99_999)
        XCTAssertEqual(s.compass.staleAfterS, 600)
    }

    func testStampingAndEcho() {
        let a = WatchSettings().stamped(previousMs: 0, nowMs: 1_000, by: .phone)
        let b = a.stamped(previousMs: a.updatedMs, nowMs: 500) // watch clock behind
        XCTAssertEqual(b.updatedMs, 1_001)
        XCTAssertEqual(b.updatedBy, .watch)
        XCTAssertEqual(a.stamped(previousMs: 10, nowMs: 2_000).updatedMs, 2_000)
        XCTAssertFalse(echoConfirms(pending: b, echoed: a))
        XCTAssertTrue(echoConfirms(pending: b, echoed: b))
        XCTAssertFalse(echoConfirms(pending: b, echoed: nil))
    }

    func testPageItemEditing() {
        var s = WatchSettings()
        s.pages.removeAll { $0.id == dashboardPageId }  // flight first
        let defaults = defaultPageItems["flight"]!
        s.pages[0].items = []  // a version 1 document
        s.togglePageItem("flight", "tank_pressure", defaults: defaults)
        XCTAssertEqual(s.pages[0].items, defaults + ["tank_pressure"])
        s.movePageItem("flight", "tank_pressure", up: true, defaults: defaults)
        XCTAssertEqual(s.pages[0].items, ["flight_state", "t_clock", "altitude", "tank_pressure", "velocity"])
        for id in s.pages[0].items { s.togglePageItem("flight", id, defaults: defaults) }
        XCTAssertEqual(s.pages[0].items, ["velocity"], "never empties")
        for i in 0..<20 { s.togglePageItem("flight", "item\(i)", defaults: defaults) }
        XCTAssertEqual(s.pages[0].items.count, maxPageItems)
        s.togglePageItem("flight", "bogus", defaults: defaults, known: ["velocity"])
        XCTAssertFalse(s.pages[0].items.contains("bogus"))
        s.pages[0].actions = ["Abort", "Dump"]
        s.removePageAction("flight", "Abort")
        XCTAssertEqual(s.pages[0].actions, ["Dump"])
    }

    func testVersion1SettingsDecodeToDefaultLayout() throws {
        let snap = try XCTUnwrap(Snapshot.parse(Self.docSnapshot))
        let s = try XCTUnwrap(snap.settings)
        XCTAssertTrue(s.pages.allSatisfy { $0.items.isEmpty && $0.actions.isEmpty })
        XCTAssertTrue(s.directLink)
        let pages = resolvedPages(s, catalog: snap.catalog?.pages ?? [])
        XCTAssertEqual(pages.first?.items, ["flight_state", "t_clock", "altitude", "velocity"])
        XCTAssertTrue(pages.allSatisfy { $0.actions.isEmpty })
    }

    func testResolvedPages() throws {
        let snap = try XCTUnwrap(Snapshot.parse(Self.docSnapshot))
        var s = try XCTUnwrap(snap.settings)
        // The version 1 document migrated: the auto-cycle page is opt-in.
        XCTAssertFalse(s.cycleOn)
        s.togglePage("flight")
        s.movePage("compass", up: true)
        XCTAssertEqual(resolvedPages(s, catalog: snap.catalog?.pages ?? []).map(\.id), ["propulsion", "compass"])
        let before = s
        s.setPageEnabled(cyclePageId, true)
        s.noteUserChanges(from: before)
        XCTAssertEqual(s.userSet, ["page:cycle"])
        XCTAssertEqual(resolvedPages(s, catalog: snap.catalog?.pages ?? []).map(\.id), ["propulsion", "compass", "cycle"])
    }

    /// `watch/phone-snapshot-sample.json`: a snapshot the phone builds with
    /// every field it can send (Rust `phone_snapshot_sample_has_every_field_the_phone_sends`
    /// keeps it current). A field this watch cannot read must never make it
    /// drop the snapshot.
    func testPhoneSnapshotSampleDecodes() throws {
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let url = packageDir.appendingPathComponent("../../phone-snapshot-sample.json").standardizedFileURL
        let text = try String(contentsOf: url, encoding: .utf8)
        let snap = try XCTUnwrap(Snapshot.parse(text))
        XCTAssertEqual(snap.mode, .live)
        XCTAssertEqual(snap.actions["Dump"]?.output, "open")
        XCTAssertEqual(snap.actions["Dump"]?.active, true)
        XCTAssertEqual(snap.actions["NormallyOpen"]?.output, "closed")
        XCTAssertEqual(snap.actions["Nitrous"]?.enabled, false)
        XCTAssertNotNil(snap.actions["Nitrous"]?.reason)
        let actions = snap.pages.flatMap(\.actions)
        XCTAssertEqual(actions.first { $0.cmd == "Dump" }?.role, "valve_dump")
        XCTAssertEqual(actions.first { $0.cmd == "Abort" }?.colourRole.key, ActionRoles.danger)
        XCTAssertEqual(snap.station?.tlsSHA256, "0c7ebdafc7607ca5a3aa37133d45158a6d1637ffdab838f1a740e1269f639c47")
        XCTAssertEqual(snap.station?.address, "jupiter:3443")
        XCTAssertNotNil(snap.phoneFix)
        XCTAssertFalse(snap.targets.isEmpty)
        XCTAssertNotNil(snap.settings)
        XCTAssertFalse(snap.catalog?.pages.isEmpty ?? true)
    }
}
