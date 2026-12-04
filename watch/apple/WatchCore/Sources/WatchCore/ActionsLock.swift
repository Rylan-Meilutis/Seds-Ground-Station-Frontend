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

/// How the buttons of one Actions screen fill the content area: a lone
/// action (Abort on the Safety screen) takes the whole area; otherwise two
/// columns and as many rows as needed (at most three), every row the same
/// height, sized to the area and never below `ActionTileMetrics.rowHeight`.
public struct ActionGridLayout: Equatable {
    public var columns: Int
    public var rows: Int
    public var rowHeight: Double

    public init(columns: Int, rows: Int, rowHeight: Double) {
        self.columns = columns
        self.rows = rows
        self.rowHeight = rowHeight
    }

    public static func of(count: Int, height: Double, minRow: Double = ActionTileMetrics.rowHeight) -> ActionGridLayout {
        let maxRows = actionsPerGridPage / ActionTileMetrics.columns
        guard count > 0 else { return ActionGridLayout(columns: ActionTileMetrics.columns, rows: 0, rowHeight: minRow) }
        let columns = count == 1 ? 1 : ActionTileMetrics.columns
        let rows = min((count + columns - 1) / columns, maxRows)
        let fill = (height - ActionTileMetrics.spacing * Double(rows - 1)) / Double(rows)
        return ActionGridLayout(columns: columns, rows: rows, rowHeight: max(minRow, fill))
    }

    /// The buttons' rectangles in an area starting at (`x`, `y`), `width`
    /// wide, in reading order.
    public func tiles(x: Double, y: Double, width: Double, count: Int) -> [LayoutRect] {
        let spacing = ActionTileMetrics.spacing
        let w = max(0, (width - spacing * Double(columns - 1)) / Double(columns))
        return (0..<min(count, columns * rows)).map { i in
            LayoutRect(x: x + Double(i % columns) * (w + spacing), y: y + Double(i / columns) * (rowHeight + spacing),
                       width: w, height: rowHeight)
        }
    }
}

// MARK: System chrome

/// The Apple Watch's own chrome that page content keeps clear of (points).
/// Measured on the simulator: the time reaches about 41 pt down, the root
/// pager's page dots about 25 pt up, a little more than the safe area
/// SwiftUI reports (31-35 pt top, 16-19 pt bottom on 41-49 mm). A vertical
/// page `TabView`'s indicator sits 13-19 pt in from the trailing edge.
public enum AppleWatchChrome {
    /// Content top: below the time (and the toolbar row it shares).
    public static func top(safeInset: Double) -> Double { max(safeInset + 7, 42) }
    /// Content bottom inset: above the root pager's page dots.
    public static func bottom(safeInset: Double) -> Double { max(safeInset + 8, 26) }
    /// Trailing inset of content beside a vertical page indicator, and the
    /// (smaller) leading inset that then keeps the buttons wide enough.
    public static let verticalDotsInset = 21.0
    public static let pagedLeadingInset = 6.0
    /// The vertical page indicator's band, from the trailing edge.
    public static let verticalDotsFrom = 13.0
    public static let verticalDotsTo = 20.0
    /// The time in the top-trailing corner, and the top-leading toolbar glyph.
    public static let clockWidth = 50.0
    public static let glyphSize = 28.0
    /// The root pager's dots: about this wide, centred.
    public static let pageDotsWidth = 70.0
}

// MARK: Actions screen

/// Where everything on an Apple Watch Actions screen goes (points), to check
/// that nothing overlaps: the time, the lock glyph (top-leading toolbar),
/// the section title and its "n/m" counter, the buttons, the vertical page
/// indicator and the root pager's dots. The views use the same numbers:
/// `ActionTileMetrics.titleHeight`, `ActionTileMetrics.screenMargin`,
/// `AppleWatchChrome` and `ActionGridLayout`; text uses fixed point sizes,
/// so no Dynamic Type size changes the layout.
public struct ActionsTabLayout {
    public var clock: LayoutRect
    public var lock: LayoutRect
    public var title: LayoutRect
    public var counter: LayoutRect?
    public var verticalDots: LayoutRect?
    public var pageDots: LayoutRect
    public var tiles: [LayoutRect]

    /// Width of the "n/m" counter.
    public static let counterWidth = 30.0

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

    /// One screen with `count` buttons of `screens` on `screen` (its safe
    /// insets as SwiftUI reports them).
    public static func apple(screen: CompassScreen, count: Int, screens: Int) -> ActionsTabLayout {
        let m = ActionTileMetrics.self
        let top = AppleWatchChrome.top(safeInset: screen.safeTop)
        let bottom = screen.height - AppleWatchChrome.bottom(safeInset: screen.safeBottom)
        let paged = screens > 1
        let leading = paged ? AppleWatchChrome.pagedLeadingInset : m.screenMargin
        let trailing = screen.width - (paged ? AppleWatchChrome.verticalDotsInset : m.screenMargin)
        // The toolbar row: the glyph leading, the time trailing, both above `top`.
        let glyph = AppleWatchChrome.glyphSize
        let rowY = max(0, top - glyph - 6)
        let glyphX = screen.sideInset(rowY, rowY + glyph) + 4
        let lock = LayoutRect(x: glyphX, y: rowY, width: glyph, height: glyph)
        let clockX = screen.width - screen.sideInset(rowY, rowY + glyph) - 4 - AppleWatchChrome.clockWidth
        let clock = LayoutRect(x: clockX, y: rowY, width: AppleWatchChrome.clockWidth, height: glyph)
        // The title row, the counter at its end.
        let counter = paged ? LayoutRect(x: trailing - counterWidth, y: top, width: counterWidth, height: m.titleHeight) : nil
        let titleEnd = (counter?.x).map { $0 - 4 } ?? trailing
        let title = LayoutRect(x: leading, y: top, width: max(0, titleEnd - leading), height: m.titleHeight)
        // The buttons fill the rest.
        let gridTop = top + m.tabChromeHeight
        let grid = ActionGridLayout.of(count: count, height: bottom - gridTop)
        let tiles = grid.tiles(x: leading, y: gridTop, width: trailing - leading, count: count)
        let dotsX = screen.width - AppleWatchChrome.verticalDotsTo
        let dots = paged
            ? LayoutRect(x: dotsX, y: top, width: AppleWatchChrome.verticalDotsTo - AppleWatchChrome.verticalDotsFrom,
                         height: bottom - top)
            : nil
        let pageDots = LayoutRect(x: (screen.width - AppleWatchChrome.pageDotsWidth) / 2, y: bottom + 4,
                                  width: AppleWatchChrome.pageDotsWidth, height: max(0, screen.height - bottom - 8))
        return ActionsTabLayout(clock: clock, lock: lock, title: title, counter: counter, verticalDots: dots,
                                pageDots: pageDots, tiles: tiles)
    }
}
