"""Make every app icon file from the drawings in scripts/app_icons, or check the committed ones.

    python3 scripts/generate_app_icons.py           write all files (docs/app-icons.md: tools)
    python3 scripts/generate_app_icons.py --check   every platform has every icon in every size

The files are committed, so an app build runs neither. The check needs Pillow only. The same
drawings and tool versions give the same bytes; scripts/app_icons/files.json holds the hashes."""

import argparse
import hashlib
import io
import json
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCES = ROOT / "scripts/app_icons"
MANIFEST = SOURCES / "files.json"

# id -> name in the app. The first one is the default; "ubseds" is the icon used before these.
ICONS = {
    "station": "Ground station",
    "dish": "Dish and planet",
    "pad": "Launch pad",
    "mono": "One colour",
    "ubseds": "UB SEDS",
}
DEFAULT = next(iter(ICONS))
DRAWN = [k for k in ICONS if k != "ubseds"]
THEMED = [k for k in DRAWN if k != "mono"]  # with a light version; "mono" is always dark
TILE = {"dark": "#0b1628", "light": "#ffffff", "mono": "#05080f", "ubseds": "#1e1f22"}
MONO = {"dark": "#edf3ff", "light": "#0f172a"}  # the one-colour symbol on dark and on light

APP = "icons/app"
CATALOG = "assets/Assets.xcassets"
ANDROID = "platform/android/res"
WEAR = "watch/wear/app/src/main/res"
WATCHOS = "watch/apple/GS26Watch/Assets.xcassets/AppIcon.appiconset/AppIcon.png"
DENSITIES = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}
DESKTOP = (16, 24, 32, 48, 64, 128, 256, 512)
ICO = (256, 128, 64, 48, 32, 24, 16)
ICNS = {
    "ic07": 128,
    "ic08": 256,
    "ic09": 512,
    "ic10": 1024,
    "ic11": 32,
    "ic12": 64,
    "ic13": 256,
    "ic14": 512,
}
# The default icon under the names that Dioxus.toml, build.rs, main.rs and build.py use.
DEFAULT_PNG = {
    "assets/icon.png": 512,
    "icons/32x32.png": 32,
    "icons/64x64.png": 64,
    "icons/128x128.png": 128,
    "icons/128x128@2x.png": 256,
    "icons/256x256.png": 256,
    "icons/512x512.png": 512,
    "icons/icon.png": 512,
}
LOOSE_IOS = {"60x60@2x": 120, "60x60@3x": 180, "76x76@2x": 152, "83.5x83.5@2x": 167}
# The old icon's own files, kept as they were.
KEPT = {f"{APP}/ubseds/icon.ico", f"{APP}/ubseds/icon.icns"}
# FlightForge's page in the menu: 24 grid, one line of 1.5 in the menu's colour.
FLIGHTFORGE_MENU = (
    "M17.37 1.25C17.97 3.8 17.4 5.57 16.41 7.08L14.44 10.09L14.9 13.02L13.91 14.53L6.56 9.7L7.5"
    "5 8.19L10.43 7.45L12.4 4.44C13.39 2.94 14.8 1.71 17.37 1.25ZM2.75 17.25H21.25C20.2 19.4 17"
    ".4 19.6 15.2 19.8L16.5 22.25H7.5L8.8 19.8H2.75ZM6.6 14.3L7.6 12.8"
)


def iconset(icon):
    """Name of the icon in the iOS asset catalog."""
    return "AppIcon" if icon == DEFAULT else f"AppIcon-{icon}"


def launcher(icon):
    """Name of the icon in the Android resources."""
    return "ic_launcher" if icon == DEFAULT else f"ic_launcher_{icon}"


def ios_pictures(icon):
    """Appearance -> file. The old icon has one picture; iOS derives the others."""
    if icon == "ubseds":
        return {"any": "any.png"}
    if icon == "mono":
        return {"any": "any.png", "dark": "any.png", "tinted": "tinted.png"}
    return {"any": "any.png", "dark": "dark.png", "tinted": "tinted.png"}


def expected():
    """Every file -> what the check looks for: a picture's (size, has transparency), the sizes in
    an ICO or ICNS, or None for text."""
    out = {"icons/menu/flightforge.svg": None, "icons/favicon.png": (48, True)}
    for icon in ICONS:
        folder = f"{APP}/{icon}"
        for size in DESKTOP:
            out[f"{folder}/{size}.png"] = (size, True)
        out[f"{folder}/icon.ico"] = sorted(ICO)
        out[f"{folder}/icon.icns"] = sorted(ICNS.values())
        out[f"{folder}/favicon.png"] = (48, True)
        for theme in ("dark", "light"):
            out[f"{folder}/preview-{theme}.png"] = (256, False)
            if icon in DRAWN:
                out[f"{folder}/symbol-{theme}.svg"] = None
                out[f"{folder}/symbol-no-text-{theme}.svg"] = None
        if icon in DRAWN:
            out[f"{folder}/favicon.svg"] = None
        name = f"{CATALOG}/{iconset(icon)}.appiconset"
        out[f"{name}/Contents.json"] = None
        for picture in ios_pictures(icon).values():
            out[f"{name}/{picture}"] = (1024, False)
        name = launcher(icon)
        out[f"{ANDROID}/mipmap-anydpi-v26/{name}.xml"] = None
        for density, factor in DENSITIES.items():
            folder = f"{ANDROID}/mipmap-{density}"
            out[f"{folder}/{name}.webp"] = (round(48 * factor), True)
            out[f"{folder}/{name}_foreground.webp"] = (round(108 * factor), True)
            out[f"{folder}/{name}_monochrome.webp"] = (round(108 * factor), True)
    out[f"{ANDROID}/values/ic_launcher_colors.xml"] = None
    out.update({name: (size, True) for name, size in DEFAULT_PNG.items()})
    for name in ("assets/icon.ico", "icons/icon.ico"):
        out[name] = sorted(ICO)
    out["icons/icon.icns"] = sorted(ICNS.values())
    for name, size in LOOSE_IOS.items():
        out[f"assets/AppIcon{name}.png"] = (size, False)
    # The watches have one icon: neither system lets an app change it.
    out[WATCHOS] = (1024, False)
    for density, factor in DENSITIES.items():
        for layer in ("foreground", "monochrome"):
            out[f"{WEAR}/mipmap-{density}/ic_launcher_{layer}.png"] = (round(108 * factor), True)
    for name in ("ic_launcher", "ic_launcher_round"):
        out[f"{WEAR}/mipmap-anydpi/{name}.xml"] = None
    out[f"{WEAR}/values/colors.xml"] = None
    return out


# ---- check


def digest(path):
    data = path.read_bytes()
    if path.suffix in {".svg", ".xml", ".json", ".py", ".txt"}:
        data = data.replace(b"\r\n", b"\n")  # a Windows checkout
    return hashlib.sha256(data).hexdigest()


def sources():
    files = [p for p in SOURCES.iterdir() if p.is_file() and p != MANIFEST]
    return sorted(files + [Path(__file__).resolve()])


def icns_entries(data):
    """The pictures in an ICNS file, type -> PNG."""
    out, at = {}, 8
    if data[:4] != b"icns" or struct.unpack(">I", data[4:8])[0] != len(data):
        raise ValueError("not a whole ICNS file")
    while at < len(data):
        kind, length = data[at : at + 4].decode(), struct.unpack(">I", data[at + 4 : at + 8])[0]
        if length < 8:
            raise ValueError("broken ICNS entry")
        if kind != "TOC ":
            out[kind] = data[at + 8 : at + length]
        at += length
    return out


def problem(path, want):
    """What is wrong with one file, or None."""
    from PIL import Image

    if not path.is_file():
        return "missing"
    if want is None:
        return None
    try:
        if path.suffix == ".icns":
            found = []
            for kind, data in icns_entries(path.read_bytes()).items():
                with Image.open(io.BytesIO(data)) as image:
                    image.load()
                    if image.size != (ICNS[kind],) * 2:
                        return f"{kind} is {image.size}"
                    found.append(image.width)
            return None if sorted(found) == want else f"has sizes {sorted(found)}, not {want}"
        with Image.open(path) as image:
            image.load()
            if path.suffix == ".ico":
                found = sorted(w for w, _ in image.info["sizes"])
                return None if found == want else f"has sizes {found}, not {want}"
            size, clear = want
            if image.size != (size, size):
                return f"is {image.size}, not {size} px"
            if clear != (image.mode == "RGBA"):
                return f"is {image.mode}; " + ("no transparency" if clear else "must be opaque")
            if clear and image.getchannel("A").getextrema()[1] < 200:
                return "is empty"
    except (OSError, ValueError, KeyError) as error:
        return f"cannot be read: {error}"
    return None


def check(root=ROOT):
    """The list of problems."""
    want = expected()
    problems = [f"{name} {text}" for name, w in want.items() if (text := problem(root / name, w))]
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    changed = {p.relative_to(ROOT).as_posix(): digest(p) for p in sources()} != manifest["sources"]
    if changed:
        problems.append("the drawings or the script changed: run scripts/generate_app_icons.py")
    if set(manifest["files"]) != set(want):
        problems.append("files.json lists other files than the script makes")
    for name, value in manifest["files"].items():
        if (root / name).is_file() and digest(root / name) != value:
            problems.append(f"{name} is not the file the script made")
    # Files of an icon that was removed or renamed.
    for pattern in (f"{APP}/**/*", f"{CATALOG}/AppIcon*/*", f"{ANDROID}/mipmap-*/*"):
        for path in sorted(root.glob(pattern)):
            name = path.relative_to(root).as_posix()
            if path.is_file() and not path.name.startswith(".") and name not in want:
                problems.append(f"{name} belongs to no icon")
    return problems


# ---- generate


def build():
    """Every file -> its bytes."""
    sys.path.insert(0, str(SOURCES))
    import drawings
    from geometry import num, svg
    from PIL import Image, ImageChops, ImageFilter

    label = "Ground Station"
    big = {"station": drawings.station, "dish": drawings.dish, "pad": drawings.pad}
    small = {
        "station": drawings.small_station,
        "dish": drawings.small_dish,
        "pad": drawings.small_pad,
    }
    big["mono"], small["mono"] = big[DEFAULT], small[DEFAULT]

    def raster(source, size):
        command = ["rsvg-convert", "-w", str(size), "-h", str(size)]
        data = subprocess.run(command, input=source.encode(), capture_output=True, check=True)
        return Image.open(io.BytesIO(data.stdout)).convert("RGBA")

    def encode(image, kind="PNG"):
        data = io.BytesIO()
        options = {"lossless": True, "quality": 100, "method": 6} if kind == "WEBP" else {}
        image.save(data, kind, **(options or {"optimize": True}))
        return data.getvalue()

    def art(icon, theme, text="ink"):
        if icon == "mono":
            return big[icon](theme, MONO[theme], text and "cut")
        return big[icon](theme, None, text)

    def measure(icon):
        """Middle and size of the drawn box, middle and radius of the circle around the drawing."""
        alpha = raster(svg(96, art(icon, "dark", None), label), 384).getchannel("A")
        points = []
        for y in range(384):
            row = alpha.crop((0, y, 384, y + 1)).point(lambda v: 255 * (v > 40)).getbbox()
            if row:
                points += [((row[0] + 0.5) / 4, (y + 0.5) / 4), ((row[2] - 0.5) / 4, (y + 0.5) / 4)]
        xs, ys = zip(*points)
        box = ((min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2)
        x, y = box
        far = lambda: max(points, key=lambda p: (p[0] - x) ** 2 + (p[1] - y) ** 2)
        for i in range(1, 6000):
            px, py = far()
            x, y = x + (px - x) / (i + 1), y + (py - y) / (i + 1)
        px, py = far()
        radius = ((px - x) ** 2 + (py - y) ** 2) ** 0.5
        return box, max(max(xs) - min(xs), max(ys) - min(ys)), (x, y), radius

    measures = {k: measure(k) for k in THEMED}
    measures["mono"] = measures[DEFAULT]

    def move(x, y, scale, body):
        return [f'<g transform="translate({num(x)} {num(y)}) scale({scale:.4f})">', *body, "</g>"]

    def in_box(icon, size, part, body):
        (x, y), width, _, _ = measures[icon]
        k = part * size / width
        return move(size / 2 - x * k, size / 2 - y * k, k, body)

    def in_circle(icon, size, part, body):
        _, _, (x, y), radius = measures[icon]
        k = part * size / radius
        return move(size / 2 - x * k, size / 2 - y * k, k, body)

    def tile(size, colour, margin=0, corner=0):
        side = num(size - 2 * margin)
        at = num(margin)
        return (
            f'<rect x="{at}" y="{at}" width="{side}" height="{side}" rx="{num(corner)}"'
            f' fill="{colour}"/>'
        )

    def colour(icon, theme="dark"):
        return TILE[icon] if icon in TILE else TILE[theme]

    def square(icon, theme):
        """iOS: the whole square; the system rounds it."""
        body = [tile(1024, colour(icon, theme))] + in_box(icon, 1024, 0.76, art(icon, theme))
        return svg(1024, body, label)

    def tiny(icon, theme, size):
        return small[icon](theme, size, MONO[theme] if icon == "mono" else None)

    def mac(icon, size):
        """macOS: a tile with the system's margin. UBSEDS from 128 px."""
        back = colour(icon)
        if size <= 32:
            body = [tile(32, back, 1, 6)] + move(4, 4, 1, tiny(icon, "dark", 24))
            return raster(svg(32, body, label), size)
        text = "ink" if size >= 128 else None
        body = [tile(1024, back, 100, 185)] + in_box(icon, 1024, 0.62, art(icon, "dark", text))
        return raster(svg(1024, body, label), size)

    def desktop(icon, size):
        """Windows and Linux: no tile, colours that work on dark and light. UBSEDS from 64 px.
        The one-colour icon needs its tile."""
        text = "ink" if size >= 64 else None
        if icon == "mono":
            if size <= 32:
                grid, room = {16: (16, 12), 24: (16, 16), 32: (24, 24)}[size]
                at = (size - room) / 2
                body = [tile(size, TILE["mono"], 0, size / 6)]
                return raster(
                    svg(size, body + move(at, at, room / grid, tiny(icon, "dark", grid)), label),
                    size,
                )
            body = [tile(1024, TILE["mono"], 24, 200)]
            return raster(
                svg(1024, body + in_box(icon, 1024, 0.72, art(icon, "dark", text)), label), size
            )
        if size <= 32:
            grid = 16 if size == 16 else 24
            return raster(svg(grid, tiny(icon, "mid", grid), label), size)
        return raster(svg(96, big[icon]("dark", None, text, "mid"), label), size)

    def android(icon, size, text="ink", one=None):
        body = big[icon]("dark", one) if one else art(icon, "dark", text)
        return raster(svg(108, in_circle(icon, 108, 32.6 / 108, body), label), size)

    def favicon(icon):
        """Follows the browser's dark or light setting."""
        style = (
            "<style>.l{display:none}@media(prefers-color-scheme:light){.d{display:none}"
            ".l{display:inline}}</style>"
        )
        body = [style]
        for name, theme in (("d", "dark"), ("l", "light")):
            body += [f'<g class="{name}">', *tiny(icon, theme, 16), "</g>"]
        return svg(16, body, label)

    # The old icon, from its two pictures.
    logo = Image.open(SOURCES / "ubseds-512.png").convert("RGBA")
    logo_square = Image.open(SOURCES / "ubseds-1024.png").convert("RGB")
    logo_cut = logo.crop(logo.getbbox())

    def logo_layer(size, picture=logo_cut):
        """Inside Android's safe zone, the circle of 66 in 108."""
        k = 2 * 32.6 / 108 * size / (picture.width**2 + picture.height**2) ** 0.5
        small_logo = picture.resize(
            (round(picture.width * k), round(picture.height * k)), Image.LANCZOS
        )
        layer = Image.new("RGBA", (size, size))
        layer.paste(small_logo, ((size - small_logo.width) // 2, (size - small_logo.height) // 2))
        return layer

    def logo_silhouette():
        """One colour: the black letters, and the blue planet with a gap around them."""
        red, _, blue, alpha = logo_cut.split()
        is_blue = ImageChops.subtract(blue, red).point(lambda v: 255 if v > 60 else v * 255 // 60)
        letters = ImageChops.multiply(ImageChops.invert(is_blue), alpha)
        # Anti-aliased edges of the planet are not letters.
        letters = letters.filter(ImageFilter.MinFilter(3)).filter(ImageFilter.MaxFilter(3))
        gap = letters.filter(ImageFilter.MaxFilter(9))
        planet = ImageChops.multiply(ImageChops.multiply(is_blue, alpha), ImageChops.invert(gap))
        picture = Image.new("RGBA", logo_cut.size)
        picture.putalpha(ImageChops.lighter(letters, planet))
        return picture

    silhouette = logo_silhouette()

    def ico(icon):
        pictures = [desktop(icon, s) for s in ICO]
        data = io.BytesIO()
        pictures[0].save(data, "ICO", sizes=[p.size for p in pictures], append_images=pictures[1:])
        return data.getvalue()

    def icns(icon):
        entries = [(kind.encode(), encode(mac(icon, size))) for kind, size in ICNS.items()]
        size = lambda data: struct.pack(">I", len(data) + 8)
        contents = b"".join(kind + size(data) for kind, data in entries)
        entries.insert(0, (b"TOC ", contents))
        body = b"".join(kind + size(data) + data for kind, data in entries)
        return b"icns" + size(body) + body

    def legacy(icon, size):
        """Android 7: no adaptive icon, so the launcher draws this picture as it is."""
        disc = raster(svg(48, [tile(48, colour(icon), 2, 22)], label), size)
        layer = (
            logo_layer(size * 3 // 2) if icon == "ubseds" else android(icon, size * 3 // 2, None)
        )
        edge = (layer.width - size) // 2
        disc.alpha_composite(layer.crop((edge, edge, edge + size, edge + size)))
        return disc

    def xml(body):
        return (
            '<?xml version="1.0" encoding="utf-8"?>\n'
            "<!-- Made by scripts/generate_app_icons.py. -->\n" + body
        ).encode()

    def adaptive(name, background):
        return xml(
            '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
            f'    <background android:drawable="@color/{background}" />\n'
            f'    <foreground android:drawable="@mipmap/{name}_foreground" />\n'
            f'    <monochrome android:drawable="@mipmap/{name}_monochrome" />\n'
            "</adaptive-icon>\n"
        )

    def colours(names):
        lines = "".join(f'    <color name="{n}">{c}</color>\n' for n, c in names)
        return xml(f"<resources>\n{lines}</resources>\n")

    out = {}
    for icon in ICONS:
        folder = f"{APP}/{icon}"
        drawn = icon in DRAWN
        for size in DESKTOP:
            picture = desktop(icon, size) if drawn else logo.resize((size, size), Image.LANCZOS)
            out[f"{folder}/{size}.png"] = encode(picture)
        if drawn:
            out[f"{folder}/icon.ico"], out[f"{folder}/icon.icns"] = ico(icon), icns(icon)
            out[f"{folder}/favicon.svg"] = favicon(icon).encode()
            mini = svg(16, tiny(icon, "mid", 16), label) if icon != "mono" else None
            picture = raster(mini, 48) if mini else desktop(icon, 48)
            out[f"{folder}/favicon.png"] = encode(picture)
        else:
            for name in sorted(KEPT):
                out[name] = (ROOT / name).read_bytes()
            out[f"{folder}/favicon.png"] = out[f"{folder}/48.png"]
        pictures = {}
        for theme in ("dark", "light"):
            if drawn:
                for name, text in (("symbol", "ink"), ("symbol-no-text", None)):
                    source = svg(96, art(icon, theme, text), label)
                    out[f"{folder}/{name}-{theme}.svg"] = source.encode()
            shown = theme if icon in THEMED else "dark"
            picture = raster(square(icon, shown), 1024).convert("RGB") if drawn else logo_square
            pictures[theme] = picture
            preview = picture.resize((256, 256), Image.LANCZOS)
            out[f"{folder}/preview-{theme}.png"] = encode(preview)

        # iOS and iPadOS
        name = f"{CATALOG}/{iconset(icon)}.appiconset"
        files = ios_pictures(icon)
        out[f"{name}/{files['any']}"] = encode(pictures["light"])
        if icon in THEMED:
            out[f"{name}/dark.png"] = encode(pictures["dark"])
        if drawn:
            body = in_box(icon, 1024, 0.76, big[icon]("dark", "#ffffff", "cut"))
            tinted = raster(svg(1024, [tile(1024, "#000000"), *body], label), 1024)
            out[f"{name}/tinted.png"] = encode(tinted.convert("RGB"))
        slots = []
        for appearance in ("any", "dark", "tinted"):
            slot = {"idiom": "universal", "platform": "ios", "size": "1024x1024"}
            if appearance != "any":
                slot["appearances"] = [{"appearance": "luminosity", "value": appearance}]
            if appearance in files:
                slot["filename"] = files[appearance]
            slots.append(slot)
        catalog = {"images": slots, "info": {"author": "xcode", "version": 1}}
        out[f"{name}/Contents.json"] = (
            json.dumps(catalog, indent=2, sort_keys=True) + "\n"
        ).encode()
        if icon == DEFAULT:
            for size_name, size in LOOSE_IOS.items():
                picture = pictures["light"].resize((size, size), Image.LANCZOS)
                out[f"assets/AppIcon{size_name}.png"] = encode(picture)

        # Android. UBSEDS from xxhdpi: below, the letters are too small to read.
        name = launcher(icon)
        background = name + "_background"
        out[f"{ANDROID}/mipmap-anydpi-v26/{name}.xml"] = adaptive(name, background)
        for density, factor in DENSITIES.items():
            folder, size = f"{ANDROID}/mipmap-{density}", round(108 * factor)
            text = "ink" if factor >= 3 else None
            front = android(icon, size, text) if drawn else logo_layer(size)
            one = android(icon, size, one="#000000") if drawn else logo_layer(size, silhouette)
            out[f"{folder}/{name}.webp"] = encode(legacy(icon, round(48 * factor)), "WEBP")
            out[f"{folder}/{name}_foreground.webp"] = encode(front, "WEBP")
            out[f"{folder}/{name}_monochrome.webp"] = encode(one, "WEBP")
            if icon == DEFAULT:
                wear = f"{WEAR}/mipmap-{density}/ic_launcher"
                out[f"{wear}_foreground.png"] = encode(android(icon, size, None))
                out[f"{wear}_monochrome.png"] = encode(one)
    names = [(launcher(icon) + "_background", colour(icon)) for icon in ICONS]
    out[f"{ANDROID}/values/ic_launcher_colors.xml"] = colours(names)

    # The default icon's other places
    default = f"{APP}/{DEFAULT}"
    for name, size in DEFAULT_PNG.items():
        out[name] = out[f"{default}/{size}.png"]
    for name in ("assets/icon.ico", "icons/icon.ico"):
        out[name] = out[f"{default}/icon.ico"]
    out["icons/icon.icns"] = out[f"{default}/icon.icns"]
    out["icons/favicon.png"] = out[f"{default}/favicon.png"]
    watch = [tile(1024, colour(DEFAULT))]
    watch += in_circle(DEFAULT, 1024, 0.45, art(DEFAULT, "dark", None))
    out[WATCHOS] = encode(raster(svg(1024, watch, label), 1024).convert("RGB"))
    for name in ("ic_launcher", "ic_launcher_round"):
        out[f"{WEAR}/mipmap-anydpi/{name}.xml"] = adaptive("ic_launcher", "ic_launcher_background")
    out[f"{WEAR}/values/colors.xml"] = colours([("ic_launcher_background", colour(DEFAULT))])
    out["icons/menu/flightforge.svg"] = (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"'
        ' stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">'
        f'<path d="{FLIGHTFORGE_MENU}"/></svg>\n'
    ).encode()
    return out


def generate():
    files = build()
    for name, data in files.items():
        path = ROOT / name
        path.parent.mkdir(parents=True, exist_ok=True)
        if not path.is_file() or path.read_bytes() != data:
            path.write_bytes(data)
            print(name)
    manifest = {
        "sources": {p.relative_to(ROOT).as_posix(): digest(p) for p in sources()},
        "files": {name: digest(ROOT / name) for name in sorted(files)},
    }
    MANIFEST.write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8", newline="\n")


def main():
    parser = argparse.ArgumentParser(description="Make or check the app icon files.")
    parser.add_argument("--check", action="store_true", help="only check the committed files")
    if not parser.parse_args().check:
        generate()
    problems = check()
    print("\n".join(problems) or f"{len(expected())} icon files are complete")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
