import SwiftUI
import WatchKit
import WatchCore

/// The Actions tab: always there, with every watch action of the station
/// the user has not hidden (Settings › Actions), grouped and ordered like
/// the phone's Actions tab (the phone sends them that way). One this
/// account cannot send (not signed in, no permission), or that the station
/// disables now, is shown dimmed; tapping it shows the reason in the
/// confirm step (Confirm disabled). Each screen has its header (the lock
/// glyph and the section title) in the strip left of the time, where the
/// screen was empty, and the buttons filling everything under the time,
/// the full width, down to just above the page dots. One page indicator:
/// the system's vertical dots (watchOS cannot move or hide them; they are
/// drawn over the grid's right edge), no "n/m" counter. Every screen on
/// one watch has the same two-column grid: 2 x 3 where its rows hold two
/// lines of a name (41-49 mm), else 2 x 2 (WatchCore `ActionGridArea`);
/// names wrap at spaces, and only one that still does not fit shrinks
/// slightly. A short last screen has fewer, taller rows down to the page
/// dots; an odd last button spans both columns (full width, same row
/// height); a lone Abort is one large full-width button, not the whole
/// screen. More actions, or the next section, are on the next screen
/// (vertical paging, Digital Crown or swipe). Each button has the confirm
/// step of `ActionsGrid`.
///
/// No navigation bar or toolbar: the lock glyph and the title sit beside
/// the time, so no row is spent on them and they never cover or are
/// covered by the content (WatchCore `ActionsTabLayout.apple`,
/// `ActionsLockTests`). The title shrinks slightly, then is cut short,
/// never into the time (40 mm leaves it about 53 pt). The tab ignores the safe
/// area and lays out from the screen's edges (`AppleWatchChrome.screenTop`,
/// `screenBottom`): inside the root pager SwiftUI reports a safe area far
/// larger than the time and the page dots take, which shrank the grid.
/// Text has fixed point sizes, so no Dynamic Type size moves anything.
/// Logic: WatchCore `actionGridPages(_:area:)`, `ActionGridLayout`,
/// `ActionsLock`.
///
/// DEBUG builds: `GS26_DEBUG_SUB=<n>` in the launch environment opens the
/// n-th screen (0-based) when the tab first appears (`DebugLaunch`).
struct ActionsPage: View {
    let page: Page
    /// This tab is on screen.
    let visible: Bool

    @State private var selection = DebugLaunch.actionsScreen ?? 0

    var body: some View {
        // The whole screen: the header beside the time, the buttons from
        // under the time to above the page dots, measured from the screen's
        // edges (WatchCore `AppleWatchChrome`), never from the safe area.
        GeometryReader { _ in
            let bounds = WKInterfaceDevice.current().screenBounds
            let screen = CompassScreen(width: Double(bounds.width), height: Double(bounds.height), round: false,
                                       safeTop: 0, safeBottom: 0)
            let screens = actionGridPages(page.actions, area: ActionsTabLayout.area(screen: screen))
            content(screens, screen: screen)
                .onChange(of: screens.count) {
                    if selection >= screens.count { selection = 0 }
                }
        }
        .ignoresSafeArea()
    }

    @ViewBuilder
    private func content(_ screens: [ActionGridPage], screen: CompassScreen) -> some View {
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
            ActionScreen(screen: screens[0], count: 1, active: visible, device: screen)
        } else {
            TabView(selection: $selection) {
                ForEach(screens) { item in
                    ActionScreen(screen: item, count: screens.count, active: visible && selection == item.id,
                                 device: screen)
                        .tag(item.id)
                }
            }
            .tabViewStyle(.verticalPage)
            .ignoresSafeArea()
        }
    }
}

/// The lock glyph (WatchCore `ActionsLock`) at the start of the header:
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

/// One screen (WatchCore `ActionsTabLayout.apple`, the same rectangles):
/// the header (the lock glyph, then the section title) in the strip left of
/// the time, then the watch's grid filling everything from under the time,
/// the full width, down to just above the page dots. `device` is the whole
/// screen (the tab ignores the safe area). Several screens show only the
/// system's vertical page dots, no counter.
struct ActionScreen: View {
    let screen: ActionGridPage
    let count: Int
    let active: Bool
    let device: CompassScreen

    var body: some View {
        let layout = ActionsTabLayout.apple(screen: device, count: screen.actions.count, screens: count,
                                            shape: screen.shape)
        let header = layout.header
        let grid = layout.grid
        let titleText = layout.titleText(screen.title)
        ZStack(alignment: .topLeading) {
            HStack(spacing: CGFloat(ActionsTabLayout.lockGap)) {
                ActionsLockButton()
                // WatchCore's size and lines (`ActionHeaderText`); the small
                // scale factor only covers a text measure a little off the estimate.
                Text(screen.title)
                    .font(.system(size: CGFloat(ActionTileMetrics.titleFontSize * titleText.scale), weight: .semibold))
                    .lineLimit(titleText.lines)
                    .minimumScaleFactor(0.9)
                    .truncationMode(.tail)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .frame(width: CGFloat(header.width), height: CGFloat(header.height))
            .offset(x: CGFloat(header.x), y: CGFloat(header.y))
            ActionsGrid(actions: screen.actions, shape: screen.shape, active: active)
                .frame(width: CGFloat(grid.width), height: CGFloat(grid.height))
                .offset(x: CGFloat(grid.x), y: CGFloat(grid.y))
        }
        // A vertical page TabView may hand its pages the safe area again:
        // the screen's own edges hold here too.
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .ignoresSafeArea()
    }
}
