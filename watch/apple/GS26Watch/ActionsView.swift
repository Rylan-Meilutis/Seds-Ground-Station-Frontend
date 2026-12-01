import SwiftUI
import WatchKit
import WatchCore

/// Action buttons with a confirm step, used by the Actions tab (a fixed
/// 2 x 3 grid per screen), the dashboard's highlighted actions and an
/// items card's buttons.
///
/// Tapping a button expands it into Confirm and Cancel with the exact
/// command that will be sent and the station's confirmation text. Only
/// Confirm sends; it is inert for half a second (so an accidental double
/// tap cannot send) except for Abort. The step closes by itself after a
/// few seconds without a tap, and when the grid leaves the screen. A button
/// shows the station's enable state and reason; Abort is never disabled
/// (the station admits a manual Abort under every policy) unless this
/// account cannot send it at all (`unavailable`: not signed in, no
/// permission), which disables any button with that reason. The press goes
/// to the station's ordinary POST /api/command with the watch token (never
/// retried), with a haptic on send and on the result (accepted, refused
/// with the station's reason, or outcome unknown).
/// Logic: WatchCore `actionButton`, `ConfirmText`, `actionOutcome`.
struct ActionsGrid: View {
    let actions: [PageAction]
    /// Rows of a fixed grid that fills the available height (Actions tab);
    /// nil sizes the rows to their content (cards inside a scroll view).
    var fixedRows: Int? = nil
    /// The grid is on screen; leaving it closes an open confirm step.
    var active: Bool = true

    @EnvironmentObject private var link: PhoneLink
    @State private var open: PageAction?
    @State private var armed = false
    @State private var sending = false
    @State private var result: ActionResult?
    /// Restarts the auto-close timer (expand, result).
    @State private var interaction = UUID()

    private static let columns = 2
    private static let spacing: CGFloat = 4

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let fresh = link.dataIsFresh(nowMs: currentTimeMs(context.date))
            Group {
                if let action = open {
                    ConfirmPanel(action: action,
                                 state: buttonState(action, fresh: fresh),
                                 armed: armed, sending: sending, result: result,
                                 scrolls: fixedRows != nil,
                                 confirm: { send(action) },
                                 cancel: collapse)
                        .transition(.scale(scale: 0.85).combined(with: .opacity))
                } else if let rows = fixedRows {
                    fixedGrid(rows: rows, fresh: fresh)
                } else {
                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Self.spacing), count: Self.columns),
                              spacing: Self.spacing) {
                        ForEach(actions) { action in
                            ActionTile(action: action, state: buttonState(action, fresh: fresh)) { expand(action) }
                                .frame(minHeight: 44)
                        }
                    }
                }
            }
        }
        .onChange(of: active) {
            if !active { collapse() }
        }
        .onDisappear(perform: collapse)
        .task(id: interaction) {
            guard open != nil else { return }
            let waitMs = result != nil ? resultShowMs : confirmTimeoutMs
            try? await Task.sleep(nanoseconds: UInt64(waitMs) * 1_000_000)
            guard !Task.isCancelled, !sending else { return }
            collapse()
        }
    }

    /// Every cell the same size, so six buttons fill a 41-49 mm screen
    /// without scrolling; empty cells keep the layout steady.
    private func fixedGrid(rows: Int, fresh: Bool) -> some View {
        GeometryReader { geo in
            let height = max(28, (geo.size.height - Self.spacing * CGFloat(rows - 1)) / CGFloat(rows))
            VStack(spacing: Self.spacing) {
                ForEach(0..<rows, id: \.self) { row in
                    HStack(spacing: Self.spacing) {
                        ForEach(0..<Self.columns, id: \.self) { column in
                            let index = row * Self.columns + column
                            if index < actions.count {
                                let action = actions[index]
                                ActionTile(action: action, state: buttonState(action, fresh: fresh)) { expand(action) }
                            } else {
                                Color.clear
                            }
                        }
                    }
                    .frame(height: height)
                }
            }
        }
    }

    private func buttonState(_ action: PageAction, fresh: Bool) -> ActionButtonState {
        actionButton(abort: action.abort, state: link.actionState(action.cmd), fresh: fresh, token: link.direct.configured,
                     unavailable: action.unavailable)
    }

    private func expand(_ action: PageAction) {
        let token = UUID()
        withAnimation(.easeOut(duration: 0.15)) {
            open = action
            result = nil
            sending = false
        }
        let delay = confirmArmDelayMs(abort: action.abort)
        armed = delay == 0
        interaction = token
        if !armed {
            DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(Int(delay))) {
                if interaction == token { armed = true }
            }
        }
    }

    private func collapse() {
        guard open != nil else { return }
        withAnimation(.easeOut(duration: 0.15)) {
            open = nil
            result = nil
        }
        armed = false
        interaction = UUID()
    }

    private func send(_ action: PageAction) {
        guard armed, !sending, result == nil, open?.cmd == action.cmd else { return }
        sending = true
        WKInterfaceDevice.current().play(.click)
        link.direct.send(action.cmd) { outcome in
            sending = false
            switch outcome.outcome {
            case .accepted: WKInterfaceDevice.current().play(.success)
            case .refused: WKInterfaceDevice.current().play(.failure)
            case .unknown: WKInterfaceDevice.current().play(.retry)
            }
            // Shown only while this action's step is still open.
            guard open?.cmd == action.cmd else { return }
            result = outcome
            interaction = UUID()
        }
    }
}

/// One button: the action's label and, when the station disables it, its
/// reason.
struct ActionTile: View {
    let action: PageAction
    let state: ActionButtonState
    let tap: () -> Void

    var body: some View {
        Button(action: tap) {
            VStack(spacing: 1) {
                Text(action.label)
                    .font(.caption.weight(.semibold))
                    .multilineTextAlignment(.center)
                    .lineLimit(2)
                    .minimumScaleFactor(0.6)
                if let note = state.note {
                    Text(note)
                        .font(.system(size: 9))
                        .multilineTextAlignment(.center)
                        .lineLimit(2)
                        .minimumScaleFactor(0.7)
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.horizontal, 2)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .buttonStyle(.bordered)
        .tint(action.abort ? Color.red : Color.accentColor)
        .disabled(!state.enabled)
        .accessibilityLabel(action.label)
        .accessibilityHint(state.note ?? "Opens Confirm and Cancel")
    }
}

/// The expanded step: what will be sent, then Cancel and Confirm (or the
/// station's answer and Done).
struct ConfirmPanel: View {
    let action: PageAction
    let state: ActionButtonState
    let armed: Bool
    let sending: Bool
    let result: ActionResult?
    /// The text may scroll above pinned buttons (fixed-height grid).
    let scrolls: Bool
    let confirm: () -> Void
    let cancel: () -> Void

    var body: some View {
        let text = ConfirmText(action)
        VStack(spacing: 4) {
            if scrolls {
                ScrollView { details(text) }
            } else {
                details(text)
            }
            if result != nil {
                Button("Done", action: cancel)
            } else {
                HStack(spacing: 6) {
                    Button(role: .cancel, action: cancel) {
                        Label("Cancel", systemImage: "xmark")
                            .labelStyle(.iconOnly)
                            .frame(maxWidth: .infinity)
                    }
                    .accessibilityLabel("Cancel")
                    Button(action: confirm) {
                        Text(text.button)
                            .font(.footnote.weight(.bold))
                            .lineLimit(1)
                            .minimumScaleFactor(0.6)
                            .frame(maxWidth: .infinity)
                    }
                    .tint(action.abort ? .red : .orange)
                    .disabled(!armed || !state.enabled || sending)
                    .accessibilityLabel("Confirm \(action.label)")
                }
            }
        }
        .padding(6)
        .background(Color.gray.opacity(0.22), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    @ViewBuilder
    private func details(_ text: ConfirmText) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(text.label)
                .font(.headline)
                .foregroundStyle(action.abort ? Color.red : Color.primary)
                .lineLimit(2)
                .minimumScaleFactor(0.7)
            Text(text.command)
                .font(.caption2.monospaced())
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .minimumScaleFactor(0.6)
            if let title = text.title {
                Text(title).font(.caption.weight(.semibold)).fixedSize(horizontal: false, vertical: true)
            }
            if let message = text.message {
                Text(message).font(.caption2).fixedSize(horizontal: false, vertical: true)
            }
            if let result {
                ResultView(result: result)
            } else if sending {
                HStack(spacing: 4) {
                    ProgressView().frame(width: 16, height: 16)
                    Text("Sending to the station…").font(.caption2).foregroundStyle(.secondary)
                }
            } else if !state.enabled, let note = state.note {
                Text(note).font(.caption2).foregroundStyle(.orange).fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// An items card's buttons (at most two).
struct ActionsRow: View {
    let actions: [PageAction]
    var active: Bool = true

    var body: some View {
        ActionsGrid(actions: actions, active: active)
    }
}

struct ResultView: View {
    let result: ActionResult

    var body: some View {
        Label {
            Text(result.text).font(.footnote).fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: icon).foregroundStyle(color)
        }
    }

    private var icon: String {
        switch result.outcome {
        case .accepted: return "checkmark.circle.fill"
        case .refused: return "xmark.octagon.fill"
        case .unknown: return "questionmark.circle.fill"
        }
    }

    private var color: Color {
        switch result.outcome {
        case .accepted: return .green
        case .refused: return .red
        case .unknown: return .orange
        }
    }
}
