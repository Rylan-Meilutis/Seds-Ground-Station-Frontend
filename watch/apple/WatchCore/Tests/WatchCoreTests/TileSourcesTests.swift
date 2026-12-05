import Foundation
import XCTest
@testable import WatchCore

/// Same checks as the Kotlin TileSourcesVectorsTest: the `tile_sources`
/// vectors in watch/test-vectors.json (paths, sources, station trust).
final class TileSourcesTests: XCTestCase {
    static func vectorRoot() throws -> [String: Any] {
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent() // WatchCoreTests
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // WatchCore
        let url = packageDir.appendingPathComponent("../../test-vectors.json").standardizedFileURL
        return try XCTUnwrap(try JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
    }

    private func cases(_ name: String) throws -> [[String: Any]] {
        let sources = try XCTUnwrap(Self.vectorRoot()["tile_sources"] as? [String: Any])
        return try XCTUnwrap(sources[name] as? [[String: Any]], name)
    }

    private func optString(_ v: Any?) -> String? { v as? String }

    private func station(_ c: [String: Any]) -> StationTilePath {
        switch c["station"] as? String ?? c["want"] as? String ?? "" {
        case "not_set_up": return .notSetUp
        case "loading": return .loading
        case "ok": return .ok
        case "no_tiles": return .noTiles
        case "untrusted": return .untrusted
        default: return .failed(c["reason"] as? String ?? "")
        }
    }

    func testPhonePath() throws {
        for c in try cases("phone") {
            let name = c["name"] as? String ?? ""
            let got = PhoneTilePath.of(reachable: c["reachable"] as? Bool ?? false, fresh: c["fresh"] as? Bool ?? false,
                                       stationLink: optString(c["link"]))
            XCTAssertEqual(got.rawValue, c["want"] as? String, name)
        }
    }

    func testFetchOutcome() throws {
        for c in try cases("fetch") {
            let name = c["name"] as? String ?? ""
            let got = TileFetchOutcome.of(status: (c["status"] as? NSNumber)?.intValue,
                                          bytes: (c["bytes"] as? NSNumber)?.intValue ?? 0, error: optString(c["error"]),
                                          untrusted: c["untrusted"] as? Bool ?? false)
            switch c["want"] as? String {
            case "tile": XCTAssertEqual(got, .tile, name)
            case "missing": XCTAssertEqual(got, .missing, name)
            case "untrusted": XCTAssertEqual(got, .untrusted, name)
            default: XCTAssertEqual(got, .failed(c["reason"] as? String ?? ""), name)
            }
        }
    }

    func testSourceSelection() throws {
        for c in try cases("source") {
            let name = c["name"] as? String ?? ""
            var provision: DirectProvision?
            if let raw = c["provision"] as? [String: Any] {
                let data = try JSONSerialization.data(withJSONObject: raw)
                provision = DirectProvision.parse(String(decoding: data, as: UTF8.self))
                XCTAssertNotNil(provision, name)
            }
            let got = TileSource.of(provision: provision, stationBase: optString(c["station_base"]),
                                    tlsSHA256: optString(c["station_tls_sha256"]),
                                    skipTLS: c["station_skip_tls"] as? Bool ?? false)
            if let want = c["want"] as? [String: Any] {
                XCTAssertEqual(got?.base, want["base"] as? String, name)
                XCTAssertEqual(got?.token, optString(want["token"]), name)
                XCTAssertEqual(got?.skipTLS, want["skip_tls"] as? Bool, name)
                XCTAssertEqual(got?.tlsSHA256, optString(want["tls_sha256"]), name)
                // The station's trust never carries the watch token.
                if provision == nil { XCTAssertNil(got?.token, name) }
            } else {
                XCTAssertNil(got, name)
            }
        }
    }

    func testStationPath() throws {
        for c in try cases("station") {
            let name = c["name"] as? String ?? ""
            let source = (c["source"] as? Bool ?? false) ? TileSource(base: "http://gs.local:3000", token: nil, skipTLS: false) : nil
            var last: TileFetchOutcome?
            switch c["last"] as? String {
            case "tile": last = TileFetchOutcome.tile
            case "missing": last = TileFetchOutcome.missing
            case "failed": last = TileFetchOutcome.failed(c["reason"] as? String ?? "")
            case "untrusted": last = TileFetchOutcome.untrusted
            default: last = nil
            }
            // The expected path is under "want" here ("station" in the text cases).
            XCTAssertEqual(StationTilePath.of(source: source, last: last), station(c), name)
        }
    }

    func testTextNamesTheMissingPaths() throws {
        for c in try cases("text") {
            let name = c["name"] as? String ?? ""
            let phone = try XCTUnwrap(PhoneTilePath(rawValue: c["phone"] as? String ?? ""), name)
            let sources = TileSources(phone: phone, station: station(c))
            XCTAssertEqual(MapTiles.tileHint(enabled: true, manifest: nil, cached: [], viewCovered: false,
                                             at: LatLon(lat: 42.96, lon: -77.36), sources: sources),
                           c["hint"] as? String, name)
            XCTAssertEqual(MapTiles.tileStatusText(enabled: true, manifest: nil, cached: [], sources: sources),
                           c["text"] as? String, name)
            // Off, covered or cached: the paths never show.
            XCTAssertNil(MapTiles.tileHint(enabled: false, manifest: nil, cached: [], viewCovered: false, at: nil,
                                           sources: sources), name)
            XCTAssertNil(MapTiles.tileHint(enabled: true, manifest: nil, cached: [], viewCovered: true, at: nil,
                                           sources: sources), name)
            XCTAssertEqual(MapTiles.tileStatusText(enabled: true, manifest: nil, cached: ["11/583/752"], sources: sources),
                           "1 map tiles", name)
        }
    }

    /// The pinning decision as a pure function: pinned fingerprint and
    /// presented leaf hash -> accept / reject, other hosts to the system.
    func testStationTrustPinsOnlyThatHost() throws {
        for c in try cases("trust") {
            let name = c["name"] as? String ?? ""
            let rule = StationTrust.of(base: c["base"] as? String ?? "", sha256: optString(c["tls_sha256"]),
                                       skipTLS: c["skip_tls"] as? Bool ?? false)
            XCTAssertEqual(rule == nil, c["no_rule"] as? Bool ?? false, name)
            let host = c["host"] as? String ?? ""
            let port = (c["port"] as? NSNumber)?.intValue ?? 0
            let presented = optString(c["presented"])
            let got = rule?.decide(host: host, port: port, presentedSHA256: presented) ?? .systemDefault
            XCTAssertEqual(got.rawValue, c["want"] as? String, name)
            XCTAssertEqual(StationTrust.decide(rule.map { [$0] } ?? [], host: host, port: port,
                                               presentedSHA256: presented), got, name)
        }
        let pin = String(repeating: "ab", count: 32)
        let rules = [StationTrust.of(base: "https://a.local", sha256: nil, skipTLS: true),
                     StationTrust.of(base: "https://b.local", sha256: pin, skipTLS: false)].compactMap { $0 }
        XCTAssertEqual(StationTrust.decide(rules, host: "b.local", port: 443,
                                           presentedSHA256: String(repeating: "cd", count: 32)), .reject)
        XCTAssertEqual(StationTrust.decide(rules, host: "a.local", port: 443, presentedSHA256: nil), .accept)
        XCTAssertEqual(StationTrust.decide(rules, host: "c.local", port: 443, presentedSHA256: pin), .systemDefault)
        XCTAssertEqual(StationTrust.decide([], host: "a.local", port: 443, presentedSHA256: pin), .systemDefault)
    }

    /// Lists fill the screen; only the resting insets are shared numbers.
    func testListInsets() throws {
        let v = try XCTUnwrap(Self.vectorRoot()["list_insets"] as? [String: Any])
        XCTAssertEqual(ListInsets.appleBottom, (v["apple_bottom"] as? NSNumber)?.doubleValue)
        XCTAssertEqual(ListInsets.wearTop, (v["wear_top"] as? NSNumber)?.doubleValue)
        XCTAssertEqual(ListInsets.wearBottom, (v["wear_bottom"] as? NSNumber)?.doubleValue)
        XCTAssertEqual(ListInsets.wearBottomNoDots, (v["wear_bottom_no_dots"] as? NSNumber)?.doubleValue)
    }
}
