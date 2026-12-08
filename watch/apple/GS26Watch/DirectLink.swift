import CryptoKit
import Foundation
import Security
import WatchCore

/// The watch's own connection to the station, used while the phone app is
/// suspended or out of reach. The phone provisions the station address and
/// a scoped watch token (WatchConnectivity user info, delivered even after
/// the phone app is suspended); the token lives only in the keychain.
///
/// Polls `GET /api/watch/status` with URLSession while the app is in the
/// foreground and the phone's data is not fresh (plain HTTP requests, no
/// long-lived sockets), and sends page actions to the ordinary
/// `POST /api/command` with the token, so the station's authorization and
/// admission apply exactly as for the phone. All state changes happen on the
/// main queue.
final class DirectLink: ObservableObject {
    @Published private(set) var provision: DirectProvision?
    @Published private(set) var snapshot: Snapshot?
    @Published private(set) var receivedAtMs: Int64?
    @Published private(set) var lastError: String?
    @Published private(set) var polling = false
    /// The watch's Actions lock (WatchCore `ActionsLock`): locked on every
    /// launch, held in memory only (never stored or synced). Locked: `send`
    /// refuses every command but Abort (WatchCore `commandGate`); this is the only way
    /// a command leaves the watch. Locks again by itself 60 s after the
    /// unlock and when the app goes to the background (RootView).
    @Published private(set) var actionsUnlocked = false

    private enum Keys {
        static let provision = "gs26.direct.provision"
    }

    private let defaults = UserDefaults.standard
    private let trust = TrustDelegate()
    private lazy var session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 8
        config.timeoutIntervalForResource = 10
        config.waitsForConnectivity = false
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        return URLSession(configuration: config, delegate: trust, delegateQueue: nil)
    }()
    private var timer: Timer?
    private var inFlight = false
    private let actionsLock = ActionsLock()
    private var relock: DispatchWorkItem?
    /// `seq` of the provisioning applied last (also a disabled one), so an
    /// older copy arriving late is ignored (WatchCore `supersedes`).
    private var appliedSeq: Int64?
    /// The station refused the held provisioning (HTTP 401 or not the
    /// pinned certificate): any provisioning from the phone replaces it.
    private var heldRefused = false
    /// The last `direct_rejected` sent: reason, provisioning seq, when.
    private var lastRejection: (reason: String, seq: Int64?, atMs: Int64)?
    /// Tells the phone the station refused the direct link (PhoneLink sends
    /// `direct_rejected`; the phone resends or issues a new token).
    var onRejected: ((_ reason: String, _ seq: Int64?) -> Void)?

    init() {
        // An earlier build stored an Actions on/off switch; nothing reads it now.
        defaults.removeObject(forKey: ActionsLock.legacyStorageKey)
        if let data = defaults.data(forKey: Keys.provision),
           var stored = try? JSONDecoder().decode(DirectProvision.self, from: data) {
            appliedSeq = stored.seq
            stored.token = Keychain.token()
            if stored.configured {
                provision = stored
                trust.provisionRule = stored.trust
            }
        }
    }

    var configured: Bool { provision?.configured ?? false }

    /// Monotonic milliseconds for the lock (a wall-clock change cannot keep
    /// it unlocked).
    private static func uptimeMs() -> Int64 { Int64(ProcessInfo.processInfo.systemUptime * 1000) }

    /// After the user confirmed "Unlock actions?" (the lock glyph or a locked button).
    func unlockActions() {
        actionsLock.unlock(nowMs: Self.uptimeMs())
        actionsUnlocked = true
        relock?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.lockActions() }
        relock = work
        DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(Int(ActionsLock.relockAfterMs)), execute: work)
    }

    /// The lock glyph tapped while unlocked, the app went to the background,
    /// or 60 s passed.
    func lockActions() {
        relock?.cancel()
        relock = nil
        actionsLock.lock()
        actionsUnlocked = false
    }

    // MARK: Provisioning (from PhoneLink, on the main queue)

    func apply(provisionJSON json: String) {
        guard let next = DirectProvision.parse(json) else { return }
        // A queued copy arriving after a newer live one would bring back a
        // token the station already replaced ("watch token not accepted").
        guard next.supersedes(heldSeq: appliedSeq, heldRefused: heldRefused) else {
            tileLog.info("direct-link provisioning \(next.seq ?? -1) ignored: older than \(self.appliedSeq ?? -1)")
            return
        }
        appliedSeq = next.seq ?? appliedSeq
        heldRefused = false
        if next.configured, let token = next.token {
            Keychain.setToken(token)
        } else {
            Keychain.deleteToken()
        }
        var stored = next
        stored.token = nil
        if let data = try? JSONEncoder().encode(stored) { defaults.set(data, forKey: Keys.provision) }
        if !next.configured || provision?.base != next.base {
            snapshot = nil
            receivedAtMs = nil
        }
        provision = next.configured ? next : nil
        // The pinned station certificate (else the phone's skip) for this
        // station only; every other host is verified as usual.
        trust.provisionRule = next.configured ? next.trust : nil
        lastError = nil
    }

    /// The station refused the direct link: tell the phone once per
    /// provisioning and reason, at most every 30 s
    /// (`directRejectedMinIntervalMs`).
    private func noteRefused(_ reason: String) {
        heldRefused = true
        let seq = provision?.seq
        let now = currentTimeMs()
        if let last = lastRejection,
           (last.reason == reason && last.seq == seq) || now - last.atMs < directRejectedMinIntervalMs {
            return
        }
        lastRejection = (reason, seq, now)
        tileLog.error("station refused the direct link (\(reason, privacy: .public)); asking the phone")
        onRejected?(reason, seq)
    }

    // MARK: Polling

    /// Runs the poll timer while `active` (the app is in the foreground).
    /// Each tick asks `request` for the status URL, or nil when the route
    /// logic (WatchCore `shouldPollDirect`) says not to poll now.
    func setActive(_ active: Bool, intervalMs: Int64, request: @escaping () -> URL?) {
        timer?.invalidate()
        timer = nil
        guard active else {
            if polling { polling = false }
            return
        }
        let tick: () -> Void = { [weak self] in
            guard let self else { return }
            let url = request()
            // Only publish real changes: every set re-renders the views.
            if self.polling != (url != nil) { self.polling = url != nil }
            if let url { self.poll(url) }
        }
        tick()
        timer = Timer.scheduledTimer(withTimeInterval: Double(max(1_000, intervalMs)) / 1000, repeats: true) { _ in tick() }
    }

    private func poll(_ url: URL) {
        guard !inFlight, let token = provision?.token, let address = provision?.address else { return }
        inFlight = true
        var request = URLRequest(url: url)
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        session.dataTask(with: request) { [weak self] data, response, error in
            let status = (response as? HTTPURLResponse)?.statusCode
            let text = data.flatMap { String(data: $0, encoding: .utf8) }
            DispatchQueue.main.async {
                guard let self else { return }
                self.inFlight = false
                if let error {
                    self.lastError = Self.describe(error)
                    // Refused by the trust delegate: not the pinned certificate.
                    if let reason = directRejection(status: nil,
                                                    certificateRefused: (error as? URLError)?.code == .cancelled) {
                        self.noteRefused(reason)
                    }
                    return
                }
                guard status == 200 else {
                    self.lastError = status == 401 ? "watch token not accepted" : "HTTP \(status ?? 0)"
                    if let reason = directRejection(status: status, certificateRefused: false) {
                        self.noteRefused(reason)
                    }
                    return
                }
                guard let text, var snap = Snapshot.parse(text) else {
                    self.lastError = "unreadable reply"
                    return
                }
                if var station = snap.station, station.address.isEmpty {
                    station.address = address
                    snap.station = station
                }
                self.snapshot = snap
                self.receivedAtMs = currentTimeMs()
                self.lastError = nil
            }
        }.resume()
    }

    // MARK: Map tiles

    /// One map tile from the station (`GET /tiles/{z}/{x}/{y}.jpg`) at
    /// `source` (WatchCore `TileSource`: the provisioned base with the watch
    /// token, or the phone's station base without one; the station serves
    /// tiles without a login). `done` runs on the main queue with the bytes
    /// (nil when there are none) and the answer (WatchCore
    /// `TileFetchOutcome`) for the map's "No map tiles: ..." line.
    func fetchTile(_ key: String, from source: TileSource, done: @escaping (Data?, TileFetchOutcome) -> Void) {
        guard let url = source.url(key) else {
            done(nil, .failed("bad tile key"))
            return
        }
        // The phone's trust for this station (pinned certificate, else a
        // skip for that host only); every other host is verified as usual.
        trust.tileRule = source.trust
        var request = URLRequest(url: url)
        if let token = source.token {
            request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }
        request.setValue("image/jpeg", forHTTPHeaderField: "Accept")
        request.timeoutInterval = 8
        session.dataTask(with: request) { data, response, error in
            let status = (response as? HTTPURLResponse)?.statusCode
            let outcome = TileFetchOutcome.of(status: status, bytes: data?.count ?? 0,
                                              error: error.map { Self.describe($0) },
                                              untrusted: error.map { Self.isCertificateFailure($0) } ?? false)
            let bytes = outcome == .tile ? data : nil
            DispatchQueue.main.async { done(bytes, outcome) }
        }.resume()
    }

    // MARK: Actions

    /// Sends one page action; `done` runs on the main queue. The caller has
    /// already shown the confirmation; this never retries (a retry could
    /// send the command twice). `abort`: the action is Abort, which the
    /// Actions lock never holds back.
    func send(_ cmd: String, abort: Bool, done: @escaping (ActionResult) -> Void) {
        // The watch's Actions lock is locked: nothing but Abort leaves the watch.
        if let refused = commandGate(actionsUnlocked: actionsLock.isUnlocked(nowMs: Self.uptimeMs()), abort: abort) {
            done(refused)
            return
        }
        guard let provision, provision.configured, let token = provision.token,
              let url = commandURL(base: provision.base)
        else {
            done(ActionResult(.refused, "Refused: the direct link is not set up on the phone."))
            return
        }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = commandBody(cmd)
        request.timeoutInterval = 10
        session.dataTask(with: request) { data, response, error in
            let result: ActionResult
            if let error {
                result = actionOutcome(status: nil, body: "", error: Self.describe(error))
            } else {
                let status = (response as? HTTPURLResponse)?.statusCode
                result = actionOutcome(status: status, body: data.map { String(decoding: $0, as: UTF8.self) } ?? "", error: nil)
            }
            DispatchQueue.main.async { done(result) }
        }.resume()
    }

    /// The request failed on the station's certificate: not trusted by the
    /// system and no exception, or refused because it is not the pinned one
    /// (the trust delegate cancels the challenge: `cancelled`).
    static func isCertificateFailure(_ error: Error) -> Bool {
        guard let e = error as? URLError else { return false }
        switch e.code {
        case .secureConnectionFailed, .serverCertificateUntrusted, .serverCertificateHasBadDate,
             .serverCertificateNotYetValid, .serverCertificateHasUnknownRoot, .cancelled:
            return true
        default:
            return false
        }
    }

    private static func describe(_ error: Error) -> String {
        guard let e = error as? URLError else { return error.localizedDescription }
        switch e.code {
        case .timedOut: return "timed out"
        case .notConnectedToInternet, .networkConnectionLost: return "no network"
        case .cannotFindHost, .dnsLookupFailed: return "host not found"
        case .cannotConnectToHost: return "connection refused"
        case .secureConnectionFailed, .serverCertificateUntrusted, .serverCertificateHasBadDate,
             .serverCertificateNotYetValid, .serverCertificateHasUnknownRoot:
            return "TLS certificate not trusted"
        case .cancelled: return "TLS certificate not the one the phone trusts"
        case .appTransportSecurityRequiresSecureConnection: return "blocked by App Transport Security"
        default: return e.localizedDescription
        }
    }
}

/// Answers TLS server-trust challenges with the phone's trust for its
/// station (WatchCore `StationTrust`, docs/watch-companion.md "Station
/// trust"): the provisioned direct link's skip for its host, and the tile
/// source's pinned certificate (or, without a fingerprint, its skip) for the
/// station host. A pinned host accepts only the certificate whose leaf
/// SHA-256 matches and refuses any other; every other host gets the
/// system's default verification. Validation is never turned off globally.
final class TrustDelegate: NSObject, URLSessionDelegate {
    private let lock = NSLock()
    private var provision: StationTrust?
    private var tile: StationTrust?

    var provisionRule: StationTrust? {
        get { lock.lock(); defer { lock.unlock() }; return provision }
        set { lock.lock(); provision = newValue; lock.unlock() }
    }

    var tileRule: StationTrust? {
        get { lock.lock(); defer { lock.unlock() }; return tile }
        set { lock.lock(); tile = newValue; lock.unlock() }
    }

    /// Hex SHA-256 of the presented leaf certificate (DER).
    static func leafSHA256(_ trust: SecTrust) -> String? {
        guard let chain = SecTrustCopyCertificateChain(trust) as? [SecCertificate], let leaf = chain.first
        else { return nil }
        let der = SecCertificateCopyData(leaf) as Data
        return SHA256.hash(data: der).map { String(format: "%02x", $0) }.joined()
    }

    func urlSession(_ session: URLSession, didReceive challenge: URLAuthenticationChallenge,
                    completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        let space = challenge.protectionSpace
        guard space.authenticationMethod == NSURLAuthenticationMethodServerTrust,
              let serverTrust = space.serverTrust
        else {
            completionHandler(.performDefaultHandling, nil)
            return
        }
        // The tile source's pin first: a pinned station never falls back to a skip.
        let rules = [tileRule, provisionRule].compactMap { $0 }
        let presented = rules.isEmpty ? nil : Self.leafSHA256(serverTrust)
        switch StationTrust.decide(rules, host: space.host, port: space.port, presentedSHA256: presented) {
        case .accept:
            completionHandler(.useCredential, URLCredential(trust: serverTrust))
        case .reject:
            tileLog.error("station certificate refused for \(space.host, privacy: .public): not the one the phone trusts")
            completionHandler(.cancelAuthenticationChallenge, nil)
        case .systemDefault:
            completionHandler(.performDefaultHandling, nil)
        }
    }
}

/// The watch token in the watch keychain (this device only; readable after
/// first unlock so polling works with the screen dimmed).
enum Keychain {
    private static let service = "com.UBSEDS.GS26.watch.direct"
    private static let account = "watch-token"

    private static var query: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: account]
    }

    static func token() -> String? {
        var q = query
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func setToken(_ token: String) {
        let attributes: [String: Any] = [kSecValueData as String: Data(token.utf8),
                                         kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]
        if SecItemUpdate(query as CFDictionary, attributes as CFDictionary) == errSecItemNotFound {
            var add = query
            add.merge(attributes) { $1 }
            SecItemAdd(add as CFDictionary, nil)
        }
    }

    static func deleteToken() {
        SecItemDelete(query as CFDictionary)
    }
}
