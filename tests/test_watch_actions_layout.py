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
        self.assertRegex(read(CORE / "Status.swift"), r"pageKind != \.items && \$0\.pageKind != \.dashboard")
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


class DebugLaunchHook(unittest.TestCase):
    def test_debug_tab_and_sub_page_only_in_debug_builds(self):
        """GS26_DEBUG_TAB / GS26_DEBUG_SUB open a tab and an Actions screen at
        launch for simulator audits; the environment is read only under
        #if DEBUG, and the README documents it."""
        hook = read(APP / "DebugLaunch.swift")
        debug = hook[hook.index("#if DEBUG"):hook.index("#else")]
        release = hook[hook.index("#else"):hook.index("#endif")]
        self.assertIn('value("GS26_DEBUG_TAB")', debug)
        self.assertIn('value("GS26_DEBUG_SUB")', debug)
        self.assertIn("ProcessInfo.processInfo.environment", debug)
        self.assertNotIn("ProcessInfo", release)
        self.assertNotIn("ProcessInfo", hook.replace(debug, ""))
        self.assertIn("static let tab: String? = nil", release)
        self.assertIn("static let actionsScreen: Int? = nil", release)
        root = read(APP / "RootView.swift")
        self.assertIn("@State private var debugTab = DebugLaunch.tab", root)
        hooked = root[root.index("#if DEBUG"):]
        hooked = hooked[:hooked.index("#endif")]
        self.assertIn("DebugLaunch.rootTag(want, pages: tabPages, searchShown: searchShown)", hooked)
        self.assertIn("debugTab = nil", hooked)
        self.assertIn("@State private var selection = DebugLaunch.actionsScreen ?? 0", read(APP / "ActionsPage.swift"))
        readme = read(APPLE / "README.md")
        self.assertIn("## Debug launch hook", readme)
        self.assertIn("SIMCTL_CHILD_GS26_DEBUG_TAB", readme)


class ActionsTab(unittest.TestCase):
    def test_one_two_column_grid_per_watch_without_scrolling(self):
        """At most six per screen; every screen of a watch has the same
        two-column grid (2 x 3 where its rows hold two lines of a name, else
        2 x 2: WatchCore ActionGridArea.shape), chosen from the screen, never
        from the names, so no screen mixes one- and two-column layouts. The
        area comes from the screen's edges, not the safe area SwiftUI reports
        inside the root pager (which shrank it to 1 x 3 on the 46 mm sim)."""
        core = read(CORE / "ActionLayout.swift")
        self.assertIn("public let actionsPerGridPage = 6", core)
        self.assertIn("public func actionGridPages(_ actions: [PageAction], area: ActionGridArea)", core)
        pages = core[core.index("public func actionGridPages(_ actions: [PageAction], area:"):]
        self.assertIn("let shape = area.shape\n", pages[:300])
        self.assertNotIn("shape(for:", core)
        lock = read(CORE / "ActionsLock.swift")
        self.assertIn("public struct ActionGridShape", lock)
        self.assertIn("public struct ActionGridArea", lock)
        self.assertIn("public static let ladder = [ActionGridShape.sixUp, ActionGridShape.fourUp]", lock)
        self.assertNotIn("shape(for labels", lock)
        self.assertIn("public static let wrapLines = 2", lock)
        # The Actions tab's bounds ignore the reported safe area.
        bounds = lock[lock.index("public static func bounds(screen: CompassScreen)"):]
        bounds = bounds[:bounds.index("}")]
        self.assertIn("AppleWatchChrome.screenTop", bounds)
        self.assertIn("AppleWatchChrome.screenBottom", bounds)
        self.assertNotIn("safeTop", bounds)
        page = read(APP / "ActionsPage.swift")
        self.assertIn("actionGridPages(page.actions, area: ActionsTabLayout.area(screen: screen))", page)
        self.assertIn("WKInterfaceDevice.current().screenBounds", page)
        self.assertIn(".tabViewStyle(.verticalPage)", page)
        self.assertGreaterEqual(page.count(".ignoresSafeArea()"), 3)
        self.assertNotIn("geo.safeAreaInsets", page)
        self.assertIn("ActionsGrid(actions: screen.actions, shape: screen.shape, active: active)", page)
        grid = read(APP / "ActionsView.swift")
        fixed = grid[grid.index("private func fixedGrid"):grid.index("private func buttonState")]
        self.assertIn("GeometryReader", fixed)
        self.assertNotIn("ScrollView", fixed)
        # The buttons fill the area in the watch's grid; a short last screen
        # has fewer, taller rows; a lone Abort is centred (`grid.top`).
        self.assertIn("ActionGridLayout.of(shape: shape, count: actions.count, height:", fixed)
        self.assertIn(".padding(.top, CGFloat(grid.top))", fixed)
        # An odd last button spans both columns at the row height: rows come
        # from `rowCells`, its name gets the room of its row, no empty cell.
        self.assertIn("let rows = grid.rowCells(count: actions.count)", fixed)
        self.assertIn("room: grid.textWidth(width: width, perRow: cells.count)", fixed)
        self.assertIn(".frame(height: CGFloat(grid.rowHeight))", fixed)
        self.assertNotIn("Color.clear", fixed)
        layout = lock[lock.index("public struct ActionGridLayout"):lock.index("// MARK: System chrome")]
        self.assertIn("if count == 1 {", layout)
        self.assertIn("(height - ActionTileMetrics.spacing) / 2", layout)
        self.assertIn("(count + columns - 1) / columns", layout)
        self.assertIn("public func rowCells(count: Int) -> [[Int]]", layout)
        self.assertIn("rowCells(count: count)", layout[layout.index("public func tiles("):])
        tests = read(CORE_TESTS / "ActionsLockTests.swift")
        self.assertIn("testTheActionsAreaComesFromTheScreenNotTheSafeArea", tests)
        self.assertIn('("46 mm sim", 208, 248, 53, 36)', tests)
        layout_tests = read(CORE_TESTS / "ActionLayoutTests.swift")
        self.assertIn("testEveryScreenOfAWatchHasTheSameTwoColumnGrid", layout_tests)
        self.assertIn('XCTAssertEqual(pages.filter { $0.section == "FC" }.map(\\.actions.count), [6, 5])',
                      layout_tests)
        self.assertIn("testAShortLastScreenGrowsItsRows", layout_tests)
        self.assertIn("testAnOddLastButtonSpansBothColumnsAtTheRowHeight", tests)

    def test_confirm_step_is_the_only_sender(self):
        grid = read(APP / "ActionsView.swift")
        self.assertEqual(grid.count("link.direct.send("), 1)
        send = grid[grid.index("private func send("):grid.index("/// One button:")]
        self.assertIn("link.direct.send(", send)
        self.assertIn("guard armed, !sending, result == nil", send)
        # A tile only expands (or asks to unlock); Confirm calls send.
        self.assertIn("{ tap(action, fresh: fresh) }", grid)
        self.assertIn("confirm: { send(action) }", grid)
        # The command and the station's text are shown.
        self.assertIn("ConfirmText(action)", grid)
        self.assertIn("text.command", grid)
        # No hold gesture or second confirm sheet any more (the only sheet
        # is the unlock prompt, which never sends).
        self.assertNotIn("HoldToConfirm", grid)
        self.assertNotIn(".sheet(", grid)
        self.assertIn(".unlockActionsPrompt(", grid)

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
        self.assertIn("let state = buttonState(action, fresh: link.dataIsFresh(nowMs: currentTimeMs()))", send)
        self.assertIn("guard state.enabled else { return }", send)
        # A pressable Abort that cannot go out says so and sends nothing.
        not_sent = send[send.index("if let reason = state.notSent"):]
        self.assertLess(not_sent.index("result = abortNotSent(reason)"), not_sent.index("return"))
        self.assertLess(send.index("state.notSent"), send.index("link.direct.send("))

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
        # RootView takes its tabs from WatchCore `tabPages`, which adds the placeholder.
        self.assertIn("WatchCore.tabPages(", read(APP / "RootView.swift"))
        self.assertIn("tabs.insert(.placeholderActions, at: 0)", read(CORE / "Status.swift"))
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

    def test_no_explainer_paragraphs_anywhere(self):
        """watch-feedback-7: the explainer cards ("being set up on the phone",
        "N shown disabled", "Every press asks to confirm") are gone from both
        watches; a disabled button says why when tapped."""
        sources = [read(APP / "SettingsView.swift"), read(APP / "ActionsPage.swift"),
                   read(self.WEAR / "SettingsScreen.kt"), read(self.WEAR / "Actions.kt"),
                   read(CORE / "ActionLayout.swift"), read(self.WEAR_CORE / "ActionLayout.kt")]
        for source in sources:
            self.assertNotIn("actionsSettingsNotes", source)
            self.assertNotIn("shown disabled: not permitted", source)
            self.assertNotIn("Every press asks to confirm", source)
            self.assertNotIn("is being set up on the phone (Direct link)", source)

    def test_hide_list_and_edit_cards_are_in_settings(self):
        settings = read(APP / "SettingsView.swift")
        self.assertIn('Button("Edit cards") { editingCards = true }', settings)
        self.assertIn("ActionsSettingsSection(settings: s)", settings)
        self.assertIn("setActionHidden(row.cmd, !shown)", settings)
        self.assertNotIn('"Edit cards"', read(APP / "DataTab.swift").replace("Settings › Layout › Edit cards", ""))
        wear = read(self.WEAR / "SettingsScreen.kt")
        self.assertIn('"Edit cards" to EDIT_CARDS', wear)
        self.assertIn("withActionHidden(row.cmd, !shown)", wear)
        dashboard = read(self.WEAR / "Dashboard.kt")
        data_tab = dashboard[dashboard.index("fun DataTab("):dashboard.index("private fun EditChip(")]
        self.assertNotIn("EditChip(", data_tab)


class ActionsLockAndPlainButtons(unittest.TestCase):
    """The watch's Actions lock: a glyph at the start of the header (beside
    the time on the Apple Watch; no toolbar row of its own, never an overlay), an "Unlock actions?" prompt,
    relock after 60 s or in the background, and the last gate before a
    command leaves the watch. The buttons carry no description text (the
    name only; the confirm step shows why a button is disabled)."""

    WEAR = ROOT / "watch/wear/app/src/main/kotlin/com/ubseds/gs26/wear"

    def test_lock_glyph_is_in_the_header_with_an_unlock_prompt(self):
        page = read(APP / "ActionsPage.swift")
        body = page[page.index("var body: some View"):page.index("private func content(")]
        # No navigation bar or toolbar: its row under the time cost the grid a row.
        self.assertNotIn("NavigationStack", page)
        self.assertNotIn(".toolbar", page)
        self.assertNotIn("ToolbarItem(", page)
        # No overlay or switch button above the grid any more.
        self.assertNotIn("ActionsSwitchButton", page)
        self.assertNotIn(".overlay(", body)
        # The header starts with the glyph, beside the time; the screen draws
        # the model's rectangles (WatchCore ActionsTabLayout.apple), so it
        # keeps clear of the time and the page dots.
        screen = page[page.index("struct ActionScreen: View"):]
        self.assertIn("let layout = ActionsTabLayout.apple(screen: device, count: screen.actions.count, screens: count,",
                      screen)
        row = screen[screen.index("HStack(spacing: CGFloat(ActionsTabLayout.lockGap))"):screen.index("ActionsGrid(")]
        self.assertLess(row.index("ActionsLockButton()"), row.index("Text(screen.title)"))
        self.assertIn(".frame(width: CGFloat(header.width), height: CGFloat(header.height))", row)
        self.assertIn(".offset(x: CGFloat(header.x), y: CGFloat(header.y))", row)
        self.assertIn(".truncationMode(.tail)", row)
        # Size and lines from WatchCore ActionHeaderText: a long title wraps
        # onto two lines before anything is cut (ActionLabelFitTests).
        self.assertIn("let titleText = layout.titleText(screen.title)", screen)
        self.assertIn(".lineLimit(titleText.lines)", row)
        grid = screen[screen.index("ActionsGrid("):]
        self.assertIn(".frame(width: CGFloat(grid.width), height: CGFloat(grid.height))", grid)
        self.assertIn(".offset(x: CGFloat(grid.x), y: CGFloat(grid.y))", grid)
        # One page indicator: the system's vertical dots, no "n/m" counter.
        self.assertNotIn("screen.id + 1", page)
        self.assertNotIn("counterWidth", page)
        self.assertNotIn("verticalDotsInset", page)
        self.assertIn(".tabViewStyle(.verticalPage)", page)
        self.assertIn("ActionsTabLayout.area(screen: screen)", body)
        self.assertIn(".ignoresSafeArea()", body)
        button = page[page.index("struct ActionsLockButton"):page.index("struct UnlockActionsSheet")]
        self.assertIn(".unlockActionsPrompt(isPresented: $asking) { link.direct.unlockActions() }", button)
        self.assertIn("link.direct.lockActions()", button)
        self.assertIn("ActionTileMetrics.titleHeight", button)
        self.assertNotIn("digitalCrown", button)
        self.assertIn("sheet(isPresented: isPresented) { UnlockActionsSheet(unlock: unlock) }", page)
        lock = read(CORE / "ActionsLock.swift")
        model = lock[lock.index("public static func apple("):]
        self.assertIn("let lock = LayoutRect(x: header.x, y: header.y, width: m.titleHeight, height: m.titleHeight)", model)
        self.assertNotIn("glyphSize", lock)
        self.assertNotIn("counterWidth", lock)
        self.assertNotIn("verticalDotsInset", lock)
        header = lock[lock.index("public static func header(screen: CompassScreen)"):]
        self.assertIn("width: max(0, clock.x - clockGap - x)", header[:header.index("\n    }\n")])
        wear = read(self.WEAR / "ui/Actions.kt")
        tab = wear[wear.index("fun ActionsTab("):wear.index("private fun UnlockPanel(")]
        self.assertIn("UnlockPanel(", tab)
        self.assertIn("ctx.link.direct.unlockActions()", tab)
        self.assertIn("ctx.link.direct.lockActions()", tab)
        self.assertNotIn("onRotaryScrollEvent", tab)
        screen = wear[wear.index("private fun ActionScreen("):]
        self.assertIn("LockButton(ctx.actionsUnlocked, glyph)", screen)
        self.assertIn("ActionsTabLayout.headerRoom(size)", screen)
        self.assertIn("ActionsTabLayout.gridBottom(size)", screen)
        # Wear: no room beside TimeText on a round face; the header row keeps
        # the screen's position (the one page indicator of the Actions screens).
        self.assertIn("ActionsTabLayout.screenTitle(screen, count)", screen)
        self.assertIn("ActionsTabLayout.titleScale(title, size)", screen)
        self.assertNotIn("VerticalPageIndicator", wear)
        wear_core = read(ROOT / "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core/ActionsLock.kt")
        self.assertIn('"${page.title} · ${page.id + 1}/$count"', wear_core)
        self.assertIn("fun headerBesideTime(size: Double): Boolean", wear_core)
        self.assertIn("fun headerBesideTheTimeOnlyWhereTheFaceHasRoom()",
                      read(ROOT / "watch/wear/core/src/test/kotlin/com/ubseds/gs26/wear/core/ActionsLockTest.kt"))
        tests = read(CORE_TESTS / "ActionsLockTests.swift")
        for needle in ["XCTAssertEqual(layout.lock.y, layout.title.y, at)",
                       "XCTAssertEqual(layout.grid.maxY, bottom, accuracy: 1e-9, at)",
                       'XCTAssertLessThanOrEqual(layout.header.maxY, top, "\\(at): header inside the clock strip")',
                       "XCTAssertEqual(layout.grid.maxX, s.width - ActionTileMetrics.screenMargin, accuracy: 1e-9, at)",
                       'XCTAssertFalse(layout.parts.contains { $0.name.contains("counter") }, at)',
                       "XCTAssertLessThan(abort.height, layout.grid.height * 0.6, at)",
                       "testALoneAbortIsLargeButNotTheWholeAreaAndShortScreensGrow"]:
            self.assertIn(needle, tests)

    def test_relocks_after_a_minute_and_in_the_background(self):
        core = read(CORE / "ActionsLock.swift")
        self.assertIn("public static let relockAfterMs: Int64 = 60_000", core)
        wear_core = read(ROOT / "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core/ActionsLock.kt")
        self.assertIn("const val RELOCK_AFTER_MS = 60_000L", wear_core)
        swift = read(APP / "DirectLink.swift")
        unlock = swift[swift.index("func unlockActions()"):swift.index("func lockActions()")]
        self.assertIn("ActionsLock.relockAfterMs", unlock)
        self.assertIn("systemUptime", swift)
        root = read(APP / "RootView.swift")
        self.assertIn("if scenePhase == .background { link.direct.lockActions() }", root)
        kotlin = read(self.WEAR / "DirectLink.kt")
        self.assertIn("main.postDelayed(relock, ActionsLock.RELOCK_AFTER_MS)", kotlin)
        self.assertIn("SystemClock.elapsedRealtime()", kotlin)
        activity = read(self.WEAR / "MainActivity.kt")
        stop = activity[activity.index("override fun onStop()"):]
        self.assertIn("link.direct.lockActions()", stop)

    def test_lock_is_the_last_gate_on_the_only_command_path(self):
        swift = read(APP / "DirectLink.swift")
        send = swift[swift.index("func send(_ cmd: String, abort: Bool"):]
        self.assertLess(send.index("commandGate(actionsUnlocked:"), send.index("URLRequest("))
        self.assertIn("abort: abort)", send[:send.index("URLRequest(")])
        kotlin = read(self.WEAR / "DirectLink.kt")
        send = kotlin[kotlin.index("suspend fun send(cmd: String, abort: Boolean)"):]
        self.assertLess(send.index("commandGate("), send.index("request(\"POST\""))
        self.assertIn(", abort)?.let { return it }", send[:send.index("request(\"POST\"")])
        # The press says whether it is Abort (the PageAction's own flag).
        self.assertIn("link.direct.send(action.cmd, abort: action.abort)", read(APP / "ActionsView.swift"))
        self.assertIn("ctx.link.direct.send(action.cmd, action.abort)", read(self.WEAR / "ui/Actions.kt"))
        # Never stored as a setting, never in the synced settings document.
        for settings in [read(CORE / "Settings.swift"),
                         read(ROOT / "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core/Settings.kt"),
                         read(ROOT / "src/telemetry_dashboard/watch_companion/settings.rs")]:
            self.assertNotIn("actions_enabled", settings)
            self.assertNotIn("actions_unlocked", settings)
        # The buttons follow it everywhere (Actions tab, dashboard, cards).
        self.assertIn("actionsUnlocked: link.direct.actionsUnlocked", read(APP / "ActionsView.swift"))
        self.assertIn("action.unavailable, actionsUnlocked)", read(self.WEAR / "ui/Actions.kt"))
        # A locked button asks to unlock, then opens its confirm step.
        grid = read(APP / "ActionsView.swift")
        tap = grid[grid.index("private func tap("):grid.index("private func expand(")]
        self.assertIn(".locked", tap)
        self.assertIn("unlockFor = action", tap)
        self.assertIn("expand(action)", grid[grid.index(".unlockActionsPrompt("):grid.index("private func fixedGrid")])

    def test_abort_bypasses_the_lock(self):
        """Abort bypasses the Actions lock (a manual Abort is never delayed):
        never dimmed, badged or asking to unlock, and commandGate lets it
        through locked or not; every other command is still refused while
        locked. Abort keeps its other rules: never disabled by the policy or
        stale data, Confirm live at once."""
        kotlin_core = ROOT / "watch/wear/core/src/main/kotlin/com/ubseds/gs26/wear/core"
        for path in [CORE / "Direct.swift", kotlin_core / "Direct.kt"]:
            source = read(path)
            self.assertIn("if abort { return ActionButtonState(enabled: true" if path.suffix == ".swift"
                          else "if (abort) return ActionButtonState(true, state?.reason, confirm)", source)
            self.assertIn("!actionsUnlocked && !abort && open.enabled", source)
        self.assertIn("actionsUnlocked || abort ? nil :", read(CORE / "ActionsLock.swift"))
        self.assertIn("if (actionsUnlocked || abort) null else", read(kotlin_core / "ActionsLock.kt"))
        self.assertIn("ActionsLockTests.swift", [p.name for p in CORE_TESTS.iterdir()])
        tests = read(CORE_TESTS / "ActionsLockTests.swift")
        self.assertIn("testLockedButtonsShowTheLockAndAbortBypassesIt", tests)
        self.assertIn("XCTAssertNil(commandGate(actionsUnlocked: false, abort: true))", tests)
        self.assertIn("XCTAssertEqual(commandGate(actionsUnlocked: false, abort: false)?.outcome, .refused)", tests)
        self.assertIn("testActionsScreenHasNoOverlapOnAnyWatch", tests)
        # Unchanged by the grid sizing: Abort still bypasses the lock.
        self.assertIn("lockedAbort.locked", tests)

    def test_buttons_carry_no_description_text(self):
        grid = read(APP / "ActionsView.swift")
        for source in [grid, read(self.WEAR / "ui/Actions.kt")]:
            self.assertNotIn("text.title", source)
            self.assertNotIn("text.message", source)
        # The reason is shown by the confirm step, not under the name.
        self.assertNotIn("state.note?.takeIf { !state.enabled }", read(self.WEAR / "ui/Actions.kt"))

    def test_apple_buttons_show_whole_names_in_fixed_rows(self):
        """Apple Watch: the name only, whole, wrapped at spaces on the lines its
        row holds, at the size WatchCore ActionTileText gives (the fixed size,
        smaller only for a single word wider than the button or a name that
        needs more lines than the row holds; never cut), in rows of fixed
        height, so text never overlaps; the reason is shown by the confirm
        step (WatchCore ActionTileMetrics, ActionGridArea, ActionLayoutTests).
        The lock badge goes in front of a name only where it costs it no size;
        the phone's state badge is the only other text, on its own line where
        it costs the name nothing (WatchCore ActionTileText.tile stateBadge),
        and the colours come from the shared role table (actionTileLook)."""
        grid = read(APP / "ActionsView.swift")
        tile = grid[grid.index("struct ActionTile: View"):grid.index("struct ConfirmPanel")]
        self.assertEqual(tile.count("Text("), 2)
        self.assertIn("Text(action.label)", tile)
        self.assertIn("Text(text.uppercased())", tile)
        self.assertIn(".lineLimit(look.badge == nil ? lines : max(1, lines - 1))", tile)
        self.assertIn("actionTileLook(role: action.colourRole", tile)
        self.assertIn("stateBadge: link.actionState(action.cmd)?.badge", grid)
        self.assertIn("var lines: Int = 1", tile)
        self.assertIn("ActionTileMetrics.fontSize * (scale ?? 1)", tile)
        self.assertIn("ActionTileMetrics.minimumScale", tile)
        self.assertIn("if look.lockBadge && badge {", tile)
        self.assertIn("lines: grid.lines, scale: text.scale", grid)
        self.assertNotIn("Text(note)", tile)
        self.assertNotIn(".disabled(", tile)
        fixed = grid[grid.index("private func fixedGrid"):grid.index("private func buttonState")]
        # Rows all the same height, from the area (never below one line's row).
        self.assertIn(".frame(height: CGFloat(grid.rowHeight))", fixed)
        self.assertIn("CGFloat(ActionTileMetrics.rowHeight)", grid)
        self.assertNotIn("minHeight: 44", grid)
        core = read(CORE / "ActionLayout.swift")
        self.assertIn("public static func tile(_ label: String, room: Double, lines: Int, locked: Bool)", core)
        self.assertIn("public static let lineHeight = fontSize * 1.2", core)
        lock_tests = read(CORE_TESTS / "ActionsLockTests.swift")
        for screen in ['("40 mm", 162', '("41 mm", 176', '("42 mm", 187', '("44 mm", 184', '("45 mm", 198',
                       '("46 mm", 208', '("49 mm", 205']:
            self.assertIn(screen, lock_tests)
        tests = read(CORE_TESTS / "ActionLayoutTests.swift")
        for name in ["testEveryNameIsWholeInsideItsButtonOnEveryScreen", "testANameTooLongForAnyButtonIsFlaggedNotCut",
                     "XCTAssertFalse(text.truncated, where_)", '"Reinit Barometer"', '"Kalman: start (HITL)"']:
            self.assertIn(name, tests)

    def test_locked_on_every_launch_and_never_stored(self):
        core = read(CORE / "ActionsLock.swift")
        self.assertIn("private var unlockedAtMs: Int64?", core)
        self.assertIn("func testStartsLockedAndRelocksAfterSixtySeconds()", read(CORE_TESTS / "ActionsLockTests.swift"))
        # Only the unlock prompt unlocks; the old stored switch is deleted at start.
        for path in APP.glob("*.swift"):
            source = read(path)
            if path.name == "ActionsPage.swift":
                self.assertEqual(source.count("link.direct.unlockActions()"), 1, path.name)
            elif path.name == "ActionsView.swift":
                self.assertEqual(source.count("link.direct.unlockActions()"), 1, path.name)
            elif path.name != "DirectLink.swift":
                self.assertNotIn("unlockActions(", source, path.name)
        swift = read(APP / "DirectLink.swift")
        self.assertIn("defaults.removeObject(forKey: ActionsLock.legacyStorageKey)", swift)
        self.assertNotIn("defaults.set(true", swift)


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
