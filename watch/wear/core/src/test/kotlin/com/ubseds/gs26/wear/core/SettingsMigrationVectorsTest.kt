package com.ubseds.gs26.wear.core

import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * `settings_migration` vectors (settings.rs and SettingsMigrationTests.swift
 * check the same cases): settings schema version 4, the opt-in auto-cycle
 * page, the always-present Actions page, the hidden actions and the
 * user-set flags.
 * Cases: fresh install, old store with defaults, old store with values the
 * user changed, permission on and off, edits after the upgrade.
 */
class SettingsMigrationVectorsTest {
    private val block: JsonObject by lazy {
        Json.parseToJsonElement(vectorFile().readText()).jsonObject["settings_migration"]!!.jsonObject
    }

    private fun vectorFile(): File {
        System.getProperty("gs26.testVectors")?.let { File(it) }?.takeIf { it.isFile }?.let { return it }
        var dir: File? = File("").absoluteFile
        while (dir != null) {
            listOf(File(dir, "test-vectors.json"), File(dir, "watch/test-vectors.json"))
                .firstOrNull { it.isFile }?.let { return it }
            dir = dir.parentFile
        }
        error("watch/test-vectors.json not found from ${File("").absolutePath}")
    }

    /** The catalog pages with the offered actions on the Actions page. */
    private fun catalog(offered: List<String>): List<Page> {
        val pages = Protocol.json.decodeFromJsonElement(ListSerializer(Page.serializer()), block["catalog_pages"]!!)
        return pages.map { p ->
            if (p.kind != PageKind.ACTIONS) p
            else p.copy(actions = offered.map { PageAction(cmd = it, label = it, abort = it == "Abort") })
        }
    }

    @Test
    fun migrationVectors() {
        val cases = block["cases"]!!.jsonArray.map { it.jsonObject }
        assertTrue(cases.size >= 8)
        for (c in cases) {
            val name = c["name"]!!.jsonPrimitive.content
            val stored = c["stored"]
            val loaded = if (stored == null || stored == JsonNull) WatchSettings()
            else Protocol.json.decodeFromJsonElement(WatchSettings.serializer(), stored).migrated()
            // An edit goes through the watch's own edit path.
            var state = WatchState(pendingSettings = loaded)
            val edit = c["edit"]?.takeIf { it != JsonNull }?.jsonObject
            if (edit != null) {
                state = state.edit(1_000) { s ->
                    edit.entries.fold(s) { acc, (id, on) -> acc.withPageEnabled(id, on.jsonPrimitive.boolean) }
                } ?: error("$name: edit changed nothing")
            }
            val s = state.settings
            // expect is the phone's result; `watch` overrides fields for the watch cores.
            val want = JsonObject(c["expect"]!!.jsonObject + (c["watch"]?.jsonObject ?: emptyMap()))
            assertEquals(name, want["version"]!!.jsonPrimitive.int, s.version)
            assertEquals(name, want["cycle"]!!.jsonPrimitive.boolean, s.pageEnabled(WatchSettings.CYCLE_PAGE_ID))
            assertEquals(name, want["actions"]!!.jsonPrimitive.boolean, s.pageEnabled(WatchSettings.ACTIONS_PAGE_ID))
            assertEquals(name, want["user_set"]!!.jsonArray.map { it.jsonPrimitive.content }, s.userSet)
            val offered = c["offered"]!!.jsonArray.map { it.jsonPrimitive.content }
            val resolved = resolvedPages(s, catalog(offered))
            assertEquals(name, want["pages"]!!.jsonArray.map { it.jsonPrimitive.content }, resolved.map { it.id })
            want["hidden_actions"]?.let { hidden -> assertEquals(name, hidden.jsonArray.map { it.jsonPrimitive.content }, s.hiddenActions) }
            want["page_items"]?.jsonObject?.forEach { (id, lists) ->
                val page = s.pages.first { it.id == id }
                assertEquals("$name: $id", lists.jsonObject["items"]!!.jsonArray.map { it.jsonPrimitive.content }, page.items)
                assertEquals("$name: $id", lists.jsonObject["actions"]!!.jsonArray.map { it.jsonPrimitive.content }, page.actions)
            }
            want["actions_page"]?.let { cmds ->
                assertEquals(name, cmds.jsonArray.map { it.jsonPrimitive.content }, resolved.firstOrNull { it.id == WatchSettings.ACTIONS_PAGE_ID }?.actions?.map { it.cmd })
            }
            // Encoding and migrating again changes nothing.
            val again = Protocol.json.decodeFromString(WatchSettings.serializer(), Protocol.json.encodeToString(WatchSettings.serializer(), s)).migrated()
            assertEquals(name, s, again)
        }
    }

    @Test
    fun snapshotKeepsAnEmptyActionsPageAndMigratesSettings() {
        val json = JsonObject(
            mapOf(
                "v" to JsonPrimitive(1),
                "pages" to Json.parseToJsonElement(
                    """[{"id":"actions","kind":"actions","title":"Actions","items":[]},{"id":"compass","kind":"compass","title":"Recovery","items":[]}]""",
                ),
                "catalog" to Json.parseToJsonElement("""{"pages":[{"id":"actions","kind":"actions","title":"Actions"}]}"""),
                "settings" to Json.parseToJsonElement("""{"version":2,"pages":[{"id":"cycle","enabled":true},{"id":"actions","enabled":false}]}"""),
            ),
        ).toString()
        val snap = Protocol.parseSnapshot(json)!!
        assertEquals(listOf("actions", "compass"), snap.pages.map { it.id })
        assertEquals(1, snap.catalog.pages.size)
        assertEquals(4, snap.settings.version)
        assertFalse(snap.settings.cycleOn)
        assertFalse(snap.settings.pageEnabled("actions"))
        assertEquals(listOf("page:actions"), snap.settings.userSet)
    }

    @Test
    fun flagsAreStickyAndTheDashboardStaysOn() {
        val on = WatchSettings().withPageEnabled("cycle", true).notingUserChanges(WatchSettings())
        assertEquals(listOf("page:cycle"), on.userSet)
        val dropped = on.copy(userSet = emptyList()).withPageEnabled("dashboard", false).notingUserChanges(on)
        assertEquals(listOf("page:cycle"), dropped.userSet)
        assertTrue(dropped.pageEnabled("dashboard"))
        // Fresh defaults: every registry page, the cycle page off.
        assertEquals(WatchSettings.DEFAULT_PAGES, WatchSettings().pages.map { it.id })
        assertFalse(WatchSettings().cycleOn)
    }
}

/** `direct_link_setting` vectors (DirectLinkRowTests in SettingsMigrationTests.swift checks the same). */
class DirectLinkRowVectorsTest {
    @Test
    fun directLinkSettingVectors() {
        var dir: File? = File("").absoluteFile
        var file: File? = System.getProperty("gs26.testVectors")?.let { File(it) }?.takeIf { it.isFile }
        while (file == null && dir != null) {
            file = listOf(File(dir, "test-vectors.json"), File(dir, "watch/test-vectors.json")).firstOrNull { it.isFile }
            dir = dir.parentFile
        }
        val cases = Json.parseToJsonElement(file!!.readText()).jsonObject["direct_link_setting"]!!.jsonObject["cases"]!!.jsonArray
        assertEquals(8, cases.size)
        for (c in cases.map { it.jsonObject }) {
            val row = DirectLinkRow.of(
                c["pref"]!!.jsonPrimitive.boolean,
                c["configured"]!!.jsonPrimitive.boolean,
                c["phone_signed_in"]!!.jsonPrimitive.boolean,
            )
            val want = c["expect"]!!.jsonObject
            assertEquals(c.toString(), want["shown_on"]!!.jsonPrimitive.boolean, row.shownOn)
            assertEquals(c.toString(), want["enabled"]!!.jsonPrimitive.boolean, row.enabled)
            assertEquals(c.toString(), want["note"]!!.takeIf { it != JsonNull }?.jsonPrimitive?.content, row.note)
            // Never shown on without credentials or a signed-in phone.
            if (!row.enabled) assertFalse(row.shownOn)
        }
    }
}
