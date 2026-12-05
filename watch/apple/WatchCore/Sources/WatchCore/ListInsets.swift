import Foundation

/// Scrolling watch lists use the whole screen (docs/watch-companion.md
/// "Scrolling lists"): content scrolls behind the time and the page dots and
/// the system's scroll edge effect dims it there. Only the resting position
/// is inset, by these amounts beyond the safe area (points / dp), so the
/// first and last rows rest clear of the time and the dots. One rule for the
/// Dashboard, Data, Search and Settings tabs, the items pages and the
/// editors; the Wear app uses the same numbers (`list_insets` vectors,
/// Kotlin `ListInsets`).
public enum ListInsets {
    /// Apple Watch: below a root pager tab's list, above the page dots (the
    /// time is in the safe area, which the scroll view keeps on its own).
    public static let appleBottom = 14.0
    /// Wear OS: above a list, below the time text.
    public static let wearTop = 26.0
    /// Wear OS: below a pager tab's list, above the page dots.
    public static let wearBottom = 16.0
    /// Wear OS: below a list without page dots (settings, editors).
    public static let wearBottomNoDots = 10.0
}
