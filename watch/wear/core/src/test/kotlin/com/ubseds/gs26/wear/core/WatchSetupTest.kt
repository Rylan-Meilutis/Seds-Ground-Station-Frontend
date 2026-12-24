package com.ubseds.gs26.wear.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The single page before the watch is synced, its message for each phone
 * state, the transition to the full pager and back, and the offline-data
 * pages without commands (WatchSetupTests.swift checks the same).
 */
class WatchSetupTest {
    private val vectors: JsonObject by lazy { Json.parseToJsonElement(vectorFile().readText()).jsonObject }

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

    private fun snap(json: String): Snapshot = requireNotNull(Protocol.parseSnapshot(json))

    @Test
    fun watchSetupVectors() {
        val cases = vectors["watch_setup"]!!.jsonArray.map { it.jsonObject }
        assertTrue(cases.size >= 10)
        val seen = mutableSetOf<WatchSetup?>()
        for (c in cases) {
            val name = c["name"]!!.jsonPrimitive.content
            val snapshot = c["snapshot"]!!.takeIf { it != JsonNull }
                ?.let { Protocol.json.decodeFromJsonElement(Snapshot.serializer(), it) }
            val age = c["age_ms"]!!.jsonPrimitive.long
            val reachable = c["reachable"]!!.jsonPrimitive.boolean
            val setup = WatchSetup.of(snapshot, age, resuming = c["resuming"]!!.jsonPrimitive.boolean)
            val want = c["setup"]!!.takeIf { it != JsonNull }?.jsonPrimitive?.content
            assertEquals(name, want, setup?.key)
            seen += setup
            if (setup != null) {
                val status = ConnectionStatus.of(snapshot, age, reachable)
                val details = c["details"]!!.jsonArray.map { d ->
                    val o = d.jsonObject
                    StatusLine(o["text"]!!.jsonPrimitive.content, StatusTone.valueOf(o["tone"]!!.jsonPrimitive.content.uppercase()))
                }
                assertEquals(name, details, setup.details(snapshot, status))
                // The message is never repeated in its own details.
                assertFalse(name, setup.details(snapshot, status).any { it.text == setup.text })
            }
        }
        // Every state and the synced state are covered.
        assertEquals(WatchSetup.entries.toSet() + setOf(null), seen)
    }

    @Test
    fun messagesSayWhatIsMissing() {
        assertEquals("Open the GS app on your phone", WatchSetup.OPEN_PHONE_APP.text)
        assertEquals("Connect the phone app to a ground station", WatchSetup.CONNECT_STATION.text)
        assertEquals("Sign in on your phone", WatchSetup.SIGN_IN.text)
        assertEquals("Waiting for the ground station", WatchSetup.WAITING_FOR_STATION.text)
    }

    /** Not synced, synced when a fresh snapshot arrives, back to one page once it is older than the link timeout. */
    @Test
    fun transitionFromSingleToFullAndBack() {
        var state = WatchState()
        assertEquals(WatchSetup.OPEN_PHONE_APP, WatchSetup.of(state.snapshot, state.elapsedMs(0)))
        state = state.onSnapshot(snap("""{"v":1,"mode":"no_station","station":{"link":"offline"}}"""), nowMs = 1_000)
        assertEquals(WatchSetup.CONNECT_STATION, WatchSetup.of(state.snapshot, state.elapsedMs(2_000)))
        state = state.onSnapshot(snap("""{"v":1,"mode":"live","link_timeout_s":15,"station":{"link":"connected"}}"""), nowMs = 3_000)
        assertNull(WatchSetup.of(state.snapshot, state.elapsedMs(3_000)))
        assertNull(WatchSetup.of(state.snapshot, state.elapsedMs(18_000)))
        assertEquals(WatchSetup.OPEN_PHONE_APP, WatchSetup.of(state.snapshot, state.elapsedMs(18_001)))
        // Back on screen within the grace period: still synced while the update is on its way.
        assertNull(WatchSetup.of(state.snapshot, state.elapsedMs(18_001), resuming = true))
        assertTrue(Resume.active(resumedAtMs = 20_000, nowMs = 25_000, hasSnapshot = true, canAnswer = true))
        assertFalse(Resume.active(resumedAtMs = 20_000, nowMs = 30_000, hasSnapshot = true, canAnswer = true))
        assertFalse(Resume.active(resumedAtMs = 20_000, nowMs = 25_000, hasSnapshot = true, canAnswer = false))
        assertFalse(Resume.active(resumedAtMs = null, nowMs = 25_000, hasSnapshot = true, canAnswer = true))
        // A new snapshot syncs it again.
        state = state.onSnapshot(state.snapshot!!, nowMs = 40_000)
        assertNull(WatchSetup.of(state.snapshot, state.elapsedMs(40_500)))
    }

    private val pagesJson = """
        "pages":[{"id":"dashboard","kind":"dashboard","title":"Dashboard","items":["flight_state"],"actions":[{"cmd":"Abort","label":"Abort","abort":true}]},
                 {"id":"tanks","kind":"items","title":"Tanks","items":["ox_p"],"actions":[{"cmd":"Vent","label":"Vent"}]},
                 {"id":"actions","kind":"actions","title":"Actions","items":[],"actions":[{"cmd":"Abort","label":"Abort","abort":true}]},
                 {"id":"compass","kind":"compass","title":"Recovery","items":[],"actions":[{"cmd":"Vent","label":"Vent"}]}]
    """

    @Test
    fun offlineDataHasNoCommandsAndKeepsTheData() {
        val demo = WatchState(snapshot = snap("""{"v":1,"mode":"demo",$pagesJson}"""))
        assertTrue(isOfflineData(demo.snapshot))
        assertEquals(listOf("dashboard", "tanks", "compass"), demo.shownPages().map { it.id })
        assertTrue(demo.shownPages().all { it.actions.isEmpty() })
        assertEquals(listOf("flight_state"), demo.shownPages().first().items)
        // No Actions tab, not even the placeholder.
        assertEquals(listOf("compass"), demo.tabPages().map { it.id })
        // The layout editors keep the full pages.
        assertEquals(4, demo.pages().size)
        assertEquals(1, demo.pages().first().actions.size)

        val live = WatchState(snapshot = snap("""{"v":1,"mode":"live",$pagesJson}"""))
        assertFalse(isOfflineData(live.snapshot))
        assertEquals(live.pages(), live.shownPages())
        assertEquals(listOf("actions", "compass"), live.tabPages().map { it.id })
    }

    @Test
    fun offlineDataIsMarkedAsOffline() {
        val status = ConnectionStatus.of(snap("""{"v":1,"mode":"demo","station":{"link":"connected"}}"""), 0, true)
        assertEquals(StatusLine("No ground station · offline data", StatusTone.WARN), status.station)
        assertEquals("No ground station · offline data", CompassLayout.banner(status, demo = true)?.text)
    }

    /** The setup page keeps only alert-level items of the last data, titled with their age (WatchSetupTests.swift checks the same). */
    @Test
    fun lastKnownAlertsAreAlertLevelOnlyAndAged() {
        val snap = snap(
            """{"v":1,"mode":"live","items":{
                "abort":{"label":"Abort","text":"ABORTED","level":"alert"},
                "av_batt":{"label":"AV battery","text":"8.17","level":"warn"},
                "alt":{"label":"Altitude","text":"0","level":"normal"}}}""",
        )
        assertEquals(listOf("ABORTED"), lastKnownAlerts(snap).map { it.text })
        assertEquals(2, alertRows(snap).size)
        assertTrue(lastKnownAlerts(null).isEmpty())
        assertEquals("Last known alerts · 18s ago", lastKnownAlertsTitle(18_000))
        assertEquals("Last known alerts · 0s ago", lastKnownAlertsTitle(-5))
    }

    /** No recovery-search section on offline data, except while this watch is sharing (so it can be stopped). */
    @Test
    fun searchSectionHiddenOnOfflineData() {
        assertTrue(searchSectionShown(active = true, pending = false, recording = false, offline = false))
        assertTrue(searchSectionShown(active = false, pending = true, recording = false, offline = false))
        assertFalse(searchSectionShown(active = false, pending = false, recording = false, offline = false))
        assertFalse(searchSectionShown(active = true, pending = true, recording = false, offline = true))
        assertTrue(searchSectionShown(active = true, pending = false, recording = true, offline = true))
    }
}
