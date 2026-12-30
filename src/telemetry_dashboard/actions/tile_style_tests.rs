//! Checks on the one Actions colour table (`watch/action-roles.json`) that
//! the phone, web app, Apple Watch and Wear OS all use, and on the shared
//! state rule.
//!
//! Thresholds (stated once, here):
//! * text on its tile: WCAG contrast >= 4.5 enabled, and >= 4.5 disabled
//!   too (the floor chosen for dimmed text: still body-text readable);
//! * enabled border vs every built-in theme surface of its kind (app and
//!   panel background): >= 3.0 (WCAG 1.4.11 non-text); a disabled border
//!   stays visible (>= 1.4) but always below its enabled border;
//! * enabled vs disabled (same role, same theme), WCAG luminance ratio:
//!   fill >= 1.35, border >= 2.0, text >= 2.3, and disabled always sits
//!   closer to the page (darker in dark themes, lighter in light ones);
//! * roles shown side by side (`neighbours`), and Abort against every role:
//!   CIE76 colour difference >= 8 (about 3.5x a just-noticeable difference)
//!   under normal vision and simulated protanopia, deuteranopia and
//!   tritanopia (Machado, Oliveira & Fernandes 2009, severity 1.0, applied
//!   in linear sRGB), for borders, and for Abort also for fills;
//! * Abort is the most prominent tile: widest border, its fill stands off
//!   every theme surface more than any other role's, and it is never dimmed.
//! * Output state sets the brightness (the table's `states`, `state_look`):
//!   text on every state's fill >= 4.5 (open under the inner glow where the
//!   text starts: a tenth of its alpha, a 10 px blur seen from the 8 px
//!   inset); open vs closed fill luminance ratio >= 1.5 with closed nearer
//!   the page (open brighter in dark themes); disabled nearer the page than
//!   closed (ratio >= 1.1) and less saturated than the table's disabled
//!   colour; unknown never open (no glow, fill ratio to open >= 1.5); open
//!   the same on a disabled button; the CSS draws an inner glow and an
//!   outer bloom for open, a solid border for unknown, never a hard ring.
use super::*;
use crate::telemetry_dashboard::{ActionControl, ControlProgress};

type Rgb = (u8, u8, u8);

fn hex(value: &str) -> Rgb {
    let h = value.trim_start_matches('#');
    assert_eq!(h.len(), 6, "{value}");
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap();
    (c(0), c(2), c(4))
}

fn lin(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn unlin(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn luminance((r, g, b): Rgb) -> f64 {
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

const VISIONS: [(&str, Option<[[f64; 3]; 3]>); 4] = [
    ("normal", None),
    (
        "protanopia",
        Some([
            [0.152286, 1.052583, -0.204868],
            [0.114503, 0.786281, 0.099216],
            [-0.003882, -0.048116, 1.051998],
        ]),
    ),
    (
        "deuteranopia",
        Some([
            [0.367322, 0.860646, -0.227968],
            [0.280085, 0.672501, 0.047413],
            [-0.011820, 0.042940, 0.968881],
        ]),
    ),
    (
        "tritanopia",
        Some([
            [1.255528, -0.076749, -0.178779],
            [-0.078411, 0.930809, 0.147602],
            [0.004733, 0.691367, 0.303900],
        ]),
    ),
];

fn simulate((r, g, b): Rgb, matrix: Option<[[f64; 3]; 3]>) -> [f64; 3] {
    let l = [lin(r), lin(g), lin(b)];
    let Some(m) = matrix else { return l };
    // Through sRGB again, as a display would show it.
    let out = |i: usize| unlin(m[i][0] * l[0] + m[i][1] * l[1] + m[i][2] * l[2]);
    [out(0), out(1), out(2)].map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

fn lab(linear: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = linear;
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    let f = |t: f64| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    [
        116.0 * f(y) - 16.0,
        500.0 * (f(x) - f(y)),
        200.0 * (f(y) - f(z)),
    ]
}

fn delta_e(a: Rgb, b: Rgb, matrix: Option<[[f64; 3]; 3]>) -> f64 {
    let (a, b) = (lab(simulate(a, matrix)), lab(simulate(b, matrix)));
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The built-in themes' surfaces, split by kind (`theme_is_light`).
fn surfaces(light: bool) -> Vec<(String, Rgb)> {
    let presets: serde_json::Value =
        serde_json::from_str(include_str!("../../../assets/themes/presets.json")).unwrap();
    let mut out = Vec::new();
    for preset in presets["presets"].as_array().unwrap() {
        let theme = &preset["theme"];
        let app = theme["app_background"].as_str().unwrap();
        if theme_is_light(app) != light {
            continue;
        }
        for key in ["app_background", "panel_background"] {
            let colour = theme[key].as_str().unwrap();
            out.push((format!("{} {key}", preset["id"]), hex(colour)));
        }
    }
    assert!(!out.is_empty(), "a built-in theme of each kind");
    out
}

fn themes(role: &RoleEntry) -> [(&'static str, bool, &ThemeColours); 2] {
    [("dark", false, &role.dark), ("light", true, &role.light)]
}

#[test]
fn the_table_is_complete_and_its_references_resolve() {
    let table = &*ROLE_TABLE;
    assert!(table.get(DANGER).is_some() && table.get(NEUTRAL).is_some());
    let mut keys: Vec<_> = table.roles.iter().map(|r| r.role.as_str()).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), table.roles.len(), "role keys are unique");
    for role in table
        .section_roles
        .values()
        .chain(table.neighbours.iter().flatten())
    {
        assert!(table.get(role).is_some(), "{role}");
    }
    for section in ActionSection::ALL.into_iter().chain([ActionSection::Other]) {
        assert!(
            table.section_roles.contains_key(section.id()),
            "{section:?}"
        );
    }
    // Every role the station serves (contract fixture watch/action-labels).
    let labels: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/backend-contract/watch/action-labels.json"
    ))
    .unwrap();
    for action in labels["actions"].as_array().unwrap() {
        let role = action["role"].as_str().expect("the station serves a role");
        assert!(table.get(role).is_some(), "{action}");
    }
}

#[test]
fn text_stays_readable_and_borders_visible_in_both_states() {
    for role in &ROLE_TABLE.roles {
        for (theme, light, colours) in themes(role) {
            let (on, off) = (&colours.enabled, &colours.disabled);
            let who = format!("{} {theme}", role.role);
            assert!(contrast(hex(&on.text), hex(&on.fill)) >= 4.5, "{who} text");
            assert!(
                contrast(hex(&off.text), hex(&off.fill)) >= 4.5,
                "{who} disabled text"
            );
            for (surface, page) in surfaces(light) {
                let border = contrast(hex(&on.border), page);
                let dim = contrast(hex(&off.border), page);
                assert!(border >= 3.0, "{who} border on {surface}: {border:.2}");
                if !role.is_danger() {
                    assert!(
                        dim >= 1.4 && dim < border,
                        "{who} disabled border on {surface}: {dim:.2}"
                    );
                }
            }
        }
    }
}

#[test]
fn enabled_and_disabled_differ_clearly_by_brightness() {
    for role in ROLE_TABLE.roles.iter().filter(|r| !r.is_danger()) {
        for (theme, light, colours) in themes(role) {
            let (on, off) = (&colours.enabled, &colours.disabled);
            for (part, a, b, min) in [
                ("fill", &on.fill, &off.fill, 1.35),
                ("border", &on.border, &off.border, 2.0),
                ("text", &on.text, &off.text, 2.3),
            ] {
                let (a, b) = (hex(a), hex(b));
                let ratio = contrast(a, b);
                assert!(
                    ratio >= min,
                    "{} {theme} {part}: {ratio:.2} < {min}",
                    role.role
                );
                // Dimmed means nearer the page: darker on dark, lighter on light.
                let nearer_page = if light {
                    luminance(b) > luminance(a)
                } else {
                    luminance(b) < luminance(a)
                };
                assert!(
                    nearer_page,
                    "{} {theme} {part} dims toward the page",
                    role.role
                );
            }
        }
    }
}

#[test]
fn neighbouring_roles_stay_apart_under_colour_vision_deficiencies() {
    let table = &*ROLE_TABLE;
    let min = 8.0;
    let mut pairs = std::collections::BTreeSet::new();
    for group in &table.neighbours {
        for (i, a) in group.iter().enumerate() {
            for b in &group[i + 1..] {
                pairs.insert((a.min(b).clone(), a.max(b).clone()));
            }
        }
    }
    for other in table.roles.iter().filter(|r| !r.is_danger()) {
        pairs.insert((DANGER.to_string(), other.role.clone()));
    }
    for (a, b) in &pairs {
        let (ra, rb) = (table.get(a).unwrap(), table.get(b).unwrap());
        for light in [false, true] {
            let (ca, cb) = (ra.colours(light, true), rb.colours(light, true));
            for (vision, matrix) in VISIONS {
                let border = delta_e(hex(&ca.border), hex(&cb.border), matrix);
                assert!(
                    border >= min,
                    "{a}/{b} light={light} {vision}: border dE {border:.1}"
                );
                if a == DANGER {
                    let fill = delta_e(hex(&ca.fill), hex(&cb.fill), matrix);
                    assert!(
                        fill >= min,
                        "{a}/{b} light={light} {vision}: fill dE {fill:.1}"
                    );
                }
            }
        }
    }
}

#[test]
fn abort_is_the_most_prominent_tile_and_never_dimmed() {
    let table = &*ROLE_TABLE;
    let danger = table.get(DANGER).unwrap();
    for light in [false, true] {
        assert_eq!(danger.colours(light, false), danger.colours(light, true));
        let stand_off = |role: &RoleEntry| {
            surfaces(light)
                .iter()
                .map(|(_, page)| contrast(hex(&role.colours(light, true).fill), *page))
                .fold(f64::INFINITY, f64::min)
        };
        for other in table.roles.iter().filter(|r| !r.is_danger()) {
            assert!(danger.border_width > other.border_width, "{}", other.role);
            assert!(
                stand_off(danger) > stand_off(other),
                "{} light={light}",
                other.role
            );
        }
    }
    for state in [
        OutputState::None,
        OutputState::Open,
        OutputState::Closed,
        OutputState::Unknown,
    ] {
        for light in [false, true] {
            let look = state_look(danger, light, false, state);
            assert_eq!(look.fill, danger.colours(light, true).fill, "{state:?}");
            assert_eq!(
                card_style(danger, light, false, state),
                card_style(danger, light, true, state)
            );
            assert!(card_style(danger, light, true, state).contains("--gs26-role-glow:"));
        }
    }
}

#[test]
fn roles_resolve_from_the_station_then_the_command_then_the_section() {
    assert_eq!(resolve_role(Some("valve_dump"), "X", None), "valve_dump");
    // The station's role wins over the command's.
    assert_eq!(resolve_role(Some("neutral"), "Dump", None), "neutral");
    assert_eq!(
        resolve_role(Some("not_a_role"), "X", Some(ActionSection::Safety)),
        "danger"
    );
    assert_eq!(
        resolve_role(None, "X", Some(ActionSection::FlightComputer)),
        "fc"
    );
    assert_eq!(
        resolve_role(None, "Pilot", Some(ActionSection::FillSystem)),
        "valve_pilot"
    );
    assert_eq!(resolve_role(None, "X", None), "neutral");
    assert!(theme_is_light("#edf4fb") && !theme_is_light("#030712"));
    let dump = ROLE_TABLE.get("valve_dump").unwrap();
    let on = card_style(dump, false, true, OutputState::None);
    let off = card_style(dump, false, false, OutputState::None);
    assert!(on.contains(&dump.dark.enabled.fill));
    assert!(off.contains(&desaturate(
        &dump.dark.disabled.fill,
        ROLE_TABLE.states.disabled.desaturate
    )));
    assert!(on.contains("--gs26-role-border-width:1px;"));
}

/// The Apple and Wear copies of the table, as the exact lines each platform
/// file holds. On a change to the JSON, paste the lines this prints.
fn platform_lines(kotlin: bool) -> Vec<String> {
    let int = |v: &str| format!("0x{}", v.trim_start_matches('#').to_ascii_uppercase());
    let six = |t: &ThemeColours| {
        [
            &t.enabled.fill,
            &t.enabled.border,
            &t.enabled.text,
            &t.disabled.fill,
            &t.disabled.border,
            &t.disabled.text,
        ]
        .map(|v| int(v))
        .join(", ")
    };
    let states = &ROLE_TABLE.states;
    let constants = [
        ("openFillMix", "OPEN_FILL_MIX", states.open.fill_mix.dark),
        (
            "innerGlowAlpha",
            "INNER_GLOW_ALPHA",
            states.open.inner_glow_alpha.dark,
        ),
        ("bloomAlpha", "BLOOM_ALPHA", states.open.bloom_alpha.dark),
        ("closedDim", "CLOSED_DIM", states.closed.dim.dark),
        (
            "unknownDesaturate",
            "UNKNOWN_DESATURATE",
            states.unknown.desaturate,
        ),
        (
            "disabledDesaturate",
            "DISABLED_DESATURATE",
            states.disabled.desaturate,
        ),
    ]
    .map(|(swift, kotlin_name, value)| {
        // The watches use the dark table, so the dark state looks.
        if kotlin {
            format!("const val {kotlin_name} = {value:?}")
        } else {
            format!("public static let {swift} = {value:?}")
        }
    });
    ROLE_TABLE
        .roles
        .iter()
        .map(|r| {
            if kotlin {
                format!(
                    "ActionRole(\"{}\", {}, dark = intArrayOf({}), light = intArrayOf({})),",
                    r.role,
                    r.border_width,
                    six(&r.dark),
                    six(&r.light)
                )
            } else {
                format!(
                    "ActionRole(key: \"{}\", borderWidth: {}, dark: [{}], light: [{}]),",
                    r.role,
                    r.border_width,
                    six(&r.dark),
                    six(&r.light)
                )
            }
        })
        .chain(constants)
        .collect()
}

#[test]
fn the_watch_tables_match_the_shared_table() {
    for (kotlin, name, source) in [
        (
            false,
            "watch/apple/WatchCore/Sources/WatchCore/ActionRoles.swift",
            include_str!("../../../watch/apple/WatchCore/Sources/WatchCore/ActionRoles.swift"),
        ),
        (
            true,
            "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core/ActionRoles.kt",
            include_str!(
                "../../../watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core/ActionRoles.kt"
            ),
        ),
    ] {
        let lines = platform_lines(kotlin);
        let missing: Vec<_> = lines
            .iter()
            .filter(|line| !source.contains(line.as_str()))
            .collect();
        assert!(
            missing.is_empty(),
            "{name} drifted from watch/action-roles.json; its table must be:\n{}",
            lines.join("\n")
        );
        let entry = if kotlin {
            "ActionRole(\""
        } else {
            "ActionRole(key: \""
        };
        assert_eq!(
            source.matches(entry).count(),
            ROLE_TABLE.roles.len(),
            "{name}: one entry per role"
        );
    }
}

fn control(cmd: &str, extra: serde_json::Value) -> ActionControl {
    let mut value =
        serde_json::json!({"cmd": cmd, "enabled": true, "blink": "none", "actuated": null});
    value
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(value).unwrap()
}

#[test]
fn one_state_rule_gives_the_lit_state_and_the_badge() {
    let open = control("Dump", serde_json::json!({"actuated": true}));
    let s = tile_state("Dump", true, Some(&open), None, false);
    assert_eq!((s.actuated, s.badge), (Some(true), None));
    // A valve nothing confirmed says so, even when just sent.
    let s = tile_state(
        "Dump",
        true,
        Some(&control("Dump", serde_json::json!({}))),
        None,
        true,
    );
    assert_eq!(
        (s.actuated, s.unconfirmed, s.badge),
        (None, true, Some("Unconfirmed"))
    );
    let s = tile_state("Postinit", false, None, None, false);
    assert_eq!(s.badge, Some("Disabled"));
    let s = tile_state("StartFill", false, None, Some(Progress::Complete), false);
    assert_eq!((s.actuated, s.badge), (Some(true), Some("Complete")));
    let progress: ControlProgress =
        serde_json::from_value(serde_json::json!({"state": "completed"})).unwrap();
    let mut qd = control("RetractPlumbing", serde_json::json!({}));
    qd.progress = Some(progress);
    let s = tile_state("RetractPlumbing", true, Some(&qd), None, false);
    assert_eq!((s.actuated, s.badge), (Some(true), Some("Retracted")));
}

/// The CSS rule for one selector in actions_tab.css (its declarations).
fn css_rule(selector: &str) -> &'static str {
    let css = include_str!("actions_tab.css");
    let start = css
        .find(&format!("\n{selector}{{"))
        .unwrap_or_else(|| panic!("actions_tab.css has {selector}"))
        + selector.len()
        + 2;
    &css[start..start + css[start..].find('}').unwrap()]
}

/// Saturation (HSV: (max - min) / max) of a colour.
fn saturation((r, g, b): Rgb) -> f64 {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max == 0 {
        0.0
    } else {
        f64::from(max - min) / f64::from(max)
    }
}

#[test]
fn brightness_follows_the_output_state_not_the_border() {
    let states = &ROLE_TABLE.states;
    for role in ROLE_TABLE.roles.iter().filter(|r| !r.is_danger()) {
        for (theme, light, colours) in themes(role) {
            let who = format!("{} {theme}", role.role);
            let look = |enabled, state| state_look(role, light, enabled, state);
            let open = look(true, OutputState::Open);
            let closed = look(true, OutputState::Closed);
            let unknown = look(true, OutputState::Unknown);
            let plain = look(true, OutputState::None);
            let disabled = look(false, OutputState::Closed);
            // Open: lit from behind, the same on a disabled button.
            assert!(open.glow && !closed.glow && !unknown.glow && !plain.glow && !disabled.glow);
            assert_eq!(
                look(false, OutputState::Open),
                open,
                "{who}: state shows whatever the permissions"
            );
            assert_eq!(plain.fill, colours.enabled.fill, "{who}: a plain command");
            // Text readable in every state (open under the inner glow's edge).
            let under_text = hex(&mix(
                &open.fill,
                &open.border,
                states.open.inner_glow_alpha.get(light) * 0.1,
            ));
            assert!(
                contrast(hex(&open.text), under_text) >= 4.5,
                "{who} open text"
            );
            for (name, l) in [
                ("closed", &closed),
                ("unknown", &unknown),
                ("disabled", &disabled),
            ] {
                let c = contrast(hex(&l.text), hex(&l.fill));
                assert!(c >= 4.5, "{who} {name} text {c:.2}");
            }
            // Open vs closed differ by the fill's brightness, not the border.
            let (o, c) = (hex(&open.fill), hex(&closed.fill));
            let ratio = contrast(o, c);
            assert!(ratio >= 1.5, "{who}: open vs closed fill {ratio:.2}");
            let nearer_page = |a: Rgb, b: Rgb| {
                if light {
                    luminance(a) > luminance(b)
                } else {
                    luminance(a) < luminance(b)
                }
            };
            assert!(nearer_page(c, o), "{who}: closed is the dimmer");
            assert!(
                nearer_page(c, hex(&plain.fill)),
                "{who}: closed dims the plain fill"
            );
            if !light {
                assert!(
                    luminance(o) > luminance(hex(&plain.fill)),
                    "{who}: open is brighter"
                );
            }
            // Disabled: dimmer still and desaturated.
            let d = hex(&disabled.fill);
            assert!(nearer_page(d, c), "{who}: disabled dimmer than closed");
            let ratio = contrast(d, c);
            assert!(ratio >= 1.1, "{who}: disabled vs closed fill {ratio:.2}");
            assert!(
                saturation(d) < saturation(hex(&colours.disabled.fill))
                    || saturation(hex(&colours.disabled.fill)) == 0.0,
                "{who}: disabled is desaturated"
            );
            for (surface, page) in surfaces(light) {
                let dim = contrast(hex(&disabled.border), page);
                assert!(dim >= 1.4, "{who} disabled border on {surface}: {dim:.2}");
            }
            // Unknown: never the open look.
            let ratio = contrast(hex(&unknown.fill), o);
            assert!(ratio >= 1.5, "{who}: unknown vs open fill {ratio:.2}");
            assert!(
                saturation(hex(&unknown.fill)) <= saturation(c),
                "{who}: unknown greyed"
            );
            // The glow variables carry the open look's border colour.
            let style = card_style(role, light, true, OutputState::Open);
            let (r, g, b) = hex(&open.border);
            for var in [
                format!("--gs26-role-fill:{};", open.fill),
                format!(
                    "--gs26-role-glow-inner:rgba({r},{g},{b},{});",
                    states.open.inner_glow_alpha.get(light)
                ),
                format!(
                    "--gs26-role-glow:rgba({r},{g},{b},{});",
                    states.open.bloom_alpha.get(light)
                ),
            ] {
                assert!(style.contains(&var), "{who}: {var} in {style}");
            }
            // The same properties in every state (a state change leaves none stale).
            let keys = |style: String| {
                style
                    .split(';')
                    .map(|d| d.split(':').next().unwrap_or("").to_owned())
                    .collect::<Vec<_>>()
            };
            for state in [OutputState::Closed, OutputState::Unknown, OutputState::None] {
                for enabled in [true, false] {
                    assert_eq!(
                        keys(card_style(role, light, enabled, state)),
                        keys(style.clone()),
                        "{who} {state:?}"
                    );
                }
            }
        }
    }
    // The state from the station's control: unknown is never open.
    assert_eq!(OutputState::of(Some(true), false), OutputState::Open);
    assert_eq!(OutputState::of(Some(false), false), OutputState::Closed);
    assert_eq!(OutputState::of(None, true), OutputState::Unknown);
    assert_eq!(OutputState::of(None, false), OutputState::None);
    // The CSS: open glows from behind, unknown keeps a solid border, no hard ring anywhere.
    let on = css_rule(".gs26-action-card.is-on");
    assert!(
        on.contains("inset 0 0 10px var(--gs26-role-glow-inner"),
        "{on}"
    );
    assert!(on.contains("0 0 16px 2px var(--gs26-role-glow"), "{on}");
    assert!(css_rule(".gs26-action-card.is-unknown").contains("border-style:solid"));
    let abort_on = css_rule(".gs26-action-card.is-danger.is-on");
    assert!(
        abort_on.contains("var(--gs26-role-glow-inner")
            && abort_on.contains("22px 4px var(--gs26-role-glow")
    );
    assert!(css_rule(".gs26-action-card.is-danger").contains("var(--gs26-role-glow"));
    let css = include_str!("actions_tab.css");
    // Only an open card and Abort draw the glow.
    for line in css.lines().filter(|l| l.contains("var(--gs26-role-glow")) {
        let selector = line.split('{').next().unwrap();
        assert!(
            selector.contains(".is-on") || selector.ends_with(".is-danger"),
            "{selector}"
        );
    }
    assert!(
        !css.contains("inset 0 0 0 "),
        "no inset ring in actions_tab.css"
    );
}

#[test]
fn a_station_without_roles_still_colours_each_button() {
    // An older station's layout actions: no `role` (and from an older one
    // still no `section`), as the screenshot's Fill system showed them.
    let old: Vec<crate::telemetry_dashboard::layout::ActionSpec> =
        serde_json::from_value(serde_json::json!([
            {"cmd": "RetractPlumbing", "label": "Fill Lines", "section": "fill_system", "border": "#475569", "bg": "#1f2937", "fg": "#e5e7eb"},
            {"cmd": "Dump", "label": "Dump", "section": "fill_system", "border": "#ef4444", "bg": "#b91c1c", "fg": "#fff"},
            {"cmd": "Pilot", "label": "Pilot", "section": "fill_system", "border": "#475569", "bg": "#1f2937", "fg": "#e5e7eb"},
            {"cmd": "NormallyOpen", "label": "Vent", "section": "fill_system", "border": "#475569", "bg": "#1f2937", "fg": "#e5e7eb"},
            {"cmd": "Nitrogen", "label": "Nitrogen", "border": "#475569", "bg": "#1f2937", "fg": "#e5e7eb"},
            {"cmd": "Nitrous", "label": "Nitrous", "border": "#475569", "bg": "#1f2937", "fg": "#e5e7eb"},
            {"cmd": "StartFill", "label": "Start fill", "border": "#475569", "bg": "#1f2937", "fg": "#e5e7eb"},
            {"cmd": "Abort", "label": "Abort", "border": "#ef4444", "bg": "#b91c1c", "fg": "#fff"}
        ]))
        .unwrap();
    let roles: Vec<_> = old
        .iter()
        .map(|a| {
            assert!(a.role.is_none());
            ROLE_TABLE
                .resolve(a.role.as_deref(), &a.cmd, a.section)
                .role
                .as_str()
        })
        .collect();
    assert_eq!(
        roles,
        [
            "fill_lines",
            "valve_dump",
            "valve_pilot",
            "valve_vent",
            "valve_nitrogen",
            "valve_nitrous",
            "fill_sequence",
            "danger"
        ]
    );
    // The fallback is the station's own rule: every command the station
    // serves a role for (contract fixture watch/action-labels) that the
    // table lists maps to that same role, and every entry is a known role.
    let labels: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/backend-contract/watch/action-labels.json"
    ))
    .unwrap();
    for action in labels["actions"].as_array().unwrap() {
        let cmd = action["cmd"].as_str().unwrap();
        if let Some(role) = ROLE_TABLE.command_roles.get(cmd) {
            assert_eq!(Some(role.as_str()), action["role"].as_str(), "{cmd}");
        }
    }
    for (cmd, role) in &ROLE_TABLE.command_roles {
        assert!(ROLE_TABLE.get(role).is_some(), "{cmd}: {role}");
    }
}

/// Rylan (2026-12-29): ABORT is never shown disabled, in any state: no
/// "Disabled" badge even when a caller passes it as not enabled.
#[test]
fn abort_never_gets_the_disabled_badge() {
    assert_eq!(tile_state("Abort", false, None, None, false).badge, None);
    assert_eq!(tile_state("Abort", true, None, None, false).badge, None);
    assert_eq!(
        tile_state("Dump", false, None, None, false).badge,
        Some("Unconfirmed")
    );
    assert_eq!(
        tile_state("Postinit", false, None, None, false).badge,
        Some("Disabled")
    );
}
