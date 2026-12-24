package com.ubseds.gs26.wear.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.wear.compose.foundation.lazy.ScalingLazyColumn
import androidx.wear.compose.foundation.lazy.ScalingLazyListScope
import androidx.wear.compose.foundation.lazy.rememberScalingLazyListState
import androidx.wear.compose.material.Chip
import androidx.wear.compose.material.ChipDefaults
import androidx.wear.compose.material.Text
import com.ubseds.gs26.wear.PhoneLink
import com.ubseds.gs26.wear.core.ConnectionStatus
import com.ubseds.gs26.wear.core.LinkRoute
import com.ubseds.gs26.wear.core.PageKind
import com.ubseds.gs26.wear.core.StatusTone
import com.ubseds.gs26.wear.core.WatchSetup
import com.ubseds.gs26.wear.core.WatchState
import com.ubseds.gs26.wear.core.alertRows
import com.ubseds.gs26.wear.core.isOfflineData
import com.ubseds.gs26.wear.core.lastKnownAlerts
import com.ubseds.gs26.wear.core.lastKnownAlertsTitle
import com.ubseds.gs26.wear.core.searchSectionShown

private val CardGrey = Color(0xFF1C1F22)

/** A rounded card with an optional small title, like the Apple Watch's. */
@Composable
fun Card(title: String? = null, content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.fillMaxWidth().background(CardGrey, RoundedCornerShape(14.dp)).padding(horizontal = 8.dp, vertical = 6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        if (title != null) {
            Text(title, fontSize = 11.sp, fontWeight = FontWeight.SemiBold, color = Dim, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        content()
    }
}

/**
 * The landing tab, scrolling vertically through cards: flight state,
 * T-clock and the link; alerts (only when there are any, and only the
 * flagged items: the link lines are the first card's); the highlighted
 * data and actions (no actions on the phone's offline data). The highlights are the user's (watch settings
 * `dashboard` page) or, until they arrange their own, the station's
 * defaults. Touch and hold (or "Edit dashboard") to rearrange.
 */
@Composable
fun DashboardTab(
    state: WatchState,
    status: ConnectionStatus,
    route: LinkRoute,
    now: Long,
    link: PhoneLink,
    actions: PageActions,
    visible: Boolean,
    onEdit: () -> Unit,
) {
    val listState = rememberScalingLazyListState(initialCenterItemIndex = 0)
    val search by link.search.collectAsStateWithLifecycle()
    val searchInfo = state.snapshot?.search
    val page = state.shownPages().firstOrNull { it.kind == PageKind.DASHBOARD }
    ScalingLazyColumn(state = listState, modifier = Modifier.fillMaxSize(), contentPadding = fullScreenListPadding(pageDots = true)) {
        val offline = isOfflineData(state.snapshot)
        // The phone's offline data: the banner first, above everything, with what to do about it.
        if (offline) item { OfflineDataHeader() }
        if (searchSectionShown(searchInfo?.active == true, search.pending.isNotEmpty(), search.recording(searchInfo), offline)) {
            item { SearchSection(link, searchInfo, search) }
        }
        item {
            Card {
                for (id in listOf("flight_state", "t_clock")) {
                    if (state.snapshot?.items?.containsKey(id) == true) StatusItem(state.item(id, now))
                }
                StatusText(status.phone)
                // Offline data: the header above says it and what to do; not the same line again.
                if (!offline) status.station?.let { StatusText(it) }
                status.direct?.let { StatusText(it) }
                if (route == LinkRoute.DIRECT) Text("Phone app not needed right now", fontSize = 10.sp, color = Dim)
            }
        }
        alertsCard(state)
        if (page != null && page.items.isNotEmpty()) {
            item {
                Card("Highlights") {
                    for (id in page.items) ItemRow(state.item(id, now))
                }
            }
        }
        if (page != null && page.actions.isNotEmpty()) {
            item {
                Card("Actions") {
                    ActionsGrid(page.actions, actions, active = visible)
                }
            }
        }
        if (page != null) item { EditChip("Edit dashboard", onEdit) }
    }
}

/**
 * Items the phone flags at alert or warn level. Nothing at all while there
 * are none. The link lines are the status card's (or the setup screen's),
 * never repeated here.
 */
private fun ScalingLazyListScope.alertsCard(state: WatchState) {
    val rows = alertRows(state.snapshot)
    if (rows.isEmpty()) return
    item {
        Card("Alerts") {
            for (row in rows) {
                Text(row.label, fontSize = 10.sp, color = Dim, maxLines = 1)
                Text(row.text, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = levelColor(row.level), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/**
 * The only page before the watch is synced (core [WatchSetup]): what is
 * missing, said once ("Open the GS app on your phone", "Connect the phone
 * app to a ground station", "Sign in on your phone", "Waiting for the
 * ground station"), its details, and the last data's alert-level items as
 * "Last known alerts · 18s ago" (muted, never shown as current) and a
 * Settings chip. No page dots. Touch and hold opens the
 * settings, as on the other pages.
 */
@Composable
fun SetupScreen(setup: WatchSetup, state: WatchState, status: ConnectionStatus, now: Long, onOpenSettings: () -> Unit) {
    val listState = rememberScalingLazyListState(initialCenterItemIndex = 0)
    ScalingLazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures(onLongPress = { onOpenSettings() }) },
        contentPadding = fullScreenListPadding(pageDots = false),
    ) {
        item {
            Card {
                Text(
                    setup.text,
                    fontSize = 14.sp,
                    lineHeight = 17.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = if (setup.tone == StatusTone.WAITING) Color.White else toneColor(setup.tone),
                    textAlign = TextAlign.Center,
                )
                for (line in setup.details(state.snapshot, status)) {
                    Text(
                        line.text,
                        fontSize = 11.sp,
                        lineHeight = 13.sp,
                        color = if (line.tone == StatusTone.ALERT || line.tone == StatusTone.WARN) toneColor(line.tone) else Dim,
                        textAlign = TextAlign.Center,
                    )
                }
            }
        }
        lastKnownAlertsCard(state, setup, now)
        // No Settings tab while unsynced: the way to the watch settings (e.g. direct link), like the Apple Watch.
        item {
            Chip(
                onClick = onOpenSettings,
                label = { Text("Settings", fontSize = 12.sp) },
                colors = ChipDefaults.secondaryChipColors(),
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

/**
 * The setup page's alerts: only the last data's `alert`-level items (warn
 * items dropped), muted, under "Last known alerts · 18s ago" with the live
 * age, so old values never look current. Nothing while there are none.
 */
private fun ScalingLazyListScope.lastKnownAlertsCard(state: WatchState, setup: WatchSetup, now: Long) {
    val rows = lastKnownAlerts(state.snapshot, setup)
    if (rows.isEmpty()) return
    item {
        Card(lastKnownAlertsTitle(state.elapsedMs(now))) {
            for (row in rows) {
                Text(row.label, fontSize = 10.sp, color = Dim, maxLines = 1)
                Text(row.text, fontSize = 13.sp, color = Dim, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/**
 * The Data tab: every enabled items page as a card (its rows and any
 * buttons), scrolling vertically, instead of one horizontal page each.
 * Touch and hold (or Settings › Layout › Edit cards) to rearrange the
 * cards and their rows.
 */
@Composable
fun DataTab(state: WatchState, status: ConnectionStatus, now: Long, actions: PageActions, visible: Boolean) {
    val listState = rememberScalingLazyListState(initialCenterItemIndex = 0)
    val cards = state.shownPages().filter { it.kind == PageKind.ITEMS }
    ScalingLazyColumn(state = listState, modifier = Modifier.fillMaxSize(), contentPadding = fullScreenListPadding(pageDots = true)) {
        val station = status.station
        val offline = isOfflineData(state.snapshot)
        // The banner is the first thing on the page.
        if (offline) item { OfflineDataBadge() }
        item { Text("Data", fontSize = 11.sp, color = Dim) }
        if (!offline && station != null && station.tone != StatusTone.OK) item { StatusText(station) }
        if (status.phone.tone == StatusTone.WARN || status.phone.tone == StatusTone.ALERT) item { StatusText(status.phone) }
        if (cards.isEmpty()) {
            item { Text(if (state.snapshot == null) "No data from the phone yet" else "No data cards", fontSize = 12.sp, color = Dim) }
        }
        for (page in cards) {
            item(key = "card-${page.id}") {
                Card(page.title) {
                    for (id in page.items) ItemRow(state.item(id, now))
                    if (page.actions.isNotEmpty()) ActionsGrid(page.actions, actions, active = visible)
                }
            }
        }
    }
}

/** The Dashboard's first item on the phone's offline data: the banner and what to do about it. */
@Composable
fun OfflineDataHeader() {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        OfflineDataBadge()
        Text(WatchSetup.CONNECT_STATION.text, fontSize = 11.sp, lineHeight = 13.sp, color = Dim, textAlign = TextAlign.Center)
    }
}

/** The phone's offline data: "No ground station · offline data", always shown, never dismissed. */
@Composable
fun OfflineDataBadge() {
    Text(
        ConnectionStatus.OFFLINE_DATA,
        color = Color.Black,
        fontSize = 10.sp,
        fontWeight = FontWeight.Bold,
        textAlign = TextAlign.Center,
        modifier = Modifier.background(Amber, RoundedCornerShape(6.dp)).padding(horizontal = 6.dp, vertical = 1.dp),
    )
}

@Composable
private fun EditChip(label: String, onClick: () -> Unit) {
    Chip(
        onClick = onClick,
        label = { Text(label, fontSize = 12.sp) },
        icon = { Text("✎", fontSize = 14.sp) },
        colors = ChipDefaults.secondaryChipColors(),
        modifier = Modifier.fillMaxWidth(),
    )
}

/**
 * Ambient (always-on, wrist down): the state, the T-clock and the data
 * age in grey on black, no buttons. The link stays up meanwhile.
 */
@Composable
fun AmbientScreen(state: WatchState, status: ConnectionStatus, now: Long) {
    Box(Modifier.fillMaxSize().background(Color.Black).padding(28.dp), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            for (id in listOf("flight_state", "t_clock")) {
                if (state.snapshot?.items?.containsKey(id) != true) continue
                val item = state.item(id, now)
                Text(item.label, fontSize = 11.sp, color = Dim, maxLines = 1)
                Text(item.text, fontSize = 18.sp, color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Text(status.phone.text, fontSize = 10.sp, color = Dim, textAlign = TextAlign.Center, maxLines = 2)
        }
    }
}
