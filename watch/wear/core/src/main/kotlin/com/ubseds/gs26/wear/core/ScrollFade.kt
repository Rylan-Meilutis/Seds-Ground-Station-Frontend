package com.ubseds.gs26.wear.core

/**
 * The bottom edge of every scrolling watch list (docs/watch-companion.md
 * "Scrolling lists"): the last [FADE_HEIGHT] dp above the page dots (or the
 * screen edge) fade the content out instead of cutting the last visible row
 * through its text. One rule for every list, the same numbers as the Apple
 * Watch (`scroll_fade` vectors, WatchCore `ScrollFade`).
 */
object ScrollFade {
    /** Height of the fade at the bottom of a list (dp / points). */
    const val FADE_HEIGHT = 12.0

    /** The fade of a list [height] high: never more than half of it. */
    fun fade(height: Double): Double = if (!height.isFinite() || height <= 0) 0.0 else minOf(FADE_HEIGHT, height / 2)

    /** Where the opaque part of the mask ends, as a fraction of [height] (the gradient stop); 1 for an empty list. */
    fun opaqueUntil(height: Double): Double =
        if (!height.isFinite() || height <= 0) 1.0 else (height - fade(height)) / height

    /** Opacity of the content [y] below the top of a list [height] high: 1 above the fade, linearly to 0 at the bottom. */
    fun opacity(y: Double, height: Double): Double {
        val fade = fade(height)
        if (fade <= 0) return 1.0
        if (y <= height - fade) return 1.0
        return maxOf(0.0, (height - y) / fade)
    }
}
