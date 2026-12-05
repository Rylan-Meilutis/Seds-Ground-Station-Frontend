package com.ubseds.gs26.wear.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.wear.compose.foundation.lazy.ScalingLazyColumn
import androidx.wear.compose.foundation.lazy.ScalingLazyListScope
import androidx.wear.compose.foundation.lazy.rememberScalingLazyListState
import androidx.wear.compose.material.ButtonDefaults
import androidx.wear.compose.material.Chip
import androidx.wear.compose.material.ChipDefaults
import androidx.wear.compose.material.CompactButton
import androidx.wear.compose.material.ListHeader
import androidx.wear.compose.material.Text
import com.ubseds.gs26.wear.Haptics
import com.ubseds.gs26.wear.PhoneLink
import com.ubseds.gs26.wear.core.Page
import com.ubseds.gs26.wear.core.PageKind
import com.ubseds.gs26.wear.core.WatchSettings
import com.ubseds.gs26.wear.core.WatchState
import com.ubseds.gs26.wear.core.addableEntries
import com.ubseds.gs26.wear.core.dashboardEditorStart
import com.ubseds.gs26.wear.core.moved

// Watch layout editing (docs/watch-companion.md "Watch tabs"), the Wear OS
// counterpart of the Apple Watch's LayoutEditor.swift: the dashboard's
// highlighted data and actions, the Data tab's cards and their rows, and
// the tabs. Tap a row to pick it, then move it with ▲ / ▼ (big targets that
// suit a round screen) or remove it with ✕; "Add …" opens a list to add
// from; Done asks before saving. The result goes into the watch settings
// document like any other watch edit (`PhoneLink.editSettings`), which the
// phone sanitizes, echoes and syncs to the account.

/** An entry the "Add …" list offers. */
data class AddEntry(val id: String, val label: String, val group: String)

/** One reorderable list in an editor. */
private class EditList(
    val key: String,
    val title: String?,
    val label: (String) -> String,
    val limit: Int,
    val addTitle: String,
    val addable: List<AddEntry>,
    val canRemove: (List<String>) -> Boolean = { true },
    val onOpen: ((String) -> Unit)? = null,
)

@Composable
fun LayoutEditor(which: String, state: WatchState, link: PhoneLink, onClose: () -> Unit) {
    when (which) {
        EDIT_DASHBOARD -> DashboardEditor(state, link, onClose)
        EDIT_CARDS -> DataCardsEditor(state, link, onClose)
        else -> TabsEditor(state, link, onClose)
    }
}

private fun itemEntries(state: WatchState): List<AddEntry> =
    state.snapshot?.catalog?.items.orEmpty().map { AddEntry(it.id, it.label.ifBlank { it.id }, it.group.ifBlank { "Data" }) }

private fun itemLabel(state: WatchState, id: String): String =
    state.snapshot?.catalog?.items?.firstOrNull { it.id == id }?.label?.ifBlank { null } ?: state.item(id, 0).label

/** The dashboard's highlighted data and actions. */
@Composable
private fun DashboardEditor(state: WatchState, link: PhoneLink, onClose: () -> Unit) {
    val start = remember { dashboardEditorStart(state.pages().firstOrNull { it.kind == PageKind.DASHBOARD }) }
    var lists by remember { mutableStateOf(mapOf("items" to start.first, "actions" to start.second)) }
    // Every action the station offers on the watch, in Actions-tab order.
    val published = state.pages().firstOrNull { it.kind == PageKind.ACTIONS }?.actions.orEmpty()
    val catalog = state.snapshot?.catalog?.pages?.firstOrNull { it.kind == PageKind.ACTIONS }?.actions.orEmpty()
    val offered = catalog.ifEmpty { published }
    val items = lists.getValue("items")
    val actions = lists.getValue("actions")
    EditorScreen(
        title = "Dashboard",
        what = "the dashboard",
        hint = "Tap a row to move or remove it. With nothing chosen the station's defaults show.",
        lists = listOf(
            EditList(
                "items", "Data", { itemLabel(state, it) }, WatchSettings.MAX_PAGE_ITEMS, "Add data",
                addableEntries(itemEntries(state), { it.id }, items, WatchSettings.MAX_PAGE_ITEMS),
            ),
            EditList(
                "actions", "Actions", { cmd -> offered.firstOrNull { it.cmd == cmd }?.title ?: cmd },
                WatchSettings.MAX_DASHBOARD_ACTIONS, "Add action",
                addableEntries(offered.map { AddEntry(it.cmd, it.title, it.section ?: "Actions") }, { it.id }, actions, WatchSettings.MAX_DASHBOARD_ACTIONS),
            ),
        ),
        values = lists,
        onChange = { lists = it },
        changed = items != start.first || actions != start.second,
        onSave = {
            // Only what changed, so an untouched list keeps following the station's defaults.
            link.editSettings { s ->
                var next = s
                if (items != start.first) next = next.setPageItems(WatchSettings.DASHBOARD_PAGE_ID, items)
                if (actions != start.second) next = next.setDashboardActions(actions)
                next
            }
        },
        onClose = onClose,
    )
}

/** The Data tab's cards (which items pages, in which order) and each card's rows. */
@Composable
private fun DataCardsEditor(state: WatchState, link: PhoneLink, onClose: () -> Unit) {
    val itemsPages: List<Page> = state.snapshot?.catalog?.pages.orEmpty().filter { it.kind == PageKind.ITEMS }
    val ids = itemsPages.map { it.id }.toSet()
    val title: (String) -> String = { id -> itemsPages.firstOrNull { it.id == id }?.title ?: id }
    val start = remember {
        val settings = state.settings
        val shown = settings.pages.filter { it.enabled && it.id in ids }.map { it.id }
        val rows = itemsPages.associate { page ->
            page.id to (settings.pages.firstOrNull { it.id == page.id }?.items.orEmpty().ifEmpty { page.items })
        }
        shown to rows
    }
    var shown by remember { mutableStateOf(start.first) }
    var rows by remember { mutableStateOf(start.second) }
    var openCard by remember { mutableStateOf<String?>(null) }
    val card = openCard
    if (card != null) {
        // One card's rows (a card never becomes empty); back to the cards with Done.
        val list = rows[card].orEmpty()
        EditorScreen(
            title = title(card),
            what = null,
            hint = "Tap a row to move or remove it.",
            lists = listOf(
                EditList(
                    "rows", null, { itemLabel(state, it) }, WatchSettings.MAX_PAGE_ITEMS, "Add row",
                    addableEntries(itemEntries(state), { it.id }, list, WatchSettings.MAX_PAGE_ITEMS),
                    canRemove = { it.size > 1 },
                ),
            ),
            values = mapOf("rows" to list),
            onChange = { rows = rows + (card to it.getValue("rows")) },
            changed = false,
            onSave = {},
            onClose = { openCard = null },
        )
        return
    }
    EditorScreen(
        title = "Data cards",
        what = "the data cards",
        hint = "Tap a card to move or remove it; › arranges its rows.",
        lists = listOf(
            EditList(
                "cards", null, title, Int.MAX_VALUE, "Add card",
                itemsPages.filter { it.id !in shown }.map { AddEntry(it.id, it.title, "Cards") },
                onOpen = { openCard = it },
            ),
        ),
        values = mapOf("cards" to shown),
        onChange = { shown = it.getValue("cards") },
        changed = shown != start.first || rows != start.second,
        onSave = {
            link.editSettings { s ->
                var next = s
                if (shown != start.first) next = next.arrangePages(shown, ids)
                for ((id, list) in rows) if (start.second[id] != list) next = next.setPageItems(id, list)
                next
            }
        },
        onClose = onClose,
    )
}

/**
 * Which pages get a tab of their own and in which order (the Dashboard and
 * Data tabs always lead; items pages are Data cards).
 */
@Composable
private fun TabsEditor(state: WatchState, link: PhoneLink, onClose: () -> Unit) {
    val tabs = state.snapshot?.catalog?.pages.orEmpty().filter { it.kind != PageKind.ITEMS && it.kind != PageKind.DASHBOARD }
    val ids = tabs.map { it.id }.toSet()
    val start = remember { state.settings.pages.filter { it.enabled && it.id in ids }.map { it.id } }
    var shown by remember { mutableStateOf(start) }
    EditorScreen(
        title = "Tabs",
        what = "the tabs",
        hint = "Tap a tab to move or remove it.",
        lists = listOf(
            EditList(
                "tabs", null, { id -> tabs.firstOrNull { it.id == id }?.title ?: id }, Int.MAX_VALUE, "Add tab",
                tabs.filter { it.id !in shown }.map { AddEntry(it.id, it.title, "Tabs") },
            ),
        ),
        values = mapOf("tabs" to shown),
        onChange = { shown = it.getValue("tabs") },
        changed = shown != start,
        onSave = { link.editSettings { it.arrangePages(shown, ids) } },
        onClose = onClose,
    )
}

/**
 * An editor: its lists, "Add …", then Done and Cancel. Done asks "Save …?"
 * (Save, Discard changes, Keep editing); Cancel (or back) asks before
 * throwing changes away; unchanged, both just close. [what] null: a nested
 * list whose Done just goes back.
 */
@Composable
private fun EditorScreen(
    title: String,
    what: String?,
    hint: String,
    lists: List<EditList>,
    values: Map<String, List<String>>,
    onChange: (Map<String, List<String>>) -> Unit,
    changed: Boolean,
    onSave: () -> Unit,
    onClose: () -> Unit,
) {
    val context = LocalContext.current
    var picked by remember { mutableStateOf<Pair<String, String>?>(null) }
    var adding by remember { mutableStateOf<String?>(null) }
    var asking by remember { mutableStateOf<String?>(null) }

    val addingList = lists.firstOrNull { it.key == adding }
    when {
        addingList != null -> {
            BackHandler { adding = null }
            AddList(addingList.addTitle, addingList.addable, onPick = { id ->
                onChange(values + (addingList.key to values[addingList.key].orEmpty() + id))
                adding = null
            }, onCancel = { adding = null })
            return
        }
        asking != null -> {
            BackHandler { asking = null }
            Ask(asking == ASK_SAVE, what.orEmpty(), onSave = { onSave(); onClose() }, onDiscard = onClose, onKeep = { asking = null })
            return
        }
    }
    BackHandler { if (changed) asking = ASK_DISCARD else onClose() }

    val listState = rememberScalingLazyListState(initialCenterItemIndex = 0)
    ScalingLazyColumn(state = listState, modifier = Modifier.fillMaxSize(), contentPadding = fullScreenListPadding(pageDots = false)) {
        item { ListHeader { Text(title) } }
        for (list in lists) {
            val ids = values[list.key].orEmpty()
            list.title?.let { item(key = "title-${list.key}") { Text(it, fontSize = 11.sp, color = Dim) } }
            if (ids.isEmpty()) item(key = "empty-${list.key}") { Text("None", fontSize = 11.sp, color = Dim) }
            for (id in ids) {
                item(key = "row-${list.key}-$id") {
                    EditRow(
                        label = list.label(id),
                        picked = picked == list.key to id,
                        canUp = ids.indexOf(id) > 0,
                        canDown = ids.indexOf(id) < ids.size - 1,
                        canRemove = list.canRemove(ids),
                        onPick = { picked = if (picked == list.key to id) null else list.key to id },
                        onMove = { steps ->
                            Haptics.play(context, Haptics.Kind.TICK)
                            onChange(values + (list.key to moved(ids, id, steps)))
                        },
                        onRemove = {
                            picked = null
                            onChange(values + (list.key to ids - id))
                        },
                        onOpen = list.onOpen?.let { open -> { open(id) } },
                    )
                }
            }
            if (ids.size < list.limit && list.addable.isNotEmpty()) {
                item(key = "add-${list.key}") {
                    Chip(
                        onClick = { picked = null; adding = list.key },
                        label = { Text(list.addTitle, fontSize = 12.sp) },
                        icon = { Text("+", fontSize = 16.sp) },
                        colors = ChipDefaults.secondaryChipColors(),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
        item { Text(hint, fontSize = 10.sp, color = Dim, textAlign = TextAlign.Center) }
        item {
            Chip(
                onClick = { if (what != null && changed) asking = ASK_SAVE else onClose() },
                label = { Text("Done") },
                colors = ChipDefaults.primaryChipColors(),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (what != null) {
            item {
                Chip(
                    onClick = { if (changed) asking = ASK_DISCARD else onClose() },
                    label = { Text("Cancel") },
                    colors = ChipDefaults.secondaryChipColors(),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}

/** A row: tap picks it; a picked row shows ▲ ▼ and ✕. */
@Composable
private fun EditRow(
    label: String,
    picked: Boolean,
    canUp: Boolean,
    canDown: Boolean,
    canRemove: Boolean,
    onPick: () -> Unit,
    onMove: (Int) -> Unit,
    onRemove: () -> Unit,
    onOpen: (() -> Unit)?,
) {
    Column(
        Modifier.fillMaxWidth()
            .background(if (picked) Color(0xFF1E4A6E) else Color(0xFF263238), RoundedCornerShape(16.dp))
            .padding(horizontal = 10.dp, vertical = 6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                label,
                fontSize = 13.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).clickable(onClick = onPick).padding(vertical = 6.dp)
                    .semantics { contentDescription = "$label, tap to move or remove" },
            )
            if (onOpen != null) {
                CompactButton(onClick = onOpen, colors = ButtonDefaults.secondaryButtonColors(), modifier = Modifier.semantics { contentDescription = "Edit $label" }) {
                    Text("›", fontSize = 16.sp)
                }
            }
        }
        if (picked) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                CompactButton(onClick = { onMove(-1) }, enabled = canUp, modifier = Modifier.semantics { contentDescription = "Move $label up" }) {
                    Text("▲", fontSize = 12.sp)
                }
                CompactButton(onClick = { onMove(1) }, enabled = canDown, modifier = Modifier.semantics { contentDescription = "Move $label down" }) {
                    Text("▼", fontSize = 12.sp)
                }
                CompactButton(
                    onClick = onRemove,
                    enabled = canRemove,
                    colors = ButtonDefaults.buttonColors(backgroundColor = AlertRed),
                    modifier = Modifier.semantics { contentDescription = "Remove $label" },
                ) { Text("✕", fontSize = 12.sp) }
            }
        }
    }
}

/** Tap an entry to add it; the list closes. */
@Composable
private fun AddList(title: String, entries: List<AddEntry>, onPick: (String) -> Unit, onCancel: () -> Unit) {
    val listState = rememberScalingLazyListState(initialCenterItemIndex = 0)
    val groups = entries.map { it.group }.distinct()
    ScalingLazyColumn(state = listState, modifier = Modifier.fillMaxSize(), contentPadding = fullScreenListPadding(pageDots = false)) {
        item { ListHeader { Text(title) } }
        if (entries.isEmpty()) item { Text("Nothing more to add", fontSize = 12.sp, color = Dim) }
        for (group in groups) {
            if (groups.size > 1) item(key = "group-$group") { Text(group, fontSize = 11.sp, color = Dim) }
            for (entry in entries.filter { it.group == group }) {
                item(key = "entry-${entry.id}") {
                    Chip(
                        onClick = { onPick(entry.id) },
                        label = { Text(entry.label, fontSize = 12.sp, maxLines = 2) },
                        icon = { Text("+", fontSize = 16.sp) },
                        colors = ChipDefaults.secondaryChipColors(),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
        item {
            Chip(onClick = onCancel, label = { Text("Cancel") }, colors = ChipDefaults.secondaryChipColors(), modifier = Modifier.fillMaxWidth())
        }
    }
}

/** "Save …?" (Save, Discard changes, Keep editing) or "Discard your changes?" (Discard, Keep editing). */
@Composable
private fun Ask(save: Boolean, what: String, onSave: () -> Unit, onDiscard: () -> Unit, onKeep: () -> Unit) {
    val listState = rememberScalingLazyListState(initialCenterItemIndex = 0)
    ScalingLazyColumn(state = listState, modifier = Modifier.fillMaxSize(), contentPadding = fullScreenListPadding(pageDots = false)) {
        item {
            Text(
                if (save) "Save $what?" else "Discard your changes?",
                fontSize = 14.sp,
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(horizontal = 12.dp),
            )
        }
        if (save) {
            item { Chip(onClick = onSave, label = { Text("Save") }, colors = ChipDefaults.primaryChipColors(), modifier = Modifier.fillMaxWidth()) }
        }
        item {
            Chip(
                onClick = onDiscard,
                label = { Text(if (save) "Discard changes" else "Discard", color = AlertRed) },
                colors = ChipDefaults.secondaryChipColors(),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        item { Chip(onClick = onKeep, label = { Text("Keep editing") }, colors = ChipDefaults.secondaryChipColors(), modifier = Modifier.fillMaxWidth()) }
    }
}

private const val ASK_SAVE = "save"
private const val ASK_DISCARD = "discard"
