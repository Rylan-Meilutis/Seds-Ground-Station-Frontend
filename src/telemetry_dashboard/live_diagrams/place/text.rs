//! Text metrics and fitting: how wide a text is drawn (a measured table
//! of the widest common UI face), fixed lines, reserved slots for changing
//! text, and fitting a text to its room.
use super::*;

/// Glyph advance widths (thousandths of an em) of the widest common UI face
/// (Noto Sans, measured in Chromium) for ASCII 32..=126, regular and bold.
pub(super) const REGULAR: [u16; 95] = [
    260, 269, 408, 646, 572, 831, 732, 225, 300, 300, 551, 572, 268, 322, 268, 372, 572, 572, 572,
    572, 572, 572, 572, 572, 572, 572, 268, 268, 572, 572, 572, 434, 899, 639, 650, 632, 730, 556,
    519, 728, 741, 339, 273, 619, 524, 907, 760, 781, 605, 781, 622, 549, 536, 731, 600, 930, 586,
    566, 572, 329, 372, 329, 572, 444, 281, 561, 595, 460, 595, 524, 344, 615, 618, 258, 258, 534,
    258, 935, 618, 565, 595, 595, 413, 479, 361, 618, 508, 786, 529, 510, 470, 380, 551, 380, 572,
];
pub(super) const BOLD: [u16; 95] = [
    260, 282, 479, 646, 572, 902, 750, 266, 339, 339, 542, 572, 285, 320, 281, 415, 572, 572, 572,
    572, 572, 572, 572, 572, 572, 572, 281, 285, 572, 572, 572, 477, 898, 692, 665, 642, 732, 560,
    549, 724, 765, 389, 331, 664, 559, 943, 813, 791, 621, 791, 656, 551, 557, 756, 650, 967, 670,
    626, 579, 331, 415, 331, 572, 411, 365, 599, 612, 496, 612, 557, 387, 632, 650, 299, 298, 620,
    298, 975, 650, 585, 612, 612, 447, 502, 434, 650, 571, 856, 578, 571, 493, 394, 551, 394, 572,
];
/// Head room over the table for other faces (San Francisco, Segoe UI, Roboto
/// are narrower) and for glyph advances rounded up to whole device pixels
/// when a phone draws the diagram small.
pub(crate) const WIDTH_MARGIN: f32 = 1.09;
/// Ink above and below the baseline, in ems (accented capitals, descenders).
pub(crate) const ASCENT: f32 = 0.76;
pub(crate) const DESCENT: f32 = 0.24;
/// Clear space the placement keeps around text.
pub(super) const GAP: f32 = 2.0;

pub(super) fn glyph(c: char, bold: bool) -> f32 {
    let code = c as u32;
    if (32..127).contains(&code) {
        let table = if bold { &BOLD } else { &REGULAR };
        return f32::from(table[(code - 32) as usize]) / 1000.0;
    }
    match c {
        '≈' => 0.55,
        '·' => 0.29,
        '°' => 0.43,
        '×' | '−' | '±' => 0.58,
        'Δ' => 0.68,
        '…' => 0.86,
        'µ' => 0.66,
        '²' | '³' => 0.4,
        _ => 1.0,
    }
}

/// The kinds of text a diagram draws: CSS class, size and weight (`render::CSS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Style {
    Frame,
    NodeLabel,
    NodeSub,
    Status,
    ValveLabel,
    ValveState,
    Actuator,
    ReadingLabel,
    ReadingValue,
    EdgeLabel,
}

impl Style {
    pub(crate) fn class(self) -> &'static str {
        match self {
            Style::Frame => "pid-frame-label",
            Style::NodeLabel => "pid-node-label",
            Style::NodeSub | Style::Actuator => "pid-node-sub",
            Style::Status => "pid-node-age",
            Style::ValveLabel => "pid-valve-label",
            Style::ValveState => "pid-valve-state",
            Style::ReadingLabel => "pid-reading-label",
            Style::ReadingValue => "pid-reading-value",
            Style::EdgeLabel => "pid-edge-label",
        }
    }
    /// Size in view-box units; broadcast size draws names and values larger.
    pub(crate) fn size(self, program: bool) -> f32 {
        match (self, program) {
            (Style::Frame, _) => 13.0,
            (Style::NodeLabel, false) => 14.0,
            (Style::NodeLabel, true) => 16.0,
            (Style::ValveLabel, _) => 12.0,
            (Style::ReadingValue, false) => 17.0,
            (Style::ReadingValue, true) => 21.0,
            _ => 11.0,
        }
    }
    pub(super) fn bold(self) -> bool {
        matches!(
            self,
            Style::NodeLabel | Style::ValveLabel | Style::ValveState | Style::ReadingValue
        )
    }
    /// The smallest size [`fit`] draws this text at.
    pub(super) fn min_size(self, size: f32) -> f32 {
        (size * 0.75).max(9.0)
    }
}

/// Estimated advance width of `text` (never below what the widest common face draws).
pub(crate) fn text_width(text: &str, style: Style, size: f32) -> f32 {
    let bold = style.bold();
    let ems: f32 = if style == Style::Frame {
        // Upper case with .04em letter spacing.
        text.chars()
            .flat_map(char::to_uppercase)
            .map(|c| glyph(c, bold) + 0.04)
            .sum()
    } else {
        // Valve states: .03em letter spacing.
        let spacing = if style == Style::ValveState {
            0.03
        } else {
            0.0
        };
        text.chars().map(|c| glyph(c, bold) + spacing).sum()
    };
    ems * size * WIDTH_MARGIN
}

pub(super) fn line_step(size: f32) -> f32 {
    (size * 1.2).round()
}

/// One line of fixed text.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Line {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub anchor: Anchor,
    pub style: Style,
    pub size: f32,
    pub w: f32,
}

impl Line {
    pub(super) fn new(text: &str, x: f32, y: f32, anchor: Anchor, style: Style, size: f32) -> Self {
        Line {
            text: text.to_string(),
            x,
            y,
            anchor,
            style,
            size,
            w: text_width(text, style, size),
        }
    }
    pub(crate) fn rect(&self) -> Rect {
        let x0 = anchored_x0(self.x, self.w, self.anchor);
        Rect::new(
            x0,
            self.y - ASCENT * self.size,
            x0 + self.w,
            self.y + DESCENT * self.size,
        )
    }
}

/// Room reserved for text that changes (a value, a valve state, a node
/// status): `lines` lines of at most `w` from the baseline `y`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Slot {
    pub x: f32,
    pub y: f32,
    pub anchor: Anchor,
    pub style: Style,
    pub size: f32,
    pub w: f32,
    pub lines: usize,
}

impl Slot {
    pub(crate) fn rect(&self) -> Rect {
        let x0 = anchored_x0(self.x, self.w, self.anchor);
        Rect::new(
            x0,
            self.y - ASCENT * self.size,
            x0 + self.w,
            self.y + line_step(self.size) * (self.lines.max(1) - 1) as f32 + DESCENT * self.size,
        )
    }
    pub(crate) fn step(&self) -> f32 {
        line_step(self.size)
    }
}

/// A text fitted to its room.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fitted {
    pub lines: Vec<String>,
    pub size: f32,
    /// Shortened: the full text belongs in a tooltip.
    pub cut: bool,
    /// Drawn smaller or wrapped (not shortened).
    pub changed: bool,
}

pub(super) fn wrap(
    text: &str,
    style: Style,
    size: f32,
    w: f32,
    max_lines: usize,
) -> Option<Vec<String>> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if text_width(word, style, size) > w {
            return None;
        }
        match lines.last_mut() {
            Some(last) if text_width(&format!("{last} {word}"), style, size) <= w => {
                last.push(' ');
                last.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
        if lines.len() > max_lines {
            return None;
        }
    }
    Some(lines)
}

pub(super) fn shorten(text: &str, style: Style, size: f32, w: f32) -> String {
    let chars: Vec<char> = text.chars().collect();
    for keep in (0..chars.len()).rev() {
        let head: String = chars[..keep].iter().collect();
        let candidate = format!("{}…", head.trim_end());
        if text_width(&candidate, style, size) <= w {
            return candidate;
        }
    }
    "…".into()
}

/// Fits `text` into `max_lines` lines of `w`: as it is, wrapped, smaller
/// (down to three quarters, wrapped if need be), and only then shortened.
pub(crate) fn fit_text(text: &str, style: Style, size: f32, w: f32, max_lines: usize) -> Fitted {
    let max_lines = max_lines.max(1);
    if text_width(text, style, size) <= w {
        return Fitted {
            lines: vec![text.to_string()],
            size,
            cut: false,
            changed: false,
        };
    }
    let min = style.min_size(size);
    let mut s = size;
    while s >= min - 0.01 {
        if text_width(text, style, s) <= w {
            return Fitted {
                lines: vec![text.to_string()],
                size: s,
                cut: false,
                changed: true,
            };
        }
        if max_lines > 1
            && let Some(lines) = wrap(text, style, s, w, max_lines)
        {
            return Fitted {
                lines,
                size: s,
                cut: false,
                changed: true,
            };
        }
        s -= 0.5;
    }
    Fitted {
        lines: vec![shorten(text, style, min, w)],
        size: min,
        cut: true,
        changed: true,
    }
}

/// Fits a changing text into its slot (run when the text changes).
pub(crate) fn fit(text: &str, slot: &Slot) -> Fitted {
    fit_text(text, slot.style, slot.size, slot.w, slot.lines)
}
