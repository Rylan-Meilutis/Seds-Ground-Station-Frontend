import Foundation

// When the watch may launch the phone app (docs/watch-companion.md, "When
// the watch wakes the phone app").
//
// On watchOS `WCSession.isReachable` is true whenever the iPhone is in
// range, and `sendMessage` then launches the iPhone app in the background if
// it is not running, also after the user closed it. That is allowed only on
// demand: the watch needs something only the phone has (the user opened the
// watch app without fresh data, edited a setting, started or stopped
// sharing a search track). Heartbeats (`activity`), greetings from a
// background wake-up, tile reports and voice go live only to a phone app
// this watch has just heard live (a `sendMessage` from it, which only a
// running phone app sends); otherwise they are queued with
// `transferUserInfo` (delivered when the phone app next runs, never
// launching it) or dropped. A launch by the watch only syncs: the phone
// starts no background location until the user opens it.

/// A live message from the phone within this long means its app runs.
public let phoneHeardLiveWindowMs: Int64 = 10_000

/// At most one launching `hello` per this long (the user opening the watch
/// app repeatedly wakes the phone once).
public let phoneDemandHelloMinIntervalMs: Int64 = 60_000

/// How a watch -> phone message goes out.
public enum PhoneDelivery: Equatable {
    /// `sendMessage` (may launch the phone app when `demand`).
    case live
    /// `transferUserInfo`: delivered when the phone app next runs.
    case queued
    /// Only useful live and not worth launching the phone app for.
    case drop
}

/// The phone app was heard live within [phoneHeardLiveWindowMs].
public func phoneAppRunning(heardLiveAgeMs: Int64?) -> Bool {
    guard let age = heardLiveAgeMs else { return false }
    return age >= 0 && age <= phoneHeardLiveWindowMs
}

/// The delivery for one message. `demand`: the watch needs the phone's data
/// or a sync now, so a closed phone app may be launched for it.
public func phoneDelivery(queueable: Bool, demand: Bool, reachable: Bool, heardLiveAgeMs: Int64?) -> PhoneDelivery {
    if reachable && (demand || phoneAppRunning(heardLiveAgeMs: heardLiveAgeMs)) { return .live }
    return queueable ? .queued : .drop
}
