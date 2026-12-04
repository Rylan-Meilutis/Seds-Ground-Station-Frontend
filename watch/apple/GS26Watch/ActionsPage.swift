import SwiftUI
import WatchCore

/// The Actions tab: always there, with every watch action of the station
/// the user has not hidden (Settings › Actions), grouped and ordered like
/// the phone's Actions tab (the phone sends them that way). One this
/// account cannot send (not signed in, no permission), or that the station
/// disables now, is shown dimmed; tapping it shows the reason in the
/// confirm step (Confirm disabled). Each screen has the section title (and
/// "n/m" when there are several screens) and up to six buttons filling the
/// rest (a lone Abort takes it all); more actions, or the next section, are
/// on the next screen (vertical paging, Digital Crown or swipe). Each button
/// has the confirm step of `ActionsGrid`.
///
/// The lock glyph sits in the top-leading toolbar slot, in the row of the
/// time, so it never covers or is covered by the content (WatchCore
/// `ActionsTabLayout.apple`, `ActionsLockTests`). Text has fixed point sizes,
/// so no Dynamic Type size moves anything. Logic: WatchCore
/// `actionGridPages`, `ActionGridLayout`, `ActionsLock`.
struct ActionsPage: View {
    let page: Page
    /// This tab is on screen.
    let visible: Bool

    @State private var selection = 0

    var body: some View {
        let screens = actionGridPages(page.actions)
        NavigationStack {
            content(screens)
                .toolbar {
                    ToolbarItem(placement: .topBarLeading) { ActionsLockButton() }
                }
        }
        .onChange(of: screens.count) {
            if selection >= screens.count { selection = 0 }
        }
    }

    @ViewBuilder
    private func content(_ screens: [ActionGridPage]) -> some View {
        if screens.isEmpty {
            // Nothing to list yet; why is in Settings › Actions.
            VStack(spacing: 4) {
                Text(page.title).font(.system(size: 15, weight: .semibold))
                Text("No actions · see Settings")
                    .font(.system(size: 13))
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

/// The lock glyph (WatchCore `ActionsLock`): closed and orange while
/// locked, open and green while unlocked. A tap while locked asks "Unlock
/// actions?"; a tap while unlocked locks at once. Never the crown (the
/// crown pages the grid).
struct ActionsLockButton: View {
    @EnvironmentObject private var link: PhoneLink
    @State private var asking = false

    var body: some View {
        let unlocked = link.direct.actionsUnlocked
        Button {
            if unlocked { link.direct.lockActions() } else { asking = true }
        } label: {
            Image(systemName: unlocked ? "lock.open.fill" : "lock.fill")
                .foregroundStyle(unlocked ? Color.green : Color.orange)
        }
        .accessibilityLabel(unlocked ? "Actions unlocked" : "Actions locked")
        .accessibilityHint(unlocked ? "Locks the watch's actions" : UnlockPrompt.title)
        .unlockActionsPrompt(isPresented: $asking) { link.direct.unlockActions() }
    }
}

/// "Unlock actions?": one line on when it locks again, then Unlock and
/// Cancel. Shown by the lock glyph and by a locked button (which then opens
/// its confirm step).
struct UnlockActionsSheet: View {
    let unlock: () -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        ScrollView {
            VStack(spacing: 6) {
                Image(systemName: "lock.fill").foregroundStyle(.orange)
                Text(UnlockPrompt.title)
                    .font(.system(size: 16, weight: .bold))
                    .multilineTextAlignment(.center)
                Text(UnlockPrompt.detail)
                    .font(.system(size: 12))
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                Button {
                    unlock()
                    dismiss()
                } label: {
                    Text(UnlockPrompt.button).font(.system(size: 15, weight: .bold)).frame(maxWidth: .infinity)
                }
                .tint(.orange)
                Button("Cancel", role: .cancel) { dismiss() }
            }
        }
    }
}

extension View {
    /// Presents `UnlockActionsSheet`; `unlock` runs when the user unlocks.
    func unlockActionsPrompt(isPresented: Binding<Bool>, unlock: @escaping () -> Void) -> some View {
        sheet(isPresented: isPresented) { UnlockActionsSheet(unlock: unlock) }
    }
}

/// One screen: the section title (with "n/m" at its end when there are
/// several screens), then up to six buttons filling the rest. Beside the
/// vertical page indicator the content keeps `AppleWatchChrome` insets.
struct ActionScreen: View {
    let screen: ActionGridPage
    let count: Int
    let active: Bool

    var body: some View {
        let paged = count > 1
        VStack(spacing: 3) {
            HStack(spacing: 4) {
                Text(screen.title)
                    .font(.system(size: 13, weight: .semibold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                    .truncationMode(.tail)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if paged {
                    Text("\(screen.id + 1)/\(count)")
                        .font(.system(size: 12).monospacedDigit())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .minimumScaleFactor(0.7)
                        .frame(width: CGFloat(ActionsTabLayout.counterWidth), alignment: .trailing)
                }
            }
            .frame(height: CGFloat(ActionTileMetrics.titleHeight))
            ActionsGrid(actions: screen.actions, fixedRows: actionsPerGridPage / 2, active: active)
        }
        .padding(.leading, CGFloat(paged ? AppleWatchChrome.pagedLeadingInset : ActionTileMetrics.screenMargin))
        .padding(.trailing, CGFloat(paged ? AppleWatchChrome.verticalDotsInset : ActionTileMetrics.screenMargin))
        // Clear of the root pager's dots.
        .padding(.bottom, pageDotsInset)
    }
}
