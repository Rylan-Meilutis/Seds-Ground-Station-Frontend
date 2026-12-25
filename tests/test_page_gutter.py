"""Every workspace page shares one gutter (docs/ui-text.md, "Page gutter").

The page root, the element that scrolls, carries the class ``gs26-page``; the
gutter is ``--gs-page-gutter`` in src/design_system.css (12 px on phones,
16 px wider). A page may not set its own outer padding or margin, neither
inline on its root nor in a CSS rule for the root's own class.
tests/page-gutter-browser.mjs checks the rendered pages.
"""

import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC = ROOT / "src"
# Variants of a page root that are not pages: the System overview embedded in
# the Dashboard, and the broadcast program shown alone (full bleed).
NOT_A_PAGE = ("[data-embedded=true]", "[data-program-only=true]")
SPACING = re.compile(r"(?:^|[;{\s\"])(padding|margin)(?:-[a-z]+)*\s*:")


def sources(*suffixes):
    for path in sorted(SRC.rglob("*")):
        if path.suffix in suffixes and path.is_file():
            yield path, path.read_text(encoding="utf-8")


def page_roots():
    """(file, line, other classes, inline style) for each element with gs26-page."""
    found = []
    for path, text in sources(".rs"):
        for number, line in enumerate(text.splitlines(), 1):
            for match in re.finditer(r'class\s*:\s*(?:if [^{]+\{\s*)?"([^"]*)"(?:\s*\}\s*else\s*\{\s*"([^"]*)"\s*\})?', line):
                classes = " ".join(group for group in match.groups() if group).split()
                if "gs26-page" not in classes:
                    continue
                rest = line[match.end():]
                style = re.search(r'style\s*:\s*"([^"]*)"', rest)
                found.append((path, number, sorted(set(classes) - {"gs26-page"}), style.group(1) if style else ""))
    return found


class PageGutterTest(unittest.TestCase):
    def test_one_gutter_defined_once(self):
        definitions = [
            (path.relative_to(ROOT).as_posix(), len(re.findall(r"--gs-page-gutter\s*:", text)))
            for path, text in sources(".css", ".rs")
            if re.search(r"--gs-page-gutter\s*:", text)
        ]
        self.assertEqual(definitions, [("src/design_system.css", 2)], "one value, plus the phone value")
        design = (SRC / "design_system.css").read_text(encoding="utf-8")
        self.assertIn("--gs-page-gutter: var(--gs-space-4);", design)
        self.assertIn("@media (max-width: 600px) { :root { --gs-page-gutter: var(--gs-space-3); } }", design)
        self.assertIn(".gs26-page { padding: var(--gs-page-gutter) !important;", design)
        for path, text in sources(".css", ".rs"):
            self.assertNotIn("gs26-page-gutter", text, path)

    def test_page_roots_set_no_spacing_of_their_own(self):
        roots = page_roots()
        self.assertGreaterEqual(len(roots), 20, "every workspace page has a gs26-page root")
        for path, number, _classes, style in roots:
            self.assertIsNone(SPACING.search(" " + style), f"{path.relative_to(ROOT)}:{number} sets its own padding or margin")

    def test_no_css_rule_pads_a_page_root(self):
        names = {name for _path, _number, classes, _style in page_roots() for name in classes}
        self.assertTrue({"gs26-actions-body", "gs26-message-history", "gs26-checklists"} <= names, names)
        last = re.compile(r"\.(" + "|".join(map(re.escape, sorted(names))) + r")((?:\[[^\]]*\]|:[\w-]+(?:\([^)]*\))?)*)$")
        offenders = []
        for path, text in sources(".css", ".rs"):
            for selectors, body in re.findall(r"([^{}]+)\{([^{}]*)\}", text):
                if not SPACING.search(" " + body):
                    continue
                for selector in selectors.split(","):
                    match = last.search(selector.strip())
                    if match and not any(variant in match.group(2) for variant in NOT_A_PAGE):
                        offenders.append(f"{path.relative_to(ROOT)}: {selector.strip()}")
        self.assertEqual(offenders, [], "a page root's padding comes from .gs26-page only")


if __name__ == "__main__":
    unittest.main()
