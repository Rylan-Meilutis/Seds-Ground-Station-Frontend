import Foundation
import XCTest
@testable import WatchCore

/// The watch's Actions lock, the Actions screen layout and the map page's
/// text against the system chrome (same cases as ActionsLockTest.kt and
/// CompassLayoutVectorsTest.kt on Wear OS).
final class ActionsLockTests: XCTestCase {
    func testStartsLockedAndRelocksAfterSixtySeconds() {
        let lock = ActionsLock()
        // Every launch: locked, nothing but Abort can be sent.
        XCTAssertFalse(lock.isUnlocked(nowMs: 0))
        XCTAssertNil(lock.relocksInMs(nowMs: 0))
        XCTAssertEqual(commandGate(actionsUnlocked: lock.isUnlocked(nowMs: 0), abort: false)?.outcome, .refused)
        XCTAssertNil(commandGate(actionsUnlocked: lock.isUnlocked(nowMs: 0), abort: true))
        lock.unlock(nowMs: 1_000)
        XCTAssertTrue(lock.isUnlocked(nowMs: 1_000))
        XCTAssertNil(commandGate(actionsUnlocked: lock.isUnlocked(nowMs: 1_000), abort: false))
        XCTAssertNil(commandGate(actionsUnlocked: lock.isUnlocked(nowMs: 1_000), abort: true))
        XCTAssertEqual(lock.relocksInMs(nowMs: 1_000), 60_000)
        XCTAssertTrue(lock.isUnlocked(nowMs: 60_999))
        // 60 s after the unlock it is locked again by itself.
        XCTAssertFalse(lock.isUnlocked(nowMs: 61_000))
        XCTAssertNil(lock.relocksInMs(nowMs: 61_000))
        // A clock that went backwards locks rather than extends.
        lock.unlock(nowMs: 5_000)
        XCTAssertFalse(lock.isUnlocked(nowMs: 4_999))
    }

    func testLeavingTheScreenOrTheGlyphLocksAtOnce() {
        let lock = ActionsLock()
        lock.unlock(nowMs: 0)
        lock.lock()
        XCTAssertFalse(lock.isUnlocked(nowMs: 1))
        XCTAssertEqual(commandGate(actionsUnlocked: false, abort: false)?.outcome, .refused)
        XCTAssertNil(commandGate(actionsUnlocked: false, abort: true))
        XCTAssertEqual(UnlockPrompt.title, "Unlock actions?")
    }

    func testLockedButtonsShowTheLockAndAbortBypassesIt() {
        // Locked: every button but Abort is disabled with the lock badge, whatever the link says.
        let b = actionButton(abort: false, state: ActionState(enabled: true), fresh: true, token: true,
                             actionsUnlocked: false)
        XCTAssertFalse(b.enabled)
        XCTAssertTrue(b.locked)
        XCTAssertEqual(b.note, actionsLockedNote)
        // Abort bypasses the lock: never dimmed, badged or asking to unlock,
        // even with the policy against it and stale data; Confirm live at once.
        let lockedAbort = actionButton(abort: true, state: ActionState(enabled: false, reason: "Fill in progress."),
                                       fresh: false, token: true, actionsUnlocked: false)
        XCTAssertTrue(lockedAbort.enabled)
        XCTAssertFalse(lockedAbort.locked)
        XCTAssertNotEqual(lockedAbort.note, actionsLockedNote)
        XCTAssertEqual(lockedAbort.confirm, .tap)
        for abort in [true, false] {
            // Unlocked: exactly the rules without the lock.
            let open = actionButton(abort: abort, state: ActionState(enabled: true), fresh: true, token: true,
                                    actionsUnlocked: true)
            XCTAssertTrue(open.enabled)
            XCTAssertFalse(open.locked)
        }
        // Abort, unlocked: never disabled by the policy or stale data; Confirm live at once.
        let abort = actionButton(abort: true, state: ActionState(enabled: false, reason: "Fill in progress."),
                                 fresh: false, token: true)
        XCTAssertTrue(abort.enabled)
        XCTAssertEqual(abort.confirm, .tap)
        XCTAssertEqual(confirmArmDelayMs(abort: true), 0)
        // Disabled for another reason: that reason, no lock badge (unlocking would not help).
        let noAccount = actionButton(abort: true, state: nil, fresh: true, token: true,
                                     unavailable: "Sign in on the phone", actionsUnlocked: false)
        XCTAssertFalse(noAccount.enabled)
        XCTAssertFalse(noAccount.locked)
        XCTAssertEqual(noAccount.note, "Sign in on the phone")
    }

    func testTheLockIsNeverStoredOrSynced() throws {
        // A phone push naming the old switch's key changes nothing, and the
        // settings document never carries it.
        let json = #"{"v":1,"settings":{"version":4,"gs26_actions_enabled":true,"hidden_actions":[]},"pages":[]}"#
        _ = try XCTUnwrap(Snapshot.parse(json))
        XCTAssertFalse(ActionsLock().isUnlocked(nowMs: 1_000))
        XCTAssertFalse(String(decoding: try JSONEncoder().encode(WatchSettings()), as: UTF8.self)
            .contains(ActionsLock.legacyStorageKey))
        // No watch message can carry a command at all.
        let messages: [WatchMessage] = [.hello(app: nil, direct: true), .activity(foreground: true, page: "actions", app: nil),
                                        .settings(WatchSettings()), .tiles(set: nil, have: []), .searchShare(true)]
        for m in messages {
            let text = m.json() ?? ""
            XCTAssertFalse(text.contains("\"cmd\""), text)
            XCTAssertFalse(text.contains("command"), text)
        }
    }

    func testALoneAbortFillsTheAreaAndSixFitInRows() {
        let one = ActionGridLayout.of(count: 1, height: 128)
        XCTAssertEqual(one, ActionGridLayout(columns: 1, rows: 1, rowHeight: 128))
        let six = ActionGridLayout.of(count: 6, height: 128)
        XCTAssertEqual(six.columns, 2)
        XCTAssertEqual(six.rows, 3)
        XCTAssertEqual(six.rowHeight, (128 - 2 * ActionTileMetrics.spacing) / 3, accuracy: 1e-9)
        // Never below the one-line row, never more than three rows.
        XCTAssertEqual(ActionGridLayout.of(count: 6, height: 10).rowHeight, ActionTileMetrics.rowHeight)
        XCTAssertEqual(ActionGridLayout.of(count: 9, height: 128).rows, 3)
        XCTAssertEqual(ActionGridLayout.of(count: 0, height: 128).rows, 0)
    }

    /// Apple Watch screens (points) and the safe insets SwiftUI reports:
    /// the `compass_layout` sizes (41, 45, 46, 49 mm) plus 42 mm (Series 10)
    /// and the 40 / 44 mm watches that run watchOS 10.
    static let screens: [(name: String, width: Double, height: Double, safeTop: Double, safeBottom: Double)] = [
        ("40 mm", 162, 197, 28, 14),
        ("41 mm", 176, 215, 31, 16),
        ("42 mm", 187, 223, 32, 17),
        ("44 mm", 184, 224, 31, 17),
        ("45 mm", 198, 242, 34, 18),
        ("46 mm", 208, 248, 35, 18),
        ("49 mm", 205, 251, 35, 19),
    ]

    /// The lock glyph, the title, the counter, the buttons, the time and
    /// both page indicators never overlap, on every watch, with one to six
    /// buttons, on a lone screen or beside the vertical page indicator. Text
    /// has fixed point sizes, so this holds at every Dynamic Type size.
    func testActionsScreenHasNoOverlapOnAnyWatch() {
        for s in Self.screens {
            let screen = CompassScreen(width: s.width, height: s.height, round: false, safeTop: s.safeTop,
                                       safeBottom: s.safeBottom)
            for count in 1...actionsPerGridPage {
                for screens in [1, 9] {
                    let layout = ActionsTabLayout.apple(screen: screen, count: count, screens: screens)
                    let at = "\(s.name), \(count) buttons, \(screens) screens"
                    XCTAssertEqual(layout.overlaps, [], at)
                    XCTAssertEqual(layout.tiles.count, count, at)
                    for part in layout.parts where part.name != "time" {
                        XCTAssertTrue(screen.contains(part.rect), "\(part.name) on \(at)")
                    }
                    for tile in layout.tiles {
                        XCTAssertGreaterThanOrEqual(tile.height, ActionTileMetrics.rowHeight, at)
                        XCTAssertGreaterThanOrEqual(tile.y, AppleWatchChrome.top(safeInset: s.safeTop), at)
                    }
                    XCTAssertGreaterThan(layout.title.width, 40, at)
                }
            }
            // A lone Abort fills the content area.
            let abort = ActionsTabLayout.apple(screen: screen, count: 1, screens: 1).tiles[0]
            XCTAssertGreaterThan(abort.height, 100, s.name)
        }
    }

    /// The map page's text stays below the time and above the page dots, and
    /// on 41-49 mm the name, the distance and the one status line all fit.
    func testMapTextClearsTheClockAndThePageDots() {
        for s in Self.screens {
            let top = AppleWatchChrome.top(safeInset: s.safeTop)
            let bottom = AppleWatchChrome.bottom(safeInset: s.safeBottom)
            // What the page read before: zero insets inside `.ignoresSafeArea()`.
            XCTAssertGreaterThanOrEqual(AppleWatchChrome.top(safeInset: 0), 41)
            XCTAssertGreaterThanOrEqual(AppleWatchChrome.bottom(safeInset: 0), 25)
            let screen = CompassScreen(width: s.width, height: s.height, round: false, safeTop: top, safeBottom: bottom)
            let wanted = CompassLayout.mapLines(banner: true, distanceKnown: true, hint: true, status: true)
            let layout = CompassLayout.make(screen: screen, wanted: wanted)
            for (line, rect) in layout.lines {
                XCTAssertGreaterThanOrEqual(rect.y, top, "\(line) on \(s.name)")
                XCTAssertLessThanOrEqual(rect.maxY, s.height - bottom + 1e-9, "\(line) on \(s.name)")
                XCTAssertTrue(screen.contains(rect), "\(line) on \(s.name)")
                XCTAssertFalse(rect.intersects(layout.controlZone), "\(line) on \(s.name)")
            }
            for (i, a) in layout.lines.enumerated() {
                for b in layout.lines[(i + 1)...] {
                    XCTAssertFalse(a.rect.intersects(b.rect), "\(a.line) / \(b.line) on \(s.name)")
                }
            }
            if s.name != "40 mm" {
                XCTAssertEqual(layout.dropped, [], s.name)
            }
        }
    }

    func testTheMapShowsOneShortStatusLineAtMost() {
        let statusLines: [CompassLine] = [.hint, .status, .bearing]
        for banner in [true, false] {
            for known in [true, false] {
                for hint in [true, false] {
                    for status in [true, false] {
                        let lines = CompassLayout.mapLines(banner: banner, distanceKnown: known, hint: hint, status: status)
                        XCTAssertLessThanOrEqual(lines.filter { statusLines.contains($0) }.count, 1)
                        XCTAssertTrue(lines.contains(.title))
                        XCTAssertEqual(lines.contains(.banner), banner)
                        XCTAssertEqual(lines.contains(.distance), known)
                    }
                }
            }
        }
        // Waiting for GPS: the hint, no "--" distance and no bearing.
        XCTAssertEqual(CompassLayout.mapLines(banner: false, distanceKnown: false, hint: true, status: true), [.title, .hint])
        XCTAssertEqual(CompassLayout.mapLines(banner: false, distanceKnown: true, hint: false, status: false),
                       [.title, .distance, .bearing])
        XCTAssertEqual(CompassLayout.mapLines(banner: false, distanceKnown: true, hint: false, status: true),
                       [.title, .distance, .status])
    }
}
