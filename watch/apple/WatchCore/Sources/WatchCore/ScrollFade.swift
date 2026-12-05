import Foundation

/// The bottom edge of every scrolling watch list (docs/watch-companion.md
/// "Scrolling lists"): the last `fadeHeight` points above the page dots (or
/// the screen edge) fade the content out instead of cutting the last
/// visible row through its text, and the list scrolls that much further so
/// its last row can come out of the fade. One rule for the Dashboard, Data,
/// Settings and Search tabs and the items pages; the Wear app's lists use
/// the same numbers (`scroll_fade` vectors, Kotlin `ScrollFade`).
public enum ScrollFade {
    /// Height of the fade at the bottom of a list (points / dp).
    public static let fadeHeight = 12.0

    /// The fade of a list `height` high: never more than half of it.
    public static func fade(height: Double) -> Double {
        guard height.isFinite, height > 0 else { return 0 }
        return min(fadeHeight, height / 2)
    }

    /// Where the opaque part of the mask ends, as a fraction of `height`
    /// (the gradient stop); 1 for an empty list.
    public static func opaqueUntil(height: Double) -> Double {
        guard height.isFinite, height > 0 else { return 1 }
        return (height - fade(height: height)) / height
    }

    /// Opacity of the content `y` points below the top of a list `height`
    /// high: 1 above the fade, falling linearly to 0 at the bottom edge.
    public static func opacity(y: Double, height: Double) -> Double {
        let fade = fade(height: height)
        guard fade > 0 else { return 1 }
        let start = height - fade
        if y <= start { return 1 }
        return max(0, (height - y) / fade)
    }
}
