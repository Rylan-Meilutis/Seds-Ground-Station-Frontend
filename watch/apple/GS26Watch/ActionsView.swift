import SwiftUI
import WatchKit
import WatchCore

/// Action buttons with a confirm step, used by the Actions tab (the
/// section's grid, filling the screen), the dashboard's highlighted actions
/// and an items card's buttons.
///
/// Tapping a button expands it into Confirm and Cancel with the exact
/// command that will be sent and the station's confirmation text. Only
/// Confirm sends; it is inert for half a second (so an accidental double
/// tap cannot send) except for Abort. The step closes by itself after a
/// few seconds without a tap, and when the grid leaves the screen. A button
/// shows only the action's name, whole, wrapped at spaces, at a fixed font
/// size (slightly smaller only when it still does not fit) in a row that
/// never grows with it (WatchCore `ActionTileMetrics`); a disabled one is
/// dimmed, and tapping it opens the
/// same step with the reason and Confirm disabled. Abort is never disabled
/// (the station admits a manual Abort under every policy) unless this
/// account cannot send it at all (`unavailable`: not signed in, no
/// permission), which disables any button with that reason. While the
/// watch's Actions lock is locked, a button that could otherwise be pressed
/// is dimmed with a lock badge; tapping it asks "Unlock actions?" and, once
/// unlocked, opens its confirm step. Abort bypasses the lock: never dimmed
/// or badged by it, a tap goes straight to its confirm step (Confirm live at
/// once), and the send passes `commandGate` locked or not. The press goes
/// to the station's ordinary POST /api/command with the watch token (never
/// retried), with a haptic on send and on the result (accepted, refused
/// with the station's reason, or outcome unknown).
/// Logic: WatchCore `actionButton`, `ConfirmText`, `actionOutcome`.
struct ActionsGrid: View {
    let actions: [PageAction]
    /// The Actions tab's grid for this screen, filling the available height
    /// (WatchCore `ActionGridLayout`: a short last screen has fewer, taller
    /// rows; an odd last button spans both columns; a lone Abort is one
    /// large full-width button, centred); nil
    /// gives fixed rows (cards inside a scroll view).
    var shape: ActionGridShape? = nil
    /// The grid is on screen; leaving it closes an open confirm step.
    var active: Bool = true

    @EnvironmentObject private var link: PhoneLink
    @State private var open: PageAction?
    @State private var armed = false
    @State private var sending = false
    @State private var result: ActionResult?
    /// A locked button was tapped: the unlock prompt for it.
    @State private var unlockFor: PageAction?
    /// Restarts the auto-close timer (expand, result).
    @State private var interaction = UUID()

    private static let columns = ActionTileMetrics.columns
    private static let spacing = CGFloat(ActionTileMetrics.spacing)
    private static let rowHeight = CGFloat(ActionTileMetrics.rowHeight)

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let fresh = link.dataIsFresh(nowMs: currentTimeMs(context.date))
            Group {
                if let action = open {
                    ConfirmPanel(action: action,
                                 state: buttonState(action, fresh: fresh),
                                 armed: armed, sending: sending, result: result,
                                 scrolls: shape != nil,
                                 confirm: { send(action) },
                                 cancel: collapse)
                        .transition(.scale(scale: 0.85).combined(with: .opacity))
                } else if let shape {
                    fixedGrid(shape, fresh: fresh)
                } else {
                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Self.spacing), count: Self.columns),
                              spacing: Self.spacing) {
                        ForEach(actions) { action in
                            ActionTile(action: action, state: buttonState(action, fresh: fresh),
                                       live: link.actionState(action.cmd)) { tap(action, fresh: fresh) }
                                .frame(height: Self.rowHeight)
                        }
                    }
                }
            }
        }
        .onChange(of: active) {
            if !active {
                unlockFor = nil
                collapse()
            }
        }
        .unlockActionsPrompt(isPresented: Binding(get: { unlockFor != nil }, set: { if !$0 { unlockFor = nil } })) {
            guard let action = unlockFor else { return }
            link.direct.unlockActions()
            expand(action)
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

    /// The buttons fill the area in the watch's grid (WatchCore
    /// `ActionGridLayout`): rows all the same height, never below one line's
    /// row, so a name can never push a row into the next. A short last
    /// screen has fewer, taller rows that still reach the bottom of the area;
    /// an odd last button spans both columns at the same row height
    /// (`ActionGridLayout.rowCells`), so no cell is left empty. A lone button
    /// (Abort) is full width and as tall as a row of a two-row grid, centred:
    /// large, not the whole screen. Each name's font size comes from WatchCore
    /// `ActionTileText` for the button's real width and lines.
    private func fixedGrid(_ shape: ActionGridShape, fresh: Bool) -> some View {
        GeometryReader { geo in
            let grid = ActionGridLayout.of(shape: shape, count: actions.count, height: Double(geo.size.height))
            let width = Double(geo.size.width)
            let rows = grid.rowCells(count: actions.count)
            VStack(spacing: Self.spacing) {
                ForEach(0..<rows.count, id: \.self) { row in
                    let cells = rows[row]
                    HStack(spacing: Self.spacing) {
                        ForEach(cells, id: \.self) { index in
                            let action = actions[index]
                            let state = buttonState(action, fresh: fresh)
                            let text = ActionTileText.tile(action.label,
                                                           room: grid.textWidth(width: width, perRow: cells.count),
                                                           lines: grid.lines, locked: state.locked,
                                                           stateBadge: link.actionState(action.cmd)?.badge)
                            ActionTile(action: action, state: state, live: link.actionState(action.cmd),
                                       lines: grid.lines, scale: text.scale,
                                       badge: text.badge, stateBadge: text.stateBadge) {
                                tap(action, fresh: fresh)
                            }
                        }
                    }
                    .frame(height: CGFloat(grid.rowHeight))
                }
            }
            .padding(.top, CGFloat(grid.top))
            .frame(maxWidth: .infinity, alignment: .top)
        }
    }

    private func buttonState(_ action: PageAction, fresh: Bool) -> ActionButtonState {
        actionButton(abort: action.abort, state: link.actionState(action.cmd), fresh: fresh, token: link.direct.configured,
                     unavailable: action.unavailable, actionsUnlocked: link.direct.actionsUnlocked)
    }

    /// A locked button asks to unlock first; any other (Abort always) opens its step.
    private func tap(_ action: PageAction, fresh: Bool) {
        if buttonState(action, fresh: fresh).locked {
            unlockFor = action
        } else {
            expand(action)
        }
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
        // A disabled button opens the step only to show why: never sends.
        let state = buttonState(action, fresh: link.dataIsFresh(nowMs: currentTimeMs()))
        guard state.enabled else { return }
        // A pressable Abort that cannot go out from this watch: says why, sends nothing.
        if let reason = state.notSent {
            WKInterfaceDevice.current().play(.failure)
            result = abortNotSent(reason)
            interaction = UUID()
            return
        }
        sending = true
        WKInterfaceDevice.current().play(.click)
        link.direct.send(action.cmd, abort: action.abort) { outcome in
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

/// One button: the action's name only, whole on up to `lines` lines
/// (wrapped at spaces) at the fixed font size times `scale` (WatchCore
/// `ActionTileText`: below 1 only for a name that does not fit otherwise),
/// in a row of fixed height; no reason or description text, so nothing can
/// overlap. The size is set, not left to `minimumScaleFactor`, so a long
/// word shrinks rather than breaking between letters; the small safety
/// factor only covers a text measure a little off the estimate. A disabled
/// button is dimmed and still opens the confirm step, which shows the
/// reason with Confirm disabled; a locked one carries a lock badge in front
/// of the name (in the row, never over it; left out on the Actions tab
/// where it would make the name smaller) and asks to unlock. Sizes:
/// WatchCore `ActionTileMetrics`.
struct ActionTile: View {
    let action: PageAction
    let state: ActionButtonState
    /// The phone's (or station's) state for this action: lit, badge.
    var live: ActionState? = nil
    /// Lines the name may take (1 in the dashboard's and the cards' rows).
    var lines: Int = 1
    /// Font scale from WatchCore `ActionTileText` (1 = the fixed size); nil
    /// outside the Actions tab (one-line rows that shrink to fit).
    var scale: Double? = nil
    /// Whether a locked button shows its lock badge (Actions tab: only where
    /// it costs the name no size, WatchCore `ActionTileText.tile`).
    var badge = true
    /// The phone's state badge under the name, where it costs the name
    /// nothing (WatchCore `ActionTileText.tile(...stateBadge:)`).
    var stateBadge: String? = nil
    let tap: () -> Void

    var body: some View {
        // Colours: the action's role, full brightness enabled, the same hue
        // dimmed disabled, slightly dimmed while the Actions lock holds it
        // (WatchCore `actionTileLook`, the phone's shared table).
        let look = actionTileLook(role: action.colourRole, state: state, active: live?.active ?? false,
                                  badge: stateBadge, output: live?.output)
        Button(action: tap) {
            VStack(spacing: 1) {
                HStack(spacing: 3) {
                    if look.lockBadge && badge {
                        Image(systemName: "lock.fill")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(Color(rgb: look.text))
                    }
                    Text(action.label)
                        .font(.system(size: CGFloat(ActionTileMetrics.fontSize * (scale ?? 1)), weight: .semibold))
                        .lineLimit(look.badge == nil ? lines : max(1, lines - 1))
                        .multilineTextAlignment(.center)
                        .minimumScaleFactor(CGFloat(scale.map { max(ActionTileMetrics.minimumScale / $0, 0.85) }
                            ?? ActionTileMetrics.minimumScale))
                        .foregroundStyle(Color(rgb: look.text))
                }
                if let text = look.badge {
                    Text(text.uppercased())
                        .font(.system(size: CGFloat(ActionTileMetrics.badgeFontSize), weight: .bold))
                        .lineLimit(1)
                        .foregroundStyle(Color(rgb: look.text))
                }
            }
            .padding(.horizontal, CGFloat(ActionTileMetrics.textInset))
            .padding(.vertical, CGFloat(ActionTileMetrics.verticalInset))
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .buttonStyle(ActionTileStyle(look: look))
        .accessibilityLabel(action.label)
        .accessibilityValue(state.enabled ? (live?.badge ?? "") : (state.note ?? "Not available"))
        .accessibilityHint(state.enabled ? "Opens Confirm and Cancel"
                           : state.locked ? "Asks to unlock actions" : "Shows why it cannot be sent")
    }
}

/// The tile's rounded background in its role's colours (WatchCore
/// `ActionTileLook`): fill (its brightness follows the output's state),
/// border (wider for Abort, dashed while the state is unknown), dimmed
/// while locked, brighter while pressed. Open, it glows from behind (the phone's
/// `.gs26-action-card.is-on`): the brighter lit fill (`look.fill`), a soft
/// inner glow and an outer bloom in the border colour, behind the name;
/// never a ring.
struct ActionTileStyle: ButtonStyle {
    let look: ActionTileLook

    func makeBody(configuration: Configuration) -> some View {
        let shape = RoundedRectangle(cornerRadius: 9, style: .continuous)
        let border = Color(rgb: look.border)
        return configuration.label
            .background(
                shape.fill(Color(rgb: look.fill))
                    .overlay {
                        if look.glow {
                            shape.strokeBorder(border.opacity(ActionRoles.innerGlowAlpha), lineWidth: 6)
                                .blur(radius: 4)
                                .clipShape(shape)
                        }
                    }
                    .shadow(color: look.glow ? border.opacity(ActionRoles.bloomAlpha) : .clear,
                            radius: look.glow ? 6 : 0)
                    .brightness(configuration.isPressed ? 0.12 : 0)
            )
            .overlay(shape.strokeBorder(border, style: StrokeStyle(lineWidth: CGFloat(look.borderWidth),
                                                                   dash: look.dashed ? [4, 3] : [])))
            .opacity(look.opacity)
            .contentShape(shape)
            .scaleEffect(configuration.isPressed ? 0.96 : 1)
    }
}

extension Color {
    /// A colour from 0xRRGGBB (WatchCore `ActionRoles`).
    init(rgb: UInt32) {
        self.init(red: Double((rgb >> 16) & 0xFF) / 255, green: Double((rgb >> 8) & 0xFF) / 255,
                  blue: Double(rgb & 0xFF) / 255)
    }
}

/// The expanded step: the action's name and the exact command, then Cancel
/// and Confirm (or the station's answer and Done). No description text.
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
            if let result {
                ResultView(result: result)
            } else if sending {
                HStack(spacing: 4) {
                    ProgressView().frame(width: 16, height: 16)
                    Text("Sending to the station…").font(.caption2).foregroundStyle(.secondary)
                }
            } else if !state.enabled || state.notSent != nil, let note = state.note {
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
