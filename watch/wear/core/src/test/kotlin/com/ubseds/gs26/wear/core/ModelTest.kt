package com.ubseds.gs26.wear.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class ModelTest {
    /** The documented example (docs/watch-companion.md) with the elided parts filled in. */
    private val example = """
        {"v":1,"seq":42,"mode":"live",
         "station":{"name":"GroundStation","role":"primary","link":"connected","telemetry_age_ms":350},
         "account":{"signed_in":true,"sync":"synced"},
         "items":{"flight_state":{"label":"Flight state","text":"Descent","unit":"","age_ms":0,"stale":false,"level":"normal"},
                  "t_clock":{"label":"T-clock","text":"T+ 01:23","unit":"","age_ms":0,"stale":false,"level":"normal","clock":{"kind":"tplus","ms":83000}},
                  "altitude":{"label":"Altitude","text":"1234","value":1234.0,"unit":"m","age_ms":200,"stale":false,"level":"normal"}},
         "pages":[{"id":"flight","kind":"items","title":"Flight","items":["flight_state","t_clock","altitude","velocity"]},
                  {"id":"cycle","kind":"cycle","title":"Cycle","items":[]},
                  {"id":"compass","kind":"compass","title":"Recovery","items":[]}],
         "targets":[{"id":"rocket","label":"Rocket","lat":32.99,"lon":-106.97,"alt_m":1401.0,"age_ms":3000,"stale":false,"source":"Rocket GPS","fallback":false},
                    {"id":"ground_station","label":"Ground station","lat":32.98,"lon":-106.98,"alt_m":null,"age_ms":0,"stale":false,"source":"Saved GroundStation (manual)","fallback":true}],
         "settings":{"version":1,"updated_ms":1730000000000,"updated_by":"phone",
                  "pages":[{"id":"flight","enabled":true},{"id":"propulsion","enabled":true},{"id":"trajectory","enabled":true},
                           {"id":"health","enabled":true},{"id":"cycle","enabled":true},{"id":"compass","enabled":true}],
                  "cycle":{"items":["flight_state","t_clock","altitude","velocity","tank_pressure"],"interval_s":5,"autostart":true},
                  "compass":{"north":"true","stale_after_s":30,"targets":["rocket","ground_station","rrls"]},
                  "units":"metric","power":"balanced"},
         "catalog":{"items":[{"id":"altitude","label":"Altitude","group":"Trajectory"}],
                    "pages":[{"id":"flight","kind":"items","title":"Flight","items":["flight_state"]},
                             {"id":"propulsion","kind":"items","title":"Propulsion","items":["tank_pressure"]},
                             {"id":"cycle","kind":"cycle","title":"Cycle","items":[]},
                             {"id":"compass","kind":"compass","title":"Recovery","items":[]}],
                    "targets":[{"id":"rocket","label":"Rocket"}]},
         "link_timeout_s":15,
         "future_top_level":{"x":1}}
    """.trimIndent()

    private fun snap() = Protocol.parseSnapshot(example)!!

    @Test
    fun parsesDocumentedSnapshot() {
        val s = snap()
        assertEquals(42L, s.seq)
        assertEquals(Mode.LIVE, s.mode)
        assertEquals("GroundStation", s.station!!.name)
        assertEquals(350L, s.station.telemetryAgeMs)
        assertEquals(listOf("flight", "cycle", "compass"), s.pages.map { it.id })
        assertEquals(83000L, s.items["t_clock"]!!.clock!!.ms)
        assertEquals(1234.0, s.items["altitude"]!!.value!!, 0.0)
        assertNull(s.targets[1].altM)
        assertTrue(s.targets[1].fallback)
        assertFalse("absent means not predicted", s.targets[1].predicted)
        assertEquals(1730000000000L, s.settings.updatedMs)
        assertEquals(5, s.settings.cycle.intervalS)
        assertEquals(15L, s.linkTimeoutS)
    }

    @Test
    fun rejectsBadSnapshots() {
        assertNull(Protocol.parseSnapshot("not json"))
        assertNull(Protocol.parseSnapshot("""{"v":2,"seq":1}"""))
        assertNull(Protocol.parseSnapshot("{\"v\":1,\"pad\":\"" + "x".repeat(Protocol.MAX_MESSAGE_BYTES) + "\"}"))
        // Minimal valid snapshot gets defaults.
        val s = Protocol.parseSnapshot("""{"v":1,"mode":"demo"}""")!!
        assertEquals(Mode.DEMO, s.mode)
        assertTrue(s.pages.isEmpty())
    }

    @Test
    fun unknownPageKindIsKeptForTheUpdateCard() {
        val s = Protocol.parseSnapshot("""{"v":1,"pages":[{"id":"map","kind":"map3d","title":"Map","extra":true}]}""")!!
        assertEquals("map3d", s.pages.single().kind)
        assertFalse(s.pages.single().kind in PageKind.KNOWN)
    }

    @Test
    fun outgoingMessagesAreOnlyTheThreeAllowedTypes() {
        // A watch without its direct-link token says so (the phone resends it).
        assertEquals("false", Json.parseToJsonElement(Protocol.helloMessage(direct = false)).jsonObject["direct"].toString())
        val hello = Json.parseToJsonElement(Protocol.helloMessage()).jsonObject
        assertEquals("hello", hello["type"]!!.jsonPrimitive.content)
        assertEquals(1, hello["v"]!!.jsonPrimitive.content.toInt())
        val act = Json.parseToJsonElement(Protocol.activityMessage(true, "compass")).jsonObject
        assertEquals("activity", act["type"]!!.jsonPrimitive.content)
        assertEquals("compass", act["page"]!!.jsonPrimitive.content)
        assertEquals(null, act["app"])
        // The app version rides along in hello and activity.
        val app = WatchAppInfo(version = "0.4.0", build = "1000000043")
        assertEquals(
            """{"v":1,"type":"hello","app":{"platform":"wearos","version":"0.4.0","build":"1000000043"}}""",
            Protocol.helloMessage(app),
        )
        val withApp = Json.parseToJsonElement(Protocol.activityMessage(false, null, app)).jsonObject
        assertEquals("0.4.0", withApp["app"]!!.jsonObject["version"]!!.jsonPrimitive.content)
        val set = Json.parseToJsonElement(Protocol.settingsMessage(WatchSettings().stamped(0, 5))).jsonObject
        assertEquals("settings", set["type"]!!.jsonPrimitive.content)
        val inner = set["settings"]!!.jsonObject
        assertEquals("watch", inner["updated_by"]!!.jsonPrimitive.content)
        assertEquals(5, inner["cycle"]!!.jsonObject["interval_s"]!!.jsonPrimitive.content.toInt())
    }

    @Test
    fun settingsEditingKeepsLimits() {
        var s = WatchSettings()
        s = s.movePage("flight", up = true)
        assertEquals("flight", s.pages[0].id)
        s = s.movePage("voice", up = true)
        assertEquals("voice", s.pages[s.pages.size - 2].id)
        s = s.movePage("voice", up = false).movePage("voice", up = false)
        assertEquals("voice", s.pages.last().id)
        s = s.togglePage("health")
        assertFalse(s.pages.first { it.id == "health" }.enabled)

        s = s.copy(cycle = s.cycle.copy(items = listOf("altitude")))
        s = s.toggleCycleItem("altitude")
        assertEquals(listOf("altitude"), s.cycle.items)
        s = s.toggleCycleItem("velocity").moveCycleItem("velocity", up = true)
        assertEquals(listOf("velocity", "altitude"), s.cycle.items)
        s = s.toggleCycleItem("unknown") { it in setOf("altitude", "velocity") }
        assertEquals(2, s.cycle.items.size)
        s = s.copy(cycle = s.cycle.copy(items = (1..12).map { "i$it" }))
        assertEquals(12, s.toggleCycleItem("i13").cycle.items.size)

        assertEquals(2, s.withInterval(0).cycle.intervalS)
        assertEquals(60, s.withInterval(999).cycle.intervalS)
        assertEquals(7, s.withInterval(7).cycle.intervalS)
        assertEquals(5, s.withStaleAfter(1).compass.staleAfterS)
        assertEquals(600, s.withStaleAfter(99999).compass.staleAfterS)

        s = s.copy(compass = s.compass.copy(targets = listOf("rocket")))
        assertEquals(listOf("rocket"), s.toggleTarget("rocket").compass.targets)
        assertEquals(listOf("rocket", "rrls"), s.toggleTarget("rrls").compass.targets)
    }

    @Test
    fun stampingIsMonotonic() {
        val a = WatchSettings().stamped(0, 1_000)
        assertEquals(1_000L, a.updatedMs)
        assertEquals("watch", a.updatedBy)
        val b = a.stamped(a.updatedMs, 500) // watch clock behind
        assertEquals(1_001L, b.updatedMs)
    }

    @Test
    fun optimisticEditSyncsWhenEchoed() {
        val s = snap()
        val st = WatchState().onSnapshot(s, 10_000)
        // The version 1 document migrated: the auto-cycle page is off (opt-in).
        assertFalse(st.settings.cycleOn)
        val edited = st.edit(5) { it.togglePage("cycle") }!!
        assertTrue(edited.syncing)
        assertEquals(s.settings.updatedMs + 1, edited.settings.updatedMs)
        assertEquals(listOf("page:cycle"), edited.settings.userSet)
        assertEquals(listOf("flight", "propulsion", "cycle", "compass"), edited.pages().map { it.id })
        assertNull(edited.edit(6) { it }) // no-op edit sends nothing
        // An older snapshot keeps the local edit.
        assertTrue(edited.onSnapshot(s, 11_000).syncing)
        // The echo clears it.
        val echoed = s.copy(settings = edited.settings.copy(updatedBy = "phone"))
        val done = edited.onSnapshot(echoed, 12_000)
        assertFalse(done.syncing)
        assertEquals(s.pages, done.pages())
    }

    @Test
    fun linkLossAfterTimeout() {
        assertEquals(LinkState.NeverConnected, WatchState().link(0))
        val st = WatchState().onSnapshot(snap(), 100_000)
        assertEquals(LinkState.Ok, st.link(115_000))
        val lost = st.link(175_000)
        assertTrue(lost is LinkState.Lost)
        assertEquals("Phone link lost · last data 1m 15s", (lost as LinkState.Lost).text)
    }

    @Test
    fun itemsTickClockAndAges() {
        val st = WatchState().onSnapshot(snap(), 0)
        assertEquals("T+ 01:28", st.item("t_clock", 5_400).text)
        assertEquals("1234 m", st.item("altitude", 0).text)
        assertEquals("2s", st.item("altitude", 1_900).ageText)
        assertEquals("--", st.item("velocity", 0).text)
        assertEquals(Level.UNKNOWN, st.item("velocity", 0).level)
        assertEquals("T- 00:03", Format.clock(Clock("tminus", 5_000), "x", 1_200))
        assertEquals("T- 00:00", Format.clock(Clock("tminus", 5_000), "x", 9_000))
        assertEquals("T- 1:01:05", Format.clock(Clock("tminus", 3_665_000), "x", 0))
        assertEquals("T+ 1:02:03:04", Format.clock(Clock("tplus", 93_784_000), "x", 0))
        assertEquals("T+ 106751991167:07:12:55", Format.clock(Clock("tplus", Long.MAX_VALUE), "x", Long.MAX_VALUE))
        assertEquals("T- 00:00", Format.clock(Clock("tminus", Long.MIN_VALUE), "x", Long.MAX_VALUE))
        // Idle: the station's countdown length, standing still; dashes without one.
        assertEquals("T- 00:10", Format.clock(Clock("idle", 10_000), "x", 9_000))
        assertEquals("T- --:--", Format.clock(Clock("idle", 0), "x", 9_000))
        assertEquals("Hold", Format.clock(Clock("hold", 0), "Hold", 9_000))
        assertEquals("--", Format.clock(null, "--", 0))
    }

    @Test
    fun compassTargetsDistanceBearingStaleness() {
        val s = snap()
        val settings = s.settings
        val targets = Compass.orderedTargets(s, settings)
        assertEquals(listOf("rocket", "ground_station"), targets.map { it.id }) // rrls not sent
        val watch = LatLon(32.9904, -106.975)
        val rocket = Compass.view(targets[0], watch, 90.0, 10.0, settings, receivedAtMs = 0, nowMs = 1_000)
        assertNotNull(rocket.distanceM)
        assertEquals(Format.distance(rocket.distanceM!!, true), rocket.distanceText)
        val brg = Geodesy.initialBearingDeg(watch, LatLon(32.99, -106.97))!!
        assertEquals(Geodesy.arrowRotationDeg(brg, 90.0), rocket.arrowDeg!!, 1e-9)
        assertTrue(rocket.bearingText!!.endsWith("true"))
        assertEquals(4_000L, rocket.ageMs)
        assertFalse(rocket.stale)
        assertFalse(rocket.savedPosition)
        // Stale once current age passes stale_after_s (30 s): 3 s at send + 28 s since.
        assertTrue(Compass.view(targets[0], watch, 90.0, 0.0, settings, 0, 28_000).stale)
        // Phone-flagged stale wins regardless of age.
        assertTrue(Compass.view(targets[0].copy(stale = true), watch, 0.0, 0.0, settings, 0, 0).stale)

        val gs = Compass.view(targets[1], watch, null, 0.0, settings, 0, 0)
        assertTrue(gs.savedPosition)
        assertNull(gs.arrowDeg) // no heading
        assertNotNull(gs.bearingText)

        val mag = Compass.view(targets[0], watch, 0.0, 10.0, settings.withNorth(WatchSettings.NORTH_MAGNETIC), 0, 0)
        val expected = Geodesy.trueToMagneticDeg(brg, 10.0)
        assertTrue(mag.bearingText!!.startsWith("${Math.round(expected) % 360}°"))
        assertTrue(mag.bearingText.endsWith("mag"))
        // Arrow is independent of the north setting.
        assertEquals(Compass.view(targets[0], watch, 0.0, 10.0, settings, 0, 0).arrowDeg!!, mag.arrowDeg!!, 1e-12)
    }

    @Test
    fun compassWaitingForGpsAndNearTarget() {
        val settings = WatchSettings()
        val t = Target(id = "rocket", label = "Rocket", lat = 32.9905, lon = -106.975)
        val waiting = Compass.view(t, null, 0.0, 0.0, settings, 0, 0)
        assertEquals("--", waiting.distanceText)
        assertNull(waiting.bearingText)
        assertNull(waiting.arrowDeg)

        val near = Compass.view(t, LatLon(32.9904, -106.975), 0.0, 0.0, settings, 0, 0)
        assertEquals("Within 11 m — look around", near.nearText)
        assertNull(near.arrowDeg)
        // The map still points at a near target.
        assertNotNull(near.bearingTrueDeg)
        assertNull(waiting.bearingTrueDeg)
        val nearFt = Compass.view(t, LatLon(32.9904, -106.975), 0.0, 0.0, settings.withUnits("imperial"), 0, 0)
        assertEquals("Within 36 ft — look around", nearFt.nearText)

        val far = Compass.view(t.copy(lat = 32.9910), LatLon(32.9904, -106.975), 0.0, 0.0, settings, 0, 0)
        assertNull(far.nearText)
        assertNotNull(far.arrowDeg)
    }

    @Test
    fun demoOffsetIsRelativeToWatch() {
        val t = Target(id = "rocket", label = "Rocket", lat = 0.0, lon = 0.0, demoOffset = DemoOffset(northM = 300.0, eastM = 400.0))
        val watch = LatLon(32.9904, -106.975)
        val v = Compass.view(t, watch, 0.0, 0.0, WatchSettings(), 0, 0)
        assertEquals(500.0, v.distanceM!!, 0.5)
        assertEquals(Math.toDegrees(kotlin.math.atan2(400.0, 300.0)), Geodesy.normalizeDeg(v.arrowDeg!!), 0.05)
        // Without a watch fix there is nothing to offset from.
        assertNull(Compass.view(t, null, 0.0, 0.0, WatchSettings(), 0, 0).distanceM)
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

    /**
     * `watch/phone-snapshot-sample.json`: a snapshot the phone builds with
     * every field it can send (Rust `phone_snapshot_sample_has_every_field_the_phone_sends`
     * keeps it current; ModelTests.swift decodes the same file). A field this
     * watch cannot read must never make it drop the snapshot.
     */
    @Test
    fun phoneSnapshotSampleDecodes() {
        val file = File(vectorFile().parentFile, "phone-snapshot-sample.json")
        val s = Protocol.parseSnapshot(file.readText())
        assertNotNull("the phone's snapshot must decode", s)
        s!!
        assertEquals("live", s.mode)
        assertEquals("open", s.actions["Dump"]?.output)
        assertTrue(s.actions["Dump"]!!.active)
        assertEquals("closed", s.actions["NormallyOpen"]?.output)
        assertFalse(s.actions["Nitrous"]!!.enabled)
        assertNotNull(s.actions["Nitrous"]?.reason)
        val actions = s.pages.flatMap { it.actions }
        assertEquals("valve_dump", actions.first { it.cmd == "Dump" }.role)
        assertEquals("0c7ebdafc7607ca5a3aa37133d45158a6d1637ffdab838f1a740e1269f639c47", s.station?.tlsSha256)
        assertEquals("jupiter:3443", s.station?.address)
        assertNotNull(s.phoneFix)
        assertTrue(s.targets.isNotEmpty())
        assertTrue(s.catalog.pages.isNotEmpty())
    }

    /** `rocket_arrow` vectors: the rocket's heading decodes and turns with the map. */
    @Test
    fun rocketArrowVectors() {
        val v = Json.parseToJsonElement(vectorFile().readText()).jsonObject["rocket_arrow"]!!.jsonObject
        val target = Protocol.json.decodeFromJsonElement(Target.serializer(), v["target"]!!)
        assertEquals(40.0, target.headingDeg!!, 1e-9)
        assertEquals("attitude", target.headingSource)
        // Older snapshots carry no heading: a plain dot.
        val plain = Protocol.json.decodeFromString(Target.serializer(), """{"id":"rocket","lat":1.0,"lon":2.0}""")
        assertNull(plain.headingDeg)
        assertNull(plain.headingSource)
        for (case in v["cases"]!!.jsonArray) {
            val c = case.jsonObject
            val heading = c["heading_true"]!!.jsonPrimitive.content.toDoubleOrNull()
            val rotation = c["map_rotation"]!!.jsonPrimitive.content.toDouble()
            val want = c["arrow"]!!.jsonPrimitive.content.toDoubleOrNull()
            val got = Compass.markerArrowDeg(heading, rotation)
            val name = c["name"]!!.jsonPrimitive.content
            if (want == null) assertNull(name, got) else assertEquals(name, want, got!!, 1e-9)
        }
    }

    /** `predicted_target` vectors (CompassTests.swift checks the same ones). */
    @Test
    fun landingTargets() {
        assertTrue(Compass.isLandingTarget("landing_planned"))
        assertTrue(Compass.isLandingTarget("landing"))
        for (id in listOf("rocket", Compass.PREDICTED_ROCKET_ID, "ground_station", "rrls", "pad_landing")) {
            assertFalse(id, Compass.isLandingTarget(id))
        }
    }

    @Test
    fun predictedTargetVectors() {
        val v = Json.parseToJsonElement(vectorFile().readText()).jsonObject["predicted_target"]!!.jsonObject
        fun target(e: JsonElement) = Protocol.json.decodeFromJsonElement(Target.serializer(), e)
        val expectTarget = target(v["expect_target"]!!)
        assertTrue(expectTarget.predicted)
        assertEquals(Compass.PREDICTED_ROCKET_ID, expectTarget.id)
        val targets = v["targets"]!!.jsonArray.map(::target)
        assertFalse("absent means not predicted", targets[2].predicted)
        val cases = v["compass"]!!.jsonArray.map { it.jsonObject }
        assertTrue(cases.size >= 3)
        val watch = LatLon(32.9904, -106.975)
        for (c in cases) {
            val name = c["name"]!!.jsonPrimitive.content
            val wanted = c["compass_targets"]!!.jsonArray.map { it.jsonPrimitive.content }
            val settings = WatchSettings().let { it.copy(compass = it.compass.copy(targets = wanted)) }
            val snapshot = Snapshot(v = Protocol.VERSION, targets = targets, settings = settings)
            val now = c["now_ms"]!!.jsonPrimitive.long
            val got = Compass.orderedTargets(snapshot, settings)
                .map { Compass.view(it, watch, null, 0.0, settings, 0, now) }
            val expect = c["expect"]!!.jsonArray.map { it.jsonObject }
            assertEquals(name, expect.map { it["id"]!!.jsonPrimitive.content }, got.map { it.id })
            for ((d, e) in got.zip(expect)) {
                assertEquals(name, e["label"]!!.jsonPrimitive.content, d.label)
                assertEquals(name, e["predicted"]!!.jsonPrimitive.boolean, d.predicted)
                assertEquals("$name ${d.id}", e["stale"]!!.jsonPrimitive.boolean, d.stale)
                assertEquals(name, e["age_line"]!!.jsonPrimitive.content, d.ageLine)
            }
        }
    }
}
