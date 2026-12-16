"""Generate the two inert APKs used by PhoneUpgradeInstrumentation."""
import argparse
import copy
import json
from pathlib import Path
import tomllib
import xml.etree.ElementTree as ET


ROOT = Path(__file__).resolve().parents[2]
ANDROID = ROOT / "platform/android"
ATTR = "{http://schemas.android.com/apk/res/android}"
ET.register_namespace("android", ATTR[1:-1])


def fixture_manifest(retired):
    manifest = ET.Element("manifest")
    application = ET.SubElement(manifest, "application", {ATTR + "label": "Launcher upgrade fixture"})
    ET.SubElement(application, "activity", {
        ATTR + "name": "dev.dioxus.main.MainActivity",
        ATTR + "exported": "true",
        ATTR + "launchMode": "singleTask",
    })
    installed = ET.parse(ANDROID / "AndroidManifest.xml").getroot().find("application")
    for source in installed.findall("activity-alias"):
        alias = copy.deepcopy(source)
        del alias.attrib[ATTR + "icon"]
        del alias.attrib[ATTR + "label"]
        application.append(alias)
    old = copy.deepcopy(next(alias for alias in application.findall("activity-alias")
                             if alias.get(ATTR + "name") == "com.ubseds.gs26.launcher.Station"))
    old.set(ATTR + "name", "com.ubseds.gs26.launcher.Former")
    old.set(ATTR + "enabled", "false")
    application.append(old)
    if retired:
        ET.SubElement(old, "meta-data", {ATTR + "name": "com.ubseds.gs26.retired", ATTR + "value": "true"})
    return ET.tostring(manifest, encoding="unicode")


def generate(destination):
    versions = tomllib.loads((ROOT / "watch/wear/gradle/libs.versions.toml").read_text())["versions"]
    files = {
        "build.gradle.kts": f"""plugins {{
    id("com.android.application") version "{versions["agp"]}" apply false
    id("org.jetbrains.kotlin.jvm") version "{versions["kotlin"]}" apply false
}}
""",
        "gradle.properties": "org.gradle.workers.max=1\norg.gradle.jvmargs=-Xmx1536m -Dfile.encoding=UTF-8\n",
        "settings.gradle.kts": """pluginManagement { repositories { google(); mavenCentral(); gradlePluginPortal() } }
dependencyResolutionManagement { repositories { google(); mavenCentral() } }
rootProject.name = "launcher-upgrade-fixture"
include(":app")
""",
        "app/build.gradle.kts": f"""plugins {{ id("com.android.application") }}
android {{
    namespace = "com.ubseds.gs26.upgradefixture"
    compileSdk {{ version = release(37) {{ minorApiLevel = 2 }} }}
    defaultConfig {{
        applicationId = "com.ubseds.gs26.upgradefixture"
        minSdk = 24
        targetSdk = 36
        testInstrumentationRunner = "com.ubseds.gs26.icons.PhoneUpgradeInstrumentation"
    }}
    flavorDimensions += "revision"
    productFlavors {{
        create("prior") {{ dimension = "revision"; versionCode = 1 }}
        create("updated") {{ dimension = "revision"; versionCode = 2 }}
    }}
    sourceSets["main"].java.directories.add({json.dumps(str(ANDROID / "launcher/java"))})
    sourceSets["main"].java.directories.add({json.dumps(str(ANDROID / "java"))})
    compileOptions {{ sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }}
}}
""",
        "app/src/main/AndroidManifest.xml": "<manifest/>",
        "app/src/prior/AndroidManifest.xml": fixture_manifest(False),
        "app/src/updated/AndroidManifest.xml": fixture_manifest(True),
        "app/src/main/java/dev/dioxus/main/MainActivity.java":
            "package dev.dioxus.main;\npublic class MainActivity extends android.app.Activity {}\n",
        "app/src/androidTest/java/com/ubseds/gs26/icons/PhoneUpgradeInstrumentation.java":
            (Path(__file__).parent / "PhoneUpgradeInstrumentation.java").read_text(),
    }
    for filename, content in files.items():
        path = destination / filename
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, help="Output directory for the synthetic Gradle project")
    generate(parser.parse_args().destination)
