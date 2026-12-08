package com.ubseds.gs26

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.pm.PackageManager
import android.hardware.GeomagneticField
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Build
import android.os.Bundle
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
import android.view.WindowManager
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.sin

object LocationShim : LocationListener, SensorEventListener {
    private const val LOCATION_PERMISSION_REQUEST_CODE = 2601
    private const val HEADING_SMOOTHING_ALPHA_HIGH = 0.92f
    private const val HEADING_SMOOTHING_ALPHA_LOW = 0.78f
    private const val HEADING_JITTER_THRESHOLD_DEG = 0.12f
    private const val HEADING_SAMPLE_WINDOW = 1

    private val mainHandler = Handler(Looper.getMainLooper())

    private var locationManager: LocationManager? = null
    private var sensorManager: SensorManager? = null
    private var rotationVectorSensor: Sensor? = null
    private var pressureSensor: Sensor? = null
    private var activity: Activity? = null
    private var started = false
    // Magnetic declination (degrees, east positive) at the latest fix: the
    // rotation-vector heading is magnetic; the map's cone and the compass
    // bearing are true north (GeomagneticField, as Wear OS does). 0 before a
    // fix (no position to look it up at).
    private var declinationDeg = 0f
    private var permissionRequested = false
    private var smoothedHeadingDeg: Float? = null
    private var headingAccuracy: Int = SensorManager.SENSOR_STATUS_UNRELIABLE
    private val headingSamples = ArrayDeque<Float>()
    // Location mode (LocationModePolicy, docs/native-map-and-gse.md "Location modes"): a location
    // view on screen (Rust gps.rs, setViewActive) and the fixes' own speed.
    // Until Rust says, a view counts as on screen (the old full behaviour).
    private var viewActive = true
    private var mode = LocationModePolicy.State()
    private var requestedMode: LocationModePolicy.Mode? = null
    private var headingRegistered = false
    // Hidden: one fresh single fix LocationModePolicy.refreshMs after the last
    // fix (a single request, never a stream; refreshFix).
    private val refreshRunnable = Runnable { refreshFix() }
    private var singleFixCancel: CancellationSignal? = null
    private val rotationMatrix = FloatArray(9)

    @JvmStatic
    external fun nativeOnLocationUpdate(
        lat: Double,
        lon: Double,
        altitudeM: Double,
        accuracyM: Double,
        fixTimeMs: Long
    )

    @JvmStatic
    external fun nativeOnHeadingUpdate(headingDeg: Float)

    /** Speed (m/s) and true bearing (degrees) of the fix about to be delivered; NaN when not known. */
    @JvmStatic
    external fun nativeOnLocationMotion(speedMps: Double, courseDeg: Double, fixTimeMs: Long)

    /** A location view (map, recovery search) is on screen: the faster modes and the heading. */
    @JvmStatic
    fun setViewActive(active: Boolean) {
        mainHandler.post {
            viewActive = active
            mode = LocationModePolicy.next(mode, active, null, System.currentTimeMillis())
            applyMode()
        }
    }

    // Location events for the app's log (frontend.log; codes in gps_android.rs
    // android_location_event): no coordinates, only what happened.
    const val EVENT_STARTED = 1
    const val EVENT_STOPPED = 2
    const val EVENT_PERMISSION_MISSING = 3
    const val EVENT_PERMISSION_REFUSED = 4
    const val EVENT_PROVIDER_DISABLED = 5
    const val EVENT_PROVIDER_ENABLED = 6
    const val EVENT_FUSED_STARTED = 7
    const val EVENT_FUSED_STOPPED = 8
    const val EVENT_FUSED_FAILED = 9
    const val PROVIDER_GPS = 1
    const val PROVIDER_NETWORK = 2

    @JvmStatic
    external fun nativeOnLocationEvent(code: Int, value: Int)

    /** Logs a location event; never throws (the Rust library may not be loaded). */
    @JvmStatic
    fun logEvent(code: Int, value: Int = 0) {
        try {
            nativeOnLocationEvent(code, value)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    private fun providerCode(provider: String?): Int = when (provider) {
        LocationManager.GPS_PROVIDER -> PROVIDER_GPS
        LocationManager.NETWORK_PROVIDER -> PROVIDER_NETWORK
        else -> 0
    }

    @JvmStatic
    external fun nativeOnBarometricAltitudeUpdate(altitudeM: Double)

    @JvmStatic
    fun start(context: Context) {
        val activity = context as? Activity ?: return
        this.activity = activity
        activity.runOnUiThread { ensureStarted(activity) }
    }

    @JvmStatic
    fun stop() {
        val activity = this.activity
        if (activity != null) {
            activity.runOnUiThread {
                if (started) logEvent(EVENT_STOPPED)
                locationManager?.removeUpdates(this)
                sensorManager?.unregisterListener(this)
                started = false
                cancelRefresh()
                requestedMode = null
                headingRegistered = false
                smoothedHeadingDeg = null
                headingAccuracy = SensorManager.SENSOR_STATUS_UNRELIABLE
                headingSamples.clear()
            }
        } else {
            locationManager?.removeUpdates(this)
            sensorManager?.unregisterListener(this)
            started = false
            cancelRefresh()
            requestedMode = null
            headingRegistered = false
            smoothedHeadingDeg = null
            headingAccuracy = SensorManager.SENSOR_STATUS_UNRELIABLE
            headingSamples.clear()
        }
    }

    @JvmStatic
    fun setKeepScreenOn(context: Context, enabled: Boolean) {
        val activity = context as? Activity ?: return
        activity.runOnUiThread {
            if (enabled) {
                activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            } else {
                activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
        }
    }

    private fun ensureStarted(activity: Activity) {
        if (!hasLocationPermission(activity)) {
            logEvent(EVENT_PERMISSION_MISSING, if (permissionRequested) 1 else 0)
            requestLocationPermission(activity)
            return
        }

        val appContext = activity.applicationContext
        if (locationManager == null) {
            locationManager = appContext.getSystemService(Context.LOCATION_SERVICE) as? LocationManager
        }
        if (sensorManager == null) {
            sensorManager = appContext.getSystemService(Context.SENSOR_SERVICE) as? SensorManager
            rotationVectorSensor = sensorManager?.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR)
            pressureSensor = sensorManager?.getDefaultSensor(Sensor.TYPE_PRESSURE)
        }

        val locationManager = locationManager ?: return
        val sensorManager = sensorManager ?: return

        if (started) {
            return
        }

        started = true
        mode = LocationModePolicy.next(mode, viewActive, null, System.currentTimeMillis())
        if (!requestUpdates(locationManager)) {
            started = false
            return
        }

        pressureSensor?.let {
            sensorManager.registerListener(this, it, SensorManager.SENSOR_DELAY_NORMAL)
        }
        applyHeadingSensor()

        tryEmitLastKnownLocation(locationManager)
    }

    /**
     * (Re)requests the mode's continuous updates: GPS and network,
     * time-based, with a view on screen; hidden, the network provider only
     * (balanced power) with a 5 m minimum distance, plus the single-fix
     * refresh (LocationModePolicy). False when the permission was refused.
     */
    private fun requestUpdates(locationManager: LocationManager): Boolean {
        val minTime = LocationModePolicy.minTimeMs(mode.mode)
        val minDistance = LocationModePolicy.minDistanceM(mode.mode)
        locationManager.removeUpdates(this)
        var providers = 0
        val wanted = if (LocationModePolicy.gps(mode.mode)) {
            listOf(LocationManager.GPS_PROVIDER to PROVIDER_GPS, LocationManager.NETWORK_PROVIDER to PROVIDER_NETWORK)
        } else {
            listOf(LocationManager.NETWORK_PROVIDER to PROVIDER_NETWORK)
        }
        for ((provider, code) in wanted) {
            try {
                locationManager.requestLocationUpdates(provider, minTime, minDistance, this)
                providers = providers or code
            } catch (_: SecurityException) {
                logEvent(EVENT_PERMISSION_REFUSED, code)
                return false
            } catch (_: IllegalArgumentException) {
            }
        }
        // Logged on the first start, not on each mode change.
        if (requestedMode == null) logEvent(EVENT_STARTED, providers)
        requestedMode = mode.mode
        scheduleRefresh()
        return true
    }

    /** Hidden: the next single fix [LocationModePolicy.refreshMs] from now; none in the other modes. */
    private fun scheduleRefresh() {
        mainHandler.removeCallbacks(refreshRunnable)
        val delay = LocationModePolicy.refreshMs(mode.mode) ?: return cancelSingleFix()
        if (started) mainHandler.postDelayed(refreshRunnable, delay)
    }

    private fun cancelRefresh() {
        mainHandler.removeCallbacks(refreshRunnable)
        cancelSingleFix()
    }

    private fun cancelSingleFix() {
        singleFixCancel?.cancel()
        singleFixCancel = null
        locationManager?.removeUpdates(SingleFix)
    }

    /**
     * One fresh fix (hidden): a single request from the network provider
     * (balanced power; GPS only on a phone without one), never a stream. A
     * fix that arrives (either way) schedules the next refresh.
     */
    private fun refreshFix() {
        val locationManager = locationManager ?: return
        if (!started || LocationModePolicy.refreshMs(mode.mode) == null) return
        cancelSingleFix()
        val provider = if (locationManager.allProviders.contains(LocationManager.NETWORK_PROVIDER) &&
            locationManager.isProviderEnabled(LocationManager.NETWORK_PROVIDER)
        ) LocationManager.NETWORK_PROVIDER else LocationManager.GPS_PROVIDER
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val cancel = CancellationSignal()
                singleFixCancel = cancel
                locationManager.getCurrentLocation(provider, cancel, { mainHandler.post(it) }) { location ->
                    if (singleFixCancel === cancel) singleFixCancel = null
                    if (location != null && started) onLocationChanged(location)
                }
            } else {
                @Suppress("DEPRECATION")
                locationManager.requestSingleUpdate(provider, SingleFix, Looper.getMainLooper())
            }
        } catch (_: SecurityException) {
            logEvent(EVENT_PERMISSION_REFUSED, providerCode(provider))
        } catch (_: IllegalArgumentException) {
        }
        // No fix (none possible now): try again after the same interval.
        scheduleRefresh()
    }

    /** The single-fix listener before Android 11 (a separate listener keeps the stream's request). */
    private object SingleFix : LocationListener {
        override fun onLocationChanged(location: Location) {
            if (started) LocationShim.onLocationChanged(location)
        }

        override fun onProviderEnabled(provider: String) {}

        override fun onProviderDisabled(provider: String) {}

        @Deprecated("Deprecated in Android framework; kept for compatibility with older LocationListener APIs.")
        override fun onStatusChanged(provider: String?, status: Int, extras: Bundle?) {}
    }

    /** The rotation-vector sensor only while a location view is on screen. */
    private fun applyHeadingSensor() {
        val sensorManager = sensorManager ?: return
        val want = LocationModePolicy.headingSensor(mode.mode)
        if (want && !headingRegistered) {
            rotationVectorSensor?.let {
                sensorManager.registerListener(this, it, SensorManager.SENSOR_DELAY_GAME)
                headingRegistered = true
            }
        } else if (!want && headingRegistered) {
            rotationVectorSensor?.let { sensorManager.unregisterListener(this, it) }
            headingRegistered = false
            smoothedHeadingDeg = null
            headingSamples.clear()
        }
    }

    /** Applies a mode change: the request interval and the heading sensor. */
    private fun applyMode() {
        if (!started) return
        val locationManager = locationManager ?: return
        if (requestedMode != mode.mode && !requestUpdates(locationManager)) started = false
        applyHeadingSensor()
    }

    private fun tryEmitLastKnownLocation(locationManager: LocationManager) {
        try {
            locationManager.getLastKnownLocation(LocationManager.GPS_PROVIDER)?.let {
                emitLocation(it)
                return
            }
        } catch (_: SecurityException) {
        }

        try {
            locationManager.getLastKnownLocation(LocationManager.NETWORK_PROVIDER)?.let {
                emitLocation(it)
            }
        } catch (_: SecurityException) {
        }
    }

    private fun hasLocationPermission(activity: Activity): Boolean {
        return activity.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED ||
            activity.checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION) == PackageManager.PERMISSION_GRANTED
    }

    private fun requestLocationPermission(activity: Activity) {
        if (!permissionRequested) {
            permissionRequested = true
            activity.requestPermissions(
                arrayOf(
                    Manifest.permission.ACCESS_FINE_LOCATION,
                    Manifest.permission.ACCESS_COARSE_LOCATION
                ),
                LOCATION_PERMISSION_REQUEST_CODE
            )
        }

        mainHandler.postDelayed({
            if (hasLocationPermission(activity)) {
                permissionRequested = false
                ensureStarted(activity)
            }
        }, 1000L)
    }

    override fun onLocationChanged(location: Location) {
        emitLocation(location)
        // The fix's own speed switches moving / still (no polling).
        val speed = if (location.hasSpeed()) location.speed.toDouble() else null
        val next = LocationModePolicy.next(mode, viewActive, speed, System.currentTimeMillis())
        val changed = next.mode != mode.mode
        mode = next
        if (changed) applyMode() else if (started) scheduleRefresh()
    }

    override fun onProviderEnabled(provider: String) {
        logEvent(EVENT_PROVIDER_ENABLED, providerCode(provider))
    }

    override fun onProviderDisabled(provider: String) {
        logEvent(EVENT_PROVIDER_DISABLED, providerCode(provider))
    }

    @Deprecated("Deprecated in Android framework; kept for compatibility with older LocationListener APIs.")
    override fun onStatusChanged(provider: String?, status: Int, extras: Bundle?) {}

    override fun onSensorChanged(event: SensorEvent) {
        if (event.sensor.type != Sensor.TYPE_ROTATION_VECTOR) {
            if (event.sensor.type == Sensor.TYPE_PRESSURE && event.values.isNotEmpty()) {
                val pressureHpa = event.values[0]
                if (pressureHpa.isFinite()) {
                    nativeOnBarometricAltitudeUpdate(
                        SensorManager.getAltitude(
                            SensorManager.PRESSURE_STANDARD_ATMOSPHERE,
                            pressureHpa
                        ).toDouble()
                    )
                }
            }
            return
        }

        SensorManager.getRotationMatrixFromVector(rotationMatrix, event.values)
        // Use absolute yaw from the raw world/device rotation matrix.
        // This keeps north stable regardless of screen rotation, pitch, or roll,
        // so only turning around the vertical axis changes the reported heading.
        var headingDeg = Math.toDegrees(atan2(rotationMatrix[1].toDouble(), rotationMatrix[4].toDouble())).toFloat()
        if (headingDeg < 0f) {
            headingDeg += 360f
        }
        if (headingAccuracy == SensorManager.SENSOR_STATUS_UNRELIABLE && smoothedHeadingDeg != null) {
            return
        }
        headingDeg = smoothHeading(headingDeg)
        nativeOnHeadingUpdate(normalizeHeading(headingDeg + declinationDeg))
    }

    override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {
        if (sensor?.type == Sensor.TYPE_ROTATION_VECTOR) {
            headingAccuracy = accuracy
        }
    }

    private fun smoothHeading(sampleDeg: Float): Float {
        if (HEADING_SAMPLE_WINDOW <= 1) {
            val previous = smoothedHeadingDeg
            if (previous == null) {
                smoothedHeadingDeg = sampleDeg
                return sampleDeg
            }

            var delta = sampleDeg - previous
            if (delta > 180f) {
                delta -= 360f
            } else if (delta < -180f) {
                delta += 360f
            }

            if (abs(delta) < HEADING_JITTER_THRESHOLD_DEG) {
                return previous
            }

            val alpha = if (headingAccuracy >= SensorManager.SENSOR_STATUS_ACCURACY_HIGH) {
                HEADING_SMOOTHING_ALPHA_HIGH
            } else {
                HEADING_SMOOTHING_ALPHA_LOW
            }
            val next = normalizeHeading(previous + (delta * alpha))
            smoothedHeadingDeg = next
            return next
        }

        headingSamples.addLast(sampleDeg)
        while (headingSamples.size > HEADING_SAMPLE_WINDOW) {
            headingSamples.removeFirst()
        }
        val averagedSample = circularMeanDeg(headingSamples)
        val previous = smoothedHeadingDeg
        if (previous == null) {
            smoothedHeadingDeg = averagedSample
            return averagedSample
        }

        var delta = averagedSample - previous
        if (delta > 180f) {
            delta -= 360f
        } else if (delta < -180f) {
            delta += 360f
        }

        if (abs(delta) < HEADING_JITTER_THRESHOLD_DEG) {
            return previous
        }

        val alpha = if (headingAccuracy >= SensorManager.SENSOR_STATUS_ACCURACY_HIGH) {
            HEADING_SMOOTHING_ALPHA_HIGH
        } else {
            HEADING_SMOOTHING_ALPHA_LOW
        }
        val next = normalizeHeading(previous + (delta * alpha))
        smoothedHeadingDeg = next
        return next
    }

    /// Passes the fix time so a cached last-known location is never mistaken for a fresh one.
    private fun emitLocation(location: Location) {
        // A location without a fix (0, 0 or not a number) is no position.
        if (!GeoPosition.isValidLatLon(location.latitude, location.longitude)) return
        declinationDeg = GeomagneticField(
            location.latitude.toFloat(),
            location.longitude.toFloat(),
            if (location.hasAltitude()) location.altitude.toFloat() else 0f,
            location.time,
        ).declination
        nativeOnLocationMotion(
            if (location.hasSpeed()) location.speed.toDouble() else Double.NaN,
            if (location.hasBearing()) location.bearing.toDouble() else Double.NaN,
            location.time,
        )
        nativeOnLocationUpdate(
            location.latitude,
            location.longitude,
            altitudeOrNaN(location),
            if (location.hasAccuracy()) location.accuracy.toDouble() else Double.NaN,
            location.time
        )
    }

    private fun altitudeOrNaN(location: Location): Double {
        return if (location.hasAltitude()) location.altitude else Double.NaN
    }

    private fun circularMeanDeg(values: Iterable<Float>): Float {
        var x = 0.0
        var y = 0.0
        var count = 0
        for (deg in values) {
            val rad = Math.toRadians(deg.toDouble())
            x += cos(rad)
            y += sin(rad)
            count += 1
        }
        if (count == 0) {
            return 0f
        }
        var deg = Math.toDegrees(atan2(y, x)).toFloat()
        if (deg < 0f) {
            deg += 360f
        }
        return deg
    }

    private fun normalizeHeading(value: Float): Float {
        var heading = value % 360f
        if (heading < 0f) {
            heading += 360f
        }
        if (abs(heading - 360f) < 0.001f) {
            heading = 0f
        }
        return heading
    }
}
