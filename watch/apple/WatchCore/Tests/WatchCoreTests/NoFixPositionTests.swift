import Foundation
import XCTest
@testable import WatchCore

/// No fix means no position: 0,0, NaN, infinities and out-of-range points
/// never become a marker, a distance or a bearing (`isValidLatLon`).
final class NoFixPositionTests: XCTestCase {
    /// Cooke Hall, Buffalo (where the Mac simulators sit).
    let here = LatLon(lat: 42.9999829, lon: -78.7915133)

    func target(lat: Double, lon: Double) throws -> Target {
        let json = #"{"id":"rocket","label":"Rocket","lat":\#(lat),"lon":\#(lon),"age_ms":0,"source":"GPS"}"#
        return try JSONDecoder().decode(Target.self, from: Data(json.utf8))
    }

    func testValidityRule() {
        XCTAssertTrue(isValidLatLon(42.9999829, -78.7915133))
        XCTAssertTrue(isValidLatLon(-90, 180))
        XCTAssertTrue(isValidLatLon(0, 0.001), "near but not at null island")
        for (lat, lon) in [(0.0, 0.0), (-0.0, 0.0), (1e-9, -1e-9), (.nan, 10), (10, .nan),
                           (.infinity, 10), (10, -.infinity), (90.5, 10), (10, 180.5), (-91, 0)] {
            XCTAssertFalse(isValidLatLon(lat, lon), "\(lat), \(lon)")
            XCTAssertFalse(LatLon(lat: lat, lon: lon).isValid, "\(lat), \(lon)")
            XCTAssertNil(LatLon(lat: lat, lon: lon).valid, "\(lat), \(lon)")
        }
    }

    func testCoordinateTextSaysNoFix() {
        XCTAssertEqual(formatCoordinate(42.9999829, -78.7915133), "42.999983, -78.791513")
        XCTAssertEqual(formatCoordinate(nil, nil), "No fix")
        XCTAssertEqual(formatCoordinate(42.9, nil), "No fix")
        XCTAssertEqual(formatCoordinate(0, 0), "No fix")
        XCTAssertEqual(formatCoordinate(.nan, 1), "No fix")
        XCTAssertEqual(formatCoordinate(1, .infinity), "No fix")
    }

    func testNoDistanceOrBearingFromNullIsland() {
        let zero = LatLon(lat: 0, lon: 0)
        XCTAssertNil(distanceM(zero, here))
        XCTAssertNil(distanceM(here, zero))
        XCTAssertNil(initialBearingDeg(zero, here))
        XCTAssertNil(initialBearingDeg(here, zero))
    }

    func testTargetAtNullIslandHasNoPositionDistanceOrArrow() throws {
        let t = try target(lat: 0, lon: 0)
        XCTAssertNil(Compass.position(of: t, watch: here), "no marker")
        let d = Compass.display(t, settings: WatchSettings(), reading: CompassReading(position: here, trueHeading: 0),
                                receivedAtMs: 0, nowMs: 0)
        XCTAssertNil(d.distanceM)
        XCTAssertEqual(d.distanceText, "--")
        XCTAssertNil(d.bearingText)
        XCTAssertNil(d.bearingTrue)
        XCTAssertNil(d.arrowRotation)
        XCTAssertNil(d.nearText)
    }

    func testWatchAtNullIslandOrNoFixHasNoDistance() throws {
        let t = try target(lat: 43.01, lon: -78.79)
        for position in [nil, LatLon(lat: 0, lon: 0), LatLon(lat: .nan, lon: .nan)] {
            let d = Compass.display(t, settings: WatchSettings(), reading: CompassReading(position: position, trueHeading: 0),
                                    receivedAtMs: 0, nowMs: 0)
            XCTAssertNil(d.distanceM)
            XCTAssertEqual(d.distanceText, "--")
            XCTAssertNil(d.bearingText)
            XCTAssertNil(d.arrowRotation)
        }
        // A real watch fix gives a distance and bearing.
        let d = Compass.display(t, settings: WatchSettings(), reading: CompassReading(position: here, trueHeading: 0),
                                receivedAtMs: 0, nowMs: 0)
        XCTAssertNotNil(d.distanceM)
        XCTAssertNotNil(d.bearingText)
    }

    func testUserPositionIgnoresNullIslandFromWatchAndPhone() throws {
        let zeroFix = try JSONDecoder().decode(PhoneFix.self, from: Data(#"{"lat":0,"lon":0,"age_ms":0}"#.utf8))
        XCTAssertNil(Compass.userPosition(watch: nil, phoneFix: zeroFix, receivedAtMs: 0, nowMs: 0), "no user marker")
        XCTAssertNil(Compass.userPosition(watch: LatLon(lat: 0, lon: 0), phoneFix: nil, receivedAtMs: 0, nowMs: 0))
        XCTAssertNil(Compass.userPosition(watch: LatLon(lat: 0, lon: 0), phoneFix: zeroFix, receivedAtMs: 0, nowMs: 0))
        // An invalid watch fix falls back to a valid phone fix.
        let phone = PhoneFix(lat: here.lat, lon: here.lon)
        let got = Compass.userPosition(watch: LatLon(lat: 0, lon: 0), phoneFix: phone, receivedAtMs: 0, nowMs: 0)
        XCTAssertEqual(got?.position, here)
        XCTAssertEqual(got?.source, .phone)
    }

    func testDemoTargetNeedsAValidWatchFix() throws {
        let json = #"{"id":"demo","lat":0,"lon":0,"demo_offset":{"north_m":100,"east_m":0}}"#
        let t = try JSONDecoder().decode(Target.self, from: Data(json.utf8))
        XCTAssertNil(Compass.position(of: t, watch: LatLon(lat: 0, lon: 0)))
        XCTAssertNil(Compass.position(of: t, watch: nil))
        XCTAssertNotNil(Compass.position(of: t, watch: here))
    }

    func testSearchTrackDropsNullIsland() {
        // The recorder already refused 0,0; it now uses the shared rule.
        var r = SearchRecorder()
        r.wantsToShare = true
        let info = SearchInfo(active: true, sessionId: "rs-1", sharing: true, ackedSeq: 0)
        XCTAssertFalse(r.record(lat: 0, lon: 0, accuracyM: 5, tMs: 0, info: info))
        XCTAssertFalse(r.record(lat: .nan, lon: 1, accuracyM: 5, tMs: 0, info: info))
        XCTAssertTrue(r.record(lat: here.lat, lon: here.lon, accuracyM: 5, tMs: 0, info: info))
    }
}
