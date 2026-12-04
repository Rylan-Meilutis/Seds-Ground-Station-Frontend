package com.ubseds.gs26.wear.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * `action_label` vectors (the phone's `display_label` and the Apple Watch's
 * `actionDisplayLabel` check the same ones): a missing label, or one that is
 * just the command name, becomes the readable command name.
 */
class ActionLabelVectorsTest {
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

    @Test
    fun actionLabelVectors() {
        val cases = vectors["action_label"]!!.jsonArray.map { it.jsonObject }
        assertTrue(cases.size >= 10)
        for (c in cases) {
            val cmd = c["cmd"]!!.jsonPrimitive.content
            val label = c["label"]!!.jsonPrimitive.content
            val text = c["text"]!!.jsonPrimitive.content
            assertEquals("$cmd / $label", text, actionDisplayLabel(cmd, label))
            assertEquals(cmd, text, PageAction(cmd = cmd, label = label).title)
        }
        // A hidden action the station no longer offers is listed readably too.
        val settings = WatchSettings().withActionHidden("ContinueFillSequence", true)
        assertEquals(listOf("Continue fill"), actionsSettingsRows(settings, emptyList(), emptyList()).map { it.label })
    }
}
