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
    /** Lit (output confirmed on/open, sequence running or done): an inner ring in the border colour. */
    val ring: Boolean,
    /** The lock glyph (the Actions lock, not the station, holds it). */
    val lockBadge: Boolean,
    /** The phone's state badge ("Complete", "Unconfirmed", "Disabled", ...). */
    val badge: String?,
)

/** The watch's Actions lock dims a held button this much, keeping its role colour and enabled look underneath. */
const val ACTION_LOCKED_OPACITY = 0.8

/**
 * The one rule for a tile's look (the phone's `tile_style::card_style` plus
 * the watch's lock): the role's full colours when the button is enabled
 * once unlocked ([ActionButtonState.enabled], or [ActionButtonState.locked]),
 * the same hue dimmed when disabled. Abort (`danger`) never looks disabled
 * or locked and keeps its wider border. Watches use the dark table.
 */
fun actionTileLook(role: ActionRole, state: ActionButtonState, active: Boolean, badge: String?, light: Boolean = false): ActionTileLook {
    val danger = role.key == ActionRoles.DANGER
    val usable = danger || state.enabled || state.locked
    val colours = if (light) role.light else role.dark
    val base = if (usable) 0 else 3
    val locked = state.locked && !danger
    return ActionTileLook(
        fill = colours[base],
        border = colours[base + 1],
        text = colours[base + 2],
        borderWidth = role.borderWidth + if (active) 1 else 0,
        opacity = if (locked) ACTION_LOCKED_OPACITY else 1.0,
        ring = active,
        lockBadge = locked,
        badge = badge?.takeIf { it.isNotEmpty() },
    )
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
