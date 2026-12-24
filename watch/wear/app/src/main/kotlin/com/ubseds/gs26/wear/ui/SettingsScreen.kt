package com.ubseds.gs26.wear.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.rotary.onPreRotaryScrollEvent
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.wear.compose.foundation.lazy.ScalingLazyColumn
import androidx.wear.compose.foundation.lazy.ScalingLazyListScope
import androidx.wear.compose.foundation.lazy.rememberScalingLazyListState
import androidx.wear.compose.foundation.rotary.RotaryScrollableDefaults
import androidx.wear.compose.foundation.rotary.rotaryScrollable
import androidx.wear.compose.material.Chip
import androidx.wear.compose.material.ChipDefaults
import androidx.wear.compose.material.CompactButton
import androidx.wear.compose.material.ListHeader
import androidx.wear.compose.material.Switch
import androidx.wear.compose.material.Text
import androidx.wear.compose.material.ToggleChip
import com.ubseds.gs26.wear.PhoneLink
import com.ubseds.gs26.wear.core.AccountSyncState
import com.ubseds.gs26.wear.core.DirectLinkRow
import com.ubseds.gs26.wear.core.StatusIcon
import com.ubseds.gs26.wear.core.StatusTone
import com.ubseds.gs26.wear.core.CatalogItem
import com.ubseds.gs26.wear.core.MapCredit
import com.ubseds.gs26.wear.core.MapManifest
import com.ubseds.gs26.wear.core.MapTiles
import com.ubseds.gs26.wear.core.VoiceSetting
import com.ubseds.gs26.wear.core.WatchSettings
import com.ubseds.gs26.wear.core.WatchSettings.Companion.NORTH_MAGNETIC
import com.ubseds.gs26.wear.core.WatchSettings.Companion.NORTH_TRUE
import com.ubseds.gs26.wear.core.WatchSettings.Companion.POWER_BALANCED
import com.ubseds.gs26.wear.core.WatchSettings.Companion.POWER_RECOVERY
import com.ubseds.gs26.wear.core.WatchSettings.Companion.POWER_SAVER
import com.ubseds.gs26.wear.core.WatchSettings.Companion.UNITS_IMPERIAL
import com.ubseds.gs26.wear.core.WatchSettings.Companion.UNITS_METRIC
import com.ubseds.gs26.wear.core.WatchState
import com.ubseds.gs26.wear.core.actionsSettingsRows
import com.ubseds.gs26.wear.core.isOfflineData

/**
 * Every change is applied locally at once and sent to the phone, which
 * sanitizes it and echoes the authoritative copy in the next snapshot.
 *
 * Rotary input (crown/bezel) always scrolls the list. A value control takes
 * it only after a tap selects it; tapping it again, or scrolling it out of
 * view, gives rotary input back to the list.
 */
@Composable
fun SettingsScreen(state: WatchState, link: PhoneLink, onIcon: () -> Unit, onEdit: (String) -> Unit, onDone: () -> Unit) {
    val s = state.settings
    val catalog = state.snapshot?.catalog
    val direct by link.direct.state.collectAsStateWithLifecycle()
    val edit: ((WatchSettings) -> WatchSettings) -> Unit = link::editSettings
    val itemLabels = catalog?.items?.associate { it.id to it.label }.orEmpty()
    val knownItems = itemLabels.keys
    val targets = catalog?.targets.orEmpty()
    val listState = rememberScalingLazyListState()
    val manifest by link.tiles.manifest.collectAsStateWithLifecycle()
    val tileKeys by link.tiles.keys.collectAsStateWithLifecycle()
    // Read so the "No map tiles yet · ..." line follows the tile paths.
    val stationTiles by link.stationTileOutcome.collectAsStateWithLifecycle()
    val phoneReachable by link.phoneReachable.collectAsStateWithLifecycle()
    val tileSources = remember(stationTiles, phoneReachable, direct, state) { link.tileSources(System.currentTimeMillis()) }
    // The station's credits from the map manifest; tiles fetched directly
    // (no manifest yet) still carry the imagery credit.
    val credits = (manifest ?: MapManifest().takeIf { tileKeys.isNotEmpty() })?.shownCredits.orEmpty()
    // The value control holding rotary input (null: the list scrolls).
    var selected by remember { mutableStateOf<String?>(null) }
    val listFocus = remember { FocusRequester() }
    LaunchedEffect(Unit) { val _ = runCatching { listFocus.requestFocus() } }
    // Scrolled out of view (touch scroll): release it.
    LaunchedEffect(listState) {
        snapshotFlow { listState.layoutInfo.visibleItemsInfo.map { it.key } }.collect { keys: List<Any> ->
            val held = selected
            if (held != null && keys.none { it == held }) selected = null
        }
    }
    val directRow = DirectLinkRow.of(
        pref = s.directLink,
        configured = direct.provision?.configured == true,
        phoneSignedIn = state.snapshot?.account?.signedIn == true,
    )

    // Value steps of the selectable rows, by key.
    val steppers: Map<String, (Int) -> Unit> = mapOf(
        CYCLE_INTERVAL_KEY to { step -> edit { it.withInterval(it.cycle.intervalS + step) } },
    )
    val haptics = LocalHapticFeedback.current
    var rotary by remember { mutableFloatStateOf(0f) }

    ScalingLazyColumn(
        state = listState,
        contentPadding = fullScreenListPadding(pageDots = false),
        modifier = Modifier.fillMaxSize()
            // A selected row takes rotary input before the list scrolls;
            // with none selected the event goes on to the list.
            .onPreRotaryScrollEvent { event ->
                val step = selected?.let { steppers[it] } ?: return@onPreRotaryScrollEvent false
                rotary += event.verticalScrollPixels
                val delta = when {
                    rotary > ROTARY_VALUE_STEP_PX -> 1
                    rotary < -ROTARY_VALUE_STEP_PX -> -1
                    else -> 0
                }
                if (delta != 0) {
                    rotary = 0f
                    step(delta)
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                }
                true
            }
            .rotaryScrollable(RotaryScrollableDefaults.behavior(listState), focusRequester = listFocus),
        rotaryScrollableBehavior = null,
    ) {
        // The phone's offline data: marked on every page, here too.
        if (isOfflineData(state.snapshot)) item { OfflineDataBadge() }
        item { ListHeader { Text("Watch settings") } }
        item { AppIconSettingsEntry(onIcon) }
        item {
            // Text, glyph and colour from one state (core `AccountSyncState`):
            // an account sync error is never shown as synced.
            val sync = AccountSyncState.of(state.snapshot?.account?.sync, state.syncing)
            val glyph = when (sync.icon) {
                StatusIcon.DONE -> "✓ "
                StatusIcon.PROBLEM -> "⚠ "
                StatusIcon.BUSY, StatusIcon.PHONE -> ""
            }
            Text(
                glyph + sync.line.text,
                fontSize = 11.sp,
                color = when (sync.line.tone) {
                    StatusTone.OK -> Color(0xFF66BB6A)
                    StatusTone.WARN -> Amber
                    StatusTone.ALERT -> AlertRed
                    StatusTone.WAITING -> Dim
                },
            )
        }

        // Layout: the same editors as touch-and-hold on the Dashboard and Data tabs.
        item { ListHeader { Text("Layout") } }
        for ((label, which) in listOf("Dashboard" to EDIT_DASHBOARD, "Edit cards" to EDIT_CARDS, "Tabs" to EDIT_TABS)) {
            item(key = "layout-$which") {
                Chip(
                    onClick = { onEdit(which) },
                    label = { Text(label, fontSize = 12.sp) },
                    enabled = catalog?.pages?.isNotEmpty() == true,
                    colors = ChipDefaults.secondaryChipColors(),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }

        // Actions: which actions the tab shows (no explainer paragraphs: a
        // disabled button says why when tapped). Opt-out: everything is
        // shown, also actions the station adds later. Logic: core
        // `actionsSettingsRows`.
        val actionRows = actionsSettingsRows(s, catalog?.pages.orEmpty(), state.snapshot?.pages.orEmpty())
        item { ListHeader { Text("Actions") } }
        for (row in actionRows) {
            item(key = "action-${row.cmd}") {
                ToggleChip(
                    checked = !row.hidden,
                    onCheckedChange = { shown -> edit { it.withActionHidden(row.cmd, !shown) } },
                    label = { Text(row.label, fontSize = 12.sp, maxLines = 2) },
                    secondaryLabel = row.unavailable?.let { reason -> { Text(reason, fontSize = 10.sp, maxLines = 1) } },
                    toggleControl = { Switch(checked = !row.hidden) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }

        item { ListHeader { Text("Direct link") } }
        item {
            val p = direct.provision
            Text(
                if (p != null && p.configured) {
                    "${p.address} · " + (if (p.commands.isEmpty()) "read-only" else p.commands.joinToString(", "))
                } else {
                    directRow.note.orEmpty()
                },
                fontSize = 11.sp,
                color = if (directRow.enabled) Dim else Amber,
                textAlign = TextAlign.Center,
            )
        }
        item {
            // Never shown on without credentials: off and disabled until the
            // phone is signed in; the user's choice is kept for then.
            ToggleChip(
                checked = directRow.shownOn,
                enabled = directRow.enabled,
                onCheckedChange = { edit { it.copy(directLink = !it.directLink) } },
                label = { Text("Use direct link", fontSize = 12.sp) },
                toggleControl = { Switch(checked = directRow.shownOn, enabled = directRow.enabled) },
                modifier = Modifier.fillMaxWidth(),
            )
        }

        item { ListHeader { Text("Voice") } }
        item {
            Text(
                when {
                    direct.provision?.voice == true -> "Voice chat allowed for this account"
                    direct.provision?.configured == true -> "No voice permission (or Voice off on the phone)"
                    else -> "Needs the direct link from the phone"
                },
                fontSize = 11.sp, color = Dim, textAlign = TextAlign.Center,
            )
        }
        item {
            ToggleChip(
                checked = s.voice.enabled,
                onCheckedChange = { edit { it.withVoice(it.voice.copy(enabled = !it.voice.enabled)) } },
                label = { Text("Voice", fontSize = 12.sp) },
                toggleControl = { Switch(checked = s.voice.enabled) },
                modifier = Modifier.fillMaxWidth(),
            )
        }
        item {
            Chip(
                onClick = { edit { it.withVoice(it.voice.copy(ptt = if (it.voice.toggle) VoiceSetting.PTT_HOLD else VoiceSetting.PTT_TOGGLE)) } },
                label = { Text(if (s.voice.toggle) "Push-to-talk: tap to toggle" else "Push-to-talk: hold", fontSize = 12.sp) },
                colors = ChipDefaults.secondaryChipColors(),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        item {
            Chip(
                onClick = { edit { it.withVoice(it.voice.copy(channel = if (it.voice.radio) VoiceSetting.CHANNEL_CREW else VoiceSetting.CHANNEL_CREW_RADIO)) } },
                label = { Text("Channel: ${s.voice.channelLabel}", fontSize = 12.sp) },
                colors = ChipDefaults.secondaryChipColors(),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        item {
            val routes = listOf(VoiceSetting.ROUTE_AUTO, VoiceSetting.ROUTE_SPEAKER, VoiceSetting.ROUTE_BLUETOOTH)
            val labels = mapOf(VoiceSetting.ROUTE_AUTO to "Auto", VoiceSetting.ROUTE_SPEAKER to "Watch speaker", VoiceSetting.ROUTE_BLUETOOTH to "Bluetooth headset")
            Chip(
                onClick = {
                    edit { it.withVoice(it.voice.copy(route = routes[(routes.indexOf(it.voice.route) + 1).mod(routes.size)])) }
                },
                label = { Text("Audio: ${labels[s.voice.route] ?: "Auto"}", fontSize = 12.sp) },
                colors = ChipDefaults.secondaryChipColors(),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        item {
            ToggleChip(
                checked = s.voice.haptics,
                onCheckedChange = { edit { it.withVoice(it.voice.copy(haptics = !it.voice.haptics)) } },
                label = { Text("Talk haptics", fontSize = 12.sp) },
                toggleControl = { Switch(checked = s.voice.haptics) },
                modifier = Modifier.fillMaxWidth(),
            )
        }
        item {
            ToggleChip(
                checked = s.voice.talkerHaptics,
                onCheckedChange = { edit { it.withVoice(it.voice.copy(talkerHaptics = !it.voice.talkerHaptics)) } },
                label = { Text("Tap when others talk", fontSize = 12.sp) },
                toggleControl = { Switch(checked = s.voice.talkerHaptics) },
                modifier = Modifier.fillMaxWidth(),
            )
        }

        // The auto-cycling screen is opt-in; its options show only while it is on.
        item { ListHeader { Text("Auto-cycle") } }
        item(key = "cycle-page") {
            ToggleChip(
                checked = s.cycleOn,
                onCheckedChange = { on -> edit { it.withPageEnabled(WatchSettings.CYCLE_PAGE_ID, on) } },
                label = { Text("Auto-cycling screen", fontSize = 12.sp) },
                secondaryLabel = { Text(if (s.cycleOn) "One item at a time" else "Off · Data cards scroll", fontSize = 10.sp) },
                toggleControl = { Switch(checked = s.cycleOn) },
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (s.cycleOn) cycleOptions(s, catalog?.items.orEmpty(), itemLabels, knownItems, selected, { selected = it }, edit)

        item { ListHeader { Text("Compass") } }
        item {
            ChoiceChip("North", if (s.magneticNorth) "Magnetic" else "True") {
                edit { it.withNorth(if (it.magneticNorth) NORTH_TRUE else NORTH_MAGNETIC) }
            }
        }
        item {
            ToggleChip(
                checked = s.map.enabled,
                onCheckedChange = { edit { it.withMapEnabled(!it.map.enabled) } },
                label = { Text("Map background", fontSize = 12.sp) },
                toggleControl = { Switch(checked = s.map.enabled) },
                modifier = Modifier.fillMaxWidth(),
            )
        }
        item {
            // The tile cache (core `tileStatusText`): none yet (and which tile
            // paths are missing), how many of the phone's set arrived, or how
            // many and the area they cover.
            Text(
                MapTiles.tileStatusText(
                    s.map.enabled, manifest, tileKeys,
                    tileSources,
                ),
                fontSize = 10.sp, color = Dim, textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp),
            )
        }
        for (t in targets) {
            orderedToggle(
                key = "target-${t.id}",
                label = t.label,
                checked = t.id in s.compass.targets,
                onToggle = { edit { it.toggleTarget(t.id) { k -> targets.any { x -> x.id == k } } } },
                onMove = null,
            )
        }

        item { ListHeader { Text("General") } }
        item {
            ChoiceChip("Units", if (s.metric) "Metric" else "Imperial") {
                edit { it.withUnits(if (it.metric) UNITS_IMPERIAL else UNITS_METRIC) }
            }
        }
        item {
            val label = when (s.power) {
                POWER_SAVER -> "Power saver"
                POWER_RECOVERY -> "Recovery (fast)"
                else -> "Balanced"
            }
            ChoiceChip("Power", label) {
                edit {
                    it.withPower(
                        when (it.power) {
                            POWER_SAVER -> POWER_BALANCED
                            POWER_BALANCED -> POWER_RECOVERY
                            else -> POWER_SAVER
                        },
                    )
                }
            }
        }
        if (credits.isNotEmpty()) {
            item { ListHeader { Text("Credits") } }
            item {
                Text(
                    if (manifest?.credits.isNullOrEmpty()) "Map imagery on the compass" else "Supplied by the ground station",
                    fontSize = 10.sp, color = Dim, textAlign = TextAlign.Center,
                )
            }
            for ((i, c) in credits.withIndex()) {
                item(key = "credit-$i") { CreditRow(c) }
            }
        }
        item {
            Chip(
                onClick = onDone,
                label = { Text("Done") },
                colors = ChipDefaults.primaryChipColors(),
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

/** One station credit, laid out like the phone's About page: name, text, licence, link. */
@Composable
private fun CreditRow(c: MapCredit) {
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(c.name.uppercase(), fontSize = 9.sp, color = Dim, letterSpacing = 0.5.sp, textAlign = TextAlign.Center)
        Text(c.text, fontSize = 11.sp, lineHeight = 14.sp, textAlign = TextAlign.Center)
        c.license?.takeIf { it.isNotBlank() }?.let { Text(it, fontSize = 10.sp, color = Dim, textAlign = TextAlign.Center) }
        c.link?.let { Text(it, fontSize = 9.sp, lineHeight = 12.sp, color = Dim, textAlign = TextAlign.Center) }
    }
}

/** A toggle row; with [onMove], small up/down buttons for reordering. */
private fun ScalingLazyListScope.orderedToggle(
    key: String,
    label: String,
    checked: Boolean,
    onToggle: () -> Unit,
    onMove: ((up: Boolean) -> Unit)?,
) {
    item(key = key) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            if (onMove != null) CompactButton(onClick = { onMove(true) }) { Text("▲", fontSize = 10.sp) }
            ToggleChip(
                checked = checked,
                onCheckedChange = { onToggle() },
                label = { Text(label, fontSize = 12.sp, maxLines = 2) },
                toggleControl = { Switch(checked = checked) },
                modifier = Modifier.weight(1f),
            )
            if (onMove != null) CompactButton(onClick = { onMove(false) }) { Text("▼", fontSize = 10.sp) }
        }
    }
}

@Composable
private fun ChoiceChip(title: String, value: String, onClick: () -> Unit) {
    Chip(
        onClick = onClick,
        label = { Text(title) },
        secondaryLabel = { Text(value) },
        colors = ChipDefaults.secondaryChipColors(),
        modifier = Modifier.fillMaxWidth(),
    )
}

/** The auto-cycle options: the interval (a crown stepper) and the items, selected first in order. */
private fun ScalingLazyListScope.cycleOptions(
    s: WatchSettings,
    catalogItems: List<CatalogItem>,
    itemLabels: Map<String, String>,
    knownItems: Set<String>,
    selected: String?,
    onSelect: (String?) -> Unit,
    edit: ((WatchSettings) -> WatchSettings) -> Unit,
) {
    item(key = CYCLE_INTERVAL_KEY) {
        CrownStepper(
            title = "Cycle every",
            value = "${s.cycle.intervalS} s",
            selected = selected == CYCLE_INTERVAL_KEY,
            onSelect = { onSelect(if (it) CYCLE_INTERVAL_KEY else null) },
            onStep = { step -> edit { it.withInterval(it.cycle.intervalS + step) } },
        )
    }
    for (id in s.cycle.items) {
        orderedToggle(
            key = "cycle-$id",
            label = itemLabels[id] ?: id,
            checked = true,
            onToggle = { edit { it.toggleCycleItem(id) { k -> k in knownItems } } },
            onMove = { up -> edit { it.moveCycleItem(id, up) } },
        )
    }
    for (ci in catalogItems.filter { it.id !in s.cycle.items }) {
        orderedToggle(
            key = "cycle-${ci.id}",
            label = ci.label,
            checked = false,
            onToggle = { edit { it.toggleCycleItem(ci.id) { k -> k in knownItems } } },
            onMove = null,
        )
    }
}

private const val CYCLE_INTERVAL_KEY = "cycle-interval"

/**
 * A value that rotary input changes only while selected: tap to select (it
 * highlights, with − and + for touch; the list hands it rotary input), tap
 * again to release. Unselected, rotary input scrolls the list as usual.
 */
@Composable
private fun CrownStepper(
    title: String,
    value: String,
    selected: Boolean,
    onSelect: (Boolean) -> Unit,
    onStep: (Int) -> Unit,
) {
    Column(
        Modifier.fillMaxWidth(),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Chip(
            onClick = { onSelect(!selected) },
            label = { Text(title, fontSize = 12.sp) },
            secondaryLabel = { Text(if (selected) "$value · turn the crown" else value, fontSize = 11.sp) },
            colors = if (selected) ChipDefaults.primaryChipColors() else ChipDefaults.secondaryChipColors(),
            modifier = Modifier.fillMaxWidth(),
        )
        if (selected) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceEvenly,
            ) {
                CompactButton(onClick = { onStep(-1) }) { Text("−") }
                CompactButton(onClick = { onSelect(false) }) { Text("Done", fontSize = 10.sp) }
                CompactButton(onClick = { onStep(1) }) { Text("+") }
            }
        }
    }
}

/** Rotary pixels per value step (about one crown/bezel detent). */
private const val ROTARY_VALUE_STEP_PX = 40f
