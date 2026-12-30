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
        let noAccount = actionButton(abort: false, state: nil, fresh: true, token: true,
                                     unavailable: "Sign in on the phone", actionsUnlocked: false)
        XCTAssertFalse(noAccount.enabled)
        XCTAssertFalse(noAccount.locked)
        XCTAssertEqual(noAccount.note, "Sign in on the phone")
        // Abort is never disabled: pressable, and its press says why it was not sent.
        let abortNoAccount = actionButton(abort: true, state: nil, fresh: true, token: true,
                                          unavailable: "Sign in on the phone", actionsUnlocked: false)
        XCTAssertTrue(abortNoAccount.enabled)
        XCTAssertFalse(abortNoAccount.locked)
        XCTAssertEqual(abortNoAccount.notSent, "Sign in on the phone")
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

    func testALoneAbortIsLargeButNotTheWholeAreaAndShortScreensGrow() {
        // A lone button: full width, as tall as a row of a two-row grid, centred.
        let one = ActionGridLayout.of(shape: .sixUp, count: 1, height: 128)
        XCTAssertEqual(one, ActionGridLayout(columns: 1, rows: 1, rowHeight: 62, top: 33))
        let six = ActionGridLayout.of(shape: .sixUp, count: 6, height: 128)
        XCTAssertEqual(six.columns, 2)
        XCTAssertEqual(six.rows, 3)
        XCTAssertEqual(six.rowHeight, (128 - 2 * ActionTileMetrics.spacing) / 3, accuracy: 1e-9)
        // A short last screen keeps the two columns and has fewer, taller
        // rows that still fill the area: no empty space under the buttons.
        XCTAssertEqual(ActionGridLayout.of(shape: .sixUp, count: 2, height: 128),
                       ActionGridLayout(columns: 2, rows: 1, rowHeight: 128))
        XCTAssertEqual(ActionGridLayout.of(shape: .sixUp, count: 3, height: 128),
                       ActionGridLayout(columns: 2, rows: 2, rowHeight: 62))
        XCTAssertEqual(ActionGridLayout.of(shape: .sixUp, count: 4, height: 128).rows, 2)
        XCTAssertEqual(ActionGridLayout.of(shape: .sixUp, count: 5, height: 128), six)
        XCTAssertEqual(ActionGridLayout.of(shape: .fourUp, count: 3, height: 128).rowHeight, 62, accuracy: 1e-9)
        // Never below the one-line row.
        XCTAssertEqual(ActionGridLayout.of(shape: .sixUp, count: 6, height: 10).rowHeight, ActionTileMetrics.rowHeight)
        XCTAssertEqual(ActionGridLayout.of(shape: .sixUp, count: 0, height: 128).rows, 0)
        // Always two columns.
        XCTAssertEqual(ActionGridShape.ladder, [.sixUp, .fourUp])
        XCTAssertTrue(ActionGridShape.ladder.allSatisfy { $0.columns == 2 })
    }

    func testAnOddLastButtonSpansBothColumnsAtTheRowHeight() {
        let w = 180.0
        let sp = ActionTileMetrics.spacing
        let half = (w - sp) / 2
        // Even pages: full rows of two, equal halves.
        for count in [2, 4, 6] {
            let grid = ActionGridLayout.of(shape: .sixUp, count: count, height: 128)
            let cells = grid.rowCells(count: count)
            XCTAssertEqual(cells, stride(from: 0, to: count, by: 2).map { [$0, $0 + 1] }, "\(count)")
            for tile in grid.tiles(x: 0, y: 0, width: w, count: count) {
                XCTAssertEqual(tile.width, half, accuracy: 1e-9, "\(count)")
            }
        }
        // Odd pages: the last button alone in its row, full width, as tall as the others.
        XCTAssertEqual(ActionGridLayout.of(shape: .sixUp, count: 3, height: 128).rowCells(count: 3), [[0, 1], [2]])
        XCTAssertEqual(ActionGridLayout.of(shape: .sixUp, count: 5, height: 128).rowCells(count: 5), [[0, 1], [2, 3], [4]])
        XCTAssertEqual(ActionGridLayout.of(shape: .fourUp, count: 3, height: 128).rowCells(count: 3), [[0, 1], [2]])
        let odd: [(ActionGridShape, Int)] = [(.sixUp, 3), (.sixUp, 5), (.fourUp, 3)]
        for (shape, count) in odd {
            let grid = ActionGridLayout.of(shape: shape, count: count, height: 128)
            let tiles = grid.tiles(x: 4, y: 10, width: w, count: count)
            XCTAssertEqual(tiles.count, count)
            let last = tiles[count - 1]
            XCTAssertEqual(last.x, 4, accuracy: 1e-9)
            XCTAssertEqual(last.width, w, accuracy: 1e-9)
            XCTAssertEqual(last.height, tiles[0].height, accuracy: 1e-9)
            XCTAssertEqual(last.height, grid.rowHeight, accuracy: 1e-9)
            XCTAssertEqual(last.maxY, 10 + 128, accuracy: 1e-9)
            for tile in tiles.dropLast() { XCTAssertEqual(tile.width, half, accuracy: 1e-9) }
            for (a, b) in zip(tiles, tiles.dropFirst()) where a.y == b.y { XCTAssertEqual(b.x - a.maxX, sp, accuracy: 1e-9) }
            // Its name gets the full width's room.
            XCTAssertEqual(grid.textWidth(width: w, perRow: 1), w - 2 * ActionTileMetrics.textInset, accuracy: 1e-9)
            XCTAssertEqual(grid.textWidth(width: w), half - 2 * ActionTileMetrics.textInset, accuracy: 1e-9)
        }
        // A lone button (its own one-column layout) and none.
        let one = ActionGridLayout.of(shape: .sixUp, count: 1, height: 128)
        XCTAssertEqual(one.rowCells(count: 1), [[0]])
        XCTAssertEqual(one.tiles(x: 0, y: 0, width: w, count: 1).first?.width ?? 0, w, accuracy: 1e-9)
        XCTAssertEqual(ActionGridLayout.of(shape: .sixUp, count: 0, height: 128).rowCells(count: 0), [])
        // Never more than the grid holds.
        XCTAssertEqual(ActionGridLayout.of(shape: .fourUp, count: 4, height: 128).rowCells(count: 7), [[0, 1], [2, 3]])
    }

    /// Apple Watch screens (points) and safe insets SwiftUI has reported:
    /// the `compass_layout` sizes (41, 45, 46, 49 mm) plus 42 mm (Series 10)
    /// and the 40 / 44 mm watches that run watchOS 10. The last row is the
    /// 46 mm simulator of the 514c3e9 check, whose root pager reported
    /// 53 / 36 pt: the Actions tab must not depend on them.
    static let screens: [(name: String, width: Double, height: Double, safeTop: Double, safeBottom: Double)] = [
        ("40 mm", 162, 197, 28, 14),
        ("41 mm", 176, 215, 31, 16),
        ("42 mm", 187, 223, 32, 17),
        ("44 mm", 184, 224, 31, 17),
        ("45 mm", 198, 242, 34, 18),
        ("46 mm", 208, 248, 35, 18),
        ("49 mm", 205, 251, 35, 19),
        ("46 mm sim", 208, 248, 53, 36),
    ]

    /// The grid each watch gets: 2 x 3 where its rows hold two lines of a
    /// name, else 2 x 2; the same on every screen. Since the header moved
    /// beside the time, 41-44 mm have room for 2 x 3 too.
    static let expectedGrid: [String: ActionGridShape] = [
        "40 mm": .fourUp, "41 mm": .sixUp, "42 mm": .sixUp, "44 mm": .sixUp,
        "45 mm": .sixUp, "46 mm": .sixUp, "49 mm": .sixUp, "46 mm sim": .sixUp,
    ]

    /// The 514c3e9 check on the 46 mm simulator: the area came from the
    /// reported safe area (53 / 36 pt), 118 pt tall, so 2 x 3 rows held one
    /// line and the flight computer fell back to 1 x 3. From the screen's
    /// edges the area is 180 pt (155 pt while the header had a row of its
    /// own), the same whatever the insets, and 2 x 3 rows hold two lines.
    func testTheActionsAreaComesFromTheScreenNotTheSafeArea() {
        let sim = CompassScreen(width: 208, height: 248, round: false, safeTop: 53, safeBottom: 36)
        let plain = CompassScreen(width: 208, height: 248, round: false, safeTop: 35, safeBottom: 18)
        let none = CompassScreen(width: 208, height: 248, round: false, safeTop: 0, safeBottom: 0)
        let area = ActionsTabLayout.area(screen: sim)
        XCTAssertEqual(area, ActionsTabLayout.area(screen: plain))
        XCTAssertEqual(area, ActionsTabLayout.area(screen: none))
        XCTAssertEqual(area.height, 248 - AppleWatchChrome.screenTop - AppleWatchChrome.screenBottom, accuracy: 1e-9)
        XCTAssertEqual(area.height, 180, accuracy: 1e-9)
        XCTAssertEqual(area.width, 208 - 2 * ActionTileMetrics.screenMargin, accuracy: 1e-9)
        XCTAssertEqual(area.shape, .sixUp)
        XCTAssertEqual(area.lines(.sixUp), 2)
        // What the old rule made of the reported insets: one line per 2 x 3 row.
        let old = ActionGridArea(width: area.width, height: 248 - (53 + 7) - (36 + 8) - 25)
        XCTAssertEqual(old.height, 119, accuracy: 1e-9)
        XCTAssertEqual(old.lines(.sixUp), 1)
        XCTAssertFalse(old.wraps(.sixUp))
    }

    /// The lock glyph, the title, the buttons, the time and the page dots
    /// never overlap, on every watch, in either grid, with one button to a
    /// full screen, on a lone screen or with several. The header (lock glyph
    /// and title) sits in the strip left of the time, inside the screen's
    /// rounded corner, and takes no row; the buttons run the full width from
    /// under the time down to just above the page dots (a short screen
    /// too); one page indicator (the system's vertical dots, no "n/m"
    /// counter); a lone Abort is large but not the whole area. Text has
    /// fixed point sizes, so this holds at every Dynamic Type size.
    func testActionsScreenHasNoOverlapOnAnyWatch() {
        for s in Self.screens {
            let screen = CompassScreen(width: s.width, height: s.height, round: false, safeTop: s.safeTop,
                                       safeBottom: s.safeBottom)
            let top = AppleWatchChrome.screenTop
            let bottom = s.height - AppleWatchChrome.screenBottom
            let area = ActionsTabLayout.area(screen: screen)
            XCTAssertEqual(area.shape, Self.expectedGrid[s.name], s.name)
            XCTAssertTrue(area.wraps(area.shape), s.name)
            for shape in ActionGridShape.ladder where area.usable(shape) {
                for count in 1...shape.capacity {
                    for screens in [1, 9] {
                        let layout = ActionsTabLayout.apple(screen: screen, count: count, screens: screens, shape: shape)
                        let at = "\(s.name), \(shape.columns)x\(shape.rows), \(count) buttons, \(screens) screens"
                        XCTAssertEqual(layout.overlaps, [], at)
                        XCTAssertEqual(layout.tiles.count, count, at)
                        for part in layout.parts where part.name != "time" {
                            XCTAssertTrue(screen.contains(part.rect), "\(part.name) on \(at)")
                        }
                        // The header: the lock glyph, then the title, in the
                        // strip above the buttons, left of the time.
                        XCTAssertEqual(layout.lock.y, layout.title.y, at)
                        XCTAssertEqual(layout.lock.height, layout.title.height, at)
                        XCTAssertLessThanOrEqual(layout.lock.maxX, layout.title.x, at)
                        XCTAssertEqual(layout.lock.x, layout.header.x, accuracy: 1e-9, at)
                        XCTAssertEqual(layout.title.maxX, layout.header.maxX, accuracy: 1e-9, at)
                        XCTAssertGreaterThanOrEqual(layout.header.y, 0, at)
                        XCTAssertLessThanOrEqual(layout.header.maxY, top, "\(at): header inside the clock strip")
                        XCTAssertLessThanOrEqual(layout.header.maxX, layout.clock.x - ActionsTabLayout.clockGap + 1e-9,
                                                 "\(at): header left of the time")
                        XCTAssertFalse(layout.header.intersects(layout.clock), at)
                        XCTAssertTrue(screen.contains(layout.header), "\(at): header inside the rounded corner")
                        XCTAssertGreaterThan(layout.title.width, 50, at)
                        // The buttons' area: from under the time to just above
                        // the page dots, the full width.
                        XCTAssertEqual(layout.grid.y, top, accuracy: 1e-9, at)
                        XCTAssertEqual(layout.grid.maxY, bottom, accuracy: 1e-9, at)
                        XCTAssertEqual(layout.grid.x, ActionTileMetrics.screenMargin, accuracy: 1e-9, at)
                        XCTAssertEqual(layout.grid.maxX, s.width - ActionTileMetrics.screenMargin, accuracy: 1e-9, at)
                        XCTAssertEqual(layout.grid.width, area.width, accuracy: 1e-9, at)
                        // One page indicator: the system's dots, no counter.
                        XCTAssertFalse(layout.parts.contains { $0.name.contains("counter") }, at)
                        XCTAssertEqual(layout.verticalDots != nil, screens > 1, at)
                        XCTAssertEqual(layout.pageDots.y - layout.grid.maxY, 4, accuracy: 1e-9, at)
                        for tile in layout.tiles {
                            XCTAssertGreaterThanOrEqual(tile.height, ActionTileMetrics.rowHeight - 1e-9, at)
                            XCTAssertGreaterThanOrEqual(tile.y, layout.grid.y - 1e-9, at)
                            XCTAssertLessThanOrEqual(tile.maxY, layout.grid.maxY + 1e-9, at)
                        }
                        if count > 1 {
                            // Full or short, the buttons fill the area to its
                            // bottom (a short screen's rows grow) in two columns.
                            XCTAssertEqual(layout.tiles.last?.maxY ?? 0, layout.grid.maxY, accuracy: 1e-9, at)
                            XCTAssertEqual(layout.tiles[0].width, layout.tiles[1].width, accuracy: 1e-9, at)
                            XCTAssertLessThan(layout.tiles[0].width, layout.grid.width / 2, at)
                        }
                        if count > 1 && count % 2 == 1 {
                            // An odd last button: both columns, the same row height.
                            let last = layout.tiles[count - 1]
                            XCTAssertEqual(last.x, layout.grid.x, accuracy: 1e-9, at)
                            XCTAssertEqual(last.width, layout.grid.width, accuracy: 1e-9, at)
                            XCTAssertEqual(last.height, layout.tiles[0].height, accuracy: 1e-9, at)
                        }
                        if count == 1 {
                            // A lone Abort: full width, as tall as a row of a
                            // two-row grid (half the area less the gap), centred.
                            let abort = layout.tiles[0]
                            XCTAssertEqual(abort.width, layout.grid.width, accuracy: 1e-9, at)
                            XCTAssertEqual(abort.height, (layout.grid.height - ActionTileMetrics.spacing) / 2,
                                           accuracy: 1e-9, at)
                            XCTAssertEqual(abort.midY, layout.grid.midY, accuracy: 1e-9, at)
                            XCTAssertLessThan(abort.height, layout.grid.height * 0.6, at)
                            XCTAssertGreaterThanOrEqual(abort.height, area.rowHeight(.sixUp) - 1e-9, at)
                        }
                    }
                }
            }
            // A lone Abort is large (taller than any 2 x 3 button, at least 50 pt).
            let abort = ActionsTabLayout.apple(screen: screen, count: 1, screens: 9).tiles[0]
            XCTAssertGreaterThanOrEqual(abort.height, 50, s.name)
        }
    }

    /// The map page's text stays below the time and above the page dots, and
    /// on 41-49 mm the name, the distance and the one status line all fit.
    func testMapTextClearsTheClockAndThePageDots() {
        // The map page reads the safe area as other releases report it.
        for s in Self.screens where s.name != "46 mm sim" {
            let top = AppleWatchChrome.top(safeInset: s.safeTop)
            let bottom = AppleWatchChrome.bottom(safeInset: s.safeBottom)
            // What the page read before: zero insets inside `.ignoresSafeArea()`.
            XCTAssertGreaterThanOrEqual(AppleWatchChrome.top(safeInset: 0), 41)
            XCTAssertGreaterThanOrEqual(AppleWatchChrome.bottom(safeInset: 0), 25)
            let screen = CompassScreen(width: s.width, height: s.height, round: false, safeTop: top, safeBottom: bottom)
            let wanted = CompassLayout.mapLines(banner: true, distanceKnown: true, hint: true, status: true)
            let layout = CompassLayout.fitted(screen: screen, wanted: wanted)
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

    /// The map page: the crown zooms (with or without cached tiles), no
    /// scroll bar or crown indicator is shown, and paging off it stays on
    /// the 20 pt edge strips and the page dots.
    func testTheMapPageCrownZoomsWithNoScrollIndicator() {
        XCTAssertTrue(MapCrown.zoomsMap(page: .compass))
        XCTAssertFalse(MapCrown.showsScrollIndicator(page: .compass))
        for kind: PageKind in [.items, .cycle, .voice, .dashboard, .actions, .unknown("later")] {
            XCTAssertFalse(MapCrown.zoomsMap(page: kind), "\(kind)")
            XCTAssertTrue(MapCrown.showsScrollIndicator(page: kind), "\(kind)")
        }
        XCTAssertEqual(MapDrag.pageEdge, 20)
        XCTAssertEqual(MapDrag.route(startX: 5, width: 198, dx: 40, dy: 0), .page(-1))
        XCTAssertEqual(MapDrag.route(startX: 190, width: 198, dx: -40, dy: 0), .page(1))
        XCTAssertEqual(MapDrag.route(startX: 99, width: 198, dx: 40, dy: 0), .map)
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
        // With the distance known the subtitle is asked for; `fitted` keeps
        // it only where the distance line found no room.
        XCTAssertEqual(CompassLayout.mapLines(banner: false, distanceKnown: true, hint: false, status: false),
                       [.title, .subtitle, .distance, .bearing])
        XCTAssertEqual(CompassLayout.mapLines(banner: false, distanceKnown: true, hint: false, status: true),
                       [.title, .subtitle, .distance, .status])
    }
}
