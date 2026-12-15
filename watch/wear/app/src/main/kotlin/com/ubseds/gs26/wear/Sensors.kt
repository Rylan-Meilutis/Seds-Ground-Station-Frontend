package com.ubseds.gs26.wear

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.hardware.GeomagneticField
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.location.Location
import android.os.Looper
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import com.google.android.gms.location.LocationCallback
import com.google.android.gms.location.LocationRequest
import com.google.android.gms.location.LocationResult
import com.google.android.gms.location.LocationServices
import com.google.android.gms.location.Priority
import com.ubseds.gs26.wear.core.LocationMode
import com.ubseds.gs26.wear.core.isValidLatLon
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.sin

fun hasLocationPermission(context: Context) =
    ContextCompat.checkSelfPermission(context, Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED

/**
 * Watch GPS fix, only requested while [active] (the location view is on
 * screen, or a search track is recording). Recovery power, and any time the
 * fixes say the wearer is moving (core `LocationMode`, switched by the fixes'
 * own speed, no polling), uses high accuracy at 1 s (max 2 s) so the watch dot
 * moves smoothly; standing still, balanced power at 5 s. Both are time-based
 * (no minimum distance), so a held fix stays current while the watch stands
 * still. The last fix is kept in [holder] so switching pages does not lose
 * it; each fix carries its speed and bearing where the system gives them
 * (`Location.hasSpeed` / `hasBearing`) for the map's smoothing.
 */
@SuppressLint("MissingPermission")
@Composable
fun WatchLocationEffect(active: Boolean, recovery: Boolean, permitted: Boolean, holder: MutableState<Location?>) {
    val context = LocalContext.current
    val mode = remember { mutableStateOf(LocationMode.State()) }
    val fast = recovery || mode.value.mode == LocationMode.Mode.MOVING
    DisposableEffect(active, fast, permitted) {
        if (!hasLocationPermission(context)) {
            holder.value = null
        }
        if (!active || !permitted || !hasLocationPermission(context)) {
            mode.value = LocationMode.next(mode.value, false, null, System.currentTimeMillis())
            return@DisposableEffect onDispose { }
        }
        val client = LocationServices.getFusedLocationProviderClient(context)
        val request = if (fast) {
            LocationRequest.Builder(Priority.PRIORITY_HIGH_ACCURACY, 1_000L).setMaxUpdateDelayMillis(2_000L).build()
        } else {
            LocationRequest.Builder(Priority.PRIORITY_BALANCED_POWER_ACCURACY, 5_000L).build()
        }
        var observing = true
        fun acceptLocation(fix: Location?): Boolean {
            if (!hasLocationPermission(context)) {
                holder.value = null
                return false
            }
            if (!observing || fix == null || !isValidLatLon(fix.latitude, fix.longitude)) return false
            holder.value = fix
            return true
        }
        val callback = object : LocationCallback() {
            override fun onLocationResult(result: LocationResult) {
                val fix = result.lastLocation ?: return
                if (!acceptLocation(fix)) return
                val speed = if (fix.hasSpeed()) fix.speed.toDouble() else null
                mode.value = LocationMode.next(mode.value, true, speed, System.currentTimeMillis())
            }
        }
        client.lastLocation.addOnSuccessListener { fix ->
            if (holder.value == null) acceptLocation(fix)
        }
        client.requestLocationUpdates(request, callback, Looper.getMainLooper())
        onDispose {
            observing = false
            client.removeLocationUpdates(callback)
        }
    }
}

/**
 * Smoothed magnetic azimuth of the top of the watch face, degrees, plus
 * calibration state. [unreliable]: the sensor says the reading is not to be
 * trusted (uncalibrated); the compass then counts as having no heading.
 */
data class Heading(val magneticDeg: Double, val needsCalibration: Boolean, val unreliable: Boolean = false)

@Composable
fun rememberHeading(active: Boolean): MutableState<Heading?> {
    val context = LocalContext.current
    val state = remember { mutableStateOf<Heading?>(null) }
    DisposableEffect(active) {
        val sm = context.getSystemService(Context.SENSOR_SERVICE) as SensorManager
        val sensor = sm.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR)
        if (!active || sensor == null) return@DisposableEffect onDispose { }
        val listener = HeadingListener { state.value = it }
        sm.registerListener(listener, sensor, SensorManager.SENSOR_DELAY_UI)
        onDispose { sm.unregisterListener(listener) }
    }
    return state
}

private class HeadingListener(private val onHeading: (Heading) -> Unit) : SensorEventListener {
    private val rotation = FloatArray(9)
    private val orientation = FloatArray(3)
    private var sinS = 0.0
    private var cosS = 0.0
    private var primed = false

    override fun onSensorChanged(event: SensorEvent) {
        SensorManager.getRotationMatrixFromVector(rotation, event.values)
        SensorManager.getOrientation(rotation, orientation)
        val az = orientation[0].toDouble()
        // Low-pass on the unit vector so 359° → 1° does not swing through 180°.
        if (!primed) {
            sinS = sin(az); cosS = cos(az); primed = true
        } else {
            sinS += ALPHA * (sin(az) - sinS)
            cosS += ALPHA * (cos(az) - cosS)
        }
        val deg = Math.toDegrees(atan2(sinS, cosS)).let { if (it < 0) it + 360 else it }
        onHeading(Heading(deg, needsCalibration(event.accuracy), event.accuracy == SensorManager.SENSOR_STATUS_UNRELIABLE))
    }

    // Accuracy also arrives with every event; that is what drives the prompt.
    override fun onAccuracyChanged(sensor: Sensor, acc: Int) = Unit

    private fun needsCalibration(acc: Int) =
        acc == SensorManager.SENSOR_STATUS_UNRELIABLE || acc == SensorManager.SENSOR_STATUS_ACCURACY_LOW

    private companion object {
        const val ALPHA = 0.15
    }
}

/** Magnetic declination (east positive) at [loc], 0 when unknown. */
fun declinationAt(loc: Location?): Double {
    loc ?: return 0.0
    return GeomagneticField(
        loc.latitude.toFloat(), loc.longitude.toFloat(), loc.altitude.toFloat(), System.currentTimeMillis(),
    ).declination.toDouble()
}

/** The watch has a rotation-vector sensor (a compass heading for heading-up). */
fun hasHeadingSensor(context: Context): Boolean =
    (context.getSystemService(Context.SENSOR_SERVICE) as SensorManager).getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR) != null
