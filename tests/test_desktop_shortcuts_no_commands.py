"""Desktop shortcuts and menu items never send a command or change station state.

Every keyboard shortcut and native menu entry maps to a fixed allowlist of local
actions (settings, help, find, reload, full screen, sidebar pages, close and quit).
The page script may only click the Settings opener and sidebar page links, and
those markers may only sit on navigation elements, never on ABORT, an action card,
a valve or anything else that sends a command.
"""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
SHORTCUTS = ROOT / "src/desktop_shortcuts.rs"
MENU = ROOT / "src/desktop_shortcuts/menu.rs"
KEYS = ROOT / "src/desktop_shortcuts/keys.js"

LOCAL_ACTIONS = {"settings", "help", "find", "reload", "fullscreen", "close", "quit"} | {
    f"tab-{n}" for n in range(1, 10)
}
# The only page elements the shortcut script may look up.
ALLOWED_SELECTORS = {
    '[aria-modal="true"], dialog[open]',
    "[data-desktop-settings]",
    "#gs26-sidebar-navigation a[data-desktop-page]",
    'input[type="search"], [role="searchbox"]',
    "[data-shortcut-help]",
}
# Where the click markers may appear: the Settings openers and the sidebar links.
MARKED_FILES = {
    "src/app_connect_page.rs",
    "src/telemetry_dashboard/dashboard_component.rs",
    "src/telemetry_dashboard/page_layout/navigation_rail.rs",
}
COMMAND_WORDS = re.compile(
    r"abort|launch|valve|send_command|command_key|dispatch_command|data-dispatch-command|"
    r"data-sequence-command|/api/|fetch\s*\(|XMLHttpRequest|WebSocket",
    re.IGNORECASE,
)


def menu_actions(menu_source, native_source):
    ids = set(re.findall(r'\bitem\(\s*"([^"]+)"', menu_source))
    if re.search(r'format!\("tab-\{\}", i \+ 1\)', menu_source):
        ids |= {f"tab-{n}" for n in range(1, 10)}
    allowed = re.search(r"matches!\(\s*action,(.*?)\)", native_source, re.S)
    ids |= set(re.findall(r'"([^"]+)"', allowed.group(1) if allowed else ""))
    ids |= set(re.findall(r'action == "([^"]+)"', native_source))
    return ids


def script_problems(script):
    problems = []
    for selector in re.findall(r"querySelector(?:All)?\('([^']+)'\)", script):
        if selector not in ALLOWED_SELECTORS:
            problems.append("looks up " + selector)
    for word in COMMAND_WORDS.findall(script):
        problems.append("mentions " + word)
    for sent in re.findall(r"dioxus\.send\('([^']+)'\)", script) + re.findall(
        r"dioxus\.send\((\w+)\)", script
    ):
        if sent not in {"help", "dismiss-help", "action"}:
            problems.append("sends " + sent)
    return problems


def marker_problems(path, source):
    problems = []
    for match in re.finditer(r'"data-desktop-(?:settings|page)"', source):
        # The element's own handler follows within a few lines.
        element = source[match.start(): match.start() + 1200]
        handler = re.search(r"onclick\s*:(.*?)(?:\n\s*\}\s*,|\}\s*\})", element, re.S)
        body = handler.group(1) if handler else element
        if COMMAND_WORDS.search(body):
            problems.append(f"{path}: marked element handler mentions {COMMAND_WORDS.search(body).group(0)}")
    return problems


class DesktopShortcutsSendNoCommands(unittest.TestCase):
    def test_menu_and_shortcut_actions_are_local_only(self):
        actions = menu_actions(MENU.read_text(), SHORTCUTS.read_text())
        self.assertTrue(actions, "no shortcut actions found")
        self.assertLessEqual(actions, LOCAL_ACTIONS, sorted(actions - LOCAL_ACTIONS))

    def test_native_handler_only_runs_allowlisted_local_actions(self):
        native = SHORTCUTS.read_text()
        self.assertIsNone(COMMAND_WORDS.search(native), "native shortcut code mentions a command path")
        self.assertIsNone(COMMAND_WORDS.search(MENU.read_text()), "menu code mentions a command path")
        # The webview receives only the menu action name for allowlisted actions.
        self.assertIn("window.gs26DesktopMenu?.('{action}')", native)

    def test_page_script_clicks_only_settings_and_sidebar_pages(self):
        script = KEYS.read_text()
        self.assertEqual(script_problems(script), [])
        self.assertEqual(len(re.findall(r"\.click\(\)", script)), 2, "only the Settings opener and a page link are clicked")

    def test_click_markers_sit_only_on_navigation_elements(self):
        found = set()
        for path in (ROOT / "src").rglob("*.rs"):
            source = path.read_text()
            if "data-desktop-" not in source:
                continue
            relative = path.relative_to(ROOT).as_posix()
            found.add(relative)
            self.assertNotIn("/actions/", relative)
            self.assertEqual(marker_problems(relative, source), [])
        self.assertEqual(found - MARKED_FILES, set())

    def test_checks_catch_a_command_shortcut(self):
        # Without these checks an ABORT or command shortcut would pass unnoticed.
        menu = MENU.read_text() + '\nfile.append(&item("abort", "Abort", Some((cmd, Code::KeyA))))?;'
        self.assertIn("abort", menu_actions(menu, SHORTCUTS.read_text()) - LOCAL_ACTIONS)
        bad_script = KEYS.read_text() + "\ndocument.querySelector('[data-abort-press]').click();"
        self.assertTrue(script_problems(bad_script))
        bad_marker = 'button { "data-desktop-settings":"", onclick: move |_| send_command("ABORT"), }'
        self.assertTrue(marker_problems("example.rs", bad_marker))


if __name__ == "__main__":
    unittest.main()
