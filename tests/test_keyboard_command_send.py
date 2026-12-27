"""Keyboard and commands (Rylan, msg491).

Enter or Space on a keyboard-FOCUSED command button sends the command the same
way as a click (the station's confirmation and checks still apply): it is not a
shortcut. Cancel has the default focus in every confirmation dialog. No key
handler outside a focused button ever sends a command.

Checked here in the source; the browser test tests/action-confirm-browser.mjs
and the native test `actual_native_focused_key_press_opens_the_station_confirmation_like_a_click`
check the behaviour.
"""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "src"

# Anything that starts, completes or sends a command press.
SENDS = re.compile(
    r"command_key_down_event|command_key_up_event|command_key_down\b|record_command_press|"
    r"release_command_press|command_click|command_terminal|send_cmd\b|send_owned|"
    r"send_confirmed_cmd|send_primary_request|abort_press::|post_primary|confirm_pending|"
    r"/api/command"
)
KEY_ATTR = re.compile(r"\bonkey(?:down|up|press)\s*:")
ELEMENT = re.compile(
    r"\b(button|div|span|a|li|ul|section|article|nav|header|footer|main|aside|p|svg|g|input|"
    r"label|details|summary|form|table|tr|td|h[1-6])\s*\{"
)


def rust_sources():
    for path in sorted(SRC.rglob("*.rs")):
        if path.name.endswith("_tests.rs") or "tests" in path.parts or path.name == "tests.rs":
            continue
        yield path, path.read_text()


def handler_text(source, start):
    """The handler expression after `onkeydown:` up to its closing `,`/`}` at depth 0."""
    depth = 0
    i = start
    while i < len(source):
        c = source[i]
        if c in "{([":
            depth += 1
        elif c in "})]":
            if depth == 0:
                break
            depth -= 1
        elif c == "," and depth == 0:
            break
        i += 1
    return source[start:i]


def owning_element(source, start):
    elements = list(ELEMENT.finditer(source, 0, start))
    return elements[-1].group(1) if elements else None


def js_with_key_listeners():
    """(name, script) for every page script that listens to keys."""
    listener = re.compile(r"""(?:addEventListener|listen|act|on)\(\s*(?:[\w.]+\s*,\s*)?['"]key(?:down|up|press)['"]""")
    for path in sorted(list(SRC.rglob("*.js")) + list((ROOT / "static").rglob("*.js"))
                       + list((ROOT / "assets").rglob("*.js")) + list((ROOT / "station_ui").rglob("*.js"))):
        text = path.read_text(errors="replace")
        if listener.search(text):
            yield str(path.relative_to(ROOT)), text
    for path, source in rust_sources():
        for literal in re.findall(r'r#+"(.*?)"#+', source, re.S):
            if listener.search(literal):
                yield str(path.relative_to(ROOT)), literal


PAGE_COMMAND = re.compile(
    r"data-dispatch-command|data-sequence-command|/api/command|[\"']cmd[\"']\s*:|send_command",
    re.IGNORECASE,
)
# The ABORT press guard listens to Enter and Space on the window, but a key
# press only counts when the key event's path holds an ABORT button, which for a
# key event is the focused element.
ABORT_GUARD = "static/activation_gesture_guard.js"


def element_body(source, inside):
    """The text of the rsx element whose attributes include position `inside`."""
    start = list(ELEMENT.finditer(source, 0, inside))[-1].end() - 1
    i, depth = start + 1, 1
    while i < len(source) and depth:
        depth += {"{": 1, "}": -1}.get(source[i], 0)
        i += 1
    return source[start + 1: i - 1]


def confirm_dialogs(source):
    """(line, dialog) for each modal dialog that has a Cancel button and another one."""
    seen = set()
    for match in re.finditer(r'role\s*:\s*"alertdialog"|"aria-modal"\s*:\s*"?true', source):
        start = list(ELEMENT.finditer(source, 0, match.start()))[-1].end() - 1
        if start in seen:
            continue
        seen.add(start)
        dialog = element_body(source, match.start())
        labels = [label for _, label in buttons(dialog)]
        if any(label.startswith("Cancel") for label in labels) and len(labels) >= 2:
            yield source[: match.start()].count("\n") + 1, dialog


def buttons(block):
    """(attributes, label) of each `button { ... "Label" }` in the block."""
    for match in re.finditer(r"\bbutton\s*\{", block):
        i, depth = match.end(), 1
        while i < len(block) and depth:
            depth += {"{": 1, "}": -1}.get(block[i], 0)
            i += 1
        body = block[match.end(): i - 1]
        labels = re.findall(r'"([^"{}]*)"\s*$', body.strip()) or re.findall(r',\s*"([^"]+)"\s*$', body.strip())
        yield body, (labels[-1] if labels else "")


def is_cancel(label):
    """The button that leaves a confirmation without doing anything."""
    return label.startswith("Cancel") or label == "Keep editing"


class KeyboardCommandSend(unittest.TestCase):
    def test_command_key_handlers_sit_on_the_focused_button_only(self):
        found, problems = 0, []
        for path, source in rust_sources():
            for match in KEY_ATTR.finditer(source):
                body = handler_text(source, match.end())
                if not SENDS.search(body):
                    continue
                found += 1
                element = owning_element(source, match.start())
                if element != "button":
                    line = source[: match.start()].count("\n") + 1
                    problems.append(f"{path.relative_to(ROOT)}:{line}: a key handler on <{element}> starts a command")
        self.assertEqual(problems, [])
        # Actions cards, header ABORT (two), notification actions, T-clock reset.
        self.assertGreaterEqual(found, 8, "the command buttons' key handlers were not found")

    def test_key_down_starts_a_press_only_for_enter_and_space_without_repeat(self):
        source = (SRC / "telemetry_dashboard/dashboard_component/commands.rs").read_text()
        body = re.search(r"pub\(crate\) fn command_key_down_event\(.*?\n\}", source, re.S).group(0)
        self.assertIn("!event.is_auto_repeating()", body)
        self.assertRegex(body, r'key == Key::Enter \|\| key\.to_string\(\) == " "')

    def test_page_key_listeners_send_no_commands(self):
        scripts = list(js_with_key_listeners())
        self.assertTrue(any(name == ABORT_GUARD for name, _ in scripts))
        problems = [
            f"{name}: a key listener's script mentions {PAGE_COMMAND.search(text).group(0)}"
            for name, text in scripts
            if name != ABORT_GUARD and PAGE_COMMAND.search(text)
        ]
        self.assertEqual(problems, [])
        guard = (ROOT / ABORT_GUARD).read_text()
        self.assertIn("const abortOf = event => event.composedPath().find(", guard)
        start = re.search(r"const abortStart = \(event, id.*?\n  \};", guard, re.S).group(0)
        self.assertIn("const button = abortOf(event);", start)
        self.assertIn("if (!button || presses.size) return null;", start)
        keydown = re.search(r"act\('keydown', event => \{.*?\n  \}\);", guard, re.S).group(0)
        self.assertIn("if (event.key !== 'Enter' && event.key !== ' ') return;", keydown)
        self.assertIn("const press = abortStart(event, id);", keydown)
        self.assertNotRegex(keydown, r"querySelector|\.click\(")

    def test_cancel_has_the_default_focus_in_every_confirmation(self):
        found, problems = 0, []
        for path, source in rust_sources():
            for line, block in confirm_dialogs(source):
                found += 1
                where = f"{path.relative_to(ROOT)}:{line}"
                listed = list(buttons(block))
                cancels = [body for body, label in listed if is_cancel(label)]
                if not cancels:
                    problems.append(f"{where}: no Cancel button found")
                    continue
                focus = lambda body: re.search(r"autofocus\s*:\s*(true|!\s*inert)|set_focus\(true\)", body)
                if not all(focus(body) for body in cancels):
                    problems.append(f"{where}: Cancel does not have the default focus")
                for body, label in listed:
                    if not is_cancel(label) and focus(body):
                        problems.append(f"{where}: {label!r} takes the default focus instead of Cancel")
        self.assertEqual(problems, [])
        self.assertGreaterEqual(found, 5, "the confirmation dialogs were not found")


if __name__ == "__main__":
    unittest.main()
