import SwiftUI
import WatchCore

/// Top level: a few horizontal tabs, each scrolling or paging vertically.
/// Dashboard first (the landing tab: state, T-clock, link, alerts and the
/// highlighted data and actions), Data (every items page as a card), then
/// the other pages chosen in the watch settings in their order (Actions,
/// Cycle, Recovery, Voice), Search while it runs, Settings last. Settings
/// is never selected automatically. Until the watch is synced (WatchCore
/// `WatchSetup`) none of these: one page that says what is missing.
struct RootView: View {
    static let statusTag = "__status"
    static let dataTag = "__data"
    static let settingsTag = "__settings"

    @EnvironmentObject private var link: PhoneLink
    @EnvironmentObject private var location: LocationService
    @EnvironmentObject private var voice: VoiceSession
    @EnvironmentObject private var search: SearchModel
    @Environment(\.scenePhase) private var scenePhase
    static let searchTag = "__search"
    @State private var selection = RootView.statusTag
    /// Push-to-talk opened from the complication while no voice page is enabled.
    @State private var voiceSheet = false
    /// DEBUG builds: the tab `GS26_DEBUG_TAB` asks for, until it is opened
    /// (`DebugLaunch`); always nil in a release build.
    @State private var debugTab = DebugLaunch.tab

    /// Not synced yet (WatchCore `WatchSetup`): the one page saying what is
    /// missing, no other tab and no page dots. Rechecked every second and
    /// whenever data arrives.
    @State private var setup: WatchSetup? = .openPhoneApp

    var body: some View {
        content
        .onAppear(perform: refreshSetup)
        .onReceive(Timer.publish(every: 1, on: .main, in: .common).autoconnect()) { _ in refreshSetup() }
        .onChange(of: link.phoneReceivedAtMs) { refreshSetup() }
        .onChange(of: setup) {
            // Sync lost: the next time the tabs appear they start on the
            // Dashboard, whatever tab was open (never on Settings).
            if setup != nil { selection = Self.statusTag }
        }
        // Complication / Smart Stack widget: gs26://voice opens push-to-talk and joins.
        .onOpenURL { url in
            guard url.scheme == "gs26", url.host == "voice" else { return }
            if let page = link.pages.first(where: { $0.pageKind == .voice }) {
                selection = page.id
            } else {
                voiceSheet = true
            }
            voice.join()
        }
        .sheet(isPresented: $voiceSheet) { VoicePage() }
        #if DEBUG
        // Screenshot audits: open the tab named in the launch environment
        // as soon as it exists (DebugLaunch, README "Debug launch hook").
        .onChange(of: tabOrder, initial: true) {
            guard let want = debugTab,
                  let tag = DebugLaunch.rootTag(want, pages: tabPages, searchShown: searchShown)
            else { return }
            selection = tag
            debugTab = nil
        }
        #endif
        .onChange(of: link.pages.map(\.id)) {
            // A page that disappeared (disabled in settings) falls back to
            // Status, never to Settings.
            let fixed = [Self.statusTag, Self.dataTag, Self.searchTag, Self.settingsTag]
            if !fixed.contains(selection) && !tabPages.contains(where: { $0.id == selection }) {
                selection = Self.statusTag
            }
        }
        .onChange(of: scenePhase, initial: true) {
            // Going to the background locks the watch's actions (WatchCore `ActionsLock`).
            if scenePhase == .background { link.direct.lockActions() }
            syncPresence()
            updateLocation()
        }
        // A voice call keeps the app (and so the link) running wrist down.
        .onChange(of: voice.joined) { syncPresence() }
        // Recovery search: every fix, also with the wrist down while sharing.
        // Background updates end as soon as this watch no longer records
        // (the user stopped, or the phone reports the search ended).
        .onAppear { [weak search, weak link, weak location] in
            location?.onFix = { [weak search, weak link, weak location] fix in
                guard let search, let link, let location else { return }
                guard search.recording(link) else {
                    if location.background { location.stop() }
                    return
                }
                search.record(fix, link: link)
            }
        }
        .onChange(of: selection, initial: true) {
            link.setPage(pageName(selection))
            updateLocation()
        }
        .onChange(of: link.settings?.power) {
            updateLocation()
            link.updateDirectPolling()
        }
        // Recovery search: record and relay while opted in (SearchPage).
        .onReceive(Timer.publish(every: 2, on: .main, in: .common).autoconnect()) { _ in
            search.tick(link: link, location: location.location)
            updateLocation()
            syncPresence()
        }
    }

    @ViewBuilder private var content: some View {
        if let setup {
            SetupPage(setup: setup)
        } else {
            TabView(selection: $selection) {
                DashboardTab(visible: selection == Self.statusTag).tag(Self.statusTag)
                DataTab(visible: selection == Self.dataTag).tag(Self.dataTag)
                ForEach(tabPages) { page in
                    PageContainer(page: page, visible: selection == page.id, turnPage: turnPage).tag(page.id)
                }
                if searchShown {
                    SearchPage().tag(Self.searchTag)
                }
                SettingsView().tag(Self.settingsTag)
            }
            .tabViewStyle(.page)
        }
    }

    private func refreshSetup() {
        let next = link.setup(nowMs: currentTimeMs())
        if next != setup { setup = next }
    }

    /// The Search tab is there while the recovery search runs or this watch
    /// still has track points to hand over.
    /// Not on the phone's offline data (no ground station to share with)
    /// unless this watch is sharing right now (WatchCore `searchSectionShown`).
    private var searchShown: Bool {
        searchSectionShown(active: link.phoneSnapshot?.search?.active == true,
                           pending: !search.recorder.pending.isEmpty,
                           recording: search.recording(link),
                           offline: isOfflineData(link.snapshot))
    }

    /// Every tab's tag in pager order.
    private var tabOrder: [String] {
        var order: [String] = [Self.statusTag, Self.dataTag] + tabPages.map(\.id)
        if searchShown { order.append(Self.searchTag) }
        order.append(Self.settingsTag)
        return order
    }

    /// A page change a page asks for itself (an edge swipe on the compass
    /// map, whose drag the pager does not see): -1 previous, +1 next.
    private func turnPage(_ step: Int) {
        guard let next = MapDrag.page(tabOrder, from: selection, step: step) else { return }
        withAnimation { selection = next }
    }

    /// Pages with a tab of their own (WatchCore `tabPages`): everything but
    /// the dashboard and the items pages (those are the Dashboard and Data
    /// tabs). The Actions tab is always there unless the user switched it off
    /// or the data is the phone's offline data: before the phone's first
    /// snapshot, or from a phone that sent none, it is a placeholder that
    /// fills in when the actions arrive.
    private var tabPages: [Page] {
        WatchCore.tabPages(link.pages, actionsWanted: link.settings?.pageEnabled(actionsPageId) ?? true,
                           offline: isOfflineData(link.snapshot))
    }

    /// Keeps the link up on screen (also wrist down, Always On) and while a
    /// voice call or a shared search track runs the app in the background.
    /// watchOS keeps the app frontmost with the wrist down for the "Return
    /// to Clock" time (Watch app › General › Return to Clock › GS26; up to
    /// an hour); after that only voice or search sharing keeps it running.
    private func syncPresence() {
        let presence: PhoneLink.Presence
        switch scenePhase {
        case .active: presence = .active
        case .inactive: presence = .inactive
        default: presence = .background
        }
        link.setPresence(presence, backgroundWork: voice.joined || search.recording(link))
    }

    private func pageName(_ tag: String) -> String {
        switch tag {
        case Self.statusTag: return "dashboard"
        case Self.dataTag: return "data"
        case Self.settingsTag: return "settings"
        case Self.searchTag: return "search"
        default: return tag
        }
    }

    /// Location and heading run only while the compass page is on screen,
    /// or while this watch shares its recovery search track. Sharing keeps
    /// location running with the wrist down (background location updates,
    /// started here while the app is in front); nothing else does.
    private func updateLocation() {
        let page = link.pages.first { $0.id == selection }
        let recovery = link.settings?.power == .recovery
        if search.recording(link) {
            if scenePhase == .active || location.background {
                location.start(recovery: recovery, background: true)
            }
        } else if scenePhase == .active, page?.pageKind == .compass {
            location.start(recovery: recovery)
        } else {
            location.stop()
        }
    }
}

struct StatusLineView: View {
    let line: StatusLine
    let systemImage: String

    var body: some View {
        Label {
            Text(line.text)
                .font(.footnote)
                .lineLimit(3)
                .minimumScaleFactor(0.8)
                .fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: systemImage).foregroundStyle(line.tone.color)
        }
    }
}

/// One page with a tab of its own, with the status banners on top. The
/// Actions tab has no banners: its six buttons fill the screen, and each
/// button already says when the link or the station stops it.
struct PageContainer: View {
    let page: Page
    let visible: Bool
    /// Changes page by -1 / +1 (the compass map's edge swipe).
    var turnPage: (Int) -> Void = { _ in }

    var body: some View {
        if page.pageKind == .actions {
            ActionsPage(page: page, visible: visible)
        } else if page.pageKind == .compass {
            // The map runs edge to edge, under the banners and the buttons.
            CompassPage(visible: visible, actions: page.actions, turnPage: turnPage)
        } else {
            VStack(spacing: 2) {
                StatusBanners()
                switch page.pageKind {
                case .items: ItemsPage(page: page)
                case .cycle: CyclePage(visible: visible)
                case .compass: EmptyView()
                case .voice: VoicePage()
                case .dashboard, .actions, .unknown: UnknownPage(page: page)
                }
                // Opt-in page actions stay pinned below the content.
                if !page.actions.isEmpty {
                    ActionsRow(actions: page.actions, active: visible)
                }
            }
        }
    }
}

struct StatusBanners: View {
    @EnvironmentObject private var link: PhoneLink

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let status = link.connectionStatus(nowMs: currentTimeMs(context.date))
            VStack(spacing: 2) {
                if isOfflineData(link.snapshot) {
                    Banner(text: ConnectionStatus.offlineDataText, color: .orange)
                } else if let station = status.station, station.tone != .ok {
                    Banner(text: station.text, color: station.tone.color)
                }
                if status.phone.tone == .alert || status.phone.tone == .warn {
                    Banner(text: status.phone.text, color: status.phone.tone.color)
                }
                if let direct = status.direct, direct.tone == .alert {
                    Banner(text: direct.text, color: direct.tone.color)
                }
            }
        }
    }
}

struct Banner: View {
    let text: String
    let color: Color

    var body: some View {
        Text(text)
            .font(.caption2.weight(.semibold))
            .multilineTextAlignment(.center)
            .lineLimit(2)
            .minimumScaleFactor(0.8)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 2)
            .background(color.opacity(0.85), in: RoundedRectangle(cornerRadius: 6))
    }
}

struct UnknownPage: View {
    let page: Page

    var body: some View {
        VStack(spacing: 6) {
            Text(page.title).font(.headline)
            Text("Update the watch app")
                .font(.footnote)
                .multilineTextAlignment(.center)
                .foregroundStyle(.secondary)
        }
        .frame(maxHeight: .infinity)
    }
}

extension Level {
    var color: Color {
        switch self {
        case .normal: return .primary
        case .warn: return .yellow
        case .alert: return .red
        case .unknown: return .secondary
        }
    }
}

extension StatusTone {
    var color: Color {
        switch self {
        case .ok: return .green
        case .waiting: return .gray
        case .warn: return .orange
        case .alert: return .red
        }
    }
}
