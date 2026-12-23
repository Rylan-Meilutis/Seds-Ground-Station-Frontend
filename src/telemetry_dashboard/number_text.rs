//! Numbers as people read them: thousands separated by commas ("10,007"),
//! a fixed count of decimals, and a real minus sign. Units and rounding stay
//! with the caller.

/// `x` with `decimals` decimals and its thousands grouped: "10,007",
/// "1,234.5", "−3,048" ("—" when not finite).
pub(crate) fn grouped(x: f64, decimals: usize) -> String {
    if !x.is_finite() {
        return "—".into();
    }
    let text = format!("{:.decimals$}", x.abs());
    let (int, frac) = match text.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (text.as_str(), None),
    };
    let mut out = String::with_capacity(text.len() + int.len() / 3 + 1);
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(f);
    }
    // A value that rounds to zero has no sign.
    if x < 0.0 && out.chars().any(|c| c.is_ascii_digit() && c != '0') {
        out.insert(0, '−');
    }
    out
}

/// As [`grouped`] with its sign always shown: "+1,234", "−48", "0".
pub(crate) fn signed(x: f64, decimals: usize) -> String {
    let g = grouped(x, decimals);
    if g.starts_with('−') || g == "—" || !g.chars().any(|c| c.is_ascii_digit() && c != '0') {
        g
    } else {
        format!("+{g}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_are_grouped_and_decimals_kept() {
        assert_eq!(grouped(10_007.0, 0), "10,007");
        assert_eq!(grouped(999.4, 0), "999");
        assert_eq!(grouped(999.6, 0), "1,000");
        assert_eq!(grouped(1_234_567.891, 2), "1,234,567.89");
        assert_eq!(grouped(-3_048.0, 0), "−3,048");
        assert_eq!(grouped(-0.2, 0), "0");
        assert_eq!(grouped(f64::NAN, 0), "—");
        assert_eq!(signed(328.0, 0), "+328");
        assert_eq!(signed(-1_200.0, 0), "−1,200");
        assert_eq!(signed(0.3, 0), "0");
    }
}
