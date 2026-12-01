import Foundation

// Mirror of src/telemetry_dashboard/watch_companion/settings.rs. The phone
// sanitizes every document against its registry and echoes it back, so the
// watch only keeps its own edits within the documented limits.

public let minIntervalS = 2
public let maxIntervalS = 60
public let minStaleS = 5
public let maxStaleS = 600
public let maxCycleItems = 12
/// Rows on one `items` page.
public let maxPageItems = 8
/// Action buttons on one page.
public let maxPageActions = 2
/// Highlighted actions on the dashboard.
public let maxDashboardActions = 6
/// Actions on the Actions page (the station's watch token limit).
public let maxActionsPageActions = 64

/// How many actions a page of this kind shows: six highlighted on the
/// dashboard, every offered one on the Actions page, two elsewhere.
public func actionLimit(for kind: PageKind) -> Int {
    switch kind {
    case .dashboard: return maxDashboardActions
    case .actions: return maxActionsPageActions
    default: return maxPageActions
    }
}

/// Rows of each `items` page before page configuration existed (version 1),
/// the same as the phone registry.
public let defaultPageItems: [String: [String]] = [
    "flight": ["flight_state", "t_clock", "altitude", "velocity"],
    "propulsion": ["tank_pressure", "chamber_pressure", "loadcell_mass", "fill_percent"],
    "trajectory": ["altitude", "velocity", "gps_altitude", "gps_sats"],
    "health": ["station_link", "boards", "av_battery", "rocket_fix_age"],
]

public enum North: String, Codable, CaseIterable {
    case trueNorth = "true"
    case magnetic
}

public enum Units: String, Codable, CaseIterable {
    case metric, imperial
}

public enum Power: String, Codable, CaseIterable {
    case saver, balanced, recovery
}

public enum Editor: String, Codable {
    case phone, watch, account
}

public struct PageSetting: Codable, Equatable, Identifiable {
    public var id: String
    public var enabled: Bool
    /// `items` pages: the rows to show, in order. Empty (a version 1
    /// document) means the page's default rows.
    public var items: [String]
    /// Action buttons (GS command names): at most two opt-in buttons on
    /// an items page, the highlighted ones (at most six) on the dashboard
    /// (empty: the station's defaults), none on the Actions page.
    public var actions: [String]

    public init(id: String, enabled: Bool, items: [String] = [], actions: [String] = []) {
        self.id = id
        self.enabled = enabled
        self.items = items
        self.actions = actions
    }

    enum CodingKeys: String, CodingKey { case id, enabled, items, actions }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        enabled = c.soft(.enabled, true)
        items = c.soft(.items, [])
        actions = c.soft(.actions, [])
    }
}

public struct CycleSetting: Codable, Equatable {
    public var items = ["flight_state", "t_clock", "altitude", "velocity", "tank_pressure"]
    public var intervalS = 5
    /// Start cycling as soon as the cycle page is shown.
    public var autostart = true

    public init() {}

    enum CodingKeys: String, CodingKey { case items, intervalS = "interval_s", autostart }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let d = CycleSetting()
        items = c.soft(.items, d.items)
        intervalS = c.soft(.intervalS, d.intervalS)
        autostart = c.soft(.autostart, d.autostart)
    }
}

public struct CompassSetting: Codable, Equatable {
    public var north = North.trueNorth
    /// A target fix older than this is shown as stale.
    public var staleAfterS = 30
    public var targets = ["rocket", "ground_station", "rrls"]

    public init() {}

    enum CodingKeys: String, CodingKey { case north, staleAfterS = "stale_after_s", targets }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let d = CompassSetting()
        north = c.soft(.north, d.north)
        staleAfterS = c.soft(.staleAfterS, d.staleAfterS)
        targets = c.soft(.targets, d.targets)
    }
}

/// Map background under the compass: station tiles sent by the phone and
/// cached on the watch, capped at `capMb` (1–5 MB).
public struct MapSetting: Codable, Equatable {
    public var enabled = true
    public var capMb = 3

    public init() {}

    enum CodingKeys: String, CodingKey { case enabled, capMb = "cap_mb" }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let d = MapSetting()
        enabled = c.soft(.enabled, d.enabled)
        capMb = c.soft(.capMb, d.capMb)
    }

    public var capBytes: Int64 { Int64(min(max(capMb, 1), 5)) * 1024 * 1024 }
}

// MARK: Voice (docs/watch-companion.md "Voice")

public let maxVoiceVolume = 150
public let defaultVoiceVolume = 100

/// Decodes an unknown string to the type's default instead of failing.
public protocol DefaultingEnum: RawRepresentable, Codable where RawValue == String {
    static var fallback: Self { get }
}

extension DefaultingEnum {
    public init(from decoder: Decoder) throws {
        let raw = (try? decoder.singleValueContainer().decode(String.self)) ?? ""
        self = Self(rawValue: raw) ?? Self.fallback
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        try c.encode(rawValue)
    }
}

/// `crew`, or `crew_radio` (also relay push-to-talk over the recovery radio).
public enum VoiceChannel: String, CaseIterable, DefaultingEnum {
    case crew
    case crewRadio = "crew_radio"
    public static var fallback: VoiceChannel { .crew }
}

public enum PttMode: String, CaseIterable, DefaultingEnum {
    case hold, toggle
    public static var fallback: PttMode { .hold }
}

public enum AudioRoute: String, CaseIterable, DefaultingEnum {
    case auto, speaker, bluetooth
    public static var fallback: AudioRoute { .auto }
}

public struct VoiceSetting: Codable, Equatable {
    public var enabled = true
    public var channel = VoiceChannel.crew
    public var ptt = PttMode.hold
    /// Tap on push-to-talk start/stop.
    public var haptics = true
    /// Tap when someone else starts talking.
    public var talkerHaptics = false
    public var route = AudioRoute.auto
    /// Playback volume, percent 0–150.
    public var volume = defaultVoiceVolume

    public init() {}

    enum CodingKeys: String, CodingKey {
        case enabled, channel, ptt, haptics, talkerHaptics = "talker_haptics", route, volume
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let d = VoiceSetting()
        enabled = c.soft(.enabled, d.enabled)
        channel = c.soft(.channel, d.channel)
        ptt = c.soft(.ptt, d.ptt)
        haptics = c.soft(.haptics, d.haptics)
        talkerHaptics = c.soft(.talkerHaptics, d.talkerHaptics)
        route = c.soft(.route, d.route)
        volume = min(max(c.soft(.volume, d.volume), 0), maxVoiceVolume)
    }
}

/// Settings schema version (settings.rs `SETTINGS_VERSION`). Version 4 adds
/// `hiddenActions`; a version 3 document keeps every other choice.
public let settingsVersion = 4
/// Most commands `hiddenActions` keeps (settings.rs `MAX_HIDDEN_ACTIONS`).
public let maxHiddenActions = 64
public let cyclePageId = "cycle"
public let actionsPageId = "actions"
/// Pages whose default changed in version 3, with the new default.
public let v3PageDefaults: [String: Bool] = [cyclePageId: false, actionsPageId: true]
/// The `userSet` key recording that the user switched page `id` on or off.
public func pageUserSetKey(_ id: String) -> String { "page:\(id)" }

public struct WatchSettings: Codable, Equatable {
    public var version = settingsVersion
    public var updatedMs: Int64 = 0
    public var updatedBy = Editor.phone
    /// Display order (the phone registry's pages); the auto-cycle page is opt-in.
    public var pages = ["dashboard", "flight", "propulsion", "trajectory", "health", "actions", "cycle", "compass", "voice"]
        .map { PageSetting(id: $0, enabled: $0 != cyclePageId, items: defaultPageItems[$0] ?? []) }
    public var cycle = CycleSetting()
    public var compass = CompassSetting()
    public var units = Units.metric
    public var power = Power.balanced
    /// The watch may read the station itself while the phone app is away.
    public var directLink = true
    /// Map background under the compass.
    public var map = MapSetting()
    /// Voice chat (push-to-talk) on the watch.
    public var voice = VoiceSetting()
    /// Settings the user chose rather than took as defaults (`page:<id>`), sorted.
    public var userSet: [String] = []
    /// Commands the user hid from the Actions tab (opt-out: every other
    /// action is shown, also ones the station adds later).
    public var hiddenActions: [String] = []

    public init() {}

    enum CodingKeys: String, CodingKey {
        case version, updatedMs = "updated_ms", updatedBy = "updated_by", pages, cycle, compass, units, power
        case directLink = "direct_link", map, voice, userSet = "user_set", hiddenActions = "hidden_actions"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let d = WatchSettings()
        version = c.soft(.version, d.version)
        updatedMs = c.soft(.updatedMs, d.updatedMs)
        updatedBy = c.soft(.updatedBy, d.updatedBy)
        pages = c.contains(.pages) ? c.lossyArray(.pages) : d.pages
        cycle = c.soft(.cycle, d.cycle)
        compass = c.soft(.compass, d.compass)
        units = c.soft(.units, d.units)
        power = c.soft(.power, d.power)
        directLink = c.soft(.directLink, d.directLink)
        map = c.soft(.map, d.map)
        voice = c.soft(.voice, d.voice)
        userSet = c.soft(.userSet, [])
        hiddenActions = Array(uniqued((c.soft(.hiddenActions, []) as [String]).filter(commandNameValid))
            .prefix(maxHiddenActions))
        migrateToV3()
        // Version 4 only adds `hiddenActions` (empty for an older document).
        version = max(version, settingsVersion)
    }

    public var metric: Bool { units == .metric }

    public func pageEnabled(_ id: String) -> Bool { pages.contains { $0.id == id && $0.enabled } }

    /// The auto-cycle page is on (opt-in since version 3).
    public var cycleOn: Bool { pageEnabled(cyclePageId) }

    /// Switches a page on or off (the dashboard stays on).
    public mutating func setPageEnabled(_ id: String, _ enabled: Bool) {
        guard id != dashboardPageId, let i = pages.firstIndex(where: { $0.id == id }) else { return }
        pages[i].enabled = enabled
    }

    /// Moves a document from before version 3 to the version 3 defaults
    /// (the auto-cycle page off, the Actions page on) unless the user chose
    /// otherwise. Before version 3 every page was on by default and nothing
    /// was flagged: a page still on takes the new default unless `userSet`
    /// lists it; a page switched off stays off, flagged when that differs
    /// from the new default. Same rules as settings.rs `migrate_to_v3`
    /// (`settings_migration` vectors). Applied when decoding.
    public mutating func migrateToV3() {
        guard version < 3 else { return }
        var flags = userSet
        for i in pages.indices {
            guard let newDefault = v3PageDefaults[pages[i].id] else { continue }
            let key = pageUserSetKey(pages[i].id)
            if flags.contains(key) { continue }
            if pages[i].enabled {
                pages[i].enabled = newDefault
            } else if newDefault {
                flags.append(key)
            }
        }
        userSet = Array(Set(flags)).sorted()
        version = settingsVersion
    }

    /// The action is hidden from the Actions tab.
    public func actionHidden(_ cmd: String) -> Bool { hiddenActions.contains(cmd) }

    /// Shows or hides one command on the Actions tab (settings.rs
    /// `set_action_hidden`).
    public mutating func setActionHidden(_ cmd: String, _ hidden: Bool) {
        if hidden {
            if !hiddenActions.contains(cmd), commandNameValid(cmd), hiddenActions.count < maxHiddenActions {
                hiddenActions.append(cmd)
            }
        } else {
            hiddenActions.removeAll { $0 == cmd }
        }
    }

    /// Records the page switches this edit changed relative to `previous`
    /// as the user's choice, keeping every earlier flag. Same as settings.rs
    /// `note_user_changes`; the phone applies it again to every edit.
    public mutating func noteUserChanges(from previous: WatchSettings) {
        var flags = Set(userSet).union(previous.userSet)
        for page in pages {
            if let before = previous.pages.first(where: { $0.id == page.id }), before.enabled != page.enabled {
                flags.insert(pageUserSetKey(page.id))
            }
        }
        let sorted = flags.sorted()
        if sorted != userSet { userSet = sorted }
    }

    /// Stamps an edit; time never goes backwards relative to `previousMs`.
    public func stamped(previousMs: Int64, nowMs: Int64, by editor: Editor = .watch) -> WatchSettings {
        var s = self
        s.updatedMs = max(nowMs, previousMs == Int64.max ? previousMs : previousMs + 1)
        s.updatedBy = editor
        return s
    }

    // MARK: Editing helpers (same invariants as the phone).

    public mutating func movePage(_ id: String, up: Bool) {
        moveIn(&pages, where: { $0.id == id }, up: up)
    }

    public mutating func togglePage(_ id: String) {
        if let i = pages.firstIndex(where: { $0.id == id }) { pages[i].enabled.toggle() }
    }

    /// Removes or adds a cycle item; never empties the list, never exceeds
    /// 12 items, and only adds ids in `known` when a catalog is available.
    public mutating func toggleCycleItem(_ id: String, known: Set<String>? = nil) {
        if let i = cycle.items.firstIndex(of: id) {
            if cycle.items.count > 1 { cycle.items.remove(at: i) }
        } else if cycle.items.count < maxCycleItems, known?.contains(id) ?? true {
            cycle.items.append(id)
        }
    }

    public mutating func moveCycleItem(_ id: String, up: Bool) {
        moveIn(&cycle.items, where: { $0 == id }, up: up)
    }

    public mutating func toggleTarget(_ id: String, known: Set<String>? = nil) {
        if let i = compass.targets.firstIndex(of: id) {
            if compass.targets.count > 1 { compass.targets.remove(at: i) }
        } else if known?.contains(id) ?? true {
            compass.targets.append(id)
        }
    }

    /// Adds or removes a row on an `items` page; never empties the page,
    /// never exceeds `maxPageItems`. `defaults` are the page's rows when the
    /// document has none yet (version 1).
    public mutating func togglePageItem(_ page: String, _ item: String, defaults: [String], known: Set<String>? = nil) {
        guard let i = pages.firstIndex(where: { $0.id == page }) else { return }
        var items = pages[i].items.isEmpty ? defaults : pages[i].items
        if let at = items.firstIndex(of: item) {
            if items.count > 1 { items.remove(at: at) }
        } else if items.count < maxPageItems, known?.contains(item) ?? true {
            items.append(item)
        }
        pages[i].items = items
    }

    public mutating func movePageItem(_ page: String, _ item: String, up: Bool, defaults: [String]) {
        guard let i = pages.firstIndex(where: { $0.id == page }) else { return }
        if pages[i].items.isEmpty { pages[i].items = defaults }
        moveIn(&pages[i].items, where: { $0 == item }, up: up)
    }

    /// Removes an action button from a page (adding actions is done on the
    /// phone, which knows what the station permits).
    public mutating func removePageAction(_ page: String, _ cmd: String) {
        guard let i = pages.firstIndex(where: { $0.id == page }) else { return }
        pages[i].actions.removeAll { $0 == cmd }
    }

    /// Replaces a page's rows (the layout editor's result): duplicates
    /// dropped, at most `maxPageItems`. An empty dashboard list means the
    /// station's defaults; an items page keeps its rows instead of emptying.
    public mutating func setPageItems(_ page: String, _ items: [String]) {
        guard let i = pages.firstIndex(where: { $0.id == page }) else { return }
        let rows = Array(uniqued(items).prefix(maxPageItems))
        if rows.isEmpty && page != dashboardPageId { return }
        pages[i].items = rows
    }

    /// Replaces the dashboard's highlighted actions (empty: the station's
    /// defaults), at most `maxDashboardActions`.
    public mutating func setDashboardActions(_ cmds: [String]) {
        guard let i = pages.firstIndex(where: { $0.id == dashboardPageId }) else { return }
        pages[i].actions = Array(uniqued(cmds).prefix(maxDashboardActions))
    }

    /// Shows `shown` (in that order) out of the pages in `among` and turns
    /// the rest of `among` off. Those pages keep the slots they hold among
    /// the others: arranging the Data tab's cards (items pages) leaves the
    /// tab order alone, and arranging the tabs leaves the cards alone.
    public mutating func arrangePages(_ shown: [String], among: Set<String>) {
        let slots = pages.indices.filter { among.contains(pages[$0].id) }
        let current = slots.map { pages[$0] }
        var ordered: [PageSetting] = shown.compactMap { id in
            guard var p = current.first(where: { $0.id == id }) else { return nil }
            p.enabled = true
            return p
        }
        for var p in current where !shown.contains(p.id) {
            p.enabled = false
            ordered.append(p)
        }
        for (slot, page) in zip(slots, ordered) { pages[slot] = page }
    }

    public mutating func setIntervalS(_ s: Int) {
        cycle.intervalS = min(max(s, minIntervalS), maxIntervalS)
    }

    public mutating func setStaleAfterS(_ s: Int) {
        compass.staleAfterS = min(max(s, minStaleS), maxStaleS)
    }
}

private func moveIn<T>(_ list: inout [T], where pred: (T) -> Bool, up: Bool) {
    guard let i = list.firstIndex(where: pred) else { return }
    if up, i > 0 {
        list.swapAt(i, i - 1)
    } else if !up, i + 1 < list.count {
        list.swapAt(i, i + 1)
    }
}

/// Pages to show for `settings`, resolved against the phone's catalog (used
/// while a local edit has not been echoed yet; otherwise the snapshot's
/// `pages` are authoritative). Rows come from the settings (the catalog's
/// rows when none are set); actions are truncated to two and then limited
/// to those the phone published on some page, i.e. the ones the station
/// permits. The Actions page lists every action the phone sent for it
/// (sendable or `unavailable`) but the hidden ones, and is shown whenever
/// it is enabled, also empty. Checked against the `page_layout` and
/// `settings_migration` vectors.
public func resolvedPages(_ settings: WatchSettings, catalog: [Page], published: [Page] = []) -> [Page] {
    var permitted: [String: PageAction] = [:]
    for page in published {
        for action in page.actions where permitted[action.cmd] == nil { permitted[action.cmd] = action }
    }
    // The catalog's Actions page lists every offered action (without
    // confirmation text): a dashboard highlight just added on the watch.
    for page in catalog where page.pageKind == .actions {
        for action in page.actions where permitted[action.cmd] == nil { permitted[action.cmd] = action }
    }
    return settings.pages.filter(\.enabled).compactMap { s -> Page? in
        guard var page = catalog.first(where: { $0.id == s.id }) else { return nil }
        let wanted: [String]
        switch page.pageKind {
        case .items:
            if !s.items.isEmpty { page.items = Array(s.items.prefix(maxPageItems)) }
            wanted = s.actions
        case .dashboard:
            // Empty lists: the station's defaults, carried by the catalog page.
            if !s.items.isEmpty { page.items = Array(s.items.prefix(maxPageItems)) }
            wanted = s.actions.isEmpty ? page.actions.map(\.cmd) : s.actions
        case .actions:
            // The catalog's copy lists hidden ones too (one just shown again
            // here); a slimmed snapshot leaves it empty, then the published page.
            let all = page.actions.isEmpty ? (published.first(where: { $0.id == s.id })?.actions ?? []) : page.actions
            wanted = all.map(\.cmd).filter { !settings.actionHidden($0) }
        default:
            wanted = s.actions
        }
        var actions: [PageAction] = []
        for cmd in wanted.prefix(actionLimit(for: page.pageKind)) {
            guard let action = permitted[cmd], !actions.contains(where: { $0.cmd == cmd }) else { continue }
            // Only the Actions page shows actions the account cannot send.
            if action.unavailable != nil && page.pageKind != .actions { continue }
            actions.append(action)
        }
        page.actions = actions
        return page
    }
}

/// A GS command name the watch may carry (settings.rs `command_name_valid`).
public func commandNameValid(_ cmd: String) -> Bool {
    (1...64).contains(cmd.utf8.count) && cmd.utf8.allSatisfy { ($0 >= 48 && $0 <= 57) || ($0 >= 65 && $0 <= 90) || ($0 >= 97 && $0 <= 122) || $0 == 95 }
}

/// Settings id of the landing dashboard.
public let dashboardPageId = "dashboard"

private func uniqued(_ ids: [String]) -> [String] {
    var seen = Set<String>()
    return ids.filter { seen.insert($0).inserted }
}

/// True once the phone's echo includes our edit (or a newer one).
public func echoConfirms(pending: WatchSettings, echoed: WatchSettings?) -> Bool {
    guard let echoed else { return false }
    return echoed.updatedMs >= pending.updatedMs
}
