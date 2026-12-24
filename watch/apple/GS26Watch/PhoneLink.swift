import Combine
import os
import Foundation
import WatchConnectivity
import WatchCore

/// WatchConnectivity link to the GS26 phone app plus the direct link to the
/// station. Receives snapshots and the direct-link provisioning from the
/// phone and sends it only `hello`, `activity` and `settings` messages. The
/// shown data comes from the phone while its data is fresh, otherwise from
/// the station itself (WatchCore `chooseRoute`).
///
/// The link stays up (live snapshots from the phone, the station polled
/// directly when the phone's data is not fresh) while the app is on screen,
/// also with the wrist down (Always On, scene phase `inactive`), and while
/// it runs in the background for a voice call or a shared search track.
/// Build 41 dropped to the phone's 30 s background rate as soon as the wrist
/// went down, which the 15 s link timeout showed as "link lost" every time.
final class PhoneLink: NSObject, ObservableObject, WCSessionDelegate {
    /// Where the app is, from the scene phase.
    enum Presence: Equatable {
        case active, inactive, background
    }

    /// The phone's last snapshot (pages, settings, catalog, values).
    @Published private(set) var phoneSnapshot: Snapshot? = nil
    @Published private(set) var phoneReceivedAtMs: Int64? = nil
    /// Local settings edit not yet echoed back by the phone.
    @Published private(set) var pendingSettings: WatchSettings? = nil
    /// WCSession.isReachable: the iPhone is in range. A message would launch
    /// its GS app if it is not running, so live messages also need
    /// `phoneHeardLiveAtMs` (WatchCore `phoneDelivery`).
    @Published private(set) var phoneReachable = false
    /// When the phone app last sent a live message (only a running phone app
    /// does). Watch → phone messages go live only within
    /// `phoneHeardLiveWindowMs` of it, so the watch never launches a closed
    /// phone app (docs/watch-companion.md).
    private var phoneHeardLiveAtMs: Int64?

    private let directKey = "gs26_direct"
    private let mapKey = "gs26_map"
    private let tileKey = "gs26_tile"
    /// A live tile's JPEG bytes (with `tileKey` and `set`).
    private let liveTileDataKey = "gs26_tile_data"

    private enum Keys {
        static let snapshot = "gs26.snapshot.json"
        static let receivedAt = "gs26.snapshot.receivedAtMs"
    }

    private let defaults = UserDefaults.standard
    private var presence = Presence.background
    /// A voice call or a shared search track keeps the app running in the
    /// background.
    private var backgroundWork = false
    /// When the app came back on screen from the background.
    private var resumedAtMs: Int64?
    /// The app went to the background (or just launched with a stored
    /// snapshot) and has not been active since.
    private var wasInBackground = true
    private var currentPage: String?
    private var activityTimer: Timer?
    /// Direct link to the station (provisioned by the phone).
    let direct = DirectLink()
    private var directChanges: AnyCancellable?
    /// Map background tiles (from the phone, or the station in direct mode).
    let tiles = TileStore()
    private var tileChanges: AnyCancellable?
    private var reportTimer: Timer?
    private var tileMisses: [String: Int64] = [:]
    /// The station's last answer to a tile request (WatchCore
    /// `TileFetchOutcome`), for the "No map tiles: ..." line; cleared when
    /// the station tiles come from changes.
    @Published private(set) var stationTileOutcome: TileFetchOutcome?
    private var stationTileBase: String?
    /// The pin that `stationTileOutcome` was answered under (a new pin asks again).
    private var stationTilePin: String?
    /// Why the last tile fetch was skipped, logged once per change.
    private var tileSkipReason: String?
    /// Voice chat relayed by the phone (docs/watch-companion.md "Phone
    /// relay"): station messages arrive under `gs26_voice`.
    var voiceRelayHandler: (@MainActor (String) -> Void)?

    override init() {
        super.init()
        if let json = defaults.string(forKey: Keys.snapshot), let snap = Snapshot.parse(json) {
            phoneSnapshot = snap
            phoneReceivedAtMs = Int64(defaults.double(forKey: Keys.receivedAt))
        }
        directChanges = direct.objectWillChange.sink { [weak self] _ in self?.objectWillChange.send() }
        // The station refused the direct link (HTTP 401, or not the pinned
        // certificate): the phone resends its provisioning or issues a new
        // token. Live to a running phone app, else queued for its next run
        // (never launches it, like the tile report).
        direct.onRejected = { [weak self] reason, seq in
            self?.send(.directRejected(reason: reason, seq: seq))
        }
        // Views read `link.tiles`; a new tile redraws them at once.
        tileChanges = tiles.objectWillChange.sink { [weak self] _ in self?.objectWillChange.send() }
        if WCSession.isSupported() {
            WCSession.default.delegate = self
            WCSession.default.activate()
        }
    }

    // MARK: Route

    private var power: Power { settings?.power ?? .balanced }

    private func phoneAge(_ nowMs: Int64) -> Int64? {
        phoneReceivedAtMs.map { max(0, nowMs - $0) }
    }

    private func directAge(_ nowMs: Int64) -> Int64? {
        direct.receivedAtMs.map { max(0, nowMs - $0) }
    }

    /// Phone while its data is fresh, else the station itself.
    func route(nowMs: Int64 = currentTimeMs()) -> LinkRoute {
        chooseRoute(phoneMode: phoneSnapshot?.mode, phoneAgeMs: phoneAge(nowMs),
                    directAgeMs: direct.snapshot == nil ? nil : directAge(nowMs), freshMs: phoneFreshMs(power))
    }

    // MARK: Derived state

    /// The data to show: the phone's snapshot, or the station's own status
    /// with the phone's pages and settings.
    var snapshot: Snapshot? {
        if route() == .direct, let status = direct.snapshot {
            return status.mergedDirect(base: phoneSnapshot, address: direct.provision?.address ?? "")
        }
        return phoneSnapshot
    }

    var receivedAtMs: Int64? {
        route() == .direct ? direct.receivedAtMs : phoneReceivedAtMs
    }

    /// Effective settings: our pending edit, else the phone's copy.
    var settings: WatchSettings? { pendingSettings ?? phoneSnapshot?.settings }

    var isSyncing: Bool { pendingSettings != nil }

    /// Pages in display order. A pending local edit is applied at once by
    /// resolving it against the phone's catalog.
    var pages: [Page] {
        guard let snap = phoneSnapshot else { return [] }
        if let pending = pendingSettings, let catalog = snap.catalog?.pages, !catalog.isEmpty {
            return resolvedPages(pending, catalog: catalog, published: snap.pages)
        }
        return snap.pages
    }

    /// Pages as the tabs show them: `pages`, without the Actions tab and
    /// every button while the data is the phone's offline data (WatchCore
    /// `commandFreePages`). The layout editors use `pages`.
    var shownPages: [Page] {
        isOfflineData(snapshot) ? commandFreePages(pages) : pages
    }

    /// What the watch still needs before it shows its pages (WatchCore
    /// `WatchSetup`); nil once synced: the shown data (phone or direct) is
    /// at most `link_timeout_s` old, or the app is just back on screen.
    func setup(nowMs: Int64) -> WatchSetup? {
        WatchSetup.of(snapshot: snapshot, ageMs: elapsedMs(nowMs: nowMs), phoneReachable: phoneReachable,
                      resuming: resuming(nowMs: nowMs))
    }

    func connectionStatus(nowMs: Int64) -> ConnectionStatus {
        let current = route(nowMs: nowMs)
        let info = DirectInfo(configured: direct.configured, polling: direct.polling, error: direct.lastError)
        var status = ConnectionStatus(snapshot: snapshot, ageMs: elapsedMs(nowMs: nowMs), phoneReachable: phoneReachable,
                                      route: current, direct: info)
        // Just back from the background the shown data is old by design:
        // say it is updating (still showing it) instead of flashing "lost"
        // while the first live snapshot or poll is on its way.
        if resuming(nowMs: nowMs), snapshot != nil, status.phone.tone == .alert || status.phone.tone == .warn {
            status.phone = StatusLine("Updating · last data \(formatAge(elapsedMs(nowMs: nowMs))) ago", .waiting)
            status.openPhoneApp = false
            status.direct = nil
        }
        return status
    }

    /// Within the grace period after coming back on screen, while the phone
    /// or the station can still answer.
    private func resuming(nowMs: Int64) -> Bool {
        guard let at = resumedAtMs, nowMs - at < resumeGraceMs else { return false }
        return phoneReachable || direct.configured
    }

    private let resumeGraceMs: Int64 = 10_000

    /// The link is kept up now.
    var linkAlive: Bool { presence != .background || backgroundWork }

    /// The shown data is recent enough to act on.
    func dataIsFresh(nowMs: Int64) -> Bool {
        guard let snap = snapshot, snap.mode == .live else { return false }
        return elapsedMs(nowMs: nowMs) <= Int64(snap.linkTimeoutS) * 1000
    }

    func elapsedMs(nowMs: Int64) -> Int64 {
        max(0, nowMs - (receivedAtMs ?? nowMs))
    }

    /// Station enable state for a page action: the station's own status
    /// when reading it directly, else what the phone relayed.
    func actionState(_ cmd: String) -> ActionState? {
        snapshot?.actions[cmd]
    }

    /// Polls the station only while the link is kept up and the phone's data
    /// is not fresh; at the power setting's rate while active, at most every
    /// 5 s otherwise (wrist down, background). Call again when the power
    /// setting (poll rate) changes.
    func updateDirectPolling() {
        let interval = presence == .active ? directPollMs(power) : max(directPollMs(power), 5_000)
        direct.setActive(linkAlive, intervalMs: interval) { [weak self] in
            guard let self, let provision = self.direct.provision, provision.configured else { return nil }
            let now = currentTimeMs()
            guard shouldPollDirect(phoneMode: self.phoneSnapshot?.mode, phoneAgeMs: self.phoneAge(now),
                                   freshMs: phoneFreshMs(self.power), foreground: self.linkAlive,
                                   configured: true)
            else { return nil }
            let s = self.settings ?? WatchSettings()
            return statusURL(base: provision.base, units: s.units, actions: pageActionCommands(self.pages),
                             staleAfterS: s.compass.staleAfterS)
        }
    }

    func compassDisplays(reading: CompassReading, nowMs: Int64) -> [TargetDisplay] {
        // Targets come from whichever source is shown.
        guard let snap = snapshot, let at = receivedAtMs else { return [] }
        return Compass.displays(targets: snap.targets, settings: settings ?? WatchSettings(),
                                reading: reading, receivedAtMs: at, nowMs: nowMs)
    }

    // MARK: Map tiles

    /// Tells the phone which tiles the watch holds (debounced), so it sends
    /// only the missing ones.
    func scheduleTileReport(after seconds: TimeInterval) {
        reportTimer?.invalidate()
        reportTimer = Timer.scheduledTimer(withTimeInterval: seconds, repeats: false) { [weak self] _ in
            guard let self else { return }
            tileLog.info("tile report: \(self.tiles.keys.count) tiles of set \(self.tiles.manifest?.set ?? "none", privacy: .public)")
            self.send(.tiles(set: self.tiles.manifest?.set, have: self.tiles.keys.sorted()))
        }
    }

    /// Where tiles come from the station (WatchCore `TileSource`): the
    /// provisioned direct link with its token, else the station named in
    /// the phone's snapshot (`station.base`) without one (the station serves
    /// tiles to anyone; the 4343920 simulator check had a 31 min old phone
    /// snapshot and no provisioning, so no path was left and the map stayed
    /// black). The phone's snapshot, not the direct status: only the phone
    /// names the base, and with it the phone's trust for that station's
    /// certificate (`station.tls_sha256`, else `station.skip_tls`; the 66926ea Mac
    /// simulator check failed every tile with -1202 on the station's
    /// self-signed certificate, which the phone trusts).
    var tileSource: TileSource? {
        let station = phoneSnapshot?.station
        return TileSource.of(provision: direct.provision, stationBase: station?.base,
                             tlsSHA256: station?.tlsSHA256, skipTLS: station?.skipTLS ?? false)
    }

    /// Both tile paths for the map hint and the settings line ("No map
    /// tiles: phone not reachable, station not set up").
    func tileSources(nowMs: Int64) -> TileSources {
        let fresh = phoneAge(nowMs).map { $0 <= phoneFreshMs(power) } ?? false
        let phone = PhoneTilePath.of(reachable: phoneReachable, fresh: fresh,
                                     stationLink: phoneSnapshot?.station?.link)
        let source = tileSource
        let last = source?.base == stationTileBase ? stationTileOutcome : nil
        return TileSources(phone: phone, station: StationTilePath.of(source: source, last: last))
    }

    /// Fetches up to six missing map tiles for the current view straight
    /// from the station (`tileSource`) whenever the map is on and the app
    /// is in front, whether or not the phone's data is fresh: the phone's
    /// set covers only the rocket, the ground station and the RRLS, and its
    /// file transfers can lag (or, in the simulators, may not arrive), so the
    /// view must not stay black meanwhile. Fetched tiles go into the same
    /// cache (`TileStore`, least recently used first out). A tile the
    /// station did not serve is not asked for again for a minute. Every
    /// step logs to Console (subsystem com.ubseds.gs26.watch, category
    /// tiles): a skip once per reason, each request and its answer.
    func fetchMissingTiles(_ keys: [String]) {
        let source = tileSource
        let skip: String?
        if !(settings?.map.enabled ?? true) {
            skip = "map background off"
        } else if presence != .active {
            skip = "app not in front"
        } else if source == nil {
            skip = "no station: no direct link provisioned and no station base from the phone"
        } else {
            skip = nil
        }
        if skip != tileSkipReason {
            tileSkipReason = skip
            if let skip { tileLog.info("tile fetch skipped: \(skip, privacy: .public)") }
        }
        guard skip == nil, let source else { return }
        if source.base != stationTileBase || source.tlsSHA256 != stationTilePin {
            stationTilePin = source.tlsSHA256
            stationTileBase = source.base
            stationTileOutcome = nil
            tileMisses.removeAll()
            let trust = source.tlsSHA256.map { "pinned certificate sha256 \($0.prefix(12))…" }
                ?? (source.skipTLS ? "TLS verification skipped for this host (phone setting)" : "system TLS verification")
            tileLog.info("tile source: \(source.base, privacy: .public) \(source.token == nil ? "without a token (phone snapshot)" : "with the watch token", privacy: .public), \(trust, privacy: .public)")
        }
        let now = currentTimeMs()
        let wanted = keys.filter { key in
            !tiles.has(key) && (tileMisses[key].map { now - $0 > 60_000 } ?? true)
        }.prefix(6)
        for key in wanted {
            tileMisses[key] = now // retried after a minute unless it arrives
            tileLog.info("direct tile \(key, privacy: .public): requested")
            direct.fetchTile(key, from: source) { [weak self] data, outcome in
                // The watch's tile path, end to end (Console: category tiles).
                let got = data.map { "\($0.count) bytes" } ?? "none (\(String(describing: outcome)))"
                tileLog.info("direct tile \(key, privacy: .public): \(got, privacy: .public)")
                guard let self, source.base == self.stationTileBase else { return }
                // A tile beats an earlier miss or failure in the line.
                if outcome == .tile || self.stationTileOutcome != .tile { self.stationTileOutcome = outcome }
                guard let data else { return }
                self.tiles.put(data, key: key, settingsCap: self.settings?.map.capBytes)
                self.tileMisses[key] = nil
            }
        }
    }

    // MARK: Watch -> phone

    /// The scene phase and whether background work (voice, a shared search
    /// track) keeps the app running. Safe to call often: only changes act.
    func setPresence(_ next: Presence, backgroundWork work: Bool) {
        guard next != presence || work != backgroundWork else { return }
        let wasAlive = linkAlive
        let wasActive = presence == .active
        if next == .background { wasInBackground = true }
        if next == .active, wasInBackground {
            wasInBackground = false
            resumedAtMs = currentTimeMs()
        }
        presence = next
        backgroundWork = work
        updateDirectPolling()
        if next == .active, WCSession.isSupported(), WCSession.default.activationState == .activated {
            phoneReachable = WCSession.default.isReachable
        }
        if next == .active, !wasActive { requestSnapshotOnOpen() }
        guard linkAlive != wasAlive || (next == .active) != wasActive else { return }
        sendActivity()
        activityTimer?.invalidate()
        activityTimer = nil
        if linkAlive {
            // Keeps the phone at its live rate (it holds it for 30 s).
            activityTimer = Timer.scheduledTimer(withTimeInterval: 15, repeats: true) { [weak self] _ in
                self?.sendActivity()
                // On screen without fresh data from the phone or the station:
                // ask the phone again (at most once a minute), as on opening.
                self?.requestSnapshotOnOpen()
            }
        }
    }

    func setPage(_ id: String?) {
        guard id != currentPage else { return }
        currentPage = id
        if linkAlive { sendActivity() }
    }

    /// WatchConnectivity woke the app in the background
    /// (`.backgroundTask(.watchConnectivity)`): stay until the queued
    /// context, user info and files are delivered, so the next wrist raise
    /// shows the newest snapshot.
    func finishBackgroundDelivery() async {
        guard WCSession.isSupported() else { return }
        var waits = 0
        while WCSession.default.hasContentPending, waits < 50 {
            try? await Task.sleep(nanoseconds: 200_000_000)
            waits += 1
        }
        // The delegate hands each delivery to the main queue.
        try? await Task.sleep(nanoseconds: 300_000_000)
    }

    /// Applies a settings edit locally at once and sends it to the phone.
    func edit(_ change: (inout WatchSettings) -> Void) {
        guard let current = settings else { return }
        var edited = current
        change(&edited)
        // A page switched on or off here is the user's choice from now on.
        edited.noteUserChanges(from: current)
        guard edited != current else { return }
        let stamped = edited.stamped(previousMs: current.updatedMs, nowMs: currentTimeMs())
        pendingSettings = stamped
        send(.settings(stamped))
    }

    /// One phone-relay envelope (`type: voice`). Only live: dropped when the
    /// phone is not reachable (the voice session then retries direct).
    @discardableResult
    func sendVoiceRelay(_ json: String) -> Bool {
        guard WCSession.isSupported() else { return false }
        let session = WCSession.default
        guard session.activationState == .activated,
              phoneDelivery(queueable: false, demand: false, reachable: session.isReachable,
                            heardLiveAgeMs: phoneHeardLiveAgeMs()) == .live
        else { return false }
        session.sendMessage([voiceWatchToPhoneKey: json], replyHandler: nil, errorHandler: nil)
        return true
    }

    /// Recovery search messages: an opt-in change is queued for delivery
    /// after a disconnect; track batches go only live (the watch keeps them
    /// until the phone acknowledges them in a snapshot).
    func sendSearch(_ message: WatchMessage) {
        send(message)
    }

    /// This app's version and build, reported in `hello` and `activity`.
    static let appInfo = WatchAppInfo.fromBundle()

    private var lastHelloMs: Int64 = 0

    /// Asks the phone for a snapshot and reports this app's version. Returns
    /// false when skipped because one went out within `minIntervalMs`.
    @discardableResult
    private func sendHello(minIntervalMs: Int64 = 0) -> Bool {
        let now = currentTimeMs()
        guard now - lastHelloMs >= minIntervalMs else { return false }
        lastHelloMs = now
        send(.hello(app: Self.appInfo, direct: direct.configured))
        return true
    }

    /// `foreground` tells the phone to publish live: true whenever the link
    /// is kept up, not only while the screen is lit.
    private func sendActivity() {
        send(.activity(foreground: linkAlive, page: currentPage, app: Self.appInfo))
    }

    /// The user opened the watch app without fresh phone data: ask the
    /// phone for a snapshot even if that launches its app (at most every
    /// `phoneDemandHelloMinIntervalMs`). Never from a background wake-up.
    private func requestSnapshotOnOpen() {
        guard presence == .active, WCSession.isSupported(),
              WCSession.default.activationState == .activated else { return }
        let now = currentTimeMs()
        if let age = phoneAge(now), age <= phoneFreshMs(power) { return }
        // Fresh data from the station itself: no need to wake the phone.
        if direct.snapshot != nil, let age = directAge(now), age <= phoneFreshMs(power) { return }
        if let last = lastDemandHelloMs, now - last < phoneDemandHelloMinIntervalMs { return }
        lastDemandHelloMs = now
        lastHelloMs = now
        send(.hello(app: Self.appInfo, direct: direct.configured), demand: true)
    }

    private var lastDemandHelloMs: Int64?

    /// `demand`: the watch needs the phone now (see WatchCore `phoneDelivery`);
    /// settings edits and search-share changes are the user's own actions.
    private func send(_ message: WatchMessage, demand explicitDemand: Bool = false) {
        guard WCSession.isSupported() else { return }
        let session = WCSession.default
        guard session.activationState == .activated, let json = message.json() else { return }
        let payload: [String: Any] = [watchToPhoneKey: json]
        let queued: String?
        switch message {
        case .settings: queued = "settings"
        case .tiles: queued = "tiles"
        case .searchShare: queued = "search_share"
        case .directRejected: queued = "direct_rejected"
        default: queued = nil
        }
        let demand: Bool
        switch message {
        case .settings, .searchShare: demand = true
        default: demand = explicitDemand
        }
        // hello/activity are only useful live; never queued.
        switch phoneDelivery(queueable: queued != nil, demand: demand, reachable: session.isReachable,
                             heardLiveAgeMs: phoneHeardLiveAgeMs()) {
        case .live:
            session.sendMessage(payload, replyHandler: nil, errorHandler: { [weak self] _ in
                guard let type = queued else { return }
                DispatchQueue.main.async { self?.queue(payload, type: type) }
            })
        case .queued:
            if let type = queued { queue(payload, type: type) }
        case .drop:
            break
        }
    }

    private func phoneHeardLiveAgeMs() -> Int64? {
        phoneHeardLiveAtMs.map { currentTimeMs() - $0 }
    }

    /// A live message from the phone: its app runs. The first one after a
    /// silence opens the live exchange (hello, activity, tile report) that
    /// was held back so as not to launch the phone app.
    private func notePhoneHeardLive() {
        let wasRunning = phoneAppRunning(heardLiveAgeMs: phoneHeardLiveAgeMs())
        phoneHeardLiveAtMs = currentTimeMs()
        guard !wasRunning else { return }
        guard sendHello(minIntervalMs: 5_000) else { return }
        if linkAlive { sendActivity() }
        scheduleTileReport(after: 2)
    }

    /// Queues a settings document or tile report for delivery after a
    /// disconnect, replacing any older queued message of the same type.
    private func queue(_ payload: [String: Any], type: String) {
        let session = WCSession.default
        let marker = "\"type\":\"\(type)\""
        for transfer in session.outstandingUserInfoTransfers {
            if let queued = transfer.userInfo[watchToPhoneKey] as? String, queued.contains(marker) {
                transfer.cancel()
            }
        }
        session.transferUserInfo(payload)
    }

    // MARK: Phone -> watch

    private func receive(_ json: String, replayedContext: Bool = false) {
        guard let snap = Snapshot.parse(json) else { return }
        let now = currentTimeMs()
        if let current = phoneSnapshot {
            // The stored application context on launch may be the snapshot
            // we already have; do not make old data look fresh.
            if replayedContext && snap.seq == current.seq { return }
            // Context and message can arrive out of order.
            if snap.seq < current.seq, let at = phoneReceivedAtMs, now - at < 3_000 { return }
        }
        phoneSnapshot = snap
        phoneReceivedAtMs = now
        if let pending = pendingSettings, echoConfirms(pending: pending, echoed: snap.settings) {
            pendingSettings = nil
        }
        defaults.set(json, forKey: Keys.snapshot)
        defaults.set(Double(now), forKey: Keys.receivedAt)
    }

    // MARK: WCSessionDelegate (callbacks arrive on a background queue)

    func session(_ session: WCSession, activationDidCompleteWith activationState: WCSessionActivationState, error: Error?) {
        tileLog.info("WCSession activation \(activationState.rawValue), reachable \(session.isReachable), companion installed \(session.isCompanionAppInstalled), error \(error?.localizedDescription ?? "none", privacy: .public)")
        guard activationState == .activated else { return }
        let context = session.receivedApplicationContext[phoneToWatchKey] as? String
        let reachable = session.isReachable
        DispatchQueue.main.async {
            self.phoneReachable = reachable
            if let context { self.receive(context, replayedContext: true) }
            self.sendHello()
            if self.linkAlive { self.sendActivity() }
            self.scheduleTileReport(after: 0)
            self.requestSnapshotOnOpen()
        }
    }

    func session(_ session: WCSession, didReceiveApplicationContext applicationContext: [String: Any]) {
        guard let json = applicationContext[phoneToWatchKey] as? String else { return }
        DispatchQueue.main.async { self.receive(json) }
    }

    func session(_ session: WCSession, didReceiveMessage message: [String: Any]) {
        if message[voicePhoneToWatchKey] != nil || message[phoneToWatchKey] != nil
            || message[mapKey] != nil || message[tileKey] != nil || message[directKey] != nil {
            DispatchQueue.main.async { self.notePhoneHeardLive() }
        }
        // The map set and its tiles, sent live while this app is reachable
        // (the queued transfers below are the fallback).
        if let json = message[mapKey] as? String {
            tileLog.info("map manifest from the phone (live, \(json.count) bytes)")
            DispatchQueue.main.async {
                self.tiles.apply(manifestJSON: json)
                self.scheduleTileReport(after: 5)
            }
        }
        if let key = message[tileKey] as? String, let data = message[liveTileDataKey] as? Data {
            tileLog.info("phone tile \(key, privacy: .public): \(data.count) bytes (live)")
            DispatchQueue.main.async {
                self.tiles.put(data, key: key, settingsCap: self.settings?.map.capBytes)
                self.scheduleTileReport(after: 5)
            }
        }
        if let voice = message[voicePhoneToWatchKey] as? String {
            Task { @MainActor in self.voiceRelayHandler?(voice) }
        }
        // Direct-link provisioning, sent live while this app is reachable
        // (the queued user-info copy below is the fallback).
        if let json = message[directKey] as? String {
            applyProvision(json, via: "live")
        }
        guard let json = message[phoneToWatchKey] as? String else { return }
        DispatchQueue.main.async { self.receive(json) }
    }

    /// Direct-link provisioning (station address and watch token), from a
    /// live message or the phone's queued transferUserInfo.
    private func applyProvision(_ json: String, via: String) {
        let configured = DirectProvision.parse(json)?.configured ?? false
        tileLog.info("direct-link provisioning from the phone (\(via, privacy: .public), configured \(configured))")
        DispatchQueue.main.async { self.direct.apply(provisionJSON: json) }
    }

    /// Direct-link provisioning (station address and watch token), queued
    /// by the phone with transferUserInfo.
    func session(_ session: WCSession, didReceiveUserInfo userInfo: [String: Any] = [:]) {
        if let json = userInfo[mapKey] as? String {
            tileLog.info("map manifest from the phone (user info, \(json.count) bytes)")
            DispatchQueue.main.async {
                self.tiles.apply(manifestJSON: json)
                self.scheduleTileReport(after: 5)
            }
        }
        guard let json = userInfo[directKey] as? String else { return }
        applyProvision(json, via: "user info")
    }

    /// One map tile from the phone (`transferFile`). The file is deleted when
    /// this returns, so it is moved into the cache here.
    func session(_ session: WCSession, didReceive file: WCSessionFile) {
        guard let key = file.metadata?[tileKey] as? String else {
            tileLog.error("file from the phone without a tile key")
            return
        }
        let adopted = tiles.adopt(fileAt: file.fileURL, key: key)
        tileLog.info("phone tile \(key, privacy: .public): \(adopted ? "stored" : "rejected", privacy: .public)")
        guard adopted else { return }
        DispatchQueue.main.async {
            self.tiles.commit(settingsCap: self.settings?.map.capBytes)
            self.scheduleTileReport(after: 5)
        }
    }

    func sessionReachabilityDidChange(_ session: WCSession) {
        let reachable = session.isReachable
        DispatchQueue.main.async { self.phoneReachable = reachable }
        guard reachable else { return }
        DispatchQueue.main.async {
            // A brief reachability drop and return is not a new session:
            // greet the phone at most every 5 s, so a flapping link does not
            // turn into a burst of hello, activity and tile reports.
            guard self.sendHello(minIntervalMs: 5_000) else { return }
            if self.linkAlive { self.sendActivity() }
            self.scheduleTileReport(after: 2)
        }
    }
}
