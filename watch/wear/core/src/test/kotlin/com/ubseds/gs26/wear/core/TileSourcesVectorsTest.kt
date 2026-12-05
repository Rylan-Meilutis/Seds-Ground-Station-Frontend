package com.ubseds.gs26.wear.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import java.io.File

/** Same checks as WatchCore TileSourcesTests: the `tile_sources` vectors (paths, sources, station trust). */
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
        "untrusted" -> StationTilePath.Untrusted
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
            val untrusted = c["untrusted"]?.jsonPrimitive?.boolean ?: false
            val got = TileFetchOutcome.of(status, c["bytes"]!!.jsonPrimitive.int, c.str("error"), untrusted)
            val want = when (c.str("want")) {
                "tile" -> TileFetchOutcome.Tile
                "missing" -> TileFetchOutcome.Missing
                "untrusted" -> TileFetchOutcome.Untrusted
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
            val got = TileSource.of(
                provision, c.str("station_base"), c.str("station_tls_sha256"),
                c["station_skip_tls"]?.jsonPrimitive?.boolean ?: false,
            )
            val want = c["want"] as? JsonObject
            if (want == null) {
                assertNull(c.name(), got)
            } else {
                assertEquals(c.name(), want.str("base"), got?.base)
                assertEquals(c.name(), want.str("token"), got?.token)
                assertEquals(c.name(), want["skip_tls"]!!.jsonPrimitive.boolean, got?.skipTls)
                assertEquals(c.name(), want.str("tls_sha256"), got?.tlsSha256)
                // The station's trust never carries the watch token.
                if (provision == null) assertNull(c.name(), got?.token)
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
                "untrusted" -> TileFetchOutcome.Untrusted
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
    fun stationTrustPinsOnlyThatHost() {
        for (c in cases("trust")) {
            val rule = StationTrust.of(c.str("base")!!, c.str("tls_sha256"), c["skip_tls"]!!.jsonPrimitive.boolean)
            val noRule = c["no_rule"]?.jsonPrimitive?.boolean ?: false
            assertEquals(c.name(), noRule, rule == null)
            val host = c.str("host")!!
            val port = c["port"]!!.jsonPrimitive.int
            val got = rule?.decide(host, port, c.str("presented")) ?: TrustDecision.SYSTEM_DEFAULT
            assertEquals(c.name(), c.str("want"), got.wire)
            assertEquals(c.name(), got, StationTrust.decide(listOfNotNull(rule), host, port, c.str("presented")))
        }
        // The first rule with an opinion wins; unrelated hosts fall through.
        val pin = "ab".repeat(32)
        val rules = listOfNotNull(StationTrust.of("https://a.local", null, true), StationTrust.of("https://b.local", pin, false))
        assertEquals(TrustDecision.REJECT, StationTrust.decide(rules, "b.local", 443, "cd".repeat(32)))
        assertEquals(TrustDecision.ACCEPT, StationTrust.decide(rules, "a.local", 443, null))
        assertEquals(TrustDecision.SYSTEM_DEFAULT, StationTrust.decide(rules, "c.local", 443, pin))
        assertEquals(TrustDecision.SYSTEM_DEFAULT, StationTrust.decide(emptyList(), "a.local", 443, pin))
    }

    /** Lists fill the screen; only the resting insets are shared numbers. */
    @Test
    fun listInsets() {
        val v = root["list_insets"]!!.jsonObject
        fun n(key: String) = v[key]!!.jsonPrimitive.content.toDouble()
        assertEquals(n("apple_bottom"), ListInsets.APPLE_BOTTOM, 0.0)
        assertEquals(n("wear_top"), ListInsets.WEAR_TOP, 0.0)
        assertEquals(n("wear_bottom"), ListInsets.WEAR_BOTTOM, 0.0)
        assertEquals(n("wear_bottom_no_dots"), ListInsets.WEAR_BOTTOM_NO_DOTS, 0.0)
        assertEquals(ListInsets.WEAR_BOTTOM, ListInsets.wearBottom(pageDots = true), 0.0)
        assertEquals(ListInsets.WEAR_BOTTOM_NO_DOTS, ListInsets.wearBottom(pageDots = false), 0.0)
    }
}
