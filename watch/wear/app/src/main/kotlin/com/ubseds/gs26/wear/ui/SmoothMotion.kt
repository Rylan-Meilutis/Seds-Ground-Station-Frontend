package com.ubseds.gs26.wear.ui

import android.location.Location
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import com.ubseds.gs26.wear.core.LatLon
import com.ubseds.gs26.wear.core.MotionFix
import com.ubseds.gs26.wear.core.UserMotion
import kotlin.math.abs

/**
 * The watch dot drawn between fixes (core [UserMotion], docs/user-motion.md):
 * frames run only while it glides onto a new fix or dead-reckons, none for a
 * standing wearer or while the page is not composed. [fix] gives the speed,
 * course, accuracy and time of the watch's own position; the phone's relayed
 * one ([fromPhone]) has none and just glides.
 */
@Composable
fun rememberSmoothedUser(pos: LatLon?, fix: Location?, fromPhone: Boolean): LatLon? {
    val motion = remember { UserMotion() }
    var drawn by remember { mutableStateOf(pos) }
    LaunchedEffect(pos?.lat, pos?.lon) {
        if (pos == null) {
            drawn = null
            return@LaunchedEffect
        }
        val own = fix?.takeIf { !fromPhone }
        val sample = MotionFix(
            pos.lat, pos.lon,
            atMs = own?.time,
            accuracyM = own?.takeIf { it.hasAccuracy() }?.accuracy?.toDouble(),
            speedMps = own?.takeIf { it.hasSpeed() }?.speed?.toDouble(),
            courseDeg = own?.takeIf { it.hasBearing() }?.bearing?.toDouble(),
        )
        motion.add(sample, System.currentTimeMillis())
        while (true) {
            val p = motion.positionAt(System.currentTimeMillis()) ?: break
            drawn = LatLon(p.lat, p.lon)
            if (!p.moving) break
            withFrameMillis { }
        }
    }
    return drawn
}

/**
 * The heading drawn (map rotation, facing wedge): a shortest-arc low-pass of
 * [target] on display frames (core [UserMotion.headingStep]); a change under
 * [STEADY_DEG] while settled is sensor noise and draws nothing.
 */
@Composable
fun rememberSmoothedHeading(target: Double?): Double? {
    var shown by remember { mutableStateOf(target) }
    var settled by remember { mutableStateOf(true) }
    LaunchedEffect(target) {
        if (target == null) {
            shown = null
            return@LaunchedEffect
        }
        val current = shown
        if (current == null) {
            shown = target
            return@LaunchedEffect
        }
        if (settled && abs(UserMotion.turnDeg(current, target)) < STEADY_DEG) return@LaunchedEffect
        settled = false
        var last = withFrameMillis { it } - 16
        while (true) {
            val now = withFrameMillis { it }
            val (deg, done) = UserMotion.headingStep(shown, target, (now - last).toDouble())
            last = now
            shown = deg
            if (done) {
                settled = true
                break
            }
        }
    }
    return shown
}

private const val STEADY_DEG = 1.0
