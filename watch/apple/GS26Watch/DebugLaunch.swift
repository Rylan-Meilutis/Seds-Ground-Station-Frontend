import Foundation
import WatchCore

/// DEBUG builds only: open a tab, and a screen of the Actions tab, at launch
/// from the launch environment, for screenshot audits on the simulator
/// (Xcode 27 on the Mac has no Simulator.app to tap through the app):
///
///     SIMCTL_CHILD_GS26_DEBUG_TAB=actions SIMCTL_CHILD_GS26_DEBUG_SUB=5 \
///         xcrun simctl launch booted com.UBSEDS.GS26.watchkitapp
///
/// `GS26_DEBUG_TAB`: `dashboard`, `data`, `settings`, `search`, a page id
/// (`actions`, `compass`, ...) or a page kind (`actions`, `compass` or `map`,
/// `voice`, `cycle`). `GS26_DEBUG_SUB`: the Actions tab's screen, 0-based.
/// Applied once, as soon as the tab exists (pages arrive with the phone's
/// first snapshot). In a release build both are always nil and the
/// environment is never read. README: "Debug launch hook".
enum DebugLaunch {
    #if DEBUG
    static let tab: String? = value("GS26_DEBUG_TAB")
    static let actionsScreen: Int? = value("GS26_DEBUG_SUB").flatMap { Int($0) }.map { max(0, $0) }

    private static func value(_ name: String) -> String? {
        guard let raw = ProcessInfo.processInfo.environment[name]?.trimmingCharacters(in: .whitespaces),
              !raw.isEmpty
        else { return nil }
        return raw
    }
    #else
    static let tab: String? = nil
    static let actionsScreen: Int? = nil
    #endif

    /// The root pager's tag for `name` among `pages` (the page tabs), or nil
    /// while that tab is not there (yet).
    static func rootTag(_ name: String, pages: [Page], searchShown: Bool) -> String? {
        switch name.lowercased() {
        case "dashboard", "status": return RootView.statusTag
        case "data": return RootView.dataTag
        case "settings": return RootView.settingsTag
        case "search": return searchShown ? RootView.searchTag : nil
        default: break
        }
        if let page = pages.first(where: { $0.id == name }) { return page.id }
        let kind: PageKind? = switch name.lowercased() {
        case "actions": .actions
        case "compass", "map", "recovery": .compass
        case "voice": .voice
        case "cycle": .cycle
        default: nil
        }
        return kind.flatMap { kind in pages.first(where: { $0.pageKind == kind })?.id }
    }
}
