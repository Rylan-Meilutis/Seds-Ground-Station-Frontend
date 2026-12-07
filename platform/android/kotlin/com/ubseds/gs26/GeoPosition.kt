package com.ubseds.gs26

import kotlin.math.abs

/**
 * The app's one position rule on Android (src/geo_position.rs in Rust): a
 * latitude/longitude is a fix only when it is finite, within ±90°/±180° and
 * not (0, 0), which is what a receiver without a fix reports. Locations that
 * fail it never reach Rust, so the map never draws them.
 */
object GeoPosition {
    private const val NULL_ISLAND_EPS_DEG = 0.000_001
    const val NO_FIX_TEXT = "No fix"

    fun isValidLatLon(lat: Double, lon: Double): Boolean =
        lat.isFinite() && lon.isFinite() && lat in -90.0..90.0 && lon in -180.0..180.0 &&
            !(abs(lat) < NULL_ISLAND_EPS_DEG && abs(lon) < NULL_ISLAND_EPS_DEG)

    /** `lat, lon` with [decimals] places, or [NO_FIX_TEXT] without a valid fix. */
    fun format(lat: Double?, lon: Double?, decimals: Int = 6): String =
        if (lat != null && lon != null && isValidLatLon(lat, lon)) {
            "%.${decimals}f, %.${decimals}f".format(java.util.Locale.ROOT, lat, lon)
        } else {
            NO_FIX_TEXT
        }
}
