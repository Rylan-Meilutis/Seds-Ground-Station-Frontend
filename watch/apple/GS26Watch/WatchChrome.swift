import SwiftUI

/// Height kept free above the horizontal page dots of the root TabView.
let pageDotsInset: CGFloat = 14

/// Keeps a tab's scrolling content clear of the system chrome: nothing draws
/// behind the time and title at the top (an opaque navigation bar where
/// there is one; the content is clipped to the safe area) or behind the page
/// dots at the bottom.
struct ClearOfWatchChrome: ViewModifier {
    func body(content: Content) -> some View {
        content
            .toolbarBackground(Color.black, for: .navigationBar)
            .toolbarBackground(.visible, for: .navigationBar)
            .padding(.bottom, pageDotsInset)
            .clipped()
    }
}

extension View {
    func clearOfWatchChrome() -> some View { modifier(ClearOfWatchChrome()) }
}
