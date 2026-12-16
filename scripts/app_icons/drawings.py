"""The Ground Station icon drawings on a 96 grid, and their pixel grid versions for 16 and 24 px.

Change a shape or a colour here, then run scripts/generate_app_icons.py: every file follows.
Every drawing is a list of SVG elements. Their arguments:
  theme  "dark" or "light": the background the drawing stands on
  mono   one colour for everything, or None
  text   UBSEDS: None, "ink" (solid dark) or "cut" (an opening)
"""

from geometry import (
    contour_data,
    ell,
    fill,
    mapc,
    num,
    offset,
    parse,
    path,
    path_data,
    place,
    sub,
    uni,
)
from lettering import ubseds

TILT = -33.3  # rings: 33.3 degrees as on the UB SEDS mark, mirrored, so they rise to the left
LEAN = -TILT  # rocket, degrees from vertical: square to the rings
# Ring edges in planet radii, measured on the UB SEDS mark.
RINGS = ((2.269, 0.644), (1.964, 0.563), (1.794, 0.508), (1.381, 0.404))

BLUE = "#4270c2"
EMBER = "#de7b2f"
CORE = "#ffc266"
LINE = "#d5dde8"
INK = "#171c24"  # solid lettering
ROCKET = {"dark": "#4b525d", "light": "#343a43"}
ROCKET_SMALL = {"dark": "#727b89", "light": "#343a43"}
STEEL = {"dark": "#b4c0ce", "light": "#8593a6"}
GAP = 1.4  # between the rocket and the planet

# Shapes with the nose up, around 0,0.
ROCKET_SHAPE = (
    "M0 -30C4 -25 5.6 -18 5.6 -11V8L11.5 15.5V24L5 20.5H-5L-11.5 24V15.5L-5.6 8V-11"
    "C-5.6 -18 -4 -25 0 -30Z"
)
FLAME = "M-4.6 23H4.6C7.6 29 3.2 33.5 0 41C-3.2 33.5 -7.6 29 -4.6 23Z"
FLAME_CORE = "M-2.1 23H2.1C3.5 26.5 1.6 29 0 33C-1.6 29 -3.5 26.5 -2.1 23Z"
BOWL = (
    "M-12 -6.3C-12 -7 -11.5 -7.2 -11 -7.2H11C11.5 -7.2 12 -7 12 -6.3"
    "C10.6 1.4 6 4.6 0 4.6C-6 4.6 -10.6 1.4 -12 -6.3Z"
)


def planet(cx, cy, radius):
    """The planet covers both rings, as on the UB SEDS mark."""
    edges = [path(ell(a * radius, b * radius, cx, cy, TILT)) for a, b in RINGS]
    return uni(path(ell(radius, radius, cx, cy)), sub(edges[0], edges[1]), sub(edges[2], edges[3]))


def sky(theme, mono, cx, cy=32, radius=21, scale=0.95):
    """Planet, rings, rocket and flame."""
    at = place(scale, cx, cy, LEAN)
    rocket, flame, core = (mapc(parse(s), at) for s in (ROCKET_SHAPE, FLAME, FLAME_CORE))
    window = mapc(ell(2.5, 2.5, 0, -9), at)
    gap = 1.9 if mono else GAP
    outlined = theme == "dark" and not mono
    back = sub(
        planet(cx, cy, radius),
        path([offset(rocket[0], 0.5 if outlined else gap)]),
        path([offset(flame[0], gap)]),
    )
    if mono:
        return [
            fill(mono, path_data(back)),
            fill(mono, contour_data(flame)),
            fill(mono, path_data(sub(path(rocket), path(window)))),
        ]
    out = [fill(BLUE, path_data(back))]
    if outlined:
        out.append(fill(LINE, contour_data([offset(rocket[0], 1.05)])))
    return out + [
        fill(EMBER, contour_data(flame)),
        fill(CORE, contour_data(core)),
        fill(ROCKET[theme], contour_data(rocket)),
        fill(LINE, contour_data(window)),
    ]


def lettered(body, colour, text, cx, cy, width):
    """The body with UBSEDS centred on cx, cy."""
    if not text:
        return [fill(colour, path_data(body))]
    letters = ubseds(cx, cy, width)
    if text == "cut":
        return [fill(colour, path_data(sub(body, letters)))]
    return [fill(colour, path_data(body)), fill(INK, path_data(letters))]


def rounded(x, y, w, h, r=1.2):
    k = r * 0.45
    a, b = x + w, y + h
    return parse(
        f"M{x+r} {y}H{a-r}C{a-k} {y} {a} {y+k} {a} {y+r}V{b-r}C{a} {b-k} {a-k} {b} {a-r} {b}"
        f"H{x+r}C{x+k} {b} {x} {b-k} {x} {b-r}V{y+r}C{x} {y+k} {x+k} {y} {x+r} {y}Z"
    )


def antenna(x, y, scale, lean, colour, feed, line=1.6):
    """A dish whose back sits at x, y and which points lean degrees from vertical."""
    at = place(scale, x, y, lean)
    a, b, c = (" ".join(map(num, at(*p))) for p in ((-8.5, -6), (0, -16), (8.5, -6)))
    return [
        f'<path fill="none" stroke="{colour}" stroke-width="{num(line)}" stroke-linejoin="round"'
        f' d="M{a}L{b}L{c}"/>',
        fill(feed, contour_data(mapc(ell(2.6, 2.6, 0, -16), at))),
        fill(colour, contour_data(mapc(parse(BOWL), at))),
    ]


def station(theme, mono=None, text=None, *, watch=False):
    """A building with UBSEDS; the dish on its roof points at the rocket."""
    steel = mono or STEEL[theme]
    # The watch grid needs a taller sign to keep the original lettering legible.
    if watch:
        sign, text_width = (1, 70.5, 94, 25.5), 82
    else:
        sign, text_width = (6, 75.5, 84, 17.8), 52
    text_y = sign[1] + sign[3] / 2
    building = uni(
        path(rounded(*sign)),
        path(rounded(8.5, 71.5, 15, 6)),
        path(parse("M12.6 73L14.4 62H17.6L19.4 73Z")),
    )
    return (
        sky(theme, mono, 54.5)
        + lettered(building, steel, text, 48, text_y, text_width)
        + antenna(16, 61, 0.9, 44, steel, mono or EMBER)
    )


def pad(theme, mono=None, text=None):
    """A launch pad with UBSEDS and the service tower the rocket has just left."""
    windows = [path(rounded(9.4, y, 6.2, 5.6, 0.5)) for y in (43, 51.2, 59.4, 67.6)]
    body = uni(
        path(rounded(5, 75.5, 86, 13.6)),
        path(parse("M10 88H24L28 93.3H8ZM72 88H86L88 93.3H68Z")),
        sub(path(rounded(7, 40, 11, 40)), *windows),
        path(rounded(11.6, 33.5, 1.8, 8, 0.6)),
        path(rounded(16, 54.4, 9, 2.4, 0.6)),
    )
    return sky(theme, mono, 53) + lettered(body, mono or STEEL[theme], text, 49, 82.3, 42)


def dish(theme, mono=None, text=None):
    """A big dish and the planet, no rocket."""
    steel = mono or STEEL[theme]
    body = uni(path(rounded(8, 78, 80, 15.3)), path(parse("M18 79L24.5 64H31.5L38 79Z")))
    return (
        [fill(mono or BLUE, path_data(planet(58.5, 27, 17.8)))]
        + lettered(body, steel, text, 48, 85.7, 50)
        + antenna(28, 63.5, 1.4, 48, steel, mono or EMBER, 2)
    )


# ---- 16 and 24 px: one ring, no window, no lettering, edges on whole pixels
SMALL = {
    16: dict(
        radius=5.1,
        ring=(8.3, 1.75),
        gap=0.65,
        rocket="M0 -6.4C.9 -5.2 1.15 -4 1.15 -2.8V.8L2.2 2.2V3.4H-2.2V2.2L-1.15 .8V-2.8"
        "C-1.15 -4 -.9 -5.2 0 -6.4Z",
        flame="M-1.4 4H1.4L.6 6.3H-.6Z",
    ),
    24: dict(
        radius=6.9,
        ring=(12.3, 3.1, 9.9, 1.5),
        gap=0.9,
        rocket="M0 -9C1.4 -7.4 1.8 -5.6 1.8 -3.8V1.4L3.8 3.8V6.2L1.8 5.4H-1.8L-3.8 6.2V3.8"
        "L-1.8 1.4V-3.8C-1.8 -5.6 -1.4 -7.4 0 -9Z",
        flame="M-1.7 6.5H1.7C2.4 8 1 9.2 0 11.4C-1 9.2 -2.4 8 -1.7 6.5Z",
    ),
}


def small_planet(grid, centre, scale=1):
    r = [v * scale for v in grid["ring"]]
    ring = path(ell(r[0], r[1], *centre, TILT))
    if len(r) > 2:
        ring = sub(ring, path(ell(r[2], r[3], *centre, TILT)))
    radius = grid["radius"] * scale
    return uni(path(ell(radius, radius, *centre)), ring)


def small_sky(theme, size, mono, centre, flame):
    grid = SMALL[size]
    at = place(1, *centre, LEAN)
    rocket, fire = mapc(parse(grid["rocket"]), at), mapc(parse(grid["flame"]), at)
    back = small_planet(grid, centre)
    if mono:
        # The rocket is an opening in the planet.
        out = [fill(mono, path_data(sub(back, path([offset(rocket[0], 0.15)]))))]
    else:
        cuts = [path([offset(rocket[0], grid["gap"])])]
        if flame:
            cuts.append(path([offset(fire[0], grid["gap"])]))
        out = [
            fill(BLUE, path_data(sub(back, *cuts))),
            fill(ROCKET_SMALL[theme], contour_data(rocket)),
        ]
        if flame:
            out.append(fill(EMBER, contour_data(fire)))
    return out


def small_antenna(x, y, scale, lean, colour, feed):
    at = place(scale, x, y, lean)
    bowl = "M-3 -1.2H3C2.4 1 1.2 1.6 0 1.6C-1.2 1.6 -2.4 1 -3 -1.2Z"
    return [
        fill(colour, contour_data(mapc(parse(bowl), at))),
        fill(feed, contour_data(mapc(ell(0.95, 0.95, 0, -2.9), at))),
    ]


def small_dish(theme, size, mono=None):
    steel, ember = mono or STEEL[theme], mono or EMBER
    centre, scale = ((10, 4.6), 0.72) if size == 16 else ((15, 6.8), 0.78)
    out = [fill(mono or BLUE, path_data(small_planet(SMALL[size], centre, scale)))]
    if size == 16:
        out.append(fill(steel, "M1 14H4L5 11H7L8 14H15V16H1Z"))
        return out + small_antenna(5.6, 10.4, 1.3, 48, steel, ember)
    out.append(fill(steel, "M2 21H6L7.5 16H10.5L12 21H22V24H2Z"))
    return out + small_antenna(8.6, 15.4, 2, 48, steel, ember)


def small_pad(theme, size, mono=None):
    centre = (9.2, 6) if size == 16 else (13.6, 8.6)
    shape = (
        "M1 12V7H3V12H15V14H14V16H11V14H5V16H2V14H1Z"
        if size == 16
        else "M1 19V10H4V19H23V21.5H21V24H17V21.5H7V24H3V21.5H1Z"
    )
    return small_sky(theme, size, mono, centre, True) + [fill(mono or STEEL[theme], shape)]


def small_station(theme, size, mono=None):
    """At 16 px the rocket, planet and dish run together: there the dish drawing stands in.
    At 24 px the flame gives way to the dish."""
    if size == 16:
        return small_dish(theme, size, mono)
    steel = mono or STEEL[theme]
    out = small_sky(theme, size, mono, (13.6, 8.6), False)
    out.append(fill(steel, "M1 20H4V17H6.5V20H23V24H1Z"))
    return out + small_antenna(5.4, 16.4, 1.5, 44, steel, mono or EMBER)


# ---- 16 px on a tile with 2 px around the drawing: smaller still, with the base on whole pixels


def badge_dish(theme, mono=None):
    """Also for the station: its rocket, planet and dish would run together."""
    steel = mono or STEEL[theme]
    return [
        fill(mono or BLUE, path_data(small_planet(SMALL[16], (10, 5), 0.6))),
        fill(steel, "M2 12H4L5 10H7L8 12H14V14H2Z"),
        *small_antenna(6, 9.2, 1.2, 48, steel, mono or EMBER),
    ]


def badge_pad(theme, mono=None):
    return [
        '<g transform="translate(2.3 1.6) scale(.74)">',
        *small_sky(theme, 16, mono, (9.2, 6), True),
        "</g>",
        fill(mono or STEEL[theme], "M2 11V6H4V11H14V13H13V14H11V13H5V14H3V13H2Z"),
    ]
