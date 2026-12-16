"""Exercise the Apple bundle builders using the project's synthetic SDK tools."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import plistlib
import subprocess
import unittest
from unittest.mock import patch
import zipfile

from tests.test_apple_app_icon import IDS, ROOT, ios


class AppleIconPackaging(unittest.TestCase):
    def setUp(self):
        fixture = ios.IOSPlistMetadataTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        self.root = fixture.root
        # Permit running this regression directly against the earlier bundle fixture.
        if not (self.root / "icons").exists():
            (self.root / "icons").symlink_to(ROOT / "icons", target_is_directory=True)
        fixture.script((ROOT / "scripts/patch_plist.sh").read_text())
        self.app = fixture.app(2)

    def omit_source(self, name):
        catalog = self.root / "assets/Assets.xcassets"
        catalog.unlink()
        catalog.mkdir()
        for entry in (ROOT / "assets/Assets.xcassets").iterdir():
            if entry.name != name:
                (catalog / entry.name).symlink_to(entry, target_is_directory=entry.is_dir())

    def patch_phone(self):
        ios.build.patch_plist(self.root, self.app, ios_target="aarch64-apple-ios")

    def test_phone_packager_rejects_a_missing_settings_icon(self):
        self.omit_source("AppIcon-dish.appiconset")
        with self.assertRaises(subprocess.CalledProcessError):
            self.patch_phone()

    def test_mac_packages_all_settings_icons_independently_of_phone_sources(self):
        self.omit_source("AppIcon-dish.appiconset")
        (self.app / "Contents").mkdir()
        (self.app / "Contents/Info.plist").write_bytes(plistlib.dumps({}))
        ios.build._patch_macos_bundle_icon(self.root)
        for icon in IDS[1:]:
            self.assertEqual((self.app / f"Contents/Resources/AppIcons/{icon}.icns").read_bytes(),
                             (ROOT / f"icons/app/{icon}/icon.icns").read_bytes())

    def test_failed_compilation_preserves_previously_installed_icons(self):
        previous = self.app / "AppIcon-dish60x60@2x.png"
        previous.write_bytes(b"previous artwork")
        (self.root / "xcrun").write_text("#!/bin/sh\nexit 3\n")
        with self.assertRaises(subprocess.CalledProcessError):
            self.patch_phone()
        self.assertTrue(previous.exists(), "failed compile removed the installed icon")
        self.assertEqual(previous.read_bytes(), b"previous artwork")

    def test_phone_packager_rejects_a_missing_referenced_tablet_image(self):
        compiler = self.root / "xcrun"
        with compiler.open("a") as output:
            output.write('\n(output / "AppIcon-dish76x76@2x.png").unlink()\n')
        with self.assertRaises(subprocess.CalledProcessError):
            self.patch_phone()

    def test_phone_accepts_a_declared_image_stored_inside_the_compiled_catalog(self):
        compiler = self.root / "xcrun"
        with compiler.open("a") as fixture:
            entries = json.dumps([{"Name": "AppIcon-dish76x76"}])
            fixture.write('\n(output / "AppIcon-dish76x76@2x.png").unlink()\n')
            fixture.write(f'(output / "Assets.json").write_text({entries!r})\n')
        self.patch_phone()
        info = plistlib.loads((self.app / "Info.plist").read_bytes())
        entry = info["CFBundleIcons~ipad"]["CFBundleAlternateIcons"]["AppIcon-dish"]
        self.assertEqual(entry["CFBundleIconFiles"], ["AppIcon-dish76x76"])
        self.assertFalse((self.app / "AppIcon-dish76x76@2x.png").exists())

    def test_packaging_phone_alternates_preserves_the_companions_fixed_artwork(self):
        from scripts.build_targets import WATCH_APP_NAME, embed_watch_app

        source = ROOT / "watch/apple/GS26Watch"
        icon_set = source / "Assets.xcassets/AppIcon.appiconset"
        entries = json.loads((icon_set / "Contents.json").read_text())["images"]
        self.assertEqual([(e["platform"], e["size"]) for e in entries], [("watchos", "1024x1024")])
        image = (icon_set / entries[0]["filename"]).read_bytes()
        watch = self.root / WATCH_APP_NAME
        watch.mkdir()
        info = plistlib.loads((source / "Info.plist").read_bytes())
        phone_id = plistlib.loads((self.app / "Info.plist").read_bytes())["CFBundleIdentifier"]
        info.update(CFBundleIdentifier=phone_id + ".watchkitapp", WKCompanionAppBundleIdentifier=phone_id)
        (watch / "Info.plist").write_bytes(plistlib.dumps(info))
        (watch / "AppIcon.png").write_bytes(image)
        self.patch_phone()
        embedded = embed_watch_app(watch, self.app)
        self.assertEqual((embedded / "AppIcon.png").read_bytes(), image)
        self.assertFalse(list(embedded.glob("AppIcon-*.png")))
        self.assertIn("CFBundleAlternateIcons", plistlib.loads(
            (self.app / "Info.plist").read_bytes())["CFBundleIcons"])

    def tablet_catalog(self, entry, renditions, *, loose_name=None):
        with (self.root / "xcrun").open("a") as fixture:
            fixture.write('\npartial["CFBundleIcons~ipad"]["CFBundleAlternateIcons"]["AppIcon-dish"] = '
                          + repr(entry) + '\n')
            fixture.write('Path(args[args.index("--output-partial-info-plist") + 1]).write_bytes('
                          'plistlib.dumps(partial))\n')
            fixture.write(f'(output / "Assets.json").write_text({json.dumps(renditions)!r})\n')
            if loose_name:
                fixture.write(f'(output / "AppIcon-dish76x76@2x.png").rename(output / {loose_name!r})\n')

    def test_catalog_only_registration_requires_the_named_artwork(self):
        self.tablet_catalog({"CFBundleIconName": "AppIcon-dish"}, [{"Name": "AnotherIcon", "Idiom": "pad"}])
        with self.assertRaises(subprocess.CalledProcessError):
            self.patch_phone()

    def test_catalog_only_registration_accepts_the_named_tablet_artwork(self):
        self.tablet_catalog({"CFBundleIconName": "AppIcon-dish"}, [{"Name": "AppIcon-dish", "Idiom": "pad"}])
        self.patch_phone()

    def test_tablet_registration_rejects_a_phone_only_loose_image(self):
        self.tablet_catalog({"CFBundleIconFiles": ["AppIcon-dish76x76"]}, [],
                            loose_name="AppIcon-dish76x76@2x~iphone.png")
        with self.assertRaises(subprocess.CalledProcessError):
            self.patch_phone()

    def test_explicit_tablet_image_name_accepts_its_scaled_tablet_artwork(self):
        self.tablet_catalog({"CFBundleIconFiles": ["AppIcon-dish76x76~ipad.png"]}, [],
                            loose_name="AppIcon-dish76x76@2x~ipad.png")
        self.patch_phone()

    def test_catalog_only_registration_rejects_an_icon_limited_to_phones(self):
        self.tablet_catalog({"CFBundleIconName": "AppIcon-dish"}, [{"Name": "AppIcon-dish", "Idiom": "phone"}])
        with self.assertRaises(subprocess.CalledProcessError):
            self.patch_phone()

    def test_ipa_packager_brings_both_icon_families_to_the_signer(self):
        target = self.root / "target"
        dx_app = target / "dx/groundstation_frontend/release/ios" / self.app.name
        dx_app.parent.mkdir(parents=True)
        self.app.rename(dx_app)
        signer = self.root / "scripts/ios_package_sign.sh"
        signer.write_text("# Synthetic signing boundary")
        with ExitStack() as mocked:
            mocked.enter_context(patch.dict(os.environ, {"CARGO_TARGET_DIR": str(target)}))
            mocked.enter_context(patch.object(ios.build.platform, "system", return_value="Darwin"))
            mocked.enter_context(patch.object(ios.build, "_apply_live_activity", return_value=None))
            mocked.enter_context(patch.object(ios.build, "ios_development_mobileprovision_path",
                                              return_value=self.root / "synthetic-profile"))
            mocked.enter_context(patch.object(ios.build, "_decode_mobileprovision", return_value={}))
            mocked.enter_context(patch.object(ios.build, "_validate_ios_mobileprovision"))
            normal_run = ios.build.run

            def package(command, **options):
                if command[:2] != ["bash", str(signer)]:
                    return normal_run(command, **options)
                app = Path(command[2])
                archive = Path(command[-1])
                archive.parent.mkdir(parents=True, exist_ok=True)
                with zipfile.ZipFile(archive, "w") as out:
                    for file in app.rglob("*"):
                        if file.is_file():
                            out.write(file, Path("Payload") / app.name / file.relative_to(app))

            mocked.enter_context(patch.object(ios.build, "run", side_effect=package))
            ipa = ios.build.package_ios_ipa_with_script(self.root, sign_kind="development")
        with zipfile.ZipFile(ipa) as archive:
            prefix = f"Payload/{dx_app.name}/"
            info = plistlib.loads(archive.read(prefix + "Info.plist"))
            for key in ("CFBundleIcons", "CFBundleIcons~ipad"):
                family = info[key]
                alternates = family["CFBundleAlternateIcons"]
                self.assertEqual(set(alternates), {"AppIcon-" + icon for icon in IDS[1:]})
                for entry in [family["CFBundlePrimaryIcon"], *alternates.values()]:
                    for image in entry["CFBundleIconFiles"]:
                        self.assertEqual(archive.read(prefix + image + "@2x.png"), b"synthetic compiled icon")
            self.assertEqual(archive.read(prefix + "Assets.car"), b"synthetic compiled catalog")
