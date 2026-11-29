"""Debug symbols for TestFlight crash reports: the store build writes a dSYM,
the symbols step keeps the one whose UUID matches the IPA's executable (as a
workflow artifact) and adds App Store symbols to the IPA. Nothing here runs
Apple tools: `dwarfdump`, `ditto` and `symbols` are replaced by fixtures."""
import importlib.util
import os
from pathlib import Path
import plistlib
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import yaml

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("frontend_ci_ios_symbols", ROOT / "scripts/ci/frontend.py")
ci = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ci)

UUID = "2FE77096-610D-3DF8-AEEE-6586F0995811"
OTHER = "D213DA3B-F11D-3A22-8B9E-DDA9E875190E"


def make_dsym(path, dwarf_name="groundstation_frontend"):
    dwarf = path / "Contents/Resources/DWARF"
    dwarf.mkdir(parents=True)
    (dwarf / dwarf_name).write_bytes(b"dwarf")
    return path


def make_ipa(path, executable="groundstation_frontend"):
    path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr("Payload/UBSEDS GS.app/Info.plist", plistlib.dumps({"CFBundleExecutable": executable}))
        archive.writestr(f"Payload/UBSEDS GS.app/{executable}", b"macho")
    return path


class SymbolHelpers(unittest.TestCase):
    def test_dwarfdump_uuid_lines(self):
        text = (f"UUID: {UUID.lower()} (arm64) /x/UBSEDS GS.app/groundstation_frontend\n"
                f"UUID: {OTHER} (arm64e) /x/other\nnot a uuid line\n")
        self.assertEqual(ci.parse_dwarfdump_uuids(text), {("arm64", UUID), ("arm64e", OTHER)})
        self.assertEqual(ci.parse_dwarfdump_uuids(""), set())

    def test_dsym_bundles_prefer_cargos_uplifted_copy_and_skip_bundle_contents(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            deps = make_dsym(root / "deps/groundstation_frontend-0123abcd.dSYM", "groundstation_frontend-0123abcd")
            uplifted = make_dsym(root / "groundstation_frontend.dSYM")
            (uplifted / "Contents/Resources/nested.dSYM").mkdir()
            self.assertEqual(ci.dsym_bundles(root), [uplifted, deps])
            self.assertEqual(ci.dsym_bundles(root / "missing"), [])

    def test_only_a_dsym_with_the_executables_uuid_is_kept(self):
        table = {"exe": {("arm64", UUID)}, "stale.dSYM": {("arm64", OTHER)}, "fresh.dSYM": {("arm64", UUID)}}
        uuids = lambda path: table[Path(path).name]
        bundle, wanted = ci.matching_dsym(Path("exe"), [Path("stale.dSYM"), Path("fresh.dSYM")], uuids)
        self.assertEqual((bundle, wanted), (Path("fresh.dSYM"), {("arm64", UUID)}))
        with self.assertRaisesRegex(RuntimeError, f"No dSYM .* matches exe {UUID}"):
            ci.matching_dsym(Path("exe"), [Path("stale.dSYM")], uuids)
        with self.assertRaisesRegex(RuntimeError, "no LC_UUID"):
            ci.matching_dsym(Path("exe"), [Path("fresh.dSYM")], lambda path: set())

    def test_symbols_are_added_beside_the_signed_payload_once(self):
        with tempfile.TemporaryDirectory() as temp:
            ipa = make_ipa(Path(temp) / "app.ipa")
            symbols = Path(temp) / "Symbols"
            symbols.mkdir()
            (symbols / f"{UUID}.symbols").write_bytes(b"symbols")
            self.assertEqual(ci.add_ipa_symbols(ipa, symbols), [f"{UUID}.symbols"])
            with zipfile.ZipFile(ipa) as archive:
                self.assertEqual(sorted(archive.namelist()), ["Payload/UBSEDS GS.app/Info.plist",
                                                              "Payload/UBSEDS GS.app/groundstation_frontend",
                                                              f"Symbols/{UUID}.symbols"])
                self.assertEqual(archive.read("Payload/UBSEDS GS.app/groundstation_frontend"), b"macho")
            with self.assertRaisesRegex(RuntimeError, "already has Symbols"):
                ci.add_ipa_symbols(ipa, symbols)
            empty = Path(temp) / "empty"
            empty.mkdir()
            with self.assertRaisesRegex(RuntimeError, "no App Store symbol files"):
                ci.add_ipa_symbols(ipa, empty)


class StoreSymbolsStep(unittest.TestCase):
    def run_step(self, root, dsyms):
        calls = []

        def quiet_run(argv, label, **kwargs):
            calls.append(argv)
            if argv[0] == "ditto":
                with zipfile.ZipFile(argv[3]) as archive:
                    archive.extractall(argv[4])
            elif argv[:2] == ["xcrun", "symbols"]:
                out = Path(argv[argv.index("-symbolsPackageDir") + 1])
                # Like the real tool: the package directory must already exist.
                if not out.is_dir():
                    raise RuntimeError("The symbols package directory does not exist or is not writable")
                (out / f"{UUID}.symbols").write_bytes(b"symbols")
            else:
                raise AssertionError(argv)

        def uuids(path):
            path = Path(path)
            if path.name == "groundstation_frontend" and "Payload" in path.parts:
                return {("arm64", UUID)}
            return dsyms[path.name]

        with patch.object(ci, "ROOT", root), patch.object(ci, "quiet_run", side_effect=quiet_run), \
             patch.object(ci, "macho_uuids", side_effect=uuids), patch.dict(os.environ, {}, clear=True):
            ci.store_symbols("ios")
        return calls

    def test_keeps_the_matching_dsym_and_symbolicates_the_ipa(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            ipa = make_ipa(root / ci.STORE_OUTPUTS["ios"])
            # dx bundle --release: cargo profile ios-release (run 46215130086
            # failed looking in release/ only).
            output = root / ci.IOS_STORE_RUST_OUTPUT / "ios-release"
            make_dsym(output / "deps/old-build.dSYM", "old-build")
            make_dsym(output / "groundstation_frontend.dSYM")
            calls = self.run_step(root, {"old-build.dSYM": {("arm64", OTHER)},
                                         "groundstation_frontend.dSYM": {("arm64", UUID)}})
            kept = root / ci.IOS_STORE_SYMBOLS / "UBSEDS GS.app.dSYM"
            self.assertEqual((kept / "Contents/Resources/DWARF/groundstation_frontend").read_bytes(), b"dwarf")
            self.assertEqual([p.name for p in (root / ci.IOS_STORE_SYMBOLS).iterdir()], ["UBSEDS GS.app.dSYM"])
            symbols = next(argv for argv in calls if argv[:2] == ["xcrun", "symbols"])
            self.assertEqual(symbols[2:7], ["-noTextInSOD", "-noDaemon", "-arch", "all", "-symbolsPackageDir"])
            self.assertEqual(Path(symbols[-1]), kept / "Contents/Resources/DWARF/groundstation_frontend")
            with zipfile.ZipFile(ipa) as archive:
                self.assertIn(f"Symbols/{UUID}.symbols", archive.namelist())

    def test_fails_without_a_matching_dsym_or_with_stale_symbols(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            make_ipa(root / ci.STORE_OUTPUTS["ios"])
            make_dsym(root / ci.IOS_STORE_RUST_OUTPUT / "ios-release/groundstation_frontend.dSYM")
            with self.assertRaisesRegex(RuntimeError, "No dSYM"):
                self.run_step(root, {"groundstation_frontend.dSYM": {("arm64", OTHER)}})
            with zipfile.ZipFile(root / ci.STORE_OUTPUTS["ios"]) as archive:
                self.assertFalse([n for n in archive.namelist() if n.startswith("Symbols/")])
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            make_ipa(root / ci.STORE_OUTPUTS["ios"])
            (root / ci.IOS_STORE_SYMBOLS).mkdir(parents=True)
            with self.assertRaisesRegex(RuntimeError, "stale"):
                self.run_step(root, {})
        with self.assertRaisesRegex(RuntimeError, "android has no store symbols"):
            ci.store_symbols("android")


class DsymutilFallback(unittest.TestCase):
    def test_cargo_executables_under_every_profile(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for path in ["ios-release/groundstation_frontend", "ios-release/deps/groundstation_frontend-0123abcd",
                         "ios-release/deps/groundstation_frontend-0123abcd.d", "release/groundstation_frontend"]:
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_bytes(b"macho")
            self.assertEqual([p.relative_to(root).as_posix() for p in ci.rust_executables(root, "groundstation_frontend")],
                             ["ios-release/groundstation_frontend", "release/groundstation_frontend",
                              "ios-release/deps/groundstation_frontend-0123abcd"])
            self.assertEqual(ci.rust_executables(root / "missing", "groundstation_frontend"), [])

    def test_links_a_dsym_from_the_executable_with_the_same_uuid(self):
        table = {"exe": {("arm64", UUID)}, "stale": {("arm64", OTHER)}, "fresh": {("arm64", UUID)},
                 "out.dSYM": {("arm64", UUID)}}
        uuids = lambda path: table[Path(path).name]
        runs = []

        class Done:
            returncode, stdout, stderr = 0, "", ""

        def run(argv, **kwargs):
            runs.append(argv)
            return Done()
        out = ci.dsymutil_fallback(Path("exe"), [Path("stale"), Path("fresh")], Path("out.dSYM"), uuids, run)
        self.assertEqual(out, Path("out.dSYM"))
        self.assertEqual(runs, [["xcrun", "dsymutil", "fresh", "-o", "out.dSYM"]])
        self.assertIsNone(ci.dsymutil_fallback(Path("exe"), [Path("stale")], Path("out.dSYM"), uuids, run))

        class NoDebug(Done):
            stderr = "warning: no debug symbols in executable (-arch arm64)"
        with self.assertRaisesRegex(RuntimeError, "no debug symbols"):
            ci.dsymutil_fallback(Path("exe"), [Path("fresh")], Path("out.dSYM"), uuids, lambda argv, **kw: NoDebug())

    def test_store_step_uses_the_fallback_when_rustc_wrote_no_dsym(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            make_ipa(root / ci.STORE_OUTPUTS["ios"])
            exe = root / ci.IOS_STORE_RUST_OUTPUT / "ios-release/groundstation_frontend"
            exe.parent.mkdir(parents=True)
            exe.write_bytes(b"macho")

            def fallback(executable, candidates, out, uuids=None, run=None):
                self.assertEqual(candidates, [exe])
                make_dsym(out)
                return out
            with patch.object(ci, "dsymutil_fallback", side_effect=fallback):
                StoreSymbolsStep.run_step(self, root, {"groundstation_frontend": {("arm64", UUID)},
                                                       "groundstation_frontend.dSYM": {("arm64", UUID)}})
            kept = root / ci.IOS_STORE_SYMBOLS / "UBSEDS GS.app.dSYM"
            self.assertTrue((kept / "Contents/Resources/DWARF/groundstation_frontend").is_file())


class StoreBuildKeepsDebugInfo(unittest.TestCase):
    def build_env(self, name):
        with tempfile.TemporaryDirectory() as runner, tempfile.TemporaryDirectory() as temp:
            directory = Path(runner).resolve() / "seds-release-signing"
            values = {"RUNNER_TEMP": runner, "IOS_DISTRIBUTION_MOBILEPROVISION": str(directory / "appstore.mobileprovision"),
                      "ANDROID_KEYSTORE_PATH": str(directory / "upload.jks"), "ANDROID_KEYSTORE_PASSWORD": "fixture"}
            seen = {}

            def checked(argv, env, label, **kwargs):
                seen[label] = env
                # The Android store build also builds the Wear OS bundle.
                product = ci.WEAR_STORE_OUTPUT if label == "store-wearos" else ci.STORE_OUTPUTS[name]
                output = Path(temp) / product
                output.parent.mkdir(parents=True, exist_ok=True)
                output.write_bytes(b"store")
            with patch.object(ci, "ROOT", Path(temp)), patch.dict(os.environ, values, clear=True), \
                 patch.object(ci, "validate_host"), patch.object(ci, "verify_bundletool"), \
                 patch.object(ci, "checked", side_effect=checked), patch.object(ci, "checked_gradle_build", side_effect=checked), \
                 patch.object(ci.shutil, "which", side_effect=lambda tool, path=None: f"/bin/{tool}"):
                ci.store_build(name)
            self.assertEqual(set(seen), {"store-" + name} | ({"store-wearos"} if name == "android" else set()))
            self.seen = seen
            return seen["store-" + name]

    def test_ios_store_build_writes_a_dsym_and_ships_the_symbol_table(self):
        env = self.build_env("ios")
        for key, value in ci.IOS_STORE_SYMBOLS_ENV.items():
            self.assertEqual(env[key], value)
        # dx builds with its own profile ios-release (inherits release); both
        # carry line tables packed into a dSYM. dx forces strip=false itself.
        for profile in ("RELEASE", "IOS_RELEASE"):
            self.assertEqual(env[f"CARGO_PROFILE_{profile}_DEBUG"], "line-tables-only")
            self.assertEqual(env[f"CARGO_PROFILE_{profile}_SPLIT_DEBUGINFO"], "packed")
        self.assertFalse([key for key in env if key.endswith("_STRIP")])

    def test_android_store_build_is_unchanged(self):
        env = self.build_env("android")
        self.assertFalse(set(ci.IOS_STORE_SYMBOLS_ENV) & set(env))
        self.assertFalse(set(ci.IOS_STORE_SYMBOLS_ENV) & set(self.seen["store-wearos"]))


class Wiring(unittest.TestCase):
    def test_release_workflow_keeps_the_directory_the_step_writes(self):
        steps = yaml.safe_load((ROOT / ".github/workflows/release.yml").read_text())["jobs"]["testflight"]["steps"]
        kept = next(s for s in steps if s.get("name") == "Keep the dSYM")
        self.assertEqual(kept["with"]["path"], ci.IOS_STORE_SYMBOLS.as_posix() + "/")


if __name__ == "__main__":
    unittest.main()
