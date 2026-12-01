import XCTest
@testable import WatchCore

final class PhoneWakeTests: XCTestCase {
    func testHeartbeatsNeverLaunchAPhoneAppNotHeardLive() {
        // isReachable alone (phone in range) must not launch the phone app.
        XCTAssertEqual(phoneDelivery(queueable: false, demand: false, reachable: true, heardLiveAgeMs: nil), .drop)
        XCTAssertEqual(phoneDelivery(queueable: false, demand: false, reachable: true,
                                     heardLiveAgeMs: phoneHeardLiveWindowMs + 1), .drop)
        // Tile reports wait for the phone app to run.
        XCTAssertEqual(phoneDelivery(queueable: true, demand: false, reachable: true, heardLiveAgeMs: 60_000), .queued)
    }

    func testDemandMayLaunchThePhoneApp() {
        XCTAssertEqual(phoneDelivery(queueable: true, demand: true, reachable: true, heardLiveAgeMs: nil), .live)
        XCTAssertEqual(phoneDelivery(queueable: false, demand: true, reachable: true, heardLiveAgeMs: nil), .live)
        XCTAssertEqual(phoneDelivery(queueable: true, demand: true, reachable: false, heardLiveAgeMs: nil), .queued)
        XCTAssertEqual(phoneDelivery(queueable: false, demand: true, reachable: false, heardLiveAgeMs: nil), .drop)
    }

    func testLiveWhileThePhoneAppIsHeard() {
        XCTAssertEqual(phoneDelivery(queueable: false, demand: false, reachable: true, heardLiveAgeMs: 0), .live)
        XCTAssertEqual(phoneDelivery(queueable: true, demand: false, reachable: true,
                                     heardLiveAgeMs: phoneHeardLiveWindowMs), .live)
        XCTAssertEqual(phoneDelivery(queueable: false, demand: false, reachable: false, heardLiveAgeMs: 0), .drop)
    }

    func testAClockStepBackIsNotHeard() {
        XCTAssertFalse(phoneAppRunning(heardLiveAgeMs: -5))
        XCTAssertTrue(phoneAppRunning(heardLiveAgeMs: 5))
        XCTAssertGreaterThan(phoneDemandHelloMinIntervalMs, phoneHeardLiveWindowMs)
    }
}
