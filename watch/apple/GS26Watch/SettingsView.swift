import SwiftUI
import WatchCore

/// Last page: edits every WatchSettings field. Edits apply locally at once
/// and show "Syncing" until the phone echoes them back.
struct SettingsView: View {
    @EnvironmentObject private var link: PhoneLink
    @State private var editingDashboard = false
    @State private var editingCards = false

    var body: some View {
        NavigationStack {
            List {
                if let s = link.settings {
                    Section {
                        Label(link.isSyncing ? "Syncing…" : syncText, systemImage: link.isSyncing ? "arrow.triangle.2.circlepath" : "checkmark.circle")
                            .font(.footnote)
                    }
                    Section("Layout") {
                        Button("Dashboard") { editingDashboard = true }
                        Button("Data cards") { editingCards = true }
                        NavigationLink("Tabs") { PagesEditor() }
                    }
                    Section("Cycle") {
                        NavigationLink("Items (\(s.cycle.items.count))") { CycleItemsEditor() }
                        Stepper(value: binding(\.cycle.intervalS, set: { $0.setIntervalS($1) }), in: minIntervalS...maxIntervalS) {
                            StepperLabel(title: "Cycle every", value: "\(s.cycle.intervalS) s")
                        }
                        Toggle("Autostart", isOn: binding(\.cycle.autostart, set: { $0.cycle.autostart = $1 }))
                    }
                    Section("Compass") {
                        Picker("North", selection: binding(\.compass.north, set: { $0.compass.north = $1 })) {
                            Text("True").tag(North.trueNorth)
                            Text("Magnetic").tag(North.magnetic)
                        }
                        Stepper(value: binding(\.compass.staleAfterS, set: { $0.setStaleAfterS($1) }), in: minStaleS...maxStaleS, step: 5) {
                            StepperLabel(title: "Stale after", value: "\(s.compass.staleAfterS) s")
                        }
                        NavigationLink("Targets (\(s.compass.targets.count))") { TargetsEditor() }
                        Toggle("Map background", isOn: binding(\.map.enabled, set: { $0.map.enabled = $1 }))
                        MapTileStatus(tiles: link.tiles, enabled: s.map.enabled)
                    }
                    Section("Direct link") {
                        Text(directText).font(.footnote)
                        Toggle("Use direct link", isOn: binding(\.directLink, set: { $0.directLink = $1 }))
                    }
                    Section("Display") {
                        Picker("Units", selection: binding(\.units, set: { $0.units = $1 })) {
                            Text("Metric").tag(Units.metric)
                            Text("Imperial").tag(Units.imperial)
                        }
                        Picker("Power", selection: binding(\.power, set: { $0.power = $1 })) {
                            Text("Saver").tag(Power.saver)
                            Text("Balanced").tag(Power.balanced)
                            Text("Recovery").tag(Power.recovery)
                        }
                    }
                } else {
                    Text("Settings arrive with the first update from the phone")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
                CreditsSection(tiles: link.tiles)
            }
            .navigationTitle("Settings")
        }
        .sheet(isPresented: $editingDashboard) { DashboardEditor() }
        .sheet(isPresented: $editingCards) { DataCardsEditor() }
    }

    private var directText: String {
        guard let p = link.direct.provision, p.configured else {
            return "Not set up. Sign in on the phone app to let the watch reach the station by itself."
        }
        let actions = p.commands.isEmpty ? "read-only" : p.commands.joined(separator: ", ")
        return "\(p.address) · \(actions)"
    }

    private var syncText: String {
        switch link.snapshot?.account?.sync ?? "" {
        case "synced": return "Synced to account"
        case "pending": return "Saving to account"
        case "error": return "Account sync error"
        default: return "Saved on phone"
        }
    }

    private func binding<T>(_ path: KeyPath<WatchSettings, T>, set: @escaping (inout WatchSettings, T) -> Void) -> Binding<T> {
        settingsBinding(link, path, set: set)
    }
}

/// The map tile cache (WatchCore `tileStatusText`): none yet, how many of
/// the phone's set arrived, or how many and the area they cover.
struct MapTileStatus: View {
    @ObservedObject var tiles: TileStore
    let enabled: Bool

    var body: some View {
        Text(MapTiles.tileStatusText(enabled: enabled, manifest: tiles.manifest, cached: tiles.keys))
            .font(.footnote)
            .foregroundStyle(.secondary)
    }
}

/// The credits the ground station supplies (relayed with the map tiles),
/// laid out like the phone's About page: name, text, licence, link. The
/// map imagery credit lives here rather than on the compass map.
struct CreditsSection: View {
    @ObservedObject var tiles: TileStore

    var body: some View {
        let credits = tiles.credits
        if !credits.isEmpty {
            Section {
                ForEach(Array(credits.enumerated()), id: \.offset) { _, credit in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(credit.name.uppercased())
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                        Text(credit.text).font(.footnote)
                        if let license = credit.license, !license.isEmpty {
                            Text(license).font(.caption2).foregroundStyle(.secondary)
                        }
                        if let link = credit.link {
                            Text(link).font(.caption2).foregroundStyle(.secondary)
                        }
                    }
                }
            } header: {
                Text("Credits")
            } footer: {
                Text(tiles.creditsFromStation ? "Supplied by the ground station" : "Map imagery on the compass")
            }
        }
    }
}

/// Stepper labels default to a large font on watchOS; keep them small so
/// the value fits between the -/+ buttons on a 40/41 mm watch.
struct StepperLabel: View {
    let title: String
    let value: String

    var body: some View {
        VStack(spacing: 0) {
            Text(title).font(.caption2).foregroundStyle(.secondary)
            Text(value).font(.footnote.monospacedDigit())
        }
        .lineLimit(1)
        .minimumScaleFactor(0.7)
    }
}

func settingsBinding<T>(
    _ link: PhoneLink, _ path: KeyPath<WatchSettings, T>, set: @escaping (inout WatchSettings, T) -> Void
) -> Binding<T> {
    Binding(
        get: { (link.settings ?? WatchSettings())[keyPath: path] },
        set: { value in link.edit { set(&$0, value) } }
    )
}

/// Which pages get a tab of their own and in which order (the Dashboard
/// and Data tabs always lead; items pages are Data cards, see
/// `DataCardsEditor`).
struct PagesEditor: View {
    @EnvironmentObject private var link: PhoneLink
    @State private var shown: [String] = []
    @State private var start: [String]?

    var body: some View {
        let tabs = tabPages
        ScrollView {
            VStack(alignment: .leading, spacing: 6) {
                ReorderList(ids: $shown, label: title)
                let hidden = tabs.filter { !shown.contains($0.id) }
                if !hidden.isEmpty {
                    NavigationLink {
                        AddList(title: "Add tab", entries: hidden.map { AddEntry(id: $0.id, label: $0.title, group: "Tabs") }) {
                            shown.append($0)
                        }
                    } label: {
                        Label("Add tab", systemImage: "plus")
                    }
                }
                Text("Touch and hold a tab, then drag it to move it.")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
        }
        .navigationTitle("Tabs")
        .modifier(EditorToolbar(changed: start.map { $0 != shown } ?? false, what: "the tabs") {
            let ids = Set(tabPages.map(\.id))
            link.edit { $0.arrangePages(shown, among: ids) }
        })
        .navigationBarBackButtonHidden(start.map { $0 != shown } ?? false)
        .onAppear {
            guard start == nil else { return }
            let ids = Set(tabs.map(\.id))
            shown = (link.settings?.pages ?? []).filter { $0.enabled && ids.contains($0.id) }.map(\.id)
            start = shown
        }
    }

    /// Pages with a tab of their own (not the dashboard, not items pages).
    private var tabPages: [Page] {
        (link.phoneSnapshot?.catalog?.pages ?? []).filter { $0.pageKind != .items && $0.pageKind != .dashboard }
    }

    private func title(_ id: String) -> String {
        link.phoneSnapshot?.catalog?.pages.first { $0.id == id }?.title ?? id
    }
}

struct CycleItemsEditor: View {
    @EnvironmentObject private var link: PhoneLink

    var body: some View {
        let items = link.settings?.cycle.items ?? []
        let catalog = link.snapshot?.catalog?.items ?? []
        let known = catalog.isEmpty ? nil : Set(catalog.map(\.id))
        List {
            Section {
                ForEach(items, id: \.self) { id in
                    Button { link.edit { $0.toggleCycleItem(id, known: known) } } label: {
                        Label(label(id), systemImage: "minus.circle")
                    }
                    .disabled(items.count <= 1)
                    .swipeActions(edge: .leading) {
                        Button { link.edit { $0.moveCycleItem(id, up: true) } } label: { Image(systemName: "arrow.up") }
                    }
                    .swipeActions(edge: .trailing) {
                        Button { link.edit { $0.moveCycleItem(id, up: false) } } label: { Image(systemName: "arrow.down") }
                    }
                }
            } header: {
                Text("In cycle")
            } footer: {
                Text("Tap to remove, swipe to move.")
            }
            Section("Add") {
                ForEach(catalog.filter { !items.contains($0.id) }) { item in
                    Button { link.edit { $0.toggleCycleItem(item.id, known: known) } } label: {
                        Label(item.label, systemImage: "plus.circle")
                    }
                    .disabled(items.count >= maxCycleItems)
                }
            }
        }
        .navigationTitle("Cycle items")
    }

    private func label(_ id: String) -> String {
        link.snapshot?.label(forItem: id) ?? id
    }
}

struct TargetsEditor: View {
    @EnvironmentObject private var link: PhoneLink

    var body: some View {
        let selected = link.settings?.compass.targets ?? []
        let catalog = link.snapshot?.catalog?.targets ?? []
        let known = Set(catalog.map(\.id))
        List {
            ForEach(catalog) { target in
                Toggle(target.label, isOn: Binding(
                    get: { selected.contains(target.id) },
                    set: { _ in link.edit { $0.toggleTarget(target.id, known: known) } }
                ))
            }
        }
        .navigationTitle("Targets")
    }
}
