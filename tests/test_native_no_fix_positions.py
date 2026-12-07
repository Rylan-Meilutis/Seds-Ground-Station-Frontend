"""No fix is no position on the phones (src/geo_position.rs).

The iOS location shims and the Android location callbacks drop a location
that is not a fix ((0, 0), not a number, out of range) before it reaches
Rust, through one helper per language: assets/GS26GeoPosition.h and
platform/android/kotlin/.../GeoPosition.kt. The header's rule is compiled
and run here when a C compiler is available; the Kotlin one has unit tests
(platform/android/unit-tests GeoPositionTest).
"""
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
HEADER = ROOT / "assets/GS26GeoPosition.h"
KOTLIN = ROOT / "platform/android/kotlin/com/ubseds/gs26"


class NativeNoFixPositions(unittest.TestCase):
    def test_every_ios_location_shim_checks_the_shared_rule(self):
        for name in ["LocationShim.m", "ProximityShim.m", "SearchTrackShim.m"]:
            source = (ROOT / "assets" / name).read_text()
            self.assertIn('#include "GS26GeoPosition.h"', source, name)
            self.assertIn("gs26_valid_lat_lon(", source, name)

    def test_every_android_location_hand_off_checks_the_shared_rule(self):
        for name in ["LocationShim.kt", "ProximityService.kt"]:
            source = (KOTLIN / name).read_text()
            check = source.index("GeoPosition.isValidLatLon(location.latitude, location.longitude)")
            self.assertLess(check, source.index("nativeOnLocationUpdate(", check), name)
        self.assertIn("GeoPosition.isValidLatLon(lat, lon)", (KOTLIN / "SearchTrackPolicy.kt").read_text())
        gradle = (ROOT / "platform/android/unit-tests/build.gradle.kts").read_text()
        self.assertIn('include("com/ubseds/gs26/GeoPosition.kt")', gradle)

    @unittest.skipUnless(shutil.which("cc"), "no C compiler")
    def test_header_rule_rejects_zero_non_finite_and_out_of_range(self):
        program = r"""
#include "GS26GeoPosition.h"
#include <stdio.h>
int main(void) {
  double bad[][2] = {{0, 0}, {-0.0, 0}, {5e-7, -5e-7}, {NAN, 1}, {1, INFINITY}, {90.1, 1}, {1, 180.1}};
  double good[][2] = {{42.9999829, -78.7915133}, {0, 32.5}, {51.5, 0}, {-90, 180}};
  for (unsigned i = 0; i < sizeof bad / sizeof bad[0]; i++)
    if (gs26_valid_lat_lon(bad[i][0], bad[i][1])) { printf("bad %u\n", i); return 1; }
  for (unsigned i = 0; i < sizeof good / sizeof good[0]; i++)
    if (!gs26_valid_lat_lon(good[i][0], good[i][1])) { printf("good %u\n", i); return 1; }
  return 0;
}
"""
        with tempfile.TemporaryDirectory() as tmp:
            src, exe = Path(tmp) / "rule.c", Path(tmp) / "rule"
            src.write_text(program)
            subprocess.run(["cc", "-I", str(HEADER.parent), str(src), "-o", str(exe), "-lm"], check=True)
            result = subprocess.run([str(exe)], capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stdout)


if __name__ == "__main__":
    unittest.main()
