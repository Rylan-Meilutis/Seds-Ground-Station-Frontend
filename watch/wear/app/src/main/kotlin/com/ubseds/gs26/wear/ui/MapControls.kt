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

/** A drag that starts this close to the left or right edge changes tab instead of panning the map. */
val PAGER_EDGE = 26.dp

/** Keeps the compass map's camera across page changes. */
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
 * Map gestures: one finger pans (after the touch slop; the map moves with
 * the finger), two fingers turn the map with them and pinch to zoom
 * ([onTwist] gets degrees clockwise and zoom levels). A touch that starts
 * within [edgePx] of the left or right edge is left to the pager.
 */
suspend fun PointerInputScope.mapGestures(
    edgePx: Float,
    onPan: (Offset) -> Unit,
    onTwist: (deg: Double, levels: Double) -> Unit,
) {
    awaitEachGesture {
        val down = awaitFirstDown()
        if (down.position.x < edgePx || down.position.x > size.width - edgePx) return@awaitEachGesture
        var moving = false
        var travel = Offset.Zero
        while (true) {
            val event = awaitPointerEvent()
            val pressed = event.changes.filter { it.pressed }
            if (pressed.isEmpty()) break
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
            } else {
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
 * The map's two buttons, at 9 and 3 o'clock where no text sits: the
 * orientation button (a needle pointing to north on screen; tap: north-up
 * ↔ heading-up, free → north-up; drag around the face to turn the map by
 * hand, it turns with the finger; without a heading it stays north-up with
 * a faint ring) and the locate button (filled while
 * following the watch; tap to re-centre and follow, or to refit the zoom).
 */
@Composable
fun BoxScope.MapControls(
    camera: MapCamera,
    rotationDeg: Double,
    /** Heading-up is in effect (core `MapCamera.headingUp`). */
    headingUp: Boolean,
    /** A heading to turn by right now; without one heading-up is unavailable. */
    headingAvailable: Boolean,
    onOrientation: () -> Unit,
    onTurn: (Double) -> Unit,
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
            .semantics {
                role = Role.Button
                contentDescription = orientationLabel
                onClick { tap(); true }
            }
            .pointerInput(Unit) {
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
    Box(
        Modifier.align(Alignment.CenterEnd).padding(end = 5.dp).size(CONTROL)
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

private val CONTROL = 30.dp
