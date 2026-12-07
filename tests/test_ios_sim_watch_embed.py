"""`build.py ios_sim_deploy` embeds the simulator watch app (when one was
built) under the phone app's Watch/ directory, as the device and release
builds do, so WatchConnectivity on the simulator finds its companion."""
import importlib.util
import plistlib
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
spec = importlib.util.spec_from_file_location("frontend_build_sim_watch", ROOT / "build.py")
build = importlib.util.module_from_spec(spec)
spec.loader.exec_module(build)

PHONE_ID = "com.example.gs26"


def write_app(path: Path, info: dict) -> Path:
    path.mkdir(parents=True)
    with (path / "Info.plist").open("wb") as f:
        plistlib.dump(info, f)
    return path


class IosSimWatchEmbedTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.phone = write_app(self.root / "dist" / "GS26.app", {"CFBundleIdentifier": PHONE_ID})
        self.product = self.root / "target/watch/watchos_sim/Build/Products/Debug-watchsimulator/GS26Watch.app"

    def tearDown(self):
        self.tmp.cleanup()

    def embed(self, **kwargs):
        with patch.object(build.platform, "machine", return_value="arm64"), \
                patch.object(build, "run") as run:
            result = build.embed_sim_watch_app(self.root, self.phone, **kwargs)
        return result, [call.args[0] for call in run.call_args_list]

    def test_a_built_watch_app_is_embedded_and_both_are_resigned(self):
        write_app(self.product, {"CFBundleIdentifier": PHONE_ID + ".watchkitapp",
                                 "WKCompanionAppBundleIdentifier": PHONE_ID})
        embedded, commands = self.embed(debug_mode=True)
        self.assertEqual(embedded, self.phone / "Watch" / "GS26Watch.app")
        self.assertTrue((embedded / "Info.plist").is_file())
        self.assertTrue(all(command[0] == "codesign" for command in commands))
        self.assertEqual(commands[-1][-1], str(self.phone), "the phone app is sealed last")

    def test_no_watch_product_installs_the_phone_app_alone(self):
        embedded, commands = self.embed(debug_mode=True)
        self.assertIsNone(embedded)
        self.assertEqual(commands, [])
        self.assertFalse((self.phone / "Watch").exists())

    def test_a_release_deploy_does_not_take_the_debug_product(self):
        write_app(self.product, {"CFBundleIdentifier": PHONE_ID + ".watchkitapp",
                                 "WKCompanionAppBundleIdentifier": PHONE_ID})
        embedded, _ = self.embed(debug_mode=False)
        self.assertIsNone(embedded)

    def test_a_watch_app_for_another_phone_is_not_embedded(self):
        write_app(self.product, {"CFBundleIdentifier": "org.other.app.watchkitapp",
                                 "WKCompanionAppBundleIdentifier": "org.other.app"})
        embedded, commands = self.embed(debug_mode=True)
        self.assertIsNone(embedded)
        self.assertEqual(commands, [])


if __name__ == "__main__":
    unittest.main()
