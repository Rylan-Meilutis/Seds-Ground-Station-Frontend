import Foundation
import XCTest
@testable import WatchCore

/// The watch dot and heading between samples against the `user_motion`
/// vectors (generated from the web map's static/ground_map/15_user_motion.js;
/// the Kotlin UserMotionVectorsTest checks the same ones).
final class UserMotionTests: XCTestCase {
    private func vectors() throws -> [String: Any] {
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent() // WatchCoreTests
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // WatchCore
        let url = packageDir.appendingPathComponent("../../test-vectors.json").standardizedFileURL
        let root = try JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any]
        return try XCTUnwrap(root?["user_motion"] as? [String: Any])
    }

    private func d(_ v: Any?) -> Double? { (v as? NSNumber)?.doubleValue }

    func testPosition() throws {
        for c in try XCTUnwrap(vectors()["position"] as? [[String: Any]]) {
            let name = c["name"] as? String ?? ""
            var motion = UserMotion()
            var added: [String] = []
            for f in c["fixes"] as? [[String: Any]] ?? [] {
                let fix = f["fix"] as? [String: Any] ?? [:]
                let sample = MotionFix(lat: d(fix["lat"]) ?? .nan, lon: d(fix["lon"]) ?? .nan,
                                       atMs: d(fix["atMs"]).map { Int64($0) }, accuracyM: d(fix["accuracyM"]),
                                       speedMps: d(fix["speedMps"]), courseDeg: d(fix["courseDeg"]))
                added.append(motion.add(sample, nowMs: Int64(d(f["now"]) ?? 0))?.rawValue ?? "nil")
            }
            XCTAssertEqual(added, c["added"] as? [String], name)
            for e in c["expect"] as? [[String: Any]] ?? [] {
                let t = Int64(d(e["t"]) ?? 0)
                let p = try XCTUnwrap(motion.position(at: t), name)
                XCTAssertEqual(p.lat, d(e["lat"]) ?? .nan, accuracy: 1e-9, "\(name) lat at \(t)")
                XCTAssertEqual(p.lon, d(e["lon"]) ?? .nan, accuracy: 1e-9, "\(name) lon at \(t)")
                XCTAssertEqual(p.moving, e["moving"] as? Bool, "\(name) moving at \(t)")
            }
        }
    }

    func testHeadingStepGoesTheShortWay() throws {
        for c in try XCTUnwrap(vectors()["heading_step"] as? [[String: Any]]) {
            let r = UserMotion.headingStep(d(c["from"]), toward: d(c["to"]) ?? .nan, dtMs: d(c["dt_ms"]) ?? 0)
            XCTAssertEqual(r.deg, d(c["deg"]) ?? .nan, accuracy: 1e-9, "\(String(describing: c["from"])) -> \(String(describing: c["to"]))")
            XCTAssertEqual(r.settled, c["settled"] as? Bool)
        }
    }

    func testHeadingSettlesWithoutOvershoot() throws {
        for c in try XCTUnwrap(vectors()["heading_settle"] as? [[String: Any]]) {
            let to = d(c["to"]) ?? .nan, frame = d(c["frame_ms"]) ?? 16
            var deg = d(c["from"]) ?? .nan
            let sign = UserMotion.turnDeg(deg, to).sign
            var ms = 0.0, settled = false
            while !settled && ms < 5000 {
                let s = UserMotion.headingStep(deg, toward: to, dtMs: frame)
                let left = UserMotion.turnDeg(s.deg, to)
                XCTAssertTrue(left == 0 || left.sign == sign, "no overshoot at \(ms) ms")
                deg = s.deg
                settled = s.settled
                ms += frame
            }
            XCTAssertEqual(ms, d(c["settled_ms"]) ?? .nan, accuracy: 0.5)
            XCTAssertLessThanOrEqual(ms, d(c["max_ms"]) ?? 0)
        }
    }
}
