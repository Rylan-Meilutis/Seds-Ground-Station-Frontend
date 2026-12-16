"""Every collapsible section remembers whether it is open, through one mechanism.

`src/telemetry_dashboard/remembered_details.rs` is the only place that renders a
`<details>` element; every disclosure uses its `RememberedDetails` component with
a stable, unique `section_id`, and every Show/Hide toggle (`aria-expanded`)
either goes through the same store or is listed below with the reason it is not
a section. Nothing safety-critical (Abort, an alert) may sit inside a section
that can stay collapsed.
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).parents[1]
SRC = ROOT / "src"
MECHANISM = SRC / "telemetry_dashboard/remembered_details.rs"

# `<details>` elements that are not sections, with the reason.
RAW_DETAILS_ALLOWED = {
    # The header's Tools drop-down menu: it closes after each action and must
    # never reopen by itself after a relaunch.
    ("telemetry_dashboard/dashboard_component.rs", 'class:"gs26-utility-menu"'),
    # Replay's chips and bar: the camera and events menus close after each
    # choice; the readouts open as a card on a wide screen and as a chip on a phone
    # (the player decides by width), so none is a remembered section.
    ("telemetry_dashboard/replay/replay_view.rs", 'class: "gs26-replay-readouts"'),
    ("telemetry_dashboard/replay/replay_view.rs", 'class: "gs26-replay-camera"'),
    ("telemetry_dashboard/replay/replay_view.rs", 'class: "gs26-replay-events"'),
}

# Files whose `aria-expanded` controls are not collapsible sections.
TOGGLES_NOT_SECTIONS = {
    # Navigation chrome: the rail's collapse is kept by `navigation-rail-collapsed`;
    # the tab picker and Tools menu are menus.
    "telemetry_dashboard/dashboard_component.rs",
    "telemetry_dashboard/page_layout/navigation_rail.rs",
    # "Arrange panels" is an editing mode, not a section.
    "telemetry_dashboard/page_layout/info_panels.rs",
    # Buttons that open a review panel which fetches and summarises a recording
    # on demand (an action, not a disclosure).
    "telemetry_dashboard/flight/flight_review_view.rs",
    "telemetry_dashboard/replay/saved_replay.rs",
    # Opening the saved-video player issues an authenticated archive read.
    # Reopening a recording must wait for the reader to choose its video again.
    "telemetry_dashboard/replay/saved_video.rs",
    # Opens the embedded broadcast audio desk (a live tool with audio), which
    # must not start by itself after a relaunch.
    "telemetry_dashboard/media/stream_studio.rs",
    # The map's Layers button opens a modal dialog (a sheet over the map), not a
    # section; the layer choices in it are remembered by map_layers.rs.
    "telemetry_dashboard/map/map_tab/header.rs",
    # A floating notice's minimize holds only for the problem it was made for:
    # a new disconnect or lost location must show expanded, never remembered.
    "telemetry_dashboard/floating_notice.rs",
}

# Sections that may hold an alert, with the reason.
ALERTS_ALLOWED = {
    # Validation errors of the fields inside the section: they only appear in
    # answer to an edit made there, so the section is open.
    "gse.configuration.nitrogen_test_settings",
    # The Add user form's own error, shown in answer to its Create button.
    "admin.users.add",
    # One archived fire's review form: the error of its own Save.
    "flight.fire_archive.fire.{fire.id}",
    # The audience rundown editor's own save problem (broadcast only).
    "studio.rundown",
}

FORBIDDEN_INSIDE = [
    (re.compile(r'"Abort"'), "the Abort command"),
    (re.compile(r"AbortButton"), "the Abort button"),
    (re.compile(r'role\s*:\s*"alert"'), "an alert"),
]


def rust_sources():
    for path in sorted(SRC.rglob("*.rs")):
        rel = path.relative_to(SRC).as_posix()
        name = path.name
        if "test" in name or "/tests/" in "/" + rel:
            continue
        yield rel, path.read_text(encoding="utf-8")


def strip_comments(text):
    return re.sub(r"//[^\n]*", "", text)


def skip_string(text, i):
    i += 1
    while text[i] != '"':
        i += 2 if text[i] == "\\" else 1
    return i + 1


def block_after(text, start):
    """The `{ ... }` body that opens at or after `start`."""
    i = text.index("{", start)
    depth = 0
    begin = i
    while True:
        c = text[i]
        if c == '"':
            i = skip_string(text, i)
            continue
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return text[begin + 1 : i]
        i += 1


class RememberedSectionsTest(unittest.TestCase):
    def test_details_only_through_the_shared_component(self):
        offenders = []
        for rel, text in rust_sources():
            if SRC / rel == MECHANISM:
                continue
            code = strip_comments(text)
            for match in re.finditer(r"(?<![\w:])details\s*\{", code):
                line = code[match.start() : code.find("\n", match.start())]
                if any(rel == f and marker in line for f, marker in RAW_DETAILS_ALLOWED):
                    continue
                lineno = code.count("\n", 0, match.start()) + 1
                offenders.append(f"{rel}:{lineno}: {line.strip()[:90]}")
        self.assertEqual(offenders, [], "use RememberedDetails with a section_id for every <details>")

    def test_every_remembered_section_has_a_unique_explicit_id(self):
        ids = {}
        for rel, text in rust_sources():
            if SRC / rel == MECHANISM:
                continue
            code = strip_comments(text)
            for match in re.finditer(r"RememberedDetails\s*\{", code):
                body = block_after(code, match.start())
                found = re.match(r'\s*section_id\s*:\s*"([^"]+)"', body)
                lineno = code.count("\n", 0, match.start()) + 1
                self.assertIsNotNone(found, f"{rel}:{lineno}: section_id must come first, as a literal")
                section = found.group(1)
                self.assertRegex(section, r"^[a-z0-9_]+(\.[a-z0-9_{}().]+)+$", f"{rel}:{lineno}")
                self.assertFalse(section.startswith("actions."), "actions.* belongs to the Actions sections")
                self.assertNotIn(section, ids, f"{rel}:{lineno} reuses {section} from {ids.get(section)}")
                ids[section] = f"{rel}:{lineno}"
        self.assertGreater(len(ids), 40)

    def test_nothing_safety_critical_hides_in_a_section(self):
        for rel, text in rust_sources():
            if SRC / rel == MECHANISM:
                continue
            code = strip_comments(text)
            for match in re.finditer(r"RememberedDetails\s*\{", code):
                body = block_after(code, match.start())
                lineno = code.count("\n", 0, match.start()) + 1
                section = re.match(r'\s*section_id\s*:\s*"([^"]+)"', body).group(1)
                for pattern, what in FORBIDDEN_INSIDE:
                    if what == "an alert" and section in ALERTS_ALLOWED:
                        continue
                    self.assertIsNone(pattern.search(body), f"{rel}:{lineno}: {what} inside a collapsible section")

    def test_show_hide_toggles_are_remembered(self):
        offenders = []
        for rel, text in rust_sources():
            code = strip_comments(text)
            if not re.search(r'"aria-expanded"|aria_expanded', code):
                continue
            if rel in TOGGLES_NOT_SECTIONS:
                continue
            if "remembered_details::save" in code or "sections::toggle" in code:
                continue
            offenders.append(rel)
        self.assertEqual(offenders, [], "remember the toggle through remembered_details, or list why it is not a section")

    def test_actions_sections_use_the_shared_store(self):
        text = (SRC / "telemetry_dashboard/actions/action_sections.rs").read_text(encoding="utf-8")
        self.assertIn("remembered_details::choice", text)
        self.assertIn("remembered_details::save", text)
        self.assertNotIn("gs26_actions_sections_v1", text)
        tab = (SRC / "telemetry_dashboard/actions/actions_tab.rs").read_text(encoding="utf-8")
        self.assertIn("sections::display_mode", tab, "Actions must not key choices on an unknown mode")
        self.assertNotIn("section_choices", tab, "no per-component copy of the stored choices")

    def test_the_component_is_controlled(self):
        text = MECHANISM.read_text(encoding="utf-8")
        self.assertIn("prevent_default", text, "the native toggle must not diverge from the stored state")
        self.assertIn('STORAGE_PREFIX: &str = "gs26_section_open_v1."', text)


if __name__ == "__main__":
    unittest.main()
