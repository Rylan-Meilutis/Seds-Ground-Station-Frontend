import SwiftUI
import WatchKit
import WatchCore

/// The Actions tab: always there, with every watch action of the station
/// the user has not hidden (Settings › Actions), grouped and ordered like
/// the phone's Actions tab (the phone sends them that way). One this
/// account cannot send (not signed in, no permission), or that the station
/// disables now, is shown dimmed; tapping it shows the reason in the
/// confirm step (Confirm disabled). Each screen has the title row (the lock
/// glyph, the section title, "n/m" when there are several screens) and the
/// buttons filling the rest down to just above the page dots. Each section
/// gets the grid with the most buttons per screen (2 x 3, 2 x 2, then
/// full-width 1 x 3, 1 x 2) in which every one of its names fits whole at
/// the fixed font size on this watch (WatchCore `ActionGridArea`); a lone
/// Abort is one large full-width button, not the whole screen. More
/// actions, or the next section, are on the next screen (vertical paging,
/// Digital Crown or swipe). Each button has the confirm step of
/// `ActionsGrid`.
///
/// No navigation bar or toolbar: the lock glyph is at the start of the title
/// row, the first row under the time, so no row is spent on it alone and it
/// never covers or is covered by the content (WatchCore
/// `ActionsTabLayout.apple`, `ActionsLockTests`). Text has fixed point sizes,
/// so no Dynamic Type size moves anything. Logic: WatchCore
/// `actionGridPages(_:area:)`, `ActionGridLayout`, `ActionsLock`.
struct ActionsPage: View {
    let page: Page
    /// This tab is on screen.
    let visible: Bool

    @State private var selection = 0

    var body: some View {
        // The safe area as the root pager gives it; the title row starts
        // below the time and the buttons end above the page dots even where
        // those reach past it (WatchCore `AppleWatchChrome`).
        GeometryReader { geo in
            let insets = geo.safeAreaInsets
            let bounds = WKInterfaceDevice.current().screenBounds
            let screen = CompassScreen(width: Double(bounds.width), height: Double(bounds.height), round: false,
                                       safeTop: Double(insets.top), safeBottom: Double(insets.bottom))
            let edges = ActionsTabLayout.bounds(screen: screen)
            let chrome = EdgeInsets(top: CGFloat(max(0, edges.top - Double(insets.top))), leading: 0,
                                    bottom: CGFloat(max(0, screen.height - edges.bottom - Double(insets.bottom))),
                                    trailing: 0)
            let screens = actionGridPages(page.actions, area: ActionsTabLayout.area(screen: screen))
            content(screens, chrome: chrome)
                .onChange(of: screens.count) {
                    if selection >= screens.count { selection = 0 }
                }
        }
    }

    @ViewBuilder
    private func content(_ screens: [ActionGridPage], chrome: EdgeInsets) -> some View {
        if screens.isEmpty {
            // Nothing to list yet; why is in Settings › Actions.
            VStack(spacing: 4) {
                Text(page.title).font(.system(size: 15, weight: .semibold))
                Text("No actions · see Settings")
                    .font(.system(size: 13))
                    .foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if screens.count == 1 {
            ActionScreen(screen: screens[0], count: 1, active: visible, chrome: chrome)
        } else {
            TabView(selection: $selection) {
                ForEach(screens) { screen in
                    ActionScreen(screen: screen, count: screens.count, active: visible && selection == screen.id,
                                 chrome: chrome)
                        .tag(screen.id)
                }
            }
            .tabViewStyle(.verticalPage)
        }
    }
}

/// The lock glyph (WatchCore `ActionsLock`) at the start of the title row:
/// closed and orange while locked, open and green while unlocked. A tap
/// while locked asks "Unlock actions?"; a tap while unlocked locks at once.
/// Never the crown (the crown pages the grid).
struct ActionsLockButton: View {
    @EnvironmentObject private var link: PhoneLink
    @State private var asking = false

    var body: some View {
        let unlocked = link.direct.actionsUnlocked
        Button {
            if unlocked { link.direct.lockActions() } else { asking = true }
        } label: {
            Image(systemName: unlocked ? "lock.open.fill" : "lock.fill")
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(unlocked ? Color.green : Color.orange)
                .frame(width: CGFloat(ActionTileMetrics.titleHeight), height: CGFloat(ActionTileMetrics.titleHeight))
                .background(Circle().fill((unlocked ? Color.green : Color.orange).opacity(0.25)))
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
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

/// One screen: the title row (the lock glyph, the section title, "n/m" at
/// its end when there are several screens), then the section's grid filling
/// the rest down to just above the page dots (WatchCore
/// `ActionsTabLayout.apple`). `chrome` keeps it below the time and above the
/// page dots where they reach past the safe area. Beside the vertical page
/// indicator the content keeps `AppleWatchChrome` insets.
struct ActionScreen: View {
    let screen: ActionGridPage
    let count: Int
    let active: Bool
    let chrome: EdgeInsets

    var body: some View {
        let paged = count > 1
        VStack(spacing: 3) {
            HStack(spacing: CGFloat(ActionsTabLayout.lockGap)) {
                ActionsLockButton()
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
            ActionsGrid(actions: screen.actions, shape: screen.shape, active: active)
        }
        .padding(.leading, CGFloat(paged ? AppleWatchChrome.pagedLeadingInset : ActionTileMetrics.screenMargin))
        .padding(.trailing, CGFloat(paged ? AppleWatchChrome.verticalDotsInset : ActionTileMetrics.screenMargin))
        // Below the time, above the root pager's dots.
        .padding(.top, chrome.top)
        .padding(.bottom, chrome.bottom)
    }
}
