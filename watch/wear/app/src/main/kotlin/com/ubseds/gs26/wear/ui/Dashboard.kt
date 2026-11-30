package com.ubseds.gs26.wear.ui

import androidx.compose.foundation.background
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
import com.ubseds.gs26.wear.core.Mode
import com.ubseds.gs26.wear.core.PageKind
import com.ubseds.gs26.wear.core.StatusTone
import com.ubseds.gs26.wear.core.WatchState
import com.ubseds.gs26.wear.core.alertRows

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
 * T-clock and the link; alerts (only when there are any); the highlighted
 * data and actions. The highlights are the user's (watch settings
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
    val page = state.pages().firstOrNull { it.kind == PageKind.DASHBOARD }
    ScalingLazyColumn(state = listState, modifier = Modifier.fillMaxSize().clearOfWatchChrome(pageDots = true)) {
        if (searchInfo?.active == true || search.pending.isNotEmpty()) item { SearchSection(link, searchInfo, search) }
        item {
            Card {
                if (state.snapshot?.mode == Mode.DEMO) Text("DEMO", fontSize = 11.sp, fontWeight = FontWeight.Bold, color = Amber)
                for (id in listOf("flight_state", "t_clock")) {
                    if (state.snapshot?.items?.containsKey(id) == true) StatusItem(state.item(id, now))
                }
                StatusText(status.phone)
                status.station?.let { StatusText(it) }
                status.direct?.let { StatusText(it) }
                if (route == LinkRoute.DIRECT) Text("Phone app not needed right now", fontSize = 10.sp, color = Dim)
                if (status.openPhoneApp && status.phone.text != ConnectionStatus.OPEN_PHONE_APP) {
                    Text(ConnectionStatus.OPEN_PHONE_APP, fontSize = 11.sp, color = Dim, textAlign = TextAlign.Center)
                }
            }
        }
        alertsCard(state, status)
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

/** Items the phone flags at alert or warn level, plus link problems. Nothing at all while there are none. */
private fun ScalingLazyListScope.alertsCard(state: WatchState, status: ConnectionStatus) {
    val rows = alertRows(state.snapshot)
    val phone = status.phone.tone == StatusTone.ALERT || status.phone.tone == StatusTone.WARN
    val station = status.station?.takeIf { it.tone == StatusTone.ALERT || it.tone == StatusTone.WARN }
    val direct = status.direct?.takeIf { it.tone == StatusTone.ALERT }
    if (rows.isEmpty() && !phone && station == null && direct == null) return
    item {
        Card("Alerts") {
            if (phone) StatusText(status.phone)
            station?.let { StatusText(it) }
            direct?.let { StatusText(it) }
            for (row in rows) {
                Text(row.label, fontSize = 10.sp, color = Dim, maxLines = 1)
                Text(row.text, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = levelColor(row.level), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/**
 * The Data tab: every enabled items page as a card (its rows and any
 * buttons), scrolling vertically, instead of one horizontal page each.
 * Touch and hold (or "Edit cards") to rearrange the cards and their rows.
 */
@Composable
fun DataTab(state: WatchState, status: ConnectionStatus, now: Long, actions: PageActions, visible: Boolean, onEdit: () -> Unit) {
    val listState = rememberScalingLazyListState(initialCenterItemIndex = 0)
    val cards = state.pages().filter { it.kind == PageKind.ITEMS }
    ScalingLazyColumn(state = listState, modifier = Modifier.fillMaxSize().clearOfWatchChrome(pageDots = true)) {
        item { Text("Data", fontSize = 11.sp, color = Dim) }
        val station = status.station
        if (state.snapshot?.mode == Mode.DEMO) item { Text("DEMO", fontSize = 11.sp, fontWeight = FontWeight.Bold, color = Amber) }
        else if (station != null && station.tone != StatusTone.OK) item { StatusText(station) }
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
        if (state.snapshot?.catalog?.pages?.isNotEmpty() == true) item { EditChip("Edit cards", onEdit) }
    }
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
