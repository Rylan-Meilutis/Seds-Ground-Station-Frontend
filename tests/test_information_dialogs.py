"""Embedded station pages must keep actions out of the (i) dialogs."""
from html.parser import HTMLParser
from pathlib import Path
import unittest


class InformationDialogs(HTMLParser):
    def __init__(self):
        super().__init__()
        self.triggers = []
        self.dialogs = {}
        self.current = None
        self.form = None
        self.close_text = None
        self.buttons = []

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "data-info" in attrs:
            self.triggers.append(attrs["data-info"])
        if tag == "dialog" and "gs26-info-dialog" in attrs.get("class", "").split():
            self.current = attrs["id"]
            self.dialogs[self.current] = []
        elif self.current is not None:
            self.dialogs[self.current].append((tag, attrs))
            if tag == "form":
                self.form = attrs.get("method")
            if tag == "button":
                self.close_text = []
                self.buttons.append((self.form, self.close_text))

    def handle_data(self, text):
        if self.close_text is not None:
            self.close_text.append(text)

    def handle_endtag(self, tag):
        if tag == "button":
            self.close_text = None
        if tag == "form":
            self.form = None
        if tag == "dialog":
            self.current = None


class InformationDialogTests(unittest.TestCase):
    def assert_information_only(self, source):
        page = InformationDialogs()
        page.feed(source)
        self.assertCountEqual(page.triggers, page.dialogs.keys())
        for name, nodes in page.dialogs.items():
            with self.subTest(dialog=name):
                self.assertEqual(sum(tag == "button" for tag, _ in nodes), 1)
                for tag, attributes in nodes:
                    self.assertIn(tag, {"h2", "p", "strong", "em", "code", "footer", "form", "button"})
                    self.assertFalse(any(key.startswith("on") or key in
                                         {"contenteditable", "href", "action", "formaction", "role", "tabindex"}
                                         for key in attributes))
                    if tag == "form":
                        self.assertEqual(attributes.get("method"), "dialog")
        for mode, text in page.buttons:
            self.assertEqual(mode, "dialog")
            self.assertEqual("".join(text).strip(), "Close")
        return len(page.dialogs)

    def test_all_embedded_information_dialogs_are_text_and_close(self):
        count = 0
        for path in sorted(Path("station_ui/pages").glob("*.html")):
            with self.subTest(page=path.name):
                count += self.assert_information_only(path.read_text())
        self.assertGreaterEqual(count, 3)

    def test_rejects_actions_in_an_information_dialog(self):
        for control in ['<a href="/save">Save</a>', '<input type="checkbox">',
                        '<button>Apply</button>', '<form method="post"></form>',
                        '<p onclick="apply()">Apply</p>', '<p role="switch">Enabled</p>']:
            html = f'<button data-info="h">i</button><dialog class="gs26-info-dialog" id="h">' \
                   f'<p>About this preference</p>{control}<form method="dialog"><button>Close</button></form></dialog>'
            # subTest collects child failures on a running TestCase. A separate instance with
            # no active result raises directly, including failures for individual dialog IDs.
            with self.subTest(control=control), self.assertRaises(AssertionError):
                InformationDialogTests().assert_information_only(html)
