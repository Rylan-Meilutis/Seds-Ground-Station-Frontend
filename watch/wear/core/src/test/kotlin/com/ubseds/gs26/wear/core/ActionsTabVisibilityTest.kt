package com.ubseds.gs26.wear.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The Actions tab is always there; actions this account cannot send are
 * shown disabled with the reason; its notes and the hide list live in
 * Settings › Actions (same cases as ActionsTabVisibilityTests in
 * ActionLayoutTests.swift).
 */
class ActionsTabVisibilityTest {
    private val signedOut = """
    {"v":1,"mode":"live","account":{"signed_in":false,"sync":"local_only"},
     "pages":[{"id":"dashboard","kind":"dashboard","title":"Dashboard","items":[]},
              {"id":"actions","kind":"actions","title":"Actions","items":[],
               "actions":[{"cmd":"Abort","label":"Abort","abort":true,"unavailable":"Sign in on the phone"},
                          {"cmd":"Dump","label":"Dump","unavailable":"Sign in on the phone"}]}],
     "actions":{"Abort":{"enabled":false,"reason":"Sign in on the phone"},"Dump":{"enabled":false,"reason":"Sign in on the phone"}},
     "catalog":{"pages":[{"id":"actions","kind":"actions","title":"Actions","items":[],
               "actions":[{"cmd":"Abort","abort":true,"unavailable":"Sign in on the phone"},{"cmd":"Dump","unavailable":"Sign in on the phone"}]}]}}
    """

    @Test
    fun actionsTabPresentByDefaultAndWhenEmpty() {
        assertTrue(WatchSettings().pageEnabled(WatchSettings.ACTIONS_PAGE_ID))
        // Before any snapshot: the placeholder tab.
        assertEquals(listOf(Page.PLACEHOLDER_ACTIONS), WatchState().tabPages())
        // A snapshot with an empty Actions page keeps it (no permission yet).
        val empty = requireNotNull(Protocol.parseSnapshot("""{"v":1,"pages":[{"id":"actions","kind":"actions","title":"Actions","items":[]}]}"""))
        assertEquals(listOf("actions"), empty.pages.map { it.id })
        assertEquals(listOf("actions"), WatchState(snapshot = empty).tabPages().map { it.id })
        // A phone that sent no Actions page still gets the tab; switched off, none.
        val none = requireNotNull(Protocol.parseSnapshot("""{"v":1,"pages":[{"id":"compass","kind":"compass","title":"Recovery","items":[]}]}"""))
        assertEquals(listOf("actions", "compass"), WatchState(snapshot = none).tabPages().map { it.id })
        val off = none.copy(settings = WatchSettings().withPageEnabled("actions", false))
        assertEquals(listOf("compass"), WatchState(snapshot = off).tabPages().map { it.id })
        // Resolved locally with nothing offered: still there, empty.
        val settings = WatchSettings(pages = listOf(PageSetting("actions", true)))
        assertEquals(listOf("actions"), resolvedPages(settings, listOf(Page("actions", PageKind.ACTIONS, "Actions"))).map { it.id })
    }

    @Test
    fun signedOutActionsAreDisabledWithTheReasonAbortToo() {
        val snap = requireNotNull(Protocol.parseSnapshot(signedOut))
        val page = snap.pages.first { it.kind == PageKind.ACTIONS }
        assertEquals(listOf("Abort", "Dump"), page.actions.map { it.cmd })
        for (action in page.actions) {
            val b = actionButton(action.abort, snap.actions[action.cmd], fresh = true, token = false, unavailable = action.unavailable)
            assertFalse(action.cmd, b.enabled)
            assertEquals(action.cmd, "Sign in on the phone", b.note)
        }
        // A sendable Abort keeps its rule (never disabled by the policy).
        assertTrue(actionButton(true, ActionState(false, "Locked"), fresh = false, token = true).enabled)
        assertEquals(
            ActionButtonState(false, "Not permitted for your account", ConfirmStyle.HOLD),
            actionButton(false, null, fresh = true, token = true, unavailable = "Not permitted for your account"),
        )
        // Unavailable actions never become dashboard or card buttons.
        val settings = WatchSettings(pages = listOf(PageSetting("dashboard", true, actions = listOf("Abort")), PageSetting("actions", true)))
        val catalog = snap.catalog.pages + Page("dashboard", PageKind.DASHBOARD, "Dashboard")
        val pages = resolvedPages(settings, catalog, snap.pages)
        assertEquals(emptyList<PageAction>(), pages.first { it.id == "dashboard" }.actions)
        assertEquals(2, pages.first { it.id == "actions" }.actions.size)
    }

    @Test
    fun settingsNotesAndHideList() {
        val snap = requireNotNull(Protocol.parseSnapshot(signedOut))
        val settings = WatchSettings().withActionHidden("Dump", true).withActionHidden("Gone", true)
        val rows = actionsSettingsRows(settings, snap.catalog.pages, snap.pages)
        assertEquals(listOf("Abort", "Dump", "Gone"), rows.map { it.cmd })
        assertEquals(listOf(false, true, true), rows.map { it.hidden })
        assertEquals("Sign in on the phone", rows[0].unavailable)
        val notes = actionsSettingsNotes(snap, rows, directConfigured = false)
        assertTrue(notes.any { it.startsWith("Not signed in on the phone") })
        assertTrue(notes.last().contains("confirm"))
        assertEquals(1, actionsSettingsNotes(null, emptyList(), false).size)
        // Hiding takes the action off the tab; showing it again brings it back.
        var s = WatchSettings(pages = listOf(PageSetting("actions", true)))
        assertEquals(listOf("Abort", "Dump"), resolvedPages(s, snap.catalog.pages, snap.pages)[0].actions.map { it.cmd })
        s = s.withActionHidden("Abort", true)
        assertEquals(listOf("Dump"), resolvedPages(s, snap.catalog.pages, snap.pages)[0].actions.map { it.cmd })
        s = s.withActionHidden("Abort", false)
        assertEquals(listOf("Abort", "Dump"), resolvedPages(s, snap.catalog.pages, snap.pages)[0].actions.map { it.cmd })
    }

    @Test
    fun version3DocumentsKeepEveryChoiceAndHiddenActionsRoundTrip() {
        val json = """
        {"version":3,"updated_ms":7,"pages":[{"id":"dashboard","enabled":true,"actions":["Abort"]},
          {"id":"flight","enabled":true,"items":["velocity"],"actions":["Dump"]},
          {"id":"actions","enabled":false},{"id":"cycle","enabled":true}],
         "user_set":["page:actions","page:cycle"],"units":"imperial"}
        """
        var s = Protocol.json.decodeFromString(WatchSettings.serializer(), json).migrated()
        assertEquals(4, s.version)
        assertEquals(emptyList<String>(), s.hiddenActions)
        assertFalse(s.pageEnabled("actions"))
        assertTrue(s.cycleOn)
        assertEquals(listOf("page:actions", "page:cycle"), s.userSet)
        assertEquals(listOf("velocity"), s.pages[1].items)
        assertEquals(listOf("Dump"), s.pages[1].actions)
        assertEquals(WatchSettings.UNITS_IMPERIAL, s.units)
        // Hidden actions survive the trip to the phone and back.
        s = s.withActionHidden("Dump", true).withActionHidden("Dump", true).withActionHidden("bad name!", true)
        assertEquals(listOf("Dump"), s.hiddenActions)
        val wire = Protocol.json.encodeToString(WatchSettings.serializer(), s)
        assertTrue(wire.contains("\"hidden_actions\":[\"Dump\"]"))
        assertEquals(s, Protocol.json.decodeFromString(WatchSettings.serializer(), wire).migrated())
        assertEquals(emptyList<String>(), s.withActionHidden("Dump", false).hiddenActions)
    }
}
