package com.ubseds.gs26.wear

import android.content.Context
import androidx.concurrent.futures.CallbackToFutureAdapter
import androidx.wear.protolayout.ActionBuilders
import androidx.wear.protolayout.ColorBuilders.argb
import androidx.wear.protolayout.DimensionBuilders.dp
import androidx.wear.protolayout.DimensionBuilders.expand
import androidx.wear.protolayout.DimensionBuilders.sp
import androidx.wear.protolayout.LayoutElementBuilders
import androidx.wear.protolayout.ModifiersBuilders
import androidx.wear.protolayout.ResourceBuilders
import androidx.wear.protolayout.TimelineBuilders
import androidx.wear.protolayout.TypeBuilders
import androidx.wear.protolayout.expression.DynamicBuilders.DynamicInstant
import androidx.wear.protolayout.expression.DynamicBuilders.DynamicInt32
import androidx.wear.protolayout.expression.DynamicBuilders.DynamicString
import androidx.wear.tiles.RequestBuilders
import androidx.wear.tiles.TileBuilders
import androidx.wear.tiles.TileService
import com.google.common.util.concurrent.ListenableFuture
import com.ubseds.gs26.wear.core.ConnectionStatus
import com.ubseds.gs26.wear.core.Format
import com.ubseds.gs26.wear.core.Level
import com.ubseds.gs26.wear.core.WatchState
import com.ubseds.gs26.wear.core.WatchSetup
import com.ubseds.gs26.wear.core.isOfflineData
import java.time.Instant

/**
 * Wear OS tile with the flight state and the T-clock, the watch's
 * counterpart of the phone's Live Activity / Live Update. A running clock
 * ticks on the tile by itself (a ProtoLayout dynamic time expression from
 * its T-0), so the tile needs an update only when the state or the clock
 * kind changes ([PhoneLink] asks for one); otherwise it refreshes every
 * minute for the data age. Tapping opens the app. Data: the phone's last
 * snapshot, as the app shows it; nothing station-specific is built in.
 */
class StatusTileService : TileService() {
    override fun onTileRequest(requestParams: RequestBuilders.TileRequest): ListenableFuture<TileBuilders.Tile> =
        CallbackToFutureAdapter.getFuture { completer ->
            val link = PhoneLink.get(this)
            val state = link.state.value
            val reachable = link.phoneReachable.value
            completer.set(
                TileBuilders.Tile.Builder()
                    .setResourcesVersion(RESOURCES_VERSION)
                    .setFreshnessIntervalMillis(FRESHNESS_MS)
                    .setTileTimeline(TimelineBuilders.Timeline.fromLayoutElement(layout(state, reachable, System.currentTimeMillis())))
                    .build(),
            )
            "status tile"
        }

    override fun onTileResourcesRequest(requestParams: RequestBuilders.ResourcesRequest): ListenableFuture<ResourceBuilders.Resources> =
        CallbackToFutureAdapter.getFuture { completer ->
            completer.set(ResourceBuilders.Resources.Builder().setVersion(RESOURCES_VERSION).build())
            "status tile resources"
        }

    private fun layout(state: WatchState, reachable: Boolean, now: Long): LayoutElementBuilders.LayoutElement {
        val open = ActionBuilders.LaunchAction.Builder()
            .setAndroidActivity(
                ActionBuilders.AndroidActivity.Builder()
                    .setPackageName(packageName)
                    .setClassName(MainActivity::class.java.name)
                    .build(),
            )
            .build()
        val column = LayoutElementBuilders.Column.Builder()
            .setWidth(expand())
            .setHorizontalAlignment(LayoutElementBuilders.HORIZONTAL_ALIGN_CENTER)
        val snap = state.snapshot
        // Not set up (core WatchSetup, the app's one page): that message only,
        // once. The data age line below says when the data is old.
        val setup = WatchSetup.of(snap, ageMs = 0, phoneReachable = reachable)
        // (No snapshot always has a setup state; the null check is for the compiler.)
        if (snap == null || setup != null) {
            column.addContent(text((setup ?: WatchSetup.OPEN_PHONE_APP).text, 13f, GREY))
            return centered(column.build(), open)
        }
        if (isOfflineData(snap)) column.addContent(text(ConnectionStatus.OFFLINE_DATA, 10f, AMBER))
        val flight = snap.items["flight_state"]
        column.addContent(text(flight?.label?.ifBlank { null } ?: "State", 11f, GREY))
        column.addContent(
            text(flight?.text ?: "--", 18f, if (flight?.level == Level.ALERT) RED else if (flight?.level == Level.WARN) AMBER else WHITE),
        )
        column.addContent(LayoutElementBuilders.Spacer.Builder().setHeight(dp(6f)).build())
        val clockItem = snap.items["t_clock"]
        val clock = clockItem?.clock
        val elapsed = state.elapsedMs(now)
        column.addContent(text(clockItem?.label?.ifBlank { null } ?: "T-clock", 11f, GREY))
        column.addContent(
            when (clock?.kind) {
                "tminus" -> tclock(true, state.receivedAtMs + clock.ms, Format.clock(clock, clockItem.text, elapsed))
                "tplus" -> tclock(false, state.receivedAtMs - clock.ms, Format.clock(clock, clockItem.text, elapsed))
                // Idle: the countdown length ("T- 00:10"), dashes without one.
                else -> text(Format.clock(clock, clockItem?.text ?: Format.TCLOCK_UNKNOWN, elapsed), 20f, WHITE)
            },
        )
        column.addContent(LayoutElementBuilders.Spacer.Builder().setHeight(dp(6f)).build())
        column.addContent(text("data ${Format.age(elapsed)} old", 10f, GREY))
        return centered(column.build(), open)
    }

    /** "T- 01:23" counting to [t0Ms] (before T-0) or from it, ticking on the tile. */
    private fun tclock(beforeT0: Boolean, t0Ms: Long, fallback: String): LayoutElementBuilders.LayoutElement {
        val now = DynamicInstant.platformTimeWithSecondsPrecision()
        val t0 = DynamicInstant.withSecondsPrecision(Instant.ofEpochMilli(t0Ms))
        val duration = if (beforeT0) now.durationUntil(t0) else t0.durationUntil(now)
        val two = DynamicInt32.IntFormatter.Builder().setMinIntegerDigits(2).build()
        val longClock = kotlin.math.abs(System.currentTimeMillis() - t0Ms) >= 3_600_000L
        var value = DynamicString.constant(if (beforeT0) "T- " else "T+ ")
        value = if (longClock) {
            value.concat(duration.toIntHours().format()).concat(DynamicString.constant(":"))
                .concat(duration.minutesPart.format(two))
        } else {
            value.concat(duration.toIntMinutes().format(two))
        }
        value = value.concat(DynamicString.constant(":")).concat(duration.secondsPart.format(two))
        return LayoutElementBuilders.Text.Builder()
            .setText(TypeBuilders.StringProp.Builder(fallback).setDynamicValue(value).build())
            .setLayoutConstraintsForDynamicText(TypeBuilders.StringLayoutConstraint.Builder("T- 000:00:00").build())
            .setFontStyle(LayoutElementBuilders.FontStyle.Builder().setSize(sp(22f)).setColor(argb(WHITE)).build())
            .build()
    }

    private fun centered(content: LayoutElementBuilders.LayoutElement, open: ActionBuilders.Action) = LayoutElementBuilders.Box.Builder()
        .setWidth(expand()).setHeight(expand())
        .setModifiers(
            ModifiersBuilders.Modifiers.Builder()
                .setClickable(ModifiersBuilders.Clickable.Builder().setId("open").setOnClick(open).build())
                .setSemantics(ModifiersBuilders.Semantics.Builder().setContentDescription("Open GS").build())
                .build(),
        )
        .setVerticalAlignment(LayoutElementBuilders.VERTICAL_ALIGN_CENTER)
        .addContent(content)
        .build()

    private fun text(value: String, size: Float, color: Int) = LayoutElementBuilders.Text.Builder()
        .setText(value)
        .setMaxLines(2)
        .setFontStyle(LayoutElementBuilders.FontStyle.Builder().setSize(sp(size)).setColor(argb(color)).build())
        .build()

    companion object {
        private const val RESOURCES_VERSION = "1"
        private const val FRESHNESS_MS = 60_000L
        private const val WHITE = 0xFFFFFFFF.toInt()
        private const val GREY = 0xFFBDBDBD.toInt()
        private const val AMBER = 0xFFFFB300.toInt()
        private const val RED = 0xFFFF5252.toInt()

        /** The state or the clock kind changed: redraw the tile (the system rate-limits this). */
        fun requestUpdate(context: Context) {
            val _ = runCatching { getUpdater(context).requestUpdate(StatusTileService::class.java) }
        }
    }
}
