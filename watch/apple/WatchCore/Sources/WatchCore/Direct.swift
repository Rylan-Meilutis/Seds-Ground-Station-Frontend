import Foundation

// Direct link to the station (docs/watch-companion.md "Direct link"). The
// phone provisions the station address and a scoped watch token; while the
// phone's data is not fresh the watch polls GET /api/watch/status itself and
// sends page actions to POST /api/command with the token. Checked against
// watch/test-vectors.json (link_route, action_outcome, action_button,
// provision, direct_status.merge), the same vectors as the Wear OS core.

/// Where the shown data comes from.
public enum LinkRoute: String, Equatable {
    case phone, direct, none
}

/// The phone's data is fresh enough to prefer it: recent, and the phone is
/// connected to a station (or showing its demo).
public func phoneIsFresh(mode: Mode?, ageMs: Int64?, freshMs: Int64) -> Bool {
    guard let mode, let ageMs else { return false }
    return mode != .noStation && ageMs <= freshMs
}

/// Prefer the phone while its data is fresh; otherwise fresh direct data;
/// otherwise whichever is newer.
public func chooseRoute(phoneMode: Mode?, phoneAgeMs: Int64?, directAgeMs: Int64?, freshMs: Int64) -> LinkRoute {
    if phoneIsFresh(mode: phoneMode, ageMs: phoneAgeMs, freshMs: freshMs) { return .phone }
    if let direct = directAgeMs, direct <= freshMs { return .direct }
    switch (phoneAgeMs, directAgeMs) {
    case let (phone?, direct?): return direct < phone ? .direct : .phone
    case (.some, nil): return .phone
    case (nil, .some): return .direct
    case (nil, nil): return .none
    }
}

/// Poll the station only while the app is in front, the phone provisioned
/// the link and the phone's data is not fresh.
public func shouldPollDirect(phoneMode: Mode?, phoneAgeMs: Int64?, freshMs: Int64, foreground: Bool, configured: Bool) -> Bool {
    foreground && configured && !phoneIsFresh(mode: phoneMode, ageMs: phoneAgeMs, freshMs: freshMs)
}

/// Phone data older than this is not preferred (three missed snapshots at
/// the foreground rate, at least 6 s).
public func phoneFreshMs(_ power: Power) -> Int64 {
    let active: Int64
    switch power {
    case .saver: active = 5_000
    case .balanced: active = 2_000
    case .recovery: active = 1_000
    }
    return max(6_000, 3 * active)
}

/// How often the watch polls the station itself.
public func directPollMs(_ power: Power) -> Int64 {
    switch power {
    case .saver: return 5_000
    case .balanced: return 3_000
    case .recovery: return 2_000
    }
}

// MARK: Provisioning

/// The phone's direct-link message (`type: direct`).
public struct DirectProvision: Codable, Equatable {
    public var enabled: Bool
    public var addresses: [String]
    /// Kept in the keychain only; nil in any other stored copy.
    public var token: String?
    public var expiresAtMs: Int64?
    public var username: String
    public var station: String
    public var skipTLS: Bool
    public var commands: [String]
    /// The token may join voice chat (granted by the station only with the
    /// voice transmit permission).
    public var voice: Bool
    /// Orders provisionings: the phone sends each one live and queued, so
    /// an older copy can arrive after a newer one (`supersedes`). Absent
    /// from an older phone.
    public var seq: Int64?
    /// Lower-case hex SHA-256 of the station's leaf certificate: the direct
    /// link accepts exactly that certificate for `base`, whatever names it
    /// carries (`StationTrust`; a pin wins over `skipTLS`). Absent while
    /// the phone has not read it, and from an older phone.
    public var tlsSHA256: String?

    enum CodingKeys: String, CodingKey {
        case enabled, addresses, token, username, station, commands, voice, seq
        case expiresAtMs = "expires_at_ms", skipTLS = "skip_tls", tlsSHA256 = "tls_sha256"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        enabled = c.soft(.enabled, false)
        addresses = c.soft(.addresses, [])
        token = c.softOptional(.token)
        expiresAtMs = c.softOptional(.expiresAtMs)
        username = c.soft(.username, "")
        station = c.soft(.station, "")
        skipTLS = c.soft(.skipTLS, false)
        commands = c.soft(.commands, [])
        voice = c.soft(.voice, false)
        seq = c.softOptional(.seq)
        tlsSHA256 = StationTrust.normalizedPin(c.softOptional(.tlsSHA256))
    }

    /// Parses the phone's message; nil for another version or type.
    public static func parse(_ json: String) -> DirectProvision? {
        struct Header: Decodable { let v: Int?; let type: String? }
        guard let data = json.data(using: .utf8),
              let header = try? JSONDecoder().decode(Header.self, from: data),
              header.v == protocolVersion, header.type == "direct"
        else { return nil }
        return try? JSONDecoder().decode(DirectProvision.self, from: data)
    }

    /// First address without a trailing slash.
    public var base: String {
        var b = addresses.first ?? ""
        while b.hasSuffix("/") { b.removeLast() }
        return b
    }

    /// host[:port] of `base`.
    public var address: String {
        var rest = Substring(base)
        if let r = rest.range(of: "://") { rest = rest[r.upperBound...] }
        return String(rest.split(separator: "/", maxSplits: 1, omittingEmptySubsequences: false).first ?? "")
    }

    /// The watch can reach the station by itself.
    public var configured: Bool {
        enabled && !(token ?? "").isEmpty && !base.isEmpty
    }

    /// The TLS rule for the direct link (`StationTrust`): the pinned
    /// certificate, else the phone's skip, for `base` only.
    public var trust: StationTrust? { StationTrust.of(base: base, sha256: tlsSHA256, skipTLS: skipTLS) }

    /// Whether this provisioning replaces the one applied last (`heldSeq`,
    /// nil when none or from an older phone): not when it is older. A
    /// queued copy can arrive after a newer live one; applying it would
    /// bring back a token the station already replaced. `heldRefused`: the
    /// station refused the held one, so any provisioning is worth a try.
    public func supersedes(heldSeq: Int64?, heldRefused: Bool = false) -> Bool {
        guard let seq, let heldSeq, !heldRefused else { return true }
        return seq >= heldSeq
    }
}

/// Why the station refused the direct link, reported to the phone
/// (`direct_rejected`), or nil for any other failure: `token` for HTTP 401,
/// `certificate` when the trust delegate refused a certificate that is not
/// the pinned one.
public func directRejection(status: Int?, certificateRefused: Bool) -> String? {
    if certificateRefused { return "certificate" }
    return status == 401 ? "token" : nil
}

/// At most one `direct_rejected` per provisioning and reason, and none
/// within `directRejectedMinIntervalMs` of the last.
public let directRejectedMinIntervalMs: Int64 = 30_000

// MARK: Requests

public func statusURL(base: String, units: Units, actions: [String], staleAfterS: Int) -> URL? {
    var c = URLComponents(string: base + "/api/watch/status")
    c?.queryItems = [
        URLQueryItem(name: "units", value: units.rawValue),
        URLQueryItem(name: "stale_after_s", value: String(staleAfterS)),
    ] + (actions.isEmpty ? [] : [URLQueryItem(name: "actions", value: actions.joined(separator: ","))])
    return c?.url
}

public func commandURL(base: String) -> URL? {
    URL(string: base + "/api/command")
}

/// The station's map tile (read-only; allowed for the watch token).
public func tileURL(base: String, key: String) -> URL? {
    guard TileId.parse(key) != nil else { return nil }
    return URL(string: base + "/tiles/" + key + ".jpg")
}

/// `POST /api/command` takes the command name as a JSON string.
public func commandBody(_ cmd: String) -> Data {
    (try? JSONEncoder().encode(cmd)) ?? Data()
}

/// Every action on the shown pages, in page order.
public func pageActionCommands(_ pages: [Page]) -> [String] {
    var out: [String] = []
    for page in pages {
        for action in page.actions where !out.contains(action.cmd) { out.append(action.cmd) }
    }
    return out
}

// MARK: Actions

public enum ActionOutcome: String, Equatable {
    case accepted, refused, unknown
}

public struct ActionResult: Equatable {
    public var outcome: ActionOutcome
    public var text: String

    public init(_ outcome: ActionOutcome, _ text: String) {
        self.outcome = outcome
        self.text = text
    }
}

/// What a press of a page action ended in, from the HTTP reply of
/// POST /api/command (or the network error).
public func actionOutcome(status: Int?, body: String, error: String?) -> ActionResult {
    let detail = String(body.trimmingCharacters(in: .whitespacesAndNewlines).prefix(120))
    if let error { return ActionResult(.unknown, "Outcome unknown: \(error). Check the station.") }
    guard let status else { return ActionResult(.unknown, "Outcome unknown. Check the station.") }
    switch status {
    case 200..<300:
        return ActionResult(.accepted, detail.isEmpty ? "Accepted" : "Accepted: \(detail)")
    case 401:
        return ActionResult(.refused, "Refused: the watch token was not accepted. Open the GS app on the phone.")
    case 408, 429, 500...:
        return ActionResult(.unknown, "Outcome unknown (HTTP \(status)). Check the station.")
    case 400..<500:
        return ActionResult(.refused, detail.isEmpty ? "Refused (HTTP \(status))" : "Refused: \(detail)")
    default:
        return ActionResult(.unknown, "Outcome unknown (HTTP \(status)). Check the station.")
    }
}

public enum ConfirmStyle: String, Equatable {
    /// Abort: tap, then confirm.
    case tap
    /// Everything else: confirm screen, then press and hold.
    case hold
}

public struct ActionButtonState: Equatable {
    public var enabled: Bool
    public var note: String?
    public var confirm: ConfirmStyle
    /// Disabled only by the watch's Actions lock: dimmed with a lock badge;
    /// a tap asks to unlock.
    public var locked: Bool
    /// An Abort that stays pressable but whose press cannot go out from this
    /// watch now: the press shows `abortNotSent` with this reason and sends
    /// nothing.
    public var notSent: String?

    public init(enabled: Bool, note: String?, confirm: ConfirmStyle, locked: Bool = false, notSent: String? = nil) {
        self.enabled = enabled
        self.note = note
        self.confirm = confirm
        self.locked = locked
        self.notSent = notSent
    }
}

/// What a press on a pressable Abort that cannot go out shows
/// (`ActionButtonState.notSent`).
public func abortNotSent(_ reason: String) -> ActionResult {
    var text = reason
    while text.hasSuffix(".") { text.removeLast() }
    return ActionResult(.refused, "ABORT not sent: \(text)")
}

/// How a page action button looks. While the watch's Actions lock is locked
/// (`actionsUnlocked` false) every button but Abort is disabled: one that
/// could be pressed once unlocked shows the lock (`locked`, note
/// `actionsLockedNote`); one disabled for another reason keeps that reason.
/// Abort bypasses the lock (never dimmed, badged or asking to unlock): a
/// manual Abort is never delayed.
/// An action this account cannot send (`unavailable`: not signed in, no
/// permission) is disabled with that reason. Abort is never disabled (Rylan,
/// 2026-12-29): while it is unavailable or the direct link is not set up it
/// stays pressable with that reason as its note, and a press says "ABORT not
/// sent: (reason)" (`notSent`); the policy and stale data never hold it back
/// (the station admits a manual Abort under every policy). Everything else
/// follows the station's enable state and needs fresh data.
public func actionButton(abort: Bool, state: ActionState?, fresh: Bool, token: Bool,
                         unavailable: String? = nil, actionsUnlocked: Bool = true) -> ActionButtonState {
    let open = unlockedButton(abort: abort, state: state, fresh: fresh, token: token, unavailable: unavailable)
    // The watch's own lock: nothing but Abort can be pressed until it is unlocked.
    if !actionsUnlocked && !abort && open.enabled {
        return ActionButtonState(enabled: false, note: actionsLockedNote, confirm: open.confirm, locked: true)
    }
    return open
}

private func unlockedButton(abort: Bool, state: ActionState?, fresh: Bool, token: Bool,
                            unavailable: String?) -> ActionButtonState {
    let confirm: ConfirmStyle = abort ? .tap : .hold
    // Not sendable from this account (shown so the tab lists every action).
    // Abort stays pressable: its press says why it was not sent.
    if let unavailable {
        return ActionButtonState(enabled: abort, note: unavailable, confirm: confirm, notSent: abort ? unavailable : nil)
    }
    let noLink = "Direct link not set up on the phone"
    guard token else { return ActionButtonState(enabled: abort, note: noLink, confirm: confirm, notSent: abort ? noLink : nil) }
    if abort { return ActionButtonState(enabled: true, note: state?.reason, confirm: confirm) }
    guard fresh else { return ActionButtonState(enabled: false, note: "No fresh station data", confirm: confirm) }
    guard let state, state.enabled else {
        return ActionButtonState(enabled: false, note: state?.reason ?? "Disabled by the station", confirm: confirm)
    }
    return ActionButtonState(enabled: true, note: nil, confirm: confirm)
}

/// Where the phone signs in (Settings → Account on the GS phone app).
public let phoneSignInPlace = "GS app on the phone → Settings → Account → Sign in"

/// The watch's "Use direct link" row. The setting (`pref`) asks the phone to
/// provision the link, which it does only for a named account the station
/// authorises. Without credentials the row never shows on: off and disabled
/// until the phone is signed in, keeping the user's choice (it turns on once
/// set up). `direct_link_setting` vectors; same as the Wear core
/// `DirectLinkRow.of`.
public struct DirectLinkRow: Equatable {
    public var shownOn: Bool
    public var enabled: Bool
    public var note: String?

    public init(pref: Bool, configured: Bool, phoneSignedIn: Bool) {
        if configured {
            (shownOn, enabled, note) = (pref, true, nil)
        } else if phoneSignedIn {
            (shownOn, enabled) = (pref, true)
            note = pref ? "Setting up with the station…" : "Off: the watch reads the station only through the phone."
        } else if pref {
            (shownOn, enabled, note) = (false, false, "Not set up: turns on once you sign in (\(phoneSignInPlace)).")
        } else {
            (shownOn, enabled, note) = (false, false, "Not set up: sign in first (\(phoneSignInPlace)), then turn it on here.")
        }
    }
}
