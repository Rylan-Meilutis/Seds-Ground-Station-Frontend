package com.ubseds.gs26.wear.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.wear.compose.foundation.lazy.ScalingLazyColumn
import androidx.wear.compose.foundation.lazy.ScalingLazyListScope
import androidx.wear.compose.foundation.lazy.rememberScalingLazyListState
import androidx.wear.compose.material.Chip
import androidx.wear.compose.material.ChipDefaults
import androidx.wear.compose.material.CompactButton
import androidx.wear.compose.material.ListHeader
import androidx.wear.compose.material.Switch
import androidx.wear.compose.material.Text
import androidx.wear.compose.material.ToggleChip
import com.ubseds.gs26.wear.PhoneLink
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

/**
 * Every change is applied locally at once and sent to the phone, which
 * sanitizes it and echoes the authoritative copy in the next snapshot.
 */
@Composable
fun SettingsScreen(state: WatchState, link: PhoneLink, onEdit: (String) -> Unit, onDone: () -> Unit) {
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
    // The station's credits from the map manifest; tiles fetched directly
    // (no manifest yet) still carry the imagery credit.
    val credits = (manifest ?: MapManifest().takeIf { tileKeys.isNotEmpty() })?.shownCredits.orEmpty()

    ScalingLazyColumn(state = listState, modifier = Modifier.fillMaxSize()) {
        item { ListHeader { Text("Watch settings") } }
        item {
            Text(
                if (state.syncing) "Syncing with phone…" else "Synced",
                fontSize = 11.sp,
                color = if (state.syncing) Amber else Dim,
            )
        }

        // Layout: the same editors as touch-and-hold on the Dashboard and Data tabs.
        item { ListHeader { Text("Layout") } }
        for ((label, which) in listOf("Dashboard" to EDIT_DASHBOARD, "Data cards" to EDIT_CARDS, "Tabs" to EDIT_TABS)) {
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

        item { ListHeader { Text("Direct link") } }
        item {
            val p = direct.provision
            Text(
                if (p != null && p.configured) {
                    "${p.address} · " + (if (p.commands.isEmpty()) "read-only" else p.commands.joinToString(", "))
                } else {
                    "Not set up. Sign in on the phone app."
                },
                fontSize = 11.sp,
                color = Dim,
                textAlign = TextAlign.Center,
            )
        }
        item {
            ToggleChip(
                checked = s.directLink,
                onCheckedChange = { edit { it.copy(directLink = !it.directLink) } },
                label = { Text("Use direct link", fontSize = 12.sp) },
                toggleControl = { Switch(checked = s.directLink) },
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

        item { ListHeader { Text("Cycle") } }
        item {
            Stepper(
                label = "Every ${s.cycle.intervalS} s",
                onMinus = { edit { it.withInterval(it.cycle.intervalS - 1) } },
                onPlus = { edit { it.withInterval(it.cycle.intervalS + 1) } },
            )
        }
        // Selected items first, in cycle order; then the rest of the catalog.
        for (id in s.cycle.items) {
            orderedToggle(
                key = "cycle-$id",
                label = itemLabels[id] ?: id,
                checked = true,
                onToggle = { edit { it.toggleCycleItem(id) { k -> k in knownItems } } },
                onMove = { up -> edit { it.moveCycleItem(id, up) } },
            )
        }
        for (ci in catalog?.items.orEmpty().filter { it.id !in s.cycle.items }) {
            orderedToggle(
                key = "cycle-${ci.id}",
                label = ci.label,
                checked = false,
                onToggle = { edit { it.toggleCycleItem(ci.id) { k -> k in knownItems } } },
                onMove = null,
            )
        }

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
            // The tile cache (core `tileStatusText`): none yet, how many of the
            // phone's set arrived, or how many and the area they cover.
            Text(
                MapTiles.tileStatusText(s.map.enabled, manifest, tileKeys),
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

@Composable
private fun Stepper(label: String, onMinus: () -> Unit, onPlus: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        CompactButton(onClick = onMinus) { Text("−") }
        Text(label, textAlign = TextAlign.Center, modifier = Modifier.weight(1f))
        CompactButton(onClick = onPlus) { Text("+") }
    }
}
