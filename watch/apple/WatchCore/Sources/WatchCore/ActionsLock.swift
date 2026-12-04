import Foundation

// The watch's Actions lock and the Actions tab's layout; same rules as the
// Wear OS core `ActionsLock.kt` (docs/watch-companion.md "Page actions").

/// The watch's Actions lock. Locked is the safe state and the state on every
/// launch: every action button but Abort is dimmed with a lock badge, and
/// `commandGate` refuses every press but Abort before anything is sent, on
/// any path. Abort bypasses the lock: a manual Abort is never delayed.
/// The user unlocks with a deliberate tap and the "Unlock actions?" prompt
/// (from the lock glyph or a locked button); it locks again by itself
/// `relockAfterMs` after the unlock, when the app goes to the background, or
/// with a tap on the glyph. Held in memory only: never stored, never synced,
/// so no restart, phone push or settings sync can unlock it. Times are
/// monotonic milliseconds (uptime), so a wall-clock change cannot keep it
/// unlocked.
public final class ActionsLock {
    /// Locks again by itself this long after the unlock.
    public static let relockAfterMs: Int64 = 60_000
    /// Where an earlier build stored its Actions on/off switch. Nothing reads
    /// it: the app deletes it at start so an old "on" is not left behind.
    public static let legacyStorageKey = "gs26_actions_enabled"

    private var unlockedAtMs: Int64?

    public init() {}

    /// Unlocked now: less than `relockAfterMs` since the unlock (a clock that
    /// went back locks).
    public func isUnlocked(nowMs: Int64) -> Bool {
        guard let at = unlockedAtMs else { return false }
        let age = nowMs - at
        return age >= 0 && age < Self.relockAfterMs
    }

    /// After the user confirmed "Unlock actions?".
    public func unlock(nowMs: Int64) {
        unlockedAtMs = nowMs
    }

    /// The glyph tapped while unlocked, the app went to the background, or
    /// the time ran out.
    public func lock() {
        unlockedAtMs = nil
    }

    /// Milliseconds until it locks by itself; nil while locked.
    public func relocksInMs(nowMs: Int64) -> Int64? {
        guard let at = unlockedAtMs, isUnlocked(nowMs: nowMs) else { return nil }
        return Self.relockAfterMs - (nowMs - at)
    }
}

/// The reason a locked button shows.
public let actionsLockedNote = "Actions locked"

/// The unlock prompt: title, one line, button.
public enum UnlockPrompt {
    public static let title = "Unlock actions?"
    public static let detail = "Locks again after 60 s or when the app leaves the screen."
    public static let button = "Unlock"
}

/// The last check before a command leaves the watch: nil lets it go,
/// otherwise the refusal to show. The watch sends commands only itself
/// (`POST /api/command` with its token); the phone relays none. Abort
/// passes whatever the lock: a manual Abort is never delayed.
public func commandGate(actionsUnlocked: Bool, abort: Bool) -> ActionResult? {
    actionsUnlocked || abort ? nil : ActionResult(.refused, "Not sent: actions are locked on this watch.")
}

// MARK: Grid

/// The grid of one Actions screen: `columns` x `rows` buttons.
public struct ActionGridShape: Equatable {
    public var columns: Int
    public var rows: Int

    public init(columns: Int, rows: Int) {
        self.columns = columns
        self.rows = rows
    }

    public var capacity: Int { columns * rows }

    /// 2 x 3, the most per screen.
    public static let sixUp = ActionGridShape(columns: 2, rows: 3)
    /// 2 x 2, for watches whose 2 x 3 rows are too short for two lines.
    public static let fourUp = ActionGridShape(columns: 2, rows: 2)
    /// The grids a watch may use, most buttons first. Always two columns:
    /// every Actions screen of one watch has the same grid
    /// (`ActionGridArea.shape`), so no screen mixes one- and two-column
    /// layouts.
    public static let ladder = [ActionGridShape.sixUp, ActionGridShape.fourUp]
}

/// The area the buttons of an Actions screen fill on one watch (below the
/// title row, down to just above the page dots), and the one grid every
/// Actions screen of that watch uses. Rule: the first grid of
/// `ActionGridShape.ladder` whose rows hold a name on `wrapLines` lines
/// (`wraps`), so names wrap at spaces instead of shrinking; a watch too
/// small for that gets the last grid with rows of at least one line. The
/// grid depends on the watch only, never on the names: a name that needs
/// more lines than its row holds, or a single word wider than its button,
/// shrinks slightly instead (`text(_:shape:locked:)`), and nothing is cut.
public struct ActionGridArea: Equatable {
    /// Lines a button must hold for the watch to get that grid.
    public static let wrapLines = 2

    /// The grid's width (beside the vertical page indicator: the narrower
    /// case, so the grid does not depend on the number of screens).
    public var width: Double
    public var height: Double

    public init(width: Double, height: Double) {
        self.width = width
        self.height = height
    }

    /// Every row of `shape` here, all screens full.
    public func rowHeight(_ shape: ActionGridShape) -> Double {
        let rows = Double(max(1, shape.rows))
        return (height - ActionTileMetrics.spacing * (rows - 1)) / rows
    }

    /// Width a name may take inside a button of `shape`.
    public func textWidth(_ shape: ActionGridShape) -> Double {
        let cols = Double(max(1, shape.columns))
        return max(0, (width - ActionTileMetrics.spacing * (cols - 1)) / cols - 2 * ActionTileMetrics.textInset)
    }

    /// Lines of a name each button of `shape` holds (all screens full).
    public func lines(_ shape: ActionGridShape) -> Int {
        ActionTileMetrics.lines(rowHeight: rowHeight(shape))
    }

    /// Rows of `shape` hold at least one line.
    public func usable(_ shape: ActionGridShape) -> Bool {
        rowHeight(shape) >= ActionTileMetrics.rowHeight - 1e-9
    }

    /// Rows of `shape` hold a name on `wrapLines` lines.
    public func wraps(_ shape: ActionGridShape) -> Bool {
        rowHeight(shape) >= ActionTileMetrics.rowHeight(lines: Self.wrapLines) - 1e-9
    }

    /// The grid of every Actions screen on this watch (see the type).
    public var shape: ActionGridShape {
        let ladder = ActionGridShape.ladder
        return ladder.first(where: { wraps($0) }) ?? ladder.last(where: { usable($0) }) ?? ladder[ladder.count - 1]
    }

    /// Every one of `labels` fits whole, at the fixed font size, in a button of `shape`.
    public func fits(_ labels: [String], _ shape: ActionGridShape) -> Bool {
        guard usable(shape) else { return false }
        let lines = self.lines(shape)
        let room = textWidth(shape)
        return labels.allSatisfy { label in
            ActionTileMetrics.wrappedLines(label, width: room).map { $0 <= lines } ?? false
        }
    }

    /// How `label` is drawn in a full screen's button of `shape`.
    public func text(_ label: String, shape: ActionGridShape, locked: Bool = false) -> ActionTileText {
        ActionTileText.tile(label, room: textWidth(shape), lines: lines(shape), locked: locked)
    }
}

/// How the buttons of one Actions screen lie in its area: the watch's grid
/// (two columns), every row the same height, the area split evenly between
/// the rows the screen uses (never below `ActionTileMetrics.rowHeight`). A
/// full screen has the grid's rows; a short last screen has fewer, taller
/// rows that still reach down to just above the page dots (the buttons
/// grow, no empty space under them). A screen with a single button (Abort
/// on the Safety screen) gets one full-width button as tall as a row of a
/// two-row grid, centred in the area: large, not the whole screen.
public struct ActionGridLayout: Equatable {
    public var columns: Int
    public var rows: Int
    public var rowHeight: Double
    /// From the top of the area to the first row.
    public var top: Double

    public init(columns: Int, rows: Int, rowHeight: Double, top: Double = 0) {
        self.columns = columns
        self.rows = rows
        self.rowHeight = rowHeight
        self.top = top
    }

    /// Lines of a name each button holds.
    public var lines: Int { ActionTileMetrics.lines(rowHeight: rowHeight) }

    public static func of(shape: ActionGridShape, count: Int, height: Double,
                          minRow: Double = ActionTileMetrics.rowHeight) -> ActionGridLayout {
        guard count > 0 else { return ActionGridLayout(columns: shape.columns, rows: 0, rowHeight: minRow) }
        if count == 1 {
            let row = max(minRow, (height - ActionTileMetrics.spacing) / 2)
            return ActionGridLayout(columns: 1, rows: 1, rowHeight: row, top: max(0, (height - row) / 2))
        }
        let columns = max(1, shape.columns)
        let rows = min(max(1, shape.rows), (count + columns - 1) / columns)
        let fill = (height - ActionTileMetrics.spacing * Double(rows - 1)) / Double(rows)
        return ActionGridLayout(columns: columns, rows: rows, rowHeight: max(minRow, fill))
    }

    /// The buttons' rectangles in an area starting at (`x`, `y`), `width`
    /// wide, in reading order.
    public func tiles(x: Double, y: Double, width: Double, count: Int) -> [LayoutRect] {
        let spacing = ActionTileMetrics.spacing
        let w = max(0, (width - spacing * Double(columns - 1)) / Double(columns))
        return (0..<min(count, columns * rows)).map { i in
            LayoutRect(x: x + Double(i % columns) * (w + spacing), y: y + top + Double(i / columns) * (rowHeight + spacing),
                       width: w, height: rowHeight)
        }
    }

    /// Width a name may take in one of these buttons, `width` the area's.
    public func textWidth(width: Double) -> Double {
        let cols = Double(max(1, columns))
        return max(0, (width - ActionTileMetrics.spacing * (cols - 1)) / cols - 2 * ActionTileMetrics.textInset)
    }
}

// MARK: System chrome

/// The Apple Watch's own chrome that page content keeps clear of (points).
/// Measured on the simulator: the time reaches about 41 pt down, the root
/// pager's page dots about 25 pt up. A vertical page `TabView`'s indicator
/// sits 13-19 pt in from the trailing edge.
///
/// The safe area SwiftUI reports inside a page of the root pager is not that
/// chrome: on the watchOS 26/27 simulators it is about 53 pt at the top and
/// 36 pt at the bottom of a 46 mm screen, 30 pt more than the time and the
/// dots take (and other releases report 31-35 / 16-19 pt). The Actions tab
/// therefore lays out from the screen's edges (`screenTop`,
/// `screenBottom`, inside `.ignoresSafeArea()`), never from the safe area:
/// sized from the reported insets its button area was 118 pt instead of
/// 155 pt on 46 mm, 2 x 3 rows held one line, and sections fell back to
/// one-column grids.
public enum AppleWatchChrome {
    /// Content top from the screen's top edge: below the time.
    public static let screenTop = 42.0
    /// Content bottom inset from the screen's bottom edge: above the root
    /// pager's page dots.
    public static let screenBottom = 26.0
    /// Content top on a page that reads the safe area (the map): below the
    /// time even where the inset is smaller.
    public static func top(safeInset: Double) -> Double { max(safeInset + 7, screenTop) }
    /// Content bottom inset on such a page: above the root pager's page dots.
    public static func bottom(safeInset: Double) -> Double { max(safeInset + 8, screenBottom) }
    /// Trailing inset of content beside a vertical page indicator, and the
    /// (smaller) leading inset that then keeps the buttons wide enough.
    public static let verticalDotsInset = 21.0
    public static let pagedLeadingInset = 6.0
    /// The vertical page indicator's band, from the trailing edge.
    public static let verticalDotsFrom = 13.0
    public static let verticalDotsTo = 20.0
    /// The time in the top-trailing corner: about this wide and this tall.
    public static let clockWidth = 50.0
    public static let clockHeight = 28.0
    /// The root pager's dots: about this wide, centred.
    public static let pageDotsWidth = 70.0
}

// MARK: Actions screen

/// Where everything on an Apple Watch Actions screen goes (points), to check
/// that nothing overlaps: the time, the title row (the lock glyph at its
/// start, the section title, the "n/m" counter at its end), the buttons,
/// the vertical page indicator and the root pager's dots. No toolbar: the
/// title row is the first row under the time and the buttons fill the rest
/// down to just above the page dots. The views use the same numbers:
/// `ActionTileMetrics.titleHeight`, `ActionTileMetrics.screenMargin`,
/// `AppleWatchChrome`, `area(screen:)` and `ActionGridLayout`; text uses
/// fixed point sizes, so no Dynamic Type size changes the layout.
public struct ActionsTabLayout {
    public var clock: LayoutRect
    public var lock: LayoutRect
    public var title: LayoutRect
    public var counter: LayoutRect?
    public var verticalDots: LayoutRect?
    public var pageDots: LayoutRect
    /// The buttons' area (under the title row, down to above the page dots).
    public var grid: LayoutRect
    public var tiles: [LayoutRect]
    /// Lines of a name each button holds.
    public var lines: Int

    /// Width of the "n/m" counter.
    public static let counterWidth = 30.0
    /// Between the lock glyph and the title.
    public static let lockGap = 4.0

    /// Every part by name.
    public var parts: [(name: String, rect: LayoutRect)] {
        var out: [(name: String, rect: LayoutRect)] = [
            (name: "time", rect: clock), (name: "lock", rect: lock), (name: "title", rect: title),
            (name: "page dots", rect: pageDots),
        ]
        if let counter { out.append((name: "counter", rect: counter)) }
        if let verticalDots { out.append((name: "vertical dots", rect: verticalDots)) }
        for (i, r) in tiles.enumerated() { out.append((name: "button \(i + 1)", rect: r)) }
        return out
    }

    /// Pairs of parts that overlap (none in a good layout).
    public var overlaps: [String] {
        let all = parts
        var out: [String] = []
        for i in all.indices {
            for j in all.indices where j > i && all[i].rect.intersects(all[j].rect) {
                out.append("\(all[i].name) / \(all[j].name)")
            }
        }
        return out
    }

    /// Top of the title row and bottom of the buttons' area on `screen`:
    /// under the time, above the page dots, from the screen's edges. The
    /// safe insets SwiftUI reports are not used (`AppleWatchChrome`), so
    /// this is the same whatever they are.
    public static func bounds(screen: CompassScreen) -> (top: Double, bottom: Double) {
        (AppleWatchChrome.screenTop, screen.height - AppleWatchChrome.screenBottom)
    }

    /// The buttons' area on `screen`, beside the vertical page indicator
    /// (the narrower case), which decides the watch's grid.
    public static func area(screen: CompassScreen) -> ActionGridArea {
        let (top, bottom) = bounds(screen: screen)
        let width = screen.width - AppleWatchChrome.pagedLeadingInset - AppleWatchChrome.verticalDotsInset
        return ActionGridArea(width: width, height: bottom - top - ActionTileMetrics.tabChromeHeight)
    }

    /// One screen with `count` buttons in a `shape` grid of `screens` on
    /// `screen`.
    public static func apple(screen: CompassScreen, count: Int, screens: Int,
                             shape: ActionGridShape = .sixUp) -> ActionsTabLayout {
        let m = ActionTileMetrics.self
        let (top, bottom) = bounds(screen: screen)
        let paged = screens > 1
        let leading = paged ? AppleWatchChrome.pagedLeadingInset : m.screenMargin
        let trailing = screen.width - (paged ? AppleWatchChrome.verticalDotsInset : m.screenMargin)
        // The time, top-trailing, above `top`.
        let clockY = max(0, top - AppleWatchChrome.clockHeight - 6)
        let clockX = screen.width - screen.sideInset(clockY, clockY + AppleWatchChrome.clockHeight) - 4
            - AppleWatchChrome.clockWidth
        let clock = LayoutRect(x: clockX, y: clockY, width: AppleWatchChrome.clockWidth, height: AppleWatchChrome.clockHeight)
        // The title row: the lock glyph, the title, the counter at its end.
        let lock = LayoutRect(x: leading, y: top, width: m.titleHeight, height: m.titleHeight)
        let counter = paged ? LayoutRect(x: trailing - counterWidth, y: top, width: counterWidth, height: m.titleHeight) : nil
        let titleStart = lock.maxX + lockGap
        let titleEnd = (counter?.x).map { $0 - 4 } ?? trailing
        let title = LayoutRect(x: titleStart, y: top, width: max(0, titleEnd - titleStart), height: m.titleHeight)
        // The buttons fill the rest, down to above the page dots.
        let gridTop = top + m.tabChromeHeight
        let area = LayoutRect(x: leading, y: gridTop, width: trailing - leading, height: bottom - gridTop)
        let grid = ActionGridLayout.of(shape: shape, count: count, height: area.height)
        let tiles = grid.tiles(x: leading, y: gridTop, width: area.width, count: count)
        let dotsX = screen.width - AppleWatchChrome.verticalDotsTo
        let dots = paged
            ? LayoutRect(x: dotsX, y: top, width: AppleWatchChrome.verticalDotsTo - AppleWatchChrome.verticalDotsFrom,
                         height: bottom - top)
            : nil
        let pageDots = LayoutRect(x: (screen.width - AppleWatchChrome.pageDotsWidth) / 2, y: bottom + 4,
                                  width: AppleWatchChrome.pageDotsWidth, height: max(0, screen.height - bottom - 8))
        return ActionsTabLayout(clock: clock, lock: lock, title: title, counter: counter, verticalDots: dots,
                                pageDots: pageDots, grid: area, tiles: tiles, lines: grid.lines)
    }
}
