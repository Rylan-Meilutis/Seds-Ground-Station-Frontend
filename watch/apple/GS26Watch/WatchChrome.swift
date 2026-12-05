import SwiftUI
import WatchCore

/// Height kept free above the horizontal page dots of the root TabView, at
/// rest only (WatchCore `ListInsets.appleBottom`).
let pageDotsInset = CGFloat(ListInsets.appleBottom)

/// Every scrolling watch list uses the whole screen (docs/watch-companion.md
/// "Scrolling lists"): the content scrolls up behind the time and down
/// behind the page dots, and the system's scroll edge effect dims and
/// softens what passes under them so the time and the dots stay readable
/// (watchOS 26 `scrollEdgeEffectStyle`; earlier releases keep their default
/// edges). Only the resting position is inset: the scroll view keeps the
/// safe area as content insets (first row below the time) and adds
/// `pageDotsInset` at the bottom (last row above the dots), so nothing
/// tappable sits under the time or the dots at rest. No clip, no mask, no
/// opaque bar.
struct FullScreenList: ViewModifier {
    /// The list is a root pager tab (page dots below it); a pushed list or
    /// a sheet has no dots.
    var pageDots = true

    func body(content: Content) -> some View {
        content
            .contentMargins(.bottom, pageDots ? pageDotsInset : 0, for: .scrollContent)
            .systemScrollEdges()
    }
}

extension View {
    /// A root pager tab's list (Dashboard, Data, Search, Settings).
    func fullScreenList() -> some View { modifier(FullScreenList(pageDots: true)) }

    /// A list without page dots under it (items pages, editors, pushed
    /// settings lists): full screen with the system edges too.
    func fullScreenList(pageDots: Bool) -> some View { modifier(FullScreenList(pageDots: pageDots)) }

    /// The system's soft scroll edge effect at the top and bottom, where
    /// the SDK and the OS have it (watchOS 26); nothing hand-rolled.
    @ViewBuilder
    func systemScrollEdges() -> some View {
        #if compiler(>=6.2)
        if #available(watchOS 26.0, *) {
            scrollEdgeEffectStyle(.soft, for: [.top, .bottom])
        } else {
            self
        }
        #else
        self
        #endif
    }
}
