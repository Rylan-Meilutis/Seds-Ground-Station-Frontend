package com.ubseds.gs26.wear.core

import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.pow

/**
 * The plain background's grid where no cached tile covers the map
 * (docs/watch-companion.md "Map background", `map_grid` vectors; WatchCore
 * `MapGrid` is the same): a line every [stepM] metres, [cellPx] apart on
 * screen, the first ones at ([phaseX], [phaseY]) px from the view centre in
 * the unturned map (lines at phase + k * cellPx), labelled [label] ("200 m",
 * "500 ft") for the scale under the map.
 */
data class MapGrid(val stepM: Double, val cellPx: Double, val phaseX: Double, val phaseY: Double, val label: String) {
    companion object {
        /** A grid cell at least this wide (px): a few across the watch face. */
        const val MIN_CELL_PX = 40.0
        private const val FT = 0.3048
        private const val MI = 1609.344
        private val METRIC = listOf(
            10.0 to "10 m", 20.0 to "20 m", 50.0 to "50 m", 100.0 to "100 m", 200.0 to "200 m", 500.0 to "500 m",
            1000.0 to "1 km", 2000.0 to "2 km", 5000.0 to "5 km", 10_000.0 to "10 km", 20_000.0 to "20 km",
            50_000.0 to "50 km", 100_000.0 to "100 km",
        )
        private val IMPERIAL = listOf(
            25 * FT to "25 ft", 50 * FT to "50 ft", 100 * FT to "100 ft", 200 * FT to "200 ft", 500 * FT to "500 ft",
            1000 * FT to "1000 ft", 0.5 * MI to "0.5 mi", MI to "1 mi", 2 * MI to "2 mi", 5 * MI to "5 mi",
            10 * MI to "10 mi", 20 * MI to "20 mi", 50 * MI to "50 mi",
        )

        /** The grid for a view, null without a usable one. */
        fun of(centerLat: Double, centerLon: Double, zoom: Double, metric: Boolean, minCellPx: Double = MIN_CELL_PX): MapGrid? {
            if (!centerLat.isFinite() || !centerLon.isFinite() || !zoom.isFinite()) return null
            val scale = MapTiles.TILE_PX * 2.0.pow(zoom)
            val mpp = MapTiles.MERCATOR_CIRCUMFERENCE_M * cos(Math.toRadians(centerLat)) / scale
            if (!(mpp > 0)) return null
            val steps = if (metric) METRIC else IMPERIAL
            val (stepM, label) = steps.firstOrNull { it.first / mpp >= minCellPx } ?: steps.last()
            val cell = stepM / mpp
            val (u, v) = MapTiles.tileXY(centerLat, centerLon, 0)
            fun phase(world: Double): Double = -(world - floor(world / cell) * cell)
            return MapGrid(stepM, cell, phase(u * scale), phase(v * scale), label)
        }
    }
}
