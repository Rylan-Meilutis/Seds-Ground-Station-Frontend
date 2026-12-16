#!/usr/bin/env python3
"""Produce synthetic actool results for portable unsigned-bundle tests."""
import plistlib
import sys
from pathlib import Path

args = sys.argv[1:]
if args[2:4] == ["assetutil", "--info"]:
    # Normal fixture artwork is loose. A test can supply archive-only renditions.
    metadata = Path(args[4]).with_suffix(".json")
    print(metadata.read_text() if metadata.exists() else "[]")
    sys.exit(0)
assert args[:3] in (["--sdk", "iphoneos", "actool"], ["--sdk", "iphonesimulator", "actool"])
assert [args[i + 1] for i, arg in enumerate(args) if arg == "--target-device"] == ["iphone", "ipad"]
assert args[args.index("--app-icon") + 1] == "AppIcon"
assert args[args.index("--minimum-deployment-target") + 1] == "15.0"
names = [args[i + 1] for i, arg in enumerate(args) if arg == "--alternate-app-icon"]
partial = {}
output = Path(args[args.index("--compile") + 1])
(output / "Assets.car").write_bytes(b"synthetic compiled catalog")
for key, size in [("CFBundleIcons", "60"), ("CFBundleIcons~ipad", "76")]:
    def entry(name):
        image = name + size + "x" + size
        (output / (image + "@2x.png")).write_bytes(b"synthetic compiled icon")
        return {"CFBundleIconFiles": [image], "CFBundleIconName": name}
    partial[key] = {"CFBundlePrimaryIcon": entry("AppIcon"),
                    "CFBundleAlternateIcons": {name: entry(name) for name in names}}
Path(args[args.index("--output-partial-info-plist") + 1]).write_bytes(plistlib.dumps(partial))
