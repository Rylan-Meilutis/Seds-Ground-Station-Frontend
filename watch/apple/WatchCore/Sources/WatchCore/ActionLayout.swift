import Foundation

// Layout and confirm-step logic of the watch's action buttons (Actions tab,
// dashboard highlights, items-page buttons). Presentation only: the station
// decides what is offered and whether a press is admitted.

/// The most buttons on one Actions-tab screen: a 2 x 3 grid. A watch whose
/// 2 x 3 rows cannot hold two lines of a name uses 2 x 2 on every screen
/// (`ActionGridArea.shape`).
public let actionsPerGridPage = 6

/// One screen of the Actions tab.
public struct ActionGridPage: Equatable, Identifiable {
    /// Position in the tab (0-based); stable while the action list is.
    public var id: Int
    /// Section label shared by every action on the page; nil when the phone
    /// sent no sections.
    public var section: String?
    /// At most `shape.capacity`, in the phone's order.
    public var actions: [PageAction]
    /// 1-based part of a section that spans several pages, and how many.
    public var part: Int
    public var parts: Int
    /// The grid of this screen (the same for every screen on one watch).
    public var shape: ActionGridShape

    public init(id: Int, section: String?, actions: [PageAction], part: Int, parts: Int,
                shape: ActionGridShape = .sixUp) {
        self.id = id
        self.section = section
        self.actions = actions
        self.part = part
        self.parts = parts
        self.shape = shape
    }

    /// "Fill system", "Fill system 2/3"; "Actions" without sections.
    public var title: String {
        let name = section ?? "Actions"
        return parts > 1 ? "\(name) \(part)/\(parts)" : name
    }
}

/// Splits the Actions page into screens: consecutive actions of one section
/// (the phone already orders them like its Actions tab, Safety first) go
/// on pages of at most `perPage`; a new section starts a new page.
public func actionGridPages(_ actions: [PageAction], perPage: Int = actionsPerGridPage) -> [ActionGridPage] {
    guard perPage > 0 else { return [] }
    return actionGridPages(actions) { _ in (ActionGridShape.sixUp, perPage) }
}

/// The Actions tab's screens on a watch whose button area is `area`: every
/// screen of every section in the watch's one grid (`ActionGridArea.shape`),
/// screens of that many. The names never pick the grid.
public func actionGridPages(_ actions: [PageAction], area: ActionGridArea) -> [ActionGridPage] {
    let shape = area.shape
    return actionGridPages(actions) { _ in (shape, shape.capacity) }
}

/// `grid` gives a section's grid and how many of its actions go on a screen.
private func actionGridPages(_ actions: [PageAction],
                             grid: ([PageAction]) -> (ActionGridShape, Int)) -> [ActionGridPage] {
    var groups: [(section: String?, actions: [PageAction])] = []
    for action in actions {
        if let last = groups.last, last.section == action.section {
            groups[groups.count - 1].actions.append(action)
        } else {
            groups.append((action.section, [action]))
        }
    }
    var pages: [ActionGridPage] = []
    for group in groups {
        let (shape, count) = grid(group.actions)
        let perPage = max(1, count)
        let chunks = stride(from: 0, to: group.actions.count, by: perPage).map {
            Array(group.actions[$0..<min($0 + perPage, group.actions.count)])
        }
        for (index, chunk) in chunks.enumerated() {
            pages.append(ActionGridPage(id: pages.count, section: group.section, actions: chunk,
                                        part: index + 1, parts: chunks.count, shape: shape))
        }
    }
    return pages
}

// MARK: Action tiles (whole names, fixed font size)

/// Sizes of an action button (points). A button shows only the action's
/// name at a fixed font size, wrapped at spaces onto as many lines as its
/// row holds (`lines(rowHeight:)`, at most `maxLines`); the watch's grid
/// has rows of at least two lines where the screen allows it
/// (`ActionGridArea`). A name that still does not fit (a single word wider
/// than the button, or more lines than the row holds) shrinks slightly,
/// to the size at which it fits (`ActionTileText`, never below
/// `minimumScale`); a name is never cut short. Rows never grow with their
/// text, so a long name can never push a button over its neighbours. A
/// disabled button carries no reason text: tapping it opens the confirm
/// step, which shows the reason with Confirm disabled. The view sets the
/// computed font size itself (no `minimumScaleFactor` guess), so a long
/// word shrinks instead of breaking between letters.
public enum ActionTileMetrics {
    public static let columns = 2
    /// Between buttons, both ways.
    public static let spacing = 4.0
    /// Every button row, on every screen.
    public static let rowHeight = 34.0
    /// The name's font size before shrinking.
    public static let fontSize = 15.0
    /// A name that does not fit shrinks to at most this (9 pt).
    public static let minimumScale = 0.6
    /// The lock badge in front of a locked button's name, with its gap. A
    /// locked Actions-tab button shows it only where it costs the name no
    /// font size (`ActionTileText.tile`); the dimming and the header's
    /// lock glyph say "locked" either way.
    public static let lockBadgeWidth = 13.0
    /// The phone's state badge ("COMPLETE") on its own line under a name,
    /// at this size (`ActionTileText.tile(_:room:lines:locked:stateBadge:)`).
    public static let badgeFontSize = 10.0
    /// The most lines a name wraps onto inside its button.
    public static let maxLines = 3
    /// Text inset from the button's left and right edges.
    public static let textInset = 5.0
    /// Text inset from the button's top and bottom.
    public static let verticalInset = 4.0
    /// One line's height: the font's ascent, descent and leading (San
    /// Francisco: about 1.19 em).
    public static let lineHeight = fontSize * 1.2
    /// Side margin assumed around the grid: at least what watchOS keeps
    /// free on 41-49 mm screens, so the estimate errs towards narrow.
    public static let screenMargin = 9.0
    /// The Actions header beside the time: the lock glyph (a `titleHeight`
    /// square at its start) and the section title (fixed font size). It
    /// takes no row of the button area (`ActionsTabLayout.header`).
    public static let titleHeight = 22.0
    /// The section title's font size, the smallest scale it shrinks to on
    /// one line, and the most lines it wraps onto (at that smallest size,
    /// two lines still fit `titleHeight`): `ActionHeaderText`.
    public static let titleFontSize = 13.0
    public static let titleMinimumScale = 0.7
    public static let titleMaxLines = 2

    /// Width of one button on a screen `screenWidth` points wide (the grid
    /// runs the full width, `screenMargin` in from each side).
    public static func tileWidth(screenWidth: Double) -> Double {
        let cols = Double(columns)
        return max(0, (screenWidth - 2 * screenMargin - spacing * (cols - 1)) / cols)
    }

    /// Width the name may take inside the button.
    public static func textWidth(screenWidth: Double) -> Double {
        max(0, tileWidth(screenWidth: screenWidth) - 2 * textInset)
    }

    /// Height of a grid of `rows` rows.
    public static func gridHeight(rows: Int) -> Double {
        guard rows > 0 else { return 0 }
        return Double(rows) * rowHeight + Double(rows - 1) * spacing
    }

    /// One line plus its insets fits the fixed row.
    public static var lineFitsRow: Bool {
        lineHeight + 2 * verticalInset <= rowHeight
    }

    /// A button row that holds `lines` lines of a name.
    public static func rowHeight(lines: Int) -> Double {
        Double(max(1, lines)) * lineHeight + 2 * verticalInset
    }

    /// Lines of a name a button row `rowHeight` tall holds (1 to `maxLines`).
    public static func lines(rowHeight: Double) -> Int {
        min(maxLines, max(1, Int(((rowHeight - 2 * verticalInset) / lineHeight).rounded(.down))))
    }

    /// Lines `text` takes wrapped at its spaces into `width` at `fontSize`;
    /// nil when a single word is wider than `width` (it would be broken).
    public static func wrappedLines(_ text: String, width: Double, fontSize: Double = ActionTileMetrics.fontSize) -> Int? {
        let space = estimatedWidth(" ", fontSize: fontSize)
        var lines = 1
        var line = 0.0
        for word in text.split(separator: " ", omittingEmptySubsequences: true) {
            let w = estimatedWidth(String(word), fontSize: fontSize)
            guard w <= width + 1e-9 else { return nil }
            if line == 0 {
                line = w
            } else if line + space + w <= width + 1e-9 {
                line += space + w
            } else {
                lines += 1
                line = w
            }
        }
        return lines
    }

    /// Estimated width of `text` in the semibold system font at `fontSize`:
    /// per-character advances (em) for the San Francisco shapes, rounded up.
    /// Only used to check the layout; the watch measures the real text.
    public static func estimatedWidth(_ text: String, fontSize: Double = ActionTileMetrics.fontSize) -> Double {
        var em = 0.0
        for ch in text {
            switch ch {
            case "i", "I", "l", "j", ".", ",", ":", ";", "'", "|", "!", " ": em += 0.28
            case "f", "t", "r", "J", "(", ")", "-", "/": em += 0.40
            case "m", "w": em += 0.86
            case "M", "W": em += 0.94
            default:
                if ch.isUppercase {
                    em += 0.68
                } else if ch.isNumber {
                    em += 0.62
                } else {
                    em += 0.58
                }
            }
        }
        return em * fontSize
    }
}

/// How the section title is drawn in the Actions header beside the time:
/// whole on one line at the fixed size, else shrunk in small steps to
/// `titleMinimumScale`, else wrapped at its spaces onto two lines at that
/// size ("Safety /" over "Abort" on 40 mm). Never cut short for a station
/// label (UI tests check every served label on the smallest watches).
public struct ActionHeaderText: Equatable {
    public var scale: Double
    public var lines: Int
    /// Does not fit even on two lines (cut with an ellipsis).
    public var truncated: Bool

    public static func layout(_ title: String, room: Double) -> ActionHeaderText {
        let m = ActionTileMetrics.self
        var scale = 1.0
        while scale >= m.titleMinimumScale - 1e-9 {
            if m.estimatedWidth(title, fontSize: m.titleFontSize * scale) <= room + 1e-9 {
                return ActionHeaderText(scale: scale, lines: 1, truncated: false)
            }
            scale -= 0.05
        }
        let size = m.titleFontSize * m.titleMinimumScale
        let tallEnough = Double(m.titleMaxLines) * size * 1.2 <= m.titleHeight + 1e-9
        if tallEnough, let n = m.wrappedLines(title, width: room, fontSize: size), n <= m.titleMaxLines {
            return ActionHeaderText(scale: m.titleMinimumScale, lines: n, truncated: false)
        }
        return ActionHeaderText(scale: m.titleMinimumScale, lines: m.titleMaxLines, truncated: true)
    }
}

/// How one action name is drawn in its button.
public struct ActionTileText: Equatable {
    /// Font scale used (1 = full size, never below `minimumScale`).
    public var scale: Double
    /// Still too long at `minimumScale` (no station name is): drawn at
    /// that size, wrapping inside its longest word rather than cut short.
    public var truncated: Bool
    /// Width the drawn text takes (never more than the button allows).
    public var width: Double
    /// A locked button shows the lock badge in front of the name.
    public var badge = false
    /// The phone's state badge, on its own line under the name; nil where
    /// it would cost the name a line or any size (the tile's colours still
    /// show the state).
    public var stateBadge: String? = nil

    /// The name wrapped onto at most `lines` lines `room` wide: whole at
    /// the fixed font size when it fits, else shrunk in small steps (to
    /// `minimumScale` at most) until it does.
    public static func layout(_ label: String, room: Double, lines: Int) -> ActionTileText {
        let m = ActionTileMetrics.self
        let full = m.estimatedWidth(label)
        var scale = 1.0
        while scale >= m.minimumScale - 1e-9 {
            if let n = m.wrappedLines(label, width: room, fontSize: m.fontSize * scale), n <= lines {
                return ActionTileText(scale: scale, truncated: false, width: min(room, full * scale))
            }
            scale -= 0.05
        }
        return ActionTileText(scale: m.minimumScale, truncated: true, width: room)
    }

    /// A button's name and lock badge: the badge goes in front of the name
    /// only while `locked` and only where the name keeps its size beside it
    /// (else the name keeps the room and the badge is left out).
    public static func tile(_ label: String, room: Double, lines: Int, locked: Bool) -> ActionTileText {
        let plain = layout(label, room: room, lines: lines)
        guard locked else { return plain }
        var badged = layout(label, room: max(0, room - ActionTileMetrics.lockBadgeWidth), lines: lines)
        guard !badged.truncated, badged.scale >= plain.scale - 1e-9 else { return plain }
        badged.badge = true
        return badged
    }

    /// `tile(_:room:lines:locked:)` plus the phone's state badge on a line
    /// of its own, only where the name stays whole at the same size on one
    /// line fewer and the badge fits the width: a badge never truncates or
    /// shrinks a name.
    public static func tile(_ label: String, room: Double, lines: Int, locked: Bool,
                            stateBadge: String?) -> ActionTileText {
        var text = tile(label, room: room, lines: lines, locked: locked)
        guard let badge = stateBadge, !badge.isEmpty, lines >= 2 else { return text }
        let nameRoom = text.badge ? max(0, room - ActionTileMetrics.lockBadgeWidth) : room
        let shorter = layout(label, room: nameRoom, lines: lines - 1)
        let badgeWidth = ActionTileMetrics.estimatedWidth(badge.uppercased(), fontSize: ActionTileMetrics.badgeFontSize)
        guard !shorter.truncated, shorter.scale >= text.scale - 1e-9, badgeWidth <= room + 1e-9 else { return text }
        text.stateBadge = badge
        return text
    }

    /// One line in a two-column button on a `screenWidth` screen.
    public static func layout(_ label: String, screenWidth: Double) -> ActionTileText {
        layout(label, room: ActionTileMetrics.textWidth(screenWidth: screenWidth), lines: 1)
    }
}

/// What the expanded confirm step shows: the exact command that will be
/// sent, the station's confirmation text and the Confirm button's title.
public struct ConfirmText: Equatable {
    /// The action's label as on the button.
    public var label: String
    /// "Sends Dump" (the GS command name, exactly as sent).
    public var command: String
    /// The station's confirmation title and message, when it has them.
    public var title: String?
    public var message: String?
    /// The station's button text, else "Send" ("ABORT" for Abort).
    public var button: String

    public init(_ action: PageAction) {
        label = action.label
        command = "Sends \(action.cmd)"
        let confirm = action.confirm
        title = confirm.flatMap { $0.title.isEmpty ? nil : $0.title }
        message = confirm.flatMap { $0.message.isEmpty ? nil : $0.message }
        if let button = confirm?.button, !button.isEmpty {
            self.button = button
        } else {
            self.button = action.abort ? "ABORT" : "Send"
        }
    }
}

/// Confirm is inert this long after the button expands, so the second tap
/// of an accidental double tap cannot send. Abort's Confirm is live at once
/// (it is never slower than a phone Abort plus its confirm tap).
public func confirmArmDelayMs(abort: Bool) -> Int64 { abort ? 0 : 500 }

/// The expanded confirm step closes by itself after this long without a
/// tap, and a shown result after `resultShowMs`.
public let confirmTimeoutMs: Int64 = 6_000
public let resultShowMs: Int64 = 4_000

/// Entries the layout editor can add: `available` minus what the list
/// already holds, in `available` order; none once the list is full.
public func addableEntries<T>(_ available: [T], id: (T) -> String, current: [String], limit: Int) -> [T] {
    guard current.count < limit else { return [] }
    let have = Set(current)
    return available.filter { !have.contains(id($0)) }
}

/// The dashboard's highlighted actions as the editor starts them: the
/// shown page's actions (the station's defaults until the user arranges
/// their own).
public func dashboardEditorStart(_ page: Page?) -> (items: [String], actions: [String]) {
    (page?.items ?? [], page?.actions.map(\.cmd) ?? [])
}

/// Moves `id` within `ids` by `steps` places (negative: earlier), clamped
/// to the list; the drag-to-reorder gesture calls this as rows are passed.
public func moved(_ ids: [String], _ id: String, by steps: Int) -> [String] {
    guard let from = ids.firstIndex(of: id), steps != 0 else { return ids }
    let to = min(max(from + steps, 0), ids.count - 1)
    var out = ids
    out.remove(at: from)
    out.insert(id, at: to)
    return out
}

// MARK: Settings › Actions

/// One row of Settings › Actions: an action and whether the Actions tab
/// shows it.
public struct ActionSettingsRow: Equatable, Identifiable {
    public var cmd: String
    public var label: String
    /// Why this account cannot send it, as on its disabled button.
    public var unavailable: String?
    public var hidden: Bool
    public var id: String { cmd }

    public init(cmd: String, label: String, unavailable: String? = nil, hidden: Bool) {
        self.cmd = cmd
        self.label = label
        self.unavailable = unavailable
        self.hidden = hidden
    }
}

/// Every action the Actions tab can show, hidden ones included, in the
/// phone's order: the catalog's Actions page (it keeps hidden ones), else
/// the published page; then hidden commands the station does not offer
/// now, so they can be shown again.
public func actionsSettingsRows(settings: WatchSettings, catalog: [Page], published: [Page]) -> [ActionSettingsRow] {
    let fromCatalog = catalog.first { $0.pageKind == .actions }?.actions ?? []
    let source = fromCatalog.isEmpty ? (published.first { $0.pageKind == .actions }?.actions ?? []) : fromCatalog
    var rows = source.map {
        ActionSettingsRow(cmd: $0.cmd, label: $0.label, unavailable: $0.unavailable, hidden: settings.actionHidden($0.cmd))
    }
    for cmd in settings.hiddenActions where !rows.contains(where: { $0.cmd == cmd }) {
        rows.append(ActionSettingsRow(cmd: cmd, label: actionDisplayLabel(cmd: cmd, label: ""), unavailable: "Not offered now",
                                      hidden: true))
    }
    return rows
}
