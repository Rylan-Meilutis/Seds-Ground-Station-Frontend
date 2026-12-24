package com.ubseds.gs26.wear.ui

import android.location.Location
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.currentStateAsState
import androidx.wear.compose.foundation.lazy.ScalingLazyColumn
import androidx.wear.compose.foundation.lazy.rememberScalingLazyListState
import androidx.wear.compose.material.Chip
import androidx.wear.compose.material.ChipDefaults
import androidx.wear.compose.material.MaterialTheme
import androidx.wear.compose.material.Scaffold
import androidx.wear.compose.material.Text
import androidx.wear.compose.material.TimeText
import com.ubseds.gs26.wear.MainActivity
import com.ubseds.gs26.wear.PhoneLink
import com.ubseds.gs26.wear.SearchTrackService
import com.ubseds.gs26.wear.WatchLocationEffect
import com.ubseds.gs26.wear.hasLocationPermission
import com.ubseds.gs26.wear.core.SearchInfo
import com.ubseds.gs26.wear.core.SearchRecorder
import com.ubseds.gs26.wear.core.ConnectionStatus
import com.ubseds.gs26.wear.core.Direct
import com.ubseds.gs26.wear.core.DirectInfo
import com.ubseds.gs26.wear.core.LinkRoute
import com.ubseds.gs26.wear.core.ItemDisplay
import com.ubseds.gs26.wear.core.Page
import com.ubseds.gs26.wear.core.PageKind
import com.ubseds.gs26.wear.core.StatusLine
import com.ubseds.gs26.wear.core.StatusTone
import com.ubseds.gs26.wear.core.Resume
import com.ubseds.gs26.wear.core.WatchSetup
import com.ubseds.gs26.wear.core.WatchState
import com.ubseds.gs26.wear.core.alertRows
import com.ubseds.gs26.wear.core.isOfflineData
import kotlinx.coroutines.delay

val Amber = Color(0xFFFFB300)
val AlertRed = Color(0xFFFF5252)
val Dim = Color(0xFF9E9E9E)

@Composable
fun WatchApp(link: PhoneLink, ambient: Boolean = false) {
    val state by link.state.collectAsStateWithLifecycle()
    val phoneReachable by link.phoneReachable.collectAsStateWithLifecycle()
    // One shared tick drives T-clocks, ages and link-loss detection.
    val now by produceState(System.currentTimeMillis()) {
        while (true) {
            value = System.currentTimeMillis()
            delay(1_000L - value % 1_000L)
        }
    }
    val direct by link.direct.state.collectAsStateWithLifecycle()
    val actionsUnlocked by link.direct.actionsUnlocked.collectAsStateWithLifecycle()
    var showSettings by rememberSaveable { mutableStateOf(false) }
    var showAppIcon by rememberSaveable { mutableStateOf(false) }
    // Layout editor on screen: "dashboard", "cards" or "tabs".
    var editor by rememberSaveable { mutableStateOf<String?>(null) }
    val watchFix = remember { mutableStateOf<Location?>(null) }
    // Recovery search: location runs while this watch shares its track.
    val search by link.search.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val searchRecording = search.recording(state.snapshot?.search)
    val searchPermitted = hasLocationPermission(context)
    WatchLocationEffect(
        active = searchRecording,
        recovery = true,
        permitted = searchPermitted,
        holder = watchFix,
    )
    // Keep recording with the wrist down or another app in front: a location
    // foreground service, started from here (the app in front) only while
    // this watch records; it also stops itself when recording ends.
    LaunchedEffect(searchRecording, searchPermitted) {
        if (searchRecording && searchPermitted) {
            SearchTrackService.start(context)
        } else if (!searchRecording) {
            SearchTrackService.stop(context)
        }
    }
    LaunchedEffect(link) {
        while (true) {
            link.searchTick(watchFix.value)
            delay(2_000L)
        }
    }
    // Phone while its data is fresh, else the station itself (core Direct).
    val route = Direct.chooseRoute(
        phoneMode = state.snapshot?.mode,
        phoneAgeMs = state.snapshot?.let { state.elapsedMs(now) },
        directAgeMs = direct.snapshot?.let { (now - direct.receivedAtMs).coerceAtLeast(0) },
        freshMs = Direct.phoneFreshMs(state.settings.power),
    )
    val view = state.viewing(route, direct.snapshot, direct.receivedAtMs, direct.provision?.address.orEmpty())
    // Just back on screen: "Updating · last data … ago" instead of an alert
    // while the first live snapshot or poll is on its way (core Resume).
    val resumedAt by link.resumedAtMs.collectAsStateWithLifecycle()
    val status = Resume.status(
        ConnectionStatus.of(
            view.snapshot, view.elapsedMs(now), phoneReachable, route,
            DirectInfo(direct.configured, direct.polling, direct.error),
        ),
        resumedAtMs = resumedAt,
        nowMs = now,
        hasSnapshot = view.snapshot != null,
        canAnswer = phoneReachable || direct.configured,
        ageMs = view.elapsedMs(now),
    )
    // Not synced yet (core WatchSetup): one page saying what is missing,
    // no other tab. The pager comes back on the Dashboard once synced.
    val setup = WatchSetup.of(
        view.snapshot,
        view.elapsedMs(now),
        phoneReachable,
        resuming = Resume.active(resumedAt, now, view.snapshot != null, phoneReachable || direct.configured),
    )
    val actions = PageActions(view, now, direct, link, actionsUnlocked)
    // The tile / notification asks for the voice page (and to join).
    val openPage by MainActivity.openPage.collectAsStateWithLifecycle()
    var joinRequest by remember { mutableIntStateOf(0) }
    var voiceOverlay by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(openPage) {
        if (openPage == "voice") {
            joinRequest++
            editor = null
            showSettings = false
            showAppIcon = false
            // Without a voice page in the layout, show it on its own.
            voiceOverlay = view.pages().none { it.kind == PageKind.VOICE }
            if (voiceOverlay) MainActivity.openPage.value = null
        }
    }

    MaterialTheme {
        Scaffold(timeText = { if (!ambient && !showAppIcon) TimeText() }) {
            val open = editor
            when {
                ambient -> AmbientScreen(view, status, now)
                open != null && state.snapshot != null -> LayoutEditor(open, state, link, onClose = { editor = null })
                voiceOverlay -> {
                    BackHandler { voiceOverlay = false }
                    VoicePage(link, visible = true, joinRequest = joinRequest)
                }
                showAppIcon -> {
                    BackHandler { showAppIcon = false }
                    AppIconScreen(onDone = { showAppIcon = false })
                }
                showSettings && state.snapshot == null -> {
                    BackHandler { showSettings = false }
                    OfflineWatchSettings(onIcon = { showAppIcon = true }, onDone = { showSettings = false })
                }
                showSettings -> {
                    BackHandler { showSettings = false }
                    SettingsScreen(state, link, onIcon = { showAppIcon = true }, onEdit = { editor = it }, onDone = { showSettings = false })
                }
                setup != null -> SetupScreen(setup, view, status, now, onOpenSettings = { showSettings = true })
                else -> MainPager(
                    view, status, route, now, link, watchFix, actions, joinRequest,
                    onOpenSettings = { showSettings = true },
                    onEdit = { if (state.snapshot != null) editor = it },
                )
            }
        }
    }
}

/**
 * A few horizontal tabs, each scrolling or paging vertically, like the
 * Apple Watch: Dashboard first (the landing tab: state, T-clock, link,
 * alerts and the highlighted data and actions), Data (every items page as
 * a card), then the other pages chosen in the watch settings in their order
 * (Actions, Cycle, Recovery, Voice), Settings last. Touch and hold the
 * Dashboard or Data tab to rearrange it; elsewhere it opens the settings.
 * Only once synced: before that [SetupScreen] is the one page.
 */
@Composable
private fun MainPager(
    state: WatchState,
    status: ConnectionStatus,
    route: LinkRoute,
    now: Long,
    link: PhoneLink,
    watchFix: MutableState<Location?>,
    actions: PageActions,
    joinRequest: Int,
    onOpenSettings: () -> Unit,
    onEdit: (String) -> Unit,
) {
    val tabs = state.tabPages()
    val count = FIXED_TABS + tabs.size + 1 // final tab opens settings
    val pager = rememberPagerState { count }
    val resumed by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    val current: Page? = tabs.getOrNull(pager.currentPage - FIXED_TABS)
    val currentName = when (pager.currentPage) {
        DASHBOARD_TAB -> "dashboard"
        DATA_TAB -> "data"
        count - 1 -> "settings"
        else -> current?.id
    }

    val openPage by MainActivity.openPage.collectAsStateWithLifecycle()
    LaunchedEffect(openPage, tabs.map { it.id }) {
        val target = openPage ?: return@LaunchedEffect
        val index = tabs.indexOfFirst { it.id == target || (target == "voice" && it.kind == PageKind.VOICE) }
        if (index >= 0) pager.scrollToPage(FIXED_TABS + index)
        MainActivity.openPage.value = null
    }
    // A tab that disappeared (turned off) falls back to the dashboard, never to Settings.
    LaunchedEffect(count) { if (pager.currentPage >= count - 1 && count > FIXED_TABS + 1) pager.scrollToPage(DASHBOARD_TAB) }

    LaunchedEffect(currentName) {
        link.currentPage = currentName
        link.sendActivity(foreground = true)
    }

    Box(Modifier.fillMaxSize()) {
        HorizontalPager(state = pager, modifier = Modifier.fillMaxSize()) { index ->
            val page = tabs.getOrNull(index - FIXED_TABS)
            val visible = index == pager.currentPage && resumed.isAtLeast(Lifecycle.State.RESUMED)
            val longPress: () -> Unit = when (index) {
                DASHBOARD_TAB -> ({ onEdit(EDIT_DASHBOARD) })
                DATA_TAB -> ({ onEdit(EDIT_CARDS) })
                else -> onOpenSettings
            }
            if (page != null && page.kind == PageKind.COMPASS) {
                // The map runs edge to edge, under the banners and the buttons.
                CompassPage(
                    state = state,
                    now = now,
                    visible = visible,
                    watchFix = watchFix,
                    link = link,
                    onLongPress = onOpenSettings,
                    banners = bannerLines(state, status),
                    footer = {
                        if (page.actions.isNotEmpty()) {
                            ActionsGrid(page.actions, actions, active = visible, modifier = Modifier.padding(start = 24.dp, end = 24.dp, bottom = 14.dp))
                        }
                    },
                    hasFooter = page.actions.isNotEmpty(),
                )
                return@HorizontalPager
            }
            Column(
                Modifier.fillMaxSize().pointerInput(index) { detectTapGestures(onLongPress = { longPress() }) },
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                // The Actions tab has no banners: its six buttons fill the
                // screen and each says when the link or the station stops it.
                if (page != null && page.kind != PageKind.ACTIONS) Banners(bannerLines(state, status))
                // The Settings tab: the offline-data banner too (every page shows it).
                else if (page == null && index > DATA_TAB && isOfflineData(state.snapshot)) Banners(listOf(ConnectionStatus.OFFLINE_DATA to Amber))
                Box(Modifier.fillMaxWidth().weight(1f)) {
                    when {
                        index == DASHBOARD_TAB -> DashboardTab(state, status, route, now, link, actions, visible, onEdit = { onEdit(EDIT_DASHBOARD) })
                        index == DATA_TAB -> DataTab(state, status, now, actions, visible)
                        page == null -> SettingsEntry(onOpenSettings)
                        page.kind == PageKind.ACTIONS -> ActionsTab(page, actions, visible)
                        page.kind == PageKind.CYCLE -> CyclePage(state, now, visible, onLongPress = onOpenSettings)
                        page.kind == PageKind.VOICE -> VoicePage(link, visible, joinRequest)
                        else -> Message("Update the watch app")
                    }
                }
                // Opt-in buttons of a page with a tab of its own stay pinned below it.
                if (page != null && page.kind != PageKind.ACTIONS && page.actions.isNotEmpty()) {
                    ActionsGrid(page.actions, actions, active = visible, modifier = Modifier.padding(start = 24.dp, end = 24.dp, bottom = 14.dp))
                }
            }
        }
        PageDots(count, pager.currentPage, Modifier.align(Alignment.BottomCenter).padding(bottom = 6.dp))
    }
}

/** Dashboard and Data come before the configured tabs. */
private const val DASHBOARD_TAB = 0
private const val DATA_TAB = 1
private const val FIXED_TABS = 2
const val EDIT_DASHBOARD = "dashboard"
const val EDIT_CARDS = "cards"
const val EDIT_TABS = "tabs"

fun toneColor(tone: StatusTone): Color = when (tone) {
    StatusTone.OK -> Color(0xFF66BB6A)
    StatusTone.WAITING -> Dim
    StatusTone.WARN -> Amber
    StatusTone.ALERT -> AlertRed
}

/** Offline-data / station / phone-link banner texts and colours for the configured pages. */
fun bannerLines(state: WatchState, status: ConnectionStatus): List<Pair<String, Color>> = buildList {
    val station = status.station
    if (isOfflineData(state.snapshot)) add(ConnectionStatus.OFFLINE_DATA to Amber)
    else if (station != null && station.tone != StatusTone.OK) add(station.text to toneColor(station.tone))
    if (status.phone.tone == StatusTone.WARN || status.phone.tone == StatusTone.ALERT) {
        add(status.phone.text to toneColor(status.phone.tone))
    }
    status.direct?.takeIf { it.tone == StatusTone.ALERT }?.let { add(it.text to toneColor(it.tone)) }
}

/** The [bannerLines] under the time. */
@Composable
fun Banners(lines: List<Pair<String, Color>>) {
    if (lines.isEmpty()) return
    Column(
        Modifier.fillMaxWidth().padding(top = 26.dp, start = 28.dp, end = 28.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        for ((text, color) in lines) {
            Text(
                text,
                color = Color.Black,
                fontSize = 10.sp,
                fontWeight = FontWeight.Bold,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(bottom = 2.dp).background(color, RoundedCornerShape(6.dp))
                    .padding(horizontal = 6.dp, vertical = 1.dp),
            )
        }
    }
}

/** Recovery search on the watch: the explicit opt-in, a clear indicator while sharing, stop. */
@Composable
fun SearchSection(link: PhoneLink, info: SearchInfo?, search: SearchRecorder) {
    var confirm by remember { mutableStateOf(false) }
    val context = LocalContext.current
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        val percent = info?.percent?.let { " · %.0f%% covered".format(it) }.orEmpty()
        Text("Recovery search$percent", fontSize = 12.sp, color = Dim)
        when {
            search.recording(info) -> {
                Text("● SHARING TRACK", fontSize = 12.sp, fontWeight = FontWeight.Bold, color = AlertRed)
                Text("Keeps recording in the background until you stop or the search ends.", fontSize = 10.sp, color = Dim, textAlign = TextAlign.Center)
                Chip(onClick = { link.shareSearch(false) }, label = { Text("Stop sharing") }, colors = ChipDefaults.secondaryChipColors())
            }
            search.wantsToShare -> {
                Text("Waiting for the station to accept…", fontSize = 10.sp, color = Dim)
                Chip(onClick = { link.shareSearch(false) }, label = { Text("Cancel") }, colors = ChipDefaults.secondaryChipColors())
            }
            confirm -> {
                Text(
                    "While the search is on, this watch sends its position to the station through your phone. Everyone signed in sees it on the search map. Stop any time.",
                    fontSize = 10.sp,
                    textAlign = TextAlign.Center,
                )
                Chip(onClick = { confirm = false; link.shareSearch(true) }, label = { Text("Share track") })
            }
            info?.active == true -> Chip(onClick = { confirm = true }, label = { Text("Share watch track…") }, colors = ChipDefaults.secondaryChipColors())
        }
        if (search.wantsToShare && !hasLocationPermission(context)) {
            Text("Allow location (open the compass page once).", fontSize = 10.sp, color = Amber, textAlign = TextAlign.Center)
        }
        if (search.pending.isNotEmpty()) Text("${search.pending.size} fixes waiting for the phone", fontSize = 10.sp, color = Dim)
    }
}

@Composable
fun StatusItem(item: ItemDisplay) {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(item.label, fontSize = 11.sp, color = Dim, maxLines = 1)
        Text(
            item.text,
            fontSize = 16.sp,
            fontWeight = FontWeight.SemiBold,
            color = levelColor(item.level),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun StatusText(line: StatusLine) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Spacer(Modifier.size(6.dp).background(toneColor(line.tone), CircleShape))
        Spacer(Modifier.width(6.dp))
        Text(line.text, fontSize = 12.sp, maxLines = 3, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun SettingsEntry(onOpen: () -> Unit) {
    Column(
        Modifier.fillMaxSize().padding(horizontal = 24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Chip(
            onClick = onOpen,
            label = { Text("Settings") },
            colors = ChipDefaults.secondaryChipColors(),
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

@Composable
fun Message(text: String) {
    Box(Modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
        Text(text, textAlign = TextAlign.Center, style = MaterialTheme.typography.body2)
    }
}

@Composable
fun PageDots(count: Int, selected: Int, modifier: Modifier = Modifier) {
    if (count <= 1) return
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        repeat(count) { i ->
            Spacer(
                Modifier.size(if (i == selected) 6.dp else 4.dp)
                    .background(if (i == selected) Color.White else Dim, CircleShape),
            )
        }
    }
}
