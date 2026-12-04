"""WatchCore's XCTest classes are NSObject subclasses on Apple platforms, so a
helper named `load()` collides with `NSObject.load()` ("ambiguous use of
load()") and the package stops compiling under Xcode. Linux builds don't see
the clash, so it is checked here."""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SWIFT_TESTS = ROOT / "watch" / "apple"

NSOBJECT_CLASS_METHODS = ("load", "initialize")


class WatchSwiftTestNames(unittest.TestCase):
    def test_no_test_helper_shadows_an_nsobject_class_method(self):
        offenders = []
        for path in sorted(SWIFT_TESTS.rglob("*.swift")):
            if ".build" in path.parts:
                continue
            text = path.read_text(encoding="utf-8")
            for name in NSOBJECT_CLASS_METHODS:
                for match in re.finditer(rf"\bstatic func {name}\(\)", text):
                    line = text.count("\n", 0, match.start()) + 1
                    offenders.append(f"{path.relative_to(ROOT)}:{line}")
        self.assertEqual(
            offenders,
            [],
            "rename these helpers (e.g. loadVectors()); they clash with NSObject on Apple",
        )


if __name__ == "__main__":
    unittest.main()
