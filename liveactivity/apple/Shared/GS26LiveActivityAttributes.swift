import Foundation

#if canImport(ActivityKit)
import ActivityKit

/// The Live Activity's data. Compiled into both GS26LiveActivityKit (the app
/// side, which starts and updates the activity) and the GS26LiveActivity
/// widget extension (which draws it): ActivityKit matches the two by this
/// type's name, so there is exactly one definition, in this file.
@available(iOS 16.1, *)
public struct GS26LiveActivityAttributes: ActivityAttributes {
    /// One station-chosen reading (`live_summary` in the station's layout).
    public struct Reading: Codable, Hashable {
        public var label: String
        public var value: String
        public var unit: String

        public init(label: String, value: String, unit: String) {
            self.label = label
            self.value = value
            self.unit = unit
        }
    }

    public struct ContentState: Codable, Hashable {
        /// The operator state ("In flight · Descent").
        public var title: String
        /// `tminus`, `tplus` or `idle`.
        public var clockKind: String
        /// T-0 of a running clock; the system ticks the clock from it.
        public var clockTarget: Date?
        /// A held clock's text ("T- 00:30"); empty when idle.
        public var clockText: String
        /// What aborted, while an abort is active.
        public var abort: String?
        public var reconnecting: Bool
        public var readings: [Reading]

        public init(title: String, clockKind: String, clockTarget: Date?, clockText: String,
                    abort: String?, reconnecting: Bool, readings: [Reading]) {
            self.title = title
            self.clockKind = clockKind
            self.clockTarget = clockTarget
            self.clockText = clockText
            self.abort = abort
            self.reconnecting = reconnecting
            self.readings = readings
        }
    }

    /// The station's name; an activity belongs to one station.
    public var station: String

    public init(station: String) {
        self.station = station
    }
}
#endif
