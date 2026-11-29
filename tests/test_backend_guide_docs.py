"""docs/building-a-backend.md stays consistent with the repository.

- Every relative link resolves to a file, and every `#anchor` to a heading
  (GitHub's slug rules) in the target Markdown file.
- Every route the guide names in backticks is also in docs/backend-contract.md,
  so the guide cannot drift to a route the reference does not list.
- Complete JSON examples parse, and the example backend is valid Python.
"""
from pathlib import Path
import json
import re
import unittest

from tests.test_backend_contract_docs import ROUTE, documented, matches, segments

ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "docs"
GUIDE = DOCS / "building-a-backend.md"
LINKING = [GUIDE, DOCS / "backend-contract.md", ROOT / "README.md"]
EXAMPLE = DOCS / "examples" / "minimal-backend" / "server.py"
LINK = re.compile(r"\[[^\]]*\]\(([^)\s]+)\)")


def without_code_blocks(text):
    return re.sub(r"```.*?```", "", text, flags=re.S)


def slug(heading):
    text = re.sub(r"`", "", heading.strip().lower())
    text = re.sub(r"[^\w\- ]", "", text)
    return text.replace(" ", "-")


def anchors(path):
    seen, out = {}, set()
    for line in without_code_blocks(path.read_text(encoding="utf-8")).splitlines():
        m = re.match(r"#{1,6}\s+(.*)", line)
        if not m:
            continue
        base = slug(m.group(1))
        n = seen.get(base, 0)
        seen[base] = n + 1
        out.add(base if n == 0 else f"{base}-{n}")
    return out


class BackendGuideDocs(unittest.TestCase):
    def test_relative_links_resolve(self):
        broken = []
        for doc in LINKING:
            for target in LINK.findall(without_code_blocks(doc.read_text(encoding="utf-8"))):
                if re.match(r"[a-z]+:", target):
                    continue
                file_part, _, anchor = target.partition("#")
                path = (doc.parent / file_part).resolve() if file_part else doc
                if not path.exists():
                    broken.append(f"{doc.name}: {target} (no such file)")
                elif anchor and path.suffix == ".md" and anchor not in anchors(path):
                    broken.append(f"{doc.name}: {target} (no such heading)")
        self.assertEqual(broken, [], "broken links:\n  " + "\n  ".join(broken))

    def test_the_guide_is_linked(self):
        for doc in [DOCS / "backend-contract.md", ROOT / "README.md"]:
            self.assertIn("building-a-backend.md", doc.read_text(encoding="utf-8"), doc.name)

    def test_routes_named_by_the_guide_are_in_the_reference(self):
        templates = documented()
        missing = []
        for code in re.findall(r"`([^`]+)`", GUIDE.read_text(encoding="utf-8")):
            for route in ROUTE.findall(code):
                route = route.rstrip(".,;:)")
                if not any(matches(segments(route), t) for t in templates):
                    missing.append(route)
        self.assertEqual(sorted(set(missing)), [], "routes in the guide but not in backend-contract.md")

    def test_complete_json_examples_parse(self):
        for block in re.findall(r"```json\n(.*?)```", GUIDE.read_text(encoding="utf-8"), flags=re.S):
            if block.lstrip()[:1] in "{[":
                json.loads(block)

    def test_example_backend_compiles(self):
        compile(EXAMPLE.read_text(encoding="utf-8"), str(EXAMPLE), "exec")


if __name__ == "__main__":
    unittest.main()
