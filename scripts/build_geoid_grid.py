"""Writes the 1-degree EGM96 geoid grid at the end of
station_ui/rendering/three/terrain.js (between BEGIN/END EGM96 GRID) for the 3D map (WGS84 ellipsoid heights to EGM96 orthometric, the DEM's datum).

Source: NGA's EGM96 15-minute geoid grid as PROJ distributes it
(https://cdn.proj.org/us_nga_egm96_15.tif, public domain, NGA). Run once with
that file (needs numpy and Pillow); the output is committed, so building the
app never downloads anything:

    python3 scripts/build_geoid_grid.py us_nga_egm96_15.tif

The grid keeps every 4th sample (1 degree, 181 x 360) rounded to whole
metres (int8). Against the full 15-minute grid, bilinear interpolation of the
1-degree grid is off by 0.45 m RMS and 1.8 m at the 99th percentile; the
worst case (13.7 m) is over a few deep trenches and the steepest mountain
geoid slopes. Rounding adds at most 0.5 m. Phone GPS altitude is good to
5-15 m vertically, so the grid is not the limit.
"""
import base64
import sys
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]


def main(source):
    grid = np.array(Image.open(source), dtype=np.float64)
    if grid.shape != (721, 1440):
        raise SystemExit(f"unexpected grid {grid.shape}; want the 15-minute EGM96 grid (721 x 1440)")
    coarse = np.rint(grid[::4, ::4]).astype(np.int8)  # 181 rows (90..-90), 360 columns (-180..179)
    data = base64.b64encode(coarse.tobytes()).decode("ascii")
    lines = [data[i : i + 120] for i in range(0, len(data), 120)]
    out = ROOT / "station_ui/rendering/three/terrain.js"
    text = out.read_text(encoding="utf-8")
    begin, end = "// BEGIN EGM96 GRID\n", "// END EGM96 GRID\n"
    head, rest = text.split(begin, 1)
    _, tail = rest.split(end, 1)
    grid_js = "const EGM96_1DEG_BASE64 =\n" + "\n".join(
        f"  '{line}'{' +' if i < len(lines) - 1 else ';'}" for i, line in enumerate(lines)
    ) + "\n"
    out.write_text(head + begin + grid_js + end + tail, encoding="utf-8")
    print(f"wrote {out} ({out.stat().st_size} bytes)")


if __name__ == "__main__":
    main(sys.argv[1])
