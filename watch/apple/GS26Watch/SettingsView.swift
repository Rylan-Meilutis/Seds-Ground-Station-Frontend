import SwiftUI
import WatchCore

/// Last page: edits every WatchSettings field. Edits apply locally at once
/// and show "Syncing" until the phone echoes them back. The Digital Crown
/// scrolls the list; a value row takes the crown only after a tap selects it
/// (`CrownValueRow`), and pickers open their own list.
struct SettingsView: View {
    @EnvironmentObject private var link: PhoneLink
    @State private var editingDashboard = false
    @State private var editingCards = false

    var body: some View {
        NavigationStack {
            List {
                // The phone's offline data: marked on every page, here too.
                if isOfflineData(link.snapshot) {
                    Banner(text: ConnectionStatus.offlineDataText, color: .orange)
                        .listRowBackground(Color.clear)
                }
                if let s = link.settings {
                    Section {
                        // Text, icon and tint from one state (WatchCore
                        // `AccountSyncState`): an error never shows a check mark.
                        let sync = AccountSyncState.of(sync: link.snapshot?.account?.sync, syncing: link.isSyncing)
                        Label {
                            Text(sync.line.text)
                        } icon: {
                            Image(systemName: sync.icon.symbol).foregroundStyle(sync.line.tone.color)
                        }
                        .font(.footnote)
                    }
                    Section("Layout") {
                        Button("Dashboard") { editingDashboard = true }
                        Button("Edit cards") { editingCards = true }
                        NavigationLink("Tabs") { PagesEditor() }
                    }
                    ActionsSettingsSection(settings: s)
                    // The auto-cycling screen is opt-in; its options show only while it is on.
                    Section("Auto-cycle") {
                        Toggle("Auto-cycling screen", isOn: binding(\.cycleOn, set: { $0.setPageEnabled(cyclePageId, $1) }))
                        if s.cycleOn {
                            NavigationLink("Items (\(s.cycle.items.count))") { CycleItemsEditor() }
                            CrownValueRow(title: "Cycle every", value: s.cycle.intervalS, range: minIntervalS...maxIntervalS) { v in
                                link.edit { $0.setIntervalS(v) }
                            }
                            Toggle("Autostart", isOn: binding(\.cycle.autostart, set: { $0.cycle.autostart = $1 }))
                        } else {
                            Text("Off: the Data tab's cards scroll with the crown.")
                                .font(.footnote)
                                .foregroundStyle(.secondary)
                        }
                    }
                    Section("Compass") {
                        Picker("North", selection: binding(\.compass.north, set: { $0.compass.north = $1 })) {
                            Text("True").tag(North.trueNorth)
                            Text("Magnetic").tag(North.magnetic)
                        }
                        .pickerStyle(.navigationLink)
                        CrownValueRow(title: "Stale after", value: s.compass.staleAfterS, range: minStaleS...maxStaleS, step: 5) { v in
                            link.edit { $0.setStaleAfterS(v) }
                        }
                        NavigationLink("Targets (\(s.compass.targets.count))") { TargetsEditor() }
                        Toggle("Map background", isOn: binding(\.map.enabled, set: { $0.map.enabled = $1 }))
                        MapTileStatus(tiles: link.tiles, enabled: s.map.enabled, sources: link.tileSources(nowMs: currentTimeMs()))
                    }
                    Section("Direct link") {
                        let row = directRow(s)
                        Text(row.note ?? directText)
                            .font(.footnote)
                            .foregroundStyle(row.enabled ? Color.primary : Color.orange)
                        // Never shown on without credentials: off and disabled
                        // until the phone is signed in; the choice is kept.
                        Toggle("Use direct link", isOn: Binding(
                            get: { row.shownOn },
                            set: { on in link.edit { $0.directLink = on } }
                        ))
                        .disabled(!row.enabled)
                    }
                    Section("Display") {
                        Picker("Units", selection: binding(\.units, set: { $0.units = $1 })) {
                            Text("Metric").tag(Units.metric)
                            Text("Imperial").tag(Units.imperial)
                        }
                        .pickerStyle(.navigationLink)
                        Picker("Power", selection: binding(\.power, set: { $0.power = $1 })) {
                            Text("Saver").tag(Power.saver)
                            Text("Balanced").tag(Power.balanced)
                            Text("Recovery").tag(Power.recovery)
                        }
                        .pickerStyle(.navigationLink)
                    }
                } else {
                    Text("Settings arrive with the first update from the phone")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
                CreditsSection(tiles: link.tiles)
            }
            .navigationTitle("Settings")
            .fullScreenList()
        }
        .sheet(isPresented: $editingDashboard) { DashboardEditor() }
        .sheet(isPresented: $editingCards) { DataCardsEditor() }
    }

    private func directRow(_ s: WatchSettings) -> DirectLinkRow {
        DirectLinkRow(pref: s.directLink, configured: link.direct.provision?.configured == true,
                      phoneSignedIn: link.phoneSnapshot?.account?.signedIn == true)
    }

    private var directText: String {
        guard let p = link.direct.provision, p.configured else {
            return "Not set up: sign in on the phone (\(phoneSignInPlace))."
        }
        let actions = p.commands.isEmpty ? "read-only" : p.commands.joined(separator: ", ")
        return "\(p.address) · \(actions)"
    }

    private func binding<T>(_ path: KeyPath<WatchSettings, T>, set: @escaping (inout WatchSettings, T) -> Void) -> Binding<T> {
        settingsBinding(link, path, set: set)
    }
}

extension StatusIcon {
    /// The SF Symbol for a status row's icon: a check mark only when done.
    var symbol: String {
        switch self {
        case .done: return "checkmark.circle"
        case .busy: return "arrow.triangle.2.circlepath"
        case .problem: return "exclamationmark.triangle.fill"
        case .phone: return "iphone"
        }
    }
}

/// Settings › Actions: which actions the Actions tab shows (no explainer
/// paragraphs: a disabled button says why when tapped). Hiding is opt-out:
/// everything is shown by default, also actions the station adds later.
/// Logic: WatchCore `actionsSettingsRows`.
struct ActionsSettingsSection: View {
    let settings: WatchSettings
    @EnvironmentObject private var link: PhoneLink

    var body: some View {
        let snap = link.phoneSnapshot
        let rows = actionsSettingsRows(settings: settings, catalog: snap?.catalog?.pages ?? [], published: snap?.pages ?? [])
        Section {
            ForEach(rows) { row in
                Toggle(isOn: Binding(
                    get: { !row.hidden },
                    set: { shown in link.edit { $0.setActionHidden(row.cmd, !shown) } }
                )) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(row.label).lineLimit(2)
                        if let reason = row.unavailable {
                            Text(reason).font(.caption2).foregroundStyle(.secondary)
                        }
                    }
                }
            }
        } header: {
            Text("Actions")
        } footer: {
            Text("Every action is shown unless switched off here; new station actions appear by themselves.")
        }
    }
}

/// The map tile cache (WatchCore `tileStatusText`): none yet (and which
/// tile paths are missing, `TileSources`), how many of the phone's set
/// arrived, or how many and the area they cover.
struct MapTileStatus: View {
    @ObservedObject var tiles: TileStore
    let enabled: Bool
    let sources: TileSources

    var body: some View {
        Text(MapTiles.tileStatusText(enabled: enabled, manifest: tiles.manifest, cached: tiles.keys, sources: sources))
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
        .fullScreenList(pageDots: false)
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
        .fullScreenList(pageDots: false)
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
        .fullScreenList(pageDots: false)
        .navigationTitle("Targets")
    }
}

/// A value the Digital Crown changes only after the row is selected: tap to
/// select it (outlined; the crown and − / + change the value), tap again or
/// scroll it out of view to release it. Unselected, the crown scrolls the
/// list, so scrolling past the row never changes it.
struct CrownValueRow: View {
    let title: String
    let value: Int
    let range: ClosedRange<Int>
    var step = 1
    var unit = "s"
    let onChange: (Int) -> Void

    @State private var selected = false
    @State private var crown = 0.0
    @FocusState private var focused: Bool

    var body: some View {
        VStack(spacing: 4) {
            Button { setSelected(!selected) } label: {
                HStack {
                    StepperLabel(title: title, value: "\(value) \(unit)")
                    Spacer(minLength: 4)
                    Text(selected ? "Done" : "Edit")
                        .font(.caption2)
                        .foregroundStyle(selected ? Color.green : Color.secondary)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if selected {
                HStack(spacing: 6) {
                    Button { change(by: -step) } label: { Image(systemName: "minus") }
                    Text("Turn the crown")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .minimumScaleFactor(0.6)
                    Button { change(by: step) } label: { Image(systemName: "plus") }
                }
                .buttonStyle(.bordered)
            }
        }
        .padding(4)
        .overlay(RoundedRectangle(cornerRadius: 8).stroke(selected ? Color.green : Color.clear, lineWidth: 1.5))
        // Only a selected row is focusable, so only then does the crown come here.
        .focusable(selected)
        .focused($focused)
        .digitalCrownRotation($crown, from: Double(range.lowerBound), through: Double(range.upperBound), by: Double(step),
                              sensitivity: .low, isContinuous: false, isHapticFeedbackEnabled: true)
        .onChange(of: selected) { focused = selected }
        .onChange(of: focused) { if !focused { selected = false } }
        .onChange(of: crown) {
            guard selected else { return }
            let next = clamped(Int(crown.rounded()))
            if next != value { onChange(next) }
        }
        .onDisappear { selected = false }
    }

    private func setSelected(_ on: Bool) {
        if on { crown = Double(value) }
        selected = on
    }

    private func change(by delta: Int) {
        let next = clamped(value + delta)
        crown = Double(next)
        if next != value { onChange(next) }
    }

    private func clamped(_ v: Int) -> Int {
        let snapped = range.lowerBound + ((v - range.lowerBound) / step) * step
        return min(max(snapped, range.lowerBound), range.upperBound)
    }
}
