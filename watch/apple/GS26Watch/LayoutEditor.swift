import SwiftUI
import WatchKit
import WatchCore

// Watch layout editing (docs/watch-companion.md "Watch tabs"): the
// dashboard's highlighted data and actions, and the Data tab's cards and
// their rows. Rows are moved by touching and holding, then dragging; the
// red minus removes; "+" adds from a list; Done asks before saving. The
// result goes into the watch settings document like any other watch edit
// (`PhoneLink.edit`), which the phone sanitizes, echoes and syncs to the
// account.

/// A list reordered by touch-and-hold then drag, with a remove button per
/// row and, optionally, a button that opens the row.
struct ReorderList: View {
    @Binding var ids: [String]
    let label: (String) -> String
    var canRemove: (String) -> Bool = { _ in true }
    var onOpen: ((String) -> Void)? = nil

    private struct Drag: Equatable {
        var id: String
        var translation: CGFloat
    }

    @GestureState private var drag: Drag? = nil
    /// Rows the dragged row has passed (positive: down) in this drag.
    @State private var passed = 0
    @State private var picked: String?

    private let rowHeight: CGFloat = 38
    private let spacing: CGFloat = 4
    private var step: CGFloat { rowHeight + spacing }

    var body: some View {
        VStack(spacing: spacing) {
            ForEach(ids, id: \.self) { id in
                row(id)
            }
        }
        .coordinateSpace(name: "reorder")
        .onChange(of: drag == nil) {
            if drag == nil {
                passed = 0
                picked = nil
            }
        }
    }

    private func row(_ id: String) -> some View {
        let dragging = drag?.id == id
        return HStack(spacing: 6) {
            Image(systemName: "line.3.horizontal")
                .font(.caption2)
                .foregroundStyle(.secondary)
            Text(label(id))
                .font(.footnote)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                .frame(maxWidth: .infinity, alignment: .leading)
            if let onOpen {
                Button { onOpen(id) } label: {
                    Image(systemName: "chevron.right").font(.footnote)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Edit \(label(id))")
            }
            Button {
                withAnimation { ids.removeAll { $0 == id } }
            } label: {
                Image(systemName: "minus.circle.fill")
                    .foregroundStyle(canRemove(id) ? Color.red : Color.gray)
            }
            .buttonStyle(.plain)
            .disabled(!canRemove(id))
            .accessibilityLabel("Remove \(label(id))")
        }
        .padding(.horizontal, 8)
        .frame(height: rowHeight)
        .background(dragging ? Color.accentColor.opacity(0.4) : Color.gray.opacity(0.2),
                    in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .scaleEffect(dragging ? 1.04 : 1)
        .offset(y: dragging ? (drag?.translation ?? 0) - CGFloat(passed) * step : 0)
        .zIndex(dragging ? 1 : 0)
        .gesture(reorder(id))
        .accessibilityAction(named: "Move up") { ids = moved(ids, id, by: -1) }
        .accessibilityAction(named: "Move down") { ids = moved(ids, id, by: 1) }
    }

    private func reorder(_ id: String) -> some Gesture {
        LongPressGesture(minimumDuration: 0.3)
            .sequenced(before: DragGesture(minimumDistance: 0, coordinateSpace: .named("reorder")))
            .updating($drag) { value, state, _ in
                if case .second(true, let moving) = value {
                    state = Drag(id: id, translation: moving?.translation.height ?? 0)
                }
            }
            .onChanged { value in
                guard case .second(true, let moving) = value else { return }
                if picked != id {
                    picked = id
                    WKInterfaceDevice.current().play(.click)
                }
                guard let moving, let index = ids.firstIndex(of: id) else { return }
                let offset = moving.translation.height - CGFloat(passed) * step
                if offset > step / 2, index < ids.count - 1 {
                    ids = moved(ids, id, by: 1)
                    passed += 1
                } else if offset < -step / 2, index > 0 {
                    ids = moved(ids, id, by: -1)
                    passed -= 1
                }
            }
    }
}

/// An entry the "+" list offers.
struct AddEntry: Identifiable {
    let id: String
    let label: String
    let group: String
}

/// Tap an entry to add it; the list closes.
struct AddList: View {
    let title: String
    let entries: [AddEntry]
    let pick: (String) -> Void

    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let groups = entries.reduce(into: [String]()) { out, e in
            if !out.contains(e.group) { out.append(e.group) }
        }
        List {
            if entries.isEmpty {
                Text("Nothing more to add").font(.footnote).foregroundStyle(.secondary)
            }
            ForEach(groups, id: \.self) { group in
                Section(group) {
                    ForEach(entries.filter { $0.group == group }) { entry in
                        Button {
                            pick(entry.id)
                            dismiss()
                        } label: {
                            Label(entry.label, systemImage: "plus.circle.fill")
                        }
                    }
                }
            }
        }
        .fullScreenList(pageDots: false)
        .navigationTitle(title)
    }
}

/// Cancel and Done for an editor sheet: Done asks before saving, Cancel
/// before throwing changes away; unchanged, both just close.
struct EditorToolbar: ViewModifier {
    let changed: Bool
    let what: String
    let save: () -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var askingSave = false
    @State private var askingDiscard = false

    func body(content: Content) -> some View {
        content
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button {
                        if changed { askingDiscard = true } else { dismiss() }
                    } label: {
                        Image(systemName: "xmark")
                    }
                    .accessibilityLabel("Cancel")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        if changed { askingSave = true } else { dismiss() }
                    }
                }
            }
            .confirmationDialog("Save \(what)?", isPresented: $askingSave, titleVisibility: .visible) {
                Button("Save") {
                    save()
                    dismiss()
                }
                Button("Discard changes", role: .destructive) { dismiss() }
                Button("Keep editing", role: .cancel) {}
            }
            .confirmationDialog("Discard your changes?", isPresented: $askingDiscard, titleVisibility: .visible) {
                Button("Discard", role: .destructive) { dismiss() }
                Button("Keep editing", role: .cancel) {}
            }
            .interactiveDismissDisabled(changed)
    }
}

/// Item ids the phone's catalog offers, as "+" entries.
private func itemEntries(_ link: PhoneLink) -> [AddEntry] {
    (link.phoneSnapshot?.catalog?.items ?? []).map { AddEntry(id: $0.id, label: $0.label, group: $0.group) }
}

private func itemLabel(_ link: PhoneLink, _ id: String) -> String {
    link.phoneSnapshot?.catalog?.items.first { $0.id == id }?.label ?? link.snapshot?.label(forItem: id) ?? id
}

/// The dashboard's highlighted data and actions.
struct DashboardEditor: View {
    @EnvironmentObject private var link: PhoneLink
    @State private var items: [String] = []
    @State private var actions: [String] = []
    @State private var start: (items: [String], actions: [String])?

    var body: some View {
        let offered = offeredActions
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Data").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                    ReorderList(ids: $items, label: { itemLabel(link, $0) })
                    if items.count < maxPageItems {
                        NavigationLink {
                            AddList(title: "Add data",
                                    entries: addableEntries(itemEntries(link), id: \.id, current: items, limit: maxPageItems)) {
                                items.append($0)
                            }
                        } label: {
                            Label("Add data", systemImage: "plus")
                        }
                    }
                    Text("Actions").font(.caption.weight(.semibold)).foregroundStyle(.secondary).padding(.top, 4)
                    ReorderList(ids: $actions, label: { cmd in offered.first { $0.cmd == cmd }?.label ?? cmd })
                    if actions.count < maxDashboardActions {
                        NavigationLink {
                            AddList(title: "Add action",
                                    entries: addableEntries(offered.map { AddEntry(id: $0.cmd, label: $0.label, group: $0.section ?? "Actions") },
                                                            id: \.id, current: actions, limit: maxDashboardActions)) {
                                actions.append($0)
                            }
                        } label: {
                            Label("Add action", systemImage: "plus")
                        }
                    }
                    Text("Touch and hold a row, then drag it to move it. With nothing chosen the station's defaults show.")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
            .fullScreenList(pageDots: false)
            .navigationTitle("Dashboard")
            .modifier(EditorToolbar(changed: changed, what: "the dashboard", save: save))
        }
        .onAppear {
            guard start == nil else { return }
            let begin = dashboardEditorStart(link.pages.first { $0.pageKind == .dashboard })
            items = begin.items
            actions = begin.actions
            start = begin
        }
    }

    /// Every action the station offers on the watch, in Actions-tab order.
    private var offeredActions: [PageAction] {
        let published = link.pages.first { $0.pageKind == .actions }?.actions ?? []
        let catalog = link.phoneSnapshot?.catalog?.pages.first { $0.pageKind == .actions }?.actions ?? []
        return catalog.isEmpty ? published : catalog
    }

    private var changed: Bool {
        guard let start else { return false }
        return start.items != items || start.actions != actions
    }

    /// Writes only what changed, so an untouched list keeps following the
    /// station's defaults.
    private func save() {
        guard let start else { return }
        link.edit { settings in
            if start.items != items { settings.setPageItems(dashboardPageId, items) }
            if start.actions != actions { settings.setDashboardActions(actions) }
        }
    }
}

/// The Data tab's cards (which items pages, in which order) and each
/// card's rows.
struct DataCardsEditor: View {
    @EnvironmentObject private var link: PhoneLink
    @State private var shown: [String] = []
    @State private var rows: [String: [String]] = [:]
    @State private var start: (shown: [String], rows: [String: [String]])?
    @State private var openCard: String?

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 6) {
                    ReorderList(ids: $shown, label: title, onOpen: { openCard = $0 })
                    let hidden = itemsPages.filter { !shown.contains($0.id) }
                    if !hidden.isEmpty {
                        NavigationLink {
                            AddList(title: "Add card",
                                    entries: hidden.map { AddEntry(id: $0.id, label: $0.title, group: "Cards") }) {
                                shown.append($0)
                            }
                        } label: {
                            Label("Add card", systemImage: "plus")
                        }
                    }
                    Text("Touch and hold a card, then drag it to move it. Open a card to arrange its rows.")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
            .fullScreenList(pageDots: false)
            .navigationTitle("Data cards")
            .navigationDestination(item: $openCard) { id in
                CardRowsEditor(title: title(id), rows: Binding(
                    get: { rows[id] ?? [] },
                    set: { rows[id] = $0 }
                ))
            }
            .modifier(EditorToolbar(changed: changed, what: "the data cards", save: save))
        }
        .onAppear {
            guard start == nil else { return }
            let settings = link.settings ?? WatchSettings()
            let ids = Set(itemsPages.map(\.id))
            shown = settings.pages.filter { $0.enabled && ids.contains($0.id) }.map(\.id)
            var current: [String: [String]] = [:]
            for page in itemsPages {
                let own = settings.pages.first { $0.id == page.id }?.items ?? []
                current[page.id] = own.isEmpty ? page.items : own
            }
            rows = current
            start = (shown, current)
        }
    }

    /// Every items page the phone knows, with its default rows.
    private var itemsPages: [Page] {
        (link.phoneSnapshot?.catalog?.pages ?? []).filter { $0.pageKind == .items }
    }

    private func title(_ id: String) -> String {
        itemsPages.first { $0.id == id }?.title ?? id
    }

    private var changed: Bool {
        guard let start else { return false }
        return start.shown != shown || start.rows != rows
    }

    private func save() {
        guard let start else { return }
        let ids = Set(itemsPages.map(\.id))
        link.edit { settings in
            if start.shown != shown { settings.arrangePages(shown, among: ids) }
            for (id, list) in rows where start.rows[id] != list {
                settings.setPageItems(id, list)
            }
        }
    }
}

/// One card's rows (a card never becomes empty).
struct CardRowsEditor: View {
    let title: String
    @Binding var rows: [String]

    @EnvironmentObject private var link: PhoneLink

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 6) {
                ReorderList(ids: $rows, label: { itemLabel(link, $0) }, canRemove: { _ in rows.count > 1 })
                if rows.count < maxPageItems {
                    NavigationLink {
                        AddList(title: "Add row",
                                entries: addableEntries(itemEntries(link), id: \.id, current: rows, limit: maxPageItems)) {
                            rows.append($0)
                        }
                    } label: {
                        Label("Add row", systemImage: "plus")
                    }
                }
            }
        }
        .fullScreenList(pageDots: false)
        .navigationTitle(title)
    }
}
