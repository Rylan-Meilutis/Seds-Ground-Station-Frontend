package com.ubseds.gs26.wear.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import com.ubseds.gs26.wear.TileCache
import com.ubseds.gs26.wear.core.Compass
import com.ubseds.gs26.wear.core.LatLon
import com.ubseds.gs26.wear.core.MapGeometry
import com.ubseds.gs26.wear.core.MapGrid
import com.ubseds.gs26.wear.core.MapTiles
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.roundToInt
import kotlin.math.sin

/** A target drawn on the map. */
data class MapMarker(
    val id: String,
    val pos: LatLon,
    val selected: Boolean,
    val stale: Boolean,
    /** The station's predicted position (no signal): a dashed pink ring. */
    val predicted: Boolean = false,
    /**
     * A landing target (core `Compass.isLandingTarget`): a lavender point with
     * a dark outline, the landing area's colours on the phone's map.
     */
    val landing: Boolean = false,
    /**
     * The rocket's heading (true degrees, the target's `heading_deg`): an
     * arrow along it, turned with the map (core `Compass.markerArrowDeg`).
     */
    val headingDeg: Double? = null,
)

/**
 * What the map draws: centre, zoom, rotation (map degrees clockwise from
 * north-up), the watch position and, for the direction cue, the true bearing
 * to the selected target and the watch's true heading (null without one).
 * [userFromPhone]: the dot is the phone's relayed location (drawn grey).
 */
data class MapView(
    val center: LatLon,
    val zoom: Double,
    val rotationDeg: Double,
    val user: LatLon?,
    val bearingTrueDeg: Double? = null,
    val headingTrueDeg: Double? = null,
    val userFromPhone: Boolean = false,
)

/**
 * The stations' icons, as the phone map's badges: the ground station a laptop, the RRLS a
 * backpack (Material Icons `Laptop` and `Backpack`, Apache 2.0, 24 x 24; the Apple Watch draws the
 * SF Symbols `laptopcomputer` and `backpack.fill`).
 */
internal val StationIconPaths = mapOf(
    "ground_station" to "M20,18c1.1,0 1.99,-0.9 1.99,-2L22,6c0,-1.1 -0.9,-2 -2,-2H4c-1.1,0 -2,0.9 -2,2v10c0,1.1 " +
        "0.9,2 2,2H0v2h24v-2h-4zM4,6h16v10H4V6z",
    "rrls" to "M20,8v12c0,1.1 -0.9,2 -2,2H6c-1.1,0 -2,-0.9 -2,-2V8c0,-1.86 1.28,-3.41 3,-3.86V2h3v2h4V2h3v2.14" +
        "C18.72,4.59 20,6.14 20,8zM6,12v2h10v2h2v-4H6z",
)
private val StationIcons = StationIconPaths.mapValues { PathParser().parsePathString(it.value).toPath() }

private val MarkerColors = mapOf(
    "rocket" to Color(0xFFFF7043),
    "ground_station" to Color(0xFF66BB6A),
    "rrls" to Color(0xFF42A5F5),
)

/**
 * Station map tiles under the compass (docs/watch-companion.md "Map
 * background"), edge to edge: the cached tiles for [view] (an ancestor tile
 * cut to size where a level is missing), lightly dimmed with darker bands at
 * the top and the bottom under the text, the targets, and on the watch dot
 * the direction cue (core `Compass.mapCue`): a wedge for the way the watch
 * faces and an arrow toward the selected target. Where no cached tile
 * covers the view (none cached, or far from the cached area) the watch dot,
 * the targets and the arrow still draw, on a dark grid (core `MapGrid`). The imagery credit
 * is in the settings (the station's credits), not on the map. [onVisible]
 * gets the keys of the view's tiles at the drawn zoom (to fetch missing ones
 * directly).
 */
@Composable
fun MapLayer(
    cache: TileCache,
    cachedKeys: Set<String>,
    view: MapView,
    markers: List<MapMarker>,
    onVisible: suspend (List<String>) -> Unit,
) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val density = LocalDensity.current
        val w = with(density) { maxWidth.toPx() }.toDouble()
        val h = with(density) { maxHeight.toPx() }.toDouble()
        // Nothing until the layout knows the screen (no partial first frame).
        if (w < 1.0 || h < 1.0) return@BoxWithConstraints
        val visible = MapTiles.visibleTiles(view.center.lat, view.center.lon, view.zoom, w, h)
        val keys = visible.tiles.map { it.tile.key }
        LaunchedEffect(keys) { onVisible(keys) }
        // Each tile: its own image, or the nearest cached ancestor cut to size.
        val sources = visible.tiles.mapNotNull { p ->
            if (p.tile.key in cachedKeys) {
                cache.bitmap(p.tile.key)?.let { Triple(p, it, null) }
            } else {
                MapTiles.ancestor(p.tile, { it in cachedKeys })?.let { crop ->
                    cache.bitmap(crop.key)?.let { Triple(p, it, crop) }
                }
            }
        }
        val grid = MapGrid.of(view.center.lat, view.center.lon, view.zoom, true, MapGrid.MIN_CELL_PX * density.density)
        Canvas(Modifier.fillMaxSize()) {
            val c = center
            // The plain base (core MapGrid): where no tile is cached the map is never empty, the
            // dot, the targets and the paths draw on a dark grid that pans, zooms and turns with it.
            drawRect(PlainBackground)
            if (grid != null) rotate(view.rotationDeg.toFloat(), c) { drawGrid(grid, c) }
            rotate(view.rotationDeg.toFloat(), c) {
                val size = ceil(visible.tilePx).toInt() + 1
                for ((p, image, crop) in sources) {
                    val dst = IntOffset((c.x + p.left).roundToInt(), (c.y + p.top).roundToInt())
                    if (crop == null) {
                        drawImage(image, dstOffset = dst, dstSize = IntSize(size, size))
                    } else {
                        drawCrop(image, crop.x, crop.y, crop.size, dst, size)
                    }
                }
            }
            // Light dim overall, darker under the text plates and the time.
            drawRect(Color.Black.copy(alpha = 0.15f))
            drawRect(
                Brush.verticalGradient(
                    0f to Color.Black.copy(alpha = 0.55f), 0.3f to Color.Transparent,
                    0.62f to Color.Transparent, 1f to Color.Black.copy(alpha = 0.6f),
                ),
            )
            val toScreen = { pos: LatLon ->
                val p = MapGeometry.screenOffset(pos.lat, pos.lon, view.center.lat, view.center.lon, view.zoom, view.rotationDeg)
                Offset((c.x + p.x).toFloat(), (c.y + p.y).toFloat())
            }
            val user = view.user?.let(toScreen)
            val chosen = markers.firstOrNull { it.selected }
            for (m in markers.sortedBy { it.selected }) {
                if (m.selected && user != null) directionCue(user, toScreen(m.pos), view, m)
                drawMarker(m, toScreen(m.pos), view.rotationDeg)
            }
            if (user != null) {
                if (chosen == null) directionCue(user, null, view, null)
                drawCircle(Color.White, 6.dp.toPx(), user)
                drawCircle(if (view.userFromPhone) PhoneGrey else UserBlue, 4.dp.toPx(), user)
            }
        }
    }
}

/** The plain base under the tiles: the phone map's dark background and grid colours. */
private val PlainBackground = Color(0xFF111827)
private val PlainGrid = Color(0xFF334155)

/** Grid lines a cell apart across the whole (turned) face, through the grid's phase. */
private fun DrawScope.drawGrid(grid: MapGrid, c: Offset) {
    val reach = hypot(size.width.toDouble(), size.height.toDouble()) / 2 + grid.cellPx
    val stroke = 1.dp.toPx()
    var x = grid.phaseX - ceil((reach + grid.phaseX) / grid.cellPx) * grid.cellPx
    while (x <= reach) {
        drawLine(PlainGrid, Offset((c.x + x).toFloat(), (c.y - reach).toFloat()), Offset((c.x + x).toFloat(), (c.y + reach).toFloat()), stroke)
        x += grid.cellPx
    }
    var y = grid.phaseY - ceil((reach + grid.phaseY) / grid.cellPx) * grid.cellPx
    while (y <= reach) {
        drawLine(PlainGrid, Offset((c.x - reach).toFloat(), (c.y + y).toFloat()), Offset((c.x + reach).toFloat(), (c.y + y).toFloat()), stroke)
        y += grid.cellPx
    }
}

private val UserBlue = Color(0xFF4FC3F7)
/** The dot while it shows the phone's location (the watch has no fix). */
private val PhoneGrey = Color(0xFF9E9E9E)

/** The landing area's colours (the phone's map: `#d8b4fe` over `#0f172a`). */
internal val Landing = Color(0xFFD8B4FE)
private val LandingCasing = Color(0xFF0F172A)

private fun DrawScope.drawMarker(m: MapMarker, at: Offset, mapRotationDeg: Double) {
    if (m.landing) {
        // Lavender over a dark outline: one of the two stands out on any imagery.
        val radius = (if (m.selected) 6f else 4.5f).dp.toPx()
        drawCircle(LandingCasing, radius + 2.dp.toPx(), at)
        drawCircle(if (m.stale) Landing.copy(alpha = 0.6f) else Landing, radius, at)
        if (m.selected) drawCircle(Color.White, radius, at, style = Stroke(1.5.dp.toPx()))
        return
    }
    if (m.predicted) {
        // Hollow dashed ring: an estimate, not a fix.
        val ring = (if (m.selected) 7 else 5).dp.toPx()
        drawCircle(Color.Black.copy(alpha = 0.6f), ring, at, style = Stroke(3.dp.toPx()))
        drawCircle(
            Predicted, ring, at,
            style = Stroke(2.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(5f, 4f))),
        )
        return
    }
    val color = (MarkerColors[m.id] ?: Color.White).let { if (m.stale) it.copy(alpha = 0.5f) else it }
    StationIcons[m.id]?.let { icon ->
        // A station: its icon on its colour, fitted inside the disc.
        val disc = (if (m.selected) 10f else 8.5f).dp.toPx()
        drawCircle(Color.Black, disc + 1.5.dp.toPx(), at)
        drawCircle(color, disc, at)
        if (m.selected) drawCircle(Color.White, disc, at, style = Stroke(1.5.dp.toPx()))
        val side = disc * 1.3f
        translate(at.x - side / 2, at.y - side / 2) {
            scale(side / 24f, side / 24f, pivot = Offset.Zero) { drawPath(icon, Color.White) }
        }
        return
    }
    Compass.markerArrowDeg(m.headingDeg, mapRotationDeg)?.let { arrowDeg ->
        // A heading: an arrow along it (the phone map's rocket glyph points the same way).
        val len = (if (m.selected) 9f else 7.5f).dp.toPx()
        val arrow = Path().apply {
            moveTo(at.x, at.y - len)
            lineTo(at.x + len * 0.62f, at.y + len * 0.7f)
            lineTo(at.x, at.y + len * 0.32f)
            lineTo(at.x - len * 0.62f, at.y + len * 0.7f)
            close()
        }
        rotate(arrowDeg.toFloat(), at) {
            drawPath(arrow, Color.Black, style = Stroke(3.dp.toPx(), join = StrokeJoin.Round))
            drawPath(arrow, color)
            if (m.selected) drawPath(arrow, Color.White, style = Stroke(1.5.dp.toPx(), join = StrokeJoin.Round))
        }
        return
    }
    val radius = (if (m.selected) 6 else 4).dp.toPx()
    drawCircle(Color.Black, radius + 1.5.dp.toPx(), at)
    drawCircle(color, radius, at)
    if (m.selected) drawCircle(Color.White, radius, at, style = Stroke(1.5.dp.toPx()))
}

/**
 * The wedge (the way the watch faces, only with a heading, at its
 * `Compass.mapCue` angle) and the arrow from the watch dot toward [target]
 * (the selected marker on screen) along the line between them on screen,
 * so both stay right however the map is turned or panned.
 */
private fun DrawScope.directionCue(user: Offset, target: Offset?, view: MapView, marker: MapMarker?) {
    val cue = Compass.mapCue(view.bearingTrueDeg, view.headingTrueDeg, view.rotationDeg)
    val face = size.minDimension.toDouble()
    cue.facingDeg?.let { deg ->
        val reach = (face * 0.2).toFloat()
        val wedge = Path().apply {
            moveTo(user.x, user.y)
            arcTo(
                Rect(user, reach), (deg - 90.0 - WEDGE_HALF_DEG).toFloat(), (2 * WEDGE_HALF_DEG).toFloat(),
                forceMoveTo = false,
            )
            close()
        }
        drawPath(wedge, Brush.radialGradient(listOf(UserBlue.copy(alpha = 0.9f), UserBlue.copy(alpha = 0.15f)), user, reach))
    }
    if (cue.arrowDeg == null || target == null || marker == null) return
    val deg = MapGeometry.screenAngleDeg((target.x - user.x).toDouble(), (target.y - user.y).toDouble())
    val targetPx = hypot((target.x - user.x).toDouble(), (target.y - user.y).toDouble())
    val length = Compass.cueLengthPx(targetPx, face).toFloat()
    val a = Math.toRadians(deg)
    val ux = sin(a).toFloat()
    val uy = -cos(a).toFloat()
    val head = 10.dp.toPx()
    val start = Offset(user.x + ux * 8.dp.toPx(), user.y + uy * 8.dp.toPx())
    val tip = Offset(user.x + ux * length, user.y + uy * length)
    val neck = Offset(tip.x - ux * head, tip.y - uy * head)
    val half = 6.dp.toPx()
    val arrowHead = Path().apply {
        moveTo(tip.x, tip.y)
        lineTo(neck.x - uy * half, neck.y + ux * half)
        lineTo(neck.x + uy * half, neck.y - ux * half)
        close()
    }
    val color = when {
        marker.landing -> Landing
        marker.predicted -> Predicted
        marker.stale -> Color.White.copy(alpha = 0.6f)
        else -> Color.White
    }
    val shaft = 3.5.dp.toPx()
    val outline = Color.Black.copy(alpha = 0.6f)
    val dash = if (marker.predicted) PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 4.dp.toPx())) else null
    if (length > head + 8.dp.toPx()) {
        drawLine(outline, start, neck, strokeWidth = shaft + 3.dp.toPx(), cap = StrokeCap.Round)
        drawLine(color, start, neck, strokeWidth = shaft, cap = StrokeCap.Round, pathEffect = dash)
    }
    drawPath(arrowHead, outline, style = Stroke(3.dp.toPx(), join = StrokeJoin.Round))
    drawPath(arrowHead, color)
}

private const val WEDGE_HALF_DEG = 28.0

private fun DrawScope.drawCrop(image: ImageBitmap, fx: Double, fy: Double, fsize: Double, dst: IntOffset, size: Int) {
    val src = IntOffset((fx * image.width).toInt(), (fy * image.height).toInt())
    val srcSize = IntSize(
        (fsize * image.width).toInt().coerceAtLeast(1),
        (fsize * image.height).toInt().coerceAtLeast(1),
    )
    drawImage(image, srcOffset = src, srcSize = srcSize, dstOffset = dst, dstSize = IntSize(size, size))
}
