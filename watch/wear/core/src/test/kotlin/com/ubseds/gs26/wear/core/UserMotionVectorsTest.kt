package com.ubseds.gs26.wear.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.double
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import kotlin.math.abs
import kotlin.math.sign

/**
 * The watch dot and heading between samples against the `user_motion` vectors
 * (generated from the web map's static/ground_map/15_user_motion.js; the
 * Swift core checks the same ones): glide, dead reckoning within the horizon
 * and the accuracy, the same fix again, the snap, the heading's short way
 * round and its settling without overshoot.
 */
class UserMotionVectorsTest {
    private val vectors: JsonObject by lazy {
        Json.parseToJsonElement(vectorFile().readText()).jsonObject["user_motion"]!!.jsonObject
    }

    private fun vectorFile(): File {
        System.getProperty("gs26.testVectors")?.let { File(it) }?.takeIf { it.isFile }?.let { return it }
        var dir: File? = File("").absoluteFile
        while (dir != null) {
            listOf(File(dir, "test-vectors.json"), File(dir, "watch/test-vectors.json"))
                .firstOrNull { it.isFile }?.let { return it }
            dir = dir.parentFile
        }
        error("watch/test-vectors.json not found")
    }

    private fun JsonObject.d(k: String): Double? = this[k]?.takeUnless { it is JsonNull }?.jsonPrimitive?.double

    @Test
    fun position() {
        for (c in vectors["position"]!!.jsonArray.map { it.jsonObject }) {
            val name = c["name"]!!.jsonPrimitive.content
            val motion = UserMotion()
            val added = c["fixes"]!!.jsonArray.map { it.jsonObject }.map { f ->
                val fix = f["fix"]!!.jsonObject
                val sample = MotionFix(
                    fix.d("lat")!!, fix.d("lon")!!, fix.d("atMs")?.toLong(),
                    fix.d("accuracyM"), fix.d("speedMps"), fix.d("courseDeg"),
                )
                motion.add(sample, f["now"]!!.jsonPrimitive.long)?.name?.lowercase()
            }
            assertEquals(name, c["added"]!!.jsonArray.map { it.jsonPrimitive.content }, added)
            for (e in c["expect"]!!.jsonArray.map { it.jsonObject }) {
                val t = e["t"]!!.jsonPrimitive.long
                val p = motion.positionAt(t)!!
                assertTrue("$name lat at $t: ${p.lat}", abs(p.lat - e.d("lat")!!) < 1e-9)
                assertTrue("$name lon at $t: ${p.lon}", abs(p.lon - e.d("lon")!!) < 1e-9)
                assertEquals("$name moving at $t", e["moving"]!!.jsonPrimitive.boolean, p.moving)
            }
        }
    }

    @Test
    fun headingStep() {
        for (c in vectors["heading_step"]!!.jsonArray.map { it.jsonObject }) {
            val (deg, settled) = UserMotion.headingStep(c.d("from"), c.d("to")!!, c.d("dt_ms")!!)
            assertTrue("${c["from"]} -> ${c["to"]}: $deg", abs(deg - c.d("deg")!!) < 1e-9)
            assertEquals("${c["from"]} -> ${c["to"]}", c["settled"]!!.jsonPrimitive.boolean, settled)
        }
    }

    @Test
    fun headingSettlesWithoutOvershoot() {
        for (c in vectors["heading_settle"]!!.jsonArray.map { it.jsonObject }) {
            val to = c.d("to")!!
            var deg = c.d("from")!!
            val sign = sign(UserMotion.turnDeg(deg, to))
            var ms = 0
            var settled = false
            while (!settled && ms < 5000) {
                val step = UserMotion.headingStep(deg, to, c.d("frame_ms")!!)
                val left = UserMotion.turnDeg(step.first, to)
                assertTrue("no overshoot ${c["from"]} -> $to at $ms ms", left == 0.0 || sign(left) == sign)
                deg = step.first
                settled = step.second
                ms += c.d("frame_ms")!!.toInt()
            }
            assertEquals("${c["from"]} -> $to", c.d("settled_ms")!!.toInt(), ms)
            assertTrue(ms <= c.d("max_ms")!!)
        }
    }
}
