import SwiftUI
import WatchCore

/// The landing tab, scrolling vertically through cards: flight state,
/// T-clock and the link; alerts (only when there are any); the highlighted
/// data and actions. The highlights are the user's (watch settings
/// `dashboard` page) or, until they arrange their own, the station's
/// defaults. Touch and hold (or "Edit dashboard") to rearrange.
struct DashboardTab: View {
    /// This tab is on screen.
    let visible: Bool

    @EnvironmentObject private var link: PhoneLink
    @State private var editing = false

    var body: some View {
        let page = link.pages.first { $0.pageKind == .dashboard }
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let now = currentTimeMs(context.date)
            let elapsed = link.elapsedMs(nowMs: now)
            ScrollView {
                VStack(spacing: 6) {
                    StatusCard(nowMs: now)
                    AlertsCard(nowMs: now)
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
            .clearOfWatchChrome()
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
            if link.snapshot?.mode == .demo {
                Banner(text: "DEMO", color: .orange)
            }
            if let snap = link.snapshot {
                ForEach(["flight_state", "t_clock"], id: \.self) { id in
                    if let item = snap.items[id] {
                        ItemRow(label: snap.label(forItem: id), item: item, elapsedMs: elapsed)
                    }
                }
            }
            StatusLineView(line: status.phone, systemImage: link.route(nowMs: nowMs) == .direct ? "wifi" : "iphone")
            if let station = status.station {
                StatusLineView(line: station, systemImage: "antenna.radiowaves.left.and.right")
            }
            if let direct = status.direct {
                // The warning glyph only for a problem; "Contacting GS
                // directly…" is waiting, not an error.
                StatusLineView(line: direct,
                               systemImage: direct.tone == .alert || direct.tone == .warn ? "wifi.exclamationmark" : "wifi")
            }
            if status.openPhoneApp && status.phone.text != ConnectionStatus.openPhoneAppText {
                Text(ConnectionStatus.openPhoneAppText)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
        }
    }
}

/// Items the phone flags at alert or warn level, plus link problems.
/// Nothing at all while there are none.
struct AlertsCard: View {
    let nowMs: Int64

    @EnvironmentObject private var link: PhoneLink

    var body: some View {
        let status = link.connectionStatus(nowMs: nowMs)
        let rows = alertRows(link.snapshot)
        let phone = status.phone.tone == .alert || status.phone.tone == .warn
        let station = status.station.flatMap { $0.tone == .alert || $0.tone == .warn ? $0 : nil }
        let direct = status.direct.flatMap { $0.tone == .alert ? $0 : nil }
        if !rows.isEmpty || phone || station != nil || direct != nil {
            Card("Alerts") {
                if phone {
                    StatusLineView(line: status.phone, systemImage: "iphone")
                }
                if let station {
                    StatusLineView(line: station, systemImage: "antenna.radiowaves.left.and.right")
                }
                if let direct {
                    StatusLineView(line: direct, systemImage: "wifi.exclamationmark")
                }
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
