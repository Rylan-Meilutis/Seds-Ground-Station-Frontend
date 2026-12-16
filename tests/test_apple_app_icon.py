"""Apple icon packaging. Native compiler checks run on an Apple SDK host."""
import importlib.util
import plistlib
import shutil
import subprocess
import sys
import tempfile
import unittest
import uuid
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
IDS = ("station", "light", "dish", "pad", "mono", "ubseds")


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, ROOT / file)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


packager = load("apple_icon_packager", "scripts/apple_app_icons.py")
ios = load("apple_icon_ios_harness", "tests/test_ios_bundle_platform.py")


class AppleAppIconTests(unittest.TestCase):
    def test_phone_and_tablet_install_their_own_compiled_icons(self):
        expected = {"AppIcon-" + icon for icon in IDS[1:]}
        for platform, target in [(2, "aarch64-apple-ios"), (7, "aarch64-apple-ios-sim")]:
            with self.subTest(target=target):
                fixture = ios.IOSPlistMetadataTests()
                fixture.setUp()
                try:
                    app = fixture.app(platform)
                    fixture.script((ROOT / "scripts/patch_plist.sh").read_text())
                    ios.build.patch_plist(fixture.root, app, ios_target=target)
                    info = plistlib.loads((app / "Info.plist").read_bytes())
                    for family, suffix in [("CFBundleIcons", "60x60"), ("CFBundleIcons~ipad", "76x76")]:
                        icons = info[family]
                        self.assertEqual(icons["CFBundlePrimaryIcon"]["CFBundleIconName"], "AppIcon")
                        self.assertEqual(set(icons["CFBundleAlternateIcons"]), expected)
                        for name, value in icons["CFBundleAlternateIcons"].items():
                            self.assertEqual(value["CFBundleIconFiles"], [name + suffix])
                            self.assertTrue((app / (name + suffix + "@2x.png")).is_file())
                    self.assertEqual((app / "Assets.car").read_bytes(), b"synthetic compiled catalog")
                finally:
                    fixture.doCleanups()

    def test_missing_tablet_dictionary_does_not_replace_an_existing_bundle(self):
        with tempfile.TemporaryDirectory() as folder:
            app = Path(folder)
            before = plistlib.dumps({"CFBundleName": "Example"})
            (app / "Info.plist").write_bytes(before)

            def incomplete(command, *, check):
                partial = Path(command[command.index("--output-partial-info-plist") + 1])
                partial.write_bytes(plistlib.dumps({"CFBundleIcons": {
                    "CFBundlePrimaryIcon": {"CFBundleIconName": "AppIcon"},
                    "CFBundleAlternateIcons": {name: {"CFBundleIconName": name} for name in packager.alternate_names(ROOT)}}}))

            with patch.object(packager.subprocess, "run", side_effect=incomplete):
                with self.assertRaisesRegex(ValueError, "CFBundleIcons~ipad"):
                    packager.install_ios(ROOT, app, "iphoneos", "15.0")
            self.assertEqual((app / "Info.plist").read_bytes(), before)
            self.assertFalse((app / "Assets.car").exists())

    def test_mac_bundle_contains_each_exact_dock_icon(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            (base / "icons").symlink_to(ROOT / "icons", target_is_directory=True)
            (base / "scripts").symlink_to(ROOT / "scripts", target_is_directory=True)
            (base / "assets").symlink_to(ROOT / "assets", target_is_directory=True)
            app = base / "dist" / ios.build.APP_BUNDLE_NAME
            (app / "Contents").mkdir(parents=True)
            (app / "Contents/Info.plist").write_bytes(plistlib.dumps({}))
            with patch.object(ios.build, "rename_macos_app_bundle", return_value=app):
                ios.build._patch_macos_bundle_icon(base)
            resources = app / "Contents/Resources"
            self.assertEqual((resources / "icon.icns").read_bytes(), (ROOT / "icons/icon.icns").read_bytes())
            self.assertEqual({p.stem for p in (resources / "AppIcons").glob("*.icns")}, set(IDS[1:]))
            for icon in IDS[1:]:
                self.assertEqual((resources / "AppIcons" / (icon + ".icns")).read_bytes(),
                                 (ROOT / "icons/app" / icon / "icon.icns").read_bytes())

    @unittest.skipUnless(sys.platform == "darwin" and shutil.which("xcrun"), "requires Apple SDKs")
    def test_apple_sdks_compile_the_bridge_and_register_all_alternates(self):
        for sdk, target in [("macosx", "arm64-apple-macos13.0"), ("iphoneos", "arm64-apple-ios15.0"),
                            ("iphonesimulator", "arm64-apple-ios15.0-simulator")]:
            with self.subTest(sdk=sdk):
                sdkroot = subprocess.check_output(["xcrun", "--sdk", sdk, "--show-sdk-path"], text=True).strip()
                subprocess.run(["xcrun", "--sdk", sdk, "clang", "-target", target, "-isysroot", sdkroot,
                                "-fobjc-arc", "-fsyntax-only", str(ROOT / "assets/AppIconShim.m")], check=True)
                if sdk != "macosx":
                    with tempfile.TemporaryDirectory() as folder:
                        app = Path(folder)
                        (app / "Info.plist").write_bytes(plistlib.dumps({}))
                        packager.install_ios(ROOT, app, sdk, "15.0")
                        self.assertTrue((app / "Assets.car").is_file())

    @unittest.skipUnless(sys.platform == "darwin" and shutil.which("xcrun"), "requires macOS AppKit and WebKit")
    def test_macos_webkit_reports_actual_dock_changes_and_refusals(self):
        with tempfile.TemporaryDirectory() as folder:
            app = Path(folder) / "IconTest.app"
            executable = app / "Contents/MacOS/IconTest"
            executable.parent.mkdir(parents=True)
            (app / "Contents/Info.plist").write_bytes(plistlib.dumps({
                "CFBundleIdentifier": "org.example.icon-test." + uuid.uuid4().hex,
                "CFBundleExecutable": executable.name,
                "CFBundlePackageType": "APPL",
                "LSUIElement": True,
            }))
            packager.install_macos(ROOT, app)
            subprocess.run(["xcrun", "--sdk", "macosx", "clang", "-fobjc-arc", "-I", str(ROOT / "assets"),
                            str(ROOT / "assets/AppIconShim.m"), str(ROOT / "tests/fixtures/apple_icon_webkit.m"),
                            "-framework", "Foundation", "-framework", "AppKit", "-framework", "WebKit",
                            "-o", str(executable)], check=True)
            for phase in ("set", "restored", "default"):
                with self.subTest(phase=phase):
                    subprocess.run([str(executable), phase], timeout=90, check=True)
