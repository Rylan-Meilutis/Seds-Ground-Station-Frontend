import SwiftUI
import WatchCore

/// The Data tab: every enabled items page as a card (its rows and any
/// buttons), scrolling vertically, instead of one horizontal page each.
/// Touch and hold (or "Edit cards") to rearrange the cards and their rows.
struct DataTab: View {
    /// This tab is on screen.
    let visible: Bool

    @EnvironmentObject private var link: PhoneLink
    @State private var editing = false

    var body: some View {
        let cards = link.pages.filter { $0.pageKind == .items }
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let elapsed = link.elapsedMs(nowMs: currentTimeMs(context.date))
            ScrollView {
                VStack(spacing: 6) {
                    StatusBanners()
                    if cards.isEmpty {
                        Text(link.phoneSnapshot == nil ? "No data from the phone yet" : "No data cards")
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                    }
                    ForEach(cards) { page in
                        Card(page.title) {
                            ForEach(page.items, id: \.self) { id in
                                ItemRow(label: link.snapshot?.label(forItem: id) ?? id,
                                        item: link.snapshot?.items[id], elapsedMs: elapsed)
                            }
                            if !page.actions.isEmpty {
                                ActionsRow(actions: page.actions, active: visible)
                            }
                        }
                    }
                    if link.phoneSnapshot?.catalog != nil {
                        Button {
                            editing = true
                        } label: {
                            Label("Edit cards", systemImage: "square.and.pencil")
                        }
                        .font(.footnote)
                    }
                }
            }
            .clearOfWatchChrome()
        }
        .onLongPressGesture(minimumDuration: 0.6) {
            if link.phoneSnapshot?.catalog != nil { editing = true }
        }
        .sheet(isPresented: $editing) { DataCardsEditor() }
    }
}
