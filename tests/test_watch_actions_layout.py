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
        # A disabled button only opens the step to show why: Confirm is
        # disabled there and send() refuses it again.
        self.assertIn(".disabled(!armed || !state.enabled || sending)", grid)
        send = grid[grid.index("private func send("):grid.index("/// One button:")]
        self.assertIn("guard buttonState(action, fresh: link.dataIsFresh(nowMs: currentTimeMs())).enabled", send)

    def test_abort_is_never_slower(self):
        core = read(CORE / "ActionLayout.swift")
        self.assertRegex(core, r"confirmArmDelayMs\(abort: Bool\) -> Int64 \{ abort \? 0 :")
        direct = read(CORE / "Direct.swift")
        abort_rule = direct[direct.index("public func actionButton("):]
        self.assertIn("if abort { return ActionButtonState(enabled: true", abort_rule)


class ActionsTabAlwaysThere(unittest.TestCase):
    """The Actions tab is never gated on sign-in or permission; actions the
    account cannot send are shown disabled with the reason; the notes, the
    hide list and the card editor live in Settings (both watch apps)."""

    WEAR = ROOT / "watch/wear/app/src/main/kotlin/com/ubseds/gs26/wear/ui"
    WEAR_CORE = ROOT / "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core"

    def test_phone_never_drops_the_actions_page(self):
        protocol = read(ROOT / "src/telemetry_dashboard/watch_companion/protocol.rs")
        resolved = protocol[protocol.index("pub fn resolved_pages("):protocol.index("pub enum WatchMessage")]
        self.assertNotIn("chosen.is_empty()", resolved)
        self.assertIn("action_hidden", resolved)
        catalog = protocol[protocol.index("pub fn catalog("):protocol.index("pub fn page(")]
        self.assertNotIn("actions.actions.is_empty()", catalog)

    def test_watches_keep_an_empty_actions_page_and_a_placeholder(self):
        # No "drop an empty Actions page" filter on either watch.
        for source in [read(CORE / "Protocol.swift"), read(self.WEAR_CORE / "Protocol.kt")]:
            self.assertNotIn("filter(\\.shown)", source)
            self.assertNotIn("Page::shown", source)
            self.assertNotIn("var shown: Bool", source)
            self.assertNotIn("fun shown()", source)
        for source in [read(CORE / "Settings.swift"), read(self.WEAR_CORE / "Settings.kt")]:
            self.assertNotIn("actions.isEmpty { return nil }", source)
            self.assertNotIn("actions.isEmpty()) return@mapNotNull null", source)
        self.assertIn("placeholderActions", read(APP / "RootView.swift"))
        self.assertIn("PLACEHOLDER_ACTIONS", read(self.WEAR_CORE / "WatchState.kt"))
        self.assertIn("state.tabPages()", read(self.WEAR / "WatchApp.kt"))

    def test_unavailable_actions_are_disabled_with_their_reason(self):
        self.assertIn("unavailable: action.unavailable", read(APP / "ActionsView.swift"))
        self.assertIn("direct.configured, action.unavailable", read(self.WEAR / "Actions.kt"))
        for direct in [read(CORE / "Direct.swift"), read(self.WEAR_CORE / "Direct.kt")]:
            rule = direct[re.search(r"fun(c)? actionButton\(", direct).start():]
            # The account check comes before the Abort rule; the Abort rule stays.
            self.assertLess(rule.index("unavailable"), rule.index("if (abort)") if "if (abort)" in rule
                            else rule.index("if abort"))

    def test_actions_tab_shows_only_the_buttons(self):
        page = read(APP / "ActionsPage.swift")
        self.assertNotIn("for your account", page)
        self.assertIn("see Settings", page)
        wear = read(self.WEAR / "Actions.kt")
        self.assertNotIn("for your account", wear)
        self.assertIn("see Settings", wear)

    def test_notes_hide_list_and_edit_cards_are_in_settings(self):
        settings = read(APP / "SettingsView.swift")
        self.assertIn('Button("Edit cards") { editingCards = true }', settings)
        self.assertIn("ActionsSettingsSection(settings: s)", settings)
        self.assertIn("actionsSettingsNotes(", settings)
        self.assertIn("setActionHidden(row.cmd, !shown)", settings)
        self.assertNotIn('"Edit cards"', read(APP / "DataTab.swift").replace("Settings › Layout › Edit cards", ""))
        wear = read(self.WEAR / "SettingsScreen.kt")
        self.assertIn('"Edit cards" to EDIT_CARDS', wear)
        self.assertIn("actionsSettingsNotes(", wear)
        self.assertIn("withActionHidden(row.cmd, !shown)", wear)
        dashboard = read(self.WEAR / "Dashboard.kt")
        data_tab = dashboard[dashboard.index("fun DataTab("):dashboard.index("private fun EditChip(")]
        self.assertNotIn("EditChip(", data_tab)


class ActionsSwitchAndPlainButtons(unittest.TestCase):
    """The watch's own Actions switch heads the Actions tab, is the last gate
    before a command leaves the watch, and the buttons carry no description
    text (the name only; the confirm step shows why a button is disabled)."""

    WEAR = ROOT / "watch/wear/app/src/main/kotlin/com/ubseds/gs26/wear"

    def test_switch_heads_the_actions_tab_with_a_confirmation(self):
        page = read(APP / "ActionsPage.swift")
        body = page[page.index("var body: some View"):page.index("private func content(")]
        self.assertIn("ActionsSwitchButton()", body)
        switch = page[page.index("struct ActionsSwitchButton"):]
        self.assertIn(".confirmationDialog(", switch)
        self.assertIn("setActionsEnabled(!on)", switch)
        self.assertNotIn("digitalCrown", switch)
        wear = read(self.WEAR / "ui/Actions.kt")
        tab = wear[wear.index("fun ActionsTab("):wear.index("private fun ActionsSwitchChip(")]
        self.assertIn("ActionsSwitchChip(", tab)
        self.assertIn("ActionsSwitchConfirm(", tab)
        self.assertNotIn("onRotaryScrollEvent", tab)

    def test_switch_is_the_last_gate_on_the_only_command_path(self):
        swift = read(APP / "DirectLink.swift")
        send = swift[swift.index("func send(_ cmd: String"):]
        self.assertLess(send.index("commandGate(actionsEnabled:"), send.index("URLRequest("))
        kotlin = read(self.WEAR / "DirectLink.kt")
        send = kotlin[kotlin.index("suspend fun send(cmd: String)"):]
        self.assertLess(send.index("commandGate("), send.index("request(\"POST\""))
        # Stored on the watch only, never in the synced settings document.
        for settings in [read(CORE / "Settings.swift"),
                         read(ROOT / "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core/Settings.kt"),
                         read(ROOT / "src/telemetry_dashboard/watch_companion/settings.rs")]:
            self.assertNotIn("actions_enabled", settings)
        # The buttons follow it everywhere (Actions tab, dashboard, cards).
        self.assertIn("actionsEnabled: link.direct.actionsEnabled", read(APP / "ActionsView.swift"))
        self.assertIn("action.unavailable, actionsEnabled)", read(self.WEAR / "ui/Actions.kt"))

    def test_buttons_carry_no_description_text(self):
        grid = read(APP / "ActionsView.swift")
        for source in [grid, read(self.WEAR / "ui/Actions.kt")]:
            self.assertNotIn("text.title", source)
            self.assertNotIn("text.message", source)
        # The reason is shown by the confirm step, not under the name.
        self.assertNotIn("state.note?.takeIf { !state.enabled }", read(self.WEAR / "ui/Actions.kt"))

    def test_apple_buttons_are_one_line_in_fixed_rows(self):
        """Apple Watch: the name only, one line (shrunk, then cut), in rows of
        fixed height, so text never overlaps; the reason is shown by the
        confirm step (WatchCore ActionTileMetrics, ActionLayoutTests)."""
        grid = read(APP / "ActionsView.swift")
        tile = grid[grid.index("struct ActionTile: View"):grid.index("struct ConfirmPanel")]
        self.assertEqual(tile.count("Text("), 1)
        self.assertIn("Text(action.label)", tile)
        self.assertIn(".lineLimit(1)", tile)
        self.assertIn("ActionTileMetrics.minimumScale", tile)
        self.assertNotIn("Text(note)", tile)
        self.assertNotIn(".disabled(", tile)
        fixed = grid[grid.index("private func fixedGrid"):grid.index("private func buttonState")]
        self.assertIn(".frame(height: Self.rowHeight)", fixed)
        self.assertNotIn("geo.size.height", fixed)
        self.assertIn("CGFloat(ActionTileMetrics.rowHeight)", grid)
        self.assertNotIn("minHeight: 44", grid)
        tests = read(CORE_TESTS / "ActionLayoutTests.swift")
        for screen in ['("41 mm", 176', '("45 mm", 198', '("46 mm", 208', '("49 mm", 205']:
            self.assertIn(screen, tests)
        self.assertIn("testEveryNameIsOneLineInsideItsButtonOnEveryScreen", tests)

    def test_switch_is_off_until_the_user_turns_it_on(self):
        core = read(CORE / "ActionLayout.swift")
        self.assertIn("public static let defaultEnabled = false", core)
        self.assertIn("store.bool(forKey: Self.storageKey) ?? Self.defaultEnabled", core)
        self.assertIn("func testDefaultsOffAndWorksWithoutThePhone()", read(CORE_TESTS / "ActionLayoutTests.swift"))
        # Only the confirmed tap on the switch writes it; nothing turns it on by itself.
        for path in APP.glob("*.swift"):
            source = read(path)
            if path.name == "ActionsPage.swift":
                self.assertEqual(source.count("setActionsEnabled("), 1, path.name)
            elif path.name != "DirectLink.swift":
                self.assertNotIn("setActionsEnabled(", source, path.name)
                self.assertNotIn("ActionsSwitch.storageKey", source, path.name)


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
