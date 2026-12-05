package com.ubseds.gs26.wear.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.double
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import kotlin.math.abs

/** Same checks as WatchCore TileSourcesTests: the `tile_sources` and `scroll_fade` vectors. */
class TileSourcesVectorsTest {
    private val root: JsonObject by lazy { Json.parseToJsonElement(vectorFile().readText()).jsonObject }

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

    private fun cases(name: String) = root["tile_sources"]!!.jsonObject[name]!!.jsonArray.map { it.jsonObject }
    private fun JsonObject.str(key: String): String? = this[key]?.takeIf { it !is JsonNull }?.jsonPrimitive?.content
    private fun JsonObject.name() = str("name")!!

    private fun station(c: JsonObject, key: String): StationTilePath = when (c.str(key)) {
        "not_set_up" -> StationTilePath.NotSetUp
        "loading" -> StationTilePath.Loading
        "ok" -> StationTilePath.Ok
        "no_tiles" -> StationTilePath.NoTiles
        else -> StationTilePath.Failed(c.str("reason").orEmpty())
    }

    @Test
    fun phonePath() {
        for (c in cases("phone")) {
            val got = PhoneTilePath.of(c["reachable"]!!.jsonPrimitive.boolean, c["fresh"]!!.jsonPrimitive.boolean, c.str("link"))
            assertEquals(c.name(), c.str("want"), got.wire)
        }
    }

    @Test
    fun fetchOutcome() {
        for (c in cases("fetch")) {
            val status = c["status"]?.takeIf { it !is JsonNull }?.jsonPrimitive?.int
            val got = TileFetchOutcome.of(status, c["bytes"]!!.jsonPrimitive.int, c.str("error"))
            val want = when (c.str("want")) {
                "tile" -> TileFetchOutcome.Tile
                "missing" -> TileFetchOutcome.Missing
                else -> TileFetchOutcome.Failed(c.str("reason").orEmpty())
            }
            assertEquals(c.name(), want, got)
        }
    }

    @Test
    fun sourceSelection() {
        for (c in cases("source")) {
            val provision = (c["provision"] as? JsonObject)?.let { raw ->
                DirectProvision.parse(raw.toString()).also { assertNotNull(c.name(), it) }
            }
            val got = TileSource.of(provision, c.str("station_base"))
            val want = c["want"] as? JsonObject
            if (want == null) {
                assertNull(c.name(), got)
            } else {
                assertEquals(c.name(), want.str("base"), got?.base)
                assertEquals(c.name(), want.str("token"), got?.token)
                assertEquals(c.name(), want["skip_tls"]!!.jsonPrimitive.boolean, got?.skipTls)
            }
        }
    }

    @Test
    fun stationPath() {
        for (c in cases("station")) {
            val source = if (c["source"]!!.jsonPrimitive.boolean) TileSource("http://gs.local:3000", null, false) else null
            val last = when (c.str("last")) {
                "tile" -> TileFetchOutcome.Tile
                "missing" -> TileFetchOutcome.Missing
                "failed" -> TileFetchOutcome.Failed(c.str("reason").orEmpty())
                else -> null
            }
            assertEquals(c.name(), station(c, "want"), StationTilePath.of(source, last))
        }
    }

    @Test
    fun textNamesTheMissingPaths() {
        for (c in cases("text")) {
            val phone = PhoneTilePath.entries.first { it.wire == c.str("phone") }
            val sources = TileSources(phone, station(c, "station"))
            assertEquals(c.name(), c.str("hint"), MapTiles.tileHint(true, null, emptySet(), false, LatLon(42.96, -77.36), sources))
            assertEquals(c.name(), c.str("text"), MapTiles.tileStatusText(true, null, emptySet(), sources))
            // Off, covered or cached: the paths never show.
            assertNull(c.name(), MapTiles.tileHint(false, null, emptySet(), false, null, sources))
            assertNull(c.name(), MapTiles.tileHint(true, null, emptySet(), true, null, sources))
            assertEquals(c.name(), "1 map tiles", MapTiles.tileStatusText(true, null, setOf("11/583/752"), sources))
        }
    }

    @Test
    fun scrollFade() {
        for (c in root["scroll_fade"]!!.jsonArray.map { it.jsonObject }) {
            val height = c["height"]!!.jsonPrimitive.double
            assertTrue(c.name(), abs(ScrollFade.opaqueUntil(height) - c["opaque_until"]!!.jsonPrimitive.double) <= 1e-9)
            for (sample in c["samples"]!!.jsonArray) {
                val (y, want) = sample.jsonArray.map { it.jsonPrimitive.double }
                assertTrue("${c.name()} y=$y", abs(ScrollFade.opacity(y, height) - want) <= 1e-9)
            }
        }
        assertEquals(12.0, ScrollFade.FADE_HEIGHT, 0.0)
    }
}
