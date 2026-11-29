//! Theme presets, contrast normalization and the window theme.
use super::*;

pub(crate) fn builtin_theme_presets() -> &'static [layout::ThemePresetDefinition] {
    &BUILTIN_THEME_CATALOG.presets
}

pub(in crate::telemetry_dashboard) fn parse_hex_color(value: &str) -> Option<(u8, u8, u8)> {
    let raw = value.trim().trim_start_matches('#');
    match raw.len() {
        6 => {
            let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
            let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
            let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
            Some((r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
            let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
            let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
            Some((r, g, b))
        }
        _ => None,
    }
}

pub(in crate::telemetry_dashboard) fn color_to_hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub(in crate::telemetry_dashboard) fn mix_color(
    (r, g, b): (u8, u8, u8),
    target: (u8, u8, u8),
    amount: f64,
) -> (u8, u8, u8) {
    let blend = |from: u8, to: u8| -> u8 {
        let value = from as f64 + (to as f64 - from as f64) * amount;
        value.round().clamp(0.0, 255.0) as u8
    };
    (blend(r, target.0), blend(g, target.1), blend(b, target.2))
}

pub(in crate::telemetry_dashboard) fn relative_luminance((r, g, b): (u8, u8, u8)) -> f64 {
    let channel = |value: u8| -> f64 {
        let srgb = value as f64 / 255.0;
        if srgb <= 0.04045 {
            srgb / 12.92
        } else {
            ((srgb + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

pub(in crate::telemetry_dashboard) fn contrast_ratio(
    foreground: (u8, u8, u8),
    background: (u8, u8, u8),
) -> f64 {
    let fg = relative_luminance(foreground);
    let bg = relative_luminance(background);
    let (lighter, darker) = if fg >= bg { (fg, bg) } else { (bg, fg) };
    (lighter + 0.05) / (darker + 0.05)
}

pub(in crate::telemetry_dashboard) fn ensure_text_contrast(
    foreground: &str,
    background: &str,
    minimum: f64,
) -> String {
    let Some(fg) = parse_hex_color(foreground) else {
        return foreground.to_string();
    };
    let Some(bg) = parse_hex_color(background) else {
        return foreground.to_string();
    };
    if contrast_ratio(fg, bg) >= minimum {
        return color_to_hex(fg);
    }

    let bg_luminance = relative_luminance(bg);
    let target = if bg_luminance > 0.4 {
        (0_u8, 0_u8, 0_u8)
    } else {
        (255_u8, 255_u8, 255_u8)
    };
    let mut best = fg;
    for step in 1..=20 {
        let amount = step as f64 / 20.0;
        let candidate = mix_color(fg, target, amount);
        if contrast_ratio(candidate, bg) >= minimum {
            best = candidate;
            break;
        }
        best = candidate;
    }
    color_to_hex(best)
}

pub(in crate::telemetry_dashboard) fn ensure_surface_separation(
    color: &str,
    against: &str,
    minimum: f64,
) -> String {
    let Some(base) = parse_hex_color(color) else {
        return color.to_string();
    };
    let Some(other) = parse_hex_color(against) else {
        return color.to_string();
    };
    if contrast_ratio(base, other) >= minimum {
        return color_to_hex(base);
    }

    let toward_dark = (0_u8, 0_u8, 0_u8);
    let toward_light = (255_u8, 255_u8, 255_u8);
    let mut best = base;
    for step in 1..=24 {
        let amount = step as f64 / 24.0;
        let dark_candidate = mix_color(base, toward_dark, amount);
        if contrast_ratio(dark_candidate, other) >= minimum {
            return color_to_hex(dark_candidate);
        }
        let light_candidate = mix_color(base, toward_light, amount);
        if contrast_ratio(light_candidate, other) >= minimum {
            return color_to_hex(light_candidate);
        }
        best = if contrast_ratio(light_candidate, other) > contrast_ratio(dark_candidate, other) {
            light_candidate
        } else {
            dark_candidate
        };
    }
    color_to_hex(best)
}

pub(in crate::telemetry_dashboard) fn normalize_theme_for_contrast(
    theme: &layout::ThemeConfig,
) -> layout::ThemeConfig {
    let mut out = theme.clone();
    out.panel_background =
        ensure_surface_separation(&out.panel_background, &out.app_background, 1.08);
    out.panel_background_alt =
        ensure_surface_separation(&out.panel_background_alt, &out.panel_background, 1.12);
    out.tab_shell_background =
        ensure_surface_separation(&out.tab_shell_background, &out.app_background, 1.08);
    out.tab_shell_border =
        ensure_surface_separation(&out.tab_shell_border, &out.tab_shell_background, 1.35);
    out.button_background =
        ensure_surface_separation(&out.button_background, &out.tab_shell_background, 1.18);
    out.button_border = ensure_surface_separation(&out.button_border, &out.button_background, 1.45);
    out.border = ensure_surface_separation(&out.border, &out.panel_background, 1.22);
    out.border_soft = ensure_surface_separation(&out.border_soft, &out.panel_background, 1.12);
    out.border_strong = ensure_surface_separation(&out.border_strong, &out.panel_background, 1.35);
    out.text_primary = ensure_text_contrast(&out.text_primary, &out.app_background, 7.0);
    out.text_secondary = ensure_text_contrast(&out.text_secondary, &out.app_background, 5.0);
    out.text_muted = ensure_text_contrast(&out.text_muted, &out.app_background, 4.5);
    out.text_soft = ensure_text_contrast(&out.text_soft, &out.app_background, 4.5);
    out.button_text = ensure_text_contrast(&out.button_text, &out.button_background, 4.5);
    out.info_text = ensure_text_contrast(&out.info_text, &out.info_background, 4.5);
    out.warning_text = ensure_text_contrast(&out.warning_text, &out.warning_background, 4.5);
    out.error_text = ensure_text_contrast(&out.error_text, &out.error_background, 4.5);
    out.notification_text =
        ensure_text_contrast(&out.notification_text, &out.notification_background, 4.5);
    out
}

pub(crate) fn apply_window_theme(theme: &layout::ThemeConfig) {
    js_eval(&format!(
        r#"
        (function() {{
          try {{
            const vars = {{
              '--gs26-app-background': {app_background:?},
              '--gs26-app-text': {text_primary:?},
              '--gs26-panel-background': {panel_background:?},
              '--gs26-panel-alt-background': {panel_background_alt:?},
              '--gs26-border': {border:?},
              '--gs26-text-muted': {text_muted:?},
              '--gs26-text-secondary': {text_secondary:?},
              '--gs26-button-background': {button_background:?},
              '--gs26-button-border': {button_border:?},
              '--gs26-button-text': {button_text:?},
              '--gs26-info-accent': {info_accent:?},
              '--gs26-info-background': {info_background:?},
              '--gs26-info-text': {info_text:?},
              '--gs26-success-text': {success_text:?},
              '--gs26-warning-background': {warning_background:?},
              '--gs26-warning-border': {warning_border:?},
              '--gs26-warning-text': {warning_text:?},
              '--gs26-error-background': {error_background:?},
              '--gs26-error-border': {error_border:?},
              '--gs26-error-text': {error_text:?},
            }};
            const targets = [document.documentElement, document.body, document.getElementById('main')];
            for (const target of targets) {{
              if (!target) continue;
              for (const [key, value] of Object.entries(vars)) {{
                target.style.setProperty(key, value);
              }}
              target.style.backgroundColor = vars['--gs26-app-background'];
              target.style.color = vars['--gs26-app-text'];
            }}
            const hex = String(vars['--gs26-app-background']).replace('#', '');
            if (/^[0-9a-f]{{6}}/i.test(hex)) {{
              const [r, g, b] = [0, 2, 4].map(i => parseInt(hex.slice(i, i + 2), 16));
              document.documentElement.style.colorScheme = (0.299 * r + 0.587 * g + 0.114 * b) > 140 ? 'light' : 'dark';
            }}
          }} catch (_) {{}}
        }})();
        "#,
        app_background = theme.app_background,
        text_primary = theme.text_primary,
        panel_background = theme.panel_background,
        panel_background_alt = theme.panel_background_alt,
        border = theme.border,
        text_muted = theme.text_muted,
        text_secondary = theme.text_secondary,
        button_background = theme.button_background,
        button_border = theme.button_border,
        button_text = theme.button_text,
        info_accent = theme.info_accent,
        info_background = theme.info_background,
        info_text = theme.info_text,
        success_text = theme.success_text,
        warning_background = theme.warning_background,
        warning_border = theme.warning_border,
        warning_text = theme.warning_text,
        error_background = theme.error_background,
        error_border = theme.error_border,
        error_text = theme.error_text,
    ));
}
