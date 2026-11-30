package com.ubseds.gs26.wear.ui

import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.unit.dp

/** Height of the time text at the top of the screen. */
val TimeTextInset = 26.dp

/** Height kept free above the tab pager's page dots. */
val PageDotsInset = 16.dp

/**
 * Keeps a scrolling list clear of the system chrome: nothing scrolls behind
 * the time at the top or (with [pageDots]) the page dots at the bottom; the
 * list is clipped to the space between them.
 */
fun Modifier.clearOfWatchChrome(pageDots: Boolean): Modifier =
    padding(top = TimeTextInset, bottom = if (pageDots) PageDotsInset else 0.dp).clipToBounds()
