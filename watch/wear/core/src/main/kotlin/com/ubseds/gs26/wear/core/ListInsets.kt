package com.ubseds.gs26.wear.core

/**
 * Scrolling watch lists use the whole screen (docs/watch-companion.md
 * "Scrolling lists"): content scrolls behind the time and the page dots and
 * the ScalingLazyColumn's own edge scaling and fading dims it there. Only the
 * resting position is inset (content padding), by these amounts (dp), so the
 * first and last rows rest clear of the time and the dots. The Apple Watch
 * uses the same numbers (`list_insets` vectors, WatchCore `ListInsets`).
 */
object ListInsets {
    /** Apple Watch: below a root pager tab's list, above the page dots. */
    const val APPLE_BOTTOM = 14.0

    /** Wear OS: above a list, below the time text. */
    const val WEAR_TOP = 26.0

    /** Wear OS: below a pager tab's list, above the page dots. */
    const val WEAR_BOTTOM = 16.0

    /** Wear OS: below a list without page dots (settings, editors). */
    const val WEAR_BOTTOM_NO_DOTS = 10.0

    /** The bottom inset at rest of a list, with or without page dots below it. */
    fun wearBottom(pageDots: Boolean): Double = if (pageDots) WEAR_BOTTOM else WEAR_BOTTOM_NO_DOTS
}
