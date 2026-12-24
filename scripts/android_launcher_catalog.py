"""Generate or verify both packaged Android launcher manifests and their Java lookup."""
import argparse
import json
import re
from pathlib import Path
from xml.etree import ElementTree

CATALOG = Path("icons/app-icons.json")
JAVA = Path("platform/android/launcher/java/com/ubseds/gs26/icons/LauncherCatalog.java")
# Real app activity of each package. The aliases open it through ENTRY (LauncherEntry.java).
MANIFESTS = {"platform/android/AndroidManifest.xml": "dev.dioxus.main.MainActivity",
             "watch/wear/app/src/main/AndroidManifest.xml": "com.ubseds.gs26.wear.MainActivity"}
ENTRY = "com.ubseds.gs26.icons.LauncherEntry"
START = "        <!-- Begin generated launcher aliases (scripts/android_launcher_catalog.py). -->"
END = "        <!-- End generated launcher aliases. -->"


def load(root):
    data = json.loads((root / CATALOG).read_text(encoding="utf-8"))
    icons, retired = data["icons"], data["retired"]
    ids = [icon["id"] for icon in icons] + retired
    if not icons or icons[0]["id"] != "station":
        raise ValueError("The default Android launcher must preserve the installed station alias")
    if len(set(ids)) != len(ids) or any(not re.fullmatch("[a-z]+", item) for item in ids):
        raise ValueError("Active and retired launcher IDs must be unique lowercase names")
    legacy = [icon["android_legacy_index"] for icon in icons if "android_legacy_index" in icon]
    if len(set(legacy)) != len(legacy) or any(type(i) is not int or i < 0 for i in legacy):
        raise ValueError("Invalid historical Android launcher index")
    return icons, retired


def java_source(icons):
    def strings(values):
        return ", ".join(json.dumps(value, ensure_ascii=True) for value in values)
    ids = strings(icon["id"] for icon in icons)
    names = strings(icon["name"]["en"] for icon in icons)
    slots = ", ".join(str(icon.get("android_legacy_index", -1)) for icon in icons)
    return f"""// Generated from icons/app-icons.json by scripts/android_launcher_catalog.py.
package com.ubseds.gs26.icons;

import java.util.Arrays;
import java.util.Collections;
import java.util.List;

public final class LauncherCatalog {{
    private LauncherCatalog() {{}}
    public static final List<String> IDS = Collections.unmodifiableList(Arrays.asList({ids}));
    public static final List<String> LABELS = Collections.unmodifiableList(Arrays.asList({names}));
    private static final int[] HISTORICAL_INDICES = {{{slots}}};

    static int fromLegacyIndex(int value) {{
        if (value < 0) return -1;
        for (int index = 0; index < HISTORICAL_INDICES.length; index++) {{
            if (HISTORICAL_INDICES[index] == value) return index;
        }}
        return -1;
    }}
}}
"""


def entry_xml(app):
    # Own empty affinity: the alias's task is never the app's task, so disabling an alias
    # does not close the app.
    return f'''        <activity
            android:name="{ENTRY}"
            android:exported="true"
            android:taskAffinity=""
            android:excludeFromRecents="true"
            android:noHistory="true"
            android:theme="@android:style/Theme.NoDisplay">
            <meta-data android:name="com.ubseds.gs26.app_activity" android:value="{app}" />
        </activity>'''


def alias_xml(item, target, default, retired):
    artwork = "ic_launcher" if default or retired else "ic_launcher_" + item
    marker = ('            <meta-data android:name="com.ubseds.gs26.retired" android:value="true" />\n'
              if retired else "")
    return f'''        <activity-alias
            android:name="com.ubseds.gs26.launcher.{item.capitalize()}"
            android:targetActivity="{target}"
            android:exported="true"
            android:enabled="{str(default).lower()}"
            android:icon="@mipmap/{artwork}"
            android:label="@string/app_name">
{marker}            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity-alias>'''


def sync(root, write=False):
    icons, retired = load(root)
    expected = {JAVA: java_source(icons)}
    for manifest, app_activity in MANIFESTS.items():
        path = root / manifest
        source = path.read_text(encoding="utf-8")
        if source.count(START) != 1 or source.count(END) != 1:
            raise ValueError(f"Missing launcher alias boundaries in {manifest}")
        beginning, rest = source.split(START)
        _, ending = rest.split(END)
        aliases = [alias_xml(icon["id"], ENTRY, i == 0, False) for i, icon in enumerate(icons)]
        aliases += [alias_xml(item, ENTRY, False, True) for item in retired]
        rendered = (beginning + START + "\n" + "\n\n".join([entry_xml(app_activity)] + aliases)
                    + "\n" + END + ending)
        app = ElementTree.fromstring(rendered).find("application")
        category = "{http://schemas.android.com/apk/res/android}name"
        launchers = [node for node in app if any(item.get(category) == "android.intent.category.LAUNCHER"
                     for item in node.iter("category"))]
        if len(launchers) != len(aliases):
            raise ValueError(f"Unexpected Android launcher outside generated aliases in {manifest}")
        expected[Path(manifest)] = rendered
    stale = []
    for name, content in expected.items():
        dest = root / name
        if not dest.exists() or dest.read_text(encoding="utf-8") != content:
            if write:
                dest.write_text(content, encoding="utf-8", newline="\n")
            else:
                stale.append(str(name))
    if stale:
        raise ValueError("Stale Android launcher files: " + ", ".join(stale)
                         + ". Run scripts/android_launcher_catalog.py --write.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    command = parser.add_mutually_exclusive_group(required=True)
    command.add_argument("--check", action="store_true")
    command.add_argument("--write", action="store_true")
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    args = parser.parse_args()
    try:
        sync(args.root, args.write)
    except (OSError, ValueError, KeyError) as error:
        parser.exit(1, f"{error}\n")
