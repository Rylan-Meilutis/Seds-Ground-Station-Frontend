package com.ubseds.gs26.wear.ui

import android.Manifest
import android.location.Location
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.rotary.onRotaryScrollEvent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.wear.compose.material.Chip
import androidx.wear.compose.material.ChipDefaults
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.wear.compose.material.Text
import com.ubseds.gs26.wear.PhoneLink
import com.ubseds.gs26.wear.WatchLocationEffect
import com.ubseds.gs26.wear.core.Compass
import com.ubseds.gs26.wear.core.CompassTarget
import com.ubseds.gs26.wear.core.Geodesy
import com.ubseds.gs26.wear.core.LatLon
import com.ubseds.gs26.wear.core.MapTiles
import com.ubseds.gs26.wear.core.WatchSettings
import com.ubseds.gs26.wear.core.WatchState
import com.ubseds.gs26.wear.declinationAt
import com.ubseds.gs26.wear.hasLocationPermission
import com.ubseds.gs26.wear.rememberHeading
import kotlin.math.abs
import android.view.HapticFeedbackConstants
import android.view.accessibility.AccessibilityManager
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalView
import com.ubseds.gs26.wear.core.MapCamera
import com.ubseds.gs26.wear.core.MapGeometry
import com.ubseds.gs26.wear.core.PositionSource
import com.ubseds.gs26.wear.hasHeadingSensor
import kotlin.math.floor
import kotlinx.coroutines.delay

/**
 * Recovery compass. The watch's own GPS and rotation-vector sensor run only
 * while this page is [visible] (the background search-track service keeps
 * its own location while sharing); the arrow is target bearing minus true
 * heading. While the watch has no fix, the phone's relayed location
 * (`phone_fix`, at most 2 min old) stands in, labelled "Phone GPS".
 *
 * With "Map background" on and tiles cached (or, on a watch without a
 * working compass, even with none: the plain arrow could not point), the
 * station map fills the screen edge to edge, under the banners, with the
 * station map's controls (core `MapCamera`): it follows the watch (kept in
 * the middle) and turns heading-up with the watch's compass, or north-up,
 * or by hand. Without a heading (no rotation-vector sensor, an unreliable
 * one, no reading yet) the map stays north-up, the orientation button shows
 * north-up and cannot turn heading-up on, and the dot has no facing wedge;
 * heading-up comes back when a heading arrives. Rotary
 * input zooms (a tick at every whole level, within the cached levels); two
 * fingers turn and pinch. One-finger swipes always belong to the pager, so
 * the page is left like any other: a drag pans (and stops following) only
 * in pan mode, turned on with the pan button (3 o'clock, upper; a check
 * mark ends it, as do the locate button, leaving the page and 10 s without
 * a drag; not offered with TalkBack). The button at 9 o'clock shows north
 * and switches north-up / heading-up (in pan mode drag it around to turn
 * the map); the lower one at 3 o'clock re-centres. The watch dot carries a wedge for the way
 * the watch faces and an arrow toward the target on screen; the text sits
 * on dark plates at the top and the bottom. Switching target returns to
 * the fitted zoom.
 *
 * While the station predicts the rocket position after losing its signal,
 * `rocket_predicted` follows the rocket: pink, a hollow arrow and a dashed
 * ring on the map, labelled "Predicted: no signal", its age read as the time
 * since the last fix.
 */
@Composable
fun CompassPage(
    state: WatchState,
    now: Long,
    visible: Boolean,
    watchFix: MutableState<Location?>,
    link: PhoneLink,
    onLongPress: () -> Unit,
    banners: List<Pair<String, Color>> = emptyList(),
    footer: @Composable () -> Unit = {},
    hasFooter: Boolean = false,
) {
    val context = LocalContext.current
    val snapshot = state.snapshot ?: return
    val settings = state.settings
    var permitted by rememberSaveable { mutableStateOf(hasLocationPermission(context)) }
    var asked by rememberSaveable { mutableStateOf(false) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { r ->
        permitted = r[Manifest.permission.ACCESS_FINE_LOCATION] == true || hasLocationPermission(context)
    }
    val requestPermission = {
        launcher.launch(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION))
    }
    LaunchedEffect(visible) {
        if (visible && !permitted && !asked) { asked = true; requestPermission() }
    }

    // The watch's own GPS and compass, only while this page is on screen.
    WatchLocationEffect(visible, settings.power == WatchSettings.POWER_RECOVERY, permitted, watchFix)
    val heading by rememberHeading(visible)
    val headingAvailable = remember { hasHeadingSensor(context) }

    val targets = Compass.orderedTargets(snapshot, settings)
    if (targets.isEmpty()) {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            Banners(banners)
            Box(Modifier.fillMaxWidth().weight(1f)) { Message("No compass targets from the phone") }
            footer()
        }
        return
    }
    var selectedId by rememberSaveable { mutableStateOf(targets.first().id) }
    var camera by rememberSaveable(stateSaver = CameraSaver) { mutableStateOf(MapCamera()) }
    val selected = targets.indexOfFirst { it.id == selectedId }.coerceAtLeast(0)
    fun step(by: Int) {
        selectedId = targets[(selected + by).mod(targets.size)].id
        camera = camera.targetChanged()
    }

    val fix = watchFix.value
    val declination = declinationAt(fix)
    // An unreliable (uncalibrated) reading counts as no heading: north-up.
    val headingTrue = heading?.takeUnless { it.unreliable }?.let { Geodesy.magneticToTrueDeg(it.magneticDeg, declination) }
    val compassWorks = headingAvailable && heading?.unreliable != true
    // The watch's own fix; the phone's relayed one only while the watch has none.
    val user = MapGeometry.userPosition(fix?.let { LatLon(it.latitude, it.longitude) }, snapshot.phoneFix, state.receivedAtMs, now)
    val userPos = user?.position
    val fromPhone = user?.source == PositionSource.PHONE
    val view = Compass.view(
        targets[selected], userPos, headingTrue, declination,
        settings, state.receivedAtMs, now,
    )

    // Map background: the camera (follow, orientation, pan, rotary zoom).
    val cachedKeys by link.tiles.keys.collectAsStateWithLifecycle()
    val manifest by link.tiles.manifest.collectAsStateWithLifecycle()
    val focus = remember { FocusRequester() }
    LaunchedEffect(visible) { if (visible) runCatching { focus.requestFocus() } }
    val selectedPos = Compass.position(targets[selected], userPos)
    val zoomRange = remember(cachedKeys) { MapGeometry.viewZoomRange(cachedKeys) }
    val fitZoom = if (userPos != null && view.distanceM != null) {
        MapTiles.autoFitZoom(view.distanceM!!, userPos.lat, 70.0, MapTiles.MIN_FIT_ZOOM, MapTiles.MAX_FIT_ZOOM)
    } else 15.0
    val mapCenter = camera.viewCenter(userPos ?: selectedPos)
    val zoom = camera.viewZoom(fitZoom, zoomRange)
    val rotation = camera.rotationDeg(headingTrue)
    val showMap = MapCamera.showsMap(settings.map.enabled, mapCenter != null, cachedKeys.isNotEmpty(), compassWorks)
    val haptics = LocalView.current
    fun zoomBy(levels: Double) {
        val offset = MapCamera.clampedOffset(camera.zoomOffset + levels, fitZoom, zoomRange)
        val before = camera.viewZoom(fitZoom, zoomRange)
        camera = camera.copy(zoomOffset = offset)
        // A tick at every whole zoom level, like the crown's detents.
        if (floor(before) != floor(camera.viewZoom(fitZoom, zoomRange))) {
            haptics.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        }
    }
    // Pan mode: off when the page is left or TalkBack runs, and after 10 s without a drag.
    val talkBack = rememberTouchExploration()
    LaunchedEffect(visible, talkBack) { if (!visible || talkBack) camera = camera.endPanMode() }
    LaunchedEffect(camera.panMode, camera.panTouchedMs) {
        if (camera.panMode) {
            delay(MapCamera.PAN_IDLE_MS)
            camera = camera.endPanIfIdle(System.currentTimeMillis())
        }
    }
    // The gesture handlers read the camera state when they run, so every
    // move builds on the previous one.
    val panMode by rememberUpdatedState(camera.panMode)
    val onPan by rememberUpdatedState { d: Offset ->
        camera.viewCenter(userPos ?: selectedPos)?.let { from ->
            camera = camera.pan(d.x.toDouble(), d.y.toDouble(), from, camera.viewZoom(fitZoom, zoomRange), headingTrue)
                .touchPan(System.currentTimeMillis())
        }
    }
    val onTwist by rememberUpdatedState { deg: Double, levels: Double ->
        if (deg != 0.0) camera = camera.rotate(deg, headingTrue)
        if (levels != 0.0) zoomBy(levels)
    }

    Box(
        Modifier.fillMaxSize()
            .onRotaryScrollEvent { event ->
                if (!showMap) return@onRotaryScrollEvent false
                zoomBy(event.verticalScrollPixels / 240.0)
                true
            }
            .focusRequester(focus)
            .focusable()
            .pointerInput(targets.size, selected) {
                detectTapGestures(onTap = { step(1) }, onLongPress = { onLongPress() })
            }
            .then(
                if (showMap) {
                    // Two fingers turn and pinch; one finger pans only in pan
                    // mode, else the swipe goes to the pager.
                    Modifier.pointerInput(Unit) {
                        mapGestures(
                            panMode = { panMode },
                            onPan = { d -> onPan(d) },
                            onTwist = { deg, levels -> onTwist(deg, levels) },
                        )
                    }
                } else {
                    Modifier.pointerInput(targets.size, selected) {
                        var total = 0f
                        detectVerticalDragGestures(
                            onDragStart = { total = 0f },
                            onDragEnd = { if (abs(total) > 40f) step(if (total < 0) 1 else -1) },
                            onVerticalDrag = { _, dy -> total += dy },
                        )
                    }
                },
            ),
    ) {
        if (showMap) {
            val markers = targets.mapNotNull { t ->
                Compass.position(t, userPos)?.let {
                    MapMarker(t.id, it, t.id == targets[selected].id, t.stale, predicted = t.predicted)
                }
            }
            MapLayer(
                cache = link.tiles,
                cachedKeys = cachedKeys,
                view = MapView(
                    mapCenter!!, zoom, rotation, userPos,
                    bearingTrueDeg = view.bearingTrueDeg, headingTrueDeg = headingTrue, userFromPhone = fromPhone,
                ),
                markers = markers,
                onVisible = { keys -> if (visible) link.fetchMissingTiles(keys) },
            )
        }
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            Banners(banners)
            Box(Modifier.fillMaxWidth().weight(1f)) {
                val hints = buildList {
                    if (showMap && camera.panMode) add("Drag to move the map" to Dim)
                    when {
                        !permitted && !fromPhone -> Unit
                        fromPhone -> add("Phone GPS · no watch fix" to Amber)
                        userPos == null -> add("Waiting for watch GPS" to Dim)
                        view.nearText != null -> add(view.nearText!! to Amber)
                    }
                    // Why no imagery shows (core `tileHint`): none yet, still
                    // arriving, or the view is outside the cached area.
                    if (showMap && mapCenter != null) {
                        MapTiles.tileHint(
                            settings.map.enabled, manifest, cachedKeys,
                            MapTiles.covers(cachedKeys, mapCenter.lat, mapCenter.lon, zoom), mapCenter,
                        )?.let { add(it to Dim) }
                    }
                    Compass.headingHint(showMap, headingAvailable, heading?.needsCalibration == true, camera.orientation)
                        ?.let { add(it to if (headingAvailable) Amber else Dim) }
                }.take(if (showMap) 2 else 3)
                val allow: @Composable () -> Unit = {
                    if (!permitted) {
                        Chip(
                            onClick = { requestPermission() },
                            label = { Text("Allow location", fontSize = 12.sp) },
                            colors = ChipDefaults.secondaryChipColors(),
                        )
                    }
                }
                if (showMap) {
                    MapText(view, targets.size, selected, hints, top = banners.isEmpty(), bottomInset = !hasFooter, allow = allow)
                } else {
                    PlainCompass(view, targets.size, selected, hints, allow = allow)
                }
            }
            footer()
        }
        if (showMap) {
            MapControls(
                camera = camera,
                rotationDeg = rotation,
                headingUp = camera.headingUp(headingTrue),
                headingAvailable = headingTrue != null,
                showPan = !talkBack,
                onOrientation = { camera = camera.tapOrientation(headingTrue != null) },
                onTurn = { deg -> camera = camera.rotate(deg, headingTrue).touchPan(System.currentTimeMillis()) },
                onPanMode = { camera = camera.togglePanMode(System.currentTimeMillis()) },
                onLocate = { camera = camera.tapLocate() },
            )
        }
    }
}

/**
 * Text over the map, on dark rounded plates so it reads on any imagery:
 * the target at the top, the distance, bearing and fix age at the bottom,
 * with the middle left to the map, the watch dot and its direction cue.
 */
@Composable
private fun MapText(
    view: CompassTarget,
    count: Int,
    selected: Int,
    hints: List<Pair<String, Color>>,
    top: Boolean,
    bottomInset: Boolean,
    allow: @Composable () -> Unit,
) {
    Column(
        Modifier.fillMaxSize().padding(top = if (top) 30.dp else 2.dp, bottom = if (bottomInset) 22.dp else 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Plate(Modifier.padding(horizontal = 28.dp)) {
            TargetTitle(view)
            view.fallbackLabel?.let { Text(it, fontSize = 10.sp, color = Amber, maxLines = 1) }
            if (count > 1) Text("${selected + 1}/$count · tap for next", fontSize = 9.sp, color = OnPlateDim, maxLines = 1)
        }
        Spacer(Modifier.weight(1f))
        allow()
        // Hints on a plate of their own: wider than the plate below, which
        // sits where the round face narrows.
        if (hints.isNotEmpty()) {
            Plate(Modifier.padding(horizontal = 24.dp, vertical = 3.dp)) {
                for ((text, color) in hints) Hint(text, color, onMap = true)
            }
        }
        Plate(Modifier.padding(horizontal = 48.dp)) {
            Text(view.distanceText, fontSize = 24.sp, fontWeight = FontWeight.Bold, maxLines = 1)
            Text(
                view.bearingLine,
                fontSize = 10.sp, color = OnPlateDim, textAlign = TextAlign.Center, maxLines = 2,
            )
        }
    }
}

/** Without the map: the arrow round the rim and the text in the middle. */
@Composable
private fun PlainCompass(
    view: CompassTarget,
    count: Int,
    selected: Int,
    hints: List<Pair<String, Color>>,
    allow: @Composable () -> Unit,
) {
    view.arrowDeg?.let {
        Arrow(it, if (view.predicted) Predicted else if (view.stale) Dim else Color(0xFF4FC3F7), hollow = view.predicted)
    }
    Column(
        Modifier.fillMaxSize(),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        TargetTitle(view)
        view.fallbackLabel?.let { Text(it, fontSize = 10.sp, color = Amber) }
        Text(view.distanceText, fontSize = 30.sp, fontWeight = FontWeight.Bold)
        allow()
        for ((text, color) in hints) Hint(text, color)
        if (view.nearText == null) view.bearingText?.let { Text(it, fontSize = 12.sp) }
        Text(view.ageLine, fontSize = 10.sp, color = Dim)
        if (count > 1) Text("${selected + 1}/$count · tap for next", fontSize = 9.sp, color = Dim)
    }
}

@Composable
private fun TargetTitle(view: CompassTarget) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(
            view.label, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1,
            overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
            color = if (view.predicted) Predicted else Color.Unspecified,
        )
        if (view.stale) {
            Text(
                "STALE", fontSize = 9.sp, color = Color.Black, fontWeight = FontWeight.Bold,
                modifier = Modifier.padding(start = 4.dp).background(Amber, RoundedCornerShape(4.dp))
                    .padding(horizontal = 3.dp),
            )
        }
    }
}

/** Dark backing for text on the map (white text keeps at least 7:1 on the brightest imagery). */
@Composable
private fun Plate(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier.background(PlateColor, RoundedCornerShape(14.dp)).padding(horizontal = 10.dp, vertical = 3.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        content = content,
    )
}

private val PlateColor = Color(0xB8000000)
/** Secondary text on a [Plate] (lighter than [Dim], which is for black backgrounds). */
private val OnPlateDim = Color(0xFFD0D0D0)

@Composable
private fun Hint(text: String, color: Color = Dim, onMap: Boolean = false) {
    Text(
        text, fontSize = 11.sp, color = if (onMap && color == Dim) OnPlateDim else color, textAlign = TextAlign.Center,
        modifier = if (onMap) Modifier else Modifier.padding(horizontal = 24.dp),
    )
}

/** Loss-of-signal prediction pink (#f472b6), shared with the station map. */
internal val Predicted = Color(0xFFF472B6)

/** Arrow around the rim, pointing [deg] clockwise from 12 o'clock; [hollow] for a predicted target. */
@Composable
private fun Arrow(deg: Double, color: Color, hollow: Boolean = false) {
    Canvas(Modifier.fillMaxSize()) {
        rotate(deg.toFloat()) {
            val c = center
            val r = size.minDimension / 2f
            val tip = Offset(c.x, c.y - r + 4f)
            val base = c.y - r + r * 0.28f
            val half = r * 0.14f
            val path = Path().apply {
                moveTo(tip.x, tip.y)
                lineTo(c.x + half, base)
                lineTo(c.x, base - half * 0.5f)
                lineTo(c.x - half, base)
                close()
            }
            if (hollow) drawPath(path, color, style = Stroke(width = 3f)) else drawPath(path, color)
        }
    }
}

/** TalkBack (touch exploration) is on: pan mode is not offered, its swipes are TalkBack's. */
@Composable
private fun rememberTouchExploration(): Boolean {
    val context = LocalContext.current
    val manager = remember { context.getSystemService(AccessibilityManager::class.java) }
    val on = remember { mutableStateOf(manager?.isTouchExplorationEnabled == true) }
    DisposableEffect(manager) {
        val listener = AccessibilityManager.TouchExplorationStateChangeListener { on.value = it }
        manager?.addTouchExplorationStateChangeListener(listener)
        onDispose { manager?.removeTouchExplorationStateChangeListener(listener) }
    }
    return on.value
}
