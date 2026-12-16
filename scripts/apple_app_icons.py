"""Package the existing Apple icon sets for an unsigned app bundle."""

import json
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


def alternate_names(root):
    catalog = json.loads((root / "icons/app-icons.json").read_text(encoding="utf-8"))
    ids = [entry["id"] for entry in catalog["icons"]]
    if not ids or ids[0] != "station" or len(set(ids)) != len(ids) or any(
        not re.fullmatch(r"[a-z]+", icon) for icon in ids
    ):
        raise ValueError("Invalid app icon catalog.")
    return ["AppIcon-" + icon for icon in ids[1:]]


def icon_references(entry, name, family):
    if not isinstance(entry, dict) or entry.get("CFBundleIconName", name) != name:
        raise ValueError(f"The asset compiler returned an invalid entry for {name}.")
    files = entry.get("CFBundleIconFiles", [])
    if not isinstance(files, list) or (not files and entry.get("CFBundleIconName") != name):
        raise ValueError(f"The asset compiler did not identify any artwork for {name}.")
    for filename in files:
        if not isinstance(filename, str) or not filename or Path(filename).name != filename:
            raise ValueError(f"The asset compiler returned an invalid image name for {name}.")
    # With only CFBundleIconName the resource must exist inside Assets.car.
    return [(family, filename, False) for filename in files] or [(family, name, True)]


IMAGE_NAME = re.compile(r"(.+?)(?:@([1-9][0-9]*)x)?(?:~(iphone|ipad))?")
DEVICE_FAMILIES = {"phone": "iphone", "pad": "ipad", 1: "iphone", 2: "ipad", 0: "universal"}


def matches_image(requested, actual, family, *, idiom="universal", scale=None):
    # Apple filenames can omit the extension, display scale and device modifier.
    want = IMAGE_NAME.fullmatch(requested.removesuffix(".png"))
    found = IMAGE_NAME.fullmatch(actual.removesuffix(".png"))
    if not want or not found or want[1] != found[1]:
        return False
    device = DEVICE_FAMILIES.get(idiom, idiom)
    if device not in ("universal", family) or want[3] not in (None, family):
        return False
    if found[3] not in (None, family) or (want[3] and (found[3] or device) != want[3]):
        return False
    return not want[2] or want[2] == (found[2] or str(scale))


def validate_artwork(references, output, platform):
    images = [p.name for p in output.glob("*.png") if p.is_file() and p.stat().st_size]
    catalog = None
    for family, name, catalog_only in sorted(set(references)):
        if not catalog_only and any(matches_image(name, image, family) for image in images):
            continue
        if catalog is None:
            listing = subprocess.check_output(
                ["xcrun", "--sdk", platform, "assetutil", "--info", str(output / "Assets.car")], text=True,
            )
            catalog = json.loads(listing)
        for item in catalog:
            if not isinstance(item, dict):
                continue
            kind = item.get("AssetType", "").lower()
            if kind and "image" not in kind and "icon" not in kind:
                continue
            rendition = item.get("RenditionName")
            if isinstance(rendition, str):
                parsed = IMAGE_NAME.fullmatch(rendition.removesuffix(".png"))
                if parsed and parsed[3] not in (None, family):
                    continue
            if any(isinstance(item.get(key), str) and matches_image(
                name, item[key], family, idiom=item.get("Idiom", "universal"), scale=item.get("Scale"),
            ) for key in ("Name", "RenditionName")):
                break
        else:
            raise ValueError(f"The asset compiler did not produce {family} artwork for {name}.")


def install_ios(root, app, platform, minimum):
    if platform not in ("iphoneos", "iphonesimulator"):
        raise ValueError("Unknown iOS icon platform.")
    names = alternate_names(root)
    catalog = root / "assets/Assets.xcassets"
    for name in ["AppIcon", *names]:
        if not (catalog / (name + ".appiconset") / "Contents.json").is_file():
            raise ValueError(f"The asset catalog is missing {name}.")
    with tempfile.TemporaryDirectory(prefix="gs26-ios-icons-") as directory:
        output = Path(directory) / "compiled"
        output.mkdir()
        partial = Path(directory) / "partial.plist"
        command = [
            "xcrun", "--sdk", platform, "actool", str(root / "assets/Assets.xcassets"),
            "--compile", str(output), "--platform", platform, "--minimum-deployment-target", minimum,
            "--target-device", "iphone", "--target-device", "ipad", "--app-icon", "AppIcon",
            "--output-partial-info-plist", str(partial),
        ]
        for name in names:
            command.extend(["--alternate-app-icon", name])
        subprocess.run(command, check=True)
        generated = plistlib.loads(partial.read_bytes())
        plist = app / "Info.plist"
        previous = plist.read_bytes()
        info = plistlib.loads(previous)
        references = []
        for key, family in (("CFBundleIcons", "iphone"), ("CFBundleIcons~ipad", "ipad")):
            icons = generated.get(key, {})
            if not icons.get("CFBundlePrimaryIcon") or set(icons.get("CFBundleAlternateIcons", {})) != set(names):
                raise ValueError(f"The asset compiler did not register every icon in {key}.")
            info[key] = icons
            references.extend(icon_references(icons["CFBundlePrimaryIcon"], "AppIcon", family))
            for name, entry in icons["CFBundleAlternateIcons"].items():
                references.extend(icon_references(entry, name, family))
        if not (output / "Assets.car").is_file() or not (output / "Assets.car").stat().st_size:
            raise ValueError("The asset compiler did not produce the app catalog.")
        validate_artwork(references, output, platform)
        shutil.copy2(output / "Assets.car", app / "Assets.car")
        for image in sorted(output.glob("*.png")):
            shutil.copy2(image, app / image.name)
        # Keep the previous loose icons until their replacements have passed validation.
        for old in app.glob("AppIcon*.png"):
            if not (output / old.name).exists():
                old.unlink()
        fmt = plistlib.FMT_BINARY if previous.startswith(b"bplist") else plistlib.FMT_XML
        plist.write_bytes(plistlib.dumps(info, fmt=fmt, sort_keys=False))


def install_macos(root, app):
    resources = app / "Contents/Resources/AppIcons"
    resources.mkdir(parents=True, exist_ok=True)
    for name in alternate_names(root):
        icon = name.removeprefix("AppIcon-")
        shutil.copy2(root / "icons/app" / icon / "icon.icns", resources / (icon + ".icns"))


if __name__ == "__main__":
    family, root, app, *options = sys.argv[1:]
    if family == "ios":
        install_ios(Path(root), Path(app), *options)
    elif family == "macos" and not options:
        install_macos(Path(root), Path(app))
    else:
        raise SystemExit("Expected ios or macos and its bundle parameters.")
