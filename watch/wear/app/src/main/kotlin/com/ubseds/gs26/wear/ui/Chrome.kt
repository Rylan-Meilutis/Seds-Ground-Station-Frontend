package com.ubseds.gs26.wear.ui

import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import com.ubseds.gs26.wear.core.ScrollFade

/** Height of the time text at the top of the screen. */
val TimeTextInset = 26.dp

/** Height kept free above the tab pager's page dots. */
val PageDotsInset = 16.dp

/**
 * Keeps a scrolling list clear of the system chrome: nothing scrolls behind
 * the time at the top or (with [pageDots]) the page dots at the bottom; the
 * list is clipped to the space between them and fades out at the bottom
 * ([scrollFade]).
 */
fun Modifier.clearOfWatchChrome(pageDots: Boolean): Modifier =
    padding(top = TimeTextInset, bottom = if (pageDots) PageDotsInset else 0.dp).clipToBounds().scrollFade()

/**
 * The bottom edge of every scrolling watch list (core [ScrollFade],
 * docs/watch-companion.md "Scrolling lists"), as on the Apple Watch: the
 * last 12 dp fade the content out, so the row at the clip edge is never cut
 * through its text. The ScalingLazyColumn's own edge scaling only dims that
 * row to half, which still showed it cut at the clip.
 */
fun Modifier.scrollFade(): Modifier =
    graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
        .drawWithContent {
            drawContent()
            val stop = ScrollFade.opaqueUntil(size.height.toDp().value.toDouble()).toFloat()
            drawRect(
                Brush.verticalGradient(0f to Color.Black, stop to Color.Black, 1f to Color.Transparent),
                blendMode = BlendMode.DstIn,
            )
        }
