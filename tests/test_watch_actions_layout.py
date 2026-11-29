"""Wiring of the Apple Watch tabs, Actions tab and layout editor.

Swift does not build on the Linux CI hosts, so these checks pin the pieces
that keep the watch safe and generic (docs/watch-companion.md "Apple Watch
tabs", "Page actions"): every action press goes through the confirm step,
Confirm is the only sender, Abort is never slowed down, and the layout is
the synced watch settings document.
"""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APPLE = ROOT / "watch/apple"
APP = APPLE / "GS26Watch"
CORE = APPLE / "WatchCore/Sources/WatchCore"
CORE_TESTS = APPLE / "WatchCore/Tests/WatchCoreTests"


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


class XcodeGenSpec(unittest.TestCase):
    def test_new_sources_are_in_the_watch_target(self):
        spec = read(APPLE / "project.yml")
        # The app target compiles the whole GS26Watch folder and links the
        # WatchCore package, so new files need no per-file entry.
        target = spec[spec.index("  GS26Watch:"):spec.index("  GS26WatchWidgets:")]
        self.assertIn("- path: GS26Watch", target)
        self.assertIn("package: WatchCore", target)
        for name in ["ActionsView.swift", "ActionsPage.swift", "DashboardTab.swift", "DataTab.swift",
                     "LayoutEditor.swift"]:
            self.assertTrue((APP / name).is_file(), name)
        self.assertTrue((CORE / "ActionLayout.swift").is_file())
        self.assertTrue((CORE_TESTS / "ActionLayoutTests.swift").is_file())
        package = read(APPLE / "WatchCore/Package.swift")
        self.assertIn('.target(name: "WatchCore")', package)


class Tabs(unittest.TestCase):
    def test_few_tabs_dashboard_first_data_cards_then_page_tabs(self):
        root = read(APP / "RootView.swift")
        tabs = root[root.index("TabView(selection: $selection) {"):root.index(".tabViewStyle(.page)")]
        order = [tabs.index(s) for s in ["DashboardTab(", "DataTab(", "ForEach(tabPages)", "SettingsView()"]]
        self.assertEqual(order, sorted(order))
        self.assertNotIn("AlertsPage", root)
        self.assertNotIn("StatusPage", root)
        # Items pages are Data cards and the dashboard its own tab.
        self.assertRegex(root, r"pageKind != \.items && \$0\.pageKind != \.dashboard")
        self.assertIn("ActionsPage(page: page, visible: visible)", root)

    def test_dashboard_and_data_tabs_scroll_cards_and_open_their_editors(self):
        dashboard = read(APP / "DashboardTab.swift")
        self.assertIn("ScrollView", dashboard)
        for card in ["StatusCard(", "AlertsCard(", 'Card("Highlights")', 'Card("Actions")']:
            self.assertIn(card, dashboard)
        self.assertIn("onLongPressGesture", dashboard)
        self.assertIn("DashboardEditor()", dashboard)
        data = read(APP / "DataTab.swift")
        self.assertIn("pageKind == .items", data)
        self.assertIn("onLongPressGesture", data)
        self.assertIn("DataCardsEditor()", data)


class ActionsTab(unittest.TestCase):
    def test_six_per_screen_without_scrolling_paged_by_section(self):
        core = read(CORE / "ActionLayout.swift")
        self.assertIn("public let actionsPerGridPage = 6", core)
        page = read(APP / "ActionsPage.swift")
        self.assertIn("actionGridPages(page.actions)", page)
        self.assertIn(".tabViewStyle(.verticalPage)", page)
        self.assertIn("fixedRows: actionsPerGridPage / 2", page)
        grid = read(APP / "ActionsView.swift")
        fixed = grid[grid.index("private func fixedGrid"):grid.index("private func buttonState")]
        self.assertIn("GeometryReader", fixed)
        self.assertNotIn("ScrollView", fixed)

    def test_confirm_step_is_the_only_sender(self):
        grid = read(APP / "ActionsView.swift")
        self.assertEqual(grid.count("link.direct.send("), 1)
        send = grid[grid.index("private func send("):grid.index("/// One button:")]
        self.assertIn("link.direct.send(", send)
        self.assertIn("guard armed, !sending, result == nil", send)
        # A tile only expands; Confirm calls send.
        self.assertIn("{ expand(action) }", grid)
        self.assertIn("confirm: { send(action) }", grid)
        # The command and the station's text are shown.
        self.assertIn("ConfirmText(action)", grid)
        self.assertIn("text.command", grid)
        # No hold gesture or second sheet any more.
        self.assertNotIn("HoldToConfirm", grid)
        self.assertNotIn(".sheet(", grid)

    def test_auto_collapse_haptics_and_gating(self):
        grid = read(APP / "ActionsView.swift")
        self.assertIn("confirmTimeoutMs", grid)
        self.assertIn(".onChange(of: active)", grid)
        self.assertIn(".onDisappear(perform: collapse)", grid)
        for haptic in [".click", ".success", ".failure", ".retry"]:
            self.assertIn(f"WKInterfaceDevice.current().play({haptic})", grid)
        self.assertIn("actionButton(abort: action.abort, state: link.actionState(action.cmd)", grid)
        self.assertIn(".disabled(!state.enabled)", grid)

    def test_abort_is_never_slower(self):
        core = read(CORE / "ActionLayout.swift")
        self.assertRegex(core, r"confirmArmDelayMs\(abort: Bool\) -> Int64 \{ abort \? 0 :")
        direct = read(CORE / "Direct.swift")
        abort_rule = direct[direct.index("public func actionButton("):]
        self.assertIn("if abort { return ActionButtonState(enabled: true", abort_rule)


class LayoutEditor(unittest.TestCase):
    def test_drag_to_reorder_add_remove_and_confirmed_done(self):
        editor = read(APP / "LayoutEditor.swift")
        self.assertIn("LongPressGesture(minimumDuration: 0.3)", editor)
        self.assertIn(".sequenced(before: DragGesture(", editor)
        self.assertIn("minus.circle.fill", editor)
        self.assertIn("AddList(", editor)
        self.assertIn('confirmationDialog("Save \\(what)?"', editor)
        self.assertIn('ToolbarItem(placement: .confirmationAction)', editor)
        # Saved into the synced watch settings document.
        self.assertIn("link.edit {", editor)
        for call in ["setPageItems(", "setDashboardActions(", "arrangePages("]:
            self.assertIn(call, editor)

    def test_no_checkboxes_or_order_numbers(self):
        settings = read(APP / "SettingsView.swift")
        pages_editor = settings[settings.index("struct PagesEditor"):settings.index("struct CycleItemsEditor")]
        for source in [read(APP / "LayoutEditor.swift"), pages_editor]:
            self.assertNotIn("Toggle(", source)
            self.assertNotIn("checkmark", source)
            self.assertIsNone(re.search(r"Text\(\"\\\(index", source))
            self.assertNotIn("enumerated()", source)


class Docs(unittest.TestCase):
    def test_format_and_sync_are_documented(self):
        doc = read(ROOT / "docs/watch-companion.md")
        self.assertIn("## Watch tabs", doc)
        self.assertIn("### Wear OS tabs", doc)
        self.assertIn("### Format and storage", doc)
        self.assertIn("/api/account/client-settings/watch", doc)
        contract = read(ROOT / "docs/backend-contract.md")
        row = next(line for line in contract.splitlines() if "`/api/watch/actions`" in line)
        for field in ["confirm?:{title, message, button}", "dashboard?:{items:", "section?"]:
            self.assertIn(field, row)


if __name__ == "__main__":
    unittest.main()
