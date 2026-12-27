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


def resolve_handler(source, body):
    """A handler given by name (`onkeydown: block_delete_key`): that function's
    or closure's text in the same file, else the name itself."""
    name = body.strip()
    if not re.fullmatch(r"[A-Za-z_][\w:]*(\.clone\(\))?", name):
        return body
    name = name.split("::")[-1].removesuffix(".clone()")
    found = re.search(r"\bfn\s+" + re.escape(name) + r"\b[^{]*\{", source) or re.search(
        r"\blet\s+(?:mut\s+)?" + re.escape(name) + r"\b[^=]*=", source
    )
    if not found:
        return body
    return body + "\n" + handler_text(source, found.end())


def owning_element(source, start):
    elements = list(ELEMENT.finditer(source, 0, start))
    return elements[-1].group(1) if elements else None


def js_with_key_listeners():
    """(name, script) for every page script that listens to keys."""
    listener = re.compile(
        r"""(?:addEventListener|listen|act|on)\(\s*(?:[\w.]+\s*,\s*)?['"]key(?:down|up|press)['"]|\.onkey(?:down|up|press)\s*="""
    )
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


# Cancel, Keep and Back leave a confirmation; "Cancel sequence" or "Keep the
# board's value" are actions of their own, not ways out.
ESCAPE_LABEL = re.compile(r"^((Cancel|Keep)( (editing|pairing|run|override|review))?|Back|\{cancel_label\})$")
FOCUS = re.compile(r"set_focus\(true\)")
# The command dialog keeps its Cancel node from onmounted and focuses it in an
# effect after every render (command_confirmation.rs).
MOUNTED = re.compile(r"\bonmounted\s*:")
AUTOFOCUS = re.compile(r"autofocus\s*:\s*true|set_focus\(true\)")


# Button groups with an escape-looking button that are not confirmations, by
# file and the group's labels, with the reason.
NOT_CONFIRMATIONS = {
    ("src/app.rs", ("Back", "gs-btn gs-btn--primary")): "connect page navigation",
    ("src/telemetry_dashboard/settings/settings_header.rs", ("Back", "{close_label}")): "Settings page navigation",
    ("src/telemetry_dashboard/checklists/editor.rs", ("Add checklist", "Save changes", "Cancel")): "checklist editing form",
    ("src/telemetry_dashboard/flight/sim_run_view.rs", ("Save", "Cancel")): "preset editing form",
    ("src/telemetry_dashboard/flight/sim_progress.rs", ("Cancel", "Open result")): "Cancel is the action that stops a running task",
    ("src/telemetry_dashboard/settings/device_pairing.rs", ("Cancel", "claimed")): "Cancel is the action that ends a pairing code",
    ("src/telemetry_dashboard/page_layout/layout_editor.rs", ("Keep editing", "Back to Settings")): "the summary after a save",
    ("src/telemetry_dashboard/replay/workspace/panes/dialogs.rs", ("Cancel", "Use layout")): "replay layout picker",
    ("src/telemetry_dashboard/replay/workspace/panes/dialogs.rs", ("Cancel", "Use view")): "replay view picker",
    ("src/telemetry_dashboard/replay/workspace/panes/dialogs.rs", ("Remove pane", "Cancel", "Save layout")): "replay pane editor",
}


def is_escape(label):
    """The button that leaves a confirmation without doing anything."""
    return bool(ESCAPE_LABEL.match(label))


def skip_literal(source, i):
    """Index after the string, raw string, char literal or comment at i, else i."""
    if source.startswith("//", i):
        j = source.find("\n", i)
        return len(source) if j < 0 else j
    raw = re.match(r'r(#*)"', source[i:i + 8])
    if raw and (i == 0 or not (source[i - 1].isalnum() or source[i - 1] == "_")):
        close = '"' + raw.group(1)
        j = source.find(close, i + len(raw.group(0)))
        return len(source) if j < 0 else j + len(close)
    if source[i] == '"':
        j = i + 1
        while j < len(source) and source[j] != '"':
            j += 2 if source[j] == "\\" else 1
        return j + 1
    char = re.match(r"'(\\.|[^\\'])'", source[i:i + 4])
    if char:
        return i + len(char.group(0))
    return i


def button_groups(source):
    """{parent element start: [(button start, body)]}: the buttons of each rsx
    element, `if`/`else` and `match` arms included (they share the parent)."""
    stack, groups, i = [], {}, 0
    while i < len(source):
        j = skip_literal(source, i)
        if j != i:
            i = j
            continue
        c = source[i]
        if c == "{":
            tag = re.search(r"\b([a-z][a-z0-9_]*)\s*$", source[max(0, i - 40):i])
            element = tag and ELEMENT.fullmatch(tag.group(0).strip() + " {")
            stack.append((tag.group(1) if element else None, i))
        elif c == "}" and stack:
            tag, opened = stack.pop()
            if tag == "button":
                parent = next((start for t, start in reversed(stack) if t), None)
                if parent is not None:
                    groups.setdefault(parent, []).append((opened, source[opened + 1:i]))
        i += 1
    return groups


def label_of(body):
    """The button's text: its last top-level string literal."""
    labels, i, depth = [], 0, 0
    while i < len(body):
        if body[i] == '"' and depth == 0:
            j = skip_literal(body, i)
            labels.append(body[i + 1:j - 1])
            i = j
            continue
        j = skip_literal(body, i)
        if j != i:
            i = j
            continue
        depth += {"{": 1, "}": -1, "(": 1, ")": -1}.get(body[i], 0)
        i += 1
    return labels[-1] if labels else ""


def takes_focus(body, source):
    """The button takes the focus when it is shown: set_focus in its own
    onmounted, a node kept by onmounted that the file focuses, or a data marker
    the file's script focuses."""
    if FOCUS.search(body):
        return True
    if MOUNTED.search(body) and FOCUS.search(source):
        return True
    return any(
        re.search(r"querySelector\('\[" + re.escape(marker) + r"\]'\)\?\.focus\(", source)
        for marker in re.findall(r'"(data-[a-z-]+)"\s*:', body)
    )


def confirmations(source, path=None):
    """(line, [(label, body)]) for each group of buttons that offers an escape
    button next to another one: a confirmation, modal, inline or in a card."""
    for parent, members in sorted(button_groups(source).items()):
        listed = [(label_of(body), body) for _, body in sorted(members)]
        key = (str(path.relative_to(ROOT)) if path else None, tuple(label for label, _ in listed))
        if key in NOT_CONFIRMATIONS:
            continue
        if any(is_escape(label) for label, _ in listed) and len(listed) >= 2:
            yield source[:parent].count("\n") + 1, listed


# Every confirmation found today; a lower count means the scan lost some.
FOUND_CONFIRMATIONS = 33


class KeyboardCommandSend(unittest.TestCase):
    def test_command_key_handlers_sit_on_the_focused_button_only(self):
        found, problems = 0, []
        for path, source in rust_sources():
            for match in KEY_ATTR.finditer(source):
                body = resolve_handler(source, handler_text(source, match.end()))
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
            for line, listed in confirmations(source, path):
                found += 1
                where = f"{path.relative_to(ROOT)}:{line}"
                for label, body in listed:
                    if is_escape(label) and not takes_focus(body, source):
                        problems.append(f"{where}: {label!r} does not take the focus when it opens (onmounted set_focus)")
                    if not is_escape(label) and AUTOFOCUS.search(body):
                        problems.append(f"{where}: {label!r} takes the default focus instead of the escape button")
        self.assertEqual(problems, [])
        self.assertGreaterEqual(found, FOUND_CONFIRMATIONS, "confirmations were not found")

if __name__ == "__main__":
    unittest.main()
