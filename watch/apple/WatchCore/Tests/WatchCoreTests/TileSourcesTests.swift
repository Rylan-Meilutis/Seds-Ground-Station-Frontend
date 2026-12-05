import Foundation
import XCTest
@testable import WatchCore

/// Same checks as the Kotlin TileSourcesVectorsTest: the `tile_sources` and
/// `scroll_fade` vectors in watch/test-vectors.json.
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
                                          bytes: (c["bytes"] as? NSNumber)?.intValue ?? 0, error: optString(c["error"]))
            switch c["want"] as? String {
            case "tile": XCTAssertEqual(got, .tile, name)
            case "missing": XCTAssertEqual(got, .missing, name)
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
            let got = TileSource.of(provision: provision, stationBase: optString(c["station_base"]))
            if let want = c["want"] as? [String: Any] {
                XCTAssertEqual(got?.base, want["base"] as? String, name)
                XCTAssertEqual(got?.token, optString(want["token"]), name)
                XCTAssertEqual(got?.skipTLS, want["skip_tls"] as? Bool, name)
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

    func testScrollFade() throws {
        let root = try Self.vectorRoot()
        for c in try XCTUnwrap(root["scroll_fade"] as? [[String: Any]]) {
            let name = c["name"] as? String ?? ""
            let height = (c["height"] as? NSNumber)?.doubleValue ?? .nan
            XCTAssertEqual(ScrollFade.opaqueUntil(height: height), (c["opaque_until"] as? NSNumber)?.doubleValue ?? .nan,
                           accuracy: 1e-9, name)
            for sample in c["samples"] as? [[NSNumber]] ?? [] {
                XCTAssertEqual(ScrollFade.opacity(y: sample[0].doubleValue, height: height), sample[1].doubleValue,
                               accuracy: 1e-9, "\(name) y=\(sample[0])")
            }
        }
        XCTAssertEqual(ScrollFade.fadeHeight, 12)
    }
}
