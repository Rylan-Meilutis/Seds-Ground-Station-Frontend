package com.ubseds.gs26.wear.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.double
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The watch's copy of the shared Actions colour table matches
 * `watch/action-roles.json` (the phone's `tile_style_tests.rs` checks the
 * same lines), and [actionTileLook] keeps the states apart: unlocked, enabled
 * and disabled differ clearly by brightness (WCAG luminance ratio fill >= 1.35,
 * border >= 2.0, text >= 2.3, the phone's thresholds), disabled text stays
 * readable (>= 4.5:1 on its fill), locked never looks like disabled, and
 * Abort stays the most prominent tile and never looks disabled. Same checks
 * as WatchCore `ActionRolesTests.swift`.
 */
class ActionRolesTest {
    private fun tableFile(): File {
        System.getProperty("gs26.actionRoles")?.let { File(it) }?.takeIf { it.isFile }?.let { return it }
        var dir: File? = File("").absoluteFile
        while (dir != null) {
            listOf(File(dir, "action-roles.json"), File(dir, "watch/action-roles.json"))
                .firstOrNull { it.isFile }?.let { return it }
            dir = dir.parentFile
        }
        error("watch/action-roles.json not found")
    }

    private fun six(theme: JsonElement?): IntArray {
        val t = theme!!.jsonObject
        val on = t["enabled"]!!.jsonObject
        val off = t["disabled"]!!.jsonObject
        return listOf(on["fill"], on["border"], on["text"], off["fill"], off["border"], off["text"])
            .map { it!!.jsonPrimitive.content.removePrefix("#").toInt(16) }
            .toIntArray()
    }

    @Test
    fun theTableMatchesTheSharedFile() {
        val roles = Json.parseToJsonElement(tableFile().readText()).jsonObject["roles"]!!.jsonArray.map { it.jsonObject }
        assertEquals(roles.size, ActionRoles.all.size)
        for ((json, role) in roles.zip(ActionRoles.all)) {
            val key = json["role"]!!.jsonPrimitive.content
            assertEquals(key, role.key)
            assertEquals(key, json["border_width"]!!.jsonPrimitive.int, role.borderWidth)
            assertArrayEquals(key, six(json["dark"]), role.dark)
            assertArrayEquals(key, six(json["light"]), role.light)
        }
    }

    private val enabled = ActionButtonState(true, null, ConfirmStyle.HOLD)
    private val disabled = ActionButtonState(false, "Fill in progress.", ConfirmStyle.HOLD)
    private val locked = ActionButtonState(false, ActionsLock.LOCKED_NOTE, ConfirmStyle.HOLD, locked = true)

    @Test
    fun enabledAndDisabledDifferByBrightnessAndLockedIsNotDisabled() {
        for (role in ActionRoles.all.filter { it.key != ActionRoles.DANGER }) {
            val on = actionTileLook(role, enabled, active = false, badge = null)
            val off = actionTileLook(role, disabled, active = false, badge = "Disabled")
            val held = actionTileLook(role, locked, active = false, badge = null)
            assertTrue(role.key, actionColourContrast(on.fill, off.fill) >= 1.35)
            assertTrue(role.key, actionColourContrast(on.border, off.border) >= 2.0)
            assertTrue(role.key, actionColourContrast(on.text, off.text) >= 2.3)
            // Dimmed: darker on the watch's dark background.
            assertTrue(role.key, actionColourLuminance(off.fill) < actionColourLuminance(on.fill))
            assertTrue(role.key, actionColourContrast(off.text, off.fill) >= 4.5)
            assertTrue(role.key, actionColourContrast(on.text, on.fill) >= 4.5)
            // Locked: the role's enabled colours, slightly dimmed, with the lock.
            assertNotEquals(role.key, off, held)
            assertEquals(role.key, on.fill, held.fill)
            assertTrue(role.key, held.lockBadge && !off.lockBadge && !on.lockBadge)
            assertTrue(role.key, held.opacity < 1.0 && held.opacity >= 0.75)
            assertEquals("Disabled", off.badge)
        }
    }

    @Test
    fun abortIsTheMostProminentAndNeverLooksDisabled() {
        val abort = ActionRoles.role("danger", abort = true)
        val on = actionTileLook(abort, enabled, active = false, badge = null)
        assertEquals(on, actionTileLook(abort, disabled, active = false, badge = null))
        assertEquals(on, actionTileLook(abort, locked, active = false, badge = null))
        for (role in ActionRoles.all.filter { it.key != ActionRoles.DANGER }) {
            val other = actionTileLook(role, enabled, active = false, badge = null)
            assertTrue(role.key, on.borderWidth > other.borderWidth)
            assertTrue(role.key, actionColourContrast(on.fill, 0x000000) > actionColourContrast(other.fill, 0x000000))
        }
    }

    @Test
    fun rolesFallBackAndBrightnessFollowsTheOutputState() {
        assertEquals("danger", ActionRoles.role(null, abort = true).key)
        assertEquals("neutral", ActionRoles.role("no_such_role", abort = false).key)
        val dump = ActionRoles.role("valve_dump", abort = false)
        assertEquals("valve_dump", dump.key)
        val lit = actionTileLook(dump, enabled, active = true, badge = "")
        assertTrue(lit.glow)
        assertEquals("no wider border or ring", dump.borderWidth, lit.borderWidth)
        assertNull(lit.badge)
        // The table's dark `states` values.
        val states = Json.parseToJsonElement(tableFile().readText()).jsonObject["states"]!!.jsonObject
        fun value(vararg path: String): Double {
            var e: JsonElement = states
            for (k in path) e = e.jsonObject[k]!!
            return e.jsonPrimitive.double
        }
        assertEquals(value("open", "fill_mix", "dark"), ActionRoles.OPEN_FILL_MIX, 0.0)
        assertEquals(value("open", "inner_glow_alpha", "dark"), ActionRoles.INNER_GLOW_ALPHA, 0.0)
        assertEquals(value("open", "bloom_alpha", "dark"), ActionRoles.BLOOM_ALPHA, 0.0)
        assertEquals(value("closed", "dim", "dark"), ActionRoles.CLOSED_DIM, 0.0)
        assertEquals(value("unknown", "desaturate"), ActionRoles.UNKNOWN_DESATURATE, 0.0)
        assertEquals(value("disabled", "desaturate"), ActionRoles.DISABLED_DESATURATE, 0.0)
        for (role in ActionRoles.all.filter { it.key != ActionRoles.DANGER }) {
            val open = actionTileLook(role, enabled, active = true, badge = null, output = "open")
            val closed = actionTileLook(role, enabled, active = false, badge = null, output = "closed")
            val unknown = actionTileLook(role, enabled, active = false, badge = null, output = "unknown")
            val off = actionTileLook(role, disabled, active = false, badge = null, output = "closed")
            // Open vs closed: the fill's brightness, not the border.
            assertTrue(role.key, actionColourContrast(open.fill, closed.fill) >= 1.5)
            assertTrue(role.key, actionColourLuminance(open.fill) > actionColourLuminance(closed.fill))
            assertEquals(role.key, open.borderWidth, closed.borderWidth)
            // Unknown: never open.
            assertTrue(role.key, !unknown.glow && unknown.dashed && actionColourContrast(unknown.fill, open.fill) >= 1.5)
            // Disabled: dimmer still.
            assertTrue(role.key, actionColourLuminance(off.fill) < actionColourLuminance(closed.fill))
            // Open shows on a disabled button too; locked is not disabled.
            assertEquals(role.key, open, actionTileLook(role, disabled, active = true, badge = null, output = "open"))
            val held = actionTileLook(role, locked, active = false, badge = null, output = "closed")
            assertEquals(role.key, closed.fill, held.fill)
            assertNotEquals(role.key, off.fill, held.fill)
            // Text readable in every state (open under the inner glow's edge).
            val underText = actionMix(open.fill, open.border, ActionRoles.INNER_GLOW_ALPHA * 0.1)
            assertTrue(role.key, actionColourContrast(open.text, underText) >= 4.5)
            for (look in listOf(closed, unknown, off)) assertTrue(role.key, actionColourContrast(look.text, look.fill) >= 4.5)
        }
        // Abort never dims.
        val abort = ActionRoles.role("danger", abort = true)
        for (output in listOf(null, "open", "closed", "unknown")) {
            assertEquals(abort.dark[0], actionTileLook(abort, disabled, active = false, badge = null, output = output).fill)
        }
    }

    @Test
    fun decodesRoleAndStateAndOlderPayloads() {
        val json = Json { ignoreUnknownKeys = true }
        val action = json.decodeFromString(PageAction.serializer(), """{"cmd":"Dump","label":"Dump","role":"valve_dump"}""")
        assertEquals("valve_dump", action.colourRole.key)
        val old = json.decodeFromString(PageAction.serializer(), """{"cmd":"Abort","label":"Abort","abort":true}""")
        assertNull(old.role)
        assertEquals("danger", old.colourRole.key)
        val state = json.decodeFromString(ActionState.serializer(), """{"enabled":false,"reason":"x","active":true,"badge":"Complete"}""")
        assertEquals(ActionState(false, "x", true, "Complete"), state)
        assertEquals(ActionState(true), json.decodeFromString(ActionState.serializer(), """{"enabled":true}"""))
    }
}
