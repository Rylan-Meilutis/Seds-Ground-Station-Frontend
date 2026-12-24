import SwiftUI
import WatchCore

/// The landing tab, scrolling vertically through cards: flight state,
/// T-clock and the link; alerts (only when there are any, and only the
/// flagged items: the link lines are the first card's); the highlighted
/// data and actions (no actions on the phone's offline data). The highlights are the user's (watch settings
/// `dashboard` page) or, until they arrange their own, the station's
/// defaults. Touch and hold (or "Edit dashboard") to rearrange.
struct DashboardTab: View {
    /// This tab is on screen.
    let visible: Bool

    @EnvironmentObject private var link: PhoneLink
    @State private var editing = false

    var body: some View {
        let page = link.shownPages.first { $0.pageKind == .dashboard }
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let now = currentTimeMs(context.date)
            let elapsed = link.elapsedMs(nowMs: now)
            ScrollView {
                VStack(spacing: 6) {
                    StatusCard(nowMs: now)
                    AlertsCard()
                    if let page, !page.items.isEmpty {
                        Card("Highlights") {
                            ForEach(page.items, id: \.self) { id in
                                ItemRow(label: link.snapshot?.label(forItem: id) ?? id,
                                        item: link.snapshot?.items[id], elapsedMs: elapsed)
                            }
                        }
                    }
                    if let page, !page.actions.isEmpty {
                        Card("Actions") {
                            ActionsGrid(actions: page.actions, active: visible)
                        }
                    }
                    if page != nil {
                        Button {
                            editing = true
                        } label: {
                            Label("Edit dashboard", systemImage: "square.and.pencil")
                        }
                        .font(.footnote)
                    }
                }
            }
            .fullScreenList()
        }
        .onLongPressGesture(minimumDuration: 0.6) {
            if page != nil { editing = true }
        }
        .sheet(isPresented: $editing) { DashboardEditor() }
    }
}

/// A rounded card with an optional small title.
struct Card<Content: View>: View {
    let title: String?
    let content: Content

    init(_ title: String? = nil, @ViewBuilder content: () -> Content) {
        self.title = title
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if let title {
                Text(title)
                    .font(.caption2.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
            content
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(8)
        .background(Color.gray.opacity(0.18), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
}

/// Flight state, T-clock, the data path ("Via phone" or "Direct to GS"),
/// the station connection and direct-link trouble.
struct StatusCard: View {
    let nowMs: Int64

    @EnvironmentObject private var link: PhoneLink

    var body: some View {
        let status = link.connectionStatus(nowMs: nowMs)
        let elapsed = link.elapsedMs(nowMs: nowMs)
        Card {
            if isOfflineData(link.snapshot) {
                // First on the page: the banner and what to do about it.
                Banner(text: ConnectionStatus.offlineDataText, color: .orange)
                Text(WatchSetup.connectStation.text)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let snap = link.snapshot {
                ForEach(["flight_state", "t_clock"], id: \.self) { id in
                    if let item = snap.items[id] {
                        ItemRow(label: snap.label(forItem: id), item: item, elapsedMs: elapsed)
                    }
                }
            }
            StatusLineView(line: status.phone, systemImage: link.route(nowMs: nowMs) == .direct ? "wifi" : "iphone")
            // Offline data: the banner above says it; not the same line again.
            if !isOfflineData(link.snapshot), let station = status.station {
                StatusLineView(line: station, systemImage: "antenna.radiowaves.left.and.right")
            }
            if let direct = status.direct {
                // The warning glyph only for a problem; "Contacting GS
                // directly…" is waiting, not an error.
                StatusLineView(line: direct,
                               systemImage: direct.tone == .alert || direct.tone == .warn ? "wifi.exclamationmark" : "wifi")
            }
        }
    }
}

/// Items the phone flags at alert or warn level. Nothing at all while there
/// are none. The link lines are the status card's (or the setup page's),
/// never repeated here.
struct AlertsCard: View {
    @EnvironmentObject private var link: PhoneLink

    var body: some View {
        let rows = alertRows(link.snapshot)
        if !rows.isEmpty {
            Card("Alerts") {
                ForEach(rows) { row in
                    VStack(alignment: .leading, spacing: 0) {
                        Text(row.label).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                        Text(row.text)
                            .font(.body.monospacedDigit().weight(.semibold))
                            .foregroundStyle(row.level.color)
                            .lineLimit(1)
                            .minimumScaleFactor(0.6)
                    }
                }
            }
        }
    }
}

/// The only page before the watch is synced (WatchCore `WatchSetup`): what
/// is missing, said once ("Open the GS app on your phone", "Connect the
/// phone app to a ground station", "Sign in on your phone", "Waiting for the
/// ground station"), its details, the last data's alert-level items as
/// "Last known alerts · 18s ago" (muted, never shown as current) and a
/// Settings button (no Settings tab while unsynced).
struct SetupPage: View {
    let setup: WatchSetup

    @EnvironmentObject private var link: PhoneLink
    /// The watch settings (e.g. "Use direct link"), like Wear OS's touch and hold.
    @State private var settingsOpen = false

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let now = currentTimeMs(context.date)
            let status = link.connectionStatus(nowMs: now)
            ScrollView {
                VStack(spacing: 6) {
                    Card {
                        StatusLineView(line: StatusLine(setup.text, setup.tone), systemImage: setup.systemImage)
                        ForEach(Array(setup.details(snapshot: link.snapshot, status: status).enumerated()), id: \.offset) { _, line in
                            Text(line.text)
                                .font(.caption2)
                                .foregroundStyle(line.tone == .alert || line.tone == .warn ? line.tone.color : .secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    LastKnownAlertsCard(nowMs: now)
                    Button {
                        settingsOpen = true
                    } label: {
                        Label("Settings", systemImage: "gearshape")
                    }
                    .font(.footnote)
                }
            }
            .fullScreenList(pageDots: false)
        }
        .sheet(isPresented: $settingsOpen) { SettingsView() }
    }
}

/// The setup page's alerts: only the last data's `alert`-level items (warn
/// items dropped), muted, under "Last known alerts · 18s ago" with the live
/// age, so old values never look current. Nothing while there are none.
struct LastKnownAlertsCard: View {
    let nowMs: Int64

    @EnvironmentObject private var link: PhoneLink

    var body: some View {
        let rows = lastKnownAlerts(link.snapshot, setup: link.setup(nowMs: nowMs))
        if !rows.isEmpty {
            Card(lastKnownAlertsTitle(ageMs: link.elapsedMs(nowMs: nowMs))) {
                ForEach(rows) { row in
                    VStack(alignment: .leading, spacing: 0) {
                        Text(row.label).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                        Text(row.text)
                            .font(.footnote.monospacedDigit())
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .minimumScaleFactor(0.6)
                    }
                }
            }
        }
    }
}

extension WatchSetup {
    var systemImage: String {
        switch self {
        case .openPhoneApp: return "iphone"
        case .waitingForPhone: return "iphone.radiowaves.left.and.right"
        case .connectStation: return "antenna.radiowaves.left.and.right"
        case .signIn: return "person.crop.circle"
        case .waitingForStation: return "hourglass"
        }
    }
}
