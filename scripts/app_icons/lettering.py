"""UBSEDS lettering of the team logo, traced from ubseds-1024.png in its own pixels.

The lettering and the planet-and-rings mark belong to UB SEDS."""

from geometry import Path, PathOp, ell, op, parse, path, sub, uni

X0, X1, Y0, Y1 = 176.8, 1024.3, 413.4, 615


def _bend(cx, cy, r, w, side):
    ring = sub(path(ell(r + w / 2, r + w / 2, cx, cy)), path(ell(r - w / 2, r - w / 2, cx, cy)))
    h = [
        [
            (cx, cy - 99),
            ("L", (cx + side * 99, cy - 99)),
            ("L", (cx + side * 99, cy + 99)),
            ("L", (cx, cy + 99)),
        ]
    ]
    return op(ring, path(h), PathOp.INTERSECTION, fix_winding=True)


def _bar(x0, x1, y, w):
    return path(
        [[(x0, y - w / 2), ("L", (x1, y - w / 2)), ("L", (x1, y + w / 2)), ("L", (x0, y + w / 2))]]
    )


def lettering():
    U = "M176.8 419.7H194.8V599H241V419.7H258.2V601C258.2 608.3 252.3 614.3 245 614.3H190C182.7 614.3 176.8 608.3 176.8 601Z"
    B = "M289.3 419.7H354C361 419.7 366.8 425.3 366.8 432.5V491C366.8 497 364 501.5 359.5 504.5L347.5 512.2L359.5 519.5C364.5 522.8 367.4 527 367.4 533V601.5C367.4 608.6 361.5 614.3 354.5 614.3H289.3Z"
    B1 = "M306.7 435.2H349.5V493.7L332.5 505.2H306.7Z"
    B2 = "M306.7 519.2H332.5L349.5 530.3V599H306.7Z"
    w = 37.7
    s = []
    # first S
    s += [
        _bar(474.5, 718.5, 433.8, w),
        _bend(474.5, 474.0, 40.2, w, -1),
        _bar(474.4, 511.1, 514.3, w),
        _bend(511, 555.1, 40.8, w, 1),
        _bar(433, 511.1, 595.9, w),
        path(ell(w / 2, w / 2, 433, 595.9)),
    ]
    # E and D share an ellipse
    s += [
        sub(
            path(ell(140, 99.4, 718.5, 514.2, 0, 0.588)),
            path(ell(103, 61.6, 718.5, 514.2, 0, 0.588)),
        ),
        path([[(699.4, 430), ("L", (737.6, 430)), ("L", (737.6, 598)), ("L", (699.4, 598))]]),
        _bar(596, 665, 514.3, w * 0.97),
        path(ell(w * 0.485, w * 0.485, 665, 514.3)),
    ]
    # last S
    s += [
        _bar(718.5, 962.6, 594.4, w),
        _bend(962.5, 553.8, 40.6, w, 1),
        _bar(925.9, 962.6, 513.2, w),
        _bend(926, 472.8, 40.4, w, -1),
        _bar(925.9, 1005.4, 432.4, w),
        path(ell(w / 2, w / 2, 1005.4, 432.4)),
    ]
    return uni(path(parse(U)), sub(path(parse(B)), path(parse(B1)), path(parse(B2))), uni(*s))


_L = lettering()


def ubseds(cx, cy, width):
    """the lettering centred on cx,cy; never turned, mirrored or stretched"""
    k = width / (X1 - X0)
    p = Path()
    q = p.getPen()
    f = lambda a: (cx + (a[0] - (X0 + X1) / 2) * k, cy + (a[1] - (Y0 + Y1) / 2) * k)
    for v, pts in _L.segments:
        if v in ("closePath", "endPath"):
            q.closePath()
        else:
            getattr(q, v)(*[f(a) for a in pts])
    return p
