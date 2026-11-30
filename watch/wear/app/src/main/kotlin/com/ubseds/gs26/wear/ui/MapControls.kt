package com.ubseds.gs26.wear.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.ubseds.gs26.wear.core.LatLon
import com.ubseds.gs26.wear.core.MapCamera
import com.ubseds.gs26.wear.core.MapGeometry
import com.ubseds.gs26.wear.core.MapOrientation
import com.ubseds.gs26.wear.core.ScreenOffset
import kotlin.math.log2

/** Keeps the compass map's camera across page changes (pan mode is not kept: leaving the page ends it). */
val CameraSaver: Saver<MapCamera, Any> = listSaver(
    save = {
        listOf(
            it.follow, it.orientation.ordinal, it.center?.lat ?: Double.NaN, it.center?.lon ?: Double.NaN,
            it.heldRotationDeg, it.zoomOffset,
        )
    },
    restore = {
        val lat = it[2] as Double
        val lon = it[3] as Double
        MapCamera(
            follow = it[0] as Boolean,
            orientation = MapOrientation.entries[it[1] as Int],
            center = if (lat.isNaN() || lon.isNaN()) null else LatLon(lat, lon),
            heldRotationDeg = it[4] as Double,
            zoomOffset = it[5] as Double,
        )
    },
)

private fun Offset.screen() = ScreenOffset(x.toDouble(), y.toDouble())

/**
 * Map gestures. Two fingers turn the map with them and pinch to zoom
 * ([onTwist] gets degrees clockwise and zoom levels). One finger pans (after
 * the touch slop; the map moves with the finger) only in [panMode]: otherwise
 * a one-finger swipe is never consumed and goes to the pager, so the page can
 * always be left; a one-finger move the pager has taken also ends a
 * two-finger gesture before it starts.
 */
suspend fun PointerInputScope.mapGestures(
    panMode: () -> Boolean,
    onPan: (Offset) -> Unit,
    onTwist: (deg: Double, levels: Double) -> Unit,
) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false)
        var moving = false
        var travel = Offset.Zero
        while (true) {
            val event = awaitPointerEvent()
            val pressed = event.changes.filter { it.pressed }
            if (pressed.isEmpty()) break
            // The pager is scrolling: leave the whole gesture to it.
            if (!moving && event.changes.any { it.isConsumed }) break
            if (pressed.size >= 2) {
                val a = pressed[0]
                val b = pressed[1]
                val deg = MapGeometry.twistDeg(
                    a.previousPosition.screen(), b.previousPosition.screen(), a.position.screen(), b.position.screen(),
                )
                val before = (a.previousPosition - b.previousPosition).getDistance()
                val after = (a.position - b.position).getDistance()
                val levels = if (before > 1f && after > 1f) log2(after / before).toDouble() else 0.0
                moving = true
                onTwist(deg, levels)
                event.changes.forEach { it.consume() }
            } else if (panMode()) {
                val c = pressed[0]
                val delta = c.positionChange()
                if (!moving) {
                    travel += delta
                    if (travel.getDistance() > viewConfiguration.touchSlop) {
                        moving = true
                        onPan(travel)
                        c.consume()
                    }
                } else {
                    onPan(delta)
                    c.consume()
                }
            }
        }
    }
}

private val ControlBack = Color(0xC0000000)
private val NorthRed = Color(0xFFFF5252)
private val ControlBlue = Color(0xFF4FC3F7)

/**
 * The map's buttons, at 9 and 3 o'clock where no text sits: the
 * orientation button (a needle pointing to north on screen; tap: north-up
 * ↔ heading-up, free → north-up; in pan mode drag it around the face to
 * turn the map by hand, it turns with the finger; without a heading it
 * stays north-up with a faint ring), and at 3 o'clock the pan button (four
 * arrows; tap for pan mode, then a check mark to finish; hidden with
 * TalkBack, [showPan] false) above the locate button (filled while
 * following the watch; tap to re-centre and follow, or to refit the zoom).
 * Outside pan mode every button is a plain click, so a swipe starting on one
 * still changes page.
 */
@Composable
fun BoxScope.MapControls(
    camera: MapCamera,
    rotationDeg: Double,
    /** Heading-up is in effect (core `MapCamera.headingUp`). */
    headingUp: Boolean,
    /** A heading to turn by right now; without one heading-up is unavailable. */
    headingAvailable: Boolean,
    showPan: Boolean,
    onOrientation: () -> Unit,
    onTurn: (Double) -> Unit,
    onPanMode: () -> Unit,
    onLocate: () -> Unit,
) {
    var page by remember { mutableStateOf(androidx.compose.ui.geometry.Rect.Zero) }
    Box(Modifier.matchParentSize().onGloballyPositioned { page = it.boundsInRoot() })
    val heading = headingUp
    val orientationLabel = when {
        heading -> "Heading up. Tap for north up"
        camera.orientation == MapOrientation.FREE -> "Map turned by hand. Tap for north up"
        headingAvailable -> "North up. Tap for heading up"
        else -> "North up. Heading up needs the compass"
    }
    var origin by remember { mutableStateOf(Offset.Zero) }
    val turn by rememberUpdatedState(onTurn)
    val tap by rememberUpdatedState(onOrientation)
    val turning = if (camera.panMode) {
        // Pan mode: a drag around the face turns the map, a tap switches orientation.
        Modifier.pointerInput(Unit) {
            awaitEachGesture {
                val down = awaitFirstDown()
                down.consume()
                var moved = false
                var travel = Offset.Zero
                while (true) {
                    val event = awaitPointerEvent()
                    val c = event.changes.firstOrNull { it.id == down.id } ?: break
                    if (!c.pressed) break
                    travel += c.positionChange()
                    if (!moved && travel.getDistance() > viewConfiguration.touchSlop) moved = true
                    if (moved) {
                        // Turn around the middle of the page, in this button's coordinates.
                        val pivot = page.center - origin
                        turn(MapGeometry.turnDeg(pivot.screen(), c.previousPosition.screen(), c.position.screen()))
                    }
                    c.consume()
                }
                if (!moved) tap()
            }
        }
    } else {
        // A plain click: a swipe starting here still changes page.
        Modifier.clickable(role = Role.Button) { tap() }
    }
    Box(
        Modifier.align(Alignment.CenterStart).padding(start = 5.dp).size(CONTROL)
            .onGloballyPositioned { origin = it.boundsInRoot().topLeft }
            .background(ControlBack, CircleShape)
            // A faint ring while heading-up is unavailable (no heading).
            .border(
                if (heading) 2.dp else 1.dp,
                if (heading) ControlBlue else Color.White.copy(alpha = if (headingAvailable) 0.5f else 0.25f),
                CircleShape,
            )
            .then(turning)
            .semantics {
                role = Role.Button
                contentDescription = orientationLabel
                onClick { tap(); true }
            },
    ) {
        Canvas(Modifier.fillMaxSize().padding(6.dp)) {
            rotate(rotationDeg.toFloat()) {
                val c = center
                val half = size.minDimension / 2f
                val w = half * 0.42f
                val north = Path().apply {
                    moveTo(c.x, c.y - half); lineTo(c.x + w, c.y); lineTo(c.x - w, c.y); close()
                }
                val south = Path().apply {
                    moveTo(c.x, c.y + half); lineTo(c.x + w, c.y); lineTo(c.x - w, c.y); close()
                }
                drawPath(north, NorthRed)
                drawPath(south, Color.White)
            }
        }
    }
    if (showPan) {
        Box(
            Modifier.align(Alignment.CenterEnd).offset(y = -CONTROL_STEP / 2).padding(end = 7.dp).size(CONTROL)
                .background(if (camera.panMode) ControlBlue else ControlBack, CircleShape)
                .border(1.dp, if (camera.panMode) ControlBlue else Color.White.copy(alpha = 0.5f), CircleShape)
                // A plain click: a drag from here still changes tab.
                .clickable(
                    onClickLabel = if (camera.panMode) "Done moving the map" else "Move the map",
                    role = Role.Button,
                    onClick = onPanMode,
                )
                .semantics { contentDescription = if (camera.panMode) "Moving the map" else "Move the map" },
        ) {
            Canvas(Modifier.fillMaxSize().padding(7.dp)) {
                val stroke = 2.dp.toPx()
                if (camera.panMode) {
                    // A check mark: tap to finish.
                    val path = Path().apply {
                        moveTo(size.width * 0.12f, size.height * 0.55f)
                        lineTo(size.width * 0.42f, size.height * 0.82f)
                        lineTo(size.width * 0.9f, size.height * 0.2f)
                    }
                    drawPath(path, Color.Black, style = Stroke(stroke * 1.2f, cap = StrokeCap.Round))
                } else {
                    // Four arrows: move the map.
                    val c = center
                    val r = size.minDimension / 2f
                    val head = r * 0.36f
                    drawLine(Color.White, Offset(c.x - r, c.y), Offset(c.x + r, c.y), stroke, StrokeCap.Round)
                    drawLine(Color.White, Offset(c.x, c.y - r), Offset(c.x, c.y + r), stroke, StrokeCap.Round)
                    for ((dx, dy) in listOf(0f to -1f, 1f to 0f, 0f to 1f, -1f to 0f)) {
                        val tip = Offset(c.x + dx * r, c.y + dy * r)
                        // The two barbs of each arrowhead, back from the tip.
                        val back = Offset(tip.x - dx * head, tip.y - dy * head)
                        drawLine(Color.White, tip, Offset(back.x + dy * head, back.y + dx * head), stroke, StrokeCap.Round)
                        drawLine(Color.White, tip, Offset(back.x - dy * head, back.y - dx * head), stroke, StrokeCap.Round)
                    }
                }
            }
        }
    }
    Box(
        Modifier.align(Alignment.CenterEnd).offset(y = if (showPan) CONTROL_STEP / 2 else 0.dp).padding(end = 7.dp).size(CONTROL)
            .background(ControlBack, CircleShape)
            .border(if (camera.follow) 2.dp else 1.dp, if (camera.follow) ControlBlue else Color.White.copy(alpha = 0.5f), CircleShape)
            // A plain click: a drag from here still changes tab.
            .clickable(
                onClickLabel = if (camera.follow) "Fit the target" else "Re-centre on the watch",
                role = Role.Button,
                onClick = onLocate,
            )
            .semantics {
                contentDescription = if (camera.follow) "Following the watch" else "Not following the watch"
            },
    ) {
        Canvas(Modifier.fillMaxSize().padding(7.dp)) {
            val r = size.minDimension / 2f
            val color = if (camera.follow) ControlBlue else Color.White
            drawCircle(color, r * 0.62f, style = Stroke(2.dp.toPx()))
            for ((dx, dy) in listOf(0f to -1f, 1f to 0f, 0f to 1f, -1f to 0f)) {
                drawLine(
                    color, Offset(center.x + dx * r * 0.62f, center.y + dy * r * 0.62f),
                    Offset(center.x + dx * r, center.y + dy * r), strokeWidth = 2.dp.toPx(), cap = StrokeCap.Round,
                )
            }
            if (camera.follow) drawCircle(color, r * 0.3f) else drawCircle(color, r * 0.14f)
        }
    }
}

private val CONTROL = 28.dp
/** Centre-to-centre distance of the pan and locate buttons. */
private val CONTROL_STEP = 34.dp
