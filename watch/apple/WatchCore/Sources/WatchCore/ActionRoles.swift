import Foundation

// Actions button colours and looks. The colours are the one table the phone,
// the web app and Wear OS share, `watch/action-roles.json` (UI repo), copied
// below line for line: the phone's `tile_style_tests.rs` fails when a line
// drifts from that file (and prints the lines to paste), and
// `ActionRolesTests` reads the file again. Same rules as the Wear core
// `ActionRoles.kt` (docs/watch-companion.md "Button colours").

/// One colour role: colours as 0xRRGGBB, each list enabled fill, border and
/// text, then disabled (the same hue, dimmed) fill, border and text.
public struct ActionRole: Equatable {
    public let key: String
    /// Border width in points (Abort's is wider: the most prominent tile).
    public let borderWidth: Double
    public let dark: [UInt32]
    public let light: [UInt32]

    public init(key: String, borderWidth: Double, dark: [UInt32], light: [UInt32]) {
        self.key = key
        self.borderWidth = borderWidth
        self.dark = dark
        self.light = light
    }
}

public enum ActionRoles {
    public static let danger = "danger"
    public static let neutral = "neutral"

    // Brightness follows the output's state (`watch/action-roles.json`
    // `states`, dark themes: the watches use the dark table). Open: lit
    // from behind, the enabled fill mixed toward the border, a soft inner
    // glow and an outer bloom of the border colour. Closed: the enabled
    // fill mixed toward black. Unknown: that fill greyed (never open).
    // Disabled: the disabled colours greyed.
    public static let openFillMix = 0.2
    public static let innerGlowAlpha = 0.5
    public static let bloomAlpha = 0.6
    public static let closedDim = 0.35
    public static let unknownDesaturate = 0.6
    public static let disabledDesaturate = 0.5

    /// `watch/action-roles.json` `roles`, in its order.
    public static let all: [ActionRole] = [
        ActionRole(key: "danger", borderWidth: 2, dark: [0xC51E21, 0xFE655A, 0xFEEDEB, 0xC51E21, 0xFE655A, 0xFEEDEB], light: [0xCC2827, 0x94020D, 0xFFFBFA, 0xCC2827, 0x94020D, 0xFFFBFA]),
        ActionRole(key: "valve_dump", borderWidth: 1, dark: [0x6C3D56, 0xFDADD5, 0xFFECF5, 0x201018, 0x654555, 0xAD97A2], light: [0xDEA9C3, 0x953E6F, 0x381629, 0xFDF1F7, 0xD0B5C2, 0x7A656F]),
        ActionRole(key: "valve_vent", borderWidth: 1, dark: [0x5D3213, 0xF38E45, 0xFFEEE4, 0x211209, 0x664835, 0xAE9A8D], light: [0xEAB99A, 0xB2601E, 0x3A1A03, 0xFEF3EC, 0xD1B8A9, 0x7A675C]),
        ActionRole(key: "valve_pilot", borderWidth: 1, dark: [0x57430A, 0xB68D01, 0xF9F1DF, 0x1C1505, 0x5C4E2F, 0xA69E8A], light: [0xCCB785, 0x533F06, 0x2F2201, 0xF9F5EA, 0xC7BDA5, 0x736B58]),
        ActionRole(key: "valve_nitrogen", borderWidth: 1, dark: [0x055556, 0x06999B, 0xE0F7F7, 0x031A1A, 0x2B5859, 0x8AA5A4], light: [0x7ABFC0, 0x128B8D, 0x002A2B, 0xEAF8F8, 0xA5C5C5, 0x587171]),
        ActionRole(key: "valve_nitrous", borderWidth: 1, dark: [0x2D476F, 0xA0C6FE, 0xEAF2FF, 0x0D1624, 0x3F516B, 0x939FB2], light: [0x9FBCE7, 0x386BB6, 0x102441, 0xF0F6FF, 0xB0BFD5, 0x616D7E]),
        ActionRole(key: "fill_lines", borderWidth: 1, dark: [0x244721, 0x90E487, 0xE9F6E7, 0x0E190D, 0x40573D, 0x94A392], light: [0x9ABF96, 0x488C41, 0x112B0E, 0xF0F8EF, 0xB2C4AF, 0x627060]),
        ActionRole(key: "fill_sequence", borderWidth: 1, dark: [0x2B5F41, 0x53D08B, 0xE5F7EB, 0x0A1A10, 0x395844, 0x90A497], light: [0x9ED0AF, 0x056B3E, 0x032C17, 0xEEF8F1, 0xADC5B4, 0x5E7165]),
        ActionRole(key: "ignition", borderWidth: 1, dark: [0x563804, 0xFFCF8C, 0xFCF0E0, 0x1E1406, 0x604C30, 0xAA9C8A], light: [0xD1B185, 0x95650B, 0x331F01, 0xFBF4EA, 0xCBBBA5, 0x766A59]),
        ActionRole(key: "fc", borderWidth: 1, dark: [0x4F3F6B, 0x9E76DB, 0xF4EFFE, 0x181322, 0x544A67, 0xA19AAF], light: [0xCDBCED, 0x644394, 0x291C3C, 0xF7F3FE, 0xC1B9D1, 0x6E687B]),
        ActionRole(key: "av_bay", borderWidth: 1, dark: [0x603757, 0xC96BB5, 0xFDECF8, 0x1F111B, 0x61455B, 0xAB98A6], light: [0xDAACCE, 0x9B4D8B, 0x35182F, 0xFCF1F9, 0xCDB6C7, 0x776573]),
        ActionRole(key: "recovery", borderWidth: 1, dark: [0x064F3B, 0x139D78, 0xE3F8EE, 0x071A13, 0x33594A, 0x8DA59B], light: [0xA4E0C8, 0x034C38, 0x012C1F, 0xECF9F3, 0xA9C5B9, 0x5B7268]),
        ActionRole(key: "testing", borderWidth: 1, dark: [0x01485E, 0x02BDF1, 0xE1F6FF, 0x051920, 0x305665, 0x8CA3AD], light: [0x90CBE4, 0x1786AA, 0x012836, 0xEBF7FD, 0xA7C3CF, 0x5A7079]),
        ActionRole(key: "neutral", borderWidth: 1, dark: [0x363E48, 0xDCE6F2, 0xEAF3FF, 0x10171F, 0x49515B, 0x969FAB], light: [0xB9C3CF, 0x363E48, 0x1E252E, 0xEFF6FF, 0xB5BFCB, 0x646D78]),
    ]

    /// The role a button shows: the phone's (already resolved from the
    /// station's role or its section), else `danger` for Abort and `neutral`
    /// for anything else (an older phone sends none).
    public static func role(_ key: String?, abort: Bool) -> ActionRole {
        let fallback = abort ? danger : neutral
        return all.first(where: { $0.key == key }) ?? all.first(where: { $0.key == fallback })!
    }
}

/// How one action tile looks: colours (0xRRGGBB), border width, opacity and
/// what it carries besides its name.
public struct ActionTileLook: Equatable {
    public var fill: UInt32
    public var border: UInt32
    public var text: UInt32
    public var borderWidth: Double
    /// 1, or a slight dim while the Actions lock holds the button.
    public var opacity: Double
    /// Lit (output confirmed on/open, sequence running or done): lit from
    /// behind, `fill` already the brighter lit fill; the view adds a soft
    /// inner glow (`ActionRoles.innerGlowAlpha`) and an outer bloom
    /// (`ActionRoles.bloomAlpha`) in the border colour. No ring.
    public var glow: Bool
    /// Unknown state (nothing confirmed the output): a dashed border.
    public var dashed: Bool
    /// The lock glyph (the Actions lock, not the station, holds it).
    public var lockBadge: Bool
    /// The phone's state badge ("Complete", "Unconfirmed", "Disabled", ...).
    public var badge: String?
}

/// The watch's Actions lock dims a held button this much (opacity), keeping
/// its role colour and its enabled look underneath, so locked never looks
/// like disabled.
public let actionLockedOpacity = 0.8

/// The one rule for a tile's look (the phone's `tile_style::state_look`
/// plus the watch's lock): brightness follows the output's state (`active`
/// or the phone's `output`: `open`, `closed`, `unknown`): open lit from
/// behind whatever the permissions, a disabled button that is not open
/// (`state` neither enabled nor locked) its role's disabled colours greyed,
/// closed the enabled fill dimmed, unknown that fill greyed with a dashed
/// border, a plain command its enabled colours. Locked keeps its state's
/// colours with the lock and 0.8 opacity, never the disabled look. Abort
/// (`danger`) never dims and keeps its wider border. Watches use the dark
/// table (`light` false).
public func actionTileLook(role: ActionRole, state: ActionButtonState, active: Bool, badge: String?,
                           output: String? = nil, light: Bool = false) -> ActionTileLook {
    let danger = role.key == ActionRoles.danger
    let usable = danger || state.enabled || state.locked
    let colours = light ? role.light : role.dark
    let locked = state.locked && !danger
    // The output's state (the phone's `tile_style::state_look`): lit (`active`)
    // wins, then the phone's `output`; an older phone sends only `active`.
    let open = active || output == "open"
    var fill = colours[0], border = colours[1], text = colours[2]
    var dashed = false
    if danger {
        // Abort never dims.
    } else if open {
        fill = actionMix(colours[0], colours[1], ActionRoles.openFillMix)
    } else if !usable {
        let t = ActionRoles.disabledDesaturate
        fill = actionDesaturate(colours[3], t)
        border = actionDesaturate(colours[4], t)
        text = actionDesaturate(colours[5], t)
    } else if output == "closed" || output == "unknown" {
        fill = actionMix(colours[0], light ? 0xFFFFFF : 0x000000, ActionRoles.closedDim)
        if output == "unknown" {
            fill = actionDesaturate(fill, ActionRoles.unknownDesaturate)
            dashed = true
        }
    }
    return ActionTileLook(fill: fill, border: border, text: text,
                          borderWidth: role.borderWidth,
                          opacity: locked ? actionLockedOpacity : 1,
                          glow: open, dashed: dashed, lockBadge: locked,
                          badge: badge.flatMap { $0.isEmpty ? nil : $0 })
}

/// `a` mixed `t` of the way toward `b` in sRGB (0xRRGGBB; the phone's
/// `tile_style::mix`).
public func actionMix(_ a: UInt32, _ b: UInt32, _ t: Double) -> UInt32 {
    func channel(_ shift: UInt32) -> UInt32 {
        let x = Double((a >> shift) & 0xFF), y = Double((b >> shift) & 0xFF)
        return UInt32((x + (y - x) * t).rounded()) << shift
    }
    return channel(16) | channel(8) | channel(0)
}

/// `colour` mixed `t` of the way toward its grey (0.299 R + 0.587 G +
/// 0.114 B; the phone's `tile_style::desaturate`).
public func actionDesaturate(_ colour: UInt32, _ t: Double) -> UInt32 {
    let r = Double((colour >> 16) & 0xFF), g = Double((colour >> 8) & 0xFF), b = Double(colour & 0xFF)
    let grey = UInt32((0.299 * r + 0.587 * g + 0.114 * b).rounded())
    return actionMix(colour, grey << 16 | grey << 8 | grey, t)
}

/// WCAG relative luminance of 0xRRGGBB (for the tests and anyone checking a look).
public func actionColourLuminance(_ rgb: UInt32) -> Double {
    func channel(_ v: UInt32) -> Double {
        let c = Double(v & 0xFF) / 255
        return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
    }
    return 0.2126 * channel(rgb >> 16) + 0.7152 * channel(rgb >> 8) + 0.0722 * channel(rgb)
}

/// WCAG contrast ratio of two 0xRRGGBB colours.
public func actionColourContrast(_ a: UInt32, _ b: UInt32) -> Double {
    let (la, lb) = (actionColourLuminance(a), actionColourLuminance(b))
    return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)
}
