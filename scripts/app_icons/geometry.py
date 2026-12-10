"""Path helpers for the app icon drawings. Needs skia-pathops.

A contour is [(x, y), ("L", point) | ("C", control, control, point), ...], always closed.
"""

import math, re
from pathops import Path, op, PathOp


def num(v):
    """two decimals, without trailing zeros"""
    return re.sub(r"^-0$", "0", ("%.2f" % v).rstrip("0").rstrip("."))


def parse(d):
    """absolute M/L/H/V/C/Z path data -> contours [(x,y),('L',p)|('C',a,b,p),...]"""
    out = []
    x = y = 0
    for c, a in re.findall(r"([MLHVCZ])([^MLHVCZ]*)", d):
        v = [float(t) for t in re.findall(r"-?\d*\.?\d+", a)]
        if c == "H":
            v = [v[0], y]
            c = "L"
        if c == "V":
            v = [x, v[0]]
            c = "L"
        if c == "M":
            out.append([(v[0], v[1])])
        elif c == "L":
            out[-1].append(("L", (v[0], v[1])))
        elif c == "C":
            for i in range(0, len(v), 6):
                out[-1].append(("C", (v[i], v[i + 1]), (v[i + 2], v[i + 3]), (v[i + 4], v[i + 5])))
        if v:
            x, y = v[-2:]
    return out


def mapc(cs, fn):
    """contours with fn(x, y) applied to every point"""
    return [[fn(*c[0])] + [(s[0],) + tuple(fn(*p) for p in s[1:]) for s in c[1:]] for c in cs]


def place(s, tx, ty, deg=0):
    """scale, turn clockwise by deg, move"""
    a = math.radians(deg)
    C, S = math.cos(a) * s, math.sin(a) * s
    return lambda x, y: (tx + x * C - y * S, ty + x * S + y * C)


def path(cs):
    p = Path()
    q = p.getPen()
    for c in cs:
        q.moveTo(c[0])
        for s in c[1:]:
            (q.lineTo(s[1]) if s[0] == "L" else q.curveTo(*s[1:]))
        q.closePath()
    return p


def offset(c, g):
    """one closed contour moved outwards by g; corners stay corners"""
    segs = []
    p = c[0]
    for s in c[1:]:
        if s[-1] != p:
            segs.append([p] + list(s[1:]))
            p = s[-1]
    if math.dist(p, c[0]) > 1e-6:
        segs.append([p, c[0]])
    sg = 1 if sum(a[0][0] * a[-1][1] - a[-1][0] * a[0][1] for a in segs) > 0 else -1

    def nrm(a, b):
        d = math.dist(a, b)
        return sg * (b[1] - a[1]) / d * g, -sg * (b[0] - a[0]) / d * g

    mv = lambda p, v: (p[0] + v[0], p[1] + v[1])
    O = []
    for s in segs:
        a, b = nrm(s[0], s[1]), nrm(s[-2], s[-1])
        if len(s) == 2:
            O.append([mv(s[0], a), mv(s[1], a)])
            continue
        p, q = mv(s[0], a), mv(s[3], b)
        k = math.dist(p, q) / math.dist(s[0], s[3])
        O.append(
            [
                p,
                (p[0] + (s[1][0] - s[0][0]) * k, p[1] + (s[1][1] - s[0][1]) * k),
                (q[0] + (s[2][0] - s[3][0]) * k, q[1] + (s[2][1] - s[3][1]) * k),
                q,
            ]
        )
    for i in range(len(O)):
        A, B = O[i - 1], O[i]
        a0, a1, b0, b1 = A[-2], A[-1], B[0], B[1]
        d1 = (a1[0] - a0[0], a1[1] - a0[1])
        d2 = (b1[0] - b0[0], b1[1] - b0[1])
        den = d1[0] * d2[1] - d1[1] * d2[0]
        if abs(den) < 1e-3 * math.hypot(*d1) * math.hypot(*d2):
            continue
        t = ((b0[0] - a1[0]) * d2[1] - (b0[1] - a1[1]) * d2[0]) / den
        P = (a1[0] + t * d1[0], a1[1] + t * d1[1])
        if math.dist(P, a1) <= 4 * g:
            A[-1] = P
            B[0] = P
    return [O[0][0]] + [("L", s[1]) if len(s) == 2 else ("C",) + tuple(s[1:]) for s in O]


def ell(a, b, cx, cy, tilt=0, k=0.5522847):
    """ellipse with half axes a and b, its right side turned up by tilt degrees"""
    d = [
        (0, -b),
        ("C", (a * k, -b), (a, -b * k), (a, 0)),
        ("C", (a, b * k), (a * k, b), (0, b)),
        ("C", (-a * k, b), (-a, b * k), (-a, 0)),
        ("C", (-a, -b * k), (-a * k, -b), (0, -b)),
    ]
    return mapc([d], place(1, cx, cy, -tilt))


def sub(a, *bs):
    """a without the paths bs"""
    for b in bs:
        a = op(a, b, PathOp.DIFFERENCE, fix_winding=True)
    return a


def uni(a, *bs):
    """a joined with the paths bs"""
    for b in bs:
        a = op(a, b, PathOp.UNION, fix_winding=True)
    return a


def path_data(p):
    """pathops path -> svg path data without zero-length pieces"""
    o = ""
    cur = None
    for v, pts in p.segments:
        if v == "moveTo":
            o += "M" + " ".join(map(num, pts[0]))
            cur = pts[0]
        elif v in ("closePath", "endPath"):
            o += "Z"
        elif math.dist(cur, pts[-1]) >= 0.03:
            o += {"lineTo": "L", "curveTo": "C", "qCurveTo": "Q"}[v] + " ".join(
                num(c) for q in pts for c in q
            )
            cur = pts[-1]
    return o


def contour_data(cs):
    return path_data(path(cs))


def fill(colour, data):
    return f'<path fill="{colour}" d="{data}"/>'


def svg(size, body, label):
    """body: a list of elements on a square grid of the given size"""
    lines = "\n  ".join(body)
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {num(size)} {num(size)}" role="img" aria-label="{label}">\n  {lines}\n</svg>\n'
