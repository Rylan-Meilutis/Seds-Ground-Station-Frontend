import SwiftUI
import WatchCore

/// The Actions tab: always there, with every watch action of the station
/// the user has not hidden (Settings › Actions), grouped and ordered like
/// the phone's Actions tab (the phone sends them that way). One this
/// account cannot send (not signed in, no permission), or that the station
/// disables now, is shown disabled with a short reason; the longer notes
/// are in Settings › Actions. Six per screen in a 2 x 3 grid that never
/// scrolls; more actions, or the next section, are on the next screen
/// (vertical paging, Digital Crown or swipe). Each button has the confirm
/// step of `ActionsGrid`. Logic: WatchCore `actionGridPages`.
struct ActionsPage: View {
    let page: Page
    /// This tab is on screen.
    let visible: Bool

    @State private var selection = 0

    var body: some View {
        let screens = actionGridPages(page.actions)
        Group {
            if screens.isEmpty {
                // Nothing to list yet; why is in Settings › Actions.
                VStack(spacing: 4) {
                    Text(page.title).font(.headline)
                    Text("No actions · see Settings")
                        .font(.footnote)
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
