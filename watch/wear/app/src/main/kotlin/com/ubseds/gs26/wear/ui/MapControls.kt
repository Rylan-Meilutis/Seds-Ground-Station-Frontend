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
import com.ubseds.gs26.wear.core.MapDrag
import com.ubseds.gs26.wear.core.MapGeometry
import com.ubseds.gs26.wear.core.MapOrientation
import com.ubseds.gs26.wear.core.OrientationButton
import com.ubseds.gs26.wear.core.ScreenOffset
import com.ubseds.gs26.wear.core.TwoFingerStep
import com.ubseds.gs26.wear.core.TwoFingers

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
 * Map gestures, as in a maps app (core [MapDrag], [TwoFingers]). One finger
 * pans: past the touch slop the map moves with it (and stops following);
 * the move is consumed first, so the pager never sees it. A drag starting
 * within [MapDrag.PAGE_EDGE] dp of the left or right edge is left alone and
 * the pager takes it, following the finger: the page changes once. Two
 * fingers zoom and turn about their midpoint ([onTwoFingers] gets each step
 * in px from the view centre, the middle of this element). With [panEnabled]
 * false (TalkBack, whose swipes page) one finger never moves the map.
 */
suspend fun PointerInputScope.mapGestures(
    panEnabled: () -> Boolean,
    onPan: (Offset) -> Unit,
    onTwoFingers: (TwoFingerStep) -> Unit,
) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        val middle = Offset(size.width / 2f, size.height / 2f)
        fun fromMiddle(p: Offset) = (p - middle).screen()
        // Where the finger went down decides: pan, or a page swipe from the edge.
        val edge = MapDrag.kind(down.position.x / density.toDouble(), size.width / density.toDouble()) != MapDrag.PAN
        val pan = panEnabled() && !edge
        var panning = false
        var travel = Offset.Zero
        var two: TwoFingers? = null
        while (true) {
            val event = awaitPointerEvent()
            val pressed = event.changes.filter { it.pressed }
            if (pressed.isEmpty()) break
            if (pressed.size >= 2) {
                // The pager already took the swipe: leave the rest to it.
                if (two == null && !panning && travel.getDistance() > viewConfiguration.touchSlop && !pan) break
                val a = pressed[0]
                val b = pressed[1]
                val gesture = two ?: TwoFingers(fromMiddle(a.position), fromMiddle(b.position), density.toDouble())
                    .also { two = it }
                gesture.move(fromMiddle(a.position), fromMiddle(b.position))?.let(onTwoFingers)
                event.changes.forEach { it.consume() }
            } else {
                val c = pressed[0]
                val delta = c.positionChange()
                if (two != null) {
                    // The finger left after two goes on panning.
                    if (panEnabled()) onPan(delta)
                    c.consume()
                } else if (panning) {
                    onPan(delta)
                    c.consume()
                } else {
                    travel += delta
                    if (pan && travel.getDistance() > viewConfiguration.touchSlop) {
                        panning = true
                        onPan(travel)
                        c.consume()
                    }
                }
            }
        }
    }
}

private val ControlBack = Color(0xC0000000)
private val NorthRed = Color(0xFFFF5252)
private val ControlBlue = Color(0xFF4FC3F7)

/**
 * The map's two buttons, both on the right and stacked about the watch dot
 * where no text sits (core `CompassLayout.make`), clear of the time and the
 * page dots: above, the orientation button (a needle pointing to north on
 * screen; tap: north-up ↔ heading-up, free → north-up, which keeps
 * following; drag it around the face to turn the map by hand, it turns with
 * the finger and stops following; without a heading it is dimmed and struck
 * through, and a tap says "No compass · drag to turn" on the map for a
 * moment); below, the locate button (filled while following the watch; tap
 * to re-centre and follow, or to refit the zoom).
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
    val look = camera.orientationButton(headingAvailable)
    val orientationLabel = look.label
    var origin by remember { mutableStateOf(Offset.Zero) }
    val turn by rememberUpdatedState(onTurn)
    val tap by rememberUpdatedState(onOrientation)
    // A drag around the face turns the map, a tap switches orientation.
    val turning = Modifier.pointerInput(Unit) {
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
    Box(
        Modifier.align(Alignment.CenterEnd).padding(end = 7.dp).offset(y = -HALF_STEP).size(CONTROL)
            .onGloballyPositioned { origin = it.boundsInRoot().topLeft }
            .background(ControlBack, CircleShape)
            // A faint ring while heading-up is unavailable (no heading).
            .border(
                if (heading) 2.dp else 1.dp,
                if (heading) ControlBlue else Color.White.copy(alpha = if (look == OrientationButton.NO_COMPASS) 0.25f else 0.5f),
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
                val alpha = if (look == OrientationButton.NO_COMPASS) 0.45f else 1f
                drawPath(north, NorthRed.copy(alpha = alpha))
                drawPath(south, Color.White.copy(alpha = alpha))
            }
            if (look == OrientationButton.NO_COMPASS) {
                // Struck through: no compass to turn heading-up with.
                drawLine(
                    Color.White.copy(alpha = 0.7f), Offset(0f, size.height), Offset(size.width, 0f),
                    strokeWidth = 1.5.dp.toPx(), cap = StrokeCap.Round,
                )
            }
        }
    }
    Box(
        Modifier.align(Alignment.CenterEnd).padding(end = 7.dp).offset(y = HALF_STEP).size(CONTROL)
            .background(ControlBack, CircleShape)
            .border(if (camera.follow) 2.dp else 1.dp, if (camera.follow) ControlBlue else Color.White.copy(alpha = 0.5f), CircleShape)
            // A plain click: a drag from here pans the map (or, from the edge, changes page).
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

/** Half the centre-to-centre distance of the two buttons (core `CompassControls.step` 34). */
private val HALF_STEP = 17.dp
