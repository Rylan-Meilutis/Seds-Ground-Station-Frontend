"""Every Cargo manifest in the app reads on its own.

The ground station's build checks its frontend cache by reading each
Cargo.toml in the checkout separately (`cargo read-manifest`). A package
under the workspace root that is neither a member nor excluded fails that
with "current package believes it's in a workspace when it's not" and stops
the station build at "Check caches" (2026-12-11, the vendor-* patches).
"""

import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def tracked_manifests() -> list[Path]:
    out = subprocess.run(["git", "-C", str(ROOT), "ls-files", "*Cargo.toml"],
                         capture_output=True, text=True, check=True).stdout
    return [ROOT / line for line in out.splitlines() if line.endswith("Cargo.toml")]


@unittest.skipUnless(shutil.which("cargo"), "cargo is not installed")
class StandaloneManifestTests(unittest.TestCase):
    def test_every_manifest_reads_on_its_own(self):
        manifests = tracked_manifests()
        self.assertGreater(len(manifests), 1)
        for manifest in manifests:
            with self.subTest(manifest=str(manifest.relative_to(ROOT))):
                result = subprocess.run(["cargo", "read-manifest", "--quiet", "--manifest-path", str(manifest)],
                                        capture_output=True, text=True)
                self.assertEqual(result.returncode, 0, result.stderr.strip())


if __name__ == "__main__":
    unittest.main()
