package com.ubseds.gs26.wear.ui

import android.content.SharedPreferences
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.graphics.drawable.toBitmap
import androidx.wear.compose.foundation.lazy.ScalingLazyColumn
import androidx.wear.compose.foundation.lazy.rememberScalingLazyListState
import androidx.wear.compose.material.Chip
import androidx.wear.compose.material.ChipDefaults
import androidx.wear.compose.material.ListHeader
import androidx.wear.compose.material.RadioButton
import androidx.wear.compose.material.Text
import androidx.wear.compose.material.ToggleChip
import androidx.wear.compose.material.TimeText
import androidx.wear.compose.material.scrollAway
import com.ubseds.gs26.icons.LauncherCatalog
import com.ubseds.gs26.icons.LauncherIcons
import com.ubseds.gs26.wear.WatchAppIcons

private data class IconChoice(val id: String, val label: String, val drawable: Int? = null)
@Composable
fun AppIconSettingsEntry(onOpen: () -> Unit) {
    Chip(onClick = onOpen, label = { Text("App icon") },
        colors = ChipDefaults.secondaryChipColors(), modifier = Modifier.fillMaxWidth())
}

/** Local settings remain reachable on an unpaired watch. */
@Composable
fun OfflineWatchSettings(onIcon: () -> Unit, onDone: () -> Unit) {
    ScalingLazyColumn(
        contentPadding = fullScreenListPadding(pageDots = false),
        modifier = Modifier.fillMaxSize(),
    ) {
        item { ListHeader { Text("Watch settings") } }
        item { AppIconSettingsEntry(onIcon) }
        item { DoneChip(onDone) }
    }
}

@Composable
fun AppIconScreen(onDone: () -> Unit) {
    val context = LocalContext.current
    val choices = remember(context) {
        listOf(IconChoice(WatchAppIcons.FOLLOW, "Follow phone")) +
            LauncherCatalog.IDS.mapIndexed { index, id ->
                IconChoice(id, LauncherCatalog.LABELS[index], LauncherIcons.artwork(context, id).takeIf { it != 0 })
            }
    }
    var state by remember(context) { mutableStateOf(WatchAppIcons.read(context)) }
    var error by remember { mutableStateOf<String?>(null) }
    DisposableEffect(context) {
        val preferences = WatchAppIcons.prefs(context)
        val listener = SharedPreferences.OnSharedPreferenceChangeListener { _, _ ->
            // Preference notifications can arrive before the package manager finishes changing aliases.
            android.os.Handler(context.mainLooper).post { state = WatchAppIcons.read(context) }
        }
        preferences.registerOnSharedPreferenceChangeListener(listener)
        onDispose { preferences.unregisterOnSharedPreferenceChangeListener(listener) }
    }
    val listState = rememberScalingLazyListState()
    Box(Modifier.fillMaxSize()) {
        ScalingLazyColumn(
            state = listState,
            contentPadding = fullScreenListPadding(pageDots = false),
            modifier = Modifier.fillMaxSize().selectableGroup(),
        ) {
            item { ListHeader { Text("App icon") } }
            item {
                Text(text = error ?: when {
                    state.active == null -> "The watch could not read its launcher icon."
                    state.mode == WatchAppIcons.FOLLOW && state.phone == null -> "Waiting for a phone icon."
                    else -> "Current: " + (choices.find { it.id == state.active }?.label ?: state.active)
                }, modifier = Modifier.padding(horizontal = 12.dp), textAlign = TextAlign.Center)
            }
            for (choice in choices) {
                item(key = choice.id) {
                    val image = remember(context, choice.drawable) {
                        choice.drawable?.let { context.getDrawable(it)?.toBitmap(72, 72)?.asImageBitmap() }
                    }
                    ToggleChip(
                        checked = state.mode == choice.id,
                        onCheckedChange = {
                            error = if (WatchAppIcons.choose(context, choice.id)) null else "The watch could not apply that icon."
                            state = WatchAppIcons.read(context)
                        },
                        label = { Text(choice.label) },
                        appIcon = if (image == null) null else { { Image(image, null, modifier = Modifier.size(28.dp)) } },
                        toggleControl = { RadioButton(selected = state.mode == choice.id) },
                        modifier = Modifier.fillMaxWidth().semantics { role = Role.RadioButton },
                    )
                }
            }
            item { DoneChip(onDone) }
        }
        TimeText(modifier = Modifier.scrollAway(listState))
    }
}

@Composable
private fun DoneChip(onDone: () -> Unit) {
    Chip(onClick = onDone, label = { Text("Done") }, colors = ChipDefaults.secondaryChipColors(),
        modifier = Modifier.fillMaxWidth())
}
