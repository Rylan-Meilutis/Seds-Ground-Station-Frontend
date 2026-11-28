import SwiftUI
import WatchCore

/// The Actions tab: every watch action the station offers this account,
/// grouped and ordered like the phone's Actions tab (the phone sends them
/// that way). Six per screen in a 2 x 3 grid that never scrolls; more
/// actions, or the next section, are on the next screen (vertical paging,
/// Digital Crown or swipe). Each button has the confirm step of
/// `ActionsGrid`. Logic: WatchCore `actionGridPages`.
struct ActionsPage: View {
    let page: Page
    /// This tab is on screen.
    let visible: Bool

    @State private var selection = 0

    var body: some View {
        let screens = actionGridPages(page.actions)
        Group {
            if screens.isEmpty {
                VStack(spacing: 6) {
                    Text(page.title).font(.headline)
                    Text("The station offers no watch actions for your account, or the list has not arrived yet.")
                        .font(.footnote)
                        .multilineTextAlignment(.center)
                        .foregroundStyle(.secondary)
                }
                .frame(maxHeight: .infinity)
            } else if screens.count == 1 {
                ActionScreen(screen: screens[0], count: 1, active: visible)
            } else {
                TabView(selection: $selection) {
                    ForEach(screens) { screen in
                        ActionScreen(screen: screen, count: screens.count, active: visible && selection == screen.id)
                            .tag(screen.id)
                    }
                }
                .tabViewStyle(.verticalPage)
            }
        }
        .onChange(of: screens.count) {
            if selection >= screens.count { selection = 0 }
        }
    }
}

/// One screen: the section title and up to six buttons.
struct ActionScreen: View {
    let screen: ActionGridPage
    let count: Int
    let active: Bool

    var body: some View {
        VStack(spacing: 3) {
            HStack {
                Text(screen.title)
                    .font(.caption2.weight(.semibold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                Spacer(minLength: 2)
                if count > 1 {
                    Text("\(screen.id + 1)/\(count)")
                        .font(.caption2.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            }
            ActionsGrid(actions: screen.actions, fixedRows: actionsPerGridPage / 2, active: active)
        }
    }
}
