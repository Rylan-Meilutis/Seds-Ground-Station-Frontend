import XCTest
@testable import WatchCore

/// The location mode switches on the fixes' speed (the Wear OS core's
/// LocationModeTest checks the same cases).
final class LocationModeTests: XCTestCase {
    typealias State = LocationMode.State

    private func run(_ visible: Bool, _ fixes: [(Int64, Double?)], from: State = State()) -> State {
        fixes.reduce(from) { LocationMode.next($0, visible: visible, speedMps: $1.1, nowMs: $1.0) }
    }

    func testOffWhileNoLocationViewIsOnScreen() {
        XCTAssertEqual(run(false, [(0, 3.0)]), State(mode: .off))
        XCTAssertEqual(LocationMode.next(State(mode: .moving, slowSinceMs: 5), visible: false, speedMps: 2, nowMs: 10),
                       State(mode: .off))
    }

    func testAVisibleViewStartsStillAndAWalkSwitchesToMoving() {
        XCTAssertEqual(run(true, [(0, nil)]), State(mode: .still))
        XCTAssertEqual(run(true, [(0, 0.0)]), State(mode: .still))
        XCTAssertEqual(run(true, [(0, 0.6)]), State(mode: .still), "between the thresholds stays still")
        XCTAssertEqual(run(true, [(0, 0.0), (1_000, 1.2)]), State(mode: .moving))
    }

    func testMovingDropsToStillOnlyAfterTwentySecondsSlow() {
        let moving = State(mode: .moving)
        XCTAssertEqual(run(true, [(0, 0.1), (10_000, 0.0), (19_999, 0.2)], from: moving), State(mode: .moving, slowSinceMs: 0))
        XCTAssertEqual(run(true, [(0, 0.1), (10_000, 0.0), (20_000, 0.2)], from: moving), State(mode: .still))
        XCTAssertEqual(run(true, [(0, 0.1), (15_000, 1.0), (30_000, 0.1)], from: moving), State(mode: .moving, slowSinceMs: 30_000))
        XCTAssertEqual(run(true, [(0, 0.1), (10_000, 0.6)], from: moving), State(mode: .moving))
    }

    func testAFixWithoutASpeedKeepsTheMode() {
        let s = State(mode: .moving, slowSinceMs: 4)
        XCTAssertEqual(LocationMode.next(s, visible: true, speedMps: nil, nowMs: 100_000), s)
        XCTAssertEqual(LocationMode.next(s, visible: true, speedMps: .nan, nowMs: 100_000), s)
        XCTAssertEqual(LocationMode.next(s, visible: true, speedMps: -1, nowMs: 100_000), s)
    }
}
