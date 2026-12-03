package com.ubseds.gs26.wear.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.pager.VerticalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.rotary.onRotaryScrollEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.wear.compose.material.Button
import androidx.wear.compose.material.ButtonDefaults
import androidx.wear.compose.material.CircularProgressIndicator
import androidx.wear.compose.material.Text
import com.ubseds.gs26.wear.DirectLink
import com.ubseds.gs26.wear.Haptics
import com.ubseds.gs26.wear.PhoneLink
import com.ubseds.gs26.wear.core.ActionButtonState
import com.ubseds.gs26.wear.core.ActionGridPage
import com.ubseds.gs26.wear.core.ActionLayout
import com.ubseds.gs26.wear.core.ActionOutcome
import com.ubseds.gs26.wear.core.ActionResult
import com.ubseds.gs26.wear.core.ActionTileMetrics
import com.ubseds.gs26.wear.core.ActionsSwitch
import com.ubseds.gs26.wear.core.ConfirmText
import com.ubseds.gs26.wear.core.Mode
import com.ubseds.gs26.wear.core.Page
import com.ubseds.gs26.wear.core.PageAction
import com.ubseds.gs26.wear.core.WatchState
import com.ubseds.gs26.wear.core.actionButton
import com.ubseds.gs26.wear.core.actionGridPages
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** What the action buttons need: the shown state, the direct link, and the link that sends. */
class PageActions(
    val view: WatchState,
    val now: Long,
    val direct: DirectLink.State,
    val link: PhoneLink,
    /** The watch's own Actions switch (Actions tab header); off until the user turns it on. */
    val actionsEnabled: Boolean,
) {
    /** The shown data is recent enough to act on. */
    val fresh: Boolean
        get() {
            val snap = view.snapshot ?: return false
            return snap.mode == Mode.LIVE && view.elapsedMs(now) <= snap.linkTimeoutS * 1000
        }

    fun state(action: PageAction): ActionButtonState =
        actionButton(action.abort, view.snapshot?.actions?.get(action.cmd), fresh, direct.configured, action.unavailable, actionsEnabled)
}

private val AbortRed = Color(0xFFD32F2F)
private val TileBlue = Color(0xFF263D52)
private val ConfirmOrange = Color(0xFFEF6C00)
private val PanelGrey = Color(0xFF1E2327)
private val Ok = Color(0xFF66BB6A)

/**
 * Action buttons with a confirm step, used by the Actions tab (a fixed 2 x 3
 * grid per screen), the dashboard's highlighted actions and a data card's
 * buttons; the same behaviour as the Apple Watch (`ActionsGrid`).
 *
 * Tapping a button expands it into Cancel and Confirm with the exact
 * command that will be sent and the station's confirmation text. Only
 * Confirm sends; it is inert for half a second (an accidental double tap
 * cannot send) except for Abort, whose Confirm is live at once. The step
 * closes by itself after 6 s without a tap (a shown result after 4 s) and
 * when the grid leaves the screen. A button shows only the action's name,
 * on one line in a fixed-height row (core `ActionTileMetrics`); a disabled
 * one is dimmed, and tapping it opens the same step with the reason and
 * Confirm disabled. Abort is never disabled unless this account cannot send
 * it at all (`unavailable`: not signed in, no permission), which disables
 * any button with that reason. The press goes to the
 * station's ordinary POST /api/command with the watch token (never
 * retried), with a haptic on send and on the result. Logic: core
 * `actionButton`, `ConfirmText`, `ActionLayout`.
 *
 * [fixedRows]: rows of the Actions tab's grid, each [ROW_HEIGHT] high so
 * six buttons fit the smallest round screen; null lays the buttons out in
 * rows of [LIST_ROW_HEIGHT] (dashboard and cards, inside a scrolling list).
 */
@Composable
fun ActionsGrid(actions: List<PageAction>, ctx: PageActions, active: Boolean, fixedRows: Int? = null, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var open by remember { mutableStateOf<PageAction?>(null) }
    var armed by remember { mutableStateOf(false) }
    var sending by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<ActionResult?>(null) }
    // Restarts the auto-close wait (expand, result).
    var interaction by remember { mutableIntStateOf(0) }

    val collapse: () -> Unit = {
        open = null
        result = null
        armed = false
        interaction++
    }
    LaunchedEffect(active) { if (!active && open != null) collapse() }
    // An action that disappeared (the station stopped offering it) closes its step.
    LaunchedEffect(actions.map { it.cmd }) { if (open != null && actions.none { it.cmd == open?.cmd }) collapse() }
    LaunchedEffect(interaction) {
        if (open == null) return@LaunchedEffect
        delay(if (result != null) ActionLayout.RESULT_SHOW_MS else ActionLayout.CONFIRM_TIMEOUT_MS)
        if (!sending) collapse()
    }
    val pending = open
    LaunchedEffect(pending?.cmd) {
        val action = pending ?: return@LaunchedEffect
        val wait = ActionLayout.confirmArmDelayMs(action.abort)
        armed = wait == 0L
        if (!armed) {
            delay(wait)
            armed = true
        }
    }
    val expand: (PageAction) -> Unit = { action ->
        open = action
        result = null
        sending = false
        interaction++
    }
    val send: (PageAction) -> Unit = send@{ action ->
        if (!armed || sending || result != null || open?.cmd != action.cmd) return@send
        // A disabled button opens the step only to show why: never sends.
        if (!ctx.state(action).enabled) return@send
        sending = true
        Haptics.play(context, Haptics.Kind.CLICK)
        scope.launch {
            val outcome = ctx.link.direct.send(action.cmd)
            sending = false
            Haptics.play(
                context,
                when (outcome.outcome) {
                    ActionOutcome.ACCEPTED -> Haptics.Kind.SUCCESS
                    ActionOutcome.REFUSED -> Haptics.Kind.FAILURE
                    ActionOutcome.UNKNOWN -> Haptics.Kind.RETRY
                },
            )
            // Shown only while this action's step is still open.
            if (open?.cmd == action.cmd) {
                result = outcome
                interaction++
            }
        }
    }

    Box(modifier) {
        if (pending != null) {
            ConfirmPanel(
                action = pending,
                state = ctx.state(pending),
                armed = armed,
                sending = sending,
                result = result,
                fill = fixedRows != null,
                confirm = { send(pending) },
                cancel = collapse,
            )
        } else if (fixedRows != null) {
            // Every row the same fixed height, so a long name can never push
            // a row into the next; empty cells keep the layout steady.
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(GRID_SPACING)) {
                for (row in 0 until fixedRows) {
                    Row(Modifier.fillMaxWidth().height(ROW_HEIGHT), horizontalArrangement = Arrangement.spacedBy(GRID_SPACING)) {
                        for (column in 0 until GRID_COLUMNS) {
                            val action = actions.getOrNull(row * GRID_COLUMNS + column)
                            if (action != null) {
                                ActionTile(action, ctx.state(action), Modifier.weight(1f).fillMaxHeight()) { expand(action) }
                            } else {
                                Spacer(Modifier.weight(1f))
                            }
                        }
                    }
                }
            }
        } else {
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(GRID_SPACING)) {
                for (pair in actions.chunked(GRID_COLUMNS)) {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(GRID_SPACING)) {
                        for (action in pair) {
                            ActionTile(action, ctx.state(action), Modifier.weight(1f).height(LIST_ROW_HEIGHT)) { expand(action) }
                        }
                        if (pair.size < GRID_COLUMNS) Spacer(Modifier.weight(1f))
                    }
                }
            }
        }
    }
}

/**
 * One button: the action's name only, on one line (shrunk to at most
 * [ActionTileMetrics.MINIMUM_SCALE], then cut short with "…"), in a row of
 * fixed height; no reason or description text, so nothing can overlap. A
 * disabled button is dimmed and still opens the confirm step, which shows
 * the reason with Confirm disabled (explanations live in Settings › Actions).
 */
@Composable
private fun ActionTile(action: PageAction, state: ActionButtonState, modifier: Modifier, tap: () -> Unit) {
    val tint = if (action.abort) AbortRed else TileBlue
    Button(
        onClick = tap,
        shape = RoundedCornerShape(12.dp),
        colors = ButtonDefaults.buttonColors(
            backgroundColor = if (state.enabled) tint else tint.copy(alpha = 0.4f),
            contentColor = Color.White,
        ),
        modifier = modifier.semantics {
            contentDescription = action.title +
                if (state.enabled) ", opens Confirm and Cancel" else ", ${state.note ?: "not available"}, shows why it cannot be sent"
        },
    ) {
        BasicText(
            action.title,
            Modifier.fillMaxWidth().padding(horizontal = ActionTileMetrics.TEXT_INSET.dp, vertical = ActionTileMetrics.VERTICAL_INSET.dp),
            style = TextStyle(
                color = if (state.enabled) Color.White else Color.White.copy(alpha = 0.45f),
                fontSize = ActionTileMetrics.FONT_SIZE.sp,
                lineHeight = ActionTileMetrics.LINE_HEIGHT.sp,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.Center,
            ),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            autoSize = TextAutoSize.StepBased(
                minFontSize = (ActionTileMetrics.FONT_SIZE * ActionTileMetrics.MINIMUM_SCALE).sp,
                maxFontSize = ActionTileMetrics.FONT_SIZE.sp,
                stepSize = 0.25.sp,
            ),
        )
    }
}

/** The expanded step: the action's name and the exact command, then Cancel and Confirm (or the station's answer and Done). No description text. */
@Composable
private fun ConfirmPanel(
    action: PageAction,
    state: ActionButtonState,
    armed: Boolean,
    sending: Boolean,
    result: ActionResult?,
    fill: Boolean,
    confirm: () -> Unit,
    cancel: () -> Unit,
) {
    val text = ConfirmText.of(action)
    Column(
        (if (fill) Modifier.fillMaxSize() else Modifier.fillMaxWidth())
            .background(PanelGrey, RoundedCornerShape(14.dp))
            .padding(6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Column(
            (if (fill) Modifier.weight(1f).verticalScroll(rememberScrollState()) else Modifier).fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text.label,
                fontSize = 14.sp,
                fontWeight = FontWeight.Bold,
                color = if (action.abort) Color(0xFFFF5252) else Color.White,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(text.command, fontSize = 10.sp, fontFamily = FontFamily.Monospace, color = Dim, maxLines = 1, overflow = TextOverflow.Ellipsis)
            when {
                result != null -> ResultText(result)
                sending -> Row(verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(Modifier.size(14.dp), strokeWidth = 2.dp)
                    Text(" Sending to the station…", fontSize = 10.sp, color = Dim)
                }
                !state.enabled && state.note != null -> Text(state.note!!, fontSize = 10.sp, color = Amber, textAlign = TextAlign.Center)
            }
        }
        Spacer(Modifier.height(4.dp))
        if (result != null) {
            Button(
                onClick = cancel,
                shape = RoundedCornerShape(16.dp),
                colors = ButtonDefaults.secondaryButtonColors(),
                modifier = Modifier.fillMaxWidth(0.7f).height(34.dp),
            ) { Text("Done", fontSize = 12.sp) }
        } else {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Button(
                    onClick = cancel,
                    shape = RoundedCornerShape(16.dp),
                    colors = ButtonDefaults.secondaryButtonColors(),
                    modifier = Modifier.weight(1f).height(36.dp).semantics { contentDescription = "Cancel" },
                ) { Text("✕", fontSize = 14.sp) }
                Button(
                    onClick = confirm,
                    enabled = armed && state.enabled && !sending,
                    shape = RoundedCornerShape(16.dp),
                    colors = ButtonDefaults.buttonColors(backgroundColor = if (action.abort) AbortRed else ConfirmOrange, contentColor = Color.White),
                    modifier = Modifier.weight(1.6f).height(36.dp).semantics { contentDescription = "Confirm ${text.label}" },
                ) { Text(text.button, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            }
        }
    }
}

@Composable
private fun ResultText(result: ActionResult) {
    val (mark, color) = when (result.outcome) {
        ActionOutcome.ACCEPTED -> "✓" to Ok
        ActionOutcome.REFUSED -> "✕" to AlertRed
        ActionOutcome.UNKNOWN -> "?" to Amber
    }
    Text("$mark ${result.text}", color = color, fontSize = 11.sp, textAlign = TextAlign.Center)
}

/**
 * The Actions tab: always there, with every watch action of the station the
 * user has not hidden (Settings › Actions), grouped and ordered like the
 * phone's Actions tab (the phone sends them that way). One this account
 * cannot send (not signed in, no permission), or that the station disables
 * now, is shown dimmed; tapping it shows the reason in the confirm step
 * (Confirm disabled), and the longer notes are in Settings › Actions. Each
 * button is the name on one line in a fixed-height row. Six per screen in a 2 x 3 grid that never scrolls;
 * more actions, or the next section, are on the next screen (vertical
 * pager: rotary input or swipe). Logic: core `actionGridPages`.
 */
@Composable
fun ActionsTab(page: Page, ctx: PageActions, visible: Boolean) {
    var asking by remember { mutableStateOf(false) }
    LaunchedEffect(visible) { if (!visible) asking = false }
    if (asking) {
        return ActionsSwitchConfirm(turningOn = !ctx.actionsEnabled, onConfirm = {
            ctx.link.direct.setActionsEnabled(!ctx.actionsEnabled)
            asking = false
        }, onCancel = { asking = false })
    }
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        // The watch's own Actions switch, above the grid: a deliberate tap
        // and a confirmation, never rotary input (that pages the grid).
        ActionsSwitchChip(ctx.actionsEnabled, Modifier.padding(top = 22.dp, start = 40.dp, end = 40.dp)) { asking = true }
        Box(Modifier.fillMaxWidth().weight(1f)) { ActionsTabGrid(page, ctx, visible) }
    }
}

/** "Actions on" / "Actions off": the watch's own switch (core `ActionsSwitch`), stored on the watch, never synced; off on first launch. */
@Composable
private fun ActionsSwitchChip(on: Boolean, modifier: Modifier, tap: () -> Unit) {
    Button(
        onClick = tap,
        shape = RoundedCornerShape(12.dp),
        colors = ButtonDefaults.buttonColors(backgroundColor = if (on) Color(0xFF2E7D32) else ConfirmOrange, contentColor = Color.White),
        modifier = modifier.fillMaxWidth().height(24.dp).semantics {
            contentDescription = if (on) "Watch actions are on" else "Watch actions are off"
        },
    ) {
        Text(if (on) "Actions on" else ActionsSwitch.OFF_NOTE, fontSize = 11.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
    }
}

/** The switch's confirmation: turning actions off (or on) takes a second, deliberate tap. */
@Composable
private fun ActionsSwitchConfirm(turningOn: Boolean, onConfirm: () -> Unit, onCancel: () -> Unit) {
    val (title, button) = ActionsSwitch.prompt(turningOn)
    Column(
        Modifier.fillMaxSize().padding(horizontal = 24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(title, fontSize = 14.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
        Spacer(Modifier.height(8.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Button(
                onClick = onCancel,
                shape = RoundedCornerShape(16.dp),
                colors = ButtonDefaults.secondaryButtonColors(),
                modifier = Modifier.weight(1f).height(36.dp).semantics { contentDescription = "Cancel" },
            ) { Text("✕", fontSize = 14.sp) }
            Button(
                onClick = onConfirm,
                shape = RoundedCornerShape(16.dp),
                colors = ButtonDefaults.buttonColors(backgroundColor = ConfirmOrange, contentColor = Color.White),
                modifier = Modifier.weight(1.6f).height(36.dp),
            ) { Text(button, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1) }
        }
    }
}

@Composable
private fun ActionsTabGrid(page: Page, ctx: PageActions, visible: Boolean) {
    val screens = actionGridPages(page.actions)
    if (screens.isEmpty()) {
        // Nothing to list yet; why is in Settings › Actions.
        return Message("No actions · see Settings")
    }
    val pager = rememberPagerState { screens.size }
    val scope = rememberCoroutineScope()
    val focus = remember { FocusRequester() }
    var rotary by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(visible) { if (visible) { val _ = runCatching { focus.requestFocus() } } }
    Box(
        Modifier.fillMaxSize()
            .onRotaryScrollEvent { event ->
                rotary += event.verticalScrollPixels
                val step = when {
                    rotary > ROTARY_PAGE_PX -> 1
                    rotary < -ROTARY_PAGE_PX -> -1
                    else -> 0
                }
                if (step != 0) {
                    rotary = 0f
                    val target = (pager.currentPage + step).coerceIn(0, screens.size - 1)
                    scope.launch { pager.animateScrollToPage(target) }
                }
                true
            }
            .focusRequester(focus)
            .focusable(),
    ) {
        VerticalPager(state = pager, modifier = Modifier.fillMaxSize(), userScrollEnabled = true) { index ->
            ActionScreen(screens[index], screens.size, ctx, active = visible && pager.currentPage == index)
        }
    }
}

/** One screen: the section title and up to six buttons, inset to fit a round face. */
@Composable
private fun ActionScreen(screen: ActionGridPage, count: Int, ctx: PageActions, active: Boolean) {
    Column(
        Modifier.fillMaxSize().padding(start = 24.dp, end = 24.dp, top = 4.dp, bottom = 34.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            if (count > 1) "${screen.title} · ${screen.id + 1}/$count" else screen.title,
            fontSize = 11.sp,
            lineHeight = ActionTileMetrics.TITLE_HEIGHT.sp,
            fontWeight = FontWeight.SemiBold,
            color = Dim,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.height(3.dp))
        ActionsGrid(
            screen.actions,
            ctx,
            active = active,
            fixedRows = ActionLayout.PER_GRID_PAGE / GRID_COLUMNS,
            modifier = Modifier.fillMaxWidth().weight(1f),
        )
    }
}

private const val GRID_COLUMNS = ActionTileMetrics.COLUMNS
private val GRID_SPACING = ActionTileMetrics.SPACING.dp
private val ROW_HEIGHT = ActionTileMetrics.ROW_HEIGHT.dp
private val LIST_ROW_HEIGHT = ActionTileMetrics.LIST_ROW_HEIGHT.dp

/** Rotary pixels per Actions screen. */
private const val ROTARY_PAGE_PX = 60f
