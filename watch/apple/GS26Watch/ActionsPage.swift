import SwiftUI
import WatchCore

/// The Actions tab: always there, with every watch action of the station
/// the user has not hidden (Settings › Actions), grouped and ordered like
/// the phone's Actions tab (the phone sends them that way). One this
/// account cannot send (not signed in, no permission), or that the station
/// disables now, is shown dimmed; tapping it shows the reason in the
/// confirm step (Confirm disabled), and the longer notes are in Settings ›
/// Actions. Each button is the name on one line in a fixed-height row.
/// Six per screen in a 2 x 3 grid that never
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
        VStack(spacing: 2) {
            // The watch's own Actions switch, above the grid: a deliberate
            // tap and a confirmation, never the crown (the crown pages the grid).
            ActionsSwitchButton()
            content(screens)
        }
        .onChange(of: screens.count) {
            if selection >= screens.count { selection = 0 }
        }
    }

    @ViewBuilder
    private func content(_ screens: [ActionGridPage]) -> some View {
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
    }
}

/// "Actions on" / "Actions off": the watch's own switch (WatchCore
/// `ActionsSwitch`), stored on the watch, never synced; off on first
/// launch. Off greys out every action button on the watch and
/// `DirectLink.send` refuses every command until it is turned on here.
struct ActionsSwitchButton: View {
    @EnvironmentObject private var link: PhoneLink
    @State private var asking = false

    var body: some View {
        let on = link.direct.actionsEnabled
        let prompt = actionsSwitchPrompt(turningOn: !on)
        Button {
            asking = true
        } label: {
            Label(on ? "Actions on" : actionsOffNote, systemImage: on ? "checkmark.shield" : "lock.fill")
                .font(.caption2.weight(.semibold))
                .lineLimit(1)
                .frame(maxWidth: .infinity)
        }
        .buttonStyle(.bordered)
        .tint(on ? .green : .orange)
        .frame(height: 26)
        .accessibilityLabel(on ? "Watch actions are on" : "Watch actions are off")
        .accessibilityHint(prompt.title)
        .confirmationDialog(prompt.title, isPresented: $asking, titleVisibility: .visible) {
            Button(prompt.button, role: on ? .destructive : nil) { link.direct.setActionsEnabled(!on) }
            Button("Cancel", role: .cancel) {}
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
