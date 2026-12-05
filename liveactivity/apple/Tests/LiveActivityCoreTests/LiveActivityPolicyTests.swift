import XCTest
@testable import LiveActivityCore

final class LiveActivityPolicyTests: XCTestCase {
    func testPhaseCodesMatchRust() {
        // Rust native::RunPhase::from_code.
        XCTAssertEqual(LiveActivityPhase.idle.rawValue, 0)
        XCTAssertEqual(LiveActivityPhase.showing.rawValue, 1)
        XCTAssertEqual(LiveActivityPhase.waitingForForeground.rawValue, 2)
        XCTAssertEqual(LiveActivityPhase.failed.rawValue, 3)
        XCTAssertEqual(LiveActivityPhase.dismissedByUser.rawValue, 4)
        XCTAssertEqual(LiveActivityPhase.turnedOff.rawValue, 5)
    }

    func testOnlyLiveActivitiesTheAppIsNotEndingAreAdopted() {
        var tracker = LiveActivityTracker()
        XCTAssertTrue(tracker.adoptable(id: "a", state: .active))
        XCTAssertTrue(tracker.adoptable(id: "a", state: .stale))
        XCTAssertFalse(tracker.adoptable(id: "a", state: .ended))
        XCTAssertFalse(tracker.adoptable(id: "a", state: .dismissed))
        // Ended by the app (its end runs asynchronously, so ActivityKit may
        // still list it as active): never adopted again.
        _ = tracker.endAll(ids: ["a"])
        XCTAssertFalse(tracker.adoptable(id: "a", state: .active))
        XCTAssertTrue(tracker.adoptable(id: "b", state: .active))
    }

    func testABackgroundRefusalIsLoggedOnceAndClearsWhenShown() {
        var tracker = LiveActivityTracker()
        let first = tracker.requestFailed(.notForeground)
        XCTAssertNotNil(first)
        XCTAssertEqual(tracker.phase, .waitingForForeground)
        XCTAssertEqual(tracker.reason, "iOS starts a Live Activity only while the app is open")
        // Retried every second while in the background: no new log line.
        XCTAssertNil(tracker.requestFailed(.notForeground))
        XCTAssertNotNil(tracker.shown())
        XCTAssertEqual(tracker.phase, .showing)
        XCTAssertEqual(tracker.reason, "")
        XCTAssertNil(tracker.shown())
    }

    func testFailuresMapToPhases() {
        XCTAssertEqual(LiveActivityRequestFailure.turnedOff.phase, .turnedOff)
        XCTAssertEqual(LiveActivityRequestFailure.tooMany.phase, .failed)
        XCTAssertEqual(LiveActivityRequestFailure.other("unentitled").phase, .failed)
        XCTAssertEqual(LiveActivityRequestFailure.other("unentitled").reason, "unentitled")
    }

    func testUserDismissalHoldsTheStationUntilTheAppEndsIt() {
        var tracker = LiveActivityTracker()
        _ = tracker.shown()
        XCTAssertNotNil(tracker.stateChanged(id: "a", station: "Pad", from: .active, to: .dismissed))
        XCTAssertEqual(tracker.phase, .dismissedByUser)
        XCTAssertFalse(tracker.mayRequest(station: "Pad"))
        XCTAssertTrue(tracker.mayRequest(station: "Other"))
        // Operation over or another station: it may show again.
        _ = tracker.endAll(ids: [])
        XCTAssertTrue(tracker.mayRequest(station: "Pad"))
        XCTAssertEqual(tracker.phase, .idle)
    }

    func testIOSEndingItIsNotADismissal() {
        var tracker = LiveActivityTracker()
        _ = tracker.shown()
        // The 8-hour limit: ended first, removed later.
        XCTAssertNotNil(tracker.stateChanged(id: "a", station: "Pad", from: .active, to: .ended))
        XCTAssertNil(tracker.stateChanged(id: "a", station: "Pad", from: .ended, to: .dismissed))
        XCTAssertEqual(tracker.phase, .idle)
        XCTAssertEqual(tracker.reason, "ended by iOS")
        XCTAssertTrue(tracker.mayRequest(station: "Pad"))
    }

    func testTheAppsOwnEndIsNeverADismissal() {
        var tracker = LiveActivityTracker()
        _ = tracker.shown()
        tracker.retire(ids: ["old"])
        XCTAssertNil(tracker.stateChanged(id: "old", station: "Pad", from: .active, to: .dismissed))
        XCTAssertEqual(tracker.phase, .showing)
        XCTAssertTrue(tracker.mayRequest(station: "Pad"))
    }

    func testCopyCStringTerminatesAndCutsAtACharacterBoundary() {
        var buffer = [CChar](repeating: 1, count: 6)
        let written = buffer.withUnsafeMutableBufferPointer {
            liveActivityCopyCString("ab·cd", into: $0.baseAddress, capacity: $0.count)
        }
        // "ab" + "·" (2 bytes) + "c" = 5 bytes, NUL at 5.
        XCTAssertEqual(written, 5)
        XCTAssertEqual(buffer[5], 0)
        var small = [CChar](repeating: 1, count: 4)
        let cut = small.withUnsafeMutableBufferPointer {
            liveActivityCopyCString("ab·", into: $0.baseAddress, capacity: $0.count)
        }
        // "·" does not fit whole in 3 bytes: only "ab".
        XCTAssertEqual(cut, 2)
        XCTAssertEqual(small[2], 0)
        XCTAssertEqual(liveActivityCopyCString("x", into: nil, capacity: 8), 0)
    }
}
