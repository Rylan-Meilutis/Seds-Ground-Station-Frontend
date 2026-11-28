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
