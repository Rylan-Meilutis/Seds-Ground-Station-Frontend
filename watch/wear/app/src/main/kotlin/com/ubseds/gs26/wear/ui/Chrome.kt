package com.ubseds.gs26.wear.ui

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.ui.unit.dp
import com.ubseds.gs26.wear.core.ListInsets

/** Height of the time text at the top of the screen. */
val TimeTextInset = ListInsets.WEAR_TOP.dp

/** Height kept free above the tab pager's page dots, at rest. */
val PageDotsInset = ListInsets.WEAR_BOTTOM.dp

/**
 * Every scrolling watch list uses the whole screen (docs/watch-companion.md
 * "Scrolling lists"), as on the Apple Watch: the ScalingLazyColumn fills its
 * page, its content scrolls up behind the time and down behind the page
 * dots, and its own edge scaling and fading dims what passes under them so
 * the time and the dots stay readable. Only the resting position is inset
 * (this content padding, core [ListInsets]), so the first and last rows
 * rest clear of the time and (with [pageDots]) the page dots. No clip, no
 * mask.
 */
fun fullScreenListPadding(pageDots: Boolean): PaddingValues = PaddingValues(
    start = 10.dp,
    end = 10.dp,
    top = TimeTextInset,
    bottom = ListInsets.wearBottom(pageDots).dp,
)
