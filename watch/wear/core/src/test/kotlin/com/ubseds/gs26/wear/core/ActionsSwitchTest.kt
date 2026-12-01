package com.ubseds.gs26.wear.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The watch's own Actions switch (same cases as ActionsSwitchTests in ActionLayoutTests.swift). */
class ActionsSwitchTest {
    private class MemoryStore : LocalStore {
        val values = mutableMapOf<String, Boolean>()
        override fun getBoolean(key: String): Boolean? = values[key]
        override fun putBoolean(key: String, value: Boolean) { values[key] = value }
    }

    @Test
    fun defaultsOnAndWorksWithoutThePhone() {
        val store = MemoryStore()
        val sw = ActionsSwitch(store)
        assertTrue(sw.enabled)
        // No phone, no snapshot, no link: the switch is purely local.
        sw.set(false)
        assertFalse(sw.enabled)
        // A restart reads the stored value.
        assertFalse(ActionsSwitch(store).enabled)
        sw.set(true)
        assertTrue(ActionsSwitch(store).enabled)
    }

    @Test
    fun aPhoneSyncNeverFlipsIt() {
        val store = MemoryStore()
        val sw = ActionsSwitch(store)
        sw.set(false)
        // A phone push with settings (even one naming the key) is not the switch.
        var state = WatchState()
        val snap = requireNotNull(Protocol.parseSnapshot("""{"v":1,"settings":{"version":4,"gs26_actions_enabled":true},"pages":[]}"""))
        state = state.onSnapshot(snap, 1_000)
        state.edit(2_000) { it.withActionHidden("Dump", true) }
        assertFalse(sw.enabled)
        assertFalse(Protocol.json.encodeToString(WatchSettings.serializer(), WatchSettings()).contains(ActionsSwitch.STORAGE_KEY))
    }

    @Test
    fun offMeansNoCommandOnAnyPath() {
        // Direct path: the gate refuses before anything is sent.
        assertEquals(ActionOutcome.REFUSED, commandGate(false)?.outcome)
        assertNull(commandGate(true))
        // Every button is disabled, Abort included, whatever the link says.
        for (abort in listOf(true, false)) {
            val b = actionButton(abort, ActionState(true), fresh = true, token = true, actionsEnabled = false)
            assertFalse(b.enabled)
            assertEquals(ActionsSwitch.OFF_NOTE, b.note)
        }
        // Phone path: no watch message can carry a command at all.
        for (json in listOf(
            Protocol.helloMessage(direct = true),
            Protocol.activityMessage(true, "actions"),
        )) {
            assertFalse(json, json.contains("\"cmd\""))
            assertFalse(json, json.contains("command"))
        }
        assertEquals("Turn off", ActionsSwitch.prompt(false).second)
    }
}
