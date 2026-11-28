import ActivityKit
import SwiftUI
import WidgetKit

/// The lock-screen and Dynamic Island views of the GS26 Live Activity. Every
/// label comes from the app (the station's state names and its
/// `live_summary` readings); nothing here knows a vehicle.
@main
struct GS26LiveActivityBundle: WidgetBundle {
    var body: some Widget {
        GS26LiveActivityWidget()
    }
}

struct GS26LiveActivityWidget: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: GS26LiveActivityAttributes.self) { context in
            LockScreenView(station: context.attributes.station, state: context.state, stale: context.isStale)
                .activityBackgroundTint(Color.black.opacity(0.55))
                .activitySystemActionForegroundColor(Color.white)
        } dynamicIsland: { context in
            DynamicIsland {
                DynamicIslandExpandedRegion(.leading) {
                    StateBadge(state: context.state)
                }
                DynamicIslandExpandedRegion(.trailing) {
                    ClockText(state: context.state)
                        .font(.title3.weight(.semibold))
                        .frame(maxWidth: 110, alignment: .trailing)
                }
                DynamicIslandExpandedRegion(.center) {
                    Text(context.state.title)
                        .font(.headline)
                        .lineLimit(1)
                }
                DynamicIslandExpandedRegion(.bottom) {
                    VStack(spacing: 4) {
                        if let abort = context.state.abort {
                            AbortBanner(text: abort)
                        }
                        ReadingsRow(readings: context.state.readings)
                    }
                }
            } compactLeading: {
                StateBadge(state: context.state)
            } compactTrailing: {
                ClockText(state: context.state)
                    .frame(maxWidth: 64)
            } minimal: {
                if context.state.abort != nil {
                    Image(systemName: "exclamationmark.octagon.fill").foregroundColor(.red)
                } else {
                    Image(systemName: "dot.radiowaves.left.and.right").foregroundColor(.orange)
                }
            }
            .keylineTint(context.state.abort == nil ? Color.orange : Color.red)
        }
    }
}

/// The T-clock: a running clock ticks by itself from its T-0 (no updates
/// needed); a held clock shows the app's text.
struct ClockText: View {
    let state: GS26LiveActivityAttributes.ContentState

    var body: some View {
        Group {
            if let target = state.clockTarget, state.clockKind == "tminus" {
                HStack(spacing: 2) {
                    Text("T-")
                    // Stops at 0:00; the app switches to T+ at T-0.
                    Text(timerInterval: Date()...max(target, Date()), countsDown: true)
                }
            } else if let target = state.clockTarget, state.clockKind == "tplus" {
                HStack(spacing: 2) {
                    Text("T+")
                    Text(target, style: .timer)
                }
            } else {
                Text(state.clockText)
            }
        }
        .monospacedDigit()
        .multilineTextAlignment(.trailing)
        .lineLimit(1)
    }
}

struct StateBadge: View {
    let state: GS26LiveActivityAttributes.ContentState

    var body: some View {
        if state.abort != nil {
            Image(systemName: "exclamationmark.octagon.fill").foregroundColor(.red)
        } else if state.reconnecting {
            Image(systemName: "wifi.exclamationmark").foregroundColor(.yellow)
        } else {
            Image(systemName: "dot.radiowaves.left.and.right").foregroundColor(.orange)
        }
    }
}

struct AbortBanner: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.caption.weight(.bold))
            .foregroundColor(.white)
            .lineLimit(1)
            .padding(.horizontal, 8)
            .padding(.vertical, 2)
            .frame(maxWidth: .infinity)
            .background(Color.red, in: RoundedRectangle(cornerRadius: 6))
    }
}

struct ReadingsRow: View {
    let readings: [GS26LiveActivityAttributes.Reading]

    var body: some View {
        if !readings.isEmpty {
            HStack(alignment: .top, spacing: 8) {
                ForEach(Array(readings.prefix(4).enumerated()), id: \.offset) { _, reading in
                    VStack(spacing: 1) {
                        Text(reading.label)
                            .font(.caption2)
                            .foregroundColor(.secondary)
                            .lineLimit(1)
                        Text(reading.unit.isEmpty ? reading.value : "\(reading.value) \(reading.unit)")
                            .font(.caption.weight(.semibold))
                            .monospacedDigit()
                            .lineLimit(1)
                            .minimumScaleFactor(0.7)
                    }
                    .frame(maxWidth: .infinity)
                }
            }
        }
    }
}

struct LockScreenView: View {
    let station: String
    let state: GS26LiveActivityAttributes.ContentState
    let stale: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                StateBadge(state: state)
                VStack(alignment: .leading, spacing: 1) {
                    Text(state.title)
                        .font(.headline)
                        .lineLimit(1)
                    Text(subtitle)
                        .font(.caption)
                        .foregroundColor(.secondary)
                        .lineLimit(1)
                }
                Spacer(minLength: 8)
                ClockText(state: state)
                    .font(.title2.weight(.semibold))
                    .frame(maxWidth: 140, alignment: .trailing)
            }
            if let abort = state.abort {
                AbortBanner(text: abort)
            }
            ReadingsRow(readings: state.readings)
        }
        .padding(14)
        .foregroundColor(.white)
        .opacity(stale ? 0.6 : 1)
    }

    private var subtitle: String {
        if stale { return "\(station) · no update from the app" }
        if state.reconnecting { return "\(station) · reconnecting" }
        return station
    }
}
