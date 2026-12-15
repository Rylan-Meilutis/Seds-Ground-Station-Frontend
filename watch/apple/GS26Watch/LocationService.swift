import CoreLocation
import Foundation
import WatchCore

/// Watch position and heading, running only while the compass page is
/// visible and the app is active, or while this watch shares its recovery
/// search track (then also in the background: `start(recovery:background:)`).
/// Outside recovery the fixes' own speed picks the rate (WatchCore
/// `LocationMode`, no polling): moving, every fix at best accuracy so the dot
/// moves smoothly; standing still, a 5 m distance filter (walking again wakes
/// it). Each `location` is the system's CLLocation, so `speed`, `course`
/// (with `speedAccuracy` / `courseAccuracy`; negative = not known),
/// `horizontalAccuracy` and `timestamp` reach the map's smoothing as given.
/// The heading runs only with the location, filtered to 1°.
final class LocationService: NSObject, ObservableObject, CLLocationManagerDelegate {
    @Published private(set) var location: CLLocation? = nil
    /// Degrees from true north (see `didUpdateHeading`).
    @Published private(set) var trueHeading: Double? = nil
    @Published private(set) var declination: Double? = nil
    @Published private(set) var needsCalibration = false
    @Published private(set) var authorization: CLAuthorizationStatus

    let headingAvailable = CLLocationManager.headingAvailable()

    // Created on the main thread, so delegate callbacks arrive on main.
    private let manager: CLLocationManager
    private var running = false
    /// Recording a shared search track: updates continue with the wrist down.
    private(set) var background = false
    /// Recovery power or a search track: always the fine settings.
    private var recovery = false
    private var mode = LocationMode.State()
    /// Every fix as it arrives (also in the background): the search recorder.
    var onFix: ((CLLocation) -> Void)?

    override init() {
        let manager = CLLocationManager()
        self.manager = manager
        _authorization = Published(initialValue: manager.authorizationStatus)
        super.init()
        manager.delegate = self
        manager.headingFilter = 1
    }

    var reading: CompassReading {
        CompassReading(
            position: location.flatMap { LatLon(lat: $0.coordinate.latitude, lon: $0.coordinate.longitude).valid },
            trueHeading: trueHeading,
            declination: declination
        )
    }

    private var canUseLocation: Bool {
        manager.authorizationStatus == .authorizedWhenInUse || manager.authorizationStatus == .authorizedAlways
    }

    var denied: Bool { authorization == .denied || authorization == .restricted }

    /// `background`: keep updating with the wrist down (UIBackgroundModes
    /// "location"). Only for a shared recovery search track, started from
    /// the app in front; "When In Use" is enough, "Always" is never asked.
    func start(recovery: Bool, background: Bool = false) {
        self.recovery = recovery || background
        mode = LocationMode.next(mode, visible: true, speedMps: nil, nowMs: Self.nowMs())
        applyMode()
        if manager.authorizationStatus == .notDetermined {
            manager.requestWhenInUseAuthorization()
        }
        if background != self.background {
            self.background = background
            manager.allowsBackgroundLocationUpdates = background
            if background { manager.activityType = .fitness }
        }
        guard !running else { return }
        running = true
        if let last = location, -last.timestamp.timeIntervalSinceNow > 120 {
            location = nil // too old to aim with; show "Waiting for watch GPS"
        }
        manager.startUpdatingLocation()
        if headingAvailable { manager.startUpdatingHeading() }
    }

    func stop() {
        if background {
            background = false
            manager.allowsBackgroundLocationUpdates = false
        }
        mode = LocationMode.next(mode, visible: false, speedMps: nil, nowMs: Self.nowMs())
        guard running else { return }
        running = false
        manager.stopUpdatingLocation()
        if headingAvailable { manager.stopUpdatingHeading() }
    }

    private static func nowMs() -> Int64 { Int64(Date().timeIntervalSince1970 * 1000) }

    /// Recovery: best accuracy, 2 m. Otherwise by the mode: moving, every fix
    /// at best accuracy; still, ten-metre accuracy with a 5 m filter.
    private func applyMode() {
        let fine = recovery || mode.mode == .moving
        let accuracy = fine ? kCLLocationAccuracyBest : kCLLocationAccuracyNearestTenMeters
        let filter: CLLocationDistance = recovery ? 2 : (mode.mode == .moving ? kCLDistanceFilterNone : 5)
        if manager.desiredAccuracy != accuracy { manager.desiredAccuracy = accuracy }
        if manager.distanceFilter != filter { manager.distanceFilter = filter }
        if !background { manager.activityType = fine ? .fitness : .other }
    }

    // MARK: CLLocationManagerDelegate

    func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
        guard canUseLocation else { return }
        for fix in locations where fix.horizontalAccuracy >= 0 {
            onFix?(fix)
        }
        guard let last = locations.last, last.horizontalAccuracy >= 0 else { return }
        location = last
        let speed = last.speed >= 0 && last.speedAccuracy >= 0 ? last.speed : nil
        let next = LocationMode.next(mode, visible: running, speedMps: speed, nowMs: Self.nowMs())
        if next.mode != mode.mode {
            mode = next
            applyMode()
        } else {
            mode = next
        }
    }

    func locationManager(_ manager: CLLocationManager, didUpdateHeading newHeading: CLHeading) {
        guard canUseLocation else { return }
        let accuracy = newHeading.headingAccuracy
        needsCalibration = accuracy < 0 || accuracy > 25
        guard accuracy >= 0 else {
            trueHeading = nil
            return
        }
        let magnetic = newHeading.magneticHeading
        if newHeading.trueHeading >= 0 {
            trueHeading = newHeading.trueHeading
            if magnetic >= 0 { declination = signedDeltaDeg(from: magnetic, to: newHeading.trueHeading) }
        } else {
            // No true heading (e.g. no location yet): magnetic heading,
            // corrected with the last known declination when we have one.
            trueHeading = declination.map { magneticToTrueDeg(magnetic, $0) } ?? magnetic
        }
    }

    func locationManager(_ manager: CLLocationManager, didFailWithError error: Error) {
        // Transient (kCLErrorLocationUnknown) or heading interference; keep
        // the last values and wait for the next update.
    }

    func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        authorization = manager.authorizationStatus
        if !canUseLocation {
            location = nil
            trueHeading = nil
            declination = nil
            needsCalibration = false
        }
    }
}
