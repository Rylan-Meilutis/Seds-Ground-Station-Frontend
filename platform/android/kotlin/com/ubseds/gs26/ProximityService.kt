package com.ubseds.gs26

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.location.Location
import android.os.Build
import android.os.IBinder
import android.os.Looper
import android.util.Log
import com.google.android.gms.location.LocationCallback
import com.google.android.gms.location.LocationRequest
import com.google.android.gms.location.LocationResult
import com.google.android.gms.location.LocationServices
import com.google.android.gms.location.Priority

/**
 * The proximity lock's foreground service (type location). While the user
 * takes part it keeps this process, and with it the Rust reporter, running
 * when the app is in the background (the ongoing "Proximity lock"
 * notification), and feeds fused location fixes into the same Rust fix the
 * map uses (LocationShim.nativeOnLocationUpdate). No location leaves the
 * phone from here: the Rust reporter sends only the in-range flag.
 *
 * Only while the app runs: it stops when the user swipes the app away
 * (stopWithTask, onTaskRemoved), is never restarted (START_NOT_STICKY), and
 * nothing (geofence, alarm, job, boot receiver) starts the app again. The
 * station then sees this device as unknown (its stale policy and the
 * override apply); docs/proximity-lock.md, "In the background".
 */
class ProximityService : Service() {
    private var fused: com.google.android.gms.location.FusedLocationProviderClient? = null

    private val callback = object : LocationCallback() {
        override fun onLocationResult(result: LocationResult) {
            result.lastLocation?.let(::forward)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val notification = notification(this)
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_LOCATION)
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
            notificationShown = Build.VERSION.SDK_INT < 24 ||
                getSystemService(NotificationManager::class.java)?.areNotificationsEnabled() == true
        } catch (t: Throwable) {
            Log.w(TAG, "proximity foreground service refused", t)
            stopSelf()
            return START_NOT_STICKY
        }
        instance = this
        startUpdates()
        // Restarting without the app (and its Rust reporter) would report
        // nothing, and the user closed it.
        return START_NOT_STICKY
    }

    /** The user swiped the app away: closing it ends the background work. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        stopSelf()
        super.onTaskRemoved(rootIntent)
    }

    override fun onDestroy() {
        instance = null
        if (fused != null) LocationShim.logEvent(LocationShim.EVENT_FUSED_STOPPED)
        fused?.removeLocationUpdates(callback)
        super.onDestroy()
    }

    private fun hasLocation(): Boolean =
        checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED ||
            checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION) == PackageManager.PERMISSION_GRANTED

    @SuppressLint("MissingPermission")
    private fun startUpdates() {
        if (fused != null || !hasLocation()) return
        val client = LocationServices.getFusedLocationProviderClient(this)
        fused = client
        // Time-based, never distance-based: a fix every UPDATE_MS whether or
        // not the phone moves (no minimum distance), so a phone that stays put
        // keeps a current fix and never ages into "cannot tell" (stale means
        // fixes stopped arriving or permission was lost, not "did not move").
        // The service runs only while this phone takes part, so nothing polls
        // otherwise.
        val request = LocationRequest.Builder(Priority.PRIORITY_HIGH_ACCURACY, UPDATE_MS)
            .setMinUpdateIntervalMillis(MIN_UPDATE_MS)
            .setMinUpdateDistanceMeters(0f)
            .build()
        try {
            client.requestLocationUpdates(request, callback, Looper.getMainLooper())
                .addOnFailureListener { e ->
                    Log.w(TAG, "fused location updates failed", e)
                    LocationShim.logEvent(LocationShim.EVENT_FUSED_FAILED, if (e is SecurityException) 1 else 0)
                }
            LocationShim.logEvent(LocationShim.EVENT_FUSED_STARTED)
        } catch (t: Throwable) {
            Log.w(TAG, "fused location updates refused", t)
            LocationShim.logEvent(LocationShim.EVENT_FUSED_FAILED, if (t is SecurityException) 1 else 0)
        }
    }

    // Started before the user answered the notification prompt (asked at the
    // same moment), Android drops this service's notification and never shows
    // it again. Post it once more on the first fix after notifications are
    // allowed, so the ongoing notification is always visible while it runs.
    private var notificationShown = false

    private fun showNotificationOnceAllowed() {
        if (notificationShown) return
        val manager = getSystemService(NotificationManager::class.java) ?: return
        if (Build.VERSION.SDK_INT >= 24 && !manager.areNotificationsEnabled()) return
        notificationShown = true
        try {
            manager.notify(NOTIFICATION_ID, notification(this))
        } catch (t: Throwable) {
            Log.w(TAG, "could not post the service notification", t)
        }
    }
    private fun forward(location: Location) {
        showNotificationOnceAllowed()
        // A location without a fix (0, 0 or not a number) is no position.
        if (!GeoPosition.isValidLatLon(location.latitude, location.longitude)) return
        try {
            LocationShim.nativeOnLocationMotion(
                if (location.hasSpeed()) location.speed.toDouble() else Double.NaN,
                if (location.hasBearing()) location.bearing.toDouble() else Double.NaN,
                location.time,
            )
            LocationShim.nativeOnLocationUpdate(
                location.latitude,
                location.longitude,
                if (location.hasAltitude()) location.altitude else Double.NaN,
                if (location.hasAccuracy()) location.accuracy.toDouble() else Double.NaN,
                location.time,
            )
        } catch (_: UnsatisfiedLinkError) {
            // The Rust library is not loaded (process restarted without the app).
            stopSelf()
        }
    }

    companion object {
        private const val TAG = "GsProximity"
        private const val CHANNEL_ID = "gs26_proximity"
        private const val NOTIFICATION_ID = 2627
        private const val UPDATE_MS = 10_000L
        private const val MIN_UPDATE_MS = 5_000L

        @Volatile
        var instance: ProximityService? = null
            private set

        private fun notification(context: Context): Notification {
            val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                val manager = context.getSystemService(NotificationManager::class.java)
                manager?.createNotificationChannel(
                    NotificationChannel(CHANNEL_ID, ProximityPolicy.NOTIFICATION_TITLE, NotificationManager.IMPORTANCE_LOW).apply {
                        description = "Shown while this phone takes part in the ground station's proximity lock"
                        setShowBadge(false)
                    },
                )
                Notification.Builder(context, CHANNEL_ID)
            } else {
                @Suppress("DEPRECATION")
                Notification.Builder(context)
            }
            return builder
                .setContentTitle(ProximityPolicy.NOTIFICATION_TITLE)
                .setContentText(ProximityPolicy.NOTIFICATION_TEXT)
                .setSmallIcon(android.R.drawable.ic_menu_mylocation)
                .setOngoing(true)
                .build()
        }
    }
}
