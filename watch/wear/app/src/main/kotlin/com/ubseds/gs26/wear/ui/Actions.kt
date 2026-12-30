package com.ubseds.gs26.wear.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.rotary.onRotaryScrollEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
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
import com.ubseds.gs26.wear.core.ActionRoles
import com.ubseds.gs26.wear.core.ActionState
import com.ubseds.gs26.wear.core.ActionTileLook
import com.ubseds.gs26.wear.core.ActionTileMetrics
import com.ubseds.gs26.wear.core.ActionTileText
import com.ubseds.gs26.wear.core.ActionGridLayout
import com.ubseds.gs26.wear.core.ActionGridShape
import com.ubseds.gs26.wear.core.ActionsLock
import com.ubseds.gs26.wear.core.ActionsTabLayout
import com.ubseds.gs26.wear.core.ConfirmText
import com.ubseds.gs26.wear.core.Mode
import com.ubseds.gs26.wear.core.Page
import com.ubseds.gs26.wear.core.PageAction
import com.ubseds.gs26.wear.core.WatchState
import com.ubseds.gs26.wear.core.abortNotSent
import com.ubseds.gs26.wear.core.actionButton
import com.ubseds.gs26.wear.core.actionTileLook
import com.ubseds.gs26.wear.core.actionGridPages
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** What the action buttons need: the shown state, the direct link, and the link that sends. */
class PageActions(
    val view: WatchState,
    val now: Long,
    val direct: DirectLink.State,
    val link: PhoneLink,
    /** The watch's Actions lock (core `ActionsLock`); locked on every launch until the user unlocks it. */
    val actionsUnlocked: Boolean,
) {
    /** The shown data is recent enough to act on. */
    val fresh: Boolean
        get() {
            val snap = view.snapshot ?: return false
            return snap.mode == Mode.LIVE && view.elapsedMs(now) <= snap.linkTimeoutS * 1000
        }

    fun state(action: PageAction): ActionButtonState =
        actionButton(action.abort, view.snapshot?.actions?.get(action.cmd), fresh, direct.configured, action.unavailable, actionsUnlocked)

    /** The phone's (or station's) live state for [action]: lit, badge. */
    fun live(action: PageAction): ActionState? = view.snapshot?.actions?.get(action.cmd)
}

private val AbortRed = Color(0xFFD32F2F)
private val ConfirmOrange = Color(0xFFEF6C00)
private val PanelGrey = Color(0xFF1E2327)
private val Ok = Color(0xFF66BB6A)

/**
 * Action buttons with a confirm step, used by the Actions tab (the section's
 * grid, filling the screen), the dashboard's highlighted actions and a data
 * card's buttons; the same behaviour as the Apple Watch (`ActionsGrid`).
 *
 * Tapping a button expands it into Cancel and Confirm with the exact
 * command that will be sent and the station's confirmation text. Only
 * Confirm sends; it is inert for half a second (an accidental double tap
 * cannot send) except for Abort, whose Confirm is live at once. The step
 * closes by itself after 6 s without a tap (a shown result after 4 s) and
 * when the grid leaves the screen. A button shows only the action's name,
 * whole at a fixed font size in a row that never grows with it (core
 * `ActionTileMetrics`); a disabled
 * one is dimmed, and tapping it opens the same step with the reason and
 * Confirm disabled. Abort is never disabled unless this account cannot send
 * it at all (`unavailable`: not signed in, no permission), which disables
 * any button with that reason. The press goes to the
 * station's ordinary POST /api/command with the watch token (never
 * retried), with a haptic on send and on the result. Logic: core
 * `actionButton`, `ConfirmText`, `ActionLayout`.
 *
 * While the watch's Actions lock is locked, a button that could otherwise be
 * pressed is dimmed with a lock badge; tapping it asks "Unlock actions?"
 * ([UnlockPanel]) and, once unlocked, opens its confirm step. Abort bypasses
 * the lock: never dimmed or badged by it, a tap goes straight to its confirm
 * step (Confirm live at once), and the send passes `commandGate` locked or not.
 *
 * [shape]: the Actions tab's grid for this screen, filling its area (core
 * `ActionGridLayout`: a short last screen has fewer, taller rows; an odd
 * last button spans both columns; a lone Abort is one large full-width
 * button, centred, not the whole screen); null
 * lays the buttons out in rows of
 * [LIST_ROW_HEIGHT] (dashboard and cards, inside a scrolling list).
 */
@Composable
fun ActionsGrid(actions: List<PageAction>, ctx: PageActions, active: Boolean, shape: ActionGridShape? = null, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var open by remember { mutableStateOf<PageAction?>(null) }
    var armed by remember { mutableStateOf(false) }
    var sending by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<ActionResult?>(null) }
    // A locked button was tapped: the unlock prompt for it.
    var unlockFor by remember { mutableStateOf<PageAction?>(null) }
    // Restarts the auto-close wait (expand, result).
    var interaction by remember { mutableIntStateOf(0) }

    val collapse: () -> Unit = {
        open = null
        result = null
        armed = false
        interaction++
    }
    LaunchedEffect(active) {
        if (!active) unlockFor = null
        if (!active && open != null) collapse()
    }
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
    // A locked button asks to unlock first; after the unlock it opens its
    // confirm step as usual. Abort is never locked: straight to its step.
    val tap: (PageAction) -> Unit = { action -> if (ctx.state(action).locked) unlockFor = action else expand(action) }
    val send: (PageAction) -> Unit = send@{ action ->
        if (!armed || sending || result != null || open?.cmd != action.cmd) return@send
        // A disabled button opens the step only to show why: never sends.
        val state = ctx.state(action)
        if (!state.enabled) return@send
        // A pressable Abort that cannot go out from this watch: says why, sends nothing.
        state.notSent?.let { reason ->
            Haptics.play(context, Haptics.Kind.FAILURE)
            result = abortNotSent(reason)
            interaction++
            return@send
        }
        sending = true
        Haptics.play(context, Haptics.Kind.CLICK)
        scope.launch {
            val outcome = ctx.link.direct.send(action.cmd, action.abort)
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
        val locked = unlockFor
        if (locked != null) {
            UnlockPanel(
                fill = shape != null,
                unlock = {
                    unlockFor = null
                    ctx.link.direct.unlockActions()
                    expand(locked)
                },
                cancel = { unlockFor = null },
            )
        } else if (pending != null) {
            ConfirmPanel(
                action = pending,
                state = ctx.state(pending),
                armed = armed,
                sending = sending,
                result = result,
                fill = shape != null,
                confirm = { send(pending) },
                cancel = collapse,
            )
        } else if (shape != null) {
            // The buttons fill the area in the watch's grid (core
            // `ActionGridLayout`): rows all the same height, never below one
            // line's row, so a name never pushes into the next; a short last
            // screen has fewer, taller rows down to the bottom of the area; an
            // odd last button spans both columns at the same row height
            // (`ActionGridLayout.rowCells`), leaving no empty cell; a
            // lone Abort is full width, as tall as a row of a two-row grid,
            // centred. Each name's size comes from core `ActionTileText` for
            // the button's real width and lines.
            BoxWithConstraints(Modifier.fillMaxSize()) {
                val grid = ActionGridLayout.of(shape, actions.size, maxHeight.value.toDouble())
                val width = maxWidth.value.toDouble()
                Column(Modifier.fillMaxWidth().padding(top = grid.top.dp), verticalArrangement = Arrangement.spacedBy(GRID_SPACING)) {
                    for (cells in grid.rowCells(actions.size)) {
                        val room = grid.textWidth(width, cells.size)
                        Row(Modifier.fillMaxWidth().height(grid.rowHeight.dp), horizontalArrangement = Arrangement.spacedBy(GRID_SPACING)) {
                            for (index in cells) {
                                val action = actions[index]
                                val state = ctx.state(action)
                                val live = ctx.live(action)
                                val text = ActionTileText.tile(action.title, room, grid.lines, state.locked, live?.badge)
                                ActionTile(action, state, live, Modifier.weight(1f).fillMaxHeight(), grid.lines, text) { tap(action) }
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
                            ActionTile(action, ctx.state(action), ctx.live(action), Modifier.weight(1f).height(LIST_ROW_HEIGHT)) { tap(action) }
                        }
                        if (pair.size < GRID_COLUMNS) Spacer(Modifier.weight(1f))
                    }
                }
            }
        }
    }
}

/**
 * One button: the action's name only, whole on up to [lines] lines (wrapped
 * at spaces) at the size core `ActionTileText` gives ([fit]: the fixed size,
 * smaller only for a name that does not fit otherwise; null outside the
 * Actions tab, where one-line rows shrink to fit), in a row of fixed height;
 * no reason or description text, so nothing can overlap. Text sizes are in
 * dp, so the system font size changes nothing (as fixed point sizes on the
 * Apple Watch), and a long word shrinks rather than breaking between
 * letters. A disabled button is dimmed and still opens the confirm step,
 * which shows the reason with Confirm disabled; a locked one carries a lock
 * badge in front of the name (in the row, never over it; left out on the
 * Actions tab where it would make the name smaller) and asks to unlock.
 */
@Composable
private fun ActionTile(
    action: PageAction,
    state: ActionButtonState,
    live: ActionState?,
    modifier: Modifier,
    lines: Int = 1,
    fit: ActionTileText? = null,
    tap: () -> Unit,
) {
    val density = LocalDensity.current
    val size = ActionTileMetrics.FONT_SIZE * (fit?.scale ?: 1.0)
    val fontSize = with(density) { size.dp.toSp() }
    val minFontSize = with(density) { (size * if (fit != null) 0.9 else ActionTileMetrics.MINIMUM_SCALE).dp.toSp() }
    val lineHeight = with(density) { (ActionTileMetrics.LINE_HEIGHT * (fit?.scale ?: 1.0)).dp.toSp() }
    // Colours: the action's role, full brightness enabled, the same hue
    // dimmed disabled, slightly dimmed while the Actions lock holds it (core
    // `actionTileLook`, the phone's shared table). The badge (the phone's
    // state) only where it costs the name nothing (`fit.stateBadge`).
    val look = actionTileLook(action.colourRole, state, live?.active ?: false, fit?.stateBadge, live?.output)
    val textColour = rgb(look.text)
    val shape = RoundedCornerShape(12.dp)
    Button(
        onClick = tap,
        shape = shape,
        // The tile draws its own fill (behind the name) so a lit one can
        // glow from behind: `look.fill` is already the brighter lit fill.
        colors = ButtonDefaults.buttonColors(
            backgroundColor = Color.Transparent,
            contentColor = textColour,
        ),
        modifier = modifier
            .alpha(look.opacity.toFloat())
            .drawBehind { backlitTile(look, 12.dp.toPx()) }
            .then(if (look.dashed) Modifier else Modifier.border(look.borderWidth.dp, rgb(look.border), shape))
            .semantics {
                contentDescription = action.title +
                    when {
                        state.enabled -> ", opens Confirm and Cancel" + (live?.badge?.let { ", $it" } ?: "")
                        state.locked -> ", locked, asks to unlock actions"
                        else -> ", ${state.note ?: "not available"}, shows why it cannot be sent"
                    }
            },
    ) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = ActionTileMetrics.TEXT_INSET.dp, vertical = ActionTileMetrics.VERTICAL_INSET.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (look.lockBadge && (fit?.badge ?: true)) {
                    LockGlyph(locked = true, color = textColour, modifier = Modifier.size(LOCK_BADGE))
                    Spacer(Modifier.size(3.dp))
                }
                BasicText(
                    action.title,
                    Modifier.weight(1f, fill = false),
                    style = TextStyle(
                        color = textColour,
                        fontSize = fontSize,
                        lineHeight = lineHeight,
                        fontWeight = FontWeight.SemiBold,
                        textAlign = TextAlign.Center,
                    ),
                    maxLines = if (look.badge != null) maxOf(1, lines - 1) else lines,
                    overflow = TextOverflow.Ellipsis,
                    // Only a safety margin for a text measure a little off the
                    // core's estimate: the size itself comes from `fit`.
                    autoSize = TextAutoSize.StepBased(minFontSize = minFontSize, maxFontSize = fontSize, stepSize = 0.25.sp),
                )
            }
            look.badge?.let { badge ->
                BasicText(
                    badge.uppercase(),
                    style = TextStyle(
                        color = textColour,
                        fontSize = with(density) { ActionTileMetrics.BADGE_FONT_SIZE.dp.toSp() },
                        fontWeight = FontWeight.Bold,
                        textAlign = TextAlign.Center,
                    ),
                    maxLines = 1,
                )
            }
        }
    }
}

/** A colour from 0xRRGGBB (core `ActionRoles`). */
private fun rgb(value: Int): Color = Color(0xFF000000.toInt() or value)

/** Glow steps (1 dp each) of a lit tile's inner glow and outer bloom. */
private const val GLOW_STEPS = 6

/**
 * The tile's fill and, while lit, its backlit look in the border colour
 * (core `ActionTileLook.glow`; the phone's `.gs26-action-card.is-on`): an
 * outer bloom fading out over [GLOW_STEPS] dp and a soft inner glow fading
 * in from the edge, never a ring. Drawn behind the name.
 */
private fun DrawScope.backlitTile(look: ActionTileLook, radius: Float) {
    val step = 1.dp.toPx()
    val glow = rgb(look.border)
    if (look.glow) {
        for (i in GLOW_STEPS downTo 1) {
            val grow = i * step
            val fade = 1f - (i - 1f) / GLOW_STEPS
            drawRoundRect(
                color = glow.copy(alpha = (ActionRoles.BLOOM_ALPHA * fade * fade).toFloat()),
                topLeft = Offset(-grow, -grow),
                size = Size(size.width + 2 * grow, size.height + 2 * grow),
                cornerRadius = CornerRadius(radius + grow),
                style = Stroke(step * 1.5f),
            )
        }
    }
    drawRoundRect(color = rgb(look.fill), cornerRadius = CornerRadius(radius))
    // Unknown state: a dashed border (Compose's `border` has no dash).
    if (look.dashed) {
        val width = look.borderWidth.dp.toPx()
        drawRoundRect(
            color = rgb(look.border),
            topLeft = Offset(width / 2, width / 2),
            size = Size(size.width - width, size.height - width),
            cornerRadius = CornerRadius(radius - width / 2),
            style = Stroke(width, pathEffect = PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 3.dp.toPx()))),
        )
    }
    if (look.glow) {
        for (i in 0 until GLOW_STEPS) {
            val inset = i * step + step / 2
            val fade = 1f - i.toFloat() / GLOW_STEPS
            drawRoundRect(
                color = glow.copy(alpha = (ActionRoles.INNER_GLOW_ALPHA * fade * fade).toFloat()),
                topLeft = Offset(inset, inset),
                size = Size(size.width - 2 * inset, size.height - 2 * inset),
                cornerRadius = CornerRadius((radius - inset).coerceAtLeast(0f)),
                style = Stroke(step),
            )
        }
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
                (!state.enabled || state.notSent != null) && state.note != null -> Text(state.note!!, fontSize = 10.sp, color = Amber, textAlign = TextAlign.Center)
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
 * (Confirm disabled). Each screen has a header row (the lock glyph and the
 * section title; the lock never takes a row of its own) and the buttons
 * filling the rest. Every screen on one face has the same two-column grid:
 * 2 x 3 where its rows hold two lines of a name (213 and 227 dp), else 2 x 2
 * (core `ActionGridArea`); names wrap at spaces, and only one that still
 * does not fit shrinks slightly. A short last screen has fewer, taller rows;
 * an odd last button spans both columns (full width, same row height);
 * a lone Abort is one large full-width button, not the whole screen. More actions, or the next section, are on the next screen
 * (vertical pager: rotary input or swipe). Nothing is drawn over anything
 * else (core `ActionsTabLayout`). Logic: core `actionGridPages`,
 * `ActionGridLayout`.
 *
 * The lock glyph shows the watch's Actions lock (core `ActionsLock`): a tap
 * while locked asks "Unlock actions?", a tap while unlocked locks at once.
 * It is a deliberate tap, never rotary input (that pages the grid).
 */
@Composable
fun ActionsTab(page: Page, ctx: PageActions, visible: Boolean) {
    var asking by remember { mutableStateOf(false) }
    LaunchedEffect(visible) { if (!visible) asking = false }
    if (asking) {
        return Box(Modifier.fillMaxSize().padding(horizontal = 24.dp, vertical = 30.dp)) {
            UnlockPanel(fill = true, unlock = {
                ctx.link.direct.unlockActions()
                asking = false
            }, cancel = { asking = false })
        }
    }
    val glyph: () -> Unit = { if (ctx.actionsUnlocked) ctx.link.direct.lockActions() else asking = true }
    ActionsTabGrid(page, ctx, visible, glyph)
}

/**
 * "Unlock actions?": one line on when it locks again, then Cancel and
 * Unlock. Shown by the lock glyph and by a locked button (which then opens
 * its confirm step).
 */
@Composable
private fun UnlockPanel(fill: Boolean, unlock: () -> Unit, cancel: () -> Unit) {
    Column(
        (if (fill) Modifier.fillMaxSize() else Modifier.fillMaxWidth())
            .background(PanelGrey, RoundedCornerShape(14.dp))
            .padding(6.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        LockGlyph(locked = true, color = ConfirmOrange, modifier = Modifier.size(16.dp))
        Text(ActionsLock.UNLOCK_TITLE, fontSize = 14.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center, maxLines = 1)
        Text(ActionsLock.UNLOCK_DETAIL, fontSize = 10.sp, color = Dim, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Spacer(Modifier.height(4.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Button(
                onClick = cancel,
                shape = RoundedCornerShape(16.dp),
                colors = ButtonDefaults.secondaryButtonColors(),
                modifier = Modifier.weight(1f).height(36.dp).semantics { contentDescription = "Cancel" },
            ) { Text("✕", fontSize = 14.sp) }
            Button(
                onClick = unlock,
                shape = RoundedCornerShape(16.dp),
                colors = ButtonDefaults.buttonColors(backgroundColor = ConfirmOrange, contentColor = Color.White),
                modifier = Modifier.weight(1.6f).height(36.dp),
            ) { Text(ActionsLock.UNLOCK_BUTTON, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1) }
        }
    }
}

/** A padlock drawn in [color]: closed while [locked], shackle open otherwise. */
@Composable
private fun LockGlyph(locked: Boolean, color: Color, modifier: Modifier) {
    Canvas(modifier) {
        val w = size.width
        val h = size.height
        val stroke = maxOf(1f, w * 0.12f)
        val bodyTop = h * 0.45f
        drawRoundRect(color, Offset(w * 0.1f, bodyTop), Size(w * 0.8f, h - bodyTop), CornerRadius(w * 0.12f))
        val shackleW = w * 0.5f
        val left = if (locked) (w - shackleW) / 2 else w * 0.45f
        drawArc(
            color, 180f, 180f, useCenter = false,
            topLeft = Offset(left, h * 0.08f), size = Size(shackleW, h * 0.55f), style = Stroke(stroke),
        )
        val legTop = h * 0.08f + h * 0.275f
        drawLine(color, Offset(left + shackleW, legTop), Offset(left + shackleW, bodyTop), stroke)
        if (locked) drawLine(color, Offset(left, legTop), Offset(left, bodyTop), stroke)
    }
}

/** The tab's lock glyph: orange and closed while locked, green and open while unlocked. */
@Composable
private fun LockButton(unlocked: Boolean, tap: () -> Unit) {
    Button(
        onClick = tap,
        shape = RoundedCornerShape(50),
        colors = ButtonDefaults.buttonColors(
            backgroundColor = (if (unlocked) Ok else ConfirmOrange).copy(alpha = 0.3f),
            contentColor = Color.White,
        ),
        modifier = Modifier.size(ActionsTabLayout.LOCK_SIZE.dp).semantics {
            contentDescription = if (unlocked) "Actions unlocked, tap to lock" else "Actions locked, tap to unlock"
        },
    ) {
        LockGlyph(locked = !unlocked, color = if (unlocked) Ok else ConfirmOrange, modifier = Modifier.size(12.dp))
    }
}

@Composable
private fun ActionsTabGrid(page: Page, ctx: PageActions, visible: Boolean, glyph: () -> Unit) {
    val size = LocalConfiguration.current.screenWidthDp.toDouble()
    val screens = actionGridPages(page.actions, ActionsTabLayout.area(size))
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
            ActionScreen(screens[index], screens.size, ctx, active = visible && pager.currentPage == index, glyph)
        }
    }
}

/**
 * One screen, inset to fit a round face (core `ActionsTabLayout.wear`): the
 * header row (lock glyph, then the section title and its position, cut short
 * to the face's width at that height), then the section's grid filling the
 * rest, down to just above the page dots or where the face closes in. The
 * Apple Watch puts its header beside the time; a round face has no room
 * there (core `ActionsTabLayout.headerBesideTime`), so the row stays under
 * TimeText, and "n/m" in it is the one page indicator (no vertical dots).
 */
@Composable
private fun ActionScreen(screen: ActionGridPage, count: Int, ctx: PageActions, active: Boolean, glyph: () -> Unit) {
    val size = LocalConfiguration.current.screenWidthDp.toDouble()
    Column(
        Modifier.fillMaxSize().padding(
            start = ActionTileMetrics.SCREEN_MARGIN.dp,
            end = ActionTileMetrics.SCREEN_MARGIN.dp,
            top = ActionTileMetrics.TAB_TOP_PADDING.dp,
            bottom = (size - ActionsTabLayout.gridBottom(size)).dp,
        ),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        val density = LocalDensity.current
        Row(
            Modifier.height(ActionTileMetrics.HEADER_HEIGHT.dp).widthIn(max = ActionsTabLayout.headerRoom(size).dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LockButton(ctx.actionsUnlocked, glyph)
            Spacer(Modifier.width(ActionsTabLayout.LOCK_GAP.dp))
            val title = ActionsTabLayout.screenTitle(screen, count)
            // The core's size for a title that is whole on one line (the
            // station's section labels all are: ActionLabelFitTest); in dp,
            // so the system font size never pushes it into the grid.
            val titleSize = ActionsTabLayout.TITLE_FONT_SIZE *
                (ActionsTabLayout.titleScale(title, size) ?: ActionsTabLayout.TITLE_MINIMUM_SCALE)
            BasicText(
                title,
                style = TextStyle(
                    color = Dim,
                    fontSize = with(density) { titleSize.dp.toSp() },
                    lineHeight = with(density) { ActionTileMetrics.TITLE_HEIGHT.dp.toSp() },
                    fontWeight = FontWeight.SemiBold,
                ),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                // Only a safety margin for a text measure a little off the estimate.
                autoSize = TextAutoSize.StepBased(
                    minFontSize = with(density) { (titleSize * 0.9).dp.toSp() },
                    maxFontSize = with(density) { titleSize.dp.toSp() },
                    stepSize = 0.25.sp,
                ),
            )
        }
        Spacer(Modifier.height(3.dp))
        ActionsGrid(
            screen.actions,
            ctx,
            active = active,
            shape = screen.shape,
            modifier = Modifier.fillMaxWidth().weight(1f),
        )
    }
}

private const val GRID_COLUMNS = ActionTileMetrics.COLUMNS
private val GRID_SPACING = ActionTileMetrics.SPACING.dp
private val LOCK_BADGE = 9.dp
private val LIST_ROW_HEIGHT = ActionTileMetrics.LIST_ROW_HEIGHT.dp

/** Rotary pixels per Actions screen. */
private const val ROTARY_PAGE_PX = 60f
