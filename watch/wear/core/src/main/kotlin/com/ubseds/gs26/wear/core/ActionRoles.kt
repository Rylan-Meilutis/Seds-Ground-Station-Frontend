package com.ubseds.gs26.wear.core

import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

// Actions button colours and looks. The colours are the one table the phone,
// the web app and the Apple Watch share, `watch/action-roles.json` (UI repo),
// copied below line for line: the phone's `tile_style_tests.rs` fails when a
// line drifts from that file (and prints the lines to paste), and
// `ActionRolesTest` reads the file again. Same rules as the Apple WatchCore
// `ActionRoles.swift` (docs/watch-companion.md "Button colours").

/**
 * One colour role: colours as 0xRRGGBB, each array enabled fill, border and
 * text, then disabled (the same hue, dimmed) fill, border and text.
 * [borderWidth] in dp (Abort's is wider: the most prominent tile).
 */
class ActionRole(val key: String, val borderWidth: Int, val dark: IntArray, val light: IntArray)

object ActionRoles {
    const val DANGER = "danger"
    const val NEUTRAL = "neutral"

    // Brightness follows the output's state (`watch/action-roles.json`
    // `states`, dark themes: the watches use the dark table). Open: lit
    // from behind, the enabled fill mixed toward the border, a soft inner
    // glow and an outer bloom of the border colour. Closed: the enabled
    // fill mixed toward black. Unknown: that fill greyed (never open).
    // Disabled: the disabled colours greyed.
    const val OPEN_FILL_MIX = 0.2
    const val INNER_GLOW_ALPHA = 0.5
    const val BLOOM_ALPHA = 0.6
    const val CLOSED_DIM = 0.35
    const val UNKNOWN_DESATURATE = 0.6
    const val DISABLED_DESATURATE = 0.5

    /** `watch/action-roles.json` `roles`, in its order. */
    val all: List<ActionRole> = listOf(
        ActionRole("danger", 2, dark = intArrayOf(0xC51E21, 0xFE655A, 0xFEEDEB, 0xC51E21, 0xFE655A, 0xFEEDEB), light = intArrayOf(0xCC2827, 0x94020D, 0xFFFBFA, 0xCC2827, 0x94020D, 0xFFFBFA)),
        ActionRole("valve_dump", 1, dark = intArrayOf(0x6C3D56, 0xFDADD5, 0xFFECF5, 0x201018, 0x654555, 0xAD97A2), light = intArrayOf(0xDEA9C3, 0x953E6F, 0x381629, 0xFDF1F7, 0xD0B5C2, 0x7A656F)),
        ActionRole("valve_vent", 1, dark = intArrayOf(0x5D3213, 0xF38E45, 0xFFEEE4, 0x211209, 0x664835, 0xAE9A8D), light = intArrayOf(0xEAB99A, 0xB2601E, 0x3A1A03, 0xFEF3EC, 0xD1B8A9, 0x7A675C)),
        ActionRole("valve_pilot", 1, dark = intArrayOf(0x57430A, 0xB68D01, 0xF9F1DF, 0x1C1505, 0x5C4E2F, 0xA69E8A), light = intArrayOf(0xCCB785, 0x533F06, 0x2F2201, 0xF9F5EA, 0xC7BDA5, 0x736B58)),
        ActionRole("valve_nitrogen", 1, dark = intArrayOf(0x055556, 0x06999B, 0xE0F7F7, 0x031A1A, 0x2B5859, 0x8AA5A4), light = intArrayOf(0x7ABFC0, 0x128B8D, 0x002A2B, 0xEAF8F8, 0xA5C5C5, 0x587171)),
        ActionRole("valve_nitrous", 1, dark = intArrayOf(0x2D476F, 0xA0C6FE, 0xEAF2FF, 0x0D1624, 0x3F516B, 0x939FB2), light = intArrayOf(0x9FBCE7, 0x386BB6, 0x102441, 0xF0F6FF, 0xB0BFD5, 0x616D7E)),
        ActionRole("fill_lines", 1, dark = intArrayOf(0x244721, 0x90E487, 0xE9F6E7, 0x0E190D, 0x40573D, 0x94A392), light = intArrayOf(0x9ABF96, 0x488C41, 0x112B0E, 0xF0F8EF, 0xB2C4AF, 0x627060)),
        ActionRole("fill_sequence", 1, dark = intArrayOf(0x2B5F41, 0x53D08B, 0xE5F7EB, 0x0A1A10, 0x395844, 0x90A497), light = intArrayOf(0x9ED0AF, 0x056B3E, 0x032C17, 0xEEF8F1, 0xADC5B4, 0x5E7165)),
        ActionRole("ignition", 1, dark = intArrayOf(0x563804, 0xFFCF8C, 0xFCF0E0, 0x1E1406, 0x604C30, 0xAA9C8A), light = intArrayOf(0xD1B185, 0x95650B, 0x331F01, 0xFBF4EA, 0xCBBBA5, 0x766A59)),
        ActionRole("fc", 1, dark = intArrayOf(0x4F3F6B, 0x9E76DB, 0xF4EFFE, 0x181322, 0x544A67, 0xA19AAF), light = intArrayOf(0xCDBCED, 0x644394, 0x291C3C, 0xF7F3FE, 0xC1B9D1, 0x6E687B)),
        ActionRole("av_bay", 1, dark = intArrayOf(0x603757, 0xC96BB5, 0xFDECF8, 0x1F111B, 0x61455B, 0xAB98A6), light = intArrayOf(0xDAACCE, 0x9B4D8B, 0x35182F, 0xFCF1F9, 0xCDB6C7, 0x776573)),
        ActionRole("recovery", 1, dark = intArrayOf(0x064F3B, 0x139D78, 0xE3F8EE, 0x071A13, 0x33594A, 0x8DA59B), light = intArrayOf(0xA4E0C8, 0x034C38, 0x012C1F, 0xECF9F3, 0xA9C5B9, 0x5B7268)),
        ActionRole("testing", 1, dark = intArrayOf(0x01485E, 0x02BDF1, 0xE1F6FF, 0x051920, 0x305665, 0x8CA3AD), light = intArrayOf(0x90CBE4, 0x1786AA, 0x012836, 0xEBF7FD, 0xA7C3CF, 0x5A7079)),
        ActionRole("neutral", 1, dark = intArrayOf(0x363E48, 0xDCE6F2, 0xEAF3FF, 0x10171F, 0x49515B, 0x969FAB), light = intArrayOf(0xB9C3CF, 0x363E48, 0x1E252E, 0xEFF6FF, 0xB5BFCB, 0x646D78)),
    )

    /**
     * The role a button shows: the phone's (already resolved from the
     * station's role or its section), else `danger` for Abort and `neutral`
     * for anything else (an older phone sends none).
     */
    fun role(key: String?, abort: Boolean): ActionRole =
        all.firstOrNull { it.key == key } ?: all.first { it.key == if (abort) DANGER else NEUTRAL }
}

/** How one action tile looks: colours (0xRRGGBB), border width (dp), opacity and what it carries besides its name. */
data class ActionTileLook(
    val fill: Int,
    val border: Int,
    val text: Int,
    val borderWidth: Int,
    /** 1, or a slight dim while the Actions lock holds the button. */
    val opacity: Double,
    /**
     * Lit (output confirmed on/open, sequence running or done): lit from
     * behind, [fill] already the brighter lit fill; the view adds a soft
     * inner glow ([ActionRoles.INNER_GLOW_ALPHA]) and an outer bloom
     * ([ActionRoles.BLOOM_ALPHA]) in the border colour. No ring.
     */
    val glow: Boolean,
    /** Unknown state (nothing confirmed the output): a dashed border. */
    val dashed: Boolean,
    /** The lock glyph (the Actions lock, not the station, holds it). */
    val lockBadge: Boolean,
    /** The phone's state badge ("Complete", "Unconfirmed", "Disabled", ...). */
    val badge: String?,
)

/** The watch's Actions lock dims a held button this much, keeping its role colour and enabled look underneath. */
const val ACTION_LOCKED_OPACITY = 0.8

/**
 * The one rule for a tile's look (the phone's `tile_style::state_look`
 * plus the watch's lock): brightness follows the output's state ([active]
 * or the phone's [output]: `open`, `closed`, `unknown`): open lit from
 * behind whatever the permissions, a disabled button that is not open its
 * role's disabled colours greyed, closed the enabled fill dimmed, unknown
 * that fill greyed with a dashed border, a plain command its enabled
 * colours. Locked keeps its state's colours with the lock and 0.8 opacity,
 * never the disabled look. Abort (`danger`) never dims and keeps its wider
 * border. Watches use the dark table.
 */
fun actionTileLook(
    role: ActionRole,
    state: ActionButtonState,
    active: Boolean,
    badge: String?,
    output: String? = null,
    light: Boolean = false,
): ActionTileLook {
    val danger = role.key == ActionRoles.DANGER
    val usable = danger || state.enabled || state.locked
    val colours = if (light) role.light else role.dark
    val locked = state.locked && !danger
    // The output's state (the phone's `tile_style::state_look`): lit (`active`)
    // wins, then the phone's `output`; an older phone sends only `active`.
    val open = active || output == "open"
    var fill = colours[0]
    var border = colours[1]
    var text = colours[2]
    var dashed = false
    when {
        danger -> Unit // Abort never dims.
        open -> fill = actionMix(colours[0], colours[1], ActionRoles.OPEN_FILL_MIX)
        !usable -> {
            val t = ActionRoles.DISABLED_DESATURATE
            fill = actionDesaturate(colours[3], t)
            border = actionDesaturate(colours[4], t)
            text = actionDesaturate(colours[5], t)
        }
        output == "closed" || output == "unknown" -> {
            fill = actionMix(colours[0], if (light) 0xFFFFFF else 0x000000, ActionRoles.CLOSED_DIM)
            if (output == "unknown") {
                fill = actionDesaturate(fill, ActionRoles.UNKNOWN_DESATURATE)
                dashed = true
            }
        }
    }
    return ActionTileLook(
        fill = fill,
        border = border,
        text = text,
        borderWidth = role.borderWidth,
        opacity = if (locked) ACTION_LOCKED_OPACITY else 1.0,
        glow = open,
        dashed = dashed,
        lockBadge = locked,
        badge = badge?.takeIf { it.isNotEmpty() },
    )
}

/** [a] mixed [t] of the way toward [b] in sRGB (0xRRGGBB; the phone's `tile_style::mix`). */
fun actionMix(a: Int, b: Int, t: Double): Int {
    fun channel(shift: Int): Int {
        val x = (a shr shift) and 0xFF
        val y = (b shr shift) and 0xFF
        return Math.round(x + (y - x) * t).toInt() shl shift
    }
    return channel(16) or channel(8) or channel(0)
}

/** [colour] mixed [t] of the way toward its grey (0.299 R + 0.587 G + 0.114 B; the phone's `tile_style::desaturate`). */
fun actionDesaturate(colour: Int, t: Double): Int {
    val r = (colour shr 16) and 0xFF
    val g = (colour shr 8) and 0xFF
    val b = colour and 0xFF
    val grey = Math.round(0.299 * r + 0.587 * g + 0.114 * b).toInt()
    return actionMix(colour, (grey shl 16) or (grey shl 8) or grey, t)
}

/** WCAG relative luminance of 0xRRGGBB. */
fun actionColourLuminance(rgb: Int): Double {
    fun channel(v: Int): Double {
        val c = (v and 0xFF) / 255.0
        return if (c <= 0.04045) c / 12.92 else ((c + 0.055) / 1.055).pow(2.4)
    }
    return 0.2126 * channel(rgb shr 16) + 0.7152 * channel(rgb shr 8) + 0.0722 * channel(rgb)
}

/** WCAG contrast ratio of two 0xRRGGBB colours. */
fun actionColourContrast(a: Int, b: Int): Double {
    val la = actionColourLuminance(a)
    val lb = actionColourLuminance(b)
    return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)
}
