"""Production code never writes to the console with `print!`/`eprint!` macros.

On iOS stdout and stderr can fail (EIO once no console is attached); the
macros then panic ("failed printing to stdout"), and from code polled inside
Tao's run-loop observer that panic aborts the app. Log lines go through
`debug_log::append`, which writes to the console and ignores its errors."""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
MACRO = re.compile(r"\be?print(?:ln)?!\(")
TEST_MODULE = re.compile(r"#\[cfg\((?:all\()?test\b")
# Compiled only for desktop Linux/Windows or Android, where a missing console
# does not make the macros panic (closed or invalid handles count as written).
NOT_APPLE = {"src/telemetry_dashboard/location/gps_windows.rs", "src/telemetry_dashboard/location/gps_linux.rs",
             "src/telemetry_dashboard/location/gps_android.rs"}


def production_part(text):
    """The file up to its first test module (test modules sit at the end)."""
    match = TEST_MODULE.search(text)
    return text[:match.start()] if match else text


class ConsoleOutput(unittest.TestCase):
    def test_no_print_macros_outside_tests(self):
        found = []
        for path in sorted((ROOT / "src").rglob("*.rs")):
            rel = path.relative_to(ROOT).as_posix()
            if rel.endswith("tests.rs") or rel in NOT_APPLE:
                continue
            for number, line in enumerate(production_part(path.read_text()).splitlines(), 1):
                if MACRO.search(line) and not line.lstrip().startswith("//"):
                    found.append(f"{rel}:{number}: {line.strip()}")
        self.assertEqual(found, [], "use crate::debug_log::append")

    def test_the_logger_ignores_console_errors(self):
        text = (ROOT / "src/debug_log.rs").read_text()
        body = text[text.index("pub(crate) fn append("):text.index("fn echo_to_console(")]
        self.assertIn("echo_to_console(&mut std::io::stdout().lock(), message)", body)
        self.assertIn("let _ = writeln!(console", text)

    def test_platform_only_files_are_not_built_for_apple(self):
        mod = (ROOT / "src/telemetry_dashboard/location/mod.rs").read_text()
        for name, platform in [("gps_windows", "windows"), ("gps_linux", "linux")]:
            self.assertRegex(mod, rf'#\[cfg\(target_os = "{platform}"\)\]\s*(?:pub\([^)]*\)\s+)?mod {name};')
        android = (ROOT / "src/telemetry_dashboard/location/gps_android.rs").read_text()
        self.assertIn('#![cfg(target_os = "android")]', android.split("\n", 3)[1])


if __name__ == "__main__":
    unittest.main()
