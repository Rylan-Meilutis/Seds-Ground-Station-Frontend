import Foundation

// Layout and confirm-step logic of the watch's action buttons (Actions tab,
// dashboard highlights, items-page buttons). Presentation only: the station
// decides what is offered and whether a press is admitted.

/// Buttons on one Actions-tab page: a 2 x 3 grid that fits a 41 mm screen
/// without scrolling.
public let actionsPerGridPage = 6

/// One screen of the Actions tab.
public struct ActionGridPage: Equatable, Identifiable {
    /// Position in the tab (0-based); stable while the action list is.
    public var id: Int
    /// Section label shared by every action on the page; nil when the phone
    /// sent no sections.
    public var section: String?
    /// At most `actionsPerGridPage`, in the phone's order.
    public var actions: [PageAction]
    /// 1-based part of a section that spans several pages, and how many.
    public var part: Int
    public var parts: Int

    public init(id: Int, section: String?, actions: [PageAction], part: Int, parts: Int) {
        self.id = id
        self.section = section
        self.actions = actions
        self.part = part
        self.parts = parts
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
        let chunks = stride(from: 0, to: group.actions.count, by: perPage).map {
            Array(group.actions[$0..<min($0 + perPage, group.actions.count)])
        }
        for (index, chunk) in chunks.enumerated() {
            pages.append(ActionGridPage(id: pages.count, section: group.section, actions: chunk,
                                        part: index + 1, parts: chunks.count))
        }
    }
    return pages
}

// MARK: Action tiles (one line, fixed height)

/// Sizes of an action button (points). A button shows only the action's
/// name, on one line: shrunk down to `minimumScale`, then cut short with
/// "…". Rows have a fixed height that one line always fits, so a long name
/// can never grow a button over its text or its neighbours. A disabled
/// button carries no reason text: tapping it opens the confirm step, which
/// shows the reason with Confirm disabled.
public enum ActionTileMetrics {
    public static let columns = 2
    /// Between buttons, both ways.
    public static let spacing = 4.0
    /// Every button row, on every screen.
    public static let rowHeight = 34.0
    /// The name's font size before shrinking.
    public static let fontSize = 15.0
    /// The name shrinks to at most this (9 pt), then is cut short.
    public static let minimumScale = 0.6
    /// Text inset from the button's left and right edges.
    public static let textInset = 5.0
    /// Text inset from the button's top and bottom.
    public static let verticalInset = 4.0
    /// One line's height: the font size plus leading.
    public static let lineHeight = fontSize * 1.25
    /// Side margin assumed around the grid: at least what watchOS keeps
    /// free on 41-49 mm screens, so the estimate errs towards narrow.
    public static let screenMargin = 9.0
    /// The Actions tab above the grid: the Actions switch (26 pt), the
    /// section title line (16 pt) and the gaps under each (2 and 3 pt).
    public static let tabChromeHeight = 26.0 + 2 + 16 + 3

    /// Width of one button on a screen `screenWidth` points wide.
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

/// How one action name is drawn in its button.
public struct ActionTileText: Equatable {
    /// Font scale used (1 = full size, never below `minimumScale`).
    public var scale: Double
    /// Still too long at `minimumScale`: the end is cut with "…".
    public var truncated: Bool
    /// Width the drawn text takes (never more than the button allows).
    public var width: Double

    /// One line, shrunk then cut, inside a button on a `screenWidth` screen.
    public static func layout(_ label: String, screenWidth: Double) -> ActionTileText {
        let room = ActionTileMetrics.textWidth(screenWidth: screenWidth)
        let full = ActionTileMetrics.estimatedWidth(label)
        guard full > room else { return ActionTileText(scale: 1, truncated: false, width: full) }
        let needed = full > 0 ? room / full : 1
        if needed >= ActionTileMetrics.minimumScale {
            return ActionTileText(scale: needed, truncated: false, width: room)
        }
        return ActionTileText(scale: ActionTileMetrics.minimumScale, truncated: true, width: room)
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
        rows.append(ActionSettingsRow(cmd: cmd, label: cmd, unavailable: "Not offered now", hidden: true))
    }
    return rows
}

/// The notes Settings › Actions shows (the Actions tab itself shows only
/// the buttons, each disabled one with its short reason): why actions
/// cannot be sent now and how presses work.
public func actionsSettingsNotes(snapshot: Snapshot?, rows: [ActionSettingsRow], directConfigured: Bool) -> [String] {
    guard let snapshot else { return ["No update from the phone yet: the actions arrive with it."] }
    var notes: [String] = []
    if snapshot.mode == .noStation {
        notes.append("The phone is not connected to a station: actions cannot be sent now.")
    }
    let signedIn = snapshot.account?.signedIn == true
    if !signedIn {
        notes.append("Not signed in on the phone: actions are shown but cannot be sent. Sign in: \(phoneSignInPlace).")
    } else if !directConfigured {
        notes.append("The watch's access to the station is being set up on the phone (Direct link).")
    }
    let blocked = rows.filter { $0.unavailable != nil && !$0.hidden }.count
    if signedIn && blocked > 0 {
        notes.append("\(blocked) shown disabled: not permitted for your account.")
    }
    if rows.isEmpty {
        notes.append("The station has listed no watch actions yet.")
    }
    notes.append("Every press asks to confirm; the station checks it like a phone press.")
    return notes
}

// MARK: Actions on/off switch (the Actions tab's header)

/// Where a watch keeps its own values (UserDefaults on the watch; an
/// in-memory store in tests).
public protocol LocalStore: AnyObject {
    func bool(forKey key: String) -> Bool?
    func set(_ value: Bool, forKey key: String)
}

/// The watch's own "Actions on/off" switch. Stored on the watch only (never
/// in the synced settings document), so it works without the phone,
/// survives restarts and no phone push or settings sync can change it.
/// Off is the safe state: every action button is disabled ("Actions off")
/// and `commandGate` refuses every press before anything is sent, on any
/// path. Off on first launch (nothing stored yet): the user turns it on.
/// A stored choice, on or off, is kept as it is.
public final class ActionsSwitch {
    public static let storageKey = "gs26_actions_enabled"
    /// What the switch reads before the user has ever set it.
    public static let defaultEnabled = false
    private let store: LocalStore

    public init(store: LocalStore) {
        self.store = store
    }

    public var enabled: Bool { store.bool(forKey: Self.storageKey) ?? Self.defaultEnabled }

    public func set(_ enabled: Bool) {
        store.set(enabled, forKey: Self.storageKey)
    }
}

/// Note on every action button while the switch is off.
public let actionsOffNote = "Actions off"

/// The last check before a command leaves the watch: nil lets it go,
/// otherwise the refusal to show. The watch sends commands only itself
/// (`POST /api/command` with its token); the phone relays none.
public func commandGate(actionsEnabled: Bool) -> ActionResult? {
    actionsEnabled ? nil : ActionResult(.refused, "Not sent: actions are off on this watch.")
}

/// The header switch's confirmation: a deliberate tap, then this.
public func actionsSwitchPrompt(turningOn: Bool) -> (title: String, button: String) {
    turningOn ? ("Turn watch actions on?", "Turn on") : ("Turn watch actions off?", "Turn off")
}
