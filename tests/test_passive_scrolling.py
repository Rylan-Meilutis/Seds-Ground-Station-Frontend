"""Scrolling is never held for the page's main thread (docs/scroll-performance.md).

Dioxus listens on its root element without options, which makes touchstart,
touchmove and wheel listeners blocking; static/passive_root_touch.js makes
them passive in every shell. That is only correct while no app handler for
those events prevents the default, and while no other blocking touch or
wheel listener sits on the whole document.
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = (ROOT / "static/passive_root_touch.js").read_text()


def rust_sources():
    return [p for p in (ROOT / "src").rglob("*.rs")]


class PassiveScrolling(unittest.TestCase):
    def test_the_root_listeners_are_made_passive_in_every_shell(self):
        self.assertIn("this.id === 'main'", SCRIPT)
        self.assertIn("{ passive: true }", SCRIPT)
        self.assertIn(SCRIPT.strip(), (ROOT / "index.html").read_text(), "web: inline copy in index.html")
        main = (ROOT / "src/main.rs").read_text()
        self.assertIn('include_str!("../static/passive_root_touch.js")', main, "native: custom head")

    def test_no_scroll_handler_prevents_the_default(self):
        handler = re.compile(r"\bon(touchstart|touchmove|wheel)\s*:")
        for path in rust_sources():
            text = path.read_text()
            for match in handler.finditer(text):
                # The handler's body: up to the next attribute handler.
                rest = text[match.end():]
                following = re.search(r"\bon[a-z]+\s*:", rest)
                body = rest[: following.start() if following else 800]
                self.assertNotIn("prevent_default", body, f"{path.relative_to(ROOT)}: on{match.group(1)}")

    def test_no_blocking_touch_listener_on_the_whole_document(self):
        start = re.compile(r"(document|window)\.addEventListener\(\s*['\"](touchstart|touchmove|wheel)['\"]")
        for path in rust_sources() + list((ROOT / "assets/browser").glob("*.js")) + list((ROOT / "static").glob("*.js")):
            text = path.read_text()
            for match in start.finditer(text):
                # The listener's options: the first "passive" after it, within the call.
                call = text[match.end(): match.end() + 400]
                options = re.search(r"passive\s*:\s*(true|false)", call)
                self.assertFalse(options and options.group(1) == "false",
                                 f"{path.relative_to(ROOT)}: {text[match.start(): match.end() + 60]}")


if __name__ == "__main__":
    unittest.main()


class LayoutEditorDragTest(unittest.TestCase):
    """The layout editor's drag holds the page with a blocking touchmove listener on the
    editor element only. It must be attached whenever that element appears: a listener
    that polled a fixed number of frames for the element and then gave up left a late
    editor with none, so a drag scrolled the page instead."""

    SOURCE = (ROOT / "src/telemetry_dashboard/page_layout/layout_editor.rs").read_text()

    def test_attached_when_the_editor_element_mounts(self):
        root = self.SOURCE.index('id: "gs26-layout-editor",')
        element = self.SOURCE[root:root + 400]
        self.assertRegex(element, r"onmounted: move \|_\| \{\s*let _ = document::eval\(TOUCH_MOVE_ATTACH_JS\);")
        attach = self.SOURCE[self.SOURCE.index("const TOUCH_MOVE_ATTACH_JS"):self.SOURCE.index("const DND_JS")]
        self.assertIn("document.getElementById('gs26-layout-editor')", attach)
        self.assertIn("{capture: true, passive: false}", attach)
        self.assertIn("editor.__gs26DndTouchMove", attach, "once per element, again for a new one")

    def test_no_frame_limited_polling_for_the_editor(self):
        self.assertNotRegex(self.SOURCE, r"tries\s*<\s*\d+", "no give-up polling")
        self.assertNotIn("attachTouchMove", self.SOURCE)
