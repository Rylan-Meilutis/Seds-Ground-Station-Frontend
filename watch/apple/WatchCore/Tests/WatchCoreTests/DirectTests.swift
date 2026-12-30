import Foundation
import XCTest
@testable import WatchCore

/// link_route, action_outcome, action_button, page_layout, provision and
/// direct_status vectors from watch/test-vectors.json (the Wear OS core
/// checks the same ones in DirectVectorsTest.kt).
final class DirectTests: XCTestCase {
    struct PhoneIn: Decodable { let mode: String; let age_ms: Int64 }
    struct Route: Decodable {
        let name: String
        let phone: PhoneIn?
        let direct_age_ms: Int64?
        let fresh_ms: Int64
        let foreground: Bool
        let configured: Bool
        let route: String
        let poll: Bool
    }
    struct Outcome: Decodable {
        let name: String
        let status: Int?
        let body: String
        let error: String?
        let kind: String
        let text: String
    }
    struct ButtonExpect: Decodable { let enabled: Bool; let note: String?; let confirm: String; let not_sent: String? }
    struct Button: Decodable {
        let name: String
        let abort: Bool
        let enabled: Bool
        let reason: String?
        let fresh: Bool
        let token: Bool
        let unavailable: String?
        let expect: ButtonExpect
    }
    struct LayoutPage: Decodable { let id: String; let kind: String; let items: [String]; let actions: [String] }
    struct Layout: Decodable {
        let name: String
        let settings: StatusTests.AnyJSON
        let catalog_pages: StatusTests.AnyJSON
        let published: StatusTests.AnyJSON
        let expect: [LayoutPage]
    }
    struct ProvisionExpect: Decodable {
        let configured: Bool
        let base: String
        let address: String
        let token: String?
        let commands: [String]
        let seq: Int64?
        let tls_sha256: String?
    }
    struct ProvisionTrustCase: Decodable {
        let name: String
        let base: String
        let skip_tls: Bool
        let tls_sha256: String?
        let host: String
        let port: Int
        let presented: String?
        let expect: String
    }
    struct SupersedesCase: Decodable { let name: String; let next: Int64?; let held: Int64?; let held_refused: Bool; let expect: Bool }
    struct RejectionCase: Decodable { let name: String; let status: Int?; let certificate_refused: Bool; let expect: String? }
    struct ProvisionCase: Decodable { let name: String; let json: StatusTests.AnyJSON; let expect: ProvisionExpect? }
    struct MergeExpect: Decodable {
        let mode: String
        let source: String
        let station_address: String
        let station_link: String
        let page_ids: [String]
        let altitude: String
        let targets: Int
        let dump_enabled: Bool
        let dump_reason: String
        let units: String
    }
    struct Merge: Decodable {
        let base: StatusTests.AnyJSON
        let direct: StatusTests.AnyJSON
        let address: String
        let expect: MergeExpect
    }
    struct DirectStatus: Decodable { let item_ids: [String]; let merge: Merge }
    struct Vectors: Decodable {
        let link_route: [Route]
        let action_outcome: [Outcome]
        let action_button: [Button]
        let page_layout: [Layout]
        let provision: [ProvisionCase]
        let provision_trust: [ProvisionTrustCase]
        let provision_supersedes: [SupersedesCase]
        let direct_rejection: [RejectionCase]
        let direct_status: DirectStatus
    }

    static func loadVectors() throws -> Vectors {
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let url = packageDir.appendingPathComponent("../../test-vectors.json").standardizedFileURL
        return try JSONDecoder().decode(Vectors.self, from: Data(contentsOf: url))
    }

    func testLinkRouteVectors() throws {
        let v = try Self.loadVectors()
        XCTAssertGreaterThanOrEqual(v.link_route.count, 10)
        for c in v.link_route {
            let mode = c.phone.map { Mode(rawValue: $0.mode)! }
            let route = chooseRoute(phoneMode: mode, phoneAgeMs: c.phone?.age_ms, directAgeMs: c.direct_age_ms, freshMs: c.fresh_ms)
            XCTAssertEqual(route.rawValue, c.route, c.name)
            let poll = shouldPollDirect(phoneMode: mode, phoneAgeMs: c.phone?.age_ms, freshMs: c.fresh_ms,
                                        foreground: c.foreground, configured: c.configured)
            XCTAssertEqual(poll, c.poll, c.name)
        }
        XCTAssertEqual(phoneFreshMs(.balanced), 6_000)
        XCTAssertEqual(phoneFreshMs(.saver), 15_000)
        XCTAssertEqual(directPollMs(.recovery), 2_000)
    }

    func testActionOutcomeVectors() throws {
        for c in try Self.loadVectors().action_outcome {
            let r = actionOutcome(status: c.status, body: c.body, error: c.error)
            XCTAssertEqual(r.outcome.rawValue, c.kind, c.name)
            XCTAssertEqual(r.text, c.text, c.name)
        }
    }

    func testActionButtonVectors() throws {
        for c in try Self.loadVectors().action_button {
            let b = actionButton(abort: c.abort, state: ActionState(enabled: c.enabled, reason: c.reason),
                                 fresh: c.fresh, token: c.token, unavailable: c.unavailable)
            XCTAssertEqual(b.enabled, c.expect.enabled, c.name)
            XCTAssertEqual(b.note, c.expect.note, c.name)
            XCTAssertEqual(b.confirm.rawValue, c.expect.confirm, c.name)
            XCTAssertEqual(b.notSent, c.expect.not_sent, c.name)
        }
        // The press on a pressable Abort that cannot go out says so.
        XCTAssertEqual(abortNotSent("Sign in on the phone."),
                       ActionResult(.refused, "ABORT not sent: Sign in on the phone"))
    }

    func testPageLayoutVectors() throws {
        let v = try Self.loadVectors()
        XCTAssertGreaterThanOrEqual(v.page_layout.count, 4)
        for c in v.page_layout {
            let settings = try JSONDecoder().decode(WatchSettings.self, from: Data(c.settings.json.utf8))
            let catalog = try JSONDecoder().decode([Page].self, from: Data(c.catalog_pages.json.utf8))
            let published = try JSONDecoder().decode([Page].self, from: Data(c.published.json.utf8))
            let pages = resolvedPages(settings, catalog: catalog, published: published)
            XCTAssertEqual(pages.map(\.id), c.expect.map(\.id), c.name)
            for (page, want) in zip(pages, c.expect) {
                XCTAssertEqual(page.kind, want.kind, "\(c.name) \(page.id)")
                XCTAssertEqual(page.items, want.items, "\(c.name) \(page.id)")
                XCTAssertEqual(page.actions.map(\.cmd), want.actions, "\(c.name) \(page.id)")
                XCTAssertLessThanOrEqual(page.actions.count, maxPageActions)
            }
        }
    }

    func testProvisionVectors() throws {
        for c in try Self.loadVectors().provision {
            let p = DirectProvision.parse(c.json.json)
            guard let want = c.expect else {
                XCTAssertNil(p, c.name)
                continue
            }
            let got = try XCTUnwrap(p, c.name)
            XCTAssertEqual(got.configured, want.configured, c.name)
            XCTAssertEqual(got.base, want.base, c.name)
            XCTAssertEqual(got.address, want.address, c.name)
            XCTAssertEqual(got.token, want.token, c.name)
            XCTAssertEqual(got.commands, want.commands, c.name)
            XCTAssertEqual(got.seq, want.seq, c.name)
            XCTAssertEqual(got.tlsSHA256, want.tls_sha256, c.name)
        }
    }

    /// The direct link's TLS rule (`DirectProvision.trust`, used by the
    /// trust delegate for polls, commands, tiles and voice): a pin accepts
    /// exactly that certificate whatever names it carries.
    func testProvisionTrustVectors() throws {
        for c in try Self.loadVectors().provision_trust {
            var json: [String: Any] = ["v": protocolVersion, "type": "direct", "enabled": true, "addresses": [c.base],
                                       "token": "gsw1.t", "skip_tls": c.skip_tls]
            if let pin = c.tls_sha256 { json["tls_sha256"] = pin }
            let text = String(decoding: try JSONSerialization.data(withJSONObject: json), as: UTF8.self)
            let p = try XCTUnwrap(DirectProvision.parse(text), c.name)
            let decision = p.trust?.decide(host: c.host, port: c.port, presentedSHA256: c.presented) ?? .systemDefault
            XCTAssertEqual(decision.rawValue, c.expect, c.name)
            let tiles = TileSource.of(provision: p, stationBase: nil)?.trust?
                .decide(host: c.host, port: c.port, presentedSHA256: c.presented) ?? .systemDefault
            XCTAssertEqual(tiles.rawValue, c.expect, c.name + " (tiles)")
        }
    }

    func testProvisionSupersedesVectors() throws {
        for c in try Self.loadVectors().provision_supersedes {
            var json: [String: Any] = ["v": protocolVersion, "type": "direct"]
            if let next = c.next { json["seq"] = next }
            let text = String(decoding: try JSONSerialization.data(withJSONObject: json), as: UTF8.self)
            let p = try XCTUnwrap(DirectProvision.parse(text), c.name)
            XCTAssertEqual(p.supersedes(heldSeq: c.held, heldRefused: c.held_refused), c.expect, c.name)
        }
    }

    func testDirectRejectionVectors() throws {
        for c in try Self.loadVectors().direct_rejection {
            XCTAssertEqual(directRejection(status: c.status, certificateRefused: c.certificate_refused), c.expect, c.name)
        }
        XCTAssertEqual(WatchMessage.directRejected(reason: "token", seq: 7).json(),
                       #"{"reason":"token","seq":7,"type":"direct_rejected","v":1}"#)
        XCTAssertEqual(WatchMessage.directRejected(reason: "certificate", seq: nil).json(),
                       #"{"reason":"certificate","type":"direct_rejected","v":1}"#)
    }

    func testDirectStatusMerge() throws {
        let m = try Self.loadVectors().direct_status.merge
        let base = try XCTUnwrap(Snapshot.parse(m.base.json))
        let direct = try XCTUnwrap(Snapshot.parse(m.direct.json))
        let merged = direct.mergedDirect(base: base, address: m.address)
        XCTAssertEqual(merged.mode.rawValue, m.expect.mode)
        XCTAssertEqual(merged.source, m.expect.source)
        XCTAssertEqual(merged.station?.address, m.expect.station_address)
        XCTAssertEqual(merged.station?.link, m.expect.station_link)
        XCTAssertEqual(merged.pages.map(\.id), m.expect.page_ids)
        XCTAssertEqual(merged.items["altitude"]?.text, m.expect.altitude)
        XCTAssertEqual(merged.targets.count, m.expect.targets)
        XCTAssertEqual(merged.actions["Dump"]?.enabled, m.expect.dump_enabled)
        XCTAssertEqual(merged.actions["Dump"]?.reason, m.expect.dump_reason)
        XCTAssertEqual(merged.settings?.units.rawValue, m.expect.units)
        XCTAssertEqual(pageActionCommands(merged.pages), ["Abort", "Dump"])
    }

    func testRequests() throws {
        let url = try XCTUnwrap(statusURL(base: "https://gs.local:3000", units: .imperial, actions: ["Abort", "Dump"], staleAfterS: 30))
        XCTAssertEqual(url.absoluteString,
                       "https://gs.local:3000/api/watch/status?units=imperial&stale_after_s=30&actions=Abort,Dump")
        XCTAssertEqual(commandURL(base: "http://192.168.3.7:3000")?.absoluteString, "http://192.168.3.7:3000/api/command")
        XCTAssertEqual(String(decoding: commandBody("Abort"), as: UTF8.self), "\"Abort\"")
    }
}
