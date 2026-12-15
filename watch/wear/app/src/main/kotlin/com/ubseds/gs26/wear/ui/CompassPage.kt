package com.ubseds.gs26.wear.ui

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.LocalActivity
import android.location.Location
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.Column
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
import com.ubseds.gs26.wear.core.CompassControls
import com.ubseds.gs26.wear.core.CompassIcon
import com.ubseds.gs26.wear.core.CompassLayout
import com.ubseds.gs26.wear.core.CompassLine
import com.ubseds.gs26.wear.core.CompassScreen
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
import com.ubseds.gs26.wear.core.MapCrown
import com.ubseds.gs26.wear.core.OrientationButton
import com.ubseds.gs26.wear.core.OrientationTap
import com.ubseds.gs26.wear.core.MapGeometry
import com.ubseds.gs26.wear.core.PositionSource
import com.ubseds.gs26.wear.core.ScreenOffset
import com.ubseds.gs26.wear.core.TwoFingerStep
import com.ubseds.gs26.wear.hasHeadingSensor
import kotlin.math.floor
import androidx.compose.ui.platform.LocalDensity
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
 * heading-up comes back when a heading arrives. The gestures are a maps
 * app's, as on the phone and the Apple Watch: a one-finger drag starting
 * inside the map pans it and stops following; a swipe starting within 20 dp
 * of the left or right edge changes page (core `MapDrag`; the map leaves it
 * to the pager, which follows the finger; paging off the map is the edge
 * swipes and the page dots); rotary input (crown or bezel) zooms the map,
 * whether or not tiles are cached (core `MapCrown`: 240 px per level, a
 * tick at every whole level, within the cached levels, 10-17 with nothing
 * cached), so the watch, the targets and the arrow scale with or without a
 * background, and it never changes page. The page shows no scroll or
 * position indicator (`MapCrown.showsScrollIndicator`; the app's Scaffold
 * draws none). Two fingers pinch and twist
 * about their midpoint (core `TwoFingers`: a pinch turns only past 25 dp of
 * arc, a twist zooms only past a 7% spread; a twist stops following, a
 * pinch keeps it); a double tap zooms in one level at the finger, so a
 * single tap (the next target) waits out the double-tap time. With TalkBack
 * one finger never moves the map. The button at 9 o'clock shows north and
 * switches north-up / heading-up (a tap keeps following); dragged around the
 * face it turns the map and stops following. The one at 3 o'clock
 * re-centres. The watch dot carries a wedge for the way
 * the watch faces and an arrow toward the target on screen. The text never
 * crosses the buttons (core `CompassLayout`): above them one banner, the
 * target name and one short status line (stale, predicted, and small
 * icons for no map tiles and no compass); below them one hint, the
 * distance and the bearing line, each on a dark plate. Lines that do not fit
 * a small face are left out, least important first. Switching target returns
 * to the fitted zoom.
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
    val activity = LocalActivity.current
    val prompts = remember(context) { context.getSharedPreferences("location_prompt", Context.MODE_PRIVATE) }
    var permitted by remember { mutableStateOf(hasLocationPermission(context)) }
    var asked by rememberSaveable { mutableStateOf(false) }
    var completedPrompt by remember { mutableStateOf(prompts.getBoolean("completed", false)) }
    var settingsUnavailable by rememberSaveable { mutableStateOf(false) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { result ->
        permitted = hasLocationPermission(context)
        if (result.containsKey(Manifest.permission.ACCESS_FINE_LOCATION)) {
            completedPrompt = !permitted
            prompts.edit().putBoolean("completed", completedPrompt).apply()
        }
    }
    val requestPermission = {
        launcher.launch(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION))
    }
    LaunchedEffect(visible) {
        if (visible) {
            permitted = hasLocationPermission(context)
            if (permitted && completedPrompt) {
                completedPrompt = false
                prompts.edit().remove("completed").apply()
            }
            if (!permitted && !asked && !completedPrompt) {
                asked = true
                requestPermission()
            }
        }
    }
    val openSettings = completedPrompt && activity != null &&
        !activity.shouldShowRequestPermissionRationale(Manifest.permission.ACCESS_FINE_LOCATION)
    val allow: @Composable () -> Unit = {
        if (!permitted && settingsUnavailable) {
            // Keep directions within the same side insets as the target title on round faces.
            val face = LocalConfiguration.current
            val width = if (face.isScreenRound) {
                Modifier.widthIn(max = (face.screenWidthDp - 48).coerceAtLeast(1).dp)
            } else Modifier
            Text(
                "Settings › Apps › GS26 › Permissions",
                modifier = width.verticalScroll(rememberScrollState()).clearAndSetSemantics {
                    contentDescription = "Open watch Settings, then Apps, GS26, Permissions, and Location."
                },
                fontSize = 12.sp,
                lineHeight = 14.sp,
                textAlign = TextAlign.Center,
            )
        } else if (!permitted) {
            Chip(
                onClick = {
                    if (openSettings) {
                        try {
                            context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                                Uri.fromParts("package", context.packageName, null)))
                        } catch (_: ActivityNotFoundException) {
                            settingsUnavailable = true
                        }
                    } else {
                        requestPermission()
                    }
                },
                label = { Text(if (openSettings) "Location settings" else "Allow location", fontSize = 12.sp) },
                colors = ChipDefaults.secondaryChipColors(),
            )
        }
    }

    // The watch's own GPS and compass, only while this page is on screen.
    WatchLocationEffect(visible, settings.power == WatchSettings.POWER_RECOVERY, permitted, watchFix)
    val heading by rememberHeading(visible)
    val headingAvailable = remember { hasHeadingSensor(context) }

    val targets = Compass.orderedTargets(snapshot, settings)
    if (targets.isEmpty()) {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            Banners(banners)
            allow()
            Box(Modifier.fillMaxWidth().weight(1f)) { Message("No compass targets from the phone") }
            footer()
        }
        return
    }
    var selectedId by rememberSaveable { mutableStateOf(targets.first().id) }
    var camera by rememberSaveable(stateSaver = CameraSaver) { mutableStateOf(MapCamera()) }
    // Until when the map says "No compass · drag to turn" (an orientation
    // tap with nothing to switch to).
    var noCompassUntil by remember { mutableStateOf(0L) }
    // The view's tiles (MapLayer). They are fetched when the view changes,
    // and also while it stands still: without a watch fix the map is centred
    // on a target that never moves (the saved ground station), so a fetch
    // skipped while the page was off screen (the pager composes its
    // neighbours) or before the direct link was set up, or a tile the
    // station did not serve yet, would otherwise never be asked for again.
    var viewTiles by remember { mutableStateOf(emptyList<String>()) }
    val selected = targets.indexOfFirst { it.id == selectedId }.coerceAtLeast(0)
    fun step(by: Int) {
        selectedId = targets[(selected + by).mod(targets.size)].id
        camera = camera.targetChanged()
    }

    val fix = watchFix.value
    val declination = declinationAt(fix)
    // An unreliable (uncalibrated) reading counts as no heading: north-up.
    val headingTrue = heading?.takeUnless { it.unreliable }?.let { Geodesy.magneticToTrueDeg(it.magneticDeg, declination) }
    // The watch's own fix; the phone's relayed one only while the watch has none.
    val user = MapGeometry.userPosition(fix?.let { LatLon(it.latitude, it.longitude) }, snapshot.phoneFix, state.receivedAtMs, now)
    val userPos = user?.position
    val fromPhone = user?.source == PositionSource.PHONE
    // What the map draws: the dot gliding between fixes, the heading turning smoothly (SmoothMotion.kt).
    val drawnUser = rememberSmoothedUser(userPos, fix, fromPhone)
    val drawnHeading = rememberSmoothedHeading(headingTrue)
    val view = Compass.view(
        targets[selected], userPos, headingTrue, declination,
        settings, state.receivedAtMs, now,
    )

    // Map background: the camera (follow, orientation, pan, rotary and pinch zoom).
    val cachedKeys by link.tiles.keys.collectAsStateWithLifecycle()
    val manifest by link.tiles.manifest.collectAsStateWithLifecycle()
    // Read so the "No map tiles: ..." line follows the tile paths.
    val stationTiles by link.stationTileOutcome.collectAsStateWithLifecycle()
    val phoneReachable by link.phoneReachable.collectAsStateWithLifecycle()
    val tileSources = remember(stationTiles, phoneReachable, now) { link.tileSources(now) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(visible) { if (visible) { val _ = runCatching { focus.requestFocus() } } }
    val selectedPos = Compass.position(targets[selected], userPos)
    val zoomRange = remember(cachedKeys) { MapGeometry.viewZoomRange(cachedKeys) }
    val fitZoom = if (userPos != null && view.distanceM != null) {
        MapTiles.autoFitZoom(view.distanceM!!, userPos.lat, 70.0, MapTiles.MIN_FIT_ZOOM, MapTiles.MAX_FIT_ZOOM)
    } else 15.0
    val mapCenter = camera.viewCenter(drawnUser ?: selectedPos)
    val zoom = camera.viewZoom(fitZoom, zoomRange)
    val rotation = camera.rotationDeg(drawnHeading)
    val showMap = MapCamera.showsMap(settings.map.enabled, mapCenter != null)
    // A page that draws no map (no centre yet) still asks for the tiles a
    // map here would need, so they are there when it appears.
    val density = LocalDensity.current
    val screen = LocalConfiguration.current
    val pendingTiles = if (!showMap && settings.map.enabled && mapCenter != null) {
        val w = with(density) { screen.screenWidthDp.dp.toPx() }.toDouble()
        val h = with(density) { screen.screenHeightDp.dp.toPx() }.toDouble()
        MapTiles.visibleTiles(mapCenter.lat, mapCenter.lon, zoom, w, h).tiles.map { it.tile.key }
    } else {
        emptyList()
    }
    val fallbackTiles by rememberUpdatedState(pendingTiles)
    LaunchedEffect(visible) {
        while (visible) {
            val keys = viewTiles.ifEmpty { fallbackTiles }
            if (keys.isNotEmpty()) link.fetchMissingTiles(keys)
            delay(MAP_TILE_RETRY_MS)
        }
    }
    val haptics = LocalView.current
    // Rotary input zooms the map, tiles cached or not (core `MapCrown`):
    // a tick at every whole zoom level. It never changes page.
    fun zoomBy(px: Double) {
        val before = camera.viewZoom(fitZoom, zoomRange)
        camera = camera.copy(zoomOffset = MapCrown.rotaryOffset(camera.zoomOffset, px, fitZoom, zoomRange))
        if (floor(before) != floor(camera.viewZoom(fitZoom, zoomRange))) {
            haptics.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        }
    }
    // With TalkBack its own swipes page: one finger never moves the map.
    val talkBack = rememberTouchExploration()
    // The gesture handlers read the camera state when they run, so every
    // move builds on the previous one.
    val panEnabled by rememberUpdatedState(!talkBack)
    val onPan by rememberUpdatedState { d: Offset ->
        camera.viewCenter(drawnUser ?: selectedPos)?.let { from ->
            camera = camera.pan(d.x.toDouble(), d.y.toDouble(), from, camera.viewZoom(fitZoom, zoomRange), drawnHeading)
        }
    }
    // A zoom and turn about a point (px from the view centre): two fingers, a double tap.
    val moveAbout by rememberUpdatedState { levels: Double, deg: Double, from: ScreenOffset, to: ScreenOffset, release: Boolean ->
        camera.viewCenter(drawnUser ?: selectedPos)?.let { center ->
            val before = camera.viewZoom(fitZoom, zoomRange)
            camera = camera.moveAbout(levels, deg, from, to, center, fitZoom, zoomRange, drawnHeading, release)
            // A tick at every whole zoom level, like the crown's detents.
            if (floor(before) != floor(camera.viewZoom(fitZoom, zoomRange))) {
                haptics.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
            }
        }
    }
    val onTwoFingers = { s: TwoFingerStep -> moveAbout(s.levels, s.deg, s.from, s.to, s.release) }

    Box(
        Modifier.fillMaxSize()
            .onRotaryScrollEvent { event ->
                if (visible) zoomBy(event.verticalScrollPixels.toDouble())
                true
            }
            .focusRequester(focus)
            .focusable()
            .pointerInput(targets.size, selected, showMap) {
                // A tap: the next target. On the map a double tap zooms in one
                // level at the finger (the single tap then waits out the
                // double-tap time, as everywhere on Android).
                detectTapGestures(
                    onTap = { step(1) },
                    onDoubleTap = if (showMap) {
                        { p ->
                            val at = ScreenOffset((p.x - size.width / 2f).toDouble(), (p.y - size.height / 2f).toDouble())
                            val _ = moveAbout(MapCamera.DOUBLE_TAP_LEVELS, 0.0, at, at, false)
                        }
                    } else null,
                    onLongPress = { onLongPress() },
                )
            }
            .then(
                if (showMap) {
                    // One finger pans (from the edge it pages), two pinch and
                    // twist about their midpoint.
                    Modifier.pointerInput(Unit) {
                        mapGestures(
                            panEnabled = { panEnabled },
                            onPan = { d -> val _ = onPan(d) },
                            onTwoFingers = { s -> val _ = onTwoFingers(s) },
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
                    MapMarker(
                        t.id, it, t.id == targets[selected].id, t.stale,
                        predicted = t.predicted, landing = Compass.isLandingTarget(t.id),
                        headingDeg = t.headingDeg,
                    )
                }
            }
            MapLayer(
                cache = link.tiles,
                cachedKeys = cachedKeys,
                view = MapView(
                    mapCenter!!, zoom, rotation, drawnUser,
                    bearingTrueDeg = view.bearingTrueDeg, headingTrueDeg = drawnHeading, userFromPhone = fromPhone,
                ),
                markers = markers,
                onVisible = { keys ->
                    viewTiles = keys
                    if (visible) link.fetchMissingTiles(keys)
                },
            )
        }
        if (showMap) {
            // One short line: why the map is black first (no tiles for the
            // view), else a hint that needs the user; no compass is an icon.
            val userHint = when {
                !permitted && !fromPhone -> null
                fromPhone -> "Phone GPS · no watch fix" to Amber
                userPos == null -> "Waiting for watch GPS" to Dim
                view.nearText != null -> view.nearText!! to Amber
                else -> Compass.headingHint(true, true, heading?.needsCalibration == true, camera.orientation)
                    ?.takeIf { headingAvailable }?.let { it to Amber }
            }
            val tileHint = mapCenter?.let {
                MapTiles.tileHint(
                    settings.map.enabled, manifest, cachedKeys, MapTiles.covers(cachedKeys, it.lat, it.lon, zoom), it,
                    sources = tileSources,
                )
            }
            val notice = (OrientationButton.NO_COMPASS_NOTICE to Amber).takeIf { now < noCompassUntil }
            val hint = notice ?: tileHint?.let { it to Amber } ?: userHint
            MapText(
                view, targets.size, banners.firstOrNull(), hint,
                icons = CompassLayout.icons(null, headingAvailable),
                tileHint = tileHint,
                footerDp = if (hasFooter) FOOTER_DP else 0f,
                allow = allow,
            )
            if (hasFooter) Box(Modifier.align(Alignment.BottomCenter)) { footer() }
        } else {
            Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
                // One banner, as on the map.
                Banners(banners.take(1))
                Box(Modifier.fillMaxWidth().weight(1f)) {
                    val hints = buildList {
                        when {
                            !permitted && !fromPhone -> Unit
                            fromPhone -> add("Phone GPS · no watch fix" to Amber)
                            userPos == null -> add("Waiting for watch GPS" to Dim)
                            view.nearText != null -> add(view.nearText!! to Amber)
                        }
                        Compass.headingHint(false, headingAvailable, heading?.needsCalibration == true, camera.orientation)
                            ?.let { add(it to if (headingAvailable) Amber else Dim) }
                    }.take(2)
                    PlainCompass(view, targets.size, selected, hints, allow = allow)
                }
                footer()
            }
        }
        if (showMap) {
            MapControls(
                camera = camera,
                rotationDeg = rotation,
                headingUp = camera.headingUp(headingTrue),
                headingAvailable = headingTrue != null,
                onOrientation = {
                    val result = camera.orientationTap(headingTrue != null)
                    camera = camera.tapOrientation(headingTrue != null)
                    noCompassUntil = if (result == OrientationTap.NO_COMPASS) System.currentTimeMillis() + NOTICE_MS else 0L
                    haptics.performHapticFeedback(
                        if (result == OrientationTap.NO_COMPASS) HapticFeedbackConstants.REJECT else HapticFeedbackConstants.CLOCK_TICK,
                    )
                },
                // Turning by hand stops following, as on the phone's map.
                onTurn = { deg ->
                    camera.viewCenter(drawnUser ?: selectedPos)?.let { center -> camera = camera.rotate(deg, drawnHeading, center) }
                },
                onLocate = { camera = camera.tapLocate() },
            )
        }
    }
}

/**
 * Text over the map, each line in its own row of core `CompassLayout` (on a
 * dark plate so it reads on any imagery): the target name and the one
 * banner above the buttons, the distance below them, and at most one short
 * status line (core `CompassLayout.mapLines`: the hint, else stale /
 * predicted, else the bearing); the line under the name carries the
 * distance only when the distance line found no room. The middle is left to the map, the watch dot, its
 * direction cue and the buttons.
 */
@Composable
private fun BoxScope.MapText(
    view: CompassTarget,
    count: Int,
    banner: Pair<String, Color>?,
    hint: Pair<String, Color>?,
    icons: List<CompassIcon>,
    tileHint: String?,
    footerDp: Float,
    allow: @Composable () -> Unit,
) {
    val round = LocalConfiguration.current.isScreenRound
    BoxWithConstraints(Modifier.matchParentSize()) {
        val screen = CompassScreen(
            maxWidth.value.toDouble(), maxHeight.value.toDouble(), round,
            safeTop = TIME_DP, safeBottom = DOTS_DP + footerDp,
        )
        // The line under the name carries the distance only when the big
        // distance line found no room (core `CompassLayout.fitted`).
        val status = CompassLayout.statusText(view.stale, view.predicted)
        val layout = CompassLayout.fitted(
            screen, MAP_CONTROLS,
            CompassLayout.mapLines(
                banner = banner != null,
                distanceKnown = view.distanceM != null,
                hint = hint != null,
                status = status != null || icons.isNotEmpty(),
            ),
        )
        val distanceShown = layout.rect(CompassLine.DISTANCE) != null
        for ((line, r) in layout.lines) {
            Box(
                Modifier.offset(r.x.dp, r.y.dp).size(r.width.dp, r.height.dp),
                contentAlignment = Alignment.Center,
            ) {
                when (line) {
                    CompassLine.BANNER -> banner?.let { (text, color) ->
                        Text(
                            text, fontSize = 10.sp, fontWeight = FontWeight.Bold, color = Color.Black, maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.background(color, RoundedCornerShape(7.dp)).padding(horizontal = 6.dp),
                        )
                    }
                    CompassLine.TITLE -> OnPlate {
                        Text(
                            view.label + if (count > 1) " ›" else "", fontSize = 13.sp, fontWeight = FontWeight.SemiBold,
                            maxLines = 1, overflow = TextOverflow.Ellipsis,
                            color = when {
                                view.predicted -> Predicted
                                layout.titleMarksStale(view.stale) -> Amber
                                else -> Color.Unspecified
                            },
                        )
                    }
                    CompassLine.SUBTITLE -> CompassLayout.subtitleText(view.distanceM?.let { view.distanceText }, distanceShown)?.let {
                        OnPlate { Text(it, fontSize = 9.sp, color = OnPlateDim, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    }
                    CompassLine.STATUS -> OnPlate {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            for (icon in icons) StatusIcon(icon, tileHint)
                            status?.let {
                                Text(
                                    it, fontSize = 10.sp, fontWeight = FontWeight.SemiBold, maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    color = if (view.stale) Amber else if (view.predicted) Predicted else OnPlateDim,
                                )
                            }
                        }
                    }
                    CompassLine.HINT -> hint?.let { (text, color) ->
                        OnPlate {
                            Text(
                                text, fontSize = 10.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                                color = if (color == Dim) OnPlateDim else color,
                            )
                        }
                    }
                    CompassLine.DISTANCE -> OnPlate {
                        Text(view.distanceText, fontSize = 22.sp, fontWeight = FontWeight.Bold, maxLines = 1)
                    }
                    CompassLine.BEARING -> OnPlate {
                        Text(view.bearingLine, fontSize = 10.sp, color = OnPlateDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
        // The location chip over the middle, clear of the side buttons.
        Box(Modifier.align(Alignment.Center).padding(horizontal = 40.dp)) { allow() }
    }
}

/** A struck-through map (no tiles) or compass (no compass), with the hint as its label. */
@Composable
private fun StatusIcon(icon: CompassIcon, tileHint: String?) {
    val label = if (icon == CompassIcon.NO_TILES) tileHint ?: "No map tiles" else "No compass · map north up"
    Canvas(Modifier.padding(end = 3.dp).size(10.dp).semantics { contentDescription = label }) {
        val stroke = 1.2.dp.toPx()
        if (icon == CompassIcon.NO_TILES) {
            drawRect(OnPlateDim, style = Stroke(stroke))
            drawLine(OnPlateDim, Offset(size.width / 2, 0f), Offset(size.width / 2, size.height), stroke)
        } else {
            drawCircle(OnPlateDim, size.minDimension / 2 - stroke, style = Stroke(stroke))
        }
        drawLine(Amber, Offset(0f, size.height), Offset(size.width, 0f), stroke)
    }
}

/** A line on a dark plate (white text keeps at least 7:1 on the brightest imagery). */
@Composable
private fun OnPlate(content: @Composable () -> Unit) {
    Box(Modifier.background(PlateColor, RoundedCornerShape(8.dp)).padding(horizontal = 6.dp)) { content() }
}

/** How long the "No compass" notice stays on the map. */
private const val NOTICE_MS = 2_500L

/** The map buttons (MapControls uses the same size and spacing). */
private val MAP_CONTROLS = CompassControls(size = 28.0, step = 34.0, leftMargin = 5.0, rightMargin = 7.0)

/** The time at the top and the page dots at the bottom, dp. */
private const val TIME_DP = 26.0
private const val DOTS_DP = 20.0

/** The opt-in page buttons under the map, dp. */
private const val FOOTER_DP = 60f

/** While the map is on screen, missing view tiles are asked for again this often (each at most once a minute). */
private const val MAP_TILE_RETRY_MS = 10_000L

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
        // Stale and predicted on one short line (the distance follows, so
        // nothing goes under the name).
        CompassLayout.statusText(view.stale, view.predicted)?.let {
            Text(it, fontSize = 10.sp, color = if (view.predicted && !view.stale) Predicted else Amber, maxLines = 1)
        }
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
            overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false).padding(horizontal = 24.dp),
            color = if (view.predicted) Predicted else Color.Unspecified,
        )
    }
}

private val PlateColor = Color(0xB8000000)
/** Secondary text on a plate (lighter than [Dim], which is for black backgrounds). */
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

/** TalkBack (touch exploration) is on: its swipes page, so one finger never moves the map. */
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
