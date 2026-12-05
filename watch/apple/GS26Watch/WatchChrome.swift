import SwiftUI
import WatchCore

/// Height kept free above the horizontal page dots of the root TabView.
let pageDotsInset: CGFloat = 14

/// Keeps a tab's scrolling content clear of the system chrome: nothing draws
/// behind the time and title at the top (an opaque navigation bar where
/// there is one; the content is clipped to the safe area) or behind the page
/// dots at the bottom, where the list fades out (`scrollFade`).
struct ClearOfWatchChrome: ViewModifier {
    func body(content: Content) -> some View {
        content
            .toolbarBackground(Color.black, for: .navigationBar)
            .toolbarBackground(.visible, for: .navigationBar)
            .scrollFade()
            .padding(.bottom, pageDotsInset)
            .clipped()
    }
}

/// The bottom edge of every scrolling watch list (WatchCore `ScrollFade`,
/// docs/watch-companion.md "Scrolling lists"): the last 12 pt fade the
/// content out, so the last visible row is never cut through its text at
/// the edge ("Connected to", "Altitude" in the 4343920 check), and the
/// list scrolls 12 pt further so its last row comes clear of the fade.
struct ScrollFadeMask: ViewModifier {
    func body(content: Content) -> some View {
        content
            .contentMargins(.bottom, CGFloat(ScrollFade.fadeHeight), for: .scrollContent)
            .mask {
                GeometryReader { geo in
                    let height = Double(geo.size.height)
                    LinearGradient(stops: [
                        .init(color: .black, location: 0),
                        .init(color: .black, location: CGFloat(ScrollFade.opaqueUntil(height: height))),
                        .init(color: .clear, location: 1),
                    ], startPoint: .top, endPoint: .bottom)
                }
            }
    }
}

extension View {
    func clearOfWatchChrome() -> some View { modifier(ClearOfWatchChrome()) }

    /// The bottom fade alone, for a list that keeps no room for page dots.
    func scrollFade() -> some View { modifier(ScrollFadeMask()) }
}
